//! Deployment-time account administration for embedded IAM databases.
//!
//! The bootstrap seeds create the canonical subjects during first initialization. This
//! module adds explicit, developer-invoked commands for the same subjects — create an
//! account, reset its password and inspect its state — without running the whole module
//! seed pipeline. Account kinds are declared once in [`deployment_account_descriptors`];
//! adding a future subject (for example a billing administrator) means appending a
//! descriptor and its binding profile, not copying SQL into every deployment host.

use argon2::password_hash::{PasswordHash, PasswordVerifier};
use argon2::Argon2;
use chrono::Utc;
use sqlx::PgPool;

use crate::bootstrap_account::{
    bootstrap_credential_id, bootstrap_member_membership_id, bootstrap_member_tenant_member_id,
    bootstrap_owner_membership_id, bootstrap_tenant_member_id,
    ensure_postgres_bootstrap_developer_role_bindings,
    ensure_postgres_bootstrap_manager_role_bindings,
    ensure_postgres_bootstrap_publisher_role_bindings, ensure_postgres_bootstrap_role_bindings,
    ensure_postgres_bootstrap_tenant_role_codes, hash_password,
    retire_postgres_legacy_manager_tenant_org_admin_binding,
};
use crate::{DEFAULT_IAM_ORGANIZATION_ID, DEFAULT_IAM_TENANT_ID};
use sdkwork_iam_context_service::{
    APP_USER_ROLE_CODE, OPEN_PLATFORM_DEVELOPER_ROLE_CODE, PLATFORM_CONTENT_OPERATOR_ROLE_CODE,
    PLATFORM_FINANCE_ROLE_CODE, PLATFORM_OPS_ROLE_CODE,
};

/// Environment variable carrying the new password for `--account-create` and
/// `--account-set-password`. It is intentionally not an argv option: process listings,
/// shell history and container inspect output must never capture a password.
pub const DEPLOYMENT_ACCOUNT_PASSWORD_ENV: &str = "SDKWORK_DEPLOY_ACCOUNT_PASSWORD";

/// Canonical subjects a deployment may manage. New account types append to this enum
/// and to [`deployment_account_descriptors`]; callers never hard-code a username.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeploymentAccountBinding {
    Administrator,
    Manager,
    Developer,
    OpenDeveloper,
    Ops,
    Finance,
    ContentOperator,
    Publisher,
}

#[derive(Debug, Clone, Copy)]
pub struct DeploymentAccountDescriptor {
    pub kind: &'static str,
    pub user_id: &'static str,
    pub username: &'static str,
    pub display_name: &'static str,
    pub email: &'static str,
    pub tenant_member_kind: &'static str,
    pub organization_membership_kind: &'static str,
    pub binding: DeploymentAccountBinding,
}

/// The single registry of canonical deployment accounts.
pub fn deployment_account_descriptors() -> &'static [DeploymentAccountDescriptor] {
    &[
        DeploymentAccountDescriptor {
            kind: "admin",
            user_id: "1",
            username: "admin",
            display_name: "Administrator",
            email: "admin@sdkwork.com",
            tenant_member_kind: "owner",
            organization_membership_kind: "owner",
            binding: DeploymentAccountBinding::Administrator,
        },
        DeploymentAccountDescriptor {
            kind: "manager",
            user_id: "2",
            username: "manager",
            display_name: "Manager",
            email: "manager@sdkwork.com",
            tenant_member_kind: "member",
            organization_membership_kind: "member",
            binding: DeploymentAccountBinding::Manager,
        },
        DeploymentAccountDescriptor {
            kind: "developer",
            user_id: "3",
            username: "developer",
            display_name: "System Developer",
            email: "developer@sdkwork.com",
            tenant_member_kind: "member",
            organization_membership_kind: "member",
            binding: DeploymentAccountBinding::Developer,
        },
        DeploymentAccountDescriptor {
            kind: "publisher",
            user_id: "4",
            username: "publisher",
            display_name: "App Publisher",
            email: "publisher@sdkwork.com",
            tenant_member_kind: "member",
            organization_membership_kind: "member",
            binding: DeploymentAccountBinding::Publisher,
        },
        DeploymentAccountDescriptor {
            kind: "open_developer",
            user_id: "5",
            username: "open_developer",
            display_name: "Open Platform Developer",
            email: "open_developer@sdkwork.com",
            tenant_member_kind: "member",
            organization_membership_kind: "member",
            binding: DeploymentAccountBinding::OpenDeveloper,
        },
        DeploymentAccountDescriptor {
            kind: "ops",
            user_id: "6",
            username: "ops",
            display_name: "System Operations",
            email: "ops@sdkwork.com",
            tenant_member_kind: "member",
            organization_membership_kind: "member",
            binding: DeploymentAccountBinding::Ops,
        },
        DeploymentAccountDescriptor {
            kind: "finance",
            user_id: "7",
            username: "finance",
            display_name: "Finance Operator",
            email: "finance@sdkwork.com",
            tenant_member_kind: "member",
            organization_membership_kind: "member",
            binding: DeploymentAccountBinding::Finance,
        },
        DeploymentAccountDescriptor {
            kind: "content_operator",
            user_id: "8",
            username: "content_operator",
            display_name: "Content Operator",
            email: "content_operator@sdkwork.com",
            tenant_member_kind: "member",
            organization_membership_kind: "member",
            binding: DeploymentAccountBinding::ContentOperator,
        },
    ]
}

pub fn resolve_deployment_account(kind: &str) -> Option<&'static DeploymentAccountDescriptor> {
    let normalized = kind.trim().to_ascii_lowercase();
    deployment_account_descriptors()
        .iter()
        .find(|descriptor| descriptor.kind == normalized)
}

#[derive(Debug)]
pub enum DeploymentAccountError {
    UnknownAccount(String),
    PasswordTooShort { minimum: usize },
    AccountAlreadyExists { username: &'static str },
    AccountNotFound { username: &'static str },
    PasswordVerificationFailed { username: &'static str },
    RoleBinding(String),
    Database(sqlx::Error),
}

impl std::fmt::Display for DeploymentAccountError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownAccount(kind) => {
                let known = deployment_account_descriptors()
                    .iter()
                    .map(|descriptor| descriptor.kind)
                    .collect::<Vec<_>>()
                    .join(", ");
                write!(formatter, "unknown deployment account kind '{kind}' (known: {known})")
            }
            Self::PasswordTooShort { minimum } => {
                write!(formatter, "the deployment account password must be at least {minimum} characters")
            }
            Self::AccountAlreadyExists { username } => {
                write!(formatter, "deployment account '{username}' already exists; use --account-set-password to change its password")
            }
            Self::AccountNotFound { username } => {
                write!(formatter, "deployment account '{username}' does not exist; use --account-create first")
            }
            Self::PasswordVerificationFailed { username } => write!(
                formatter,
                "stored password credential for deployment account '{username}' did not verify after the update"
            ),
            Self::RoleBinding(message) => write!(formatter, "role binding failed: {message}"),
            Self::Database(error) => write!(formatter, "deployment account database operation failed: {error}"),
        }
    }
}

impl std::error::Error for DeploymentAccountError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            _ => None,
        }
    }
}

impl From<sqlx::Error> for DeploymentAccountError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeploymentAccountCreateOutcome {
    Created,
    AlreadyExists,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeploymentAccountStatus {
    pub kind: &'static str,
    pub username: &'static str,
    pub user_id: Option<String>,
    pub has_password: bool,
}

fn validate_password(password: &str) -> Result<(), DeploymentAccountError> {
    if password.chars().count() < 8 {
        return Err(DeploymentAccountError::PasswordTooShort { minimum: 8 });
    }
    Ok(())
}

/// Creates a canonical deployment account and its memberships/roles when it is missing.
///
/// An already-complete account is never silently password-rotated; the caller must use
/// [`reset_postgres_deployment_account_password`] for an explicit password change.
pub async fn ensure_postgres_deployment_account(
    pool: &PgPool,
    kind: &str,
    password: &str,
) -> Result<DeploymentAccountCreateOutcome, DeploymentAccountError> {
    let descriptor = resolve_deployment_account(kind)
        .ok_or_else(|| DeploymentAccountError::UnknownAccount(kind.to_owned()))?;
    validate_password(password)?;

    let existing: Option<(String,)> = sqlx::query_as(
        "SELECT u.id::text FROM iam_user u \
         JOIN iam_credential c ON c.tenant_id = u.tenant_id AND c.user_id = u.id \
           AND c.credential_type = 'password' \
         WHERE u.tenant_id = $1 AND u.username = $2 AND u.is_deleted = 0 \
         LIMIT 1",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(descriptor.username)
    .fetch_optional(pool)
    .await?;
    if existing.is_some() {
        return Ok(DeploymentAccountCreateOutcome::AlreadyExists);
    }

    let now = Utc::now();
    crate::upsert_postgres_standard_roles(pool, DEFAULT_IAM_TENANT_ID).await?;
    let requested_user_id: String = if let Some(existing_user_id) = sqlx::query_scalar(
        "SELECT id::text FROM iam_user WHERE tenant_id = $1 AND username = $2 LIMIT 1",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(descriptor.username)
    .fetch_optional(pool)
    .await?
    {
        existing_user_id
    } else {
        let canonical_id_in_use: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM iam_user WHERE id = $1)")
                .bind(descriptor.user_id)
                .fetch_one(pool)
                .await?;
        if canonical_id_in_use {
            crate::new_iam_user_id()
        } else {
            descriptor.user_id.to_owned()
        }
    };

    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, email, phone, \
         email_verified, phone_verified, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, NULL, 1, 0, 'active', 0, $6, $6) \
         ON CONFLICT (tenant_id, username) DO UPDATE SET \
           display_name = EXCLUDED.display_name, email = EXCLUDED.email, \
           status = 'active', is_deleted = 0, updated_at = EXCLUDED.updated_at",
    )
    .bind(&requested_user_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(descriptor.username)
    .bind(descriptor.display_name)
    .bind(descriptor.email)
    .bind(now)
    .execute(pool)
    .await?;

    // The username may already have been provisioned under a different user id. Use the
    // persisted id for credentials, memberships and role bindings so the account stays
    // referentially consistent with IAM's own rows.
    let actual_user_id: String = sqlx::query_scalar(
        "SELECT id::text FROM iam_user WHERE tenant_id = $1 AND username = $2 AND is_deleted = 0",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(descriptor.username)
    .fetch_one(pool)
    .await?;

    let owner_style = matches!(descriptor.binding, DeploymentAccountBinding::Administrator);
    let tenant_member_id = if owner_style {
        bootstrap_tenant_member_id(&actual_user_id)
    } else {
        bootstrap_member_tenant_member_id(&actual_user_id)
    };
    let organization_membership_id = if owner_style {
        bootstrap_owner_membership_id(&actual_user_id)
    } else {
        bootstrap_member_membership_id(&actual_user_id)
    };

    sqlx::query(
        "INSERT INTO iam_credential (id, tenant_id, user_id, credential_type, credential_hash, \
         failed_attempts, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'password', $4, 0, 'active', $5, $5) \
         ON CONFLICT (tenant_id, user_id, credential_type) DO UPDATE SET \
           credential_hash = EXCLUDED.credential_hash, failed_attempts = 0, \
           locked_until = NULL, status = 'active', updated_at = EXCLUDED.updated_at",
    )
    .bind(bootstrap_credential_id(&actual_user_id))
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&actual_user_id)
    .bind(hash_password(password))
    .bind(now)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO iam_tenant_member (id, tenant_id, user_id, member_kind, status, joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'active', $5, $5, $5) \
         ON CONFLICT (tenant_id, user_id, member_kind) DO UPDATE SET \
           status = 'active', updated_at = EXCLUDED.updated_at",
    )
    .bind(&tenant_member_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&actual_user_id)
    .bind(descriptor.tenant_member_kind)
    .bind(now)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO iam_organization_membership (id, tenant_id, organization_id, user_id, \
         membership_kind, is_primary, status, joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 1, 'active', $6, $6, $6) \
         ON CONFLICT (tenant_id, organization_id, user_id, membership_kind) DO UPDATE SET \
           status = 'active', is_primary = 1, updated_at = EXCLUDED.updated_at",
    )
    .bind(&organization_membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(&actual_user_id)
    .bind(descriptor.organization_membership_kind)
    .bind(now)
    .execute(pool)
    .await?;

    match descriptor.binding {
        DeploymentAccountBinding::Administrator => {
            ensure_postgres_bootstrap_role_bindings(
                pool,
                DEFAULT_IAM_TENANT_ID,
                DEFAULT_IAM_ORGANIZATION_ID,
                &organization_membership_id,
                &actual_user_id,
                &now,
            )
            .await
        }
        DeploymentAccountBinding::Manager => {
            retire_postgres_legacy_manager_tenant_org_admin_binding(
                pool,
                DEFAULT_IAM_TENANT_ID,
                &actual_user_id,
                &now,
            )
            .await
            .map_err(|error| DeploymentAccountError::RoleBinding(error.to_string()))?;
            ensure_postgres_bootstrap_manager_role_bindings(
                pool,
                DEFAULT_IAM_TENANT_ID,
                DEFAULT_IAM_ORGANIZATION_ID,
                &organization_membership_id,
                &actual_user_id,
                &now,
            )
            .await
        }
        DeploymentAccountBinding::Developer => {
            ensure_postgres_bootstrap_developer_role_bindings(
                pool,
                DEFAULT_IAM_TENANT_ID,
                &actual_user_id,
                &now,
            )
            .await
        }
        DeploymentAccountBinding::OpenDeveloper => {
            ensure_postgres_bootstrap_tenant_role_codes(
                pool,
                DEFAULT_IAM_TENANT_ID,
                &actual_user_id,
                &[OPEN_PLATFORM_DEVELOPER_ROLE_CODE, APP_USER_ROLE_CODE],
                &now,
            )
            .await
        }
        DeploymentAccountBinding::Ops => {
            ensure_postgres_bootstrap_tenant_role_codes(
                pool,
                DEFAULT_IAM_TENANT_ID,
                &actual_user_id,
                &[PLATFORM_OPS_ROLE_CODE, APP_USER_ROLE_CODE],
                &now,
            )
            .await
        }
        DeploymentAccountBinding::Finance => {
            ensure_postgres_bootstrap_tenant_role_codes(
                pool,
                DEFAULT_IAM_TENANT_ID,
                &actual_user_id,
                &[PLATFORM_FINANCE_ROLE_CODE, APP_USER_ROLE_CODE],
                &now,
            )
            .await
        }
        DeploymentAccountBinding::ContentOperator => {
            ensure_postgres_bootstrap_tenant_role_codes(
                pool,
                DEFAULT_IAM_TENANT_ID,
                &actual_user_id,
                &[PLATFORM_CONTENT_OPERATOR_ROLE_CODE, APP_USER_ROLE_CODE],
                &now,
            )
            .await
        }
        DeploymentAccountBinding::Publisher => {
            ensure_postgres_bootstrap_publisher_role_bindings(
                pool,
                DEFAULT_IAM_TENANT_ID,
                &actual_user_id,
                &now,
            )
            .await
        }
    }
    .map_err(DeploymentAccountError::RoleBinding)?;

    // Re-read and verify the stored PHC string so a reported success already proves the
    // credential can be verified with IAM's Argon2id parameters.
    verify_stored_password(pool, descriptor, &actual_user_id, password).await?;
    Ok(DeploymentAccountCreateOutcome::Created)
}

/// Changes an existing account's password, clears failed-attempt and lockout state and
/// proves the stored credential verifies. It never creates a user, membership or role.
pub async fn reset_postgres_deployment_account_password(
    pool: &PgPool,
    kind: &str,
    password: &str,
) -> Result<(), DeploymentAccountError> {
    let descriptor = resolve_deployment_account(kind)
        .ok_or_else(|| DeploymentAccountError::UnknownAccount(kind.to_owned()))?;
    validate_password(password)?;

    let user_id: Option<String> = sqlx::query_scalar(
        "SELECT id::text FROM iam_user WHERE tenant_id = $1 AND username = $2 AND is_deleted = 0",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(descriptor.username)
    .fetch_optional(pool)
    .await?;
    let user_id = user_id.ok_or(DeploymentAccountError::AccountNotFound {
        username: descriptor.username,
    })?;

    let now = Utc::now();
    sqlx::query(
        "INSERT INTO iam_credential (id, tenant_id, user_id, credential_type, credential_hash, \
         failed_attempts, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'password', $4, 0, 'active', $5, $5) \
         ON CONFLICT (tenant_id, user_id, credential_type) DO UPDATE SET \
           credential_hash = EXCLUDED.credential_hash, failed_attempts = 0, \
           locked_until = NULL, status = 'active', updated_at = EXCLUDED.updated_at",
    )
    .bind(bootstrap_credential_id(&user_id))
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&user_id)
    .bind(hash_password(password))
    .bind(now)
    .execute(pool)
    .await?;

    verify_stored_password(pool, descriptor, &user_id, password).await
}

async fn verify_stored_password(
    pool: &PgPool,
    descriptor: &DeploymentAccountDescriptor,
    user_id: &str,
    password: &str,
) -> Result<(), DeploymentAccountError> {
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT credential_hash FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password'",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    let stored = stored.ok_or(DeploymentAccountError::PasswordVerificationFailed {
        username: descriptor.username,
    })?;
    let parsed = PasswordHash::new(&stored).map_err(|_| {
        DeploymentAccountError::PasswordVerificationFailed {
            username: descriptor.username,
        }
    })?;
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .map_err(|_| DeploymentAccountError::PasswordVerificationFailed {
            username: descriptor.username,
        })
}

/// Redacted account status for preflight/evidence. It never returns credential material.
pub async fn describe_postgres_deployment_account(
    pool: &PgPool,
    kind: &str,
) -> Result<DeploymentAccountStatus, DeploymentAccountError> {
    let descriptor = resolve_deployment_account(kind)
        .ok_or_else(|| DeploymentAccountError::UnknownAccount(kind.to_owned()))?;
    let user_id: Option<String> = sqlx::query_scalar(
        "SELECT id::text FROM iam_user WHERE tenant_id = $1 AND username = $2 AND is_deleted = 0",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(descriptor.username)
    .fetch_optional(pool)
    .await?;
    let Some(user_id) = user_id else {
        return Ok(DeploymentAccountStatus {
            kind: descriptor.kind,
            username: descriptor.username,
            user_id: None,
            has_password: false,
        });
    };
    let has_password: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password')",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&user_id)
    .fetch_one(pool)
    .await?;
    Ok(DeploymentAccountStatus {
        kind: descriptor.kind,
        username: descriptor.username,
        user_id: Some(user_id),
        has_password,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_each_canonical_account_from_one_registry() {
        assert_eq!(
            resolve_deployment_account("admin").map(|descriptor| descriptor.username),
            Some("admin")
        );
        assert_eq!(
            resolve_deployment_account(" Developer ").map(|descriptor| descriptor.username),
            Some("developer")
        );
        assert_eq!(
            resolve_deployment_account("OPEN_DEVELOPER").map(|descriptor| descriptor.username),
            Some("open_developer")
        );
        assert_eq!(
            resolve_deployment_account("ops").map(|descriptor| descriptor.username),
            Some("ops")
        );
        assert_eq!(
            resolve_deployment_account("finance").map(|descriptor| descriptor.username),
            Some("finance")
        );
        assert_eq!(
            resolve_deployment_account("content_operator").map(|descriptor| descriptor.username),
            Some("content_operator")
        );
        assert!(resolve_deployment_account("operator").is_none());
        assert!(resolve_deployment_account("super-user").is_none());
        assert_eq!(deployment_account_descriptors().len(), 8);
    }

    #[test]
    fn publisher_descriptor_is_canonical_and_bound_to_app_publisher() {
        let publisher = resolve_deployment_account("PUBLISHER").expect("publisher descriptor");
        assert_eq!(publisher.kind, "publisher");
        assert_eq!(publisher.user_id, "4");
        assert_eq!(publisher.username, "publisher");
        assert_eq!(publisher.display_name, "App Publisher");
        assert_eq!(publisher.email, "publisher@sdkwork.com");
        assert_eq!(publisher.tenant_member_kind, "member");
        assert_eq!(publisher.organization_membership_kind, "member");
        assert_eq!(publisher.binding, DeploymentAccountBinding::Publisher);

        // The publisher's canonical id differs from admin/manager/developer, so its
        // credential, membership and role binding rows can never collide with theirs.
        for other in deployment_account_descriptors() {
            if other.kind == "publisher" {
                continue;
            }
            assert_ne!(other.user_id, publisher.user_id);
            assert_ne!(other.username, publisher.username);
            assert_ne!(other.email, publisher.email);
        }

        assert_eq!(
            crate::bootstrap_account::BOOTSTRAP_PUBLISHER_ROLE_CODES,
            &[crate::bootstrap_account::APP_PUBLISHER_ROLE_CODE]
        );
        assert_eq!(
            crate::bootstrap_account::APP_PUBLISHER_ROLE_CODE,
            "app_publisher"
        );
    }

    #[test]
    fn rejects_short_deployment_account_passwords() {
        assert!(matches!(
            validate_password("short"),
            Err(DeploymentAccountError::PasswordTooShort { minimum: 8 })
        ));
        assert!(validate_password("long-enough-password").is_ok());
    }
}
