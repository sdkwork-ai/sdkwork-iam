//! The reward SPI: how a product plugs its own incentive into IAM.
//!
//! IAM owns *when* a reward is due and *the durable ledger entry* that proves
//! it. It does not own *how* a reward is fulfilled, because fulfilment is where
//! products legitimately differ: one product credits a points wallet, another
//! issues a coupon into a campaign system, a third calls a partner API.
//!
//! Three extension points cover that space, and a product implements only the
//! ones it needs:
//!
//! | SPI | Question it answers | Typical implementer |
//! | --- | --- | --- |
//! | [`RewardPolicyProvider`] | *Which* grants does this acceptance earn? | Product that sells or overrides reward rules |
//! | [`RewardDispatcher`] | *How* is one grant fulfilled? | Product that owns a wallet, coupon pool, or partner API |
//! | [`RewardLifecycleHook`] | What else must happen on state change? | Notification, analytics, anti-fraud |
//!
//! [`RewardRegistry`] composes them. The registry's resolution order is fixed and
//! documented so two products integrating the same IAM build cannot disagree
//! about which rule produced which grant.
//!
//! # Built-in behaviour
//!
//! * [`ResolvedRulePolicyProvider`](crate::reward::resolved_rules)
//!   turns the operator-configured [`RewardRule`] rows into grant requests. It is
//!   the default and needs no product code.
//! * [`NativeRewardDispatcher`] fulfils `points`/`cash`/`credit`/`coupon`/
//!   `membership` by recording the settlement on the grant itself, so a product
//!   that has not built a wallet yet still gets a coherent, auditable ledger.
//! * The optional `http-dispatcher` feature adds
//!   [`HttpCallbackRewardDispatcher`](crate::reward::http) for products that
//!   expose a fulfilment webhook instead of linking Rust code.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::InviteDomainError;
use crate::model::{
    InviteBinding, RewardGrant, RewardRule, RewardTarget, RewardTrigger, RewardType,
};

pub mod builtin;

pub use builtin::{
    NativeRewardDispatcher, ResolvedRulePolicyProvider, RuleDecoratorPolicyProvider,
};

/// Failure raised by a reward SPI implementation.
#[derive(Debug, thiserror::Error)]
pub enum RewardError {
    /// The implementation rejected the request for a documented reason.
    #[error("reward rejected: {reason}")]
    Rejected {
        /// Stable machine-readable reason token.
        reason: String,
    },
    /// Delivery failed transiently; IAM retries with a bounded backoff.
    #[error("reward delivery failed during {operation}")]
    Transient {
        /// Stable operation label.
        operation: &'static str,
        /// Original failure.
        #[source]
        source: Arc<dyn std::error::Error + Send + Sync>,
    },
    /// Delivery failed permanently; IAM marks the grant `failed`.
    #[error("reward delivery permanently failed during {operation}")]
    Permanent {
        /// Stable operation label.
        operation: &'static str,
        /// Original failure.
        #[source]
        source: Arc<dyn std::error::Error + Send + Sync>,
    },
}

impl RewardError {
    /// Builds a business rejection.
    #[must_use]
    pub fn rejected(reason: impl Into<String>) -> Self {
        Self::Rejected {
            reason: reason.into(),
        }
    }

    /// Builds a retryable delivery failure.
    #[must_use]
    pub fn transient(
        operation: &'static str,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::Transient {
            operation,
            source: Arc::new(source),
        }
    }

    /// Builds a non-retryable delivery failure.
    #[must_use]
    pub fn permanent(
        operation: &'static str,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::Permanent {
            operation,
            source: Arc::new(source),
        }
    }

    /// True when IAM should retry the operation.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        matches!(self, Self::Transient { .. })
    }
}

impl From<RewardError> for InviteDomainError {
    fn from(error: RewardError) -> Self {
        let source = error.to_string();
        Self::infrastructure("reward_spi", std::io::Error::other(source))
    }
}

/// Everything a reward SPI implementation may need about one accepted invite.
#[derive(Clone, Debug)]
pub struct RewardContext {
    /// The binding that was just created.
    pub binding: InviteBinding,
    /// Rule candidates already loaded for the resolved scope, in operator order.
    pub candidate_rules: Vec<RewardRule>,
    /// Current instant from the caller's clock port.
    pub now: DateTime<Utc>,
    /// Product-defined payload carried from the acceptance request, if any.
    pub request_metadata: Value,
    /// Lifetime grant count already recorded per rule for this binding's
    /// inviter, as `(rule_id, count)`.
    ///
    /// Supplied by IAM so a policy provider can enforce a per-inviter cap
    /// without reading storage itself, which keeps providers pure and
    /// deterministic.
    pub granted_count_for_rule: Vec<(String, i64)>,
}

/// One grant a [`RewardPolicyProvider`] decided to create.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RewardRequest {
    /// Rule that produced the request.
    pub rule_id: String,
    /// Beneficiary user id.
    pub beneficiary_user_id: String,
    /// Which side of the binding the beneficiary is.
    pub target: RewardTarget,
    /// Incentive kind.
    pub reward_type: RewardType,
    /// Amount in the smallest unit of `reward_type`.
    pub amount: String,
    /// Trigger that fired.
    pub trigger: RewardTrigger,
    /// Product-defined payload forwarded to the dispatcher.
    pub metadata: Value,
}

/// The resolution a [`RewardPolicyProvider`] returns.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RewardResolution {
    /// Grants the acceptance earns.
    pub requests: Vec<RewardRequest>,
    /// Non-fatal notes recorded for operators (for example a rule skipped
    /// because a cap was reached). Never surfaced as an error.
    pub notes: Vec<String>,
}

impl RewardResolution {
    /// True when nothing is granted.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }
}

/// Marker prefix for a suppression claim returned by a decorator.
pub(crate) const SUPPRESSED_RULE_PREFIX: &str = "__suppressed__:";

/// Builds the rule id a [`RewardPolicyProvider`] returns to veto a rule.
///
/// Returning a request whose `rule_id` is `suppressed_claim_rule_id(rule_id)`
/// claims that rule id without producing a grant, so a lower-priority provider
/// (typically the built-in rule evaluation) cannot re-add it.
#[must_use]
pub fn suppressed_claim_rule_id(rule_id: &str) -> String {
    format!("{SUPPRESSED_RULE_PREFIX}{rule_id}")
}

fn suppressed_target(rule_id: &str) -> Option<&str> {
    rule_id.strip_prefix(SUPPRESSED_RULE_PREFIX)
}

/// Decides which grants one accepted invite earns.
///
/// Implementations must be **pure with respect to IAM state**: they may read
/// the supplied context, but they must not write grants themselves. IAM owns
/// persistence so that caps, idempotency, and the ledger stay consistent.
#[async_trait]
pub trait RewardPolicyProvider: Send + Sync {
    /// Stable provider name used in logs and in the registry resolution order.
    fn name(&self) -> &str;

    /// Resolution priority; a **higher** value wins when several providers
    /// return a non-empty resolution.
    ///
    /// The built-in rule provider reports [`DEFAULT_POLICY_PROVIDER_PRIORITY`].
    /// A product that wants to override rule evaluation must report a strictly
    /// higher value; a product that wants to add grants *on top of* the rules
    /// reports a lower value, and both resolutions are merged by rule id with
    /// the higher-priority provider winning ties.
    fn priority(&self) -> i32 {
        DEFAULT_POLICY_PROVIDER_PRIORITY
    }

    /// Resolves the grants earned by `context`.
    ///
    /// # Errors
    ///
    /// Returns [`RewardError`] when the provider cannot resolve a decision.
    /// A provider error never blocks the invite acceptance itself: IAM records
    /// the failure and continues, because losing a binding is worse than
    /// losing one reward.
    async fn resolve(&self, context: &RewardContext) -> Result<RewardResolution, RewardError>;
}

/// Priority reported by the built-in [`ResolvedRulePolicyProvider`].
///
/// [`ResolvedRulePolicyProvider`]: crate::reward::ResolvedRulePolicyProvider
pub const DEFAULT_POLICY_PROVIDER_PRIORITY: i32 = 100;

/// What a [`RewardDispatcher`] did with one grant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DispatchOutcome {
    /// Fulfilment accepted; the grant may settle immediately.
    Settled {
        /// Identifier of the fulfilled incentive in the product's own system.
        external_reference: Option<String>,
    },
    /// Fulfilment accepted asynchronously; IAM waits for a settlement callback.
    Accepted {
        /// Identifier to correlate the asynchronous settlement.
        external_reference: Option<String>,
    },
    /// Fulfilment was declined for a business reason; the grant moves to `held`.
    Declined {
        /// Stable reason token.
        reason: String,
    },
}

/// Fulfils one grant.
///
/// Implementations must be **idempotent** per [`RewardGrant::id`]: IAM retries a
/// transient failure with the same grant id, and a duplicate delivery must not
/// credit the beneficiary twice.
#[async_trait]
pub trait RewardDispatcher: Send + Sync {
    /// Stable dispatcher name used in logs and in the registry routing table.
    fn name(&self) -> &str;

    /// Reward types this dispatcher fulfils.
    fn supports(&self, reward_type: &RewardType) -> bool;

    /// Dispatcher priority; a **higher** value wins when several dispatchers
    /// support the same reward type. Product dispatchers must report a value
    /// above [`NativeRewardDispatcher::PRIORITY`] to override the built-in
    /// fulfilment for a native type.
    fn priority(&self) -> i32;

    /// Fulfils `grant`.
    ///
    /// # Errors
    ///
    /// Returns [`RewardError::Transient`] for retryable failures and
    /// [`RewardError::Permanent`] for non-retryable ones.
    async fn dispatch(&self, grant: &RewardGrant) -> Result<DispatchOutcome, RewardError>;
}

/// Priority reported by the built-in [`NativeRewardDispatcher`].
///
/// [`NativeRewardDispatcher`]: crate::reward::NativeRewardDispatcher
pub const NATIVE_DISPATCHER_PRIORITY: i32 = 0;

/// Lifecycle event delivered to [`RewardLifecycleHook`] implementations.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardLifecycleEvent {
    /// The grant was created with its binding.
    Granted,
    /// The dispatcher settled the grant.
    Settled,
    /// The dispatcher declined, or an operator held, the grant.
    Held,
    /// Delivery failed after all retries.
    Failed,
    /// A settled grant was reversed.
    Reversed,
}

impl RewardLifecycleEvent {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::Settled => "settled",
            Self::Held => "held",
            Self::Failed => "failed",
            Self::Reversed => "reversed",
        }
    }
}

/// Reacts to reward lifecycle changes.
///
/// Hooks are **observers**: an error is logged and never propagated, because a
/// notification failure must not roll back money.
#[async_trait]
pub trait RewardLifecycleHook: Send + Sync {
    /// Stable hook name used in logs.
    fn name(&self) -> &str;

    /// Called after the grant reached its new state.
    async fn on_event(
        &self,
        event: RewardLifecycleEvent,
        grant: &RewardGrant,
    ) -> Result<(), RewardError>;
}

/// A policy provider plus the dispatchers that fulfil its requests.
///
/// Registration is additive: [`RewardRegistry::builder`] starts from the
/// built-ins, and a product adds its own without touching IAM code.
pub struct RewardRegistry {
    providers: Vec<Arc<dyn RewardPolicyProvider>>,
    dispatchers: Vec<Arc<dyn RewardDispatcher>>,
    hooks: Vec<Arc<dyn RewardLifecycleHook>>,
}

impl std::fmt::Debug for RewardRegistry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RewardRegistry")
            .field("providers", &self.provider_names())
            .field("dispatchers", &self.dispatcher_names())
            .field("hooks", &self.hook_names())
            .finish()
    }
}

impl RewardRegistry {
    /// Starts a builder pre-populated with the built-in provider and dispatcher.
    #[must_use]
    pub fn builder() -> RewardRegistryBuilder {
        RewardRegistryBuilder::default()
    }

    /// Registered provider names in resolution order (highest priority first).
    #[must_use]
    pub fn provider_names(&self) -> Vec<&str> {
        self.providers.iter().map(|item| item.name()).collect()
    }

    /// Registered dispatcher names in routing order (highest priority first).
    #[must_use]
    pub fn dispatcher_names(&self) -> Vec<&str> {
        self.dispatchers.iter().map(|item| item.name()).collect()
    }

    /// Registered hook names in invocation order.
    #[must_use]
    pub fn hook_names(&self) -> Vec<&str> {
        self.hooks.iter().map(|item| item.name()).collect()
    }

    /// The best available policy provider, if any is registered.
    #[must_use]
    pub fn primary_policy_provider(&self) -> Option<&Arc<dyn RewardPolicyProvider>> {
        self.providers.first()
    }

    /// Resolves grants by merging every provider's resolution.
    ///
    /// Providers run in priority order, highest first. Requests are merged by
    /// `rule_id`: the first provider to claim a rule id wins, so a
    /// higher-priority product override replaces the built-in rule output
    /// instead of duplicating it. A provider error is recorded as a note and
    /// the remaining providers still run.
    ///
    /// A claim may be a *suppression*: when a provider returns
    /// [`suppressed_claim_rule_id`] for a rule, the rule id is claimed but no
    /// grant is produced, which is how a decorator vetoes a built-in grant.
    pub async fn resolve(&self, context: &RewardContext) -> RewardResolution {
        let mut merged = RewardResolution::default();
        let mut claimed: Vec<String> = Vec::new();
        for provider in &self.providers {
            match provider.resolve(context).await {
                Ok(resolution) => {
                    for mut request in resolution.requests {
                        let claim_id =
                            suppressed_target(&request.rule_id).unwrap_or(&request.rule_id);
                        let is_suppression = suppressed_target(&request.rule_id).is_some();
                        if claimed.iter().any(|id| id == claim_id) {
                            merged.notes.push(format!(
                                "rule {claim_id} already resolved by a higher priority provider"
                            ));
                            continue;
                        }
                        claimed.push(claim_id.to_owned());
                        if is_suppression {
                            continue;
                        }
                        if request.metadata.is_null() {
                            request.metadata = context.request_metadata.clone();
                        }
                        merged.requests.push(request);
                    }
                    merged.notes.extend(resolution.notes);
                }
                Err(error) => merged.notes.push(format!(
                    "policy provider {} failed: {error}",
                    provider.name()
                )),
            }
        }
        merged
    }

    /// Selects the dispatcher that fulfils `reward_type`.
    ///
    /// The highest-priority dispatcher that reports support wins, so a product
    /// can override a native type by registering with a higher priority and can
    /// add a custom type by registering any priority at all.
    #[must_use]
    pub fn dispatcher_for(&self, reward_type: &RewardType) -> Option<&Arc<dyn RewardDispatcher>> {
        self.dispatchers
            .iter()
            .find(|dispatcher| dispatcher.supports(reward_type))
    }

    /// Invokes every hook, collecting failures instead of propagating them.
    ///
    /// # Errors
    ///
    /// Never returns an error; failures are returned as notes so the caller can
    /// log them without affecting the grant's durability.
    pub async fn notify(&self, event: RewardLifecycleEvent, grant: &RewardGrant) -> Vec<String> {
        let mut failures = Vec::new();
        for hook in &self.hooks {
            if let Err(error) = hook.on_event(event, grant).await {
                failures.push(format!("hook {} failed: {error}", hook.name()));
            }
        }
        failures
    }
}

impl Default for RewardRegistry {
    fn default() -> Self {
        RewardRegistryBuilder::default().build()
    }
}

/// Builder for [`RewardRegistry`].
///
/// The default builder already contains [`ResolvedRulePolicyProvider`] and
/// [`NativeRewardDispatcher`]; registration is purely additive so IAM keeps
/// working for a product that registers nothing.
///
/// [`ResolvedRulePolicyProvider`]: crate::reward::ResolvedRulePolicyProvider
/// [`NativeRewardDispatcher`]: crate::reward::NativeRewardDispatcher
pub struct RewardRegistryBuilder {
    providers: Vec<Arc<dyn RewardPolicyProvider>>,
    dispatchers: Vec<Arc<dyn RewardDispatcher>>,
    hooks: Vec<Arc<dyn RewardLifecycleHook>>,
    include_builtins: bool,
}

impl Default for RewardRegistryBuilder {
    fn default() -> Self {
        Self {
            providers: Vec::new(),
            dispatchers: Vec::new(),
            hooks: Vec::new(),
            include_builtins: true,
        }
    }
}

impl RewardRegistryBuilder {
    /// Builds a builder **without** the built-in provider and dispatcher.
    ///
    /// Only for tests and for a host that fully replaces IAM's default reward
    /// behaviour; production hosts should use [`RewardRegistry::builder`].
    #[must_use]
    pub fn without_builtins() -> Self {
        Self {
            include_builtins: false,
            ..Self::default()
        }
    }

    /// Registers a policy provider.
    #[must_use]
    pub fn with_policy_provider(mut self, provider: Arc<dyn RewardPolicyProvider>) -> Self {
        self.providers.push(provider);
        self
    }

    /// Registers a reward dispatcher.
    #[must_use]
    pub fn with_dispatcher(mut self, dispatcher: Arc<dyn RewardDispatcher>) -> Self {
        self.dispatchers.push(dispatcher);
        self
    }

    /// Registers a lifecycle hook.
    #[must_use]
    pub fn with_hook(mut self, hook: Arc<dyn RewardLifecycleHook>) -> Self {
        self.hooks.push(hook);
        self
    }

    /// Builds the registry, applying the documented resolution order.
    ///
    /// Ordering is a **stable** sort by descending priority, so two entries with
    /// the same priority keep registration order and the outcome is
    /// reproducible across restarts.
    #[must_use]
    pub fn build(self) -> RewardRegistry {
        let mut providers = self.providers;
        let mut dispatchers = self.dispatchers;
        if self.include_builtins {
            providers.push(Arc::new(crate::reward::ResolvedRulePolicyProvider::new()));
            dispatchers.push(Arc::new(crate::reward::NativeRewardDispatcher::new()));
        }
        providers.sort_by(|left, right| right.priority().cmp(&left.priority()));
        dispatchers.sort_by(|left, right| right.priority().cmp(&left.priority()));
        RewardRegistry {
            providers,
            dispatchers,
            hooks: self.hooks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        InviteBindingStatus, InviteChannel, InviteCodeStatus, InviteCodeUsage, InviteIssuer,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn binding() -> InviteBinding {
        let at = DateTime::<Utc>::UNIX_EPOCH;
        InviteBinding {
            id: "10".to_owned(),
            tenant_id: "100001".to_owned(),
            organization_id: "0".to_owned(),
            invitee_user_id: "77".to_owned(),
            inviter_user_id: "42".to_owned(),
            code: "ABCDEFGHQ".to_owned(),
            campaign_id: None,
            channel: InviteChannel::Pc,
            status: InviteBindingStatus::Bound,
            bound_at: at,
            updated_at: at,
        }
    }

    fn grant() -> RewardGrant {
        let at = DateTime::<Utc>::UNIX_EPOCH;
        RewardGrant {
            id: "500".to_owned(),
            tenant_id: "100001".to_owned(),
            organization_id: "0".to_owned(),
            binding_id: "10".to_owned(),
            rule_id: "7".to_owned(),
            beneficiary_user_id: "42".to_owned(),
            target: RewardTarget::Inviter,
            reward_type: RewardType::Points,
            amount: "100".to_owned(),
            status: crate::model::RewardGrantStatus::Pending,
            attempt_count: 0,
            external_reference: None,
            last_error: None,
            settled_at: None,
            created_at: at,
            updated_at: at,
        }
    }

    fn context() -> RewardContext {
        RewardContext {
            binding: binding(),
            candidate_rules: Vec::new(),
            now: DateTime::<Utc>::UNIX_EPOCH,
            request_metadata: Value::Null,
            granted_count_for_rule: Vec::new(),
        }
    }

    struct FixedProvider {
        name: &'static str,
        priority: i32,
        rule_id: &'static str,
    }

    #[async_trait]
    impl RewardPolicyProvider for FixedProvider {
        fn name(&self) -> &str {
            self.name
        }

        fn priority(&self) -> i32 {
            self.priority
        }

        async fn resolve(&self, _context: &RewardContext) -> Result<RewardResolution, RewardError> {
            Ok(RewardResolution {
                requests: vec![RewardRequest {
                    rule_id: self.rule_id.to_owned(),
                    beneficiary_user_id: "42".to_owned(),
                    target: RewardTarget::Inviter,
                    reward_type: RewardType::Points,
                    amount: "100".to_owned(),
                    trigger: RewardTrigger::Registration,
                    metadata: Value::Null,
                }],
                notes: Vec::new(),
            })
        }
    }

    struct FailingProvider;

    #[async_trait]
    impl RewardPolicyProvider for FailingProvider {
        fn name(&self) -> &str {
            "failing"
        }

        fn priority(&self) -> i32 {
            999
        }

        async fn resolve(&self, _context: &RewardContext) -> Result<RewardResolution, RewardError> {
            Err(RewardError::rejected("provider offline"))
        }
    }

    struct CountingHook(AtomicUsize);

    #[async_trait]
    impl RewardLifecycleHook for CountingHook {
        fn name(&self) -> &str {
            "counter"
        }

        async fn on_event(
            &self,
            _event: RewardLifecycleEvent,
            _grant: &RewardGrant,
        ) -> Result<(), RewardError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    struct FailingHook;

    #[async_trait]
    impl RewardLifecycleHook for FailingHook {
        fn name(&self) -> &str {
            "failing-hook"
        }

        async fn on_event(
            &self,
            _event: RewardLifecycleEvent,
            _grant: &RewardGrant,
        ) -> Result<(), RewardError> {
            Err(RewardError::rejected("hook unavailable"))
        }
    }

    #[tokio::test]
    async fn default_registry_ships_builtin_provider_and_dispatcher() {
        let registry = RewardRegistry::builder().build();
        assert!(registry.provider_names().contains(&"resolved_rules"));
        assert!(registry.dispatcher_names().contains(&"native"));
        assert!(registry.hook_names().is_empty());
    }

    #[tokio::test]
    async fn higher_priority_provider_claims_the_rule_id() {
        let registry = RewardRegistry::builder()
            .with_policy_provider(Arc::new(FixedProvider {
                name: "product",
                priority: 500,
                rule_id: "override",
            }))
            .with_policy_provider(Arc::new(FixedProvider {
                name: "builtin-like",
                priority: 100,
                rule_id: "override",
            }))
            .build();
        let resolution = registry.resolve(&context()).await;
        assert_eq!(1, resolution.requests.len());
        assert!(
            registry
                .provider_names()
                .iter()
                .position(|name| *name == "product")
                .expect("registered")
                < registry
                    .provider_names()
                    .iter()
                    .position(|name| *name == "builtin-like")
                    .expect("registered")
        );
    }

    #[tokio::test]
    async fn providers_are_sorted_by_descending_priority() {
        let registry = RewardRegistry::builder()
            .with_policy_provider(Arc::new(FixedProvider {
                name: "low",
                priority: 1,
                rule_id: "a",
            }))
            .with_policy_provider(Arc::new(FixedProvider {
                name: "high",
                priority: 900,
                rule_id: "b",
            }))
            .build();
        let names = registry.provider_names();
        let high = names.iter().position(|name| *name == "high").expect("high");
        let low = names.iter().position(|name| *name == "low").expect("low");
        assert!(high < low);
    }

    #[tokio::test]
    async fn provider_failure_becomes_a_note_and_does_not_stop_others() {
        let registry = RewardRegistry::builder()
            .with_policy_provider(Arc::new(FailingProvider))
            .build();
        let resolution = registry.resolve(&context()).await;
        // The built-in resolved-rules provider still ran (with no candidate rules).
        assert!(resolution.is_empty());
        assert!(resolution
            .notes
            .iter()
            .any(|note| note.contains("policy provider failing failed")));
    }

    #[tokio::test]
    async fn custom_reward_type_routes_to_registered_dispatcher() {
        struct CustomDispatcher;

        #[async_trait]
        impl RewardDispatcher for CustomDispatcher {
            fn name(&self) -> &str {
                "product-voucher"
            }

            fn supports(&self, reward_type: &RewardType) -> bool {
                matches!(reward_type, RewardType::Custom(token) if token == "product_voucher")
            }

            fn priority(&self) -> i32 {
                10
            }

            async fn dispatch(&self, _grant: &RewardGrant) -> Result<DispatchOutcome, RewardError> {
                Ok(DispatchOutcome::Settled {
                    external_reference: Some("voucher-1".to_owned()),
                })
            }
        }

        let registry = RewardRegistry::builder()
            .with_dispatcher(Arc::new(CustomDispatcher))
            .build();
        let reward_type = RewardType::Custom("product_voucher".to_owned());
        let dispatcher = registry.dispatcher_for(&reward_type).expect("routed");
        assert_eq!("product-voucher", dispatcher.name());
    }

    #[tokio::test]
    async fn product_dispatcher_overrides_native_type_by_priority() {
        struct ProductPoints;

        #[async_trait]
        impl RewardDispatcher for ProductPoints {
            fn name(&self) -> &str {
                "product-points"
            }

            fn supports(&self, reward_type: &RewardType) -> bool {
                *reward_type == RewardType::Points
            }

            fn priority(&self) -> i32 {
                NATIVE_DISPATCHER_PRIORITY + 10
            }

            async fn dispatch(&self, _grant: &RewardGrant) -> Result<DispatchOutcome, RewardError> {
                Ok(DispatchOutcome::Settled {
                    external_reference: None,
                })
            }
        }

        let registry = RewardRegistry::builder()
            .with_dispatcher(Arc::new(ProductPoints))
            .build();
        let dispatcher = registry
            .dispatcher_for(&RewardType::Points)
            .expect("routed");
        assert_eq!("product-points", dispatcher.name());
    }

    #[tokio::test]
    async fn unsupported_reward_type_has_no_dispatcher() {
        let registry = RewardRegistry::builder().build();
        assert!(registry
            .dispatcher_for(&RewardType::Custom("unregistered".to_owned()))
            .is_none());
    }

    #[tokio::test]
    async fn hooks_run_and_failures_are_collected() {
        let counter = Arc::new(CountingHook(AtomicUsize::new(0)));
        let registry = RewardRegistry::builder()
            .with_hook(counter.clone())
            .with_hook(Arc::new(FailingHook))
            .build();
        let failures = registry
            .notify(RewardLifecycleEvent::Settled, &grant())
            .await;
        assert_eq!(1, counter.0.load(Ordering::SeqCst));
        assert_eq!(1, failures.len());
        assert!(failures[0].contains("failing-hook"));
    }

    #[test]
    fn reward_error_retryability_is_classified() {
        assert!(RewardError::transient("x", std::io::Error::other("timeout")).is_retryable());
        assert!(!RewardError::permanent("x", std::io::Error::other("denied")).is_retryable());
        assert!(!RewardError::rejected("no").is_retryable());
    }

    #[test]
    fn reward_error_converts_into_domain_infrastructure_error() {
        let domain: InviteDomainError = RewardError::rejected("no").into();
        assert!(domain.is_retryable());
    }

    #[test]
    fn without_builtins_starts_empty() {
        let registry = RewardRegistryBuilder::without_builtins().build();
        assert!(registry.provider_names().is_empty());
        assert!(registry.dispatcher_names().is_empty());
        assert!(registry.primary_policy_provider().is_none());
    }

    #[test]
    fn default_registry_is_equivalent_to_builder_default() {
        let registry = RewardRegistry::default();
        assert!(registry.provider_names().contains(&"resolved_rules"));
    }

    #[test]
    fn debug_output_lists_component_names() {
        let rendered = format!("{:?}", RewardRegistry::builder().build());
        assert!(rendered.contains("resolved_rules"));
        assert!(rendered.contains("native"));
    }

    fn _assert_binding_status_reachable() {
        let _ = InviteBindingStatus::Bound;
        let _ = InviteCodeStatus::Active;
        let _ = InviteIssuer::User;
        let _ = InviteCodeUsage {
            accepted_count: 0,
            max_uses: 0,
            reserved_count: 0,
        };
    }
}
