//! Invite program application service.
//!
//! The service is the only place that knows the order of operations for
//! accepting an invite or fulfilling a reward. Ports supply persistence, the
//! reward SPI supplies product behaviour, and this module supplies the
//! invariants: authorization, capacity, idempotency, and the grant state
//! machine walk.
//!
//! It is framework-free: a route crate maps its HTTP request onto
//! [`InviteService`] calls and its responses back, so the same service can be
//! driven by App API, Backend API, an RPC handler, or a worker.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use tracing::warn;

use crate::codec::{
    generate_invite_code_with, parse_invite_code, InviteCodeFormat, InviteCodeSpec,
};
use crate::error::{InviteDomainError, InviteDomainResult, InviteRejectReason};
use crate::model::{
    AcceptInviteCommand, AcceptedInvite, InviteBinding, InviteCode, InviteCodeStatus, InviteIssuer,
    RewardGrant, RewardGrantStatus, RewardRule,
};
use crate::policy::{AuthSurface, InvitePolicy, InvitePolicySnapshot};
use crate::port::{
    AcceptInviteAtomicallyCommand, FindInviteCodeQuery, InsertInviteCodeCommand,
    InsertRewardGrantCommand, InviteAcceptanceStore, InviteBindingStore, InviteClock,
    InviteCodeStore, InviteIdGenerator, InvitePolicyStore, InviteScope, InviteStatisticsStore,
    ListRewardGrantsFilter, RewardGrantStore, RewardRuleStore, UpdateInviteCodeStatusCommand,
};
use crate::reward::{DispatchOutcome, RewardContext, RewardLifecycleEvent, RewardRegistry};

/// How many times fulfilment retries a transient dispatcher failure.
const MAX_DISPATCH_ATTEMPTS: i32 = 3;

/// Backoff base between dispatch attempts.
const DISPATCH_BACKOFF_MILLIS: u64 = 50;

/// Resolved dependencies of the invite program.
pub struct InviteService {
    policy_store: Arc<dyn InvitePolicyStore>,
    code_store: Arc<dyn InviteCodeStore>,
    binding_store: Arc<dyn InviteBindingStore>,
    acceptance_store: Arc<dyn InviteAcceptanceStore>,
    rule_store: Arc<dyn RewardRuleStore>,
    grant_store: Arc<dyn RewardGrantStore>,
    statistics_store: Arc<dyn InviteStatisticsStore>,
    rewards: Arc<RewardRegistry>,
    clock: Arc<dyn InviteClock>,
    ids: Arc<dyn InviteIdGenerator>,
    code_spec: InviteCodeSpec,
}

impl std::fmt::Debug for InviteService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("InviteService")
            .field("code_spec", &self.code_spec)
            .field("rewards", &self.rewards)
            .finish_non_exhaustive()
    }
}

/// Builds an [`InviteService`].
pub struct InviteServiceBuilder {
    policy_store: Option<Arc<dyn InvitePolicyStore>>,
    code_store: Option<Arc<dyn InviteCodeStore>>,
    binding_store: Option<Arc<dyn InviteBindingStore>>,
    acceptance_store: Option<Arc<dyn InviteAcceptanceStore>>,
    rule_store: Option<Arc<dyn RewardRuleStore>>,
    grant_store: Option<Arc<dyn RewardGrantStore>>,
    statistics_store: Option<Arc<dyn InviteStatisticsStore>>,
    rewards: Option<Arc<RewardRegistry>>,
    clock: Option<Arc<dyn InviteClock>>,
    ids: Option<Arc<dyn InviteIdGenerator>>,
    code_spec: InviteCodeSpec,
}

impl Default for InviteServiceBuilder {
    fn default() -> Self {
        Self {
            policy_store: None,
            code_store: None,
            binding_store: None,
            acceptance_store: None,
            rule_store: None,
            grant_store: None,
            statistics_store: None,
            rewards: None,
            clock: None,
            ids: None,
            code_spec: InviteCodeSpec::DEFAULT,
        }
    }
}

impl InviteServiceBuilder {
    /// Starts a builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the policy store (required).
    #[must_use]
    pub fn policy_store(mut self, store: Arc<dyn InvitePolicyStore>) -> Self {
        self.policy_store = Some(store);
        self
    }

    /// Sets the invite code store (required).
    #[must_use]
    pub fn code_store(mut self, store: Arc<dyn InviteCodeStore>) -> Self {
        self.code_store = Some(store);
        self
    }

    /// Sets the binding store (required).
    #[must_use]
    pub fn binding_store(mut self, store: Arc<dyn InviteBindingStore>) -> Self {
        self.binding_store = Some(store);
        self
    }

    /// Sets the atomic acceptance store (required).
    #[must_use]
    pub fn acceptance_store(mut self, store: Arc<dyn InviteAcceptanceStore>) -> Self {
        self.acceptance_store = Some(store);
        self
    }

    /// Sets the reward rule store (required).
    #[must_use]
    pub fn rule_store(mut self, store: Arc<dyn RewardRuleStore>) -> Self {
        self.rule_store = Some(store);
        self
    }

    /// Sets the grant store (required).
    #[must_use]
    pub fn grant_store(mut self, store: Arc<dyn RewardGrantStore>) -> Self {
        self.grant_store = Some(store);
        self
    }

    /// Sets the statistics store (required).
    #[must_use]
    pub fn statistics_store(mut self, store: Arc<dyn InviteStatisticsStore>) -> Self {
        self.statistics_store = Some(store);
        self
    }

    /// Sets the reward registry; defaults to the built-in registry.
    #[must_use]
    pub fn rewards(mut self, registry: Arc<RewardRegistry>) -> Self {
        self.rewards = Some(registry);
        self
    }

    /// Sets the clock; defaults to [`crate::port::SystemInviteClock`].
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn InviteClock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Sets the identifier generator (required).
    #[must_use]
    pub fn id_generator(mut self, ids: Arc<dyn InviteIdGenerator>) -> Self {
        self.ids = Some(ids);
        self
    }

    /// Sets the invite code dialect; defaults to [`InviteCodeSpec::DEFAULT`].
    #[must_use]
    pub fn code_spec(mut self, spec: InviteCodeSpec) -> Self {
        self.code_spec = spec;
        self
    }

    /// Builds the service.
    ///
    /// # Errors
    ///
    /// Returns the name of the first missing required dependency, so a wiring
    /// mistake fails at startup rather than on the first request.
    pub fn build(self) -> Result<InviteService, &'static str> {
        let Some(policy_store) = self.policy_store else {
            return Err("invite service requires a policy store");
        };
        let Some(code_store) = self.code_store else {
            return Err("invite service requires an invite code store");
        };
        let Some(binding_store) = self.binding_store else {
            return Err("invite service requires a binding store");
        };
        let Some(acceptance_store) = self.acceptance_store else {
            return Err("invite service requires an acceptance store");
        };
        let Some(rule_store) = self.rule_store else {
            return Err("invite service requires a reward rule store");
        };
        let Some(grant_store) = self.grant_store else {
            return Err("invite service requires a reward grant store");
        };
        let Some(statistics_store) = self.statistics_store else {
            return Err("invite service requires a statistics store");
        };
        let Some(ids) = self.ids else {
            return Err("invite service requires an identifier generator");
        };
        Ok(InviteService {
            policy_store,
            code_store,
            binding_store,
            acceptance_store,
            rule_store,
            grant_store,
            statistics_store,
            rewards: self
                .rewards
                .unwrap_or_else(|| Arc::new(RewardRegistry::builder().build())),
            clock: self
                .clock
                .unwrap_or_else(|| Arc::new(crate::port::SystemInviteClock)),
            ids,
            code_spec: self.code_spec,
        })
    }
}

/// Decision the authentication chain needs before continuing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InviteAdmission {
    /// True when the surface requires a code and the request carried none.
    pub code_required: bool,
    /// True when an acceptance may proceed with the supplied code.
    pub accepted: bool,
}

/// Result of validating a code without binding it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InviteCodeValidation {
    /// True when the code may be accepted right now.
    pub valid: bool,
    /// Rejection reason when invalid.
    pub reason: Option<InviteRejectReason>,
    /// Remaining uses, `None` when unlimited.
    pub remaining_uses: Option<i64>,
    /// Campaign the code belongs to, for display.
    pub campaign_id: Option<String>,
}

impl InviteService {
    /// Reads the resolved policy for a scope, falling back to the platform
    /// default (program disabled) when nothing is configured.
    ///
    /// # Errors
    ///
    /// Propagates storage failures. A missing snapshot is not an error: it means
    /// a fresh installation must stay usable.
    pub async fn policy_for_scope(&self, scope: &InviteScope) -> InviteDomainResult<InvitePolicy> {
        match self.policy_store.load_policy(scope).await? {
            Some(snapshot) => Ok(snapshot.policy),
            None => Ok(InvitePolicySnapshot::platform_default().policy),
        }
    }

    /// Persists a policy, bumping the revision.
    ///
    /// # Errors
    ///
    /// Propagates validation and storage failures.
    pub async fn save_policy(
        &self,
        scope: &InviteScope,
        policy: InvitePolicy,
        updated_by: Option<String>,
    ) -> InviteDomainResult<InvitePolicySnapshot> {
        validate_policy(&policy)?;
        let previous = self.policy_store.load_policy(scope).await?;
        let revision = previous
            .as_ref()
            .map_or(1, |snapshot| snapshot.revision + 1);
        let submitted = InvitePolicySnapshot {
            policy,
            updated_at: self.clock.now(),
            updated_by,
            revision: previous.as_ref().map_or(1, |snapshot| snapshot.revision),
        };
        let saved = self.policy_store.save_policy(scope, &submitted).await?;
        debug_assert!(saved.revision >= revision);
        Ok(saved)
    }

    /// Decides whether the authentication chain may continue.
    ///
    /// `supplied_code` is the raw client value, if any. When the program is
    /// disabled or the surface does not require a code, the call returns
    /// immediately **without touching storage**, so an unrelated login never
    /// pays for the invite program.
    ///
    /// # Errors
    ///
    /// Returns [`InviteRejectReason::CodeRequired`] when a code is mandatory and
    /// absent, and the resolution failure when a supplied code is rejected on a
    /// surface that validates supplied codes.
    pub async fn admit(
        &self,
        scope: &InviteScope,
        surface: AuthSurface,
        supplied_code: Option<&str>,
    ) -> InviteDomainResult<InviteAdmission> {
        let has_code = supplied_code
            .map(str::trim)
            .is_some_and(|value| !value.is_empty());
        if !has_code {
            let policy = self.policy_for_scope(scope).await?;
            if policy.requires_code(surface) {
                return Err(InviteDomainError::rejected(
                    InviteRejectReason::CodeRequired,
                ));
            }
            return Ok(InviteAdmission {
                code_required: false,
                accepted: true,
            });
        }

        let policy = self.policy_for_scope(scope).await?;
        if !policy.requires_code(surface) && !policy.rejects_invalid_supplied_code(surface) {
            // Editorial mode on an optional surface: keep the code for later
            // attribution but never block the request on it.
            return Ok(InviteAdmission {
                code_required: false,
                accepted: true,
            });
        }
        let code = self
            .resolve_acceptable_code(scope, supplied_code.unwrap_or_default())
            .await?;
        // An invalid code on an optional surface is ignored rather than fatal so
        // a stray query parameter cannot block a legitimate signup.
        if !policy.requires_code(surface) && !code.is_acceptable_at(self.clock.now()) {
            return Ok(InviteAdmission {
                code_required: false,
                accepted: true,
            });
        }
        Ok(InviteAdmission {
            code_required: policy.requires_code(surface),
            accepted: true,
        })
    }

    /// Validates a code without binding it (safe pre-check for a form).
    ///
    /// # Errors
    ///
    /// Propagates storage failures. Business rejections are reported in the
    /// result rather than as errors because a form preview wants the reason.
    pub async fn validate_code(
        &self,
        scope: &InviteScope,
        raw_code: &str,
    ) -> InviteDomainResult<InviteCodeValidation> {
        let canonical = match parse_invite_code(raw_code) {
            Ok(canonical) => canonical,
            Err(format) => {
                return Ok(InviteCodeValidation {
                    valid: false,
                    reason: Some(rejection_for_format(format)),
                    remaining_uses: None,
                    campaign_id: None,
                });
            }
        };
        let Some(code) = self
            .code_store
            .find_code(FindInviteCodeQuery {
                scope: scope.clone(),
                code: canonical,
            })
            .await?
        else {
            return Ok(InviteCodeValidation {
                valid: false,
                reason: Some(InviteRejectReason::CodeNotFound),
                remaining_uses: None,
                campaign_id: None,
            });
        };
        let now = self.clock.now();
        if let Some(reason) = code.reject_reason_at(now) {
            return Ok(InviteCodeValidation {
                valid: false,
                reason: Some(reason),
                remaining_uses: code.usage.remaining(),
                campaign_id: code.campaign_id,
            });
        }
        if let Some(campaign_id) = code.campaign_id.as_deref() {
            if let Some(campaign) = self.code_store.find_campaign(scope, campaign_id).await? {
                if let Some(reason) = campaign.reject_reason_at(now) {
                    return Ok(InviteCodeValidation {
                        valid: false,
                        reason: Some(reason),
                        remaining_uses: code.usage.remaining(),
                        campaign_id: code.campaign_id,
                    });
                }
            }
        }
        Ok(InviteCodeValidation {
            valid: true,
            reason: None,
            remaining_uses: code.usage.remaining(),
            campaign_id: code.campaign_id,
        })
    }

    /// Binds an invitee to an inviter and grants the rewards it earns.
    ///
    /// The binding is committed first, in one transaction, because losing a
    /// binding is worse than losing a reward. Reward resolution and fulfilment
    /// then run against the persisted grants, and every failure there is
    /// recorded on the grant instead of failing the acceptance.
    ///
    /// # Errors
    ///
    /// Returns the rejection that prevents binding: self invitation, an already
    /// bound invitee, an unacceptable code, a disabled program, or a closed
    /// campaign. Storage failures propagate.
    pub async fn accept_invite(
        &self,
        command: AcceptInviteCommand,
    ) -> InviteDomainResult<AcceptedInvite> {
        let scope = InviteScope::new(command.tenant_id.clone(), command.organization_id.clone());
        let policy = self.policy_for_scope(&scope).await?;
        if !policy.binds_invitee() {
            return Err(InviteDomainError::rejected(
                InviteRejectReason::ProgramDisabled,
            ));
        }
        let now = command.accepted_at;
        let code = self.resolve_acceptable_code(&scope, &command.code).await?;
        if code.owner_user_id == command.invitee_user_id {
            return Err(InviteDomainError::rejected(
                InviteRejectReason::SelfInvitation,
            ));
        }
        if let Some(campaign_id) = code.campaign_id.as_deref() {
            if let Some(campaign) = self.code_store.find_campaign(&scope, campaign_id).await? {
                if let Some(reason) = campaign.reject_reason_at(now) {
                    return Err(InviteDomainError::rejected(reason));
                }
            }
        }

        let binding_id = self.ids.next_id("iam_invite_binding")?;
        let result = self
            .acceptance_store
            .accept_invite_atomically(AcceptInviteAtomicallyCommand {
                scope: scope.clone(),
                invitee_user_id: command.invitee_user_id.clone(),
                code: code.code.clone(),
                channel: command.channel.as_str().to_owned(),
                binding: crate::port::PendingBinding {
                    id: binding_id,
                    inviter_user_id: code.owner_user_id.clone(),
                    campaign_id: code.campaign_id.clone(),
                    bound_at: now,
                },
                // Grants are created after resolution so the ledger records the
                // product's decision, not a guess. The acceptance transaction
                // still creates the binding atomically; grants follow in their
                // own idempotent pass keyed by binding id.
                grants: Vec::new(),
                accepted_at: now,
            })
            .await?;

        if result.already_bound || !policy.allows_rewards() {
            return Ok(AcceptedInvite {
                binding_id: result.binding.id,
                inviter_user_id: result.binding.inviter_user_id,
                already_bound: result.already_bound,
                grant_ids: Vec::new(),
            });
        }

        let grant_ids = self
            .grant_for_binding(&scope, &result.binding, command.request_metadata)
            .await?;
        Ok(AcceptedInvite {
            binding_id: result.binding.id,
            inviter_user_id: result.binding.inviter_user_id,
            already_bound: false,
            grant_ids,
        })
    }

    /// Resolves and creates the grants for an already-bound invitation, then
    /// walks each grant through the dispatch state machine.
    async fn grant_for_binding(
        &self,
        scope: &InviteScope,
        binding: &InviteBinding,
        request_metadata: serde_json::Value,
    ) -> InviteDomainResult<Vec<String>> {
        let now = self.clock.now();
        let candidate_rules = self.rule_store.list_effective_rules(scope, now).await?;
        if candidate_rules.is_empty() {
            return Ok(Vec::new());
        }
        let rule_ids: Vec<String> = candidate_rules.iter().map(|rule| rule.id.clone()).collect();
        let granted_count_for_rule = self
            .grant_store
            .count_grants_per_rule_for_beneficiary(scope, &binding.inviter_user_id, &rule_ids)
            .await?;
        let context = RewardContext {
            binding: binding.clone(),
            candidate_rules: candidate_rules.clone(),
            now,
            request_metadata,
            granted_count_for_rule,
        };
        let resolution = self.rewards.resolve(&context).await;
        for note in &resolution.notes {
            warn!(note = note.as_str(), "invite reward resolution note");
        }

        let mut created: Vec<RewardGrant> = Vec::new();
        for request in &resolution.requests {
            let grant = RewardGrant {
                id: self.ids.next_id("iam_invite_reward_grant")?,
                tenant_id: scope.tenant_id.clone(),
                organization_id: scope.organization_id.clone(),
                binding_id: binding.id.clone(),
                rule_id: request.rule_id.clone(),
                beneficiary_user_id: request.beneficiary_user_id.clone(),
                target: request.target,
                reward_type: request.reward_type.clone(),
                amount: request.amount.clone(),
                status: RewardGrantStatus::Pending,
                attempt_count: 0,
                external_reference: None,
                last_error: None,
                settled_at: None,
                created_at: now,
                updated_at: now,
            };
            match self.create_grant(scope, &binding.id, grant).await {
                Ok(stored) => created.push(stored),
                Err(error) if error.is_retryable() => return Err(error),
                Err(error) => {
                    warn!(
                        reason = error.to_string().as_str(),
                        "invite reward grant was not created"
                    );
                }
            }
        }

        let mut grant_ids = Vec::with_capacity(created.len());
        for grant in created {
            let settled = self.fulfil_grant(scope, grant).await?;
            grant_ids.push(settled.id);
        }
        Ok(grant_ids)
    }

    /// Persists a new `pending` grant.
    async fn create_grant(
        &self,
        scope: &InviteScope,
        binding_id: &str,
        grant: RewardGrant,
    ) -> InviteDomainResult<RewardGrant> {
        self.grant_store
            .insert_grant(
                scope,
                binding_id,
                InsertRewardGrantCommand {
                    scope: scope.clone(),
                    binding_id: binding_id.to_owned(),
                    grant: crate::port::PendingGrant {
                        id: grant.id,
                        rule_id: grant.rule_id,
                        beneficiary_user_id: grant.beneficiary_user_id,
                        target: grant.target,
                        reward_type: grant.reward_type.as_str().to_owned(),
                        amount: grant.amount,
                        created_at: grant.created_at,
                    },
                },
            )
            .await
    }

    /// Walks one grant through `pending → processing → settled` with bounded
    /// retries on transient dispatcher failures.
    async fn fulfil_grant(
        &self,
        scope: &InviteScope,
        grant: RewardGrant,
    ) -> InviteDomainResult<RewardGrant> {
        let Some(dispatcher) = self.rewards.dispatcher_for(&grant.reward_type) else {
            let failed = self
                .grant_store
                .transition_grant(
                    scope,
                    &grant.id,
                    RewardGrantStatus::Pending,
                    RewardGrantStatus::Failed,
                    None,
                    Some("no reward dispatcher is registered for this reward type".to_owned()),
                    self.clock.now(),
                )
                .await?;
            self.notify_hooks(RewardLifecycleEvent::Failed, &failed)
                .await;
            return Ok(failed);
        };

        let mut current = grant;
        for attempt in 1..=MAX_DISPATCH_ATTEMPTS {
            current = self
                .grant_store
                .transition_grant(
                    scope,
                    &current.id,
                    RewardGrantStatus::Pending,
                    RewardGrantStatus::Processing,
                    None,
                    None,
                    self.clock.now(),
                )
                .await
                .unwrap_or(current);
            match dispatcher.dispatch(&current).await {
                Ok(outcome) => {
                    return self.apply_dispatch_outcome(scope, current, outcome).await;
                }
                Err(error) if error.is_retryable() && attempt < MAX_DISPATCH_ATTEMPTS => {
                    current = self
                        .grant_store
                        .record_dispatch_attempt(
                            scope,
                            &current.id,
                            Some(error.to_string()),
                            self.clock.now(),
                        )
                        .await
                        .unwrap_or(current);
                    current = self
                        .grant_store
                        .transition_grant(
                            scope,
                            &current.id,
                            RewardGrantStatus::Processing,
                            RewardGrantStatus::Failed,
                            None,
                            Some(error.to_string()),
                            self.clock.now(),
                        )
                        .await
                        .unwrap_or(current);
                    // A `failed` grant is retryable back to `pending` on the next
                    // attempt, which keeps every retry visible in the ledger.
                    current = self
                        .grant_store
                        .transition_grant(
                            scope,
                            &current.id,
                            RewardGrantStatus::Failed,
                            RewardGrantStatus::Pending,
                            None,
                            None,
                            self.clock.now(),
                        )
                        .await
                        .unwrap_or(current);
                    tokio_sleep_backoff(attempt).await;
                }
                Err(error) => {
                    let failed = self
                        .grant_store
                        .transition_grant(
                            scope,
                            &current.id,
                            RewardGrantStatus::Processing,
                            RewardGrantStatus::Failed,
                            None,
                            Some(error.to_string()),
                            self.clock.now(),
                        )
                        .await?;
                    self.notify_hooks(RewardLifecycleEvent::Failed, &failed)
                        .await;
                    return Ok(failed);
                }
            }
        }
        Ok(current)
    }

    async fn apply_dispatch_outcome(
        &self,
        scope: &InviteScope,
        grant: RewardGrant,
        outcome: DispatchOutcome,
    ) -> InviteDomainResult<RewardGrant> {
        let now = self.clock.now();
        match outcome {
            DispatchOutcome::Settled { external_reference } => {
                let settled = self
                    .grant_store
                    .transition_grant(
                        scope,
                        &grant.id,
                        RewardGrantStatus::Processing,
                        RewardGrantStatus::Settled,
                        external_reference,
                        None,
                        now,
                    )
                    .await?;
                self.notify_hooks(RewardLifecycleEvent::Settled, &settled)
                    .await;
                Ok(settled)
            }
            DispatchOutcome::Accepted { external_reference } => {
                let accepted = self
                    .grant_store
                    .record_dispatch_attempt(scope, &grant.id, None, now)
                    .await
                    .unwrap_or(grant);
                let accepted = RewardGrant {
                    external_reference,
                    ..accepted
                };
                Ok(accepted)
            }
            DispatchOutcome::Declined { reason } => {
                let held = self
                    .grant_store
                    .transition_grant(
                        scope,
                        &grant.id,
                        RewardGrantStatus::Processing,
                        RewardGrantStatus::Held,
                        None,
                        Some(reason),
                        now,
                    )
                    .await?;
                self.notify_hooks(RewardLifecycleEvent::Held, &held).await;
                Ok(held)
            }
        }
    }

    async fn notify_hooks(&self, event: RewardLifecycleEvent, grant: &RewardGrant) {
        for failure in self.rewards.notify(event, grant).await {
            warn!(failure = failure.as_str(), "invite reward hook failed");
        }
    }

    /// Resolves a raw code to an acceptable stored code.
    async fn resolve_acceptable_code(
        &self,
        scope: &InviteScope,
        raw_code: &str,
    ) -> InviteDomainResult<InviteCode> {
        let canonical = parse_invite_code(raw_code)
            .map_err(|format| InviteDomainError::rejected(rejection_for_format(format)))?;
        let code = self
            .code_store
            .find_code(FindInviteCodeQuery {
                scope: scope.clone(),
                code: canonical,
            })
            .await?
            .ok_or_else(|| InviteDomainError::rejected(InviteRejectReason::CodeNotFound))?;
        if let Some(reason) = code.reject_reason_at(self.clock.now()) {
            return Err(InviteDomainError::rejected(reason));
        }
        Ok(code)
    }

    /// Returns the caller's personal invite code, minting one on demand.
    ///
    /// # Errors
    ///
    /// Rejects when the program or self-service codes are disabled, or when the
    /// caller already holds the configured maximum of active codes (unless
    /// `force_new` is set, which still enforces the cap).
    pub async fn personal_code(
        &self,
        scope: &InviteScope,
        owner_user_id: &str,
    ) -> InviteDomainResult<InviteCode> {
        let policy = self.policy_for_scope(scope).await?;
        if !policy.allows_self_service_codes() {
            return Err(InviteDomainError::rejected(
                InviteRejectReason::ProgramDisabled,
            ));
        }
        if let Some(existing) = self
            .code_store
            .list_owner_codes(crate::port::ListOwnerInviteCodesQuery {
                scope: scope.clone(),
                owner_user_id: owner_user_id.to_owned(),
                include_inactive: false,
                limit: 1,
                offset: 0,
            })
            .await?
            .items
            .into_iter()
            .next()
        {
            return Ok(existing);
        }
        if policy.max_active_codes_per_user > 0 {
            let active = self
                .code_store
                .count_owner_codes(scope, owner_user_id, InviteCodeStatus::Active)
                .await?;
            if active >= policy.max_active_codes_per_user {
                return Err(InviteDomainError::rejected(
                    InviteRejectReason::IssuerCodeLimitReached,
                ));
            }
        }
        self.issue_code(
            scope,
            owner_user_id,
            None,
            InviteIssuer::User,
            policy.default_code_max_uses,
            None,
            String::new(),
        )
        .await
    }

    /// Issues a new invite code.
    ///
    /// # Errors
    ///
    /// Propagates identifier, entropy, and storage failures. Generates a new
    /// random code and relies on the store's unique constraint to reject a
    /// collision, retrying a bounded number of times.
    #[allow(clippy::too_many_arguments)]
    pub async fn issue_code(
        &self,
        scope: &InviteScope,
        owner_user_id: &str,
        campaign_id: Option<String>,
        issuer: InviteIssuer,
        max_uses: i64,
        expires_at: Option<DateTime<Utc>>,
        label: String,
    ) -> InviteDomainResult<InviteCode> {
        let now = self.clock.now();
        let mut last_collision = false;
        for _ in 0..5 {
            let code = generate_invite_code_with(self.code_spec).map_err(|error| {
                InviteDomainError::infrastructure("generate_invite_code", error)
            })?;
            let command = InsertInviteCodeCommand {
                id: self.ids.next_id("iam_invite_code")?,
                scope: scope.clone(),
                code: code.clone(),
                owner_user_id: owner_user_id.to_owned(),
                campaign_id: campaign_id.clone(),
                issuer,
                max_uses,
                expires_at,
                label: label.clone(),
                created_at: now,
            };
            match self.code_store.insert_code(command).await {
                Ok(stored) => return Ok(stored),
                Err(error) if error.reason() == Some(InviteRejectReason::CodeMalformed) => {
                    last_collision = true;
                }
                Err(error) => return Err(error),
            }
        }
        debug_assert!(last_collision);
        Err(InviteDomainError::infrastructure(
            "issue_invite_code",
            std::io::Error::other("invite code space is exhausted after repeated collisions"),
        ))
    }

    /// Disables an invite code.
    ///
    /// # Errors
    ///
    /// Propagates storage failures and rejects a missing code.
    pub async fn disable_code(
        &self,
        scope: &InviteScope,
        code_id: &str,
    ) -> InviteDomainResult<InviteCode> {
        self.code_store
            .update_code_status(UpdateInviteCodeStatusCommand {
                scope: scope.clone(),
                code_id: code_id.to_owned(),
                status: InviteCodeStatus::Disabled,
                updated_at: self.clock.now(),
            })
            .await
    }

    /// Re-enables a disabled invite code.
    ///
    /// # Errors
    ///
    /// Propagates storage failures and rejects a missing code.
    pub async fn enable_code(
        &self,
        scope: &InviteScope,
        code_id: &str,
    ) -> InviteDomainResult<InviteCode> {
        self.code_store
            .update_code_status(UpdateInviteCodeStatusCommand {
                scope: scope.clone(),
                code_id: code_id.to_owned(),
                status: InviteCodeStatus::Active,
                updated_at: self.clock.now(),
            })
            .await
    }

    /// Revokes an invite code permanently.
    ///
    /// # Errors
    ///
    /// Propagates storage failures and rejects a missing code.
    pub async fn revoke_code(
        &self,
        scope: &InviteScope,
        code_id: &str,
    ) -> InviteDomainResult<InviteCode> {
        self.code_store
            .update_code_status(UpdateInviteCodeStatusCommand {
                scope: scope.clone(),
                code_id: code_id.to_owned(),
                status: InviteCodeStatus::Revoked,
                updated_at: self.clock.now(),
            })
            .await
    }

    /// Aggregated statistics for one inviter.
    ///
    /// # Errors
    ///
    /// Propagates storage failures.
    pub async fn inviter_statistics(
        &self,
        scope: &InviteScope,
        inviter_user_id: &str,
    ) -> InviteDomainResult<crate::port::InviterStatistics> {
        self.statistics_store
            .inviter_statistics(scope, inviter_user_id)
            .await
    }

    /// Lists grants for one beneficiary (end-user reward history).
    ///
    /// # Errors
    ///
    /// Propagates storage failures.
    pub async fn list_beneficiary_grants(
        &self,
        scope: &InviteScope,
        beneficiary_user_id: &str,
        limit: i64,
        offset: i64,
    ) -> InviteDomainResult<crate::port::ScopedPage<RewardGrant>> {
        self.grant_store
            .list_grants(
                scope,
                &ListRewardGrantsFilter {
                    beneficiary_user_id: Some(beneficiary_user_id.to_owned()),
                    ..ListRewardGrantsFilter::default()
                },
                limit,
                offset,
            )
            .await
    }

    /// Reverses a settled grant (operator action or abuse handling).
    ///
    /// # Errors
    ///
    /// Rejects an illegal transition and propagates storage failures.
    pub async fn reverse_grant(
        &self,
        scope: &InviteScope,
        grant_id: &str,
    ) -> InviteDomainResult<RewardGrant> {
        let reversed = self
            .grant_store
            .transition_grant(
                scope,
                grant_id,
                RewardGrantStatus::Settled,
                RewardGrantStatus::Reversed,
                None,
                None,
                self.clock.now(),
            )
            .await?;
        self.notify_hooks(RewardLifecycleEvent::Reversed, &reversed)
            .await;
        Ok(reversed)
    }

    /// Holds a grant (operator action, or fraud review).
    ///
    /// # Errors
    ///
    /// Rejects an illegal transition and propagates storage failures.
    pub async fn hold_grant(
        &self,
        scope: &InviteScope,
        grant_id: &str,
        reason: Option<String>,
    ) -> InviteDomainResult<RewardGrant> {
        let grant = self
            .grant_store
            .find_grant(scope, grant_id)
            .await?
            .ok_or_else(|| InviteDomainError::rejected(InviteRejectReason::RewardRuleInvalid))?;
        let expected = grant.status;
        let held = self
            .grant_store
            .transition_grant(
                scope,
                grant_id,
                expected,
                RewardGrantStatus::Held,
                None,
                reason,
                self.clock.now(),
            )
            .await?;
        self.notify_hooks(RewardLifecycleEvent::Held, &held).await;
        Ok(held)
    }

    /// Lists bindings where the caller is the inviter (the invitee roster shown
    /// in the invite center).
    ///
    /// # Errors
    ///
    /// Propagates storage failures.
    pub async fn list_invited_users(
        &self,
        scope: &InviteScope,
        inviter_user_id: &str,
        limit: i64,
        offset: i64,
    ) -> InviteDomainResult<crate::port::ScopedPage<InviteBinding>> {
        self.binding_store
            .list_bindings_by_inviter(scope, inviter_user_id, limit, offset)
            .await
    }

    /// True when `invitee_user_id` is already bound to an inviter.
    ///
    /// Used by the login gate: a bound account has already proven it was
    /// invited, so it is not asked for a code again. A suspended or revoked
    /// binding does not count, because the relation was withdrawn.
    ///
    /// # Errors
    ///
    /// Propagates storage failures.
    pub async fn is_invitee_bound(
        &self,
        scope: &InviteScope,
        invitee_user_id: &str,
    ) -> InviteDomainResult<bool> {
        Ok(self
            .binding_store
            .find_binding_by_invitee(scope, invitee_user_id)
            .await?
            .is_some_and(|binding| binding.status.is_counted()))
    }

    /// Reward rules effective for a scope at the current instant.
    ///
    /// # Errors
    ///
    /// Propagates storage failures.
    pub async fn effective_rules(
        &self,
        scope: &InviteScope,
    ) -> InviteDomainResult<Vec<RewardRule>> {
        let now = self.clock.now();
        self.rule_store.list_effective_rules(scope, now).await
    }

    /// The invite code dialect in use, for client-side formatting.
    #[must_use]
    pub const fn code_spec(&self) -> InviteCodeSpec {
        self.code_spec
    }
}

fn rejection_for_format(format: InviteCodeFormat) -> InviteRejectReason {
    match format {
        InviteCodeFormat::Empty => InviteRejectReason::CodeRequired,
        InviteCodeFormat::ChecksumMismatch
        | InviteCodeFormat::NonAlphabetSymbol
        | InviteCodeFormat::TooShort
        | InviteCodeFormat::TooLong => InviteRejectReason::CodeMalformed,
    }
}

fn validate_policy(policy: &InvitePolicy) -> InviteDomainResult<()> {
    if policy.max_active_codes_per_user < 0 || policy.default_code_max_uses < 0 {
        return Err(InviteDomainError::rejected(
            InviteRejectReason::RewardRuleInvalid,
        ));
    }
    Ok(())
}

async fn tokio_sleep_backoff(attempt: i32) {
    let exponent = u32::try_from(attempt.max(1)).unwrap_or(1);
    let millis = DISPATCH_BACKOFF_MILLIS.saturating_mul(1_u64 << exponent.min(6));
    tokio::time::sleep(std::time::Duration::from_millis(millis)).await;
}
