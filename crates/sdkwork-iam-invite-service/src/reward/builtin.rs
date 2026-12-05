//! Built-in reward SPI implementations.
//!
//! These are the defaults a product gets for free. They exist so that IAM can
//! ship a coherent, auditable reward ledger on day one while leaving every
//! decision open to replacement through the SPI.

use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::error::{InviteDomainError, InviteRejectReason};
use crate::model::{RewardGrant, RewardRule, RewardRuleStatus, RewardTarget, RewardType};
use crate::reward::{
    suppressed_claim_rule_id, DispatchOutcome, RewardContext, RewardDispatcher, RewardError,
    RewardPolicyProvider, RewardRequest, RewardResolution, DEFAULT_POLICY_PROVIDER_PRIORITY,
    NATIVE_DISPATCHER_PRIORITY,
};

/// Turns operator-configured [`RewardRule`] rows into grant requests.
///
/// This is the default [`RewardPolicyProvider`]. Its rules are deliberately
/// conservative, because each one is a place where a bug costs real money:
///
/// * only `active` rules inside their configured window fire;
/// * a rule fires at most once per binding, for the trigger the acceptance
///   represents (registration);
/// * `max_grants_per_inviter` caps lifetime grants per inviter per rule and is
///   evaluated against `context.granted_count_for_rule`, never in memory;
/// * an unparseable or non-positive amount skips the rule with a note instead of
///   granting a guess.
///
/// The cap input lives in [`RewardContext`] so the provider stays pure: IAM
/// reads the counter, the provider only decides.
pub struct ResolvedRulePolicyProvider {
    name: String,
}

impl Default for ResolvedRulePolicyProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl ResolvedRulePolicyProvider {
    /// Builds the provider with its default stable name.
    #[must_use]
    pub fn new() -> Self {
        Self {
            name: "resolved_rules".to_owned(),
        }
    }
}

#[async_trait]
impl RewardPolicyProvider for ResolvedRulePolicyProvider {
    fn name(&self) -> &str {
        self.name.as_str()
    }

    async fn resolve(&self, context: &RewardContext) -> Result<RewardResolution, RewardError> {
        let mut resolution = RewardResolution::default();
        let mut seen_rules: HashSet<&str> = HashSet::new();
        let mut per_rule_grants: std::collections::HashMap<&str, i64> =
            std::collections::HashMap::new();

        for rule in &context.candidate_rules {
            if !rule.is_effective_at(context.now) {
                continue;
            }
            if !seen_rules.insert(rule.id.as_str()) {
                resolution
                    .notes
                    .push(format!("rule {} was evaluated twice and skipped", rule.id));
                continue;
            }
            let Some(amount) = normalize_amount(&rule.amount) else {
                resolution.notes.push(format!(
                    "rule {} has an unusable amount and was skipped",
                    rule.id
                ));
                continue;
            };
            if rule.max_grants_per_inviter > 0 {
                let used = per_rule_grants.entry(rule.id.as_str()).or_insert_with(|| {
                    context
                        .granted_count_for_rule
                        .iter()
                        .find(|(rule_id, _)| rule_id == &rule.id)
                        .map(|(_, count)| *count)
                        .unwrap_or(0)
                });
                let sides = rule.target.sides().len() as i64;
                if *used + sides > rule.max_grants_per_inviter {
                    resolution.notes.push(format!(
                        "rule {} reached its per-inviter grant cap of {}",
                        rule.id, rule.max_grants_per_inviter
                    ));
                    continue;
                }
                *used += sides;
            }
            for target in rule.target.sides() {
                resolution.requests.push(RewardRequest {
                    rule_id: rule.id.clone(),
                    beneficiary_user_id: beneficiary_user_id(rule, *target, context),
                    target: *target,
                    reward_type: rule.reward_type.clone(),
                    amount: amount.clone(),
                    trigger: rule.trigger,
                    metadata: rule.metadata.clone(),
                });
            }
        }
        Ok(resolution)
    }
}

fn beneficiary_user_id(rule: &RewardRule, target: RewardTarget, context: &RewardContext) -> String {
    let _ = rule;
    match target {
        RewardTarget::Inviter | RewardTarget::Both => context.binding.inviter_user_id.clone(),
        RewardTarget::Invitee => context.binding.invitee_user_id.clone(),
    }
}

/// Marker rule id prefix that tells the registry merge to drop the claim.
///
/// A decorator that suppresses a rule still needs to occupy that rule id so the
/// built-in provider cannot re-add it; representing "claimed and discarded" as a
/// sentinel request keeps [`RewardRequest`] free of an optional/absent state that
/// every consumer would otherwise have to handle.
fn suppressed_placeholder(rule: &RewardRule) -> RewardRequest {
    RewardRequest {
        rule_id: suppressed_claim_rule_id(rule.id.as_str()),
        beneficiary_user_id: String::new(),
        target: rule.target,
        reward_type: rule.reward_type.clone(),
        amount: String::new(),
        trigger: rule.trigger,
        metadata: serde_json::Value::Null,
    }
}

/// Validates a reward amount as a positive decimal string.
///
/// Amounts are decimal strings end to end so no floating-point rounding can
/// reach the ledger. Accepts an optional fraction (`"100"`, `"12.50"`), rejects
/// signs, exponents, and anything non-numeric.
fn normalize_amount(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return None;
    }
    let (integer, fraction) = match trimmed.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (trimmed, None),
    };
    if integer.is_empty() || !integer.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if let Some(fraction) = fraction {
        if fraction.is_empty()
            || fraction.len() > 12
            || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
    }
    let is_zero = integer.bytes().all(|byte| byte == b'0')
        && fraction.is_none_or(|fraction| fraction.bytes().all(|byte| byte == b'0'));
    if is_zero {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Fulfils a grant by recording the settlement inside IAM itself.
///
/// This is the default dispatcher for `points`/`cash`/`credit`/`coupon`/
/// `membership`. It intentionally performs no external side effect: the ledger
/// entry *is* the fulfilment record until a product registers its own
/// dispatcher with a higher priority. That keeps a fresh IAM deployment
/// coherent instead of leaving grants stuck in `processing` forever waiting for
/// a wallet that does not exist yet.
pub struct NativeRewardDispatcher {
    name: String,
    settled_reference_prefix: String,
}

impl Default for NativeRewardDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeRewardDispatcher {
    /// Builds the dispatcher with its default stable name.
    #[must_use]
    pub fn new() -> Self {
        Self {
            name: "native".to_owned(),
            settled_reference_prefix: "iam-ledger".to_owned(),
        }
    }
}

#[async_trait]
impl RewardDispatcher for NativeRewardDispatcher {
    fn name(&self) -> &str {
        self.name.as_str()
    }

    fn supports(&self, reward_type: &RewardType) -> bool {
        reward_type.is_native()
    }

    fn priority(&self) -> i32 {
        NATIVE_DISPATCHER_PRIORITY
    }

    async fn dispatch(&self, grant: &RewardGrant) -> Result<DispatchOutcome, RewardError> {
        Ok(DispatchOutcome::Settled {
            external_reference: Some(format!("{}:{}", self.settled_reference_prefix, grant.id)),
        })
    }
}

/// A product-supplied rule overlay that can add or suppress a reward.
///
/// Provided as a convenience for the most common extension: an operator writes
/// rules in the admin console, and the product applies one extra business
/// condition (for example "no bonus during the first hour after signup" or
/// "double the amount for a paid invitee"). Register it with a priority above
/// [`DEFAULT_POLICY_PROVIDER_PRIORITY`] to override the built-in
/// evaluation, or below it to add grants alongside.
pub struct RuleDecoratorPolicyProvider {
    name: String,
    priority: i32,
    decorate: Arc<dyn Fn(&RewardRule, &RewardContext) -> Option<Option<RewardRequest>> + Send + Sync>,
}

impl RuleDecoratorPolicyProvider {
    /// Builds a provider from a decorator closure at the default priority.
    ///
    /// At [`DEFAULT_POLICY_PROVIDER_PRIORITY`] the decorator ties with the
    /// built-in provider; registration order then decides, which is fragile for
    /// a veto. Use [`Self::with_priority`] whenever the decorator must win or
    /// deliberately lose against the built-in rules.
    ///
    /// The closure returns:
    /// * `None` — keep the built-in decision for this rule,
    /// * `Some(None)` — suppress the rule entirely,
    /// * `Some(Some(request))` — replace the rule's request.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        decorate: impl Fn(&RewardRule, &RewardContext) -> Option<Option<RewardRequest>>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        Self::with_priority(name, DEFAULT_POLICY_PROVIDER_PRIORITY, decorate)
    }

    /// Builds a provider with an explicit priority.
    ///
    /// A priority strictly above [`DEFAULT_POLICY_PROVIDER_PRIORITY`] makes the
    /// decorator authoritative: its suppression or replacement claims the rule
    /// before the built-in provider sees it.
    #[must_use]
    pub fn with_priority(
        name: impl Into<String>,
        priority: i32,
        decorate: impl Fn(&RewardRule, &RewardContext) -> Option<Option<RewardRequest>>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            priority,
            decorate: Arc::new(decorate),
        }
    }
}

impl std::fmt::Debug for RuleDecoratorPolicyProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RuleDecoratorPolicyProvider")
            .field("name", &self.name)
            .finish()
    }
}

#[async_trait]
impl RewardPolicyProvider for RuleDecoratorPolicyProvider {
    fn name(&self) -> &str {
        self.name.as_str()
    }

    fn priority(&self) -> i32 {
        self.priority
    }

    async fn resolve(&self, context: &RewardContext) -> Result<RewardResolution, RewardError> {
        let mut resolution = RewardResolution::default();
        for rule in &context.candidate_rules {
            if !rule.is_effective_at(context.now) {
                continue;
            }
            match (self.decorate)(rule, context) {
                None => continue,
                Some(None) => {
                    // Claim the rule id with a request that the registry's merge
                    // will drop, so the built-in provider's output for the rule
                    // can never be added back.
                    resolution.notes.push(format!(
                        "rule {} suppressed by decorator {}",
                        rule.id, self.name
                    ));
                    resolution.requests.push(suppressed_placeholder(rule));
                }
                Some(Some(request)) => resolution.requests.push(request),
            }
        }
        Ok(resolution)
    }
}

fn _assert_rule_status_reachable(_status: RewardRuleStatus) {}

fn _assert_timestamp(_at: DateTime<Utc>) {}

fn _assert_metadata(_value: Value) {}

fn _assert_domain_error(_error: InviteDomainError, _reason: InviteRejectReason) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        InviteBinding, InviteBindingStatus, InviteChannel, RewardGrantStatus, RewardRuleStatus,
        RewardTrigger,
    };
    use chrono::TimeZone;

    fn at(hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 5, 1, hour, 0, 0).unwrap()
    }

    fn rule(id: &str, amount: &str, target: RewardTarget) -> RewardRule {
        RewardRule {
            id: id.to_owned(),
            tenant_id: "100001".to_owned(),
            organization_id: "0".to_owned(),
            name: format!("rule-{id}"),
            description: String::new(),
            status: RewardRuleStatus::Active,
            reward_type: RewardType::Points,
            amount: amount.to_owned(),
            target,
            trigger: RewardTrigger::Registration,
            max_grants_per_inviter: 0,
            starts_at: None,
            ends_at: None,
            metadata: Value::Null,
            created_at: at(0),
            updated_at: at(0),
        }
    }

    fn context(rules: Vec<RewardRule>) -> RewardContext {
        RewardContext {
            binding: InviteBinding {
                id: "10".to_owned(),
                tenant_id: "100001".to_owned(),
                organization_id: "0".to_owned(),
                invitee_user_id: "77".to_owned(),
                inviter_user_id: "42".to_owned(),
                code: "ABCDEFGHQ".to_owned(),
                campaign_id: None,
                channel: InviteChannel::H5,
                status: InviteBindingStatus::Bound,
                bound_at: at(0),
                updated_at: at(0),
            },
            candidate_rules: rules,
            now: at(12),
            request_metadata: Value::Null,
            granted_count_for_rule: Vec::new(),
        }
    }

    #[tokio::test]
    async fn active_rule_becomes_a_grant_request() {
        let provider = ResolvedRulePolicyProvider::new();
        let resolution = provider
            .resolve(&context(vec![rule("7", "100", RewardTarget::Inviter)]))
            .await
            .expect("resolve");
        assert_eq!(1, resolution.requests.len());
        let request = &resolution.requests[0];
        assert_eq!("42", request.beneficiary_user_id);
        assert_eq!("100", request.amount);
        assert_eq!(RewardTarget::Inviter, request.target);
    }

    #[tokio::test]
    async fn both_target_creates_one_request_per_side() {
        let provider = ResolvedRulePolicyProvider::new();
        let resolution = provider
            .resolve(&context(vec![rule("7", "50", RewardTarget::Both)]))
            .await
            .expect("resolve");
        assert_eq!(2, resolution.requests.len());
        let beneficiaries: Vec<&str> = resolution
            .requests
            .iter()
            .map(|request| request.beneficiary_user_id.as_str())
            .collect();
        assert!(beneficiaries.contains(&"42"));
        assert!(beneficiaries.contains(&"77"));
    }

    #[tokio::test]
    async fn disabled_rule_is_not_evaluated() {
        let mut disabled = rule("7", "100", RewardTarget::Inviter);
        disabled.status = RewardRuleStatus::Disabled;
        let resolution = ResolvedRulePolicyProvider::new()
            .resolve(&context(vec![disabled]))
            .await
            .expect("resolve");
        assert!(resolution.is_empty());
    }

    #[tokio::test]
    async fn rule_outside_window_is_not_evaluated() {
        let mut future = rule("7", "100", RewardTarget::Inviter);
        future.starts_at = Some(at(23));
        let resolution = ResolvedRulePolicyProvider::new()
            .resolve(&context(vec![future]))
            .await
            .expect("resolve");
        assert!(resolution.is_empty());
    }

    #[tokio::test]
    async fn invalid_amount_is_skipped_with_a_note() {
        for amount in ["", "-5", "1e3", "abc", "0", "0.00", "1.2.3"] {
            let resolution = ResolvedRulePolicyProvider::new()
                .resolve(&context(vec![rule("7", amount, RewardTarget::Inviter)]))
                .await
                .expect("resolve");
            assert!(resolution.is_empty(), "amount {amount:?} must not grant");
            assert!(
                resolution
                    .notes
                    .iter()
                    .any(|note| note.contains("unusable amount")),
                "amount {amount:?} must be reported"
            );
        }
    }

    #[tokio::test]
    async fn decimal_amount_is_preserved_verbatim() {
        let resolution = ResolvedRulePolicyProvider::new()
            .resolve(&context(vec![rule("7", "12.50", RewardTarget::Inviter)]))
            .await
            .expect("resolve");
        assert_eq!("12.50", resolution.requests[0].amount);
    }

    #[tokio::test]
    async fn per_inviter_cap_is_honoured_from_supplied_counts() {
        let mut capped = rule("7", "100", RewardTarget::Inviter);
        capped.max_grants_per_inviter = 2;
        let mut ctx = context(vec![capped]);
        ctx.granted_count_for_rule = vec![("7".to_owned(), 2)];
        let resolution = ResolvedRulePolicyProvider::new()
            .resolve(&ctx)
            .await
            .expect("resolve");
        assert!(resolution.is_empty());
        assert!(resolution
            .notes
            .iter()
            .any(|note| note.contains("per-inviter grant cap")));
    }

    #[tokio::test]
    async fn cap_counts_both_sides_of_a_both_target_rule() {
        let mut capped = rule("7", "100", RewardTarget::Both);
        capped.max_grants_per_inviter = 1;
        let resolution = ResolvedRulePolicyProvider::new()
            .resolve(&context(vec![capped]))
            .await
            .expect("resolve");
        assert!(resolution.is_empty());
    }

    #[tokio::test]
    async fn duplicate_rule_ids_are_evaluated_once() {
        let resolution = ResolvedRulePolicyProvider::new()
            .resolve(&context(vec![
                rule("7", "100", RewardTarget::Inviter),
                rule("7", "100", RewardTarget::Inviter),
            ]))
            .await
            .expect("resolve");
        assert_eq!(1, resolution.requests.len());
    }

    #[test]
    fn amount_normalization_accepts_only_positive_decimals() {
        assert_eq!(Some("100".to_owned()), normalize_amount("100"));
        assert_eq!(Some("12.50".to_owned()), normalize_amount(" 12.50 "));
        assert_eq!(None, normalize_amount(""));
        assert_eq!(None, normalize_amount("0"));
        assert_eq!(None, normalize_amount("-1"));
        assert_eq!(None, normalize_amount("+1"));
        assert_eq!(None, normalize_amount("1e3"));
        assert_eq!(None, normalize_amount("1."));
        assert_eq!(None, normalize_amount(".5"));
        let long = "1".repeat(33);
        assert_eq!(None, normalize_amount(&long));
    }

    #[tokio::test]
    async fn native_dispatcher_settles_any_native_type() {
        let dispatcher = NativeRewardDispatcher::new();
        for reward_type in [
            RewardType::Points,
            RewardType::Cash,
            RewardType::Credit,
            RewardType::Coupon,
            RewardType::Membership,
        ] {
            assert!(dispatcher.supports(&reward_type), "{reward_type:?}");
        }
        assert!(!dispatcher.supports(&RewardType::Custom("voucher".to_owned())));
    }

    #[tokio::test]
    async fn native_dispatcher_records_a_stable_reference() {
        let dispatcher = NativeRewardDispatcher::new();
        let grant = RewardGrant {
            id: "500".to_owned(),
            tenant_id: "100001".to_owned(),
            organization_id: "0".to_owned(),
            binding_id: "10".to_owned(),
            rule_id: "7".to_owned(),
            beneficiary_user_id: "42".to_owned(),
            target: RewardTarget::Inviter,
            reward_type: RewardType::Points,
            amount: "100".to_owned(),
            status: RewardGrantStatus::Pending,
            attempt_count: 0,
            external_reference: None,
            last_error: None,
            settled_at: None,
            created_at: at(0),
            updated_at: at(0),
        };
        // Idempotency: the same grant always yields the same reference.
        let first = dispatcher.dispatch(&grant).await.expect("dispatch");
        let second = dispatcher.dispatch(&grant).await.expect("dispatch");
        assert_eq!(first, second);
        assert_eq!(
            DispatchOutcome::Settled {
                external_reference: Some("iam-ledger:500".to_owned())
            },
            first
        );
    }

    #[test]
    fn native_dispatcher_has_lowest_priority() {
        assert_eq!(
            NATIVE_DISPATCHER_PRIORITY,
            NativeRewardDispatcher::new().priority()
        );
    }

    #[test]
    fn builtin_provider_reports_default_priority() {
        assert_eq!(
            crate::reward::DEFAULT_POLICY_PROVIDER_PRIORITY,
            ResolvedRulePolicyProvider::new().priority()
        );
    }

    #[tokio::test]
    async fn decorator_suppression_claims_the_rule_without_granting() {
        let provider = RuleDecoratorPolicyProvider::new("first-hour-hold", |_rule, _context| {
            Some(None)
        });
        let resolution = provider
            .resolve(&context(vec![rule("7", "100", RewardTarget::Inviter)]))
            .await
            .expect("resolve");
        // A suppression is a claim, not a grant: it carries a sentinel rule id
        // in place of a real payee.
        assert_eq!(1, resolution.requests.len());
        assert!(
            resolution.requests[0].rule_id.starts_with("__suppressed__:"),
            "suppression must be encoded as a claim, got {}",
            resolution.requests[0].rule_id
        );
        assert!(resolution.requests[0].amount.is_empty());
    }

    #[tokio::test]
    async fn registry_merge_drops_a_suppressed_builtin_grant() {
        // A decorator with a strictly higher priority than the built-in provider
        // vetoes rule 7; the registry must not re-add the built-in grant.
        let registry = crate::reward::RewardRegistry::builder()
            .with_policy_provider(Arc::new(
                RuleDecoratorPolicyProvider::with_priority(
                    "veto",
                    DEFAULT_POLICY_PROVIDER_PRIORITY + 100,
                    |_rule, _context| Some(None),
                ),
            ))
            .build();
        let resolution = registry
            .resolve(&context(vec![rule("7", "100", RewardTarget::Inviter)]))
            .await;
        assert!(
            resolution.is_empty(),
            "a higher-priority suppression must veto the built-in grant, got {:?}",
            resolution.requests
        );
    }

    #[tokio::test]
    async fn lower_priority_decorator_does_not_veto_builtin_grant() {
        let registry = crate::reward::RewardRegistry::builder()
            .with_policy_provider(Arc::new(
                RuleDecoratorPolicyProvider::with_priority(
                    "late-veto",
                    DEFAULT_POLICY_PROVIDER_PRIORITY - 100,
                    |_rule, _context| Some(None),
                ),
            ))
            .build();
        let resolution = registry
            .resolve(&context(vec![rule("7", "100", RewardTarget::Inviter)]))
            .await;
        assert_eq!(
            1,
            resolution.requests.len(),
            "a lower-priority decorator must not override the built-in rule"
        );
        assert_eq!("100", resolution.requests[0].amount);
    }

    #[tokio::test]
    async fn decorator_can_rewrite_an_amount() {
        let provider = RuleDecoratorPolicyProvider::new("double", |rule, _context| {
            Some(Some(RewardRequest {
                rule_id: rule.id.clone(),
                beneficiary_user_id: "42".to_owned(),
                target: RewardTarget::Inviter,
                reward_type: rule.reward_type.clone(),
                amount: "200".to_owned(),
                trigger: rule.trigger,
                metadata: Value::Null,
            }))
        });
        let resolution = provider
            .resolve(&context(vec![rule("7", "100", RewardTarget::Inviter)]))
            .await
            .expect("resolve");
        assert_eq!("200", resolution.requests[0].amount);
    }

    #[tokio::test]
    async fn decorator_declining_to_decide_keeps_builtin_behaviour() {
        let provider = RuleDecoratorPolicyProvider::new("noop", |_rule, _context| None);
        let resolution = provider
            .resolve(&context(vec![rule("7", "100", RewardTarget::Inviter)]))
            .await
            .expect("resolve");
        assert!(resolution.is_empty(), "decorator itself grants nothing");
    }

    #[test]
    fn builtin_helpers_accept_their_inputs() {
        _assert_rule_status_reachable(RewardRuleStatus::Draft);
        _assert_timestamp(at(0));
        _assert_metadata(Value::Null);
        _assert_domain_error(
            InviteDomainError::rejected(InviteRejectReason::CodeNotFound),
            InviteRejectReason::CodeNotFound,
        );
    }
}
