//! Effective installation access with permission-group expansion, against a real
//! migrated and seeded PostgreSQL catalog.
//!
//! Run with:
//! `SDKWORK_DATABASE_URL=postgresql://... cargo test -p sdkwork-iam-web-adapter --test installation_permission_groups_postgres -- --ignored`
//!
//! The test skips when `SDKWORK_DATABASE_URL` is unset, when the 0079 catalog
//! tables are not present, or when the test database has no seeded group.

use sdkwork_iam_web_adapter::{
    effective_installation_access_permissions, enable_tenant_application,
    ensure_access_permission_groups_resolvable, expand_installation_access_permission_groups,
    provision_tenant_application, ApplicationOwnershipScope, TenantApplication,
    TenantApplicationProvisionCommand,
};
use serde_json::json;
use sqlx::postgres::{PgPoolOptions, PgRow};
use sqlx::{PgPool, Row};

fn database_url() -> Option<String> {
    std::env::var("SDKWORK_DATABASE_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

async fn connect() -> Option<PgPool> {
    let url = database_url()?;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .ok()?;
    let migrated: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM information_schema.tables \
         WHERE table_name = 'iam_permission_group'",
    )
    .fetch_one(&pool)
    .await
    .ok()?;
    if migrated == 0 {
        eprintln!("skipping: migration 0079 has not been applied");
        return None;
    }
    Some(pool)
}

async fn sample_group(pg: &PgPool) -> Option<String> {
    let row: Option<PgRow> = sqlx::query(
        "SELECT g.code FROM iam_permission_group g \
         JOIN iam_permission p ON p.group_code = g.code \
         WHERE g.status = 'active' AND g.kind <> 'platform' \
           AND COALESCE(p.status, 'active') <> 'retired' \
         ORDER BY g.code LIMIT 1",
    )
    .fetch_optional(pg)
    .await
    .ok()?;
    row.map(|row| row.get::<String, _>(0))
}

fn installation(access_permissions: Vec<String>, groups: Vec<String>) -> TenantApplication {
    TenantApplication {
        id: "tapp-group-expansion-test".to_owned(),
        app_id: "app-group-expansion-test".to_owned(),
        tenant_id: "100001".to_owned(),
        organization_id: "0".to_owned(),
        instance_key: "group-expansion-test".to_owned(),
        display_name: "Group Expansion Test".to_owned(),
        environment: "production".to_owned(),
        application_type: "api".to_owned(),
        status: "enabled".to_owned(),
        primary_domain: Some("group-expansion.example.test".to_owned()),
        access_permissions,
        access_permission_groups: groups,
        runtime_config: json!({}),
        deploy_application_id: None,
        ownership_scope: ApplicationOwnershipScope::Tenant,
        owner_user_id: None,
    }
}

#[tokio::test]
#[ignore = "requires a migrated and seeded PostgreSQL catalog (0079)"]
async fn installation_group_references_expand_into_effective_access() {
    let Some(pg) = connect().await else {
        return;
    };
    let Some(group) = sample_group(&pg).await else {
        eprintln!("skipping: test database has no seeded permission group");
        return;
    };
    let member_rows = sqlx::query(
        "SELECT p.code FROM iam_permission p \
         WHERE p.group_code = $1 AND COALESCE(p.status, 'active') <> 'retired' \
         ORDER BY p.code",
    )
    .bind(&group)
    .fetch_all(&pg)
    .await
    .expect("load group members");
    let members: Vec<String> = member_rows.into_iter().map(|row| row.get(0)).collect();
    assert!(!members.is_empty(), "active group must have members");

    ensure_access_permission_groups_resolvable(&pg, &[group.clone()])
        .await
        .expect("active non-platform group resolves");

    let expanded = expand_installation_access_permission_groups(&pg, &[group.clone()])
        .await
        .expect("group expands");
    for member in &members {
        assert!(expanded.contains(member), "expansion must include {member}");
    }

    let explicit = "explicit.kept.permission".to_owned();
    let installation = installation(vec![explicit.clone()], vec![group.clone()]);
    let effective = effective_installation_access_permissions(&pg, &installation)
        .await
        .expect("effective access resolves");
    assert!(
        effective.contains(&explicit),
        "explicit codes are preserved"
    );
    for member in &members {
        assert!(
            effective.contains(member),
            "effective set must include {member}"
        );
    }

    let unknown = ensure_access_permission_groups_resolvable(&pg, &["missing.group".to_owned()])
        .await
        .expect_err("unknown group must fail closed");
    assert!(unknown.contains("unknown permission group"), "{unknown}");
    let unknown_expansion =
        expand_installation_access_permission_groups(&pg, &["missing.group".to_owned()])
            .await
            .expect_err("unknown group must fail closed");
    assert!(
        unknown_expansion.contains("unknown permission group"),
        "{unknown_expansion}"
    );
}

#[tokio::test]
#[ignore = "requires a migrated and seeded PostgreSQL catalog (0079)"]
async fn provisioning_persists_group_references_and_enable_accepts_them() {
    let Some(pg) = connect().await else {
        return;
    };
    let Some(group) = sample_group(&pg).await else {
        eprintln!("skipping: test database has no seeded permission group");
        return;
    };
    let tenant_exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM iam_tenant WHERE id = '100001' AND status = 'active'",
    )
    .fetch_one(&pg)
    .await
    .unwrap_or(0);
    if tenant_exists == 0 {
        eprintln!("skipping: default tenant 100001 is not seeded");
        return;
    }
    let suffix = uuid::Uuid::now_v7().simple().to_string();
    let command = TenantApplicationProvisionCommand {
        tenant_id: "100001".to_owned(),
        organization_id: "0".to_owned(),
        app_id: None,
        instance_key: format!("group-provision-{suffix}"),
        display_name: "Group Provision Test".to_owned(),
        environment: "production".to_owned(),
        application_type: Some("api".to_owned()),
        primary_domain: Some(format!("group-provision-{suffix}.example.test")),
        access_permissions: Vec::new(),
        access_permission_groups: vec![group.clone()],
        runtime_config: json!({}),
        deploy_application_id: Some(format!("deploy-group-provision-{suffix}")),
        ownership_scope: None,
        owner_user_id: None,
        provisioning_idempotency_key: Some(format!("idem-group-provision-{suffix}")),
    };
    let installation = provision_tenant_application(&pg, &command)
        .await
        .expect("provisioning with a group reference succeeds");
    assert_eq!(installation.access_permission_groups, vec![group.clone()]);
    assert!(installation.access_permissions.is_empty());

    let enabled = enable_tenant_application(&pg, "100001", &installation.id)
        .await
        .expect("enable accepts group-derived access");
    assert_eq!(enabled.status, "enabled");
    let effective = effective_installation_access_permissions(&pg, &enabled)
        .await
        .expect("effective access resolves");
    assert!(
        !effective.is_empty(),
        "linked group grants at least one permission"
    );
}
