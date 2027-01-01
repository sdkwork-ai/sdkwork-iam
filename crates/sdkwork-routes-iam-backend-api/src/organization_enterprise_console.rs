//! Organization membership of the enterprise console's full-access role.
//!
//! The role is bound only at organization scope to the current super
//! administrator, never at tenant scope. Revocation disables only these bindings.

use chrono::Utc;
use sqlx::{Postgres, Row, Transaction};

const ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE: &str = "org_enterprise_console_admin";
const CONSOLE_GRANTS: &[&str] = &[
    "iam:self",
    "iam.organizations.read",
    // Tenant console administration, without turning organization members into
    // tenant administrators. Organization-scoped grants retain the normal scope checks.
    "iam.roles.read",
    "iam.roles.manage",
    "iam.roles.create",
    "iam.roles.update",
    "iam.roles.delete",
    "iam.role_permissions.read",
    "iam.role_permissions.create",
    "iam.role_permissions.delete",
    "iam.role_bindings.read",
    "iam.role_bindings.create",
    "iam.role_bindings.update",
    "iam.role_bindings.delete",
    "iam.role_menu_policies.read",
    "iam.role_menu_policies.update",
    // Reverse the console's onboarding pages and resource managers.
    "iam.users.read",
    "iam.users.create",
    "iam.users.update",
    "iam.users.delete",
    "iam.departments.read",
    "iam.departments.create",
    "iam.departments.update",
    "iam.departments.delete",
    "iam.memberships.create",
    "iam.memberships.read",
    "iam.memberships.update",
    "iam.memberships.deactivate",
    "iam.assignments.create",
    "iam.assignments.read",
    "iam.assignments.update",
    "iam.assignments.deactivate",
    "iam.positions.read",
    "iam.positions.create",
    "iam.positions.update",
    "iam.positions.delete",
    "iam.security_events.read",
    // Catalog codes behind the `providerAccounts.*` backend operations. The
    // operation ids are not permission codes, so the stored grants must use the
    // catalog's `iam.provider_accounts.*` / `iam.provider_credentials.*` family.
    "iam.provider_accounts.read",
    "iam.provider_accounts.create",
    "iam.provider_accounts.update",
    "iam.provider_accounts.delete",
    "iam.provider_accounts.manage_shared",
    "iam.provider_accounts.resolve",
    "iam.provider_credentials.read",
    "iam.provider_credentials.create",
    "iam.provider_credentials.reveal",
    "iam.provider_credentials.revoke",
    "iam.provider_credentials.delete",
    "agent.business.*",
    "agent.business.provider_binding.*",
    "ai.*",
    "intelligence.models.*",
    "skills.marketplace.*",
    "plugins.admin.*",
    "prompts.admin.*",
    "mcp.admin.*",
    "appstore.listings.admin.*",
    "log.tenant.*",
    "memory.backend.*",
    "knowledge.spaces.read",
    "knowledge.platform.manage",
    "enterprise.settings.*",
    "commerce.*",
    "order.*",
    "payment.*",
    "membership.*",
    "promotion.*",
    "iam.enterprise_orders.*",
    "iam.enterprise_seats.*",
    "appstore.listings.*",
    "appstore.publishers.*",
    "appstore.catalog.*",
    "appstore.market_channels.*",
    "appstore.market_releases.*",
    "apps.app_center.*",
    "iam.oauth.read",
    "iam.oauth.manage",
    "iam.api_keys.read",
    "iam.api_keys.create",
    "iam.api_keys.rotate",
    "iam.api_keys.revoke",
    "iam.client_credentials.*",
    "system.site.read",
    "system.settings.read",
];

/// Whether an active catalog permission code satisfies a `CONSOLE_GRANTS` entry.
///
/// An entry is either an exact catalog code (including colon-namespaced codes
/// such as `iam:self`) or a single-level wildcard `prefix.*` that matches one
/// catalog segment below `prefix` without descending further.
fn console_grant_matches(pattern: &str, code: &str) -> bool {
    match pattern.strip_suffix(".*") {
        Some(prefix) => code
            .strip_prefix(prefix)
            .and_then(|tail| tail.strip_prefix('.'))
            .is_some_and(|tail| {
                let mut segments = tail.split('.');
                let head = segments.next().unwrap_or_default();
                !head.is_empty() && segments.next().is_none()
            }),
        None => pattern == code,
    }
}

/// Resolve active catalog codes matching the organization console's grants.
///
/// The role never stores the global wildcard. Every stored permission is an
/// actual catalog code, so deny rules and downstream route checks stay intact.
pub(crate) async fn organization_enterprise_console_grants_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
) -> Result<Vec<(String, String)>, String> {
    // The IAM catalog is platform-wide; materialize only concrete grants.
    // Colon-namespaced catalog codes such as `iam:self` carry no dot, so no
    // dotted-code filter may run here; `CONSOLE_GRANTS` decides what is granted.
    let rows = sqlx::query(
        "SELECT id, code FROM iam_permission \
         WHERE COALESCE(status, 'active') = 'active' \
           AND code !~ '\\*' \
         ORDER BY code LIMIT 10000",
    )
    .fetch_all(&mut **tx)
    .await
    .map_err(|error| format!("organization enterprise console permissions unavailable: {error}"))?;
    let _tenant_id = tenant_id;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let code: String = row.get("code");
            let allowed = CONSOLE_GRANTS
                .iter()
                .any(|pattern| console_grant_matches(pattern, &code));
            allowed.then(|| (row.get("id"), code))
        })
        .collect())
}

pub(crate) async fn sync_organization_enterprise_console_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    organization_id: &str,
    membership_id: &str,
    enabled: bool,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    // The fixed console role is usable only while this membership is the sole
    // caller-authorized owner. A partial index enforces one active owner per
    // organization, so ON CONFLICT supports a changed owner without touching
    // other custom roles or explicit deny bindings.
    sqlx::query(
        "UPDATE iam_role_binding b SET status = 'disabled', updated_at = $4 \
       FROM iam_role r WHERE b.tenant_id = $1 AND b.organization_id = $2 \
         AND b.principal_kind = 'organization_membership' AND b.principal_id <> $3 \
         AND b.scope_kind = 'organization' AND b.scope_id = $2 AND b.status = 'active' \
         AND r.tenant_id = b.tenant_id AND r.id = b.role_id \
         AND r.organization_id IN ('0', $2) AND r.code = $5",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(membership_id)
    .bind(&now)
    .bind(ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE)
    .execute(&mut **tx)
    .await
    .map_err(|error| format!("organization console permissions could not be revoked: {error}"))?;
    if !enabled {
        return Ok(());
    }
    let grants = organization_enterprise_console_grants_tx(tx, tenant_id).await?;
    if !grants.iter().any(|(_, code)| code == "iam:self") {
        return Err("organization enterprise console permission catalog is incomplete".to_owned());
    }
    let role_id = sdkwork_iam_bootstrap::standard_role_id(
        tenant_id,
        ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE,
    );
    sqlx::query("SAVEPOINT org_console")
        .execute(&mut **tx)
        .await
        .map_err(|error| format!("organization console savepoint failed: {error}"))?;
    sqlx::query(
        "INSERT INTO iam_role \
          (id, tenant_id, organization_id, code, name, status, role_class, module_id, surface, \
           assignable, standard, binding_principal_kind, created_at, updated_at) \
         VALUES ($1, $2, '0', $3, 'Enterprise Console Administrator', 'active', \
                 'platform_standard', 'iam-kernel', 'organization', 1, 1, \
                 'organization_membership', $4, $4) \
         ON CONFLICT (tenant_id, organization_id, code) DO UPDATE SET \
           status = 'active', standard = 1, role_class = 'platform_standard', \
           module_id = 'iam-kernel', surface = 'organization', assignable = 1, \
           binding_principal_kind = 'organization_membership', \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&role_id)
    .bind(tenant_id)
    .bind(ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE)
    .bind(&now)
    .execute(&mut **tx)
    .await
    .map_err(|error| format!("organization console role could not be stored: {error}"))?;
    for (permission_id, code) in &grants {
        debug_assert!(!code.contains('*'));
        sqlx::query(
            "INSERT INTO iam_role_permission (id, tenant_id, role_id, permission_id, created_at) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (tenant_id, role_id, permission_id) DO NOTHING",
        )
        .bind(sdkwork_iam_bootstrap::standard_role_permission_id(tenant_id, &role_id, permission_id))
        .bind(tenant_id)
        .bind(&role_id)
        .bind(permission_id)
        .bind(&now)
        .execute(&mut **tx)
        .await
        .map_err(|error| format!("organization console permissions could not be stored: {error}"))?;
    }
    sqlx::query(
        "INSERT INTO iam_role_binding \
          (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
           scope_kind, scope_id, effect, data_scope_kind, effective_from, effective_to, status, created_at, updated_at) \
         SELECT $1, $2, $3, $4, 'organization_membership', $5, 'organization', $3, 'allow', 'scope', '', '', 'active', $6, $6 \
         WHERE NOT EXISTS (SELECT 1 FROM iam_role_binding \
           WHERE tenant_id = $2 AND role_id = $4 AND principal_kind = 'organization_membership' \
             AND principal_id = $5 AND scope_kind = 'organization' AND scope_id = $3 AND effect = 'deny') \
         ON CONFLICT (tenant_id, role_id, principal_kind, principal_id, scope_kind, scope_id) DO UPDATE \
           SET organization_id = EXCLUDED.organization_id, status = 'active', \
               data_scope_kind = 'scope', effect = 'allow', \
               effective_from = '', effective_to = '', updated_at = EXCLUDED.updated_at",
    )
    .bind(sdkwork_iam_bootstrap::new_iam_snowflake_id())
    .bind(tenant_id)
    .bind(organization_id)
    .bind(&role_id)
    .bind(membership_id)
    .bind(&now)
    .execute(&mut **tx)
    .await
    .map_err(|error| format!("organization console role binding could not be stored: {error}"))?;
    let role_is_active: Option<bool> = sqlx::query_scalar(
        "SELECT r.status = 'active' AND r.organization_id = '0' \
           AND r.role_class = 'platform_standard' AND r.standard = 1 AND EXISTS (\
           SELECT 1 FROM iam_role_binding b WHERE b.tenant_id = r.tenant_id \
             AND b.role_id = r.id AND b.organization_id = $3 AND b.scope_kind = 'organization' \
             AND b.scope_id = $3 AND b.status = 'active' AND b.effect = 'allow' \
             AND b.principal_kind = 'organization_membership' AND b.principal_id = $4) \
         FROM iam_role r WHERE r.tenant_id = $1 AND r.id = $2",
    )
    .bind(tenant_id)
    .bind(&role_id)
    .bind(organization_id)
    .bind(membership_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| format!("organization console role verification failed: {error}"))?
    .flatten();
    if role_is_active != Some(true) {
        sqlx::query("ROLLBACK TO SAVEPOINT org_console")
            .execute(&mut **tx)
            .await
            .map_err(|error| format!("organization console rollback failed: {error}"))?;
        sqlx::query("RELEASE SAVEPOINT org_console")
            .execute(&mut **tx)
            .await
            .map_err(|error| format!("organization console rollback failed: {error}"))?;
        return Err(
            "organization console role binding was not activated (a deny binding may conflict)"
                .to_owned(),
        );
    }
    sqlx::query("RELEASE SAVEPOINT org_console")
        .execute(&mut **tx)
        .await
        .map_err(|error| format!("organization console transaction could not commit: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgConnectOptions;
    use sqlx::PgPool;
    use std::str::FromStr;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SCHEMA_SEQUENCE: AtomicU64 = AtomicU64::new(0);
    const TENANT: &str = "tenant-console";
    const ORGANIZATION: &str = "org-console";
    const MEMBERSHIP: &str = "membership-owner";
    const OWNER: &str = "owner";
    const EXPECTED_GRANTS: &[&str] = &[
        "iam.organizations.read",
        "iam.provider_accounts.read",
        "iam.roles.manage",
        "iam.users.read",
        "iam:self",
        "knowledge.spaces.read",
        "system.site.read",
    ];
    const CONSOLE_ROLE_MIGRATION: &str = include_str!(
        "../../../database/migrations/postgres/0084_iam_organization_console_role_class_reconcile.up.sql"
    );

    fn database_url() -> String {
        std::env::var("SDKWORK_DATABASE_TEST_POSTGRES_URL")
            .or_else(|_| std::env::var("SDKWORK_DATABASE_URL"))
            .unwrap_or_else(|_| {
                "postgresql://sdkwork_ai_dev:sdkworkdev123@127.0.0.1:5432/sdkwork_ai_dev".to_owned()
            })
    }

    async fn isolated_database() -> PgPool {
        let url = database_url();
        let sequence = SCHEMA_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let schema = format!(
            "iam_console_role_fallback_{}_{}",
            std::process::id(),
            sequence
        );
        let admin = PgPool::connect(url.trim())
            .await
            .expect("connect test database");
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
            .execute(&admin)
            .await
            .expect("create isolated schema");
        let options = PgConnectOptions::from_str(url.trim())
            .expect("parse database URL")
            .options([("search_path", schema.as_str())]);
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options)
            .await
            .expect("connect isolated schema");
        sqlx::raw_sql(
            r#"
            CREATE TABLE iam_user (
                id TEXT PRIMARY KEY, tenant_id TEXT, status TEXT, is_deleted INTEGER DEFAULT 0
            );
            CREATE TABLE iam_organization_membership (
                id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, user_id TEXT, status TEXT
            );
            CREATE TABLE iam_group (
                id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, status TEXT
            );
            CREATE TABLE iam_group_member (
                tenant_id TEXT, group_id TEXT, principal_kind TEXT, principal_id TEXT, status TEXT
            );
            CREATE TABLE iam_department (
                id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, status TEXT
            );
            CREATE TABLE iam_department_assignment (
                tenant_id TEXT, organization_id TEXT, organization_membership_id TEXT,
                user_id TEXT, department_id TEXT, status TEXT, effective_from TEXT,
                effective_to TEXT
            );
            CREATE TABLE iam_role (
                id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, code TEXT, name TEXT,
                status TEXT, created_at TEXT, updated_at TEXT,
                role_class TEXT NOT NULL DEFAULT 'tenant_custom', module_id TEXT, surface TEXT,
                assignable INTEGER NOT NULL DEFAULT 1, standard INTEGER NOT NULL DEFAULT 0,
                binding_principal_kind TEXT, UNIQUE (tenant_id, organization_id, code)
            );
            CREATE TABLE iam_permission (id TEXT PRIMARY KEY, code TEXT, status TEXT);
            CREATE TABLE iam_role_permission (
                id TEXT, tenant_id TEXT, role_id TEXT, permission_id TEXT, created_at TEXT,
                UNIQUE (tenant_id, role_id, permission_id)
            );
            CREATE TABLE iam_role_binding (
                id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, role_id TEXT,
                principal_kind TEXT, principal_id TEXT, scope_kind TEXT, scope_id TEXT,
                effect TEXT, data_scope_kind TEXT, effective_from TEXT, effective_to TEXT,
                status TEXT, created_at TEXT, updated_at TEXT,
                UNIQUE (tenant_id, role_id, principal_kind, principal_id, scope_kind, scope_id)
            );
            CREATE TABLE iam_role_exclusion (
                tenant_id TEXT, role_id TEXT, excludes_role_id TEXT, status TEXT
            );
            "#,
        )
        .execute(&pool)
        .await
        .expect("create IAM console-role schema");
        sqlx::raw_sql(
            r#"
            INSERT INTO iam_user (id, tenant_id, status, is_deleted)
                VALUES ('owner', 'tenant-console', 'active', 0);
            INSERT INTO iam_organization_membership
                (id, tenant_id, organization_id, user_id, status) VALUES
                ('membership-owner', 'tenant-console', 'org-console', 'owner', 'active');
            INSERT INTO iam_permission VALUES
                ('perm-self', 'iam:self', 'active'),
                ('perm-organizations-read', 'iam.organizations.read', 'active'),
                ('perm-roles-manage', 'iam.roles.manage', 'active'),
                ('perm-users-read', 'iam.users.read', 'active'),
                ('perm-provider-read', 'iam.provider_accounts.read', 'active'),
                ('perm-knowledge-read', 'knowledge.spaces.read', 'active'),
                ('perm-system-read', 'system.site.read', 'active'),
                ('perm-unrelated', 'other.permission', 'active');
            "#,
        )
        .execute(&pool)
        .await
        .expect("seed IAM console-role facts");
        admin.close().await;
        pool
    }

    async fn resolve_console_permissions(pool: &PgPool) -> Vec<String> {
        sdkwork_iam_bootstrap::resolve_user_permission_scope(
            pool,
            TENANT,
            OWNER,
            Some(ORGANIZATION),
        )
        .await
        .expect("resolve organization console permissions")
    }

    async fn set_role_class(pool: &PgPool, role_class: &str) {
        sqlx::query(
            "UPDATE iam_role SET role_class = $3 \
             WHERE tenant_id = $1 AND organization_id = '0' AND code = $2",
        )
        .bind(TENANT)
        .bind(ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE)
        .bind(role_class)
        .execute(pool)
        .await
        .expect("set organization console role class");
    }

    async fn assert_role_is_configured_system_role(pool: &PgPool) {
        let (role_class, standard, organization_id): (String, i32, String) = sqlx::query_as(
            "SELECT role_class, standard, organization_id FROM iam_role \
             WHERE tenant_id = $1 AND organization_id = '0' AND code = $2",
        )
        .bind(TENANT)
        .bind(ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE)
        .fetch_one(pool)
        .await
        .expect("load organization console role");
        assert_eq!(role_class, "platform_standard");
        assert_eq!(standard, 1);
        assert_eq!(organization_id, "0");
    }

    async fn assert_console_grants_are_persisted(pool: &PgPool) {
        let stored: Vec<String> = sqlx::query_scalar(
            "SELECT p.code FROM iam_role_permission rp \
             JOIN iam_permission p ON p.id = rp.permission_id \
             JOIN iam_role r ON r.id = rp.role_id \
             WHERE r.tenant_id = $1 AND r.organization_id = '0' AND r.code = $2 \
             ORDER BY p.code",
        )
        .bind(TENANT)
        .bind(ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE)
        .fetch_all(pool)
        .await
        .expect("load stored console grants");
        let expected: Vec<String> = EXPECTED_GRANTS
            .iter()
            .map(|code| (*code).to_string())
            .collect();
        assert_eq!(
            stored, expected,
            "the console role must retain CONSOLE_GRANTS"
        );
    }

    async fn assert_binding_is_organization_scoped(pool: &PgPool) {
        let (binding_organization_id, scope_kind, scope_id): (String, String, String) =
            sqlx::query_as(
                "SELECT b.organization_id, b.scope_kind, b.scope_id \
                 FROM iam_role_binding b JOIN iam_role r ON r.id = b.role_id \
                 WHERE b.tenant_id = $1 AND r.tenant_id = $1 \
                   AND r.organization_id = '0' AND r.code = $2 \
                   AND b.principal_kind = 'organization_membership' AND b.principal_id = $3",
            )
            .bind(TENANT)
            .bind(ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE)
            .bind(MEMBERSHIP)
            .fetch_one(pool)
            .await
            .expect("load console role binding");
        assert_eq!(binding_organization_id, ORGANIZATION);
        assert_eq!(scope_kind, "organization");
        assert_eq!(scope_id, ORGANIZATION);
    }

    #[test]
    fn colon_namespaced_catalog_codes_match_exact_grants_only() {
        assert!(console_grant_matches("iam:self", "iam:self"));
        assert!(!console_grant_matches("iam:self", "iam.self"));
        assert!(!console_grant_matches("iam.roles.*", "iam.roles"));
        assert!(console_grant_matches("iam.roles.*", "iam.roles.read"));
        assert!(!console_grant_matches(
            "iam.roles.*",
            "iam.roles.read.extra"
        ));
        assert!(!console_grant_matches(
            "agent.business.*",
            "agent.business.provider_binding.activate"
        ));
    }

    #[tokio::test]
    #[ignore = "requires a local PostgreSQL database for focused IAM console-role verification"]
    async fn organization_console_role_resolves_on_an_org_binding_and_retains_grants() {
        let pool = isolated_database().await;
        let mut tx = pool.begin().await.expect("begin console role sync");
        sync_organization_enterprise_console_tx(&mut tx, TENANT, ORGANIZATION, MEMBERSHIP, true)
            .await
            .expect("create and bind the organization console role");
        tx.commit().await.expect("commit console role sync");

        assert_role_is_configured_system_role(&pool).await;
        assert_binding_is_organization_scoped(&pool).await;
        assert_console_grants_are_persisted(&pool).await;
        assert_eq!(
            resolve_console_permissions(&pool).await,
            EXPECTED_GRANTS
                .iter()
                .map(|code| (*code).to_string())
                .collect::<Vec<_>>(),
            "the created console role must resolve for an organization binding"
        );

        // Simulate the previously deployed row: the insert omitted role_class,
        // so the column default stored tenant_custom without touching its
        // standard flag. The strict system-role fallback must exclude it until
        // the migration or runtime reconciliation restores the class.
        set_role_class(&pool, "tenant_custom").await;
        assert!(
            resolve_console_permissions(&pool).await.is_empty(),
            "a tenant_custom console role must not resolve through the system-role fallback"
        );

        sqlx::raw_sql(CONSOLE_ROLE_MIGRATION)
            .execute(&pool)
            .await
            .expect("apply console role role_class migration");
        assert_role_is_configured_system_role(&pool).await;
        assert_eq!(
            resolve_console_permissions(&pool).await,
            EXPECTED_GRANTS
                .iter()
                .map(|code| (*code).to_string())
                .collect::<Vec<_>>(),
            "the migration must restore the existing console role to the resolved grant set"
        );

        set_role_class(&pool, "tenant_custom").await;
        let mut tx = pool
            .begin()
            .await
            .expect("begin console role reconciliation");
        sync_organization_enterprise_console_tx(&mut tx, TENANT, ORGANIZATION, MEMBERSHIP, true)
            .await
            .expect("reconcile an existing console role");
        tx.commit()
            .await
            .expect("commit console role reconciliation");
        assert_role_is_configured_system_role(&pool).await;
        assert_eq!(
            resolve_console_permissions(&pool).await,
            EXPECTED_GRANTS
                .iter()
                .map(|code| (*code).to_string())
                .collect::<Vec<_>>(),
            "the ON CONFLICT upsert must reconcile an existing row to the resolved grant set"
        );
    }
}
