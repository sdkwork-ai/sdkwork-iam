use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use sdkwork_iam_directory_repository_sqlx::{
    organization_capability, IamOrganizationDirectory, ManagementScope, ManagementScopeDecision,
    SqlxIamOrganizationDirectory,
};
use sqlx::postgres::PgPoolOptions;
use sqlx::{postgres::PgConnectOptions, PgPool};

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

async fn isolated_directory() -> (PgPool, SqlxIamOrganizationDirectory) {
    let url = database_url();
    let sequence = SCHEMA_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let schema = format!("iam_management_scope_{}_{}", std::process::id(), sequence);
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
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .expect("connect isolated schema");
    sqlx::raw_sql(
        r#"
        CREATE TABLE iam_tenant_member (tenant_id TEXT, user_id TEXT, status TEXT);
        CREATE TABLE iam_user (
            id TEXT PRIMARY KEY, tenant_id TEXT, username TEXT, display_name TEXT, email TEXT,
            phone TEXT, status TEXT, is_deleted INTEGER DEFAULT 0
        );
        CREATE TABLE iam_organization (id TEXT PRIMARY KEY, tenant_id TEXT, status TEXT);
        CREATE TABLE iam_organization_membership (
            id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, user_id TEXT, status TEXT,
            is_primary INTEGER DEFAULT 0, display_name TEXT
        );
        CREATE TABLE iam_department (
            id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, parent_department_id TEXT,
            name TEXT, status TEXT
        );
        CREATE TABLE iam_department_assignment (
            id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT,
            organization_membership_id TEXT, user_id TEXT, department_id TEXT, status TEXT,
            effective_from TEXT, effective_to TEXT
        );
        CREATE TABLE iam_role (
            id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, code TEXT, status TEXT,
            role_class TEXT NOT NULL DEFAULT 'tenant_custom',
            standard INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE iam_permission (id TEXT PRIMARY KEY, code TEXT, status TEXT);
        CREATE TABLE iam_role_permission (
            tenant_id TEXT, role_id TEXT, permission_id TEXT
        );
        CREATE TABLE iam_role_binding (
            id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, role_id TEXT,
            principal_kind TEXT, principal_id TEXT, scope_kind TEXT, scope_id TEXT,
            effect TEXT, data_scope_kind TEXT, effective_from TEXT, effective_to TEXT, status TEXT
        );
        CREATE TABLE iam_role_exclusion (
            tenant_id TEXT, role_id TEXT, excludes_role_id TEXT, status TEXT
        );
        CREATE TABLE iam_group (
            id TEXT PRIMARY KEY, tenant_id TEXT, organization_id TEXT, status TEXT
        );
        CREATE TABLE iam_group_member (
            tenant_id TEXT, group_id TEXT, principal_kind TEXT, principal_id TEXT, status TEXT
        );
        CREATE TABLE iam_user_identity (
            id TEXT PRIMARY KEY, tenant_id TEXT, user_id TEXT, provider TEXT, subject TEXT,
            created_at TEXT
        );
        "#,
    )
    .execute(&pool)
    .await
    .expect("create IAM scope schema");
    sqlx::raw_sql(
        r#"
        INSERT INTO iam_tenant_member VALUES ('tenant-scope', 'actor', 'active');
        INSERT INTO iam_user VALUES
            ('actor', 'tenant-scope', 'actor', 'Actor', 'actor@example.test', NULL, 'active', 0),
            ('member-in', 'tenant-scope', 'member-in', 'Member In', 'in@example.test', NULL, 'active', 0),
            ('member-out', 'tenant-scope', 'member-out', 'Member Out', 'out@example.test', NULL, 'active', 0);
        INSERT INTO iam_organization VALUES ('org-scope', 'tenant-scope', 'active');
        INSERT INTO iam_organization_membership VALUES
            ('m-actor', 'tenant-scope', 'org-scope', 'actor', 'active', 1, 'Actor'),
            ('m-in', 'tenant-scope', 'org-scope', 'member-in', 'active', 1, 'Member In'),
            ('m-out', 'tenant-scope', 'org-scope', 'member-out', 'active', 1, 'Member Out');
        INSERT INTO iam_department VALUES
            ('dept-sales', 'tenant-scope', 'org-scope', NULL, 'Sales', 'active'),
            ('dept-east', 'tenant-scope', 'org-scope', 'dept-sales', 'Sales East', 'active'),
            ('dept-support', 'tenant-scope', 'org-scope', NULL, 'Support', 'active');
        INSERT INTO iam_department_assignment VALUES
            ('a-actor-sales', 'tenant-scope', 'org-scope', 'm-actor', 'actor', 'dept-sales', 'active', NULL, NULL),
            ('a-in-sales', 'tenant-scope', 'org-scope', 'm-in', 'member-in', 'dept-sales', 'active', NULL, NULL),
            ('a-in-support', 'tenant-scope', 'org-scope', 'm-in', 'member-in', 'dept-support', 'active', NULL, NULL),
            ('a-out-support', 'tenant-scope', 'org-scope', 'm-out', 'member-out', 'dept-support', 'active', NULL, NULL);
        INSERT INTO iam_user_identity VALUES
            ('identity-in', 'tenant-scope', 'member-in', 'oneid', 'one-in', '2026-01-01T00:00:00Z');
        INSERT INTO iam_role VALUES
            ('role-full', 'tenant-scope', 'org-scope', 'custom_seat_admin', 'active', 'tenant_custom', 0),
            ('role-read', 'tenant-scope', 'org-scope', 'custom_seat_reader', 'active', 'tenant_custom', 0),
            ('role-deny', 'tenant-scope', 'org-scope', 'deny_seat_manage', 'active', 'tenant_custom', 0),
            ('role-self', 'tenant-scope', 'org-scope', 'custom_self_reader', 'active', 'tenant_custom', 0);
        INSERT INTO iam_permission VALUES
            ('perm-manage', 'commerce.memberships.seats.manage', 'active'),
            ('perm-read', 'commerce.memberships.seats.read', 'active'),
            ('perm-export', 'commerce.memberships.seats.export', 'active');
        INSERT INTO iam_role_permission VALUES
            ('tenant-scope', 'role-full', 'perm-manage'),
            ('tenant-scope', 'role-full', 'perm-export'),
            ('tenant-scope', 'role-read', 'perm-read'),
            ('tenant-scope', 'role-deny', 'perm-manage'),
            ('tenant-scope', 'role-self', 'perm-read');
        INSERT INTO iam_role_binding VALUES
            ('binding-full', 'tenant-scope', 'org-scope', 'role-full', 'user', 'actor',
             'organization', 'org-scope', 'allow', 'organization', NULL, NULL, 'active'),
            ('binding-read', 'tenant-scope', 'org-scope', 'role-read', 'user', 'actor',
             'department', 'dept-sales', 'allow', 'department_and_children', NULL, NULL, 'active'),
            ('binding-deny', 'tenant-scope', 'org-scope', 'role-deny', 'user', 'actor',
             'organization', 'org-scope', 'deny', 'organization', NULL, NULL, 'active'),
            ('binding-self', 'tenant-scope', 'org-scope', 'role-self', 'organization_membership', 'm-actor',
             'organization', 'org-scope', 'allow', 'self', NULL, NULL, 'active');
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed IAM scope facts");
    admin.close().await;
    let directory = SqlxIamOrganizationDirectory::new(pool.clone());
    (pool, directory)
}

async fn decide(
    directory: &SqlxIamOrganizationDirectory,
    capability: &str,
) -> ManagementScopeDecision {
    directory
        .resolve_organization_management_scope(TENANT, ORGANIZATION, ACTOR, capability)
        .await
        .expect("resolve typed management scope")
}

#[tokio::test]
#[ignore = "requires a local PostgreSQL database for focused IAM scope verification"]
async fn live_management_scope_filters_members_and_projects_only_visible_departments() {
    let (pool, directory) = isolated_directory().await;

    assert_eq!(
        decide(&directory, organization_capability::TEAM_SEAT_MANAGE).await,
        ManagementScopeDecision::Denied,
        "the active deny overrides the full-organization manage allow"
    );
    assert_eq!(
        decide(&directory, organization_capability::TEAM_SEAT_EXPORT).await,
        ManagementScopeDecision::Allowed(ManagementScope::AllOrganization)
    );
    assert_eq!(
        decide(&directory, organization_capability::TEAM_SEAT_READ).await,
        ManagementScopeDecision::Allowed(ManagementScope::Departments {
            department_ids: vec!["dept-east".to_owned(), "dept-sales".to_owned()]
        }),
        "department_and_children expands the active bound department"
    );

    let candidates = vec!["member-in".to_owned(), "member-out".to_owned()];
    let visible = directory
        .filter_organization_member_ids_in_management_scope(
            TENANT,
            ORGANIZATION,
            &ManagementScope::Departments {
                department_ids: vec!["dept-east".to_owned(), "dept-sales".to_owned()],
            },
            &candidates,
        )
        .await
        .expect("filter scoped candidates");
    assert_eq!(visible, vec!["member-in".to_owned()]);

    let projected = directory
        .project_organization_members_in_management_scope(
            TENANT,
            ORGANIZATION,
            &ManagementScope::Departments {
                department_ids: vec!["dept-east".to_owned(), "dept-sales".to_owned()],
            },
            &["member-in".to_owned()],
        )
        .await
        .expect("project scoped member");
    assert_eq!(projected.len(), 1);
    assert_eq!(projected[0].display_name.as_deref(), Some("Member In"));
    assert_eq!(projected[0].one_id.as_deref(), Some("one-in"));
    assert_eq!(
        projected[0]
            .departments
            .iter()
            .map(|department| department.department_id.as_str())
            .collect::<Vec<_>>(),
        vec!["dept-sales"],
        "the out-of-scope Support department must not be disclosed"
    );

    sqlx::query("UPDATE iam_role_binding SET status = 'inactive' WHERE id = 'binding-read'")
        .execute(&pool)
        .await
        .expect("remove the restricted binding");
    assert_eq!(
        decide(&directory, organization_capability::TEAM_SEAT_READ).await,
        ManagementScopeDecision::Allowed(ManagementScope::SelfOnly),
        "a removed binding is ineffective on the next resolution"
    );
    assert!(
        directory
            .filter_organization_member_ids_in_management_scope(
                TENANT,
                ORGANIZATION,
                &ManagementScope::SelfOnly,
                &candidates,
            )
            .await
            .expect("filter self-only candidates")
            .is_empty(),
        "self-only never authorizes the team roster"
    );
}

#[tokio::test]
#[ignore = "requires a local PostgreSQL database for focused IAM scope verification"]
async fn organization_management_scope_inherits_only_standard_system_role_definitions() {
    let (pool, directory) = isolated_directory().await;
    sqlx::raw_sql(
        r#"
        INSERT INTO iam_tenant_member (tenant_id, user_id, status) VALUES
            ('tenant-scope', 'actor-fallback', 'active'),
            ('tenant-scope', 'actor-unmarked', 'active'),
            ('tenant-scope', 'actor-other-role', 'active'),
            ('tenant-scope', 'actor-other-binding', 'active');
        INSERT INTO iam_user
            (id, tenant_id, username, display_name, email, phone, status, is_deleted) VALUES
            ('actor-fallback', 'tenant-scope', 'actor-fallback', 'Actor Fallback',
             'fallback@example.test', NULL, 'active', 0),
            ('actor-unmarked', 'tenant-scope', 'actor-unmarked', 'Actor Unmarked',
             'unmarked@example.test', NULL, 'active', 0),
            ('actor-other-role', 'tenant-scope', 'actor-other-role', 'Actor Other Role',
             'other-role@example.test', NULL, 'active', 0),
            ('actor-other-binding', 'tenant-scope', 'actor-other-binding', 'Actor Other Binding',
             'other-binding@example.test', NULL, 'active', 0);
        INSERT INTO iam_organization_membership
            (id, tenant_id, organization_id, user_id, status, is_primary, display_name) VALUES
            ('m-actor-fallback', 'tenant-scope', 'org-scope', 'actor-fallback', 'active', 1,
             'Actor Fallback'),
            ('m-actor-unmarked', 'tenant-scope', 'org-scope', 'actor-unmarked', 'active', 1,
             'Actor Unmarked'),
            ('m-actor-other-role', 'tenant-scope', 'org-scope', 'actor-other-role', 'active', 1,
             'Actor Other Role'),
            ('m-actor-other-binding', 'tenant-scope', 'org-scope', 'actor-other-binding', 'active', 1,
             'Actor Other Binding');
        INSERT INTO iam_role
            (id, tenant_id, organization_id, code, status, role_class, standard) VALUES
            ('role-zero-custom', 'tenant-scope', '0', 'custom_zero_seat_export', 'active',
             'tenant_custom', 0),
            ('role-zero-platform', 'tenant-scope', '0', 'platform_zero_seat_manage', 'active',
             'platform_standard', 1),
            ('role-zero-domain', 'tenant-scope', '0', 'domain_zero_seat_read', 'active',
             'domain_standard', 1),
            ('role-zero-class-only', 'tenant-scope', '0', 'platform_zero_unmarked_export', 'active',
             'platform_standard', 0),
            ('role-other-org', 'tenant-scope', 'org-other', 'other_org_seat_manage', 'active',
             'platform_standard', 1);
        INSERT INTO iam_role_permission (tenant_id, role_id, permission_id) VALUES
            ('tenant-scope', 'role-zero-custom', 'perm-export'),
            ('tenant-scope', 'role-zero-platform', 'perm-manage'),
            ('tenant-scope', 'role-zero-domain', 'perm-read'),
            ('tenant-scope', 'role-zero-class-only', 'perm-export'),
            ('tenant-scope', 'role-other-org', 'perm-manage');
        INSERT INTO iam_role_binding
            (id, tenant_id, organization_id, role_id, principal_kind, principal_id, scope_kind,
             scope_id, effect, data_scope_kind, effective_from, effective_to, status) VALUES
            ('binding-zero-custom', 'tenant-scope', 'org-scope', 'role-zero-custom', 'user',
             'actor-fallback', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL,
             'active'),
            ('binding-zero-platform', 'tenant-scope', 'org-scope', 'role-zero-platform', 'user',
             'actor-fallback', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL,
             'active'),
            ('binding-zero-domain', 'tenant-scope', 'org-scope', 'role-zero-domain', 'user',
             'actor-fallback', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL,
             'active'),
            ('binding-zero-class-only', 'tenant-scope', 'org-scope', 'role-zero-class-only', 'user',
             'actor-unmarked', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL,
             'active'),
            ('binding-other-role', 'tenant-scope', 'org-scope', 'role-other-org', 'user',
             'actor-other-role', 'organization', 'org-scope', 'allow', 'organization', NULL, NULL,
             'active'),
            ('binding-other-organization', 'tenant-scope', 'org-other', 'role-zero-platform', 'user',
             'actor-other-binding', 'organization', 'org-other', 'allow', 'organization', NULL, NULL,
             'active');
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed organization-global role fallback facts");

    let resolve = |actor: &'static str, capability: &'static str| {
        let directory = &directory;
        async move {
            directory
                .resolve_organization_management_scope(TENANT, ORGANIZATION, actor, capability)
                .await
                .expect("resolve typed management scope")
        }
    };

    assert_eq!(
        resolve("actor-fallback", organization_capability::TEAM_SEAT_EXPORT).await,
        ManagementScopeDecision::Denied,
        "a tenant_custom role at organization_id = 0 must not grant an organization caller"
    );
    assert_eq!(
        resolve("actor-fallback", organization_capability::TEAM_SEAT_MANAGE).await,
        ManagementScopeDecision::Allowed(ManagementScope::AllOrganization),
        "a platform_standard role definition at organization_id = 0 is inherited"
    );
    assert_eq!(
        resolve("actor-fallback", organization_capability::TEAM_SEAT_READ).await,
        ManagementScopeDecision::Allowed(ManagementScope::AllOrganization),
        "a domain_standard role definition at organization_id = 0 is inherited"
    );
    assert_eq!(
        resolve("actor-unmarked", organization_capability::TEAM_SEAT_EXPORT).await,
        ManagementScopeDecision::Denied,
        "the standard discriminator must be set even when role_class is platform_standard"
    );
    assert_eq!(
        resolve(
            "actor-other-role",
            organization_capability::TEAM_SEAT_MANAGE
        )
        .await,
        ManagementScopeDecision::Denied,
        "another organization's role definition is never inherited"
    );
    assert_eq!(
        resolve(
            "actor-other-binding",
            organization_capability::TEAM_SEAT_MANAGE
        )
        .await,
        ManagementScopeDecision::Denied,
        "a binding owned by another organization is never applied"
    );
}

#[test]
fn deleting_an_iam_role_only_changes_iam_authorization_state() {
    let source =
        include_str!("../../../crates/sdkwork-routes-iam-backend-api/src/directory_crud.impl.rs");
    let delete_block = source
        .split("async fn soft_delete_role_record(")
        .nth(1)
        .expect("IAM role soft-delete implementation")
        .split("async fn create_role(")
        .next()
        .expect("end of IAM role soft-delete implementation");
    assert!(delete_block.contains("UPDATE iam_role SET status = 'disabled'"));
    assert!(delete_block.contains("revoke_role_bindings_tx("));
    assert!(
        !delete_block.contains("membership_"),
        "deleting an IAM role must not touch membership seat/subscription rows"
    );
}
