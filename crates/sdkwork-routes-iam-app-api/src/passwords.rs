use argon2::{Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version};
use password_hash::SaltString;
use rand_core::OsRng;
use serde_json::Value;
use sqlx::{PgPool, Postgres, Row};
use std::sync::{Arc, OnceLock};
use tokio::sync::Semaphore;

use sdkwork_iam_web_adapter::{
    verify_and_consume_messaging_challenge, MessagingVerificationRequest,
    MESSAGING_VERIFICATION_SCENE_LOGIN, MESSAGING_VERIFICATION_SCENE_RESET_PASSWORD,
};

use crate::state::*;
use crate::utils::*;

static PASSWORD_HASH_PERMITS: OnceLock<Arc<Semaphore>> = OnceLock::new();

pub(crate) enum PasswordResetVerificationError {
    InvalidChallenge,
    NotConfigured,
    Storage(String),
}

pub(crate) enum CodeLoginVerificationError {
    InvalidChallenge,
    NotConfigured,
    Storage(String),
}

async fn run_password_cpu_task<T>(task: impl FnOnce() -> T + Send + 'static) -> Option<T>
where
    T: Send + 'static,
{
    let permits = PASSWORD_HASH_PERMITS
        .get_or_init(|| Arc::new(Semaphore::new(32)))
        .clone();
    // Bounded wait: under saturation the caller fails closed (verification
    // returns false / hashing fails) instead of queueing unboundedly behind
    // attacker-driven password work.
    let permit = tokio::time::timeout(std::time::Duration::from_secs(10), permits.acquire_owned())
        .await
        .ok()?
        .ok()?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        task()
    })
    .await
    .ok()
}

/// Explicit Argon2id work factors (OWASP minimum profile): memory 19 MiB,
/// 2 iterations, parallelism 1, 32-byte output. Pinning the parameters
/// prevents silent drift when the argon2 crate changes its defaults and
/// gives login-time rehash a concrete target to upgrade toward.
const PASSWORD_ARGON2_M_COST: u32 = 19_456;
const PASSWORD_ARGON2_T_COST: u32 = 2;
const PASSWORD_ARGON2_P_COST: u32 = 1;
const PASSWORD_ARGON2_OUTPUT_LEN: usize = 32;

fn password_argon2() -> Argon2<'static> {
    let params = Params::new(
        PASSWORD_ARGON2_M_COST,
        PASSWORD_ARGON2_T_COST,
        PASSWORD_ARGON2_P_COST,
        Some(PASSWORD_ARGON2_OUTPUT_LEN),
    )
    .expect("pinned Argon2id parameters are valid");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// True when a stored PHC string is not Argon2id at the pinned work factors
/// and should be transparently upgraded at the next successful login.
pub(crate) fn password_hash_needs_rehash(password_hash: &str) -> bool {
    // PHC form: $argon2id$v=19$m=<kiB>,t=<iters>,p=<lanes>$<salt>$<hash>
    let mut segments = password_hash.split('$');
    let _empty = segments.next();
    if segments.next() != Some(Algorithm::Argon2id.as_str()) {
        return true;
    }
    let _version = segments.next();
    let Some(params) = segments.next() else {
        return true;
    };
    let phc_param = |key: &str| -> Option<u32> {
        for pair in params.split(',') {
            if let Some((name, value)) = pair.split_once('=') {
                if name == key {
                    return value.parse::<u32>().ok();
                }
            }
        }
        None
    };
    let Some(m_cost) = phc_param("m") else {
        return true;
    };
    let Some(t_cost) = phc_param("t") else {
        return true;
    };
    let Some(p_cost) = phc_param("p") else {
        return true;
    };
    m_cost < PASSWORD_ARGON2_M_COST
        || t_cost < PASSWORD_ARGON2_T_COST
        || p_cost < PASSWORD_ARGON2_P_COST
}

// ── Rate limiting ──────────────────────────────────────────────────

// Rate limiting is implemented in `ephemeral.rs` using PostgreSQL-backed artifacts.

const COMMON_PASSWORDS: &[&str] = &[
    "password",
    "password1",
    "password123",
    "87654321",
    "987654321",
    "qwerty123",
    "admin123",
    "letmein1",
    "welcome1",
    "monkey123",
    "abc12345",
    "football1",
    "iloveyou1",
    "trustno1",
    "sunshine1",
    "master123",
    "login123",
    "princess1",
    "qwertyuiop",
    "solo1234",
    "passw0rd",
    "P@ssw0rd",
    "Password1",
    "Admin123",
    "Qwerty123",
];

fn is_common_password(password: &str) -> bool {
    let lower = password.to_ascii_lowercase();
    COMMON_PASSWORDS
        .iter()
        .any(|p| p.eq_ignore_ascii_case(&lower))
}

// ── Password policy ────────────────────────────────────────────────

pub(crate) fn password_is_within_policy(password: &str, config: &LocalIamConfig) -> bool {
    let len = password.chars().count();
    if len < config.password_min_length || len > config.password_max_length {
        return false;
    }
    if crate::is_blank(Some(password)) {
        return false;
    }
    if is_common_password(password) {
        return false;
    }
    if config.password_require_complexity {
        let has_letter = password.chars().any(|c| c.is_alphabetic());
        let has_digit = password.chars().any(|c| c.is_ascii_digit());
        if !has_letter || !has_digit {
            return false;
        }
    }
    true
}

pub(crate) fn password_policy_description(config: &LocalIamConfig) -> String {
    let mut desc = format!(
        "password must be {}-{} characters",
        config.password_min_length, config.password_max_length
    );
    if config.password_require_complexity {
        desc.push_str(" with at least one letter and one digit");
    }
    desc.push_str(" and must not be a commonly used password");
    desc
}

pub(crate) fn is_password_grant(body: &Value) -> bool {
    optional_string(body.get("grantType"))
        .or_else(|| optional_string(body.get("grant_type")))
        .is_some_and(|grant_type| grant_type.eq_ignore_ascii_case("password"))
}

pub(crate) enum PasswordAuthenticationOutcome {
    Authenticated(LocalIamUser),
    AccountLocked,
    InvalidCredentials,
}

fn local_iam_user_from_auth_row(row: &sqlx::postgres::PgRow) -> LocalIamUser {
    LocalIamUser {
        id: row.get(0),
        tenant_id: row.get(1),
        username: row.get(2),
        display_name: row.get(3),
        email: row.get(4),
        phone: row.get(5),
        email_verified: row.get::<i32, _>(6) != 0,
        phone_verified: row.get::<i32, _>(7) != 0,
        last_login_at: row.get(8),
        password_changed_at: row.get(9),
    }
}

pub(crate) async fn finalize_successful_password_login(
    pg: &PgPool,
    user: &LocalIamUser,
    password: &str,
    current_password_hash: &str,
) {
    // Transparent Argon2 parameter upgrade: the caller just proved knowledge
    // of the password, so a hash minted under weaker parameters can be
    // rehashed at the pinned work factors without a password reset.
    if password_hash_needs_rehash(current_password_hash) {
        if let Some(upgraded_hash) = hash_password_async(password.to_owned()).await {
            let _ = sqlx::query(
                "UPDATE iam_credential SET credential_hash = $2, updated_at = $3 \
                 WHERE user_id = $1 AND credential_type = 'password' AND tenant_id = $4 \
                   AND credential_hash = $5",
            )
            .bind(&user.id)
            .bind(&upgraded_hash)
            .bind(current_timestamp_utc())
            .bind(&user.tenant_id)
            .bind(current_password_hash)
            .execute(pg)
            .await;
        }
    }
    let now = current_timestamp_utc();
    let _ = sqlx::query(
        "UPDATE iam_credential SET failed_attempts = 0, locked_until = NULL, last_used_at = $2, updated_at = $3 \
         WHERE user_id = $1 AND credential_type = 'password' AND tenant_id = $4",
    )
    .bind(&user.id)
    .bind(&now)
    .bind(&now)
    .bind(&user.tenant_id)
    .execute(pg)
    .await;
    let _ = sqlx::query(
        "UPDATE iam_user SET last_login_at = $2, updated_at = $3 WHERE id = $1 AND tenant_id = $4",
    )
    .bind(&user.id)
    .bind(&now)
    .bind(&now)
    .bind(&user.tenant_id)
    .execute(pg)
    .await;
}

/// The failure counter a new mistake continues from.
///
/// A credential that still carries a `locked_until` value is either locked (the
/// caller never reaches this point) or its lock just expired. In the expired
/// case the run of attempts restarts at zero: carrying the stale counter
/// forward would re-lock the account on the very first mistake after the window
/// elapsed.
pub(crate) fn failed_attempt_baseline(failed_attempts: i32, had_lock: bool) -> i32 {
    if had_lock {
        0
    } else {
        failed_attempts.max(0)
    }
}

async fn record_failed_password_attempt(
    pg: &PgPool,
    user_id: &str,
    tenant_id: &str,
    account_key: &str,
    failed_attempts: i32,
    config: &LocalIamConfig,
) {
    let now = current_timestamp_utc();
    let new_attempts = failed_attempts + 1;
    let lock = if new_attempts >= config.login_max_attempts as i32 {
        Some(now + chrono::Duration::minutes(i64::from(config.login_lockout_minutes)))
    } else {
        None
    };
    let lock_until_text = lock.as_ref().map(chrono::DateTime::to_rfc3339);
    let _ = sqlx::query(
        "UPDATE iam_credential SET failed_attempts = $2, locked_until = $3, updated_at = $4 \
         WHERE user_id = $1 AND credential_type = 'password' AND tenant_id = $5",
    )
    .bind(user_id)
    .bind(new_attempts)
    .bind(&lock_until_text)
    .bind(&now)
    .bind(tenant_id)
    .execute(pg)
    .await;
    if lock.is_some() {
        crate::security_events::record_account_locked(pg, tenant_id, user_id, account_key).await;
    }
}

/// Records a failed current-password proof (change-password flow) against
/// the same lockout counter as login failures, so a stolen session cannot
/// probe the current password without ever tripping the lock.
pub(crate) async fn record_failed_password_attempt_for_user(
    pg: &PgPool,
    config: &LocalIamConfig,
    user: &LocalIamUser,
    account_key: &str,
) {
    let now = current_timestamp_utc();
    let row = sqlx::query(
        "SELECT failed_attempts, locked_until FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password' AND status = 'active' \
         LIMIT 1",
    )
    .bind(&user.tenant_id)
    .bind(&user.id)
    .fetch_optional(pg)
    .await;
    let Ok(Some(row)) = row else {
        return;
    };
    let failed_attempts: i32 = row.get(0);
    let locked_until = parse_optional_timestamp_from_row(&row, 1);
    if locked_until.is_some_and(|lock_time| lock_time > now) {
        return;
    }
    let baseline = failed_attempt_baseline(failed_attempts, locked_until.is_some());
    record_failed_password_attempt(pg, &user.id, &user.tenant_id, account_key, baseline, config)
        .await;
}

/// Authenticate a user by account (username/email/phone) and password against the database.
pub(crate) async fn authenticate_password(
    pg: &PgPool,
    tenant_id: &str,
    account: &str,
    password: &str,
    config: &LocalIamConfig,
) -> PasswordAuthenticationOutcome {
    let account_key = canonical_identity(account);
    let now = current_timestamp_utc();

    let rows = match sqlx::query(
        "SELECT u.id, u.tenant_id, u.username, u.display_name, u.email, u.phone, \
                u.email_verified, u.phone_verified, u.last_login_at, u.password_changed_at, \
                c.credential_hash, c.failed_attempts, c.locked_until \
         FROM iam_user u \
         JOIN iam_credential c ON c.user_id = u.id AND c.credential_type = 'password' AND c.status = 'active' \
         JOIN iam_tenant_member m ON m.tenant_id = u.tenant_id AND m.user_id = u.id AND m.status = 'active' \
         WHERE u.tenant_id = $1 \
           AND (LOWER(u.username) = $2 OR LOWER(u.email) = $2 OR u.phone = $2) \
           AND u.status = 'active' AND u.is_deleted = 0 \
           AND NULLIF(TRIM(u.tenant_id), '') IS NOT NULL \
         LIMIT $3",
    )
    .bind(tenant_id)
    .bind(&account_key)
    .bind(sdkwork_iam_bootstrap::limits::IAM_PASSWORD_AUTH_USER_ROW_LIMIT + 1)
    .fetch_all(pg)
    .await
    {
        Ok(rows) => rows,
        Err(_) => return PasswordAuthenticationOutcome::InvalidCredentials,
    };

    if rows.is_empty() {
        spend_absent_account_verification(password).await;
        return PasswordAuthenticationOutcome::InvalidCredentials;
    }

    if rows.len() > sdkwork_iam_bootstrap::limits::IAM_PASSWORD_AUTH_USER_ROW_LIMIT as usize {
        spend_absent_account_verification(password).await;
        return PasswordAuthenticationOutcome::InvalidCredentials;
    }

    let mut authenticated_users = Vec::new();
    let mut locked_with_valid_password = false;

    for row in &rows {
        let user = local_iam_user_from_auth_row(row);
        let password_hash: String = row.get(10);
        let failed_attempts: i32 = row.get(11);
        let locked_until = parse_optional_timestamp_from_row(row, 12);

        let lock_active = locked_until.is_some_and(|lock_time| lock_time > now);
        if lock_active {
            if verify_password_async(password_hash.clone(), password.to_owned()).await {
                locked_with_valid_password = true;
            }
            continue;
        }

        // An expired lock starts a new run of attempts. Keeping the stale
        // counter would re-lock the account on the very first mistake after the
        // window elapsed, so a person who once tripped the lockout could never
        // get more than one try per lockout period again.
        let attempt_baseline = failed_attempt_baseline(failed_attempts, locked_until.is_some());

        if !verify_password_async(password_hash.clone(), password.to_owned()).await {
            record_failed_password_attempt(
                pg,
                &user.id,
                &user.tenant_id,
                &account_key,
                attempt_baseline,
                config,
            )
            .await;
            continue;
        }

        authenticated_users.push((user, password_hash));
    }

    match authenticated_users.len() {
        0 => {
            if locked_with_valid_password {
                PasswordAuthenticationOutcome::AccountLocked
            } else {
                PasswordAuthenticationOutcome::InvalidCredentials
            }
        }
        1 => {
            let (user, current_password_hash) = authenticated_users.remove(0);
            finalize_successful_password_login(pg, &user, password, &current_password_hash).await;
            PasswordAuthenticationOutcome::Authenticated(user)
        }
        _ => PasswordAuthenticationOutcome::InvalidCredentials,
    }
}

pub(crate) async fn identity_exists_global(pg: &PgPool, identity: &str) -> Result<bool, String> {
    let identity_key = canonical_identity(identity);
    let row = sqlx::query(
        "SELECT EXISTS(SELECT 1 FROM iam_user WHERE (LOWER(username) = $1 OR LOWER(email) = $1 OR phone = $1) AND status <> 'disabled' AND is_deleted = 0) as exists_flag",
    )
    .bind(&identity_key)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("check identity exists failed: {error}"))?;
    Ok(row.map(|r| r.get::<bool, _>(0)).unwrap_or(false))
}

/// Check whether an identity (username, email, or phone) already exists in the database.
///
/// Every non-deleted account counts, whatever its status: the uniqueness of
/// `iam_user.username`/`email`/`phone` is a storage invariant, so a disabled
/// account's identity is still taken. Ignoring disabled rows here made
/// registration race the unique index and surface a 500 instead of a conflict.
pub(crate) async fn identity_exists(
    pg: &PgPool,
    tenant_id: &str,
    identity: &str,
) -> Result<bool, String> {
    let identity_key = canonical_identity(identity);
    let row = sqlx::query(
        "SELECT EXISTS(SELECT 1 FROM iam_user WHERE tenant_id = $1 AND (LOWER(username) = $2 OR LOWER(email) = $2 OR phone = $2) AND is_deleted = 0) as exists_flag",
    )
    .bind(tenant_id)
    .bind(&identity_key)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("check identity exists failed: {error}"))?;
    Ok(row.map(|r| r.get::<bool, _>(0)).unwrap_or(false))
}

pub(crate) async fn password_reused_in_history(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    password: &str,
    history_count: usize,
) -> Result<bool, String> {
    if history_count == 0 {
        return Ok(false);
    }
    let history_rows: Vec<(String,)> = sqlx::query_as(
        "SELECT password_hash FROM iam_password_history \
         WHERE tenant_id = $1 AND user_id = $2 \
         ORDER BY created_at DESC LIMIT $3",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(history_count as i64)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("check password history failed: {error}"))?;

    for (old_hash,) in history_rows {
        if verify_password_async(old_hash, password.to_owned()).await {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) async fn record_password_history<'e, E>(
    executor: E,
    tenant_id: &str,
    user_id: &str,
    password_hash: &str,
) -> Result<(), String>
where
    E: sqlx::Executor<'e, Database = Postgres>,
{
    let now = current_timestamp_utc();
    sqlx::query(
        "INSERT INTO iam_password_history (id, tenant_id, user_id, password_hash, created_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(uuid::Uuid::now_v7().to_string())
    .bind(tenant_id)
    .bind(user_id)
    .bind(password_hash)
    .bind(now)
    .execute(executor)
    .await
    .map_err(|error| format!("insert password history failed: {error}"))?;
    Ok(())
}

/// Create a user with password credentials in the database.
/// Returns the created user record, or an error string on failure.
pub(crate) async fn set_user_password(
    pg: &PgPool,
    user: &LocalIamUser,
    password: &str,
    config: &LocalIamConfig,
) -> Result<(), String> {
    let password_hash = hash_password_async(password.to_owned())
        .await
        .ok_or_else(|| "hash password failed".to_string())?;
    let now = current_timestamp_utc();
    let email_verified = user.email_verified as i32;
    let tenant_id = &user.tenant_id;

    if password_reused_in_history(
        pg,
        tenant_id,
        &user.id,
        password,
        config.password_history_count,
    )
    .await?
    {
        return Err("password was used recently - choose a different password".to_owned());
    }
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin create password transaction failed: {error}"))?;

    // Insert user — ON CONFLICT DO NOTHING prevents overwriting existing users
    let result = sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, email, phone, \
                email_verified, phone_verified, password_changed_at, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'active', $10, $11) \
         ON CONFLICT (tenant_id, username) DO NOTHING",
    )
    .bind(&user.id).bind(tenant_id).bind(&user.username).bind(&user.display_name)
    .bind(&user.email).bind(&user.phone)
    .bind(email_verified).bind(user.phone_verified as i32)
    .bind(&now).bind(&now).bind(&now)
    .execute(&mut *tx).await
    .map_err(|error| format!("insert user failed: {error}"))?;

    if result.rows_affected() == 0 {
        return Err("account already exists".to_string());
    }

    let credential_id = uuid::Uuid::now_v7().to_string();

    sqlx::query(
        "INSERT INTO iam_credential (id, tenant_id, user_id, credential_type, credential_hash, failed_attempts, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'password', $4, 0, 'active', $5, $6) \
         ON CONFLICT (tenant_id, user_id, credential_type) DO UPDATE SET \
           credential_hash = EXCLUDED.credential_hash, \
           failed_attempts = 0, locked_until = NULL, \
           status = 'active', updated_at = EXCLUDED.updated_at",
    )
    .bind(&credential_id).bind(tenant_id).bind(&user.id)
    .bind(&password_hash).bind(&now).bind(&now)
    .execute(&mut *tx).await
    .map_err(|error| format!("insert credential failed: {error}"))?;

    record_password_history(&mut *tx, tenant_id, &user.id, &password_hash).await?;
    tx.commit()
        .await
        .map_err(|error| format!("commit create password transaction failed: {error}"))?;

    Ok(())
}

/// Synchronous password hashing for contexts where async is unavailable (e.g., bootstrap).
pub(crate) fn hash_password_sync(password: &str) -> Option<String> {
    hash_password(password)
}

pub(crate) fn hash_password(password: &str) -> Option<String> {
    let salt = SaltString::generate(&mut OsRng);
    password_argon2()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .ok()
}

pub(crate) async fn hash_password_async(password: String) -> Option<String> {
    run_password_cpu_task(move || hash_password(&password))
        .await
        .flatten()
}

pub(crate) async fn verify_password_async(password_hash: String, password: String) -> bool {
    run_password_cpu_task(move || verify_password(&password_hash, &password))
        .await
        .unwrap_or(false)
}

pub(crate) fn verify_password(password_hash: &str, password: &str) -> bool {
    PasswordHash::new(password_hash)
        .ok()
        .is_some_and(|parsed_hash| {
            // Verification always honors the parameters embedded in the
            // stored PHC string, so hashes minted under older work factors
            // keep verifying until rehashed.
            password_argon2()
                .verify_password(password.as_bytes(), &parsed_hash)
                .is_ok()
        })
}

/// A hash of a random per-process secret, used to spend the same Argon2 work
/// when no account matched.
///
/// Without it, "unknown account" would answer measurably faster than "wrong
/// password" and let an attacker enumerate valid accounts through response
/// timing. The work factor matches `hash_password`, so both branches cost the
/// same single Argon2 verification. The plaintext is generated from the OS
/// entropy source and never leaves this process, so no known input can ever
/// verify against it.
fn timing_equivalent_password_hash() -> &'static str {
    static DUMMY_HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DUMMY_HASH.get_or_init(|| {
        use rand_core::RngCore;
        let mut secret = [0u8; 32];
        OsRng.fill_bytes(&mut secret);
        let plaintext = secret
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        hash_password(&plaintext)
            // An encoding failure must not reopen the timing gap; a
            // structurally valid fallback still costs one verification.
            .unwrap_or_else(|| {
                "$argon2id$v=19$m=19456,t=2,p=1$c2Rrd29ya3RpbWU$0S8m9oCJ7m6o4m5o9L1oQ3S0oW6Q5T7V8X9Y0Z1a2b3"
                    .to_string()
            })
    })
}

/// Spends one password verification when no credential matched, so the
/// "unknown account" and "wrong password" paths take the same time.
pub(crate) async fn spend_absent_account_verification(password: &str) {
    let _ = verify_password_async(
        timing_equivalent_password_hash().to_string(),
        password.to_owned(),
    )
    .await;
}

pub(crate) fn resolve_registration_username(body: &Value) -> Option<String> {
    optional_string(body.get("username"))
        .or_else(|| optional_string(body.get("email")))
        .or_else(|| optional_string(body.get("phone")))
        .map(|username| canonical_identity(&username))
}

pub(crate) fn resolve_password_reset_account(body: &Value) -> Option<String> {
    optional_string(body.get("account"))
        .or_else(|| optional_string(body.get("username")))
        .or_else(|| optional_string(body.get("email")))
        .or_else(|| optional_string(body.get("phone")))
        .map(|account| canonical_identity(&account))
}

pub(crate) async fn replace_user_password(
    pg: &PgPool,
    config: &LocalIamConfig,
    user_id: &str,
    password: &str,
) -> Result<(), String> {
    let tenant_id: String = sqlx::query_scalar(
        "SELECT tenant_id FROM iam_user WHERE id = $1 AND status = 'active' AND is_deleted = 0",
    )
    .bind(user_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load user tenant for password reset failed: {error}"))?
    .ok_or_else(|| "user not found for password reset".to_string())?;

    if password_reused_in_history(
        pg,
        &tenant_id,
        user_id,
        password,
        config.password_history_count,
    )
    .await?
    {
        return Err("password was used recently — choose a different password".to_string());
    }
    let password_hash = hash_password_async(password.to_owned())
        .await
        .ok_or_else(|| "hash password failed".to_string())?;
    let now = current_timestamp_utc();
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin replace password transaction failed: {error}"))?;
    let credential_result = sqlx::query(
        "UPDATE iam_credential \
         SET credential_hash = $3, failed_attempts = 0, locked_until = NULL, status = 'active', updated_at = $4 \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password'",
    )
    .bind(&tenant_id)
    .bind(user_id)
    .bind(&password_hash)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("update credential failed: {error}"))?;
    if credential_result.rows_affected() != 1 {
        return Err("active password credential not found".to_owned());
    }
    sqlx::query(
        "UPDATE iam_user SET password_changed_at = $3, updated_at = $4 WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(user_id)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("update user password timestamp failed: {error}"))?;
    record_password_history(&mut *tx, &tenant_id, user_id, &password_hash).await?;
    tx.commit()
        .await
        .map_err(|error| format!("commit replace password transaction failed: {error}"))?;
    Ok(())
}

pub(crate) fn read_password(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(crate) fn password_reset_channel_for_account(
    account: &str,
    user: &LocalIamUser,
) -> (&'static str, String) {
    let normalized = canonical_identity(account);
    if user
        .email
        .as_ref()
        .is_some_and(|email| canonical_identity(email) == normalized)
    {
        return ("email", normalized);
    }
    if user
        .phone
        .as_ref()
        .is_some_and(|phone| canonical_identity(phone) == normalized)
    {
        return ("sms", normalized);
    }
    if normalized.contains('@') {
        ("email", normalized)
    } else {
        ("sms", normalized)
    }
}

pub(crate) async fn validate_password_reset_verification(
    pg: &PgPool,
    config: &LocalIamConfig,
    user: &LocalIamUser,
    account: &str,
    code: &str,
) -> Result<(), PasswordResetVerificationError> {
    if sdkwork_iam_web_adapter::messaging_verification_usable(
        pg,
        &user.tenant_id,
        "0",
        fixed_verification_code_allowed(config),
    )
    .await
    {
        let (channel, target) = password_reset_channel_for_account(account, user);
        return verify_and_consume_messaging_challenge(
            pg,
            &MessagingVerificationRequest {
                tenant_id: &user.tenant_id,
                organization_id: "0",
                scene_code: MESSAGING_VERIFICATION_SCENE_RESET_PASSWORD,
                channel,
                target: &target,
                code,
            },
        )
        .await
        .map_err(|error| {
            if error.contains("verification code") {
                PasswordResetVerificationError::InvalidChallenge
            } else {
                PasswordResetVerificationError::Storage(error)
            }
        });
    }

    if fixed_verification_code_allowed(config) {
        let Some(expected_code) = config.dev_fixed_verify_code.as_deref() else {
            return Err(PasswordResetVerificationError::NotConfigured);
        };
        if code != expected_code {
            return Err(PasswordResetVerificationError::InvalidChallenge);
        }
        let reset_key = canonical_identity(&user.username);
        let consumed = crate::ephemeral::consume_password_reset_request(
            pg,
            &user.tenant_id,
            &reset_key,
            &user.username,
            code,
        )
        .await
        .map_err(PasswordResetVerificationError::Storage)?;
        if !consumed {
            return Err(PasswordResetVerificationError::InvalidChallenge);
        }
        return Ok(());
    }

    Err(PasswordResetVerificationError::NotConfigured)
}

/// Resolves the messaging channel for a code-login account, mirroring
/// `password_reset_channel_for_account`: the account's own verified contact
/// wins, otherwise the value shape decides (email vs sms).
pub(crate) fn code_login_channel_for_account(
    account: &str,
    user: &LocalIamUser,
) -> (&'static str, String) {
    password_reset_channel_for_account(account, user)
}

/// Verifies a login verification code against the two supported stores:
///
/// 1. Messaging (production): consumes a `messaging_verification_challenge`
///    row for scene `LOGIN` when the shared store is deployed.
/// 2. Dev fixed code (local/test): compares against
///    `SDKWORK_IAM_DEV_FIXED_VERIFY_CODE` and atomically consumes the
///    `code_login` ephemeral artifact created by `verification_code_requests`
///    (replay protection).
///
/// Callers are responsible for the account→user resolution and the
/// `phone_verified`/`email_verified` check before issuing a session.
pub(crate) async fn verify_code_login(
    pg: &PgPool,
    config: &LocalIamConfig,
    user: &LocalIamUser,
    account: &str,
    code: &str,
) -> Result<(), CodeLoginVerificationError> {
    if sdkwork_iam_web_adapter::messaging_verification_usable(
        pg,
        &user.tenant_id,
        "0",
        fixed_verification_code_allowed(config),
    )
    .await
    {
        let (channel, target) = code_login_channel_for_account(account, user);
        return verify_and_consume_messaging_challenge(
            pg,
            &MessagingVerificationRequest {
                tenant_id: &user.tenant_id,
                organization_id: "0",
                scene_code: MESSAGING_VERIFICATION_SCENE_LOGIN,
                channel,
                target: &target,
                code,
            },
        )
        .await
        .map_err(|error| {
            if error.contains("verification code") {
                CodeLoginVerificationError::InvalidChallenge
            } else {
                CodeLoginVerificationError::Storage(error)
            }
        });
    }

    if fixed_verification_code_allowed(config) {
        let Some(expected_code) = config.dev_fixed_verify_code.as_deref() else {
            return Err(CodeLoginVerificationError::NotConfigured);
        };
        if code != expected_code {
            return Err(CodeLoginVerificationError::InvalidChallenge);
        }
        let account_key = canonical_identity(account);
        let consumed = crate::ephemeral::consume_code_login_request(
            pg,
            &user.tenant_id,
            &account_key,
            &user.username,
            code,
        )
        .await
        .map_err(CodeLoginVerificationError::Storage)?;
        if !consumed {
            return Err(CodeLoginVerificationError::InvalidChallenge);
        }
        return Ok(());
    }

    Err(CodeLoginVerificationError::NotConfigured)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_argon2_parameters_are_explicit_and_legacy_hashes_need_rehash() {
        let hash = hash_password("some-candidate-password").expect("hash password");
        assert!(
            hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "hash must pin Argon2id parameters explicitly: {hash}"
        );
        assert!(!password_hash_needs_rehash(&hash));
        assert!(verify_password(&hash, "some-candidate-password"));

        let legacy_params = Params::new(1024, 1, 1, Some(32)).expect("legacy params");
        let legacy = Argon2::new(Algorithm::Argon2id, Version::V0x13, legacy_params)
            .hash_password(
                b"some-candidate-password",
                &SaltString::generate(&mut OsRng),
            )
            .expect("legacy hash")
            .to_string();
        assert!(password_hash_needs_rehash(&legacy));
        assert!(verify_password(&legacy, "some-candidate-password"));
    }

    #[test]
    fn timing_equalizer_hash_is_a_real_argon2_verification_target() {
        let hash = timing_equivalent_password_hash();
        // It must parse as a password hash, otherwise `verify_password_async`
        // would return early and reintroduce the timing gap it exists to close.
        assert!(PasswordHash::new(hash).is_ok());
        // The plaintext is process-local random entropy, so no candidate can
        // authenticate against it.
        assert!(!verify_password(hash, ""));
        assert!(!verify_password(
            hash,
            "sdkwork-iam-timing-equalizer-not-a-user-password"
        ));
        assert!(!verify_password(hash, "any-candidate-password"));
    }

    #[test]
    fn timing_equalizer_hash_is_computed_once() {
        let first = timing_equivalent_password_hash();
        let second = timing_equivalent_password_hash();
        assert_eq!(first.as_ptr(), second.as_ptr());
    }

    #[test]
    fn expired_lockout_starts_a_fresh_run_of_attempts() {
        // No lock: the counter keeps accumulating.
        assert_eq!(failed_attempt_baseline(0, false), 0);
        assert_eq!(failed_attempt_baseline(2, false), 2);
        // An expired lock resets the run, so the next mistake is the first one
        // and does not immediately re-lock the account.
        assert_eq!(failed_attempt_baseline(5, true), 0);
        assert_eq!(failed_attempt_baseline(99, true), 0);
        // Defensive: a negative counter cannot lower the threshold.
        assert_eq!(failed_attempt_baseline(-3, false), 0);
    }

    /// The credential lookup must keep joining the ACTIVE tenant membership.
    ///
    /// Without that join an account whose password verifies still lands in the
    /// "no rows" branch and is answered with the uniform invalid-credentials
    /// error — the state an operator-created member fell into when its
    /// `iam_tenant_member` row was never written. The gate lives in this query,
    /// so the query is the thing to pin.
    #[test]
    fn credential_lookup_requires_an_active_tenant_membership() {
        let source = include_str!("passwords.rs");
        let lookup = source
            .split_once("pub(crate) async fn authenticate_password(")
            .expect("password authentication")
            .1
            .split_once("pub(crate)")
            .map(|(body, _)| body)
            .unwrap_or_default();
        assert!(
            lookup.contains("JOIN iam_credential c ON c.user_id = u.id")
                && lookup.contains("c.credential_type = 'password' AND c.status = 'active'"),
            "authentication must join the active password credential"
        );
        assert!(
            lookup.contains(
                "JOIN iam_tenant_member m ON m.tenant_id = u.tenant_id \
                             AND m.user_id = u.id AND m.status = 'active'"
            ),
            "authentication must join the ACTIVE tenant membership, \
             otherwise an operator-created account cannot sign in"
        );
        assert!(
            lookup.contains("u.status = 'active' AND u.is_deleted = 0"),
            "authentication must join only live accounts"
        );
    }
}
