//! Persistence ports for the invite domain.
//!
//! The service layer depends only on these traits, so the storage engine stays
//! swappable: `sdkwork-iam-invite-repository-sqlx` implements them for
//! PostgreSQL and SQLite, and a host may implement an in-memory variant for
//! tests or an embedded deployment without touching domain logic.
//!
//! # Transactionality contract
//!
//! Acceptance is the only multi-write operation, and it must be atomic. Rather
//! than exposing a transaction handle across the port (which would leak the
//! storage engine's type into the domain), the port exposes
//! [`InviteAcceptanceStore::accept_invite_atomically`], a single call that the
//! adapter performs inside one transaction. Adapters that cannot provide that
//! guarantee must reject the call rather than emulate it with separate writes.

use std::future::Future;
use std::pin::Pin;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::error::InviteDomainError;
use crate::model::{
    InviteBinding, InviteBindingStatus, InviteCampaign, InviteCode, InviteCodeStatus, RewardGrant,
    RewardGrantStatus, RewardRule,
};
use crate::policy::InvitePolicySnapshot;

/// Boxed future used by the simple (non-async-trait) ports.
pub type InvitePortFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, InviteDomainError>> + Send + 'a>>;

/// Resolved tenant/organization scope every port operation is bound to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InviteScope {
    /// Tenant id, an opaque decimal string.
    pub tenant_id: String,
    /// Organization scope; `"0"` is the tenant-level sentinel.
    pub organization_id: String,
}

impl InviteScope {
    /// Builds a scope from raw ids.
    #[must_use]
    pub fn new(tenant_id: impl Into<String>, organization_id: impl Into<String>) -> Self {
        Self {
            tenant_id: tenant_id.into(),
            organization_id: organization_id.into(),
        }
    }
}

/// Normalizes an organization scope to the `"0"` sentinel representation.
#[must_use]
pub fn normalize_organization_scope(value: Option<&str>) -> String {
    match value.map(str::trim) {
        Some("") | None | Some("0") => "0".to_owned(),
        Some(other) => other.to_owned(),
    }
}

/// Query for resolving an invite code within a scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FindInviteCodeQuery {
    /// Scope the lookup is bound to.
    pub scope: InviteScope,
    /// Canonical code value.
    pub code: String,
}

/// Query for one user's active personal invite codes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ListOwnerInviteCodesQuery {
    /// Scope the lookup is bound to.
    pub scope: InviteScope,
    /// Owner user id.
    pub owner_user_id: String,
    /// Include inactive codes.
    pub include_inactive: bool,
    /// Page size, already validated by the caller.
    pub limit: i64,
    /// Offset, already validated by the caller.
    pub offset: i64,
}

/// One page of invite codes plus the total count for the same filter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InviteCodePage {
    /// Codes in operator order.
    pub items: Vec<InviteCode>,
    /// Total matching rows.
    pub total: i64,
}

/// Filter for the admin invite code list.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AdminListInviteCodesFilter {
    /// Restrict to one status.
    pub status: Option<InviteCodeStatus>,
    /// Restrict to one campaign.
    pub campaign_id: Option<String>,
    /// Restrict to one owner.
    pub owner_user_id: Option<String>,
    /// Free-text query matched against code and label.
    pub query: Option<String>,
}

/// Command that inserts a new invite code.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InsertInviteCodeCommand {
    /// Row id to assign (already allocated by the id port).
    pub id: String,
    /// Scope the code belongs to.
    pub scope: InviteScope,
    /// Canonical code value.
    pub code: String,
    /// Owner user id.
    pub owner_user_id: String,
    /// Optional campaign.
    pub campaign_id: Option<String>,
    /// Issuer kind token.
    pub issuer: crate::model::InviteIssuer,
    /// Usage limit; `0` unlimited.
    pub max_uses: i64,
    /// Optional expiry.
    pub expires_at: Option<DateTime<Utc>>,
    /// Operator label.
    pub label: String,
    /// Creation instant.
    pub created_at: DateTime<Utc>,
}

/// Command that changes one invite code's status.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UpdateInviteCodeStatusCommand {
    /// Scope the code belongs to.
    pub scope: InviteScope,
    /// Code id.
    pub code_id: String,
    /// Target status.
    pub status: InviteCodeStatus,
    /// Mutation instant.
    pub updated_at: DateTime<Utc>,
}

/// One binding to create during an atomic acceptance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingBinding {
    /// Row id to assign.
    pub id: String,
    /// Inviter user id, already resolved.
    pub inviter_user_id: String,
    /// Campaign the code belonged to.
    pub campaign_id: Option<String>,
    /// Binding instant.
    pub bound_at: DateTime<Utc>,
}

/// One grant to create in the ledger.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingGrant {
    /// Row id to assign.
    pub id: String,
    /// Rule that produced it.
    pub rule_id: String,
    /// Beneficiary user id.
    pub beneficiary_user_id: String,
    /// Which side of the binding the beneficiary is.
    pub target: crate::model::RewardTarget,
    /// Incentive kind token.
    pub reward_type: String,
    /// Amount in the smallest unit.
    pub amount: String,
    /// Creation instant.
    pub created_at: DateTime<Utc>,
}

/// Command that persists one pending grant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InsertRewardGrantCommand {
    /// Scope the grant belongs to.
    pub scope: InviteScope,
    /// Binding that produced the grant.
    pub binding_id: String,
    /// Grant fields.
    pub grant: PendingGrant,
}

/// Full acceptance payload committed in one transaction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AcceptInviteAtomicallyCommand {
    /// Scope the acceptance is bound to.
    pub scope: InviteScope,
    /// Invitee user id, resolved from the credential.
    pub invitee_user_id: String,
    /// Canonical code supplied by the client.
    pub code: String,
    /// Entry surface token.
    pub channel: String,
    /// Binding to create.
    pub binding: PendingBinding,
    /// Grants to create alongside the binding.
    pub grants: Vec<PendingGrant>,
    /// Acceptance instant.
    pub accepted_at: DateTime<Utc>,
}

/// Outcome of an atomic acceptance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AcceptInviteAtomicallyResult {
    /// The persisted binding.
    pub binding: InviteBinding,
    /// `true` when the binding already existed for this invitee.
    pub already_bound: bool,
    /// Persisted grants.
    pub grants: Vec<RewardGrant>,
}

/// Query for the admin reward rule list.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AdminListRewardRulesFilter {
    /// Restrict to one status token.
    pub status: Option<String>,
    /// Free-text query matched against name and description.
    pub query: Option<String>,
}

/// Query for the reward grant ledger.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ListRewardGrantsFilter {
    /// Restrict to one beneficiary.
    pub beneficiary_user_id: Option<String>,
    /// Restrict to one binding.
    pub binding_id: Option<String>,
    /// Restrict to one status.
    pub status: Option<RewardGrantStatus>,
}

/// Page of results plus its total count.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScopedPage<T> {
    /// Items in retrieval order.
    pub items: Vec<T>,
    /// Total matching rows.
    pub total: i64,
}

/// Reads the invite policy snapshot for a scope and mutates it from the admin
/// surface.
///
/// A missing snapshot is **not** an error: it means "platform default", which
/// keeps a fresh installation able to register users.
#[async_trait]
pub trait InvitePolicyStore: Send + Sync {
    /// Reads the stored snapshot, if the scope has ever been configured.
    async fn load_policy(
        &self,
        scope: &InviteScope,
    ) -> Result<Option<InvitePolicySnapshot>, InviteDomainError>;

    /// Writes the snapshot, bumping its revision, and returns the stored value.
    async fn save_policy(
        &self,
        scope: &InviteScope,
        policy: &InvitePolicySnapshot,
    ) -> Result<InvitePolicySnapshot, InviteDomainError>;
}

/// Reads and writes invite codes and campaigns.
#[async_trait]
pub trait InviteCodeStore: Send + Sync {
    /// Resolves a canonical code inside one scope.
    async fn find_code(
        &self,
        query: FindInviteCodeQuery,
    ) -> Result<Option<InviteCode>, InviteDomainError>;

    /// Resolves a code by its row id.
    async fn find_code_by_id(
        &self,
        scope: &InviteScope,
        code_id: &str,
    ) -> Result<Option<InviteCode>, InviteDomainError>;

    /// Counts a user's codes in one status, for self-service limits.
    async fn count_owner_codes(
        &self,
        scope: &InviteScope,
        owner_user_id: &str,
        status: InviteCodeStatus,
    ) -> Result<i64, InviteDomainError>;

    /// Lists the owner's codes.
    async fn list_owner_codes(
        &self,
        query: ListOwnerInviteCodesQuery,
    ) -> Result<InviteCodePage, InviteDomainError>;

    /// Lists codes for the admin console.
    async fn list_codes_for_admin(
        &self,
        scope: &InviteScope,
        filter: &AdminListInviteCodesFilter,
        limit: i64,
        offset: i64,
    ) -> Result<InviteCodePage, InviteDomainError>;

    /// Inserts a code.
    ///
    /// Returns [`crate::error::InviteRejectReason::CodeMalformed`] when the code
    /// value collides with an existing one in the scope after retries.
    async fn insert_code(
        &self,
        command: InsertInviteCodeCommand,
    ) -> Result<InviteCode, InviteDomainError>;

    /// Changes a code's status.
    async fn update_code_status(
        &self,
        command: UpdateInviteCodeStatusCommand,
    ) -> Result<InviteCode, InviteDomainError>;

    /// Loads a campaign.
    async fn find_campaign(
        &self,
        scope: &InviteScope,
        campaign_id: &str,
    ) -> Result<Option<InviteCampaign>, InviteDomainError>;
}

/// Reads and writes bindings.
#[async_trait]
pub trait InviteBindingStore: Send + Sync {
    /// Loads the binding for one invitee, if bound.
    async fn find_binding_by_invitee(
        &self,
        scope: &InviteScope,
        invitee_user_id: &str,
    ) -> Result<Option<InviteBinding>, InviteDomainError>;

    /// Lists bindings where `inviter_user_id` is the inviter.
    async fn list_bindings_by_inviter(
        &self,
        scope: &InviteScope,
        inviter_user_id: &str,
        limit: i64,
        offset: i64,
    ) -> Result<ScopedPage<InviteBinding>, InviteDomainError>;

    /// Counts counted bindings for one inviter, for cap and attribution checks.
    async fn count_bindings_by_inviter(
        &self,
        scope: &InviteScope,
        inviter_user_id: &str,
    ) -> Result<i64, InviteDomainError>;

    /// Changes a binding's status.
    async fn update_binding_status(
        &self,
        scope: &InviteScope,
        binding_id: &str,
        status: InviteBindingStatus,
        updated_at: DateTime<Utc>,
    ) -> Result<InviteBinding, InviteDomainError>;
}

/// The atomic acceptance port.
#[async_trait]
pub trait InviteAcceptanceStore: Send + Sync {
    /// Creates the binding, increments code usage, records campaign usage, and
    /// persists the pending grants **in one transaction**.
    ///
    /// Implementations must:
    ///
    /// * re-read the code and re-check capacity inside the transaction, so two
    ///   concurrent acceptances cannot exceed `max_uses`;
    /// * treat an existing binding for the same inviter as an idempotent
    ///   success (`already_bound = true`) and create no new grants;
    /// * return [`crate::error::InviteRejectReason::BoundToAnotherInviter`] when
    ///   the invitee is already bound to someone else.
    async fn accept_invite_atomically(
        &self,
        command: AcceptInviteAtomicallyCommand,
    ) -> Result<AcceptInviteAtomicallyResult, InviteDomainError>;
}

/// Reads and writes reward rules.
#[async_trait]
pub trait RewardRuleStore: Send + Sync {
    /// Lists rules effective for a scope, in evaluation order.
    async fn list_effective_rules(
        &self,
        scope: &InviteScope,
        now: DateTime<Utc>,
    ) -> Result<Vec<RewardRule>, InviteDomainError>;

    /// Lists rules for the admin console.
    async fn list_rules_for_admin(
        &self,
        scope: &InviteScope,
        filter: &AdminListRewardRulesFilter,
        limit: i64,
        offset: i64,
    ) -> Result<ScopedPage<RewardRule>, InviteDomainError>;

    /// Loads one rule.
    async fn find_rule(
        &self,
        scope: &InviteScope,
        rule_id: &str,
    ) -> Result<Option<RewardRule>, InviteDomainError>;

    /// Inserts a rule.
    async fn insert_rule(&self, rule: RewardRule) -> Result<RewardRule, InviteDomainError>;

    /// Updates a rule.
    async fn update_rule(&self, rule: RewardRule) -> Result<RewardRule, InviteDomainError>;

    /// Deletes a rule.
    async fn delete_rule(
        &self,
        scope: &InviteScope,
        rule_id: &str,
    ) -> Result<(), InviteDomainError>;
}

/// Reads and writes the reward grant ledger.
#[async_trait]
pub trait RewardGrantStore: Send + Sync {
    /// Loads one grant.
    async fn find_grant(
        &self,
        scope: &InviteScope,
        grant_id: &str,
    ) -> Result<Option<RewardGrant>, InviteDomainError>;

    /// Persists a new `pending` grant.
    async fn insert_grant(
        &self,
        scope: &InviteScope,
        binding_id: &str,
        grant: InsertRewardGrantCommand,
    ) -> Result<RewardGrant, InviteDomainError>;

    /// Lists grants.
    async fn list_grants(
        &self,
        scope: &InviteScope,
        filter: &ListRewardGrantsFilter,
        limit: i64,
        offset: i64,
    ) -> Result<ScopedPage<RewardGrant>, InviteDomainError>;

    /// Counts lifetime grants per rule for one beneficiary.
    ///
    /// Used to enforce per-inviter caps without the policy provider reading
    /// storage.
    async fn count_grants_per_rule_for_beneficiary(
        &self,
        scope: &InviteScope,
        beneficiary_user_id: &str,
        rule_ids: &[String],
    ) -> Result<Vec<(String, i64)>, InviteDomainError>;

    /// Atomically moves a grant to `next` when it is currently in `expected`,
    /// returning the updated row.
    ///
    /// The compare-and-set is required so two dispatchers cannot double-apply a
    /// grant.
    async fn transition_grant(
        &self,
        scope: &InviteScope,
        grant_id: &str,
        expected: RewardGrantStatus,
        next: RewardGrantStatus,
        external_reference: Option<String>,
        last_error: Option<String>,
        updated_at: DateTime<Utc>,
    ) -> Result<RewardGrant, InviteDomainError>;

    /// Records one dispatch attempt against the grant.
    async fn record_dispatch_attempt(
        &self,
        scope: &InviteScope,
        grant_id: &str,
        last_error: Option<String>,
        updated_at: DateTime<Utc>,
    ) -> Result<RewardGrant, InviteDomainError>;
}

/// Aggregated invite program statistics for one inviter.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct InviterStatistics {
    /// Users successfully invited.
    pub invited_count: i64,
    /// Grants created for the inviter, in any status.
    pub grant_count: i64,
    /// Grants settled for the inviter.
    pub settled_grant_count: i64,
}

/// Aggregated statistics port.
#[async_trait]
pub trait InviteStatisticsStore: Send + Sync {
    /// Statistics for one inviter.
    async fn inviter_statistics(
        &self,
        scope: &InviteScope,
        inviter_user_id: &str,
    ) -> Result<InviterStatistics, InviteDomainError>;
}

/// Supplies the current instant, so the domain never reads the wall clock.
pub trait InviteClock: Send + Sync {
    /// Current instant.
    fn now(&self) -> DateTime<Utc>;
}

/// System clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemInviteClock;

impl InviteClock for SystemInviteClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Allocates opaque row identifiers for invite resources.
pub trait InviteIdGenerator: Send + Sync {
    /// Allocates a new identifier, rendered as an opaque decimal string.
    fn next_id(&self, resource: &'static str) -> Result<String, InviteDomainError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn organization_scope_normalizes_to_sentinel() {
        assert_eq!("0", normalize_organization_scope(None));
        assert_eq!("0", normalize_organization_scope(Some("")));
        assert_eq!("0", normalize_organization_scope(Some("   ")));
        assert_eq!("0", normalize_organization_scope(Some("0")));
        assert_eq!("100002", normalize_organization_scope(Some(" 100002 ")));
    }

    #[test]
    fn scope_keeps_ids_as_opaque_strings() {
        let scope = InviteScope::new("9007199254740993", "0");
        assert_eq!("9007199254740993", scope.tenant_id);
        assert_eq!("0", scope.organization_id);
    }

    #[test]
    fn system_clock_reports_wall_time() {
        let now = SystemInviteClock.now();
        assert!(now.timestamp() > 0);
    }

    #[test]
    fn default_filters_are_empty() {
        assert!(AdminListInviteCodesFilter::default().status.is_none());
        assert!(AdminListRewardRulesFilter::default().query.is_none());
        assert!(ListRewardGrantsFilter::default().binding_id.is_none());
    }
}
