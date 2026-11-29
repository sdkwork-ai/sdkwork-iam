//! PostgreSQL adapter for the read-only active enterprise seat contract.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sdkwork_iam_context_service::{
    ActiveEnterpriseSeat, ActiveEnterpriseSeatError, ActiveEnterpriseSeatResolver,
};
use sqlx::{PgPool, Row};

/// Resolves active enterprise seats from an injected PostgreSQL pool.
#[derive(Clone)]
pub struct PostgresActiveEnterpriseSeatResolver {
    pool: Arc<PgPool>,
}

impl PostgresActiveEnterpriseSeatResolver {
    /// Constructs a resolver without installing process-global database state.
    pub fn new(pool: Arc<PgPool>) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ActiveEnterpriseSeatResolver for PostgresActiveEnterpriseSeatResolver {
    async fn resolve_active_seat(
        &self,
        enterprise_tenant_id: &str,
        organization_id: &str,
        user_id: &str,
        application_id: &str,
    ) -> Result<ActiveEnterpriseSeat, ActiveEnterpriseSeatError> {
        let rows = sqlx::query(
            r#"
            SELECT o.application_id,
                   o.enterprise_tenant_id,
                   o.enterprise_organization_id,
                   o.id AS order_id,
                   o.order_no,
                   s.id AS seat_id,
                   s.user_id,
                   s.organization_id,
                   o.seat_name,
                   s.allocation_method,
                   s.policy_id,
                   s.assigned_at
              FROM iam_application_enterprise_seat s
              JOIN iam_application_enterprise_order o
                ON o.id = s.order_id
               AND o.application_id = s.application_id
             WHERE s.tenant_id = $1
               AND o.enterprise_tenant_id = $1
               AND s.user_id = $3
               AND o.application_id = $4
               AND s.organization_id = $2
               AND (o.enterprise_organization_id = '0'
                    OR o.enterprise_organization_id = $2)
               AND o.authorization_mode = 'seat'
               AND o.order_status = 'active'
               AND (o.expires_at IS NULL OR o.expires_at > NOW())
               AND o.deleted_at IS NULL
               AND s.seat_status = 'active'
               AND NOT EXISTS (
                   SELECT 1
                     FROM iam_application_enterprise_seat_blacklist b
                    WHERE b.tenant_id = s.tenant_id
                      AND b.order_id = s.order_id
                      AND b.application_id = s.application_id
                      AND b.user_id = s.user_id
               )
             ORDER BY s.assigned_at DESC, s.id DESC
             LIMIT 2
            "#,
        )
        .bind(enterprise_tenant_id)
        .bind(organization_id)
        .bind(user_id)
        .bind(application_id)
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(|error| ActiveEnterpriseSeatError::Infrastructure {
            operation: "query active enterprise seats",
            source: Arc::new(error),
        })?;
        let rows = rows
            .into_iter()
            .map(ActiveEnterpriseSeatRow::from_row)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| ActiveEnterpriseSeatError::Infrastructure {
                operation: "map active enterprise seats",
                source: Arc::new(error),
            })?;

        resolve_from_rows(rows)
    }
}

#[derive(Clone, Debug)]
struct ActiveEnterpriseSeatRow {
    application_id: String,
    enterprise_tenant_id: String,
    enterprise_organization_id: String,
    order_id: String,
    order_no: String,
    seat_id: String,
    user_id: String,
    organization_id: String,
    seat_name: Option<String>,
    allocation_method: String,
    policy_id: Option<String>,
    assigned_at: DateTime<Utc>,
}

impl ActiveEnterpriseSeatRow {
    fn from_row(row: sqlx::postgres::PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            application_id: row.try_get("application_id")?,
            enterprise_tenant_id: row.try_get("enterprise_tenant_id")?,
            enterprise_organization_id: row.try_get("enterprise_organization_id")?,
            order_id: row.try_get("order_id")?,
            order_no: row.try_get("order_no")?,
            seat_id: row.try_get("seat_id")?,
            user_id: row.try_get("user_id")?,
            organization_id: row.try_get("organization_id")?,
            seat_name: row.try_get("seat_name")?,
            allocation_method: row.try_get("allocation_method")?,
            policy_id: row.try_get("policy_id")?,
            assigned_at: row.try_get("assigned_at")?,
        })
    }
}

impl From<ActiveEnterpriseSeatRow> for ActiveEnterpriseSeat {
    fn from(row: ActiveEnterpriseSeatRow) -> Self {
        Self {
            application_id: row.application_id,
            enterprise_tenant_id: row.enterprise_tenant_id,
            enterprise_organization_id: row.enterprise_organization_id,
            order_id: row.order_id,
            order_no: row.order_no,
            seat_id: row.seat_id,
            user_id: row.user_id,
            organization_id: row.organization_id,
            seat_name: row.seat_name,
            allocation_method: row.allocation_method,
            policy_id: row.policy_id,
            assigned_at: row.assigned_at,
        }
    }
}

fn resolve_from_rows(
    rows: Vec<ActiveEnterpriseSeatRow>,
) -> Result<ActiveEnterpriseSeat, ActiveEnterpriseSeatError> {
    match rows.as_slice() {
        [] => Err(ActiveEnterpriseSeatError::NotFound),
        [row] => Ok(row.clone().into()),
        _ => Err(ActiveEnterpriseSeatError::Ambiguous),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assigned_at() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-11-01T12:34:56Z")
            .expect("valid fixed timestamp")
            .with_timezone(&Utc)
    }

    fn row(seat_id: &str) -> ActiveEnterpriseSeatRow {
        ActiveEnterpriseSeatRow {
            application_id: "app-1".to_owned(),
            enterprise_tenant_id: "enterprise-1".to_owned(),
            enterprise_organization_id: "0".to_owned(),
            order_id: "order-1".to_owned(),
            order_no: "EO-1".to_owned(),
            seat_id: seat_id.to_owned(),
            user_id: "user-1".to_owned(),
            organization_id: "org-1".to_owned(),
            seat_name: Some("Professional".to_owned()),
            allocation_method: "department_auto".to_owned(),
            policy_id: Some("policy-1".to_owned()),
            assigned_at: assigned_at(),
        }
    }

    #[test]
    fn returns_not_found_for_zero_rows() {
        assert!(matches!(
            resolve_from_rows(Vec::new()),
            Err(ActiveEnterpriseSeatError::NotFound)
        ));
    }

    #[test]
    fn maps_one_row_with_current_policy_snapshot() {
        let seat = resolve_from_rows(vec![row("seat-1")]).expect("unique active seat");

        assert_eq!(seat.application_id, "app-1");
        assert_eq!(seat.enterprise_tenant_id, "enterprise-1");
        assert_eq!(seat.enterprise_organization_id, "0");
        assert_eq!(seat.order_id, "order-1");
        assert_eq!(seat.order_no, "EO-1");
        assert_eq!(seat.seat_id, "seat-1");
        assert_eq!(seat.user_id, "user-1");
        assert_eq!(seat.organization_id, "org-1");
        assert_eq!(seat.seat_name.as_deref(), Some("Professional"));
        assert_eq!(seat.allocation_method, "department_auto");
        assert_eq!(seat.policy_id.as_deref(), Some("policy-1"));
        assert_eq!(seat.assigned_at, assigned_at());
    }

    #[test]
    fn maps_manual_seat_without_policy_or_legacy_pool_name() {
        let mut manual = row("seat-manual");
        manual.seat_name = None;
        manual.allocation_method = "manual".to_owned();
        manual.policy_id = None;

        let seat = resolve_from_rows(vec![manual]).expect("unique manual seat");

        assert_eq!(seat.seat_name, None);
        assert_eq!(seat.allocation_method, "manual");
        assert_eq!(seat.policy_id, None);
    }

    #[test]
    fn returns_ambiguous_for_more_than_one_row() {
        assert!(matches!(
            resolve_from_rows(vec![row("seat-1"), row("seat-2")]),
            Err(ActiveEnterpriseSeatError::Ambiguous)
        ));
    }
}
