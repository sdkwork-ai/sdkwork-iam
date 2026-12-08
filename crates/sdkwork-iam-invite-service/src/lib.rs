//! Persistence-neutral invite code domain model for SDKWork IAM.
//!
//! This crate owns the vocabulary, invariants, and state machines of the IAM
//! invite program: invite codes and campaigns, invite bindings, reward rules,
//! reward grants, and the policy snapshot that gates registration and login.
//!
//! It intentionally has no database, HTTP, or framework dependency so that any
//! host (route crate, RPC handler, worker, or embedded application) can depend
//! on the same contract. Persistence lives in
//! `sdkwork-iam-invite-repository-sqlx`; transport lives in the route crates.
//!
//! # Composition
//!
//! * [`model`] — value objects and entities, including their state machines.
//! * [`policy`] — the resolved invite policy snapshot used by the auth chain.
//! * [`codec`] — code normalization, generation, and the checksum alphabet.
//! * [`error`] — typed domain errors with stable contract categories.
//! * [`reward`] — the reward SPI (`RewardPolicyProvider`, `RewardDispatcher`,
//!   `RewardLifecycleHook`, and the [`reward::RewardRegistry`]) that lets a
//!   product plug in its own incentive without forking IAM.
//! * [`port`] — the persistence ports the service layer needs, expressed as
//!   async traits so the storage engine stays swappable.

#![forbid(unsafe_code)]

pub mod codec;
pub mod error;
pub mod model;
pub mod policy;
pub mod port;
pub mod reward;
pub mod service;

pub use codec::{
    generate_invite_code, generate_invite_code_with, normalize_invite_code, InviteCodeFormat,
    InviteCodeIssueError, InviteCodeSpec, INVITE_CODE_ALPHABET,
};
pub use error::{InviteDomainError, InviteRejectReason};
pub use model::{
    AcceptInviteCommand, AcceptedInvite, InviteBinding, InviteBindingStatus, InviteCampaign,
    InviteCampaignStatus, InviteChannel, InviteCode, InviteCodeStatus, InviteCodeUsage,
    InviteIssuer, InviteeProfile, RewardGrant, RewardGrantStatus, RewardRule, RewardRuleStatus,
    RewardTarget, RewardTrigger, RewardType,
};
pub use policy::{AuthSurface, InvitePolicy, InvitePolicySnapshot, VerificationPolicy};
pub use port::{
    AcceptInviteAtomicallyCommand, AcceptInviteAtomicallyResult, AdminListInviteCodesFilter,
    AdminListRewardRulesFilter, FindInviteCodeQuery, InsertInviteCodeCommand,
    InsertRewardGrantCommand, InviteAcceptanceStore, InviteBindingStore, InviteClock,
    InviteCodePage, InviteCodeStore, InviteIdGenerator, InvitePolicyStore, InviteScope,
    InviteStatisticsStore, ListOwnerInviteCodesQuery, ListRewardGrantsFilter, PendingBinding,
    PendingGrant, RewardGrantStore, RewardRuleStore, ScopedPage, SystemInviteClock,
    UpdateInviteCodeStatusCommand,
};
pub use reward::{
    suppressed_claim_rule_id, DispatchOutcome, NativeRewardDispatcher, ResolvedRulePolicyProvider,
    RewardContext, RewardDispatcher, RewardError, RewardLifecycleEvent, RewardLifecycleHook,
    RewardPolicyProvider, RewardRegistry, RewardRegistryBuilder, RewardRequest, RewardResolution,
    RuleDecoratorPolicyProvider, NATIVE_DISPATCHER_PRIORITY,
};
pub use service::{InviteAdmission, InviteCodeValidation, InviteService, InviteServiceBuilder};
