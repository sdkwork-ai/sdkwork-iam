//! Typed invite-domain errors.
//!
//! The domain never returns a free-form string: every rejection carries a
//! [`InviteRejectReason`] so the API layer can map it to a stable numeric
//! contract code and an `i18nKey` without re-deriving business meaning from
//! prose (`API_SPEC.md` §15).

use std::error::Error;
use std::sync::Arc;

/// Stable, non-prose reason a request was rejected by the invite domain.
///
/// Variants are additive: a new variant must map to a new contract error code
/// rather than reusing an existing one, because clients branch on the reason.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum InviteRejectReason {
    /// No invite code was supplied but the resolved policy requires one.
    CodeRequired,
    /// The code is syntactically invalid (length, alphabet, or checksum).
    CodeMalformed,
    /// The code does not exist in the resolved tenant scope.
    CodeNotFound,
    /// The code exists but is disabled, expired, or exhausted.
    CodeInactive,
    /// The code belongs to the invitee themselves.
    SelfInvitation,
    /// The invitee is already bound to this inviter.
    AlreadyBound,
    /// The invitee is already bound to a different inviter.
    BoundToAnotherInviter,
    /// The invite campaign has not started or has already ended.
    CampaignNotActive,
    /// The inviter is not permitted to invite in the resolved scope.
    IssuerNotAllowed,
    /// The issuer already holds the maximum number of active codes.
    IssuerCodeLimitReached,
    /// The code has consumed all of its allowed uses.
    UsageLimitReached,
    /// The invitee has been rate limited for repeated attempts.
    RateLimited,
    /// The invite program is globally disabled for the resolved scope.
    ProgramDisabled,
    /// A reward rule is misconfigured or cannot be resolved.
    RewardRuleInvalid,
    /// The reward could not be dispatched after all retries.
    RewardDispatchFailed,
    /// The invite program feature is not enabled in this deployment.
    FeatureUnavailable,
}

impl InviteRejectReason {
    /// Stable snake_case token used in logs, metrics, and tests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CodeRequired => "invite_code_required",
            Self::CodeMalformed => "invite_code_malformed",
            Self::CodeNotFound => "invite_code_not_found",
            Self::CodeInactive => "invite_code_inactive",
            Self::SelfInvitation => "invite_self_invitation",
            Self::AlreadyBound => "invite_already_bound",
            Self::BoundToAnotherInviter => "invite_bound_to_another_inviter",
            Self::CampaignNotActive => "invite_campaign_not_active",
            Self::IssuerNotAllowed => "invite_issuer_not_allowed",
            Self::IssuerCodeLimitReached => "invite_issuer_code_limit_reached",
            Self::UsageLimitReached => "invite_usage_limit_reached",
            Self::RateLimited => "invite_rate_limited",
            Self::ProgramDisabled => "invite_program_disabled",
            Self::RewardRuleInvalid => "invite_reward_rule_invalid",
            Self::RewardDispatchFailed => "invite_reward_dispatch_failed",
            Self::FeatureUnavailable => "invite_feature_unavailable",
        }
    }

    /// True when retrying the identical request can never succeed.
    ///
    /// Clients use this to decide whether to clear a cached invite ticket or
    /// keep it for a later retry.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::CodeMalformed
                | Self::CodeNotFound
                | Self::CodeInactive
                | Self::SelfInvitation
                | Self::AlreadyBound
                | Self::BoundToAnotherInviter
                | Self::CampaignNotActive
                | Self::IssuerNotAllowed
                | Self::UsageLimitReached
                | Self::ProgramDisabled
                | Self::RewardRuleInvalid
        )
    }
}

/// Failure returned by invite domain operations.
#[derive(Debug, thiserror::Error)]
pub enum InviteDomainError {
    /// The request violated a documented invite rule.
    #[error("invite request rejected: {reason:?}")]
    Rejected {
        /// Stable machine-readable rejection reason.
        reason: InviteRejectReason,
    },
    /// Persistence or transport failed; the request may be retried.
    #[error("invite infrastructure failure during {operation}")]
    Infrastructure {
        /// Stable operation label that carries no tenant, user, or SQL data.
        operation: &'static str,
        /// Original failure.
        #[source]
        source: Arc<dyn Error + Send + Sync>,
    },
    /// Stored state failed an invariant when it was read back.
    #[error("invite stored state is inconsistent: {detail}")]
    InconsistentState {
        /// Human-readable, non-sensitive invariant description.
        detail: &'static str,
    },
}

impl InviteDomainError {
    /// Builds a [`InviteRejectReason`]-bearing rejection.
    #[must_use]
    pub const fn rejected(reason: InviteRejectReason) -> Self {
        Self::Rejected { reason }
    }

    /// Builds an infrastructure failure that preserves the source chain.
    #[must_use]
    pub fn infrastructure(
        operation: &'static str,
        source: impl Error + Send + Sync + 'static,
    ) -> Self {
        Self::Infrastructure {
            operation,
            source: Arc::new(source),
        }
    }

    /// The rejection reason, when this is a business rejection.
    #[must_use]
    pub const fn reason(&self) -> Option<InviteRejectReason> {
        match self {
            Self::Rejected { reason } => Some(*reason),
            Self::Infrastructure { .. } | Self::InconsistentState { .. } => None,
        }
    }

    /// True when the same request can never succeed on retry.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        match self {
            Self::Rejected { reason } => reason.is_terminal(),
            Self::Infrastructure { .. } => false,
            Self::InconsistentState { .. } => true,
        }
    }

    /// True when the failure is a retryable infrastructure problem.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        matches!(self, Self::Infrastructure { .. })
    }
}

/// Convenience alias for invite domain results.
pub type InviteDomainResult<T> = Result<T, InviteDomainError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_rejections_are_classified() {
        assert!(InviteRejectReason::CodeNotFound.is_terminal());
        assert!(InviteRejectReason::BoundToAnotherInviter.is_terminal());
        assert!(!InviteRejectReason::RateLimited.is_terminal());
        assert!(!InviteRejectReason::RewardDispatchFailed.is_terminal());
    }

    #[test]
    fn infrastructure_failure_is_retryable_and_not_terminal() {
        let error = InviteDomainError::infrastructure(
            "load_invite_code",
            std::io::Error::other("connection reset"),
        );
        assert!(error.is_retryable());
        assert!(!error.is_terminal());
        assert_eq!(None, error.reason());
    }

    #[test]
    fn rejection_reason_survives_wrapping() {
        let error = InviteDomainError::rejected(InviteRejectReason::CodeInactive);
        assert_eq!(Some(InviteRejectReason::CodeInactive), error.reason());
        assert!(error.is_terminal());
    }

    #[test]
    fn reject_reason_tokens_are_unique() {
        let reasons = [
            InviteRejectReason::CodeRequired,
            InviteRejectReason::CodeMalformed,
            InviteRejectReason::CodeNotFound,
            InviteRejectReason::CodeInactive,
            InviteRejectReason::SelfInvitation,
            InviteRejectReason::AlreadyBound,
            InviteRejectReason::BoundToAnotherInviter,
            InviteRejectReason::CampaignNotActive,
            InviteRejectReason::IssuerNotAllowed,
            InviteRejectReason::IssuerCodeLimitReached,
            InviteRejectReason::UsageLimitReached,
            InviteRejectReason::RateLimited,
            InviteRejectReason::ProgramDisabled,
            InviteRejectReason::RewardRuleInvalid,
            InviteRejectReason::RewardDispatchFailed,
            InviteRejectReason::FeatureUnavailable,
        ];
        let mut tokens = reasons
            .iter()
            .map(|reason| reason.as_str())
            .collect::<Vec<_>>();
        tokens.sort_unstable();
        let total = tokens.len();
        tokens.dedup();
        assert_eq!(total, tokens.len(), "reject reason tokens must be unique");
    }
}
