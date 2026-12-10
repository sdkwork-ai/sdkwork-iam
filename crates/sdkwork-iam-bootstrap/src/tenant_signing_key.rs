use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Key, Nonce,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
#[cfg(feature = "sqlite")]
use sqlx::SqlitePool;
use sqlx::{PgPool, Row};

const LEGACY_ENCRYPTED_PREFIX: &str = "enc:v1:";
const PRIMARY_SIGNING_KID_SUFFIX: &str = "local-hs256:primary";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenantSigningKeyMaterial {
    pub tenant_id: String,
    pub kid: String,
    pub secret: Vec<u8>,
}

pub fn tenant_primary_signing_kid(tenant_id: &str) -> String {
    format!("{tenant_id}:{PRIMARY_SIGNING_KID_SUFFIX}")
}

/// Encodes a secret for persistence, encrypting with
/// `SDKWORK_IAM_SIGNING_MASTER_SECRET` when configured.
///
/// In a production posture without a master secret this fails closed
/// (see [`try_encode_signing_secret_ref`]); the infallible wrapper panics
/// with the configuration error because every caller is a provisioning or
/// startup path where producing a plaintext signing key silently would be
/// worse than refusing to run. Plaintext references are produced only in
/// explicit development/test/demo postures and on the single-user desktop
/// surface ([`crate::runtime_environment::iam_allows_plaintext_secret_refs`]).
pub fn encode_signing_secret_ref(plaintext: &[u8]) -> String {
    try_encode_signing_secret_ref(plaintext)
        .expect("signing secret encoding requires SDKWORK_IAM_SIGNING_MASTER_SECRET outside explicit development/desktop IAM deployments")
}

/// Fallible form of [`encode_signing_secret_ref`] for provisioning paths
/// that can report a configuration error instead of aborting.
pub fn try_encode_signing_secret_ref(plaintext: &[u8]) -> Result<String, String> {
    if let Some(master) = signing_master_secret() {
        return encrypt_signing_secret_ref(plaintext, &master);
    }
    if crate::runtime_environment::iam_allows_plaintext_secret_refs() {
        return Ok(URL_SAFE_NO_PAD.encode(plaintext));
    }
    Err(
        "SDKWORK_IAM_SIGNING_MASTER_SECRET is required outside explicit development/desktop IAM deployments"
            .to_string(),
    )
}

fn signing_master_secret() -> Option<String> {
    std::env::var("SDKWORK_IAM_SIGNING_MASTER_SECRET")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn encrypt_signing_secret_ref(plaintext: &[u8], master: &str) -> Result<String, String> {
    use aes_gcm::aead::{Aead, AeadCore};
    let key = derive_master_key_from_secret(master)?;
    let cipher = Aes256Gcm::new(&key);
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ciphertext = cipher
        .encrypt(&nonce, plaintext)
        .map_err(|error| format!("encrypt tenant signing secret failed: {error}"))?;
    let mut payload = nonce.to_vec();
    payload.extend(ciphertext);
    Ok(format!(
        "{LEGACY_ENCRYPTED_PREFIX}{}",
        URL_SAFE_NO_PAD.encode(payload)
    ))
}

pub fn decode_signing_secret_ref(secret_ref: &str) -> Result<Vec<u8>, String> {
    if let Some(encoded) = secret_ref.strip_prefix(LEGACY_ENCRYPTED_PREFIX) {
        return decode_encrypted_signing_secret_ref(encoded);
    }

    URL_SAFE_NO_PAD
        .decode(secret_ref)
        .map_err(|error| format!("decode tenant signing secret failed: {error}"))
}

pub async fn ensure_postgres_tenant_signing_key(
    pool: &PgPool,
    tenant_id: &str,
) -> Result<(), sqlx::Error> {
    if tenant_id.trim().is_empty() {
        return Ok(());
    }

    let kid = tenant_primary_signing_kid(tenant_id);
    let mut secret = vec![0u8; 64];
    OsRng.fill_bytes(&mut secret);
    let secret_ref =
        try_encode_signing_secret_ref(&secret).map_err(sqlx::Error::Protocol)?;
    let secret_hash = hash_signing_secret_ref(&secret_ref);

    sqlx::query(
        "INSERT INTO iam_tenant_signing_key \
         (id, tenant_id, kid, alg, secret_ref, secret_hash, status, active_from, created_at, updated_at) \
         VALUES ($1, $2, $3, 'HS256', $4, $5, 'active', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) \
         ON CONFLICT (tenant_id, kid) DO NOTHING",
    )
    .bind(uuid::Uuid::now_v7().to_string())
    .bind(tenant_id)
    .bind(&kid)
    .bind(&secret_ref)
    .bind(&secret_hash)
    .execute(pool)
    .await?;
    crate::oauth_rs256_signing::ensure_postgres_oauth_rs256_signing_key(pool, tenant_id).await?;
    Ok(())
}

#[cfg(feature = "sqlite")]
pub async fn ensure_sqlite_tenant_signing_key(
    pool: &SqlitePool,
    tenant_id: &str,
) -> Result<(), sqlx::Error> {
    if tenant_id.trim().is_empty() {
        return Ok(());
    }

    let now = chrono::Utc::now().to_rfc3339();
    let kid = tenant_primary_signing_kid(tenant_id);
    let mut secret = vec![0u8; 64];
    OsRng.fill_bytes(&mut secret);
    let secret_ref =
        try_encode_signing_secret_ref(&secret).map_err(sqlx::Error::Protocol)?;
    let secret_hash = hash_signing_secret_ref(&secret_ref);

    sqlx::query(
        "INSERT INTO iam_tenant_signing_key \
         (id, tenant_id, kid, alg, secret_ref, secret_hash, status, active_from, created_at, updated_at) \
         VALUES (?1, ?2, ?3, 'HS256', ?4, ?5, 'active', ?6, ?6, ?6) \
         ON CONFLICT (tenant_id, kid) DO NOTHING",
    )
    .bind(uuid::Uuid::now_v7().to_string())
    .bind(tenant_id)
    .bind(&kid)
    .bind(&secret_ref)
    .bind(&secret_hash)
    .bind(&now)
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(feature = "sqlite")]
pub async fn load_sqlite_active_tenant_signing_key(
    pool: &SqlitePool,
    tenant_id: &str,
) -> Result<Option<TenantSigningKeyMaterial>, sqlx::Error> {
    if tenant_id.trim().is_empty() {
        return Ok(None);
    }

    let primary_kid = tenant_primary_signing_kid(tenant_id);
    let row = sqlx::query(
        "SELECT tenant_id, kid, secret_ref FROM iam_tenant_signing_key \
         WHERE tenant_id = ?1 AND status = 'active' \
         ORDER BY CASE WHEN kid = ?2 THEN 0 ELSE 1 END, active_from DESC \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&primary_kid)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    let tenant_id: String = row.get(0);
    let kid: String = row.get(1);
    let secret_ref: String = row.get(2);
    let secret = decode_signing_secret_ref(&secret_ref).map_err(sqlx::Error::Protocol)?;
    Ok(Some(TenantSigningKeyMaterial {
        tenant_id,
        kid,
        secret,
    }))
}

pub async fn load_postgres_active_tenant_signing_key(
    pool: &PgPool,
    tenant_id: &str,
) -> Result<Option<TenantSigningKeyMaterial>, sqlx::Error> {
    if tenant_id.trim().is_empty() {
        return Ok(None);
    }

    let primary_kid = tenant_primary_signing_kid(tenant_id);
    let row = sqlx::query(
        "SELECT tenant_id, kid, secret_ref FROM iam_tenant_signing_key \
         WHERE tenant_id = $1 AND status = 'active' \
         ORDER BY CASE WHEN kid = $2 THEN 0 ELSE 1 END, active_from DESC \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&primary_kid)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    let tenant_id: String = row.get(0);
    let kid: String = row.get(1);
    let secret_ref: String = row.get(2);
    let secret = decode_signing_secret_ref(&secret_ref).map_err(sqlx::Error::Protocol)?;
    Ok(Some(TenantSigningKeyMaterial {
        tenant_id,
        kid,
        secret,
    }))
}

#[cfg(feature = "sqlite")]
pub async fn resolve_sqlite_tenant_signing_key_by_kid(
    pool: &SqlitePool,
    kid: &str,
) -> Result<Option<TenantSigningKeyMaterial>, sqlx::Error> {
    let now = chrono::Utc::now().to_rfc3339();
    let tenant_hint = kid.split(':').next().filter(|value| !value.is_empty());
    let row = sqlx::query(
        "SELECT tenant_id, kid, secret_ref FROM iam_tenant_signing_key \
         WHERE kid = ?1 AND status IN ('active', 'rotating') \
           AND (active_until IS NULL OR active_until > ?2) \
         ORDER BY active_from DESC \
         LIMIT 1",
    )
    .bind(kid)
    .bind(&now)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    let tenant_id: String = row.get(0);
    if tenant_hint.is_some_and(|hint| hint != tenant_id) {
        return Ok(None);
    }

    let kid: String = row.get(1);
    let secret_ref: String = row.get(2);
    let secret = decode_signing_secret_ref(&secret_ref).map_err(sqlx::Error::Protocol)?;
    Ok(Some(TenantSigningKeyMaterial {
        tenant_id,
        kid,
        secret,
    }))
}

pub async fn resolve_postgres_tenant_signing_key_by_kid(
    pool: &PgPool,
    kid: &str,
) -> Result<Option<TenantSigningKeyMaterial>, sqlx::Error> {
    if let Some(cached) = signing_key_cache().get(kid) {
        return Ok(Some(cached));
    }
    let now = chrono::Utc::now();
    let tenant_hint = kid.split(':').next().filter(|value| !value.is_empty());
    let row = sqlx::query(
        "SELECT tenant_id, kid, secret_ref FROM iam_tenant_signing_key \
         WHERE kid = $1 AND status IN ('active', 'rotating') \
           AND (active_until IS NULL OR active_until::timestamptz > $2::timestamptz) \
         ORDER BY active_from DESC \
         LIMIT 1",
    )
    .bind(kid)
    .bind(now)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    let tenant_id: String = row.get(0);
    if tenant_hint.is_some_and(|hint| hint != tenant_id) {
        return Ok(None);
    }

    let kid: String = row.get(1);
    let secret_ref: String = row.get(2);
    let secret = decode_signing_secret_ref(&secret_ref).map_err(sqlx::Error::Protocol)?;
    let material = TenantSigningKeyMaterial {
        tenant_id,
        kid,
        secret,
    };
    signing_key_cache().insert(material.clone());
    Ok(Some(material))
}

/// How long a resolved signing key may serve without another database read.
///
/// Every request resolves its key id before it can verify the token, so this
/// read sits on the authentication path of every authenticated call. Keys
/// rotate on the order of days, so a short TTL removes the read from the steady
/// state while bounding how long a key retired by an operator can still verify a
/// token — the same staleness budget the session-scope and viewer-role caches
/// already accept.
const SIGNING_KEY_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60);
const SIGNING_KEY_CACHE_MAX_ENTRIES: usize = 256;

struct SigningKeyCache {
    entries: std::sync::Mutex<
        std::collections::HashMap<String, (std::time::Instant, TenantSigningKeyMaterial)>,
    >,
}

impl SigningKeyCache {
    fn get(&self, kid: &str) -> Option<TenantSigningKeyMaterial> {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let now = std::time::Instant::now();
        match entries.get(kid) {
            Some((inserted_at, material))
                if now.duration_since(*inserted_at) <= SIGNING_KEY_CACHE_TTL =>
            {
                Some(material.clone())
            }
            Some(_) => {
                entries.remove(kid);
                None
            }
            None => None,
        }
    }

    fn insert(&self, material: TenantSigningKeyMaterial) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if !entries.contains_key(&material.kid) && entries.len() >= SIGNING_KEY_CACHE_MAX_ENTRIES {
            // Bounded capacity: dropping the whole cache costs one re-read per
            // live key id, which is cheaper than an eviction policy nobody reads.
            entries.clear();
        }
        entries.insert(material.kid.clone(), (std::time::Instant::now(), material));
    }

    /// Forget one key id, so a rotation the caller just performed is visible at once.
    pub fn invalidate(&self, kid: &str) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        entries.remove(kid);
    }
}

/// The process-wide signing-key cache, owning the one map every resolution reads.
fn signing_key_cache() -> &'static SigningKeyCache {
    static CACHE: std::sync::OnceLock<SigningKeyCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| SigningKeyCache {
        entries: std::sync::Mutex::new(std::collections::HashMap::new()),
    })
}

/// Drop one cached signing key after a rotation or retirement.
///
/// Rotation write paths call this so the new key is used immediately instead of
/// after the TTL; a key retired without this call stops verifying within the TTL.
pub fn invalidate_signing_key_cache(kid: &str) {
    signing_key_cache().invalidate(kid);
}

/// Drop every cached signing key.
pub fn clear_signing_key_cache() {
    signing_key_cache()
        .entries
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clear();
}

fn hash_signing_secret_ref(secret_ref: &str) -> String {
    let digest = Sha256::digest(secret_ref.as_bytes());
    format!("{:x}", digest)
}

/// One-way hash for OAuth secret refs, callback URLs, and other non-password identifiers.
pub fn hash_secret_ref(value: &str) -> String {
    hash_signing_secret_ref(value)
}

fn legacy_master_secrets() -> Vec<String> {
    std::env::var("SDKWORK_IAM_LEGACY_SIGNING_MASTER_SECRETS")
        .ok()
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|secret| !secret.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|secrets| !secrets.is_empty())
        .unwrap_or_default()
}

fn decode_encrypted_signing_secret_ref(encoded: &str) -> Result<Vec<u8>, String> {
    let payload = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|error| format!("decode encrypted signing secret failed: {error}"))?;
    if payload.len() <= 12 {
        return Err("encrypted signing secret payload is too short".to_string());
    }
    let (nonce_bytes, ciphertext) = payload.split_at(12);
    let nonce = Nonce::from_slice(nonce_bytes);
    let mut candidates = Vec::new();
    if let Some(master) = signing_master_secret() {
        candidates.push(master);
    }
    candidates.extend(legacy_master_secrets());
    if candidates.is_empty() {
        return Err("no signing master secret configured for encrypted secret_ref".to_string());
    }
    let mut last_error = "decrypt signing secret failed".to_string();
    for secret in candidates {
        let key = derive_master_key_from_secret(&secret)?;
        let cipher = Aes256Gcm::new(&key);
        match cipher.decrypt(nonce, ciphertext) {
            Ok(plaintext) => return Ok(plaintext),
            Err(error) => last_error = format!("decrypt signing secret failed: {error}"),
        }
    }
    Err(last_error)
}

fn derive_master_key_from_secret(secret: &str) -> Result<Key<Aes256Gcm>, String> {
    let digest = Sha256::digest(secret.as_bytes());
    Ok(*Key::<Aes256Gcm>::from_slice(&digest))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNING_SECRET_ENV_KEYS: [&str; 2] = [
        "SDKWORK_IAM_SIGNING_MASTER_SECRET",
        "SDKWORK_IAM_LEGACY_SIGNING_MASTER_SECRETS",
    ];

    struct EnvSnapshot {
        values: Vec<(&'static str, Option<std::ffi::OsString>)>,
    }

    impl EnvSnapshot {
        fn capture(names: &[&'static str]) -> Self {
            Self {
                values: names
                    .iter()
                    .map(|name| (*name, std::env::var_os(name)))
                    .collect(),
            }
        }
    }

    impl Drop for EnvSnapshot {
        fn drop(&mut self) {
            for (name, value) in &self.values {
                match value {
                    Some(value) => std::env::set_var(name, value),
                    None => std::env::remove_var(name),
                }
            }
        }
    }

    #[test]
    fn tenant_primary_signing_kid_is_stable_per_tenant() {
        assert_eq!(
            tenant_primary_signing_kid("100001"),
            "100001:local-hs256:primary"
        );
    }

    #[test]
    fn encrypted_signing_secret_roundtrip_with_master_secret() {
        let _env_lock = crate::test_env_lock::lock();
        let _env_snapshot = EnvSnapshot::capture(&SIGNING_SECRET_ENV_KEYS);
        std::env::set_var(
            "SDKWORK_IAM_SIGNING_MASTER_SECRET",
            "integration-test-signing-master-secret",
        );
        std::env::remove_var("SDKWORK_IAM_LEGACY_SIGNING_MASTER_SECRETS");
        let plaintext = b"tenant-signing-secret-material";
        let secret_ref = encode_signing_secret_ref(plaintext);
        assert!(secret_ref.starts_with(LEGACY_ENCRYPTED_PREFIX));
        let decoded =
            decode_signing_secret_ref(&secret_ref).expect("decode encrypted signing secret");
        assert_eq!(decoded, plaintext);
    }

    #[test]
    fn database_native_signing_secret_roundtrip_without_master() {
        let _env_lock = crate::test_env_lock::lock();
        let _env_snapshot = EnvSnapshot::capture(&SIGNING_SECRET_ENV_KEYS);
        // Plaintext references are a development-posture allowance only.
        let previous_environment = std::env::var("SDKWORK_IM_ENVIRONMENT").ok();
        std::env::set_var("SDKWORK_IM_ENVIRONMENT", "development");
        std::env::remove_var("SDKWORK_IAM_SIGNING_MASTER_SECRET");
        std::env::remove_var("SDKWORK_IAM_LEGACY_SIGNING_MASTER_SECRETS");
        let plaintext = b"tenant-signing-secret-material";
        let secret_ref = encode_signing_secret_ref(plaintext);
        assert!(!secret_ref.starts_with(LEGACY_ENCRYPTED_PREFIX));
        let decoded = decode_signing_secret_ref(&secret_ref).expect("decode signing secret");
        assert_eq!(decoded, plaintext);
        match previous_environment {
            Some(value) => std::env::set_var("SDKWORK_IM_ENVIRONMENT", value),
            None => std::env::remove_var("SDKWORK_IM_ENVIRONMENT"),
        }
    }

    #[test]
    fn production_without_master_secret_fails_closed() {
        let _env_lock = crate::test_env_lock::lock();
        let _env_snapshot = EnvSnapshot::capture(&SIGNING_SECRET_ENV_KEYS);
        let environment_keys = [
            "SDKWORK_IM_ENVIRONMENT",
            "SDKWORK_ENVIRONMENT",
            "SDKWORK_ENV",
            "SDKWORK_LIFECYCLE_ENVIRONMENT",
            "CRAW_CHAT_ENVIRONMENT",
            "SDKWORK_DEPLOYMENT_MODE",
            "SDKWORK_IM_DEPLOYMENT_MODE",
        ];
        let previous: Vec<(&str, Option<String>)> = environment_keys
            .iter()
            .map(|key| (*key, std::env::var(key).ok()))
            .collect();
        for key in environment_keys {
            std::env::remove_var(key);
        }
        std::env::remove_var("SDKWORK_IAM_SIGNING_MASTER_SECRET");
        std::env::remove_var("SDKWORK_IAM_LEGACY_SIGNING_MASTER_SECRETS");
        let result = try_encode_signing_secret_ref(b"tenant-signing-secret-material");
        assert!(
            result.is_err(),
            "production posture without a master secret must not persist a plaintext signing key"
        );
        for (key, value) in previous {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }

    #[test]
    fn legacy_encrypted_signing_secret_remains_readable() {
        use aes_gcm::aead::{AeadCore, OsRng as AesOsRng};
        let _env_lock = crate::test_env_lock::lock();
        let _env_snapshot = EnvSnapshot::capture(&SIGNING_SECRET_ENV_KEYS);
        let plaintext = b"legacy-encrypted-signing-secret";
        let legacy_master = "integration-test-signing-master-secret";
        std::env::remove_var("SDKWORK_IAM_SIGNING_MASTER_SECRET");
        std::env::set_var("SDKWORK_IAM_LEGACY_SIGNING_MASTER_SECRETS", legacy_master);
        let key = derive_master_key_from_secret(legacy_master).expect("derive key");
        let cipher = Aes256Gcm::new(&key);
        let nonce = Aes256Gcm::generate_nonce(&mut AesOsRng);
        let ciphertext = cipher
            .encrypt(&nonce, plaintext.as_ref())
            .expect("encrypt legacy secret");
        let mut payload = nonce.to_vec();
        payload.extend(ciphertext);
        let secret_ref = format!(
            "{LEGACY_ENCRYPTED_PREFIX}{}",
            URL_SAFE_NO_PAD.encode(payload)
        );
        let decoded = decode_signing_secret_ref(&secret_ref).expect("decode legacy secret");
        assert_eq!(decoded, plaintext);
    }
}
