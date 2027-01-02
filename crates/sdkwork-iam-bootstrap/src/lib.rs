pub mod bootstrap_account;
pub mod bootstrap_credentials;
/// Deprecated compatibility module; use [`bootstrap_account`].
pub mod constants;
pub mod deployment_account;
pub mod iam_entity_ids;
pub mod iam_scope_resolver;
pub mod iam_sql_subject;
pub mod legacy_subject_repair;
pub mod limits;
pub mod oauth_rs256_signing;
pub mod permission_catalog;
pub mod rbac_scope;
pub mod role_catalog;
pub mod runtime_environment;
pub mod tenant_signing_key;

pub use bootstrap_account::{
    ensure_postgres_bootstrap_admin_user, ensure_postgres_bootstrap_content_operator_user,
    ensure_postgres_bootstrap_developer_user, ensure_postgres_bootstrap_finance_user,
    ensure_postgres_bootstrap_manager_user, ensure_postgres_bootstrap_open_developer_user,
    ensure_postgres_bootstrap_ops_user, ensure_postgres_bootstrap_publisher_user,
    resolve_bootstrap_admin_password_from_env,
    resolve_bootstrap_content_operator_password_from_env,
    resolve_bootstrap_developer_password_from_env, resolve_bootstrap_explicit_password_for_kind,
    resolve_bootstrap_finance_password_from_env, resolve_bootstrap_manager_password_from_env,
    resolve_bootstrap_open_developer_password_from_env, resolve_bootstrap_ops_password_from_env,
    resolve_bootstrap_publisher_password_from_env, BootstrapAdminUserOutcome,
    BootstrapDeveloperUserOutcome, BootstrapManagerUserOutcome, BootstrapPublisherUserOutcome,
    BootstrapSystemAccountOutcome, APP_PUBLISHER_ROLE_CODE, BOOTSTRAP_ADMIN_ROLE_CODES,
    BOOTSTRAP_CONTENT_OPERATOR_ROLE_CODES, BOOTSTRAP_DEVELOPER_ROLE_CODES,
    BOOTSTRAP_FINANCE_ROLE_CODES, BOOTSTRAP_MANAGER_ROLE_CODES,
    BOOTSTRAP_OPEN_DEVELOPER_ROLE_CODES, BOOTSTRAP_OPS_ROLE_CODES, BOOTSTRAP_PUBLISHER_ROLE_CODES,
    SDKWORK_IAM_BOOTSTRAP_PASSWORD_ENV, SDKWORK_IAM_CONTENT_OPERATOR_PASSWORD_ENV,
    SDKWORK_IAM_DEVELOPER_PASSWORD_ENV, SDKWORK_IAM_FINANCE_PASSWORD_ENV,
    SDKWORK_IAM_MANAGER_PASSWORD_ENV, SDKWORK_IAM_OPEN_DEVELOPER_PASSWORD_ENV,
    SDKWORK_IAM_OPS_PASSWORD_ENV, SDKWORK_IAM_PUBLISHER_PASSWORD_ENV,
    SDKWORK_IAM_SUPER_ADMIN_PASSWORD_ENV,
};
#[cfg(feature = "sqlite")]
pub use bootstrap_account::{
    ensure_sqlite_bootstrap_admin_user, ensure_sqlite_bootstrap_developer_user,
    ensure_sqlite_bootstrap_manager_user, ensure_sqlite_bootstrap_publisher_user,
};
pub use bootstrap_credentials::{
    append_bootstrap_credential_log, finalize_postgres_bootstrap_account,
    generate_bootstrap_password, prepare_bootstrap_credential_log, record_bootstrap_account_audit,
    resolve_bootstrap_credential_log_path, BootstrapCredentialLogEntry,
    BOOTSTRAP_CREDENTIAL_LOG_FILE, SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV,
    SDKWORK_IAM_LOG_DIR_ENV,
};
pub use constants::*;
pub use deployment_account::{
    deployment_account_descriptors, describe_postgres_deployment_account,
    ensure_postgres_deployment_account, reset_postgres_deployment_account_password,
    resolve_deployment_account, DeploymentAccountBinding, DeploymentAccountCreateOutcome,
    DeploymentAccountDescriptor, DeploymentAccountError, DeploymentAccountStatus,
    DEPLOYMENT_ACCOUNT_PASSWORD_ENV,
};
pub use iam_entity_ids::{
    init_iam_id_generator, new_iam_organization_id, new_iam_snowflake_id, new_iam_tenant_id,
    new_iam_user_id,
};
pub use iam_scope_resolver::{
    effective_iam_organization_code, effective_iam_tenant_code,
    resolve_postgres_iam_organization_id_string, resolve_postgres_iam_scope,
    resolve_postgres_iam_tenant_id_string, IamScopeResolveOptions,
};
#[cfg(feature = "sqlite")]
pub use iam_scope_resolver::{
    resolve_sqlite_iam_organization_id_string, resolve_sqlite_iam_scope,
    resolve_sqlite_iam_tenant_id_string,
};
pub use iam_sql_subject::{
    is_legacy_opaque_iam_subject_id, parse_iam_sql_organization_id, parse_iam_sql_tenant_id,
    parse_iam_sql_user_id, IamSqlSubjectParseError,
};
#[cfg(feature = "sqlite")]
pub use legacy_subject_repair::repair_sqlite_legacy_opaque_iam_user_ids;
pub use legacy_subject_repair::{
    repair_postgres_legacy_opaque_iam_user_ids, LegacyIamSubjectRepairReport,
};
pub use limits::{
    IAM_ACTIVE_ORGANIZATION_MEMBERSHIP_ROW_LIMIT, IAM_ACTIVE_TENANT_LIST_LIMIT,
    IAM_RBAC_BINDING_ROW_LIMIT, IAM_RBAC_DATA_SCOPE_ROW_LIMIT, IAM_RBAC_EXCLUSION_ROW_LIMIT,
    IAM_RBAC_ROLE_CODE_ROW_LIMIT, IAM_RBAC_ROLE_PERMISSION_ROW_LIMIT, IAM_TREE_MAX_NODES,
};
pub use oauth_rs256_signing::{
    ensure_postgres_oauth_rs256_signing_key, list_postgres_oauth_jwks_document,
    load_postgres_oauth_rs256_signing_key, oauth_rs256_signing_kid, sign_rs256_jwt,
    verify_rs256_jwt, OAuthRs256SigningMaterial,
};
pub use rbac_scope::{
    ensure_assigner_covers_role_permissions, ensure_permission_grant_within_assigner_scope,
    ensure_role_assignment_allowed, ensure_role_assignment_allowed_tx,
    ensure_role_grant_within_assigner_scope, ensure_role_grant_within_assigner_scope_tx,
    load_binding_permission_rows, load_role_permission_codes, merge_role_menu_policies,
    resolve_effective_permission_codes, resolve_session_menu_visibility, resolve_session_scopes,
    resolve_standard_role_codes, resolve_user_permission_scope, user_has_permission_code,
    violates_role_exclusion, BindingPermissionRow, RoleAssignmentValidationError,
    RoleExclusionRule, RoleMenuPolicyRow, TENANT_DIRECTORY_READ_PERMISSION,
};
pub use role_catalog::{
    expanded_role_permission_codes, standard_role_id, standard_role_permission_id,
};
pub use runtime_environment::{
    canonical_iam_environment, iam_allows_plaintext_secret_refs, iam_deployment_mode_is_desktop,
    IamRuntimeEnvironment, IAM_ENVIRONMENT_ENV_KEYS,
};
pub use tenant_signing_key::{
    decode_signing_secret_ref, encode_signing_secret_ref, ensure_postgres_tenant_signing_key,
    hash_secret_ref, load_postgres_active_tenant_signing_key,
    resolve_postgres_tenant_signing_key_by_kid, tenant_primary_signing_kid,
    try_encode_signing_secret_ref, TenantSigningKeyMaterial,
};
#[cfg(feature = "sqlite")]
pub use tenant_signing_key::{
    ensure_sqlite_tenant_signing_key, load_sqlite_active_tenant_signing_key,
    resolve_sqlite_tenant_signing_key_by_kid,
};

#[cfg(feature = "sqlite")]
use chrono::Utc;
use sqlx::PgPool;
#[cfg(feature = "sqlite")]
use sqlx::SqlitePool;

use crate::permission_catalog::IAM_STANDARD_PERMISSION_SEEDS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionSeed {
    pub code: &'static str,
    pub name: &'static str,
    pub resource: &'static str,
    pub action: &'static str,
}

pub fn permission_id(code: &str) -> String {
    let normalized = code
        .chars()
        .map(|ch| match ch {
            'a'..='z' | '0'..='9' => ch,
            _ => '-',
        })
        .collect::<String>();
    format!("iam-permission-{normalized}")
}

#[cfg(feature = "sqlite")]
pub async fn upsert_sqlite_default_subject(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT INTO iam_tenant
            (id, code, name, status, created_at, updated_at)
        VALUES
            (?, ?, ?, 'active', ?, ?)
        ON CONFLICT(id) DO UPDATE SET
            code = excluded.code,
            name = excluded.name,
            status = excluded.status,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_TENANT_CODE)
    .bind(DEFAULT_IAM_TENANT_NAME)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO iam_organization
            (
                id,
                tenant_id,
                parent_organization_id,
                code,
                name,
                path,
                status,
                organization_kind,
                tenant_boundary_kind,
                data_boundary_kind,
                app_boundary_enabled,
                verification_status,
                created_at,
                updated_at
            )
        VALUES
            (?, ?, NULL, ?, ?, ?, 'active', ?, ?, ?, 0, ?, ?, ?)
        ON CONFLICT(tenant_id, id) DO UPDATE SET
            tenant_id = excluded.tenant_id,
            parent_organization_id = excluded.parent_organization_id,
            code = excluded.code,
            name = excluded.name,
            path = excluded.path,
            status = excluded.status,
            organization_kind = excluded.organization_kind,
            tenant_boundary_kind = excluded.tenant_boundary_kind,
            data_boundary_kind = excluded.data_boundary_kind,
            app_boundary_enabled = excluded.app_boundary_enabled,
            verification_status = excluded.verification_status,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_CODE)
    .bind(DEFAULT_IAM_ORGANIZATION_NAME)
    .bind(DEFAULT_IAM_ORGANIZATION_PATH)
    .bind(DEFAULT_IAM_ORGANIZATION_KIND)
    .bind(DEFAULT_IAM_ORGANIZATION_TENANT_BOUNDARY_KIND)
    .bind(DEFAULT_IAM_ORGANIZATION_DATA_BOUNDARY_KIND)
    .bind(DEFAULT_IAM_ORGANIZATION_VERIFICATION_STATUS)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;
    ensure_sqlite_tenant_signing_key(pool, DEFAULT_IAM_TENANT_ID).await?;
    let _ = repair_sqlite_legacy_opaque_iam_user_ids(pool).await?;
    Ok(())
}

pub async fn upsert_postgres_default_subject(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO iam_tenant
            (id, code, name, status, created_at, updated_at)
        VALUES
            ($1, $2, $3, 'active', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
        ON CONFLICT(id) DO UPDATE SET
            code = excluded.code,
            name = excluded.name,
            status = excluded.status,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_TENANT_CODE)
    .bind(DEFAULT_IAM_TENANT_NAME)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO iam_organization
            (
                id,
                tenant_id,
                parent_organization_id,
                code,
                name,
                path,
                status,
                organization_kind,
                tenant_boundary_kind,
                data_boundary_kind,
                app_boundary_enabled,
                verification_status,
                created_at,
                updated_at
            )
        VALUES
            (
                $1,
                $2,
                NULL,
                $3,
                $4,
                $5,
                'active',
                $6,
                $7,
                $8,
                0,
                $9,
                CURRENT_TIMESTAMP,
                CURRENT_TIMESTAMP
            )
        ON CONFLICT (tenant_id, id) DO UPDATE SET
            tenant_id = excluded.tenant_id,
            parent_organization_id = excluded.parent_organization_id,
            code = excluded.code,
            name = excluded.name,
            path = excluded.path,
            status = excluded.status,
            organization_kind = excluded.organization_kind,
            tenant_boundary_kind = excluded.tenant_boundary_kind,
            data_boundary_kind = excluded.data_boundary_kind,
            app_boundary_enabled = excluded.app_boundary_enabled,
            verification_status = excluded.verification_status,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_CODE)
    .bind(DEFAULT_IAM_ORGANIZATION_NAME)
    .bind(DEFAULT_IAM_ORGANIZATION_PATH)
    .bind(DEFAULT_IAM_ORGANIZATION_KIND)
    .bind(DEFAULT_IAM_ORGANIZATION_TENANT_BOUNDARY_KIND)
    .bind(DEFAULT_IAM_ORGANIZATION_DATA_BOUNDARY_KIND)
    .bind(DEFAULT_IAM_ORGANIZATION_VERIFICATION_STATUS)
    .execute(pool)
    .await?;
    ensure_postgres_tenant_signing_key(pool, DEFAULT_IAM_TENANT_ID).await?;
    let _ = repair_postgres_legacy_opaque_iam_user_ids(pool).await?;
    Ok(())
}

#[cfg(feature = "sqlite")]
pub async fn upsert_sqlite_permissions(
    pool: &SqlitePool,
    seeds: &[PermissionSeed],
) -> Result<(), sqlx::Error> {
    let now = Utc::now().to_rfc3339();
    for permission in seeds {
        sqlx::query(
            r#"
            INSERT INTO iam_permission
                (id, code, name, resource, action, created_at)
            VALUES
                (?, ?, ?, ?, ?, ?)
            ON CONFLICT(code) DO UPDATE SET
                name = excluded.name,
                resource = excluded.resource,
                action = excluded.action
            "#,
        )
        .bind(permission_id(permission.code))
        .bind(permission.code)
        .bind(permission.name)
        .bind(permission.resource)
        .bind(permission.action)
        .bind(&now)
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub async fn upsert_postgres_permissions(
    pool: &PgPool,
    seeds: &[PermissionSeed],
) -> Result<(), sqlx::Error> {
    for permission in seeds {
        sqlx::query(
            r#"
            INSERT INTO iam_permission
                (id, code, name, resource, action, created_at)
            VALUES
                ($1, $2, $3, $4, $5, CURRENT_TIMESTAMP)
            ON CONFLICT(code) DO UPDATE SET
                name = excluded.name,
                resource = excluded.resource,
                action = excluded.action
            "#,
        )
        .bind(permission_id(permission.code))
        .bind(permission.code)
        .bind(permission.name)
        .bind(permission.resource)
        .bind(permission.action)
        .execute(pool)
        .await?;
    }
    Ok(())
}

#[cfg(feature = "sqlite")]
pub async fn sqlite_default_subject_seed_complete(pool: &SqlitePool) -> Result<bool, sqlx::Error> {
    let count: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(1)
        FROM iam_tenant t
        JOIN iam_organization o ON o.tenant_id = t.id
        WHERE t.id = ?
          AND t.code = ?
          AND t.status = 'active'
          AND o.id = ?
          AND o.code = ?
          AND o.status = 'active'
        "#,
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_TENANT_CODE)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_CODE)
    .fetch_one(pool)
    .await?;
    Ok(count == 1)
}

pub async fn postgres_default_subject_seed_complete(pool: &PgPool) -> Result<bool, sqlx::Error> {
    let count: i64 = sqlx::query_scalar(
        r#"
        SELECT (COUNT(1))::bigint
        FROM iam_tenant t
        JOIN iam_organization o ON o.tenant_id = t.id
        WHERE t.id = $1
          AND t.code = $2
          AND t.status = 'active'
          AND o.id = $3
          AND o.code = $4
          AND o.status = 'active'
        "#,
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_TENANT_CODE)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_CODE)
    .fetch_one(pool)
    .await?;
    Ok(count == 1)
}

#[cfg(feature = "sqlite")]
async fn sqlite_permission_seed_complete(
    pool: &SqlitePool,
    seeds: &[PermissionSeed],
) -> Result<bool, sqlx::Error> {
    for permission in seeds {
        let count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(1)
            FROM iam_permission
            WHERE code = ?
              AND resource = ?
              AND action = ?
            "#,
        )
        .bind(permission.code)
        .bind(permission.resource)
        .bind(permission.action)
        .fetch_one(pool)
        .await?;
        if count != 1 {
            return Ok(false);
        }
    }
    Ok(true)
}

async fn postgres_permission_seed_complete(
    pool: &PgPool,
    seeds: &[PermissionSeed],
) -> Result<bool, sqlx::Error> {
    for permission in seeds {
        let count: i64 = sqlx::query_scalar(
            r#"
            SELECT (COUNT(1))::bigint
            FROM iam_permission
            WHERE code = $1
              AND resource = $2
              AND action = $3
            "#,
        )
        .bind(permission.code)
        .bind(permission.resource)
        .bind(permission.action)
        .fetch_one(pool)
        .await?;
        if count != 1 {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(feature = "sqlite")]
pub async fn sqlite_standard_permission_seed_complete(
    pool: &SqlitePool,
) -> Result<bool, sqlx::Error> {
    let materialized: Option<i64> = sqlx::query_scalar(
        "SELECT permission_count FROM iam_catalog_materialization \
         WHERE profile IN ('operational', 'standard') \
         ORDER BY materialized_at DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    if let Some(count) = materialized {
        return Ok(count >= 100);
    }
    sqlite_permission_seed_complete(pool, IAM_STANDARD_PERMISSION_SEEDS).await
}

pub async fn postgres_standard_permission_seed_complete(
    pool: &PgPool,
) -> Result<bool, sqlx::Error> {
    let materialized: Option<i32> = sqlx::query_scalar(
        "SELECT permission_count FROM iam_catalog_materialization \
         WHERE profile IN ('operational', 'standard') \
         ORDER BY materialized_at DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    if let Some(count) = materialized {
        return Ok(i64::from(count) >= 100);
    }
    postgres_permission_seed_complete(pool, IAM_STANDARD_PERMISSION_SEEDS).await
}

#[cfg(feature = "sqlite")]
pub async fn sqlite_default_iam_seed_complete(pool: &SqlitePool) -> Result<bool, sqlx::Error> {
    if !sqlite_default_subject_seed_complete(pool).await? {
        return Ok(false);
    }
    sqlite_standard_permission_seed_complete(pool).await
}

pub async fn postgres_default_iam_seed_complete(pool: &PgPool) -> Result<bool, sqlx::Error> {
    if !postgres_default_subject_seed_complete(pool).await? {
        return Ok(false);
    }
    postgres_standard_permission_seed_complete(pool).await
}

pub async fn import_postgres_default_iam_seed(pool: &PgPool) -> Result<(), sqlx::Error> {
    sdkwork_iam_module_registry::materialize_postgres_catalog(pool, None, "operational")
        .await
        .map_err(sqlx::Error::Protocol)?;
    Ok(())
}

#[cfg(feature = "sqlite")]
pub async fn import_sqlite_default_iam_seed(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sdkwork_iam_module_registry::materialize_sqlite_catalog(pool, None, "operational")
        .await
        .map_err(sqlx::Error::Protocol)?;
    Ok(())
}

pub async fn upsert_postgres_standard_roles(
    pool: &PgPool,
    tenant_id: &str,
) -> Result<(), sqlx::Error> {
    let app_root = sdkwork_iam_module_registry::materialize::resolve_app_root(None);
    let oem_scope =
        sdkwork_database_lifecycle::oem_binding::resolve_oem_seed_scope(&app_root, None)
            .map_err(sqlx::Error::Protocol)?;
    sdkwork_iam_module_registry::materialize::upsert_tenant_roles_postgres_for_capabilities(
        pool,
        tenant_id,
        Some(&app_root),
        oem_scope.as_ref().map(|scope| scope.modules.as_slice()),
    )
    .await
    .map_err(sqlx::Error::Protocol)
}

#[cfg(feature = "sqlite")]
pub async fn upsert_sqlite_standard_roles(
    pool: &SqlitePool,
    tenant_id: &str,
) -> Result<(), sqlx::Error> {
    let app_root = sdkwork_iam_module_registry::materialize::resolve_app_root(None);
    let oem_scope =
        sdkwork_database_lifecycle::oem_binding::resolve_oem_seed_scope(&app_root, None)
            .map_err(sqlx::Error::Protocol)?;
    sdkwork_iam_module_registry::materialize::upsert_tenant_roles_sqlite_for_capabilities(
        pool,
        tenant_id,
        Some(&app_root),
        oem_scope.as_ref().map(|scope| scope.modules.as_slice()),
    )
    .await
    .map_err(sqlx::Error::Protocol)
}

pub fn iam_baseline_postgres_sql() -> &'static str {
    include_str!("../../../database/ddl/baseline/postgres/0001_iam_baseline.sql")
}

pub fn iam_rbac_federation_postgres_sql() -> &'static str {
    include_str!("../../../database/ddl/baseline/postgres/0001_iam_baseline.sql")
}

#[cfg(test)]
pub(crate) mod test_env_lock {
    use std::sync::{Mutex, MutexGuard};

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    pub fn lock() -> MutexGuard<'static, ()> {
        ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
