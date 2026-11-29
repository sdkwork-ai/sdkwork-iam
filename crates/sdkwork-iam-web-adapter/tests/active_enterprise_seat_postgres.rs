//! PostgreSQL query contracts for read-only active enterprise seat resolution.
//!
//! Run with `SDKWORK_DATABASE_URL=... cargo test -p sdkwork-iam-web-adapter \
//! --test active_enterprise_seat_postgres -- --ignored`.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sdkwork_iam_context_service::{
    ActiveEnterpriseSeat, ActiveEnterpriseSeatError, ActiveEnterpriseSeatResolver,
};
use sdkwork_iam_web_adapter::PostgresActiveEnterpriseSeatResolver;
use sqlx::{postgres::PgPoolOptions, PgPool};

async fn connect() -> Option<PgPool> {
    let url = std::env::var("SDKWORK_DATABASE_URL").ok()?;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(url.trim())
        .await
        .expect("connect to configured PostgreSQL test database");
    sqlx::raw_sql(
        r#"
        CREATE TEMP TABLE iam_application_enterprise_order (
            id TEXT PRIMARY KEY,
            order_no TEXT NOT NULL,
            tenant_id TEXT NOT NULL,
            application_id TEXT NOT NULL,
            enterprise_tenant_id TEXT NOT NULL,
            enterprise_organization_id TEXT NOT NULL,
            authorization_mode TEXT NOT NULL,
            order_status TEXT NOT NULL,
            expires_at TIMESTAMPTZ,
            deleted_at TIMESTAMPTZ,
            seat_name TEXT
        );
        CREATE TEMP TABLE iam_application_enterprise_seat_blacklist (
            id TEXT PRIMARY KEY,
            tenant_id TEXT NOT NULL,
            order_id TEXT NOT NULL,
            application_id TEXT NOT NULL,
            user_id TEXT NOT NULL
        );
        CREATE TEMP TABLE iam_application_enterprise_seat (
            id TEXT PRIMARY KEY,
            tenant_id TEXT NOT NULL,
            organization_id TEXT NOT NULL,
            order_id TEXT NOT NULL,
            application_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            seat_status TEXT NOT NULL,
            assigned_at TIMESTAMPTZ NOT NULL,
            allocation_method TEXT NOT NULL,
            policy_id TEXT
        );
        "#,
    )
    .execute(&pool)
    .await
    .expect("create temporary active-seat schema");
    Some(pool)
}

fn timestamp(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .expect("valid fixed timestamp")
        .with_timezone(&Utc)
}

struct OrderSeed<'a> {
    id: &'a str,
    order_no: &'a str,
    enterprise_tenant_id: &'a str,
    enterprise_organization_id: &'a str,
    application_id: &'a str,
    authorization_mode: &'a str,
    order_status: &'a str,
    expires_at: Option<DateTime<Utc>>,
    deleted_at: Option<DateTime<Utc>>,
    seat_name: Option<&'a str>,
}

async fn seed_order(pg: &PgPool, order: OrderSeed<'_>) {
    sqlx::query(
        "INSERT INTO iam_application_enterprise_order \
         (id, order_no, tenant_id, application_id, enterprise_tenant_id, \
          enterprise_organization_id, authorization_mode, order_status, expires_at, \
          deleted_at, seat_name) \
         VALUES ($1, $2, 'publisher', $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(order.id)
    .bind(order.order_no)
    .bind(order.application_id)
    .bind(order.enterprise_tenant_id)
    .bind(order.enterprise_organization_id)
    .bind(order.authorization_mode)
    .bind(order.order_status)
    .bind(order.expires_at)
    .bind(order.deleted_at)
    .bind(order.seat_name)
    .execute(pg)
    .await
    .expect("seed enterprise order");
}

struct SeatSeed<'a> {
    id: &'a str,
    tenant_id: &'a str,
    organization_id: &'a str,
    order_id: &'a str,
    application_id: &'a str,
    user_id: &'a str,
    seat_status: &'a str,
    assigned_at: DateTime<Utc>,
    allocation_method: &'a str,
    policy_id: Option<&'a str>,
}

async fn seed_seat(pg: &PgPool, seat: SeatSeed<'_>) {
    sqlx::query(
        "INSERT INTO iam_application_enterprise_seat \
         (id, tenant_id, organization_id, order_id, application_id, user_id, \
          seat_status, assigned_at, allocation_method, policy_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(seat.id)
    .bind(seat.tenant_id)
    .bind(seat.organization_id)
    .bind(seat.order_id)
    .bind(seat.application_id)
    .bind(seat.user_id)
    .bind(seat.seat_status)
    .bind(seat.assigned_at)
    .bind(seat.allocation_method)
    .bind(seat.policy_id)
    .execute(pg)
    .await
    .expect("seed enterprise seat");
}

async fn assert_not_found(
    resolver: &PostgresActiveEnterpriseSeatResolver,
    tenant: &str,
    organization: &str,
    user: &str,
    application: &str,
) {
    let result = resolver
        .resolve_active_seat(tenant, organization, user, application)
        .await;
    assert!(
        matches!(result, Err(ActiveEnterpriseSeatError::NotFound)),
        "unexpected result: {result:?}"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (SDKWORK_DATABASE_URL)"]
async fn resolves_order_wildcard_and_preserves_opaque_text_identifiers() {
    let Some(pg) = connect().await else {
        eprintln!("skipping: SDKWORK_DATABASE_URL is not configured");
        return;
    };
    let tenant = "900719925474099312345";
    let organization = "000000000000000000099";
    let user = "000000000000000000001";
    let application = "app-'quoted'";
    let order_id = "000900719925474099312345";
    let seat_id = "000800719925474099312345";
    let policy_id = "000700719925474099312345";
    let assigned_at = timestamp("2026-11-01T12:34:56Z");

    seed_order(
        &pg,
        OrderSeed {
            id: order_id,
            order_no: "EO-TEXT-1",
            enterprise_tenant_id: tenant,
            enterprise_organization_id: "0",
            application_id: application,
            authorization_mode: "seat",
            order_status: "active",
            expires_at: Some(timestamp("2099-01-01T00:00:00Z")),
            deleted_at: None,
            seat_name: Some("Professional"),
        },
    )
    .await;
    seed_seat(
        &pg,
        SeatSeed {
            id: seat_id,
            tenant_id: tenant,
            organization_id: organization,
            order_id,
            application_id: application,
            user_id: user,
            seat_status: "active",
            assigned_at,
            allocation_method: "department_auto",
            policy_id: Some(policy_id),
        },
    )
    .await;

    let resolver = PostgresActiveEnterpriseSeatResolver::new(Arc::new(pg));
    let seat = resolver
        .resolve_active_seat(tenant, organization, user, application)
        .await
        .expect("unique active seat");

    assert_eq!(
        seat,
        ActiveEnterpriseSeat {
            application_id: application.to_owned(),
            enterprise_tenant_id: tenant.to_owned(),
            enterprise_organization_id: "0".to_owned(),
            order_id: order_id.to_owned(),
            order_no: "EO-TEXT-1".to_owned(),
            seat_id: seat_id.to_owned(),
            user_id: user.to_owned(),
            organization_id: organization.to_owned(),
            seat_name: Some("Professional".to_owned()),
            allocation_method: "department_auto".to_owned(),
            policy_id: Some(policy_id.to_owned()),
            assigned_at,
        }
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL (SDKWORK_DATABASE_URL)"]
async fn rejects_wrong_scope_mode_status_expiry_deletion_and_released_seat() {
    let Some(pg) = connect().await else {
        eprintln!("skipping: SDKWORK_DATABASE_URL is not configured");
        return;
    };
    seed_order(
        &pg,
        OrderSeed {
            id: "order-1",
            order_no: "EO-1",
            enterprise_tenant_id: "enterprise",
            enterprise_organization_id: "org-1",
            application_id: "app-1",
            authorization_mode: "seat",
            order_status: "active",
            expires_at: Some(timestamp("2099-01-01T00:00:00Z")),
            deleted_at: None,
            seat_name: None,
        },
    )
    .await;
    seed_seat(
        &pg,
        SeatSeed {
            id: "seat-1",
            tenant_id: "enterprise",
            organization_id: "org-1",
            order_id: "order-1",
            application_id: "app-1",
            user_id: "alice",
            seat_status: "active",
            assigned_at: timestamp("2026-11-01T12:34:56Z"),
            allocation_method: "manual",
            policy_id: None,
        },
    )
    .await;
    let resolver = PostgresActiveEnterpriseSeatResolver::new(Arc::new(pg.clone()));

    for (tenant, organization, user, application) in [
        ("other-enterprise", "org-1", "alice", "app-1"),
        ("enterprise", "org-other", "alice", "app-1"),
        ("enterprise", "org-1", "bob", "app-1"),
        ("enterprise", "org-1", "alice", "app-other"),
    ] {
        assert_not_found(&resolver, tenant, organization, user, application).await;
    }

    sqlx::query("UPDATE iam_application_enterprise_order SET authorization_mode = 'all_members' WHERE id = $1")
        .bind("order-1")
        .execute(&pg)
        .await
        .expect("change authorization mode");
    assert_not_found(&resolver, "enterprise", "org-1", "alice", "app-1").await;

    sqlx::query("UPDATE iam_application_enterprise_order SET authorization_mode = 'seat', order_status = 'cancelled' WHERE id = $1")
        .bind("order-1")
        .execute(&pg)
        .await
        .expect("change order status");
    assert_not_found(&resolver, "enterprise", "org-1", "alice", "app-1").await;

    sqlx::query("UPDATE iam_application_enterprise_order SET order_status = 'active', expires_at = $2 WHERE id = $1")
        .bind("order-1")
        .bind(timestamp("2020-01-01T00:00:00Z"))
        .execute(&pg)
        .await
        .expect("expire order");
    assert_not_found(&resolver, "enterprise", "org-1", "alice", "app-1").await;

    sqlx::query("UPDATE iam_application_enterprise_order SET expires_at = $2, deleted_at = $3 WHERE id = $1")
        .bind("order-1")
        .bind(timestamp("2099-01-01T00:00:00Z"))
        .bind(timestamp("2026-11-02T00:00:00Z"))
        .execute(&pg)
        .await
        .expect("delete order");
    assert_not_found(&resolver, "enterprise", "org-1", "alice", "app-1").await;

    sqlx::query("UPDATE iam_application_enterprise_order SET deleted_at = NULL WHERE id = $1")
        .bind("order-1")
        .execute(&pg)
        .await
        .expect("restore order");
    sqlx::query(
        "INSERT INTO iam_application_enterprise_seat_blacklist \
         (id, tenant_id, order_id, application_id, user_id) \
         VALUES ('blacklist-1', 'enterprise', 'order-1', 'app-1', 'alice')",
    )
    .execute(&pg)
    .await
    .expect("blacklist active seat user");
    assert_not_found(&resolver, "enterprise", "org-1", "alice", "app-1").await;
    sqlx::query("DELETE FROM iam_application_enterprise_seat_blacklist WHERE id = $1")
        .bind("blacklist-1")
        .execute(&pg)
        .await
        .expect("remove blacklist entry");
    sqlx::query(
        "UPDATE iam_application_enterprise_seat SET seat_status = 'released' WHERE id = $1",
    )
    .bind("seat-1")
    .execute(&pg)
    .await
    .expect("release seat");
    assert_not_found(&resolver, "enterprise", "org-1", "alice", "app-1").await;
}

#[tokio::test]
#[ignore = "requires PostgreSQL (SDKWORK_DATABASE_URL)"]
async fn returns_ambiguous_for_matching_active_seats_across_orders() {
    let Some(pg) = connect().await else {
        eprintln!("skipping: SDKWORK_DATABASE_URL is not configured");
        return;
    };
    for (order_id, order_no) in [("order-1", "EO-1"), ("order-2", "EO-2")] {
        seed_order(
            &pg,
            OrderSeed {
                id: order_id,
                order_no,
                enterprise_tenant_id: "enterprise",
                enterprise_organization_id: "0",
                application_id: "app-1",
                authorization_mode: "seat",
                order_status: "active",
                expires_at: None,
                deleted_at: None,
                seat_name: Some("Professional"),
            },
        )
        .await;
    }
    for (seat_id, order_id, assigned_at) in [
        ("seat-old", "order-1", "2026-11-01T12:34:56Z"),
        ("seat-new", "order-2", "2026-11-02T12:34:56Z"),
    ] {
        seed_seat(
            &pg,
            SeatSeed {
                id: seat_id,
                tenant_id: "enterprise",
                organization_id: "org-1",
                order_id,
                application_id: "app-1",
                user_id: "alice",
                seat_status: "active",
                assigned_at: timestamp(assigned_at),
                allocation_method: "manual",
                policy_id: None,
            },
        )
        .await;
    }

    let resolver = PostgresActiveEnterpriseSeatResolver::new(Arc::new(pg));
    let result = resolver
        .resolve_active_seat("enterprise", "org-1", "alice", "app-1")
        .await;

    assert!(matches!(result, Err(ActiveEnterpriseSeatError::Ambiguous)));
}
