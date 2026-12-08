//! Invite entities and their state machines.
//!
//! Every entity is an immutable value with explicit transition constructors
//! (`transition_to_*`) that return a [`InviteDomainError`] instead of mutating
//! an inconsistent state in place. Persistence adapters store the fields; they
//! never re-implement the rules.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{InviteDomainError, InviteDomainResult, InviteRejectReason};

/// Lifecycle of an invite code.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteCodeStatus {
    /// Acceptable by a new invitee while remaining uses exist.
    Active,
    /// Temporarily withheld by an operator or the issuer.
    Disabled,
    /// Permanently revoked by an operator.
    Revoked,
}

impl InviteCodeStatus {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
            Self::Revoked => "revoked",
        }
    }

    /// Parses a wire token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "active" => Some(Self::Active),
            "disabled" => Some(Self::Disabled),
            "revoked" => Some(Self::Revoked),
            _ => None,
        }
    }
}

/// Lifecycle of an invite campaign (a marketing batch of codes).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteCampaignStatus {
    /// Not yet open for acceptance.
    Scheduled,
    /// Open for acceptance.
    Active,
    /// Operator-paused.
    Paused,
    /// Past its end instant.
    Ended,
}

impl InviteCampaignStatus {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Ended => "ended",
        }
    }

    /// Parses a wire token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "scheduled" => Some(Self::Scheduled),
            "active" => Some(Self::Active),
            "paused" => Some(Self::Paused),
            "ended" => Some(Self::Ended),
            _ => None,
        }
    }
}

/// Who created an invite code.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteIssuer {
    /// Lazily minted for a user's personal share link.
    User,
    /// Created by an operator for a campaign or manual distribution.
    Operator,
    /// Seeded by a product integration.
    Integration,
}

impl InviteIssuer {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Operator => "operator",
            Self::Integration => "integration",
        }
    }

    /// Parses a wire token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "user" => Some(Self::User),
            "operator" => Some(Self::Operator),
            "integration" => Some(Self::Integration),
            _ => None,
        }
    }
}

/// Entry surface an invite acceptance originated from.
///
/// Recorded per binding so attribution reports can split invite traffic by
/// client without trusting a free-form client-supplied string.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteChannel {
    /// Invite link opened in a desktop web browser.
    Pc,
    /// Invite link opened in a mobile web browser.
    H5,
    /// Invite opened inside a WeChat/Enterprise mini program.
    MiniProgram,
    /// Invite entered manually at registration without following a link.
    Manual,
    /// Invite attached through a provider OAuth signup.
    Oauth,
    /// Any surface this version does not classify.
    Unknown,
}

impl InviteChannel {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pc => "pc",
            Self::H5 => "h5",
            Self::MiniProgram => "mini_program",
            Self::Manual => "manual",
            Self::Oauth => "oauth",
            Self::Unknown => "unknown",
        }
    }

    /// Parses a wire token, falling back to [`Self::Unknown`].
    #[must_use]
    pub fn parse_or_unknown(value: &str) -> Self {
        match value.trim() {
            "pc" => Self::Pc,
            "h5" => Self::H5,
            "mini_program" | "miniProgram" | "mini_programme" => Self::MiniProgram,
            "manual" => Self::Manual,
            "oauth" => Self::Oauth,
            _ => Self::Unknown,
        }
    }
}

/// Lifecycle of an inviteee-to-inviter binding.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteBindingStatus {
    /// Bound and counted; the relation is active.
    Bound,
    /// Bound but withheld from reward processing by an operator.
    Suspended,
    /// Bound, later invalidated as abusive by an operator or fraud control.
    Revoked,
}

impl InviteBindingStatus {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bound => "bound",
            Self::Suspended => "suspended",
            Self::Revoked => "revoked",
        }
    }

    /// Parses a wire token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "bound" => Some(Self::Bound),
            "suspended" => Some(Self::Suspended),
            "revoked" => Some(Self::Revoked),
            _ => None,
        }
    }

    /// True when the binding still accrues attribution.
    #[must_use]
    pub const fn is_counted(self) -> bool {
        matches!(self, Self::Bound)
    }
}

/// Kind of incentive a reward rule grants.
///
/// `Native` types are fulfilled by a built-in dispatcher shipped inside this
/// crate. Any other type is resolved by a product-registered
/// [`crate::reward::RewardDispatcher`], which is how IAM lets a product keep its
/// own incentive model without changing IAM.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardType {
    /// Platform-issued points.
    Points,
    /// Creditable cash balance.
    Cash,
    /// Subscription or service credit.
    Credit,
    /// Voucher or coupon.
    Coupon,
    /// Membership tier upgrade.
    Membership,
    /// A product-defined incentive resolved by a registered dispatcher.
    Custom(String),
}

impl RewardType {
    /// Stable wire token; custom types render their own registered token.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Points => "points",
            Self::Cash => "cash",
            Self::Credit => "credit",
            Self::Coupon => "coupon",
            Self::Membership => "membership",
            Self::Custom(token) => token.as_str(),
        }
    }

    /// Parses a wire token into a known native type or a custom type.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "points" => Self::Points,
            "cash" => Self::Cash,
            "credit" => Self::Credit,
            "coupon" => Self::Coupon,
            "membership" => Self::Membership,
            other => Self::Custom(other.to_owned()),
        }
    }

    /// True when a built-in dispatcher can fulfil this type.
    #[must_use]
    pub const fn is_native(&self) -> bool {
        !matches!(self, Self::Custom(_))
    }
}

/// Which side of the binding a rule rewards.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardTarget {
    /// The user who owns the invite code.
    Inviter,
    /// The newly invited user.
    Invitee,
    /// Both sides, using the same rule amount.
    Both,
}

impl RewardTarget {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inviter => "inviter",
            Self::Invitee => "invitee",
            Self::Both => "both",
        }
    }

    /// Parses a wire token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "inviter" => Some(Self::Inviter),
            "invitee" => Some(Self::Invitee),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    /// The targets this rule actually grants.
    #[must_use]
    pub const fn sides(self) -> &'static [RewardTarget] {
        match self {
            Self::Inviter => &[Self::Inviter],
            Self::Invitee => &[Self::Invitee],
            Self::Both => &[Self::Inviter, Self::Invitee],
        }
    }
}

/// Business event that makes a reward rule fire.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardTrigger {
    /// The invitee completed registration and the binding was created.
    Registration,
    /// The invitee verified their contact of record.
    Verification,
    /// The invitee completed their first order.
    FirstOrder,
    /// The invitee reached a configured usage milestone.
    UsageMilestone,
}

impl RewardTrigger {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Registration => "registration",
            Self::Verification => "verification",
            Self::FirstOrder => "first_order",
            Self::UsageMilestone => "usage_milestone",
        }
    }

    /// Parses a wire token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "registration" => Some(Self::Registration),
            "verification" => Some(Self::Verification),
            "first_order" => Some(Self::FirstOrder),
            "usage_milestone" => Some(Self::UsageMilestone),
            _ => None,
        }
    }
}

/// Lifecycle of a reward rule.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardRuleStatus {
    /// Evaluated for new bindings.
    Active,
    /// Retained for audit but never evaluated.
    Disabled,
    /// Kept as a historical draft that has never been published.
    Draft,
}

impl RewardRuleStatus {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
            Self::Draft => "draft",
        }
    }

    /// Parses a wire token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "active" => Some(Self::Active),
            "disabled" => Some(Self::Disabled),
            "draft" => Some(Self::Draft),
            _ => None,
        }
    }
}

/// Lifecycle of a reward grant.
///
/// The grant is the durable ledger entry: it is created `Pending` in the same
/// transaction as the binding, then moves forward exactly once. `Failed` is
/// reachable only after the dispatcher's bounded retries are exhausted.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardGrantStatus {
    /// Recorded, not yet dispatched.
    Pending,
    /// Dispatched to the fulfilment system, awaiting its settlement callback.
    Processing,
    /// Settled by the fulfilment system.
    Settled,
    /// Retained but intentionally not fulfilled (abuse, ineligibility, manual hold).
    Held,
    /// Delivery failed after all retries.
    Failed,
    /// Reversed after settlement (refund, abuse detection, operator action).
    Reversed,
}

impl RewardGrantStatus {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Processing => "processing",
            Self::Settled => "settled",
            Self::Held => "held",
            Self::Failed => "failed",
            Self::Reversed => "reversed",
        }
    }

    /// Parses a wire token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "pending" => Some(Self::Pending),
            "processing" => Some(Self::Processing),
            "settled" => Some(Self::Settled),
            "held" => Some(Self::Held),
            "failed" => Some(Self::Failed),
            "reversed" => Some(Self::Reversed),
            _ => None,
        }
    }

    /// True when no further transition is expected.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Settled | Self::Reversed)
    }

    /// Legal next states from this one.
    #[must_use]
    pub const fn allowed_transitions(self) -> &'static [RewardGrantStatus] {
        match self {
            Self::Pending => &[Self::Processing, Self::Held, Self::Failed],
            Self::Processing => &[Self::Settled, Self::Failed, Self::Held],
            Self::Failed => &[Self::Pending, Self::Held],
            Self::Held => &[Self::Pending, Self::Failed],
            Self::Settled => &[Self::Reversed],
            Self::Reversed => &[],
        }
    }

    /// True when moving to `next` is a legal transition.
    #[must_use]
    pub fn can_transition_to(self, next: Self) -> bool {
        self.allowed_transitions().contains(&next)
    }

    /// Applies a transition, rejecting an illegal one.
    ///
    /// # Errors
    ///
    /// Returns [`InviteRejectReason::RewardRuleInvalid`] when the transition
    /// violates the grant state machine.
    pub fn transition_to(self, next: Self) -> InviteDomainResult<Self> {
        if self.can_transition_to(next) {
            return Ok(next);
        }
        Err(InviteDomainError::rejected(
            InviteRejectReason::RewardRuleInvalid,
        ))
    }
}

/// Remaining-use accounting for one invite code.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InviteCodeUsage {
    /// Successful acceptances so far.
    pub accepted_count: i64,
    /// Maximum successful acceptances; `0` means unlimited.
    pub max_uses: i64,
    /// Reserved acceptances that hold a slot while their transaction commits.
    pub reserved_count: i64,
}

impl InviteCodeUsage {
    /// True when the code may still accept an invitee.
    #[must_use]
    pub const fn has_capacity(self) -> bool {
        self.max_uses <= 0 || self.accepted_count + self.reserved_count < self.max_uses
    }

    /// Remaining uses, or `None` when unlimited.
    #[must_use]
    pub const fn remaining(self) -> Option<i64> {
        if self.max_uses <= 0 {
            return None;
        }
        let remaining = self.max_uses - self.accepted_count - self.reserved_count;
        Some(if remaining < 0 { 0 } else { remaining })
    }
}

/// One invite code as stored and resolved by IAM.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InviteCode {
    /// Stable invite code id (opaque decimal string; never a JSON number).
    pub id: String,
    /// Canonical code value.
    pub code: String,
    /// Tenant the code belongs to.
    pub tenant_id: String,
    /// Organization scope; `"0"` is the tenant-level sentinel.
    pub organization_id: String,
    /// User who owns the code and receives inviter rewards.
    pub owner_user_id: String,
    /// Campaign the code was issued under, when any.
    pub campaign_id: Option<String>,
    /// Who created the code.
    pub issuer: InviteIssuer,
    /// Current status.
    pub status: InviteCodeStatus,
    /// Usage accounting.
    pub usage: InviteCodeUsage,
    /// Instant after which the code is unusable.
    pub expires_at: Option<DateTime<Utc>>,
    /// Optional free-form note from the operator that created it.
    pub label: String,
    /// Creation instant.
    pub created_at: DateTime<Utc>,
    /// Last mutation instant.
    pub updated_at: DateTime<Utc>,
}

impl InviteCode {
    /// True when the code may accept an invitee at `now`.
    #[must_use]
    pub fn is_acceptable_at(&self, now: DateTime<Utc>) -> bool {
        self.status == InviteCodeStatus::Active
            && self.usage.has_capacity()
            && self.expires_at.is_none_or(|expires_at| expires_at > now)
    }

    /// Resolves the acceptance rejection reason at `now`, if any.
    #[must_use]
    pub fn reject_reason_at(&self, now: DateTime<Utc>) -> Option<InviteRejectReason> {
        if self.status != InviteCodeStatus::Active {
            return Some(InviteRejectReason::CodeInactive);
        }
        if self.expires_at.is_some_and(|expires_at| expires_at <= now) {
            return Some(InviteRejectReason::CodeInactive);
        }
        if !self.usage.has_capacity() {
            return Some(InviteRejectReason::UsageLimitReached);
        }
        None
    }

    /// Disables an active code.
    ///
    /// # Errors
    ///
    /// Rejects transitions out of a terminal `Revoked` state.
    pub fn disable(self, now: DateTime<Utc>) -> InviteDomainResult<Self> {
        self.transition(InviteCodeStatus::Disabled, now)
    }

    /// Re-enables a disabled code.
    ///
    /// # Errors
    ///
    /// Rejects transitions out of a terminal `Revoked` state.
    pub fn enable(self, now: DateTime<Utc>) -> InviteDomainResult<Self> {
        self.transition(InviteCodeStatus::Active, now)
    }

    /// Permanently revokes the code.
    ///
    /// # Errors
    ///
    /// Never fails today; the result type keeps the signature uniform with the
    /// other transitions so callers can compose them.
    pub fn revoke(self, now: DateTime<Utc>) -> InviteDomainResult<Self> {
        let mut next = self;
        next.status = InviteCodeStatus::Revoked;
        next.updated_at = now;
        Ok(next)
    }

    fn transition(
        mut self,
        status: InviteCodeStatus,
        now: DateTime<Utc>,
    ) -> InviteDomainResult<Self> {
        if self.status == InviteCodeStatus::Revoked {
            return Err(InviteDomainError::rejected(
                InviteRejectReason::CodeInactive,
            ));
        }
        self.status = status;
        self.updated_at = now;
        Ok(self)
    }

    /// Records one successful acceptance.
    ///
    /// # Errors
    ///
    /// Rejects when the code has no remaining capacity.
    pub fn record_acceptance(mut self, now: DateTime<Utc>) -> InviteDomainResult<Self> {
        if !self.usage.has_capacity() {
            return Err(InviteDomainError::rejected(
                InviteRejectReason::UsageLimitReached,
            ));
        }
        self.usage.accepted_count += 1;
        self.updated_at = now;
        Ok(self)
    }
}

/// One invite campaign: a labelled batch of codes with a shared window.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InviteCampaign {
    /// Stable campaign id.
    pub id: String,
    /// Tenant the campaign belongs to.
    pub tenant_id: String,
    /// Organization scope; `"0"` is the tenant-level sentinel.
    pub organization_id: String,
    /// Operator-facing name.
    pub name: String,
    /// Operator-facing description.
    pub description: String,
    /// Current status.
    pub status: InviteCampaignStatus,
    /// Optional start instant.
    pub starts_at: Option<DateTime<Utc>>,
    /// Optional end instant.
    pub ends_at: Option<DateTime<Utc>>,
    /// Maximum total acceptances across every code in the campaign; `0` unlimited.
    pub max_acceptances: i64,
    /// Creation instant.
    pub created_at: DateTime<Utc>,
    /// Last mutation instant.
    pub updated_at: DateTime<Utc>,
}

impl InviteCampaign {
    /// True when the campaign admits acceptances at `now`.
    #[must_use]
    pub fn is_open_at(&self, now: DateTime<Utc>) -> bool {
        self.status == InviteCampaignStatus::Active
            && self.starts_at.is_none_or(|starts_at| starts_at <= now)
            && self.ends_at.is_none_or(|ends_at| ends_at > now)
    }

    /// Resolves the campaign rejection reason at `now`, if any.
    #[must_use]
    pub fn reject_reason_at(&self, now: DateTime<Utc>) -> Option<InviteRejectReason> {
        if self.is_open_at(now) {
            return None;
        }
        Some(InviteRejectReason::CampaignNotActive)
    }
}

/// Identity of the user being invited, as known at acceptance time.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct InviteeProfile {
    /// Verified email at acceptance time, if any.
    pub email: Option<String>,
    /// Verified phone at acceptance time, if any.
    pub phone: Option<String>,
    /// Client device identity, when the surface supplies one.
    pub device_id: Option<String>,
    /// Client-reported IP, used only for fraud signals, never for identity.
    pub client_ip: Option<String>,
}

/// Command that binds an invitee to an inviter.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AcceptInviteCommand {
    /// Tenant resolved from the authenticated credential.
    pub tenant_id: String,
    /// Organization scope resolved from the credential; `"0"` is the sentinel.
    pub organization_id: String,
    /// Invitee user id, resolved from the credential (never client-supplied).
    pub invitee_user_id: String,
    /// Canonical invite code supplied by the client.
    pub code: String,
    /// Entry surface the acceptance came from.
    pub channel: InviteChannel,
    /// Invitee profile at acceptance time.
    pub invitee: InviteeProfile,
    /// Acceptance instant, supplied by the caller's clock port.
    pub accepted_at: DateTime<Utc>,
    /// Product-defined JSON payload forwarded to reward dispatchers.
    #[serde(default)]
    pub request_metadata: serde_json::Value,
}

/// Result of a successful acceptance.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AcceptedInvite {
    /// Binding id created (or reused for an idempotent retry).
    pub binding_id: String,
    /// Inviter user id.
    pub inviter_user_id: String,
    /// True when the binding already existed and this call was a no-op retry.
    pub already_bound: bool,
    /// Ids of reward grants created for this acceptance.
    pub grant_ids: Vec<String>,
}

/// One invitee-to-inviter binding.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InviteBinding {
    /// Stable binding id.
    pub id: String,
    /// Tenant the binding belongs to.
    pub tenant_id: String,
    /// Organization scope.
    pub organization_id: String,
    /// Invited user.
    pub invitee_user_id: String,
    /// Inviting user.
    pub inviter_user_id: String,
    /// Code that produced the binding, in canonical form.
    pub code: String,
    /// Campaign the code belonged to, when any.
    pub campaign_id: Option<String>,
    /// Entry surface.
    pub channel: InviteChannel,
    /// Binding lifecycle state.
    pub status: InviteBindingStatus,
    /// Binding instant.
    pub bound_at: DateTime<Utc>,
    /// Last mutation instant.
    pub updated_at: DateTime<Utc>,
}

/// One configured reward rule.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RewardRule {
    /// Stable rule id.
    pub id: String,
    /// Tenant the rule belongs to.
    pub tenant_id: String,
    /// Organization scope; `"0"` applies tenant-wide.
    pub organization_id: String,
    /// Operator-facing name.
    pub name: String,
    /// Operator-facing description.
    pub description: String,
    /// Lifecycle state.
    pub status: RewardRuleStatus,
    /// Incentive kind.
    pub reward_type: RewardType,
    /// Amount, expressed in the smallest unit of `reward_type` (`"100"` for
    /// 100 points, `"12.50"` for 12.50 currency units). Kept as a decimal string
    /// so no floating-point rounding can enter the ledger.
    pub amount: String,
    /// Which side receives the amount.
    pub target: RewardTarget,
    /// Event that fires the rule.
    pub trigger: RewardTrigger,
    /// Cap on grants per inviter across the rule's lifetime; `0` unlimited.
    pub max_grants_per_inviter: i64,
    /// Optional start of the evaluation window.
    pub starts_at: Option<DateTime<Utc>>,
    /// Optional end of the evaluation window.
    pub ends_at: Option<DateTime<Utc>>,
    /// Optional product-defined JSON payload forwarded to the dispatcher.
    pub metadata: serde_json::Value,
    /// Creation instant.
    pub created_at: DateTime<Utc>,
    /// Last mutation instant.
    pub updated_at: DateTime<Utc>,
}

impl RewardRule {
    /// True when the rule is evaluated for events at `now`.
    #[must_use]
    pub fn is_effective_at(&self, now: DateTime<Utc>) -> bool {
        self.status == RewardRuleStatus::Active
            && self.starts_at.is_none_or(|starts_at| starts_at <= now)
            && self.ends_at.is_none_or(|ends_at| ends_at > now)
    }
}

/// One durable reward grant (ledger entry).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RewardGrant {
    /// Stable grant id.
    pub id: String,
    /// Tenant the grant belongs to.
    pub tenant_id: String,
    /// Organization scope.
    pub organization_id: String,
    /// Binding that produced the grant.
    pub binding_id: String,
    /// Rule that produced the grant.
    pub rule_id: String,
    /// User credited by the grant.
    pub beneficiary_user_id: String,
    /// Which side of the binding the beneficiary is.
    pub target: RewardTarget,
    /// Incentive kind.
    pub reward_type: RewardType,
    /// Amount in the smallest unit, as a decimal string.
    pub amount: String,
    /// Current lifecycle state.
    pub status: RewardGrantStatus,
    /// Dispatch attempts made so far.
    pub attempt_count: i32,
    /// Identifier the fulfilment system returned, when it settled externally.
    pub external_reference: Option<String>,
    /// Failure detail from the last attempt, when any.
    pub last_error: Option<String>,
    /// Settlement instant.
    pub settled_at: Option<DateTime<Utc>>,
    /// Creation instant.
    pub created_at: DateTime<Utc>,
    /// Last mutation instant.
    pub updated_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn tenant_code() -> InviteCode {
        let issued_at = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        InviteCode {
            id: "1".to_owned(),
            code: "ABCDEFGHQ".to_owned(),
            tenant_id: "100001".to_owned(),
            organization_id: "0".to_owned(),
            owner_user_id: "42".to_owned(),
            campaign_id: None,
            issuer: InviteIssuer::User,
            status: InviteCodeStatus::Active,
            usage: InviteCodeUsage {
                accepted_count: 0,
                max_uses: 3,
                reserved_count: 0,
            },
            expires_at: None,
            label: String::new(),
            created_at: issued_at,
            updated_at: issued_at,
        }
    }

    #[test]
    fn active_code_with_capacity_is_acceptable() {
        let code = tenant_code();
        let now = Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap();
        assert!(code.is_acceptable_at(now));
        assert_eq!(None, code.reject_reason_at(now));
    }

    #[test]
    fn expired_code_reports_inactive() {
        let mut code = tenant_code();
        code.expires_at = Some(Utc.with_ymd_and_hms(2026, 1, 31, 0, 0, 0).unwrap());
        let now = Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap();
        assert!(!code.is_acceptable_at(now));
        assert_eq!(
            Some(InviteRejectReason::CodeInactive),
            code.reject_reason_at(now)
        );
    }

    #[test]
    fn exhausted_code_reports_usage_limit() {
        let mut code = tenant_code();
        code.usage.accepted_count = 3;
        let now = Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap();
        assert_eq!(
            Some(InviteRejectReason::UsageLimitReached),
            code.reject_reason_at(now)
        );
    }

    #[test]
    fn reserved_slots_count_against_capacity() {
        let mut code = tenant_code();
        code.usage.reserved_count = 3;
        assert!(!code.usage.has_capacity());
        assert_eq!(Some(0), code.usage.remaining());
    }

    #[test]
    fn unlimited_code_never_reports_remaining() {
        let usage = InviteCodeUsage {
            accepted_count: 1_000,
            max_uses: 0,
            reserved_count: 0,
        };
        assert!(usage.has_capacity());
        assert_eq!(None, usage.remaining());
    }

    #[test]
    fn record_acceptance_increments_until_exhausted() {
        let now = Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap();
        let mut code = tenant_code();
        for expected in 1..=3 {
            code = code.record_acceptance(now).expect("capacity remains");
            assert_eq!(expected, code.usage.accepted_count);
        }
        let error = code.record_acceptance(now).expect_err("exhausted");
        assert_eq!(Some(InviteRejectReason::UsageLimitReached), error.reason());
    }

    #[test]
    fn disable_and_enable_round_trip_but_revoke_is_terminal() {
        let now = Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap();
        let code = tenant_code();
        let disabled = code.disable(now).expect("disable");
        assert_eq!(InviteCodeStatus::Disabled, disabled.status);
        let enabled = disabled.enable(now).expect("enable");
        assert_eq!(InviteCodeStatus::Active, enabled.status);

        let revoked = enabled.revoke(now).expect("revoke");
        assert_eq!(InviteCodeStatus::Revoked, revoked.status);
        assert!(revoked.clone().enable(now).is_err());
        assert!(revoked.clone().disable(now).is_err());
    }

    #[test]
    fn grant_state_machine_allows_documented_paths() {
        use RewardGrantStatus::*;
        assert!(Pending.can_transition_to(Processing));
        assert!(Processing.can_transition_to(Settled));
        assert!(Settled.can_transition_to(Reversed));
        assert!(!Settled.can_transition_to(Pending));
        assert!(!Reversed.can_transition_to(Settled));
        assert!(!Pending.can_transition_to(Settled), "must dispatch first");
    }

    #[test]
    fn grant_transition_rejects_illegal_step() {
        let error = RewardGrantStatus::Reversed
            .transition_to(RewardGrantStatus::Pending)
            .expect_err("illegal");
        assert_eq!(Some(InviteRejectReason::RewardRuleInvalid), error.reason());
    }

    #[test]
    fn terminal_grant_states_are_classified() {
        assert!(RewardGrantStatus::Settled.is_terminal());
        assert!(RewardGrantStatus::Reversed.is_terminal());
        assert!(!RewardGrantStatus::Pending.is_terminal());
        assert!(!RewardGrantStatus::Held.is_terminal());
    }

    #[test]
    fn campaign_window_is_enforced() {
        let starts_at = Utc.with_ymd_and_hms(2026, 3, 1, 0, 0, 0).unwrap();
        let ends_at = Utc.with_ymd_and_hms(2026, 4, 1, 0, 0, 0).unwrap();
        let campaign = InviteCampaign {
            id: "9".to_owned(),
            tenant_id: "100001".to_owned(),
            organization_id: "0".to_owned(),
            name: "Spring".to_owned(),
            description: String::new(),
            status: InviteCampaignStatus::Active,
            starts_at: Some(starts_at),
            ends_at: Some(ends_at),
            max_acceptances: 0,
            created_at: starts_at,
            updated_at: starts_at,
        };
        assert!(!campaign.is_open_at(starts_at - chrono::Duration::seconds(1)));
        assert!(campaign.is_open_at(starts_at));
        assert!(campaign.is_open_at(ends_at - chrono::Duration::seconds(1)));
        assert!(!campaign.is_open_at(ends_at));
        assert_eq!(
            Some(InviteRejectReason::CampaignNotActive),
            campaign.reject_reason_at(ends_at)
        );
    }

    #[test]
    fn reward_type_round_trips_native_and_custom() {
        for token in ["points", "cash", "credit", "coupon", "membership"] {
            let reward_type = RewardType::parse(token);
            assert!(reward_type.is_native());
            assert_eq!(token, reward_type.as_str());
        }
        let custom = RewardType::parse("product_voucher");
        assert!(!custom.is_native());
        assert_eq!("product_voucher", custom.as_str());
    }

    #[test]
    fn reward_target_sides_expand_both() {
        assert_eq!(&[RewardTarget::Inviter], RewardTarget::Inviter.sides());
        assert_eq!(&[RewardTarget::Invitee], RewardTarget::Invitee.sides());
        assert_eq!(2, RewardTarget::Both.sides().len());
    }

    #[test]
    fn rule_effective_window_is_enforced() {
        let starts_at = Utc.with_ymd_and_hms(2026, 3, 1, 0, 0, 0).unwrap();
        let mut rule = RewardRule {
            id: "3".to_owned(),
            tenant_id: "100001".to_owned(),
            organization_id: "0".to_owned(),
            name: "Signup bonus".to_owned(),
            description: String::new(),
            status: RewardRuleStatus::Active,
            reward_type: RewardType::Points,
            amount: "100".to_owned(),
            target: RewardTarget::Inviter,
            trigger: RewardTrigger::Registration,
            max_grants_per_inviter: 0,
            starts_at: Some(starts_at),
            ends_at: None,
            metadata: serde_json::Value::Null,
            created_at: starts_at,
            updated_at: starts_at,
        };
        assert!(!rule.is_effective_at(starts_at - chrono::Duration::seconds(1)));
        assert!(rule.is_effective_at(starts_at));
        rule.status = RewardRuleStatus::Draft;
        assert!(!rule.is_effective_at(starts_at));
    }

    #[test]
    fn channel_parse_falls_back_to_unknown() {
        assert_eq!(InviteChannel::Pc, InviteChannel::parse_or_unknown("pc"));
        assert_eq!(
            InviteChannel::MiniProgram,
            InviteChannel::parse_or_unknown("mini_program")
        );
        assert_eq!(
            InviteChannel::Unknown,
            InviteChannel::parse_or_unknown("carrier-pigeon")
        );
    }
}
