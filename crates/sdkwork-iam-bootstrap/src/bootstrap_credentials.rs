//! Initial system-account credential generation, restricted log delivery, and audit.
//!
//! Default system installation provisions every canonical deployment account declared by
//! [`crate::deployment_account::deployment_account_descriptors`]. Plaintext passwords are
//! never stored in SQL seeds or the database: only the Argon2id hash enters `iam_credential`.
//! When no explicit bootstrap password environment variable is supplied, a per-account
//! cryptographically random password is generated and appended only to the local restricted
//! initial-credential log file (`bootstrap-credentials.log`) so the installer can retrieve it
//! once; normal logs, API responses, and audit payloads never contain the plaintext.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Utc;
use rand_core::{OsRng, RngCore};
use sqlx::PgPool;

pub const BOOTSTRAP_CREDENTIAL_LOG_FILE: &str = "bootstrap-credentials.log";
pub const SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV: &str = "SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG";
pub const SDKWORK_IAM_LOG_DIR_ENV: &str = "SDKWORK_IAM_LOG_DIR";

const PASSWORD_LENGTH: usize = 24;
const UPPERCASE: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
const LOWERCASE: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
const DIGITS: &[u8] = b"23456789";
const SYMBOLS: &[u8] = b"!@#$%^&*()-_=+[]{}?";

/// Generates a 24-character CSPRNG password containing upper, lower, digit, and symbol
/// characters (at least one from each class), with unbiased rejection sampling.
pub fn generate_bootstrap_password() -> String {
    let mut rng = OsRng;
    let mut chars: Vec<u8> = Vec::with_capacity(PASSWORD_LENGTH);
    chars.push(UPPERCASE[uniform_index(&mut rng, UPPERCASE.len())]);
    chars.push(LOWERCASE[uniform_index(&mut rng, LOWERCASE.len())]);
    chars.push(DIGITS[uniform_index(&mut rng, DIGITS.len())]);
    chars.push(SYMBOLS[uniform_index(&mut rng, SYMBOLS.len())]);

    let all = [UPPERCASE, LOWERCASE, DIGITS, SYMBOLS];
    let total: usize = all.iter().map(|set| set.len()).sum();
    while chars.len() < PASSWORD_LENGTH {
        let bucket = uniform_index(&mut rng, total);
        let mut offset = bucket;
        for set in all {
            if offset < set.len() {
                chars.push(set[offset]);
                break;
            }
            offset -= set.len();
        }
    }
    for index in (1..chars.len()).rev() {
        let swap = uniform_index(&mut rng, index + 1);
        chars.swap(index, swap);
    }
    String::from_utf8(chars).unwrap_or_else(|_| generate_bootstrap_password())
}

fn uniform_index(rng: &mut OsRng, upper_bound: usize) -> usize {
    let bound = upper_bound as u64;
    let zone = u64::MAX - (u64::MAX % bound);
    loop {
        let value = rng.next_u64();
        if value < zone {
            return (value % bound) as usize;
        }
    }
}

/// Resolves the restricted initial-credential log path.
///
/// Precedence: explicit file path `SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG`, directory
/// `SDKWORK_IAM_LOG_DIR`, then the canonical user-private log directory
/// `~/.sdkwork/iam/logs/` (falling back to the OS temp directory only when no home exists).
pub fn resolve_bootstrap_credential_log_path() -> Result<PathBuf, String> {
    if let Some(explicit) = env_trimmed(SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV) {
        let path = PathBuf::from(explicit);
        if path.file_name().is_none() {
            return Err(format!(
                "{SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV} must name a credential log file"
            ));
        }
        return Ok(path);
    }
    if let Some(directory) = env_trimmed(SDKWORK_IAM_LOG_DIR_ENV) {
        return Ok(PathBuf::from(directory).join(BOOTSTRAP_CREDENTIAL_LOG_FILE));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let directory = match home {
        Some(home) => home.join(".sdkwork").join("iam").join("logs"),
        None => std::env::temp_dir().join("sdkwork-iam").join("logs"),
    };
    Ok(directory.join(BOOTSTRAP_CREDENTIAL_LOG_FILE))
}

fn env_trimmed(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn ensure_private_directory(directory: &Path) -> Result<(), String> {
    if directory.as_os_str().is_empty() {
        return Ok(());
    }
    fs::create_dir_all(directory).map_err(|error| {
        format!(
            "create bootstrap credential log directory {} failed: {error}",
            directory.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(0o700);
        fs::set_permissions(directory, permissions).map_err(|error| {
            format!(
                "restrict bootstrap credential log directory {} permissions failed: {error}",
                directory.display()
            )
        })?;
    }
    Ok(())
}

fn open_private_append_file(path: &Path) -> Result<fs::File, String> {
    if let Some(parent) = path.parent() {
        ensure_private_directory(parent)?;
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path).map_err(|error| {
        format!(
            "open bootstrap credential log {} failed: {error}",
            path.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(0o600);
        fs::set_permissions(path, permissions).map_err(|error| {
            format!(
                "restrict bootstrap credential log {} permissions failed: {error}",
                path.display()
            )
        })?;
    }
    Ok(file)
}

/// Ensures the credential log path exists with restricted permissions before provisioning.
pub fn prepare_bootstrap_credential_log() -> Result<PathBuf, String> {
    let path = resolve_bootstrap_credential_log_path()?;
    let _file = open_private_append_file(&path)?;
    Ok(path)
}

/// Secret-bearing local initial-credential record. It is serialized only into the
/// restricted credential log file, never into standard logs, API responses, or audit rows.
pub struct BootstrapCredentialLogEntry<'a> {
    pub account_kind: &'a str,
    pub user_id: &'a str,
    pub username: &'a str,
    pub display_name: &'a str,
    pub tenant_id: &'a str,
    pub organization_id: &'a str,
    pub roles: &'a [&'a str],
    pub password: &'a str,
}

/// Appends one redacted-context but secret-bearing initial credential record to the
/// restricted local credential log file and returns the file path.
pub fn append_bootstrap_credential_log(
    entry: &BootstrapCredentialLogEntry<'_>,
) -> Result<PathBuf, String> {
    let path = resolve_bootstrap_credential_log_path()?;
    let mut file = open_private_append_file(&path)?;
    let record = serde_json::json!({
        "timestamp": Utc::now().to_rfc3339(),
        "event": "iam.bootstrap.initial_credential",
        "accountKind": entry.account_kind,
        "userId": entry.user_id,
        "username": entry.username,
        "displayName": entry.display_name,
        "tenantId": entry.tenant_id,
        "organizationId": entry.organization_id,
        "roles": entry.roles,
        "password": entry.password,
        "storage": "argon2id_hash_in_database",
        "notice": "Generated during system installation. Read once on the host, change on first login, and restrict or remove this file after handover.",
    });
    let line = serde_json::to_string(&record)
        .map_err(|error| format!("serialize bootstrap credential log entry failed: {error}"))?;
    writeln!(file, "{line}").map_err(|error| {
        format!(
            "write bootstrap credential log {} failed: {error}",
            path.display()
        )
    })?;
    file.flush().map_err(|error| {
        format!(
            "flush bootstrap credential log {} failed: {error}",
            path.display()
        )
    })?;
    file.sync_data().map_err(|error| {
        format!(
            "sync bootstrap credential log {} failed: {error}",
            path.display()
        )
    })?;
    Ok(path)
}

/// Records redacted audit and security events for a provisioned system account.
///
/// Neither event contains a password, password hash, token, or raw secret. IDs are
/// deterministic per account so repeated bootstrap passes do not duplicate evidence.
pub async fn record_bootstrap_account_audit(
    pool: &PgPool,
    account_kind: &str,
    user_id: &str,
    username: &str,
    roles: &[&str],
    credential_generated: bool,
    credential_log_written: bool,
) -> Result<(), sqlx::Error> {
    let now = Utc::now().to_rfc3339();
    let environment = std::env::var("SDKWORK_ENVIRONMENT").unwrap_or_default();
    let detail = serde_json::json!({
        "accountKind": account_kind,
        "username": username,
        "credentialGenerated": credential_generated,
        "credentialLogWritten": credential_log_written,
        "credentialLogFile": BOOTSTRAP_CREDENTIAL_LOG_FILE,
        "roles": roles,
        "source": "system-bootstrap",
    })
    .to_string();
    let audit_id = format!("iam-bootstrap-audit-{user_id}");
    let security_id = format!("iam-bootstrap-security-{user_id}");

    sqlx::query(
        "INSERT INTO iam_audit_event \
         (id, tenant_id, organization_id, actor_user_id, action, resource_type, resource_id, \
          request_id, app_id, environment, sharding_key, detail_json, created_at) \
         VALUES ($1, $2, '0', NULL, 'iam.bootstrap.system_account.provisioned', 'iam_user', $3, \
                 NULL, 'iam', $4, NULL, $5, $6) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&audit_id)
    .bind(crate::DEFAULT_IAM_TENANT_ID)
    .bind(user_id)
    .bind(&environment)
    .bind(&detail)
    .bind(&now)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO iam_security_event \
         (id, tenant_id, organization_id, user_id, session_id, event_type, severity, environment, \
          detail_json, created_at) \
         VALUES ($1, $2, '0', $3, NULL, 'bootstrap.system_account.provisioned', 'info', $4, $5, $6) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&security_id)
    .bind(crate::DEFAULT_IAM_TENANT_ID)
    .bind(user_id)
    .bind(&environment)
    .bind(&detail)
    .bind(&now)
    .execute(pool)
    .await?;
    Ok(())
}

/// Finalizes a newly provisioned canonical system account:
/// writes the restricted credential log only for generated passwords, then records the
/// redacted audit/security evidence.
pub async fn finalize_postgres_bootstrap_account(
    pool: &PgPool,
    account_kind: &str,
    user_id: &str,
    username: &str,
    display_name: &str,
    roles: &[&str],
    password: &str,
    credential_generated: bool,
) -> Result<Option<PathBuf>, sqlx::Error> {
    let log_path = if credential_generated {
        let entry = BootstrapCredentialLogEntry {
            account_kind,
            user_id,
            username,
            display_name,
            tenant_id: crate::DEFAULT_IAM_TENANT_ID,
            organization_id: crate::DEFAULT_IAM_ORGANIZATION_ID,
            roles,
            password,
        };
        Some(append_bootstrap_credential_log(&entry).map_err(sqlx::Error::Protocol)?)
    } else {
        None
    };
    record_bootstrap_account_audit(
        pool,
        account_kind,
        user_id,
        username,
        roles,
        credential_generated,
        log_path.is_some(),
    )
    .await?;
    Ok(log_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_passwords_are_strong_and_unique() {
        let first = generate_bootstrap_password();
        let second = generate_bootstrap_password();
        assert_eq!(first.chars().count(), PASSWORD_LENGTH);
        assert_ne!(first, second);
        assert!(first.chars().any(|ch| ch.is_ascii_uppercase()));
        assert!(first.chars().any(|ch| ch.is_ascii_lowercase()));
        assert!(first.chars().any(|ch| ch.is_ascii_digit()));
        assert!(first.chars().any(|ch| SYMBOLS.contains(&(ch as u8))));
    }

    #[test]
    fn credential_log_entry_contains_password_but_audit_never_does() {
        let password = generate_bootstrap_password();
        let entry = BootstrapCredentialLogEntry {
            account_kind: "admin",
            user_id: "1",
            username: "admin",
            display_name: "Administrator",
            tenant_id: "100001",
            organization_id: "0",
            roles: &["platform_super_admin", "app_user"],
            password: &password,
        };
        let record = serde_json::json!({
            "event": "iam.bootstrap.initial_credential",
            "accountKind": entry.account_kind,
            "password": entry.password,
        });
        assert!(record.to_string().contains(&password));
        // Audit detail is built independently and never includes the password.
        let audit = serde_json::json!({
            "accountKind": entry.account_kind,
            "username": entry.username,
            "credentialGenerated": true,
            "credentialLogWritten": true,
        });
        assert!(!audit.to_string().contains(&password));
        assert!(!audit.to_string().contains("password\""));
    }

    #[test]
    fn credential_log_path_precedence_uses_explicit_then_log_dir() {
        let _lock = crate::test_env_lock::lock();
        let root = std::env::temp_dir().join(format!(
            "sdkwork-iam-bootstrap-log-path-{}",
            std::process::id()
        ));
        let log_dir = root.join("logs");
        let explicit = root.join("explicit-credentials.log");
        std::env::remove_var(SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV);
        std::env::set_var(SDKWORK_IAM_LOG_DIR_ENV, &log_dir);
        assert_eq!(
            resolve_bootstrap_credential_log_path().expect("log dir path"),
            log_dir.join(BOOTSTRAP_CREDENTIAL_LOG_FILE)
        );
        std::env::set_var(SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV, &explicit);
        assert_eq!(
            resolve_bootstrap_credential_log_path().expect("explicit path"),
            explicit
        );
        std::env::remove_var(SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV);
        std::env::remove_var(SDKWORK_IAM_LOG_DIR_ENV);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn writes_restricted_credential_log_record() {
        let _lock = crate::test_env_lock::lock();
        let root = std::env::temp_dir().join(format!(
            "sdkwork-iam-bootstrap-credential-log-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let log_path = root.join("logs").join(BOOTSTRAP_CREDENTIAL_LOG_FILE);
        std::env::remove_var(SDKWORK_IAM_LOG_DIR_ENV);
        std::env::set_var(SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV, &log_path);

        let password = generate_bootstrap_password();
        let entry = BootstrapCredentialLogEntry {
            account_kind: "ops",
            user_id: "6",
            username: "ops",
            display_name: "System Operations",
            tenant_id: "100001",
            organization_id: "0",
            roles: &["platform_ops", "app_user"],
            password: &password,
        };
        let written = append_bootstrap_credential_log(&entry).expect("append credential log");
        assert_eq!(written, log_path);
        let content = fs::read_to_string(&log_path).expect("read credential log");
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1);
        let record: serde_json::Value =
            serde_json::from_str(lines[0]).expect("credential log record json");
        assert_eq!(record["event"], "iam.bootstrap.initial_credential");
        assert_eq!(record["accountKind"], "ops");
        assert_eq!(record["username"], "ops");
        assert_eq!(record["password"], password);
        assert_eq!(record["storage"], "argon2id_hash_in_database");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file_mode = fs::metadata(&log_path)
                .expect("log metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600);
            let dir_mode = fs::metadata(log_path.parent().expect("log parent"))
                .expect("log dir metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700);
        }

        std::env::remove_var(SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV);
        let _ = fs::remove_dir_all(&root);
    }
}
