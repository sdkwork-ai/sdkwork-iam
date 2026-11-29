//! Read-only contract for resolving an enterprise user's active application seat.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use std::error::Error;
use std::sync::Arc;

/// The unique active seat that authorizes an enterprise user in one resolved scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveEnterpriseSeat {
    /// Application licensed by the order.
    pub application_id: String,
    /// Enterprise tenant that received the order.
    pub enterprise_tenant_id: String,
    /// Organization licensed by the order; `"0"` is the tenant-wide wildcard.
    pub enterprise_organization_id: String,
    /// Stable enterprise order id.
    pub order_id: String,
    /// Human-facing enterprise order number.
    pub order_no: String,
    /// Stable seat id.
    pub seat_id: String,
    /// User to whom the seat is assigned.
    pub user_id: String,
    /// Organization scope stored on the seat.
    pub organization_id: String,
    /// Licensed seat-pool display name, absent for legacy orders.
    pub seat_name: Option<String>,
    /// Seat allocation method recorded on the seat.
    pub allocation_method: String,
    /// Policy reference currently stored on the seat.
    ///
    /// This is a query-time snapshot of the seat row, not a historical snapshot
    /// of the policy as it existed when the seat was assigned. A policy update
    /// that keeps its seats can change this reference later.
    pub policy_id: Option<String>,
    /// UTC instant at which the seat was assigned.
    pub assigned_at: DateTime<Utc>,
}

/// Failures produced by [`ActiveEnterpriseSeatResolver`].
#[derive(Debug, thiserror::Error)]
pub enum ActiveEnterpriseSeatError {
    /// No active seat matches the resolved tenant, organization, user, and application.
    #[error("no active enterprise seat matches the resolved scope")]
    NotFound,
    /// More than one active seat matches, so no unique authorization can be selected.
    #[error("multiple active enterprise seats match the resolved scope")]
    Ambiguous,
    /// The persistence adapter could not read or decode the seat.
    #[error("active enterprise seat lookup failed during {operation}")]
    Infrastructure {
        /// Stable operation label that contains no tenant, user, or SQL data.
        operation: &'static str,
        /// Original persistence or decoding failure.
        #[source]
        source: Arc<dyn Error + Send + Sync>,
    },
}

/// Resolves exactly one active seat for an already-resolved IAM request scope.
///
/// Implementations are read-only: they MUST NOT reconcile, assign, release, or
/// otherwise mutate seats while answering a lookup.
#[async_trait]
pub trait ActiveEnterpriseSeatResolver: Send + Sync {
    /// Resolves the active seat for one enterprise user and application.
    ///
    /// `organization_id` is the canonical resolved scope, including the
    /// tenant-level sentinel `"0"`. All identifiers are opaque strings and are
    /// bound without numeric parsing.
    ///
    /// # Errors
    ///
    /// - [`ActiveEnterpriseSeatError::NotFound`] when no active seat matches.
    /// - [`ActiveEnterpriseSeatError::Ambiguous`] when multiple active seats match.
    /// - [`ActiveEnterpriseSeatError::Infrastructure`] when persistence fails.
    ///
    /// # Examples
    ///
    /// ```
    /// use sdkwork_iam_context_service::{
    ///     ActiveEnterpriseSeat, ActiveEnterpriseSeatError, ActiveEnterpriseSeatResolver,
    /// };
    ///
    /// async fn lookup<R: ActiveEnterpriseSeatResolver>(
    ///     resolver: &R,
    /// ) -> Result<ActiveEnterpriseSeat, ActiveEnterpriseSeatError> {
    ///     resolver
    ///         .resolve_active_seat("enterprise-1", "0", "user-1", "app-1")
    ///         .await
    /// }
    /// ```
    async fn resolve_active_seat(
        &self,
        enterprise_tenant_id: &str,
        organization_id: &str,
        user_id: &str,
        application_id: &str,
    ) -> Result<ActiveEnterpriseSeat, ActiveEnterpriseSeatError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[test]
    fn infrastructure_error_preserves_its_source() {
        let error = ActiveEnterpriseSeatError::Infrastructure {
            operation: "test lookup",
            source: Arc::new(io::Error::new(io::ErrorKind::Other, "unavailable")),
        };

        assert!(matches!(
            error,
            ActiveEnterpriseSeatError::Infrastructure { .. }
        ));
        assert!(std::error::Error::source(&error).is_some());
    }
}
