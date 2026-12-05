//! The resolved invite policy that gates the authentication chain.
//!
//! Authentication asks one question: *for this surface, does the caller need an
//! invite code?* The answer is derived from a tenant-scoped snapshot rather than
//! from scattered booleans, so the register form, the login form, and the
//! server-side enforcement always agree.
//!
//! Enforcement is **server-authoritative**. `register_required` and
//! `login_required` decide what happens when a code is absent; they never decide
//! what happens when a code is *present and invalid* — an invalid code is always
//! rejected when `enforce_when_supplied` is set, so a client cannot bypass a
//! program by submitting garbage.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Authentication surface a policy question is asked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthSurface {
    /// Account creation.
    Registration,
    /// Credential login.
    Login,
    /// Provider (OAuth) sign-up.
    OauthSignUp,
    /// Provider (OAuth) login.
    OauthLogin,
}

impl AuthSurface {
    /// Stable wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Registration => "registration",
            Self::Login => "login",
            Self::OauthSignUp => "oauth_sign_up",
            Self::OauthLogin => "oauth_login",
        }
    }
}

/// Which contact channel must be verified before registration completes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VerificationPolicy {
    /// Email registration requires an email verification code.
    pub email_registration_verification_required: bool,
    /// Phone registration requires an SMS verification code.
    pub phone_registration_verification_required: bool,
}

impl Default for VerificationPolicy {
    fn default() -> Self {
        Self {
            email_registration_verification_required: false,
            phone_registration_verification_required: false,
        }
    }
}

/// Resolved invite program policy for one tenant/organization scope.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InvitePolicy {
    /// Master switch. When false the whole program is inert: no code is
    /// required, no code is generated, and no reward is granted.
    pub enabled: bool,
    /// Registration without a code is rejected.
    pub register_required: bool,
    /// Login without a not-yet-bound code is rejected for unbound users.
    pub login_required: bool,
    /// Provider sign-up without a code is rejected.
    pub oauth_signup_required: bool,
    /// A code that is supplied but invalid is rejected even when that surface
    /// does not require one. Defaults to true; turning it off is a deliberate
    /// "treat bad codes as editorial" escape hatch.
    pub reject_invalid_supplied_code: bool,
    /// Every user gets a personal invite code minted on demand.
    pub self_service_codes: bool,
    /// Maximum simultaneously active personal codes per user; `0` unlimited.
    pub max_active_codes_per_user: i64,
    /// Default maximum acceptances per personal code; `0` unlimited.
    pub default_code_max_uses: i64,
    /// Whether the invitee is bound to the inviter after a successful acceptance.
    pub bind_invitee: bool,
    /// Whether a referral reward program runs for this scope.
    pub rewards_enabled: bool,
}

impl Default for InvitePolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            register_required: false,
            login_required: false,
            oauth_signup_required: false,
            reject_invalid_supplied_code: true,
            self_service_codes: true,
            max_active_codes_per_user: 1,
            default_code_max_uses: 0,
            bind_invitee: true,
            rewards_enabled: true,
        }
    }
}

impl InvitePolicy {
    /// True when `surface` rejects a request that carries no invite code.
    ///
    /// Always false when the program is disabled, so an operator turning the
    /// master switch off cannot leave a surface locked.
    #[must_use]
    pub const fn requires_code(&self, surface: AuthSurface) -> bool {
        if !self.enabled {
            return false;
        }
        match surface {
            AuthSurface::Registration => self.register_required,
            AuthSurface::Login => self.login_required,
            AuthSurface::OauthSignUp => self.oauth_signup_required,
            AuthSurface::OauthLogin => self.login_required,
        }
    }

    /// True when a supplied-but-invalid code must be rejected for `surface`.
    #[must_use]
    pub const fn rejects_invalid_supplied_code(&self, surface: AuthSurface) -> bool {
        (self.enabled && self.reject_invalid_supplied_code) || self.requires_code(surface)
    }

    /// True when a logged-in user may mint personal invite codes.
    #[must_use]
    pub const fn allows_self_service_codes(&self) -> bool {
        self.enabled && self.self_service_codes
    }

    /// True when rewards may be evaluated for this scope.
    #[must_use]
    pub const fn allows_rewards(&self) -> bool {
        self.enabled && self.rewards_enabled
    }

    /// True when an acceptance binds the invitee to the inviter.
    #[must_use]
    pub const fn binds_invitee(&self) -> bool {
        self.enabled && self.bind_invitee
    }
}

/// A stored policy snapshot with provenance.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InvitePolicySnapshot {
    /// The policy itself.
    pub policy: InvitePolicy,
    /// When the snapshot was written.
    pub updated_at: DateTime<Utc>,
    /// Principal that last wrote it, or `None` for a platform default.
    pub updated_by: Option<String>,
    /// Monotonic revision, incremented on every write.
    pub revision: i64,
}

impl Default for InvitePolicySnapshot {
    fn default() -> Self {
        Self {
            policy: InvitePolicy::default(),
            updated_at: DateTime::<Utc>::UNIX_EPOCH,
            updated_by: None,
            revision: 1,
        }
    }
}

impl InvitePolicySnapshot {
    /// Builds the platform default snapshot (program disabled).
    #[must_use]
    pub fn platform_default() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_program_never_requires_a_code() {
        let policy = InvitePolicy {
            enabled: false,
            register_required: true,
            login_required: true,
            oauth_signup_required: true,
            ..InvitePolicy::default()
        };
        for surface in [
            AuthSurface::Registration,
            AuthSurface::Login,
            AuthSurface::OauthSignUp,
            AuthSurface::OauthLogin,
        ] {
            assert!(!policy.requires_code(surface));
            assert!(!policy.rejects_invalid_supplied_code(surface));
        }
        assert!(!policy.allows_self_service_codes());
        assert!(!policy.allows_rewards());
        assert!(!policy.binds_invitee());
    }

    #[test]
    fn enabled_program_routes_each_surface_to_its_flag() {
        let policy = InvitePolicy {
            enabled: true,
            register_required: true,
            login_required: false,
            oauth_signup_required: true,
            ..InvitePolicy::default()
        };
        assert!(policy.requires_code(AuthSurface::Registration));
        assert!(policy.requires_code(AuthSurface::OauthSignUp));
        assert!(!policy.requires_code(AuthSurface::Login));
        assert!(!policy.requires_code(AuthSurface::OauthLogin));
    }

    #[test]
    fn oauth_login_follows_the_login_flag() {
        let policy = InvitePolicy {
            enabled: true,
            login_required: true,
            ..InvitePolicy::default()
        };
        assert!(policy.requires_code(AuthSurface::OauthLogin));
    }

    #[test]
    fn supplied_code_is_validated_even_when_not_required() {
        let policy = InvitePolicy {
            enabled: true,
            register_required: false,
            ..InvitePolicy::default()
        };
        assert!(policy.rejects_invalid_supplied_code(AuthSurface::Registration));
    }

    #[test]
    fn editorial_mode_tolerates_invalid_supplied_code() {
        let policy = InvitePolicy {
            enabled: true,
            register_required: false,
            reject_invalid_supplied_code: false,
            ..InvitePolicy::default()
        };
        assert!(!policy.rejects_invalid_supplied_code(AuthSurface::Registration));
    }

    #[test]
    fn required_surface_rejects_invalid_code_even_in_editorial_mode() {
        let policy = InvitePolicy {
            enabled: true,
            register_required: true,
            reject_invalid_supplied_code: false,
            ..InvitePolicy::default()
        };
        assert!(policy.rejects_invalid_supplied_code(AuthSurface::Registration));
    }

    #[test]
    fn self_service_and_rewards_follow_the_master_switch() {
        let enabled = InvitePolicy {
            enabled: true,
            self_service_codes: false,
            rewards_enabled: false,
            bind_invitee: false,
            ..InvitePolicy::default()
        };
        assert!(!enabled.allows_self_service_codes());
        assert!(!enabled.allows_rewards());
        assert!(!enabled.binds_invitee());

        let defaults = InvitePolicy {
            enabled: true,
            ..InvitePolicy::default()
        };
        assert!(defaults.allows_self_service_codes());
        assert!(defaults.allows_rewards());
        assert!(defaults.binds_invitee());
    }

    #[test]
    fn platform_default_disables_the_program() {
        let snapshot = InvitePolicySnapshot::platform_default();
        assert!(!snapshot.policy.enabled);
        assert_eq!(1, snapshot.revision);
        assert!(snapshot.updated_by.is_none());
        assert_eq!(DateTime::<Utc>::UNIX_EPOCH, snapshot.updated_at);
    }

    #[test]
    fn policy_defaults_are_commercially_safe() {
        let policy = InvitePolicy::default();
        // A fresh installation must never lock users out of registration.
        assert!(!policy.enabled);
        assert!(policy.reject_invalid_supplied_code);
        assert!(policy.self_service_codes);
        assert!(policy.bind_invitee);
    }
}
