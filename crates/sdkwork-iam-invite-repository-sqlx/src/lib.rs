//! PostgreSQL persistence for the IAM invite program.
//!
//! This crate is the only place that knows the invite tables exist. It
//! implements the [`sdkwork_iam_invite_service::port`] traits so the service
//! layer stays storage-agnostic, and it owns the SQL that enforces the
//! invariants the domain states:
//!
//! * invite code uniqueness and the in-row usage counter,
//! * one binding per invitee, made idempotent by a unique index rather than by
//!   a read-then-write check,
//! * one grant per `(binding, rule, target)`, so a retried acceptance can never
//!   double-grant.
//!
//! Every statement binds the full `(tenant_id, organization_id)` scope derived
//! from the authenticated credential; no statement accepts a client-supplied
//! scope. Identifiers stay opaque TEXT/`String` end to end — the IAM identity
//! plane is textual and converting to `i64` would break ids past 2^53
//! (`API_SPEC.md` §13.6).

#![forbid(unsafe_code)]

mod acceptance_store;
mod binding_store;
mod code_store;
mod error;
mod grant_store;
mod policy_store;
mod rows;
mod rule_store;
mod sql_builder;

pub use acceptance_store::PostgresInviteAcceptanceStore;
pub use binding_store::PostgresInviteBindingStore;
pub use code_store::PostgresInviteCodeStore;
pub use error::InviteRepositoryError;
pub use grant_store::PostgresRewardGrantStore;
pub use policy_store::PostgresInvitePolicyStore;
pub use rule_store::PostgresRewardRuleStore;

use std::sync::Arc;

use sdkwork_iam_invite_service::InviteStatisticsStore;
use sqlx::PgPool;

/// Table names owned by the invite program.
///
/// Centralized so a future rename has one place to change and so the
/// administration surface can report which tables it reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IamInviteTables;

impl IamInviteTables {
    /// Resolved per-scope program policy.
    pub const POLICY: &'static str = "iam_invite_policy";
    /// Operator-managed campaigns.
    pub const CAMPAIGN: &'static str = "iam_invite_campaign";
    /// Invite codes.
    pub const CODE: &'static str = "iam_invite_code";
    /// Invitee-to-inviter bindings.
    pub const BINDING: &'static str = "iam_invite_binding";
    /// Reward rules.
    pub const REWARD_RULE: &'static str = "iam_invite_reward_rule";
    /// Reward grant ledger.
    pub const REWARD_GRANT: &'static str = "iam_invite_reward_grant";
}

/// Every invite port implemented over one pool, ready to wire into
/// [`sdkwork_iam_invite_service::InviteServiceBuilder`].
///
/// The individual stores are exposed too, so a host that needs only part of the
/// surface (for example a worker that only settles grants) can take one without
/// constructing all six.
pub struct PostgresInviteRepository {
    /// Policy store.
    pub policy: Arc<PostgresInvitePolicyStore>,
    /// Invite code store.
    pub codes: Arc<PostgresInviteCodeStore>,
    /// Binding store.
    pub bindings: Arc<PostgresInviteBindingStore>,
    /// Atomic acceptance store.
    pub acceptance: Arc<PostgresInviteAcceptanceStore>,
    /// Reward rule store.
    pub rules: Arc<PostgresRewardRuleStore>,
    /// Reward grant store.
    pub grants: Arc<PostgresRewardGrantStore>,
}

impl std::fmt::Debug for PostgresInviteRepository {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PostgresInviteRepository")
            .finish_non_exhaustive()
    }
}

impl PostgresInviteRepository {
    /// Builds every store over `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            policy: Arc::new(PostgresInvitePolicyStore::new(pool.clone())),
            codes: Arc::new(PostgresInviteCodeStore::new(pool.clone())),
            bindings: Arc::new(PostgresInviteBindingStore::new(pool.clone())),
            acceptance: Arc::new(PostgresInviteAcceptanceStore::new(pool.clone())),
            rules: Arc::new(PostgresRewardRuleStore::new(pool.clone())),
            grants: Arc::new(PostgresRewardGrantStore::new(pool.clone())),
        }
    }

    /// Statistics store, implemented directly on the pool.
    #[must_use]
    pub fn statistics(&self, pool: PgPool) -> Arc<dyn InviteStatisticsStore> {
        Arc::new(PostgresInviteStatisticsStore::new(pool))
    }
}

/// Aggregated inviter statistics read from the binding and grant tables.
pub struct PostgresInviteStatisticsStore {
    pool: PgPool,
}

impl std::fmt::Debug for PostgresInviteStatisticsStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PostgresInviteStatisticsStore")
            .finish_non_exhaustive()
    }
}

impl PostgresInviteStatisticsStore {
    /// Builds the store over `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl InviteStatisticsStore for PostgresInviteStatisticsStore {
    async fn inviter_statistics(
        &self,
        scope: &sdkwork_iam_invite_service::InviteScope,
        inviter_user_id: &str,
    ) -> Result<
        sdkwork_iam_invite_service::port::InviterStatistics,
        sdkwork_iam_invite_service::InviteDomainError,
    > {
        use sdkwork_iam_invite_service::port::InviterStatistics;

        let counts = sqlx::query_as::<_, (i64, i64, i64)>(
            r#"
            SELECT
                (SELECT COUNT(*) FROM iam_invite_binding
                  WHERE tenant_id = $1 AND organization_id = $2
                    AND inviter_user_id = $3 AND status = 'bound'),
                (SELECT COUNT(*) FROM iam_invite_reward_grant
                  WHERE tenant_id = $1 AND organization_id = $2
                    AND beneficiary_user_id = $3),
                (SELECT COUNT(*) FROM iam_invite_reward_grant
                  WHERE tenant_id = $1 AND organization_id = $2
                    AND beneficiary_user_id = $3 AND status = 'settled')
            "#,
        )
        .bind(&scope.tenant_id)
        .bind(&scope.organization_id)
        .bind(inviter_user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| {
            sdkwork_iam_invite_service::InviteDomainError::infrastructure(
                "inviter_statistics",
                error,
            )
        })?;

        Ok(InviterStatistics {
            invited_count: counts.0,
            grant_count: counts.1,
            settled_grant_count: counts.2,
        })
    }
}
