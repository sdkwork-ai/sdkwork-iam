use std::collections::BTreeSet;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use sdkwork_iam_bootstrap::rbac_scope::{
    ensure_role_assignment_allowed, ensure_role_assignment_allowed_tx,
    load_active_allow_role_codes_for_principal, load_binding_permission_rows,
    resolve_session_menu_visibility, resolve_standard_role_codes, resolve_user_permission_scope,
};
use sqlx::postgres::PgConnectOptions;
use sqlx::PgPool;

static SCHEMA_SEQUENCE: AtomicU64 = AtomicU64::new(0);

const TENANT: &str = "tenant-scope";
const ORGANIZATION: &str = "org-scope";
const ACTOR: &str = "actor";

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
        "iam_system_role_fallback_{}_{}",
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
        .max_connections(4)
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
            user_id TEXT, department_id TEXT, status TEXT, effective_from TEXT, effective_to TEXT
        );
        CREATE TABLE iam_role (
            id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, code TEXT, status TEXT,
            role_class TEXT, standard INTEGER
        );
        CREATE TABLE iam_permission (id TEXT PRIMARY KEY, code TEXT, status TEXT);
        CREATE TABLE iam_role_permission (
            tenant_id TEXT, role_id TEXT, permission_id TEXT
        );
        CREATE TABLE iam_role_binding (
            id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, role_id TEXT,
            principal_kind TEXT, principal_id TEXT, scope_kind TEXT, scope_id TEXT,
            effect TEXT, data_scope_kind TEXT, effective_from TEXT, effective_to TEXT,
            status TEXT
        );
        CREATE TABLE iam_role_exclusion (
            tenant_id TEXT, role_id TEXT, excludes_role_id TEXT, status TEXT
        );
        CREATE TABLE iam_role_menu_policy (
            tenant_id TEXT, role_id TEXT, target_kind TEXT, target_id TEXT, visibility TEXT
        );
        "#,
    )
    .execute(&pool)
    .await
    .expect("create IAM fallback schema");
    sqlx::raw_sql(
        r#"
        INSERT INTO iam_user VALUES ('actor', 'tenant-scope', 'active', 0);
        INSERT INTO iam_organization_membership VALUES
            ('m-actor', 'tenant-scope', 'org-scope', 'actor', 'active');
        INSERT INTO iam_permission VALUES
            ('p-custom', 'test.custom.read', 'active'),
            ('p-platform', 'test.platform.read', 'active'),
            ('p-domain', 'test.domain.read', 'active'),
            ('p-own', 'test.own.read', 'active'),
            ('p-other', 'test.other.read', 'active'),
            ('p-other-binding', 'test.other_binding.read', 'active'),
            ('p-unmarked', 'test.unmarked.read', 'active');
        INSERT INTO iam_role VALUES
            ('role-custom-zero', 'tenant-scope', '0', 'custom_tenant_seat', 'active',
             'tenant_custom', 0),
            ('role-platform-zero', 'tenant-scope', '0', 'platform_standard_seat', 'active',
             'platform_standard', 1),
            ('role-domain-zero', 'tenant-scope', '0', 'domain_standard_seat', 'active',
             'domain_standard', 1),
            ('role-class-only', 'tenant-scope', '0', 'platform_zero_unmarked', 'active',
             'platform_standard', 0),
            ('role-std-platform', 'tenant-scope', '0', 'org_admin', 'active',
             'platform_standard', 1),
            ('role-std-custom', 'tenant-scope', '0', 'org_assistant', 'active',
             'tenant_custom', 0),
            ('role-own-org', 'tenant-scope', 'org-scope', 'custom_org_seat', 'active',
             'tenant_custom', 0),
            ('role-other-org', 'tenant-scope', 'org-other', 'other_org_platform', 'active',
             'platform_standard', 1),
            ('role-platform-other-org', 'tenant-scope', 'org-other',
             'platform_other_org_binding', 'active', 'platform_standard', 1),
            ('role-exclusion-target', 'tenant-scope', 'org-scope', 'exclusion_target', 'active',
             'tenant_custom', 0);
        INSERT INTO iam_role_permission VALUES
            ('tenant-scope', 'role-custom-zero', 'p-custom'),
            ('tenant-scope', 'role-platform-zero', 'p-platform'),
            ('tenant-scope', 'role-domain-zero', 'p-domain'),
            ('tenant-scope', 'role-class-only', 'p-unmarked'),
            ('tenant-scope', 'role-std-platform', 'p-platform'),
            ('tenant-scope', 'role-std-custom', 'p-custom'),
            ('tenant-scope', 'role-own-org', 'p-own'),
            ('tenant-scope', 'role-other-org', 'p-other'),
            ('tenant-scope', 'role-platform-other-org', 'p-other-binding');
        INSERT INTO iam_role_binding VALUES
            ('binding-custom-zero', 'tenant-scope', 'org-scope', 'role-custom-zero', 'user',
             'actor', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL, 'active'),
            ('binding-platform-zero', 'tenant-scope', 'org-scope', 'role-platform-zero', 'user',
             'actor', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL, 'active'),
            ('binding-domain-zero', 'tenant-scope', 'org-scope', 'role-domain-zero', 'user',
             'actor', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL, 'active'),
            ('binding-class-only', 'tenant-scope', 'org-scope', 'role-class-only', 'user',
             'actor', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL, 'active'),
            ('binding-std-platform', 'tenant-scope', 'org-scope', 'role-std-platform', 'user',
             'actor', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL, 'active'),
            ('binding-std-custom', 'tenant-scope', 'org-scope', 'role-std-custom', 'user',
             'actor', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL, 'active'),
            ('binding-own-org', 'tenant-scope', 'org-scope', 'role-own-org', 'user',
             'actor', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL, 'active'),
            ('binding-other-role', 'tenant-scope', 'org-scope', 'role-other-org', 'user',
             'actor', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL, 'active'),
            ('binding-other-org', 'tenant-scope', 'org-other', 'role-platform-other-org', 'user',
             'actor', 'organization', 'org-other', 'allow', 'organization', NULL, NULL, 'active');
        INSERT INTO iam_role_menu_policy VALUES
            ('tenant-scope', 'role-custom-zero', 'page', 'custom-only-page', 'hidden'),
            ('tenant-scope', 'role-platform-zero', 'page', 'platform-page', 'locked');
        INSERT INTO iam_role_exclusion VALUES
            ('tenant-scope', 'role-custom-zero', 'role-exclusion-target', 'active');
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed IAM fallback facts");
    admin.close().await;
    pool
}

#[tokio::test]
#[ignore = "requires a local PostgreSQL database for focused IAM role fallback verification"]
async fn organization_caller_inherits_only_standard_system_role_definitions() {
    let pool = isolated_database().await;

    let permission_scope = resolve_user_permission_scope(&pool, TENANT, ACTOR, Some(ORGANIZATION))
        .await
        .expect("resolve permission scope");
    assert!(
        permission_scope.contains(&"test.platform.read".to_string()),
        "a platform_standard role at organization_id = 0 grants its permission: {permission_scope:?}"
    );
    assert!(
        permission_scope.contains(&"test.domain.read".to_string()),
        "a domain_standard role at organization_id = 0 grants its permission: {permission_scope:?}"
    );
    assert!(
        permission_scope.contains(&"test.own.read".to_string()),
        "a role owned by the binding's organization still grants: {permission_scope:?}"
    );
    for denied in [
        "test.custom.read",
        "test.unmarked.read",
        "test.other.read",
        "test.other_binding.read",
    ] {
        assert!(
            !permission_scope.contains(&denied.to_string()),
            "{denied} must not be granted through an organization-global custom/non-standard role, another organization's role or another organization's binding: {permission_scope:?}"
        );
    }

    let active_role_codes = load_active_allow_role_codes_for_principal(
        &pool,
        TENANT,
        "user",
        ACTOR,
        "organization",
        ORGANIZATION,
    )
    .await
    .expect("load active role codes");
    let active_role_codes: BTreeSet<&str> = active_role_codes.iter().map(String::as_str).collect();
    for expected in [
        "platform_standard_seat",
        "domain_standard_seat",
        "custom_org_seat",
        "org_admin",
    ] {
        assert!(
            active_role_codes.contains(expected),
            "{expected} remains active"
        );
    }
    for excluded in [
        "custom_tenant_seat",
        "platform_zero_unmarked",
        "org_assistant",
        "other_org_platform",
        "platform_other_org_binding",
    ] {
        assert!(
            !active_role_codes.contains(excluded),
            "{excluded} must not be inherited by an organization caller"
        );
    }

    let binding_rows = load_binding_permission_rows(&pool, TENANT, ACTOR, Some(ORGANIZATION))
        .await
        .expect("load binding permission rows");
    let role_codes: BTreeSet<&str> = binding_rows
        .iter()
        .map(|row| row.role_code.as_str())
        .collect();
    assert!(role_codes.contains("platform_standard_seat"));
    assert!(role_codes.contains("domain_standard_seat"));
    assert!(!role_codes.contains("custom_tenant_seat"));
    assert!(!role_codes.contains("platform_zero_unmarked"));
    assert!(!role_codes.contains("other_org_platform"));
    assert!(!role_codes.contains("platform_other_org_binding"));

    assert_eq!(
        resolve_standard_role_codes(&pool, TENANT, ACTOR, Some(ORGANIZATION))
            .await
            .expect("resolve standard role codes"),
        vec!["org_admin".to_string()],
        "a tenant_custom role using a standard code is not a standard role"
    );

    let menu_visibility = resolve_session_menu_visibility(&pool, TENANT, ACTOR, Some(ORGANIZATION))
        .await
        .expect("resolve menu visibility");
    assert_eq!(
        menu_visibility,
        serde_json::json!({
            "defaultVisibility": "locked",
            "pages": { "platform-page": "locked" },
            "groups": {},
        }),
        "menu policy inheritance follows the same standard-role discriminator"
    );

    assert!(
        ensure_role_assignment_allowed(
            &pool,
            TENANT,
            "user",
            ACTOR,
            "organization",
            ORGANIZATION,
            "exclusion_target",
        )
        .await
        .is_ok(),
        "a tenant_custom role at organization_id = 0 is not an active role for separation-of-duties validation"
    );
    let mut tx = pool.begin().await.expect("begin transaction");
    let result = ensure_role_assignment_allowed_tx(
        &mut tx,
        TENANT,
        "user",
        ACTOR,
        "organization",
        ORGANIZATION,
        "exclusion_target",
    )
    .await;
    assert!(
        result.is_ok(),
        "the transaction-scoped separation-of-duties query must use the same strict fallback"
    );
    tx.rollback().await.expect("roll back transaction");
}
