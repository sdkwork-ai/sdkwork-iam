//! Enterprise order listing and cancellation against PostgreSQL query semantics.
//!
//! Covers the two owning-module gaps the enterprise-admin console recorded:
//! the publisher order list must work without a required publisher application
//! id (the application is an optional filter), and the cancel command must
//! persist and audit its optional, bounded reason. The fixtures are temporary
//! tables so the test exercises the real SQL without a migrated database.
//!
//! Run with `SDKWORK_DATABASE_URL=... cargo test -p sdkwork-iam-web-adapter \
//! --test enterprise_order_cancel_postgres -- --ignored`.

use sdkwork_iam_web_adapter::{
    cancel_enterprise_order, cancel_enterprise_order_with_command, list_enterprise_order_events,
    list_enterprise_orders, EnterpriseOrderCancelCommand,
};
use sqlx::{postgres::PgPoolOptions, PgPool};

async fn connect() -> Option<PgPool> {
    let url = std::env::var("SDKWORK_DATABASE_URL").ok()?;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(url.trim())
        .await
        .ok()?;
    sqlx::query(
        "CREATE TEMP TABLE iam_application_enterprise_order ( \
           id TEXT PRIMARY KEY, order_no TEXT NOT NULL, tenant_id TEXT NOT NULL, \
           organization_id TEXT NOT NULL DEFAULT '0', application_id TEXT NOT NULL, \
           enterprise_tenant_id TEXT NOT NULL, \
           enterprise_organization_id TEXT NOT NULL DEFAULT '0', \
           enterprise_name TEXT NOT NULL, authorization_mode TEXT NOT NULL, \
           seat_count INTEGER, seat_name TEXT, duration_months INTEGER NOT NULL, \
           order_status TEXT NOT NULL, contact_name TEXT NOT NULL, \
           contact_phone TEXT NOT NULL, authorized_at TIMESTAMPTZ, \
           expires_at TIMESTAMPTZ, terminated_at TIMESTAMPTZ, \
           termination_reason TEXT, termination_note TEXT, cancellation_reason TEXT, \
           created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), \
           updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), \
           updated_by TEXT NOT NULL DEFAULT 'seed', deleted_at TIMESTAMPTZ, \
           version BIGINT NOT NULL DEFAULT 0)",
    )
    .execute(&pool)
    .await
    .expect("create temporary enterprise orders");
    sqlx::query(
        "CREATE TEMP TABLE iam_application_enterprise_order_link ( \
           id TEXT PRIMARY KEY, tenant_id TEXT NOT NULL, order_id TEXT NOT NULL, \
           link_kind TEXT NOT NULL DEFAULT 'authorize', \
           token_hash TEXT NOT NULL DEFAULT 'seed', \
           link_status TEXT NOT NULL DEFAULT 'active', \
           issued_by TEXT NOT NULL DEFAULT 'seed', \
           issued_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), expires_at TIMESTAMPTZ, \
           consumed_at TIMESTAMPTZ, consumed_by TEXT, revoked_at TIMESTAMPTZ, \
           created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), \
           updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), \
           version BIGINT NOT NULL DEFAULT 0)",
    )
    .execute(&pool)
    .await
    .expect("create temporary enterprise order links");
    sqlx::query(
        "CREATE TEMP TABLE iam_application_enterprise_order_event ( \
           id TEXT PRIMARY KEY, tenant_id TEXT NOT NULL, order_id TEXT NOT NULL, \
           event_type TEXT NOT NULL, actor_kind TEXT NOT NULL, actor_id TEXT, \
           payload_json TEXT NOT NULL DEFAULT '{}', \
           created_at TIMESTAMPTZ NOT NULL DEFAULT NOW())",
    )
    .execute(&pool)
    .await
    .expect("create temporary enterprise order events");
    // The publisher order list runs the expiry sweep first; this fixture only
    // needs the columns that sweep writes.
    sqlx::query(
        "CREATE TEMP TABLE iam_application_enterprise_seat ( \
           tenant_id TEXT NOT NULL, order_id TEXT NOT NULL, \
           seat_status TEXT NOT NULL, released_by TEXT, released_at TIMESTAMPTZ, \
           updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), \
           version BIGINT NOT NULL DEFAULT 0)",
    )
    .execute(&pool)
    .await
    .expect("create temporary enterprise seats");
    Some(pool)
}

#[allow(clippy::too_many_arguments)]
async fn seed_order(
    pg: &PgPool,
    id: &str,
    publisher_tenant_id: &str,
    application_id: &str,
    status: &str,
    deleted: bool,
) {
    sqlx::query(
        "INSERT INTO iam_application_enterprise_order \
         (id, order_no, tenant_id, application_id, enterprise_tenant_id, enterprise_name, \
          authorization_mode, duration_months, order_status, contact_name, contact_phone, deleted_at) \
         VALUES ($1, $2, $3, $4, 'grantee', 'Grantee Ltd', 'seat', 12, $5, 'Ada', '13800138000', \
                 CASE WHEN $6 THEN NOW() ELSE NULL END)",
    )
    .bind(id)
    .bind(format!("EO-{id}"))
    .bind(publisher_tenant_id)
    .bind(application_id)
    .bind(status)
    .bind(deleted)
    .execute(pg)
    .await
    .expect("insert enterprise order");
    sqlx::query(
        "INSERT INTO iam_application_enterprise_order_link \
         (id, tenant_id, order_id, link_status) VALUES ($1, $2, $3, 'active')",
    )
    .bind(format!("link-{id}"))
    .bind(publisher_tenant_id)
    .bind(id)
    .execute(pg)
    .await
    .expect("insert enterprise order link");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (SDKWORK_DATABASE_URL)"]
async fn the_publisher_order_list_works_without_a_required_application_id() {
    let Some(pg) = connect().await else {
        eprintln!("skipping: SDKWORK_DATABASE_URL is not configured");
        return;
    };
    seed_order(
        &pg,
        "app-a-pending",
        "publisher",
        "app_a",
        "pending_authorization",
        false,
    )
    .await;
    seed_order(&pg, "app-b-active", "publisher", "app_b", "active", false).await;
    // Neither another tenant's order nor a soft-deleted row may leak into the
    // list: the tenant predicate and the deleted-at predicate stay required.
    seed_order(&pg, "other-tenant", "other", "app_a", "active", false).await;
    seed_order(&pg, "deleted", "publisher", "app_a", "active", true).await;

    // No application id at all: the tenant-wide publisher collection.
    let (orders, total) = list_enterprise_orders(&pg, "publisher", "0", None, None, 20, 0)
        .await
        .expect("list every published order");
    assert_eq!(total, 2, "only the publisher's live orders are listed");
    let mut ids: Vec<&str> = orders.iter().map(|order| order.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec!["app-a-pending", "app-b-active"]);

    // The application id is an optional filter, not a required selector.
    let (filtered, filtered_total) =
        list_enterprise_orders(&pg, "publisher", "0", Some("app_a"), None, 20, 0)
            .await
            .expect("list one application's orders");
    assert_eq!(filtered_total, 1);
    assert_eq!(filtered[0].id, "app-a-pending");

    // The status filter still narrows the tenant-wide list.
    let (active, active_total) =
        list_enterprise_orders(&pg, "publisher", "0", None, Some("active"), 20, 0)
            .await
            .expect("list active published orders");
    assert_eq!(active_total, 1);
    assert_eq!(active[0].id, "app-b-active");
}

#[tokio::test]
#[ignore = "requires PostgreSQL (SDKWORK_DATABASE_URL)"]
async fn the_publisher_order_list_binds_the_resolved_organization_scope() {
    let Some(pg) = connect().await else {
        eprintln!("skipping: SDKWORK_DATABASE_URL is not configured");
        return;
    };
    seed_order(&pg, "org-a", "publisher", "app_a", "active", false).await;
    seed_order(&pg, "org-b", "publisher", "app_a", "active", false).await;
    seed_order(&pg, "tenant-wide", "publisher", "app_a", "active", false).await;
    for (id, organization) in [("org-a", "org_a"), ("org-b", "org_b")] {
        sqlx::query(
            "UPDATE iam_application_enterprise_order SET organization_id = $2 WHERE id = $1",
        )
        .bind(id)
        .bind(organization)
        .execute(&pg)
        .await
        .expect("assign the publisher organization");
    }

    let (org_a, org_a_total) =
        list_enterprise_orders(&pg, "publisher", "org_a", None, None, 20, 0)
            .await
            .expect("list one organization's published orders");
    assert_eq!(org_a_total, 1);
    assert_eq!(org_a[0].id, "org-a");

    let (tenant_wide, tenant_total) =
        list_enterprise_orders(&pg, "publisher", "0", None, None, 20, 0)
            .await
            .expect("list the tenant-level published orders");
    assert_eq!(tenant_total, 1);
    assert_eq!(tenant_wide[0].id, "tenant-wide");

    let (org_c, org_c_total) =
        list_enterprise_orders(&pg, "publisher", "org_c", None, None, 20, 0)
            .await
            .expect("list another organization's published orders");
    assert_eq!(org_c_total, 0);
    assert!(org_c.is_empty());
}

#[tokio::test]
#[ignore = "requires PostgreSQL (SDKWORK_DATABASE_URL)"]
async fn cancel_persists_and_audits_the_optional_reason() {
    let Some(pg) = connect().await else {
        eprintln!("skipping: SDKWORK_DATABASE_URL is not configured");
        return;
    };
    seed_order(
        &pg,
        "with-reason",
        "publisher",
        "app_a",
        "pending_authorization",
        false,
    )
    .await;
    seed_order(
        &pg,
        "without-reason",
        "publisher",
        "app_a",
        "pending_authorization",
        false,
    )
    .await;
    seed_order(
        &pg,
        "too-long",
        "publisher",
        "app_a",
        "pending_authorization",
        false,
    )
    .await;

    // Reason supplied: trimmed, persisted on the order, mirrored in the ledger
    // payload, and the one-time authorization link is revoked.
    let command = EnterpriseOrderCancelCommand {
        reason: Some("  duplicate purchase  ".to_owned()),
    };
    let cancelled =
        cancel_enterprise_order_with_command(&pg, "publisher", "admin-1", "with-reason", &command)
            .await
            .expect("cancel with a reason");
    assert_eq!(cancelled.order_status, "cancelled");
    assert_eq!(
        cancelled.cancellation_reason.as_deref(),
        Some("duplicate purchase")
    );
    let events = list_enterprise_order_events(&pg, "publisher", "with-reason")
        .await
        .expect("list cancelled events");
    let cancelled_event = events
        .iter()
        .find(|event| event.event_type == "cancelled")
        .expect("the cancel event is recorded");
    assert_eq!(cancelled_event.actor_kind, "publisher");
    assert_eq!(cancelled_event.actor_id.as_deref(), Some("admin-1"));
    assert_eq!(cancelled_event.payload["reason"], "duplicate purchase");
    let link_status: String = sqlx::query_scalar(
        "SELECT link_status FROM iam_application_enterprise_order_link WHERE order_id = 'with-reason'",
    )
    .fetch_one(&pg)
    .await
    .expect("load cancelled order link");
    assert_eq!(link_status, "revoked", "cancelling revokes the live link");

    // Reason omitted: the backward-compatible bare cancel stays valid and the
    // ledger event carries no reason.
    let cancelled = cancel_enterprise_order(&pg, "publisher", "admin-1", "without-reason")
        .await
        .expect("cancel without a reason");
    assert_eq!(cancelled.order_status, "cancelled");
    assert_eq!(cancelled.cancellation_reason, None);
    let events = list_enterprise_order_events(&pg, "publisher", "without-reason")
        .await
        .expect("list cancelled events");
    let cancelled_event = events
        .iter()
        .find(|event| event.event_type == "cancelled")
        .expect("the cancel event is recorded");
    assert_eq!(cancelled_event.payload, serde_json::json!({}));

    // Validation failure: an over-long reason is rejected before any write, so
    // the order is still cancellable and no event is appended.
    let command = EnterpriseOrderCancelCommand {
        reason: Some("x".repeat(201)),
    };
    let error =
        cancel_enterprise_order_with_command(&pg, "publisher", "admin-1", "too-long", &command)
            .await
            .expect_err("an over-long reason must fail validation");
    assert!(
        error.starts_with("enterprise_order_invalid:"),
        "validation failures must classify as invalid input, got: {error}"
    );
    let status: String = sqlx::query_scalar(
        "SELECT order_status FROM iam_application_enterprise_order WHERE id = 'too-long'",
    )
    .fetch_one(&pg)
    .await
    .expect("reload order after failed cancel");
    assert_eq!(
        status, "pending_authorization",
        "a rejected reason must not mutate the order"
    );
    assert!(
        list_enterprise_order_events(&pg, "publisher", "too-long")
            .await
            .expect("list events after failed cancel")
            .is_empty(),
        "a rejected reason must not append a lifecycle event"
    );
}
