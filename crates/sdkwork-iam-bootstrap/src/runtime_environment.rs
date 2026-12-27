//! Canonical IAM runtime-environment resolution.
//!
//! This module is the single authority for deciding whether an IAM process
//! runs in an explicit development/test/demo posture or in a hardened
//! production posture. Every crate that needs the distinction reads the same
//! ordered environment keys through [`canonical_iam_environment`]; no crate
//! may re-derive the decision from a subset of keys or from deployment-mode
//! values such as `private`.
//!
//! Resolution order (first present, non-empty value wins):
//! `SDKWORK_IM_ENVIRONMENT`, `SDKWORK_ENVIRONMENT`, `SDKWORK_ENV`,
//! `SDKWORK_LIFECYCLE_ENVIRONMENT`, `CRAW_CHAT_ENVIRONMENT` (legacy).
//! Unset or unrecognized values resolve to [`IamRuntimeEnvironment::Production`]
//! so a missing variable fails closed instead of silently enabling
//! development shortcuts.

/// Ordered environment variables consulted for the runtime environment.
pub const IAM_ENVIRONMENT_ENV_KEYS: [&str; 5] = [
    "SDKWORK_IM_ENVIRONMENT",
    "SDKWORK_ENVIRONMENT",
    "SDKWORK_ENV",
    "SDKWORK_LIFECYCLE_ENVIRONMENT",
    "CRAW_CHAT_ENVIRONMENT",
];

/// Deployment-mode variables consulted only for the single-user desktop
/// exception (see [`iam_allows_plaintext_secret_refs`]).
pub const IAM_DEPLOYMENT_MODE_ENV_KEYS: [&str; 2] =
    ["SDKWORK_DEPLOYMENT_MODE", "SDKWORK_IM_DEPLOYMENT_MODE"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IamRuntimeEnvironment {
    Development,
    Test,
    Demo,
    Production,
}

impl IamRuntimeEnvironment {
    /// Stable string form persisted/stamped by IAM configuration readers.
    pub fn as_str(self) -> &'static str {
        match self {
            IamRuntimeEnvironment::Development => "development",
            IamRuntimeEnvironment::Test => "test",
            IamRuntimeEnvironment::Demo => "demo",
            IamRuntimeEnvironment::Production => "prod",
        }
    }

    /// True for the explicit non-production postures (development, test,
    /// demo showcase). Production-like values such as `staging` are not
    /// development postures.
    pub fn is_explicit_development(self) -> bool {
        matches!(
            self,
            IamRuntimeEnvironment::Development
                | IamRuntimeEnvironment::Test
                | IamRuntimeEnvironment::Demo
        )
    }
}

/// Resolves the canonical runtime environment from process environment.
pub fn canonical_iam_environment() -> IamRuntimeEnvironment {
    let value = IAM_ENVIRONMENT_ENV_KEYS
        .iter()
        .find_map(|key| std::env::var(key).ok())
        .map(|value| value.trim().to_ascii_lowercase());
    match value.as_deref() {
        Some("dev") | Some("development") | Some("local") => IamRuntimeEnvironment::Development,
        Some("test") | Some("testing") => IamRuntimeEnvironment::Test,
        Some("demo") => IamRuntimeEnvironment::Demo,
        // "staging", "prod", "production", unknown, and unset all fail
        // closed to production posture.
        _ => IamRuntimeEnvironment::Production,
    }
}

/// True when either deployment-mode variable names the single-user desktop
/// surface. On-premises `private` and generic `local` server deployments are
/// deliberately not desktop: they serve real tenants and must run hardened.
pub fn iam_deployment_mode_is_desktop() -> bool {
    IAM_DEPLOYMENT_MODE_ENV_KEYS
        .iter()
        .find_map(|key| std::env::var(key).ok())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("desktop"))
}

/// True when plaintext (unencrypted) secret references may be persisted:
/// explicit development/test/demo postures and the single-user desktop
/// surface. Production postures must encrypt with a signing master secret.
pub fn iam_allows_plaintext_secret_refs() -> bool {
    canonical_iam_environment().is_explicit_development() || iam_deployment_mode_is_desktop()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clear_environment_keys() {
        for key in IAM_ENVIRONMENT_ENV_KEYS
            .iter()
            .chain(IAM_DEPLOYMENT_MODE_ENV_KEYS.iter())
        {
            std::env::remove_var(key);
        }
    }

    #[test]
    fn unset_environment_fails_closed_to_production() {
        let _lock = crate::test_env_lock::lock();
        clear_environment_keys();
        assert_eq!(
            canonical_iam_environment(),
            IamRuntimeEnvironment::Production
        );
        assert!(!iam_allows_plaintext_secret_refs());
        clear_environment_keys();
    }

    #[test]
    fn im_environment_wins_over_generic_environment() {
        let _lock = crate::test_env_lock::lock();
        clear_environment_keys();
        std::env::set_var("SDKWORK_IM_ENVIRONMENT", "development");
        std::env::set_var("SDKWORK_ENVIRONMENT", "production");
        assert_eq!(
            canonical_iam_environment(),
            IamRuntimeEnvironment::Development
        );
        clear_environment_keys();
    }

    #[test]
    fn staging_is_production_posture() {
        let _lock = crate::test_env_lock::lock();
        clear_environment_keys();
        std::env::set_var("SDKWORK_IM_ENVIRONMENT", "staging");
        assert_eq!(
            canonical_iam_environment(),
            IamRuntimeEnvironment::Production
        );
        clear_environment_keys();
    }

    #[test]
    fn private_deployment_mode_is_not_a_development_posture() {
        let _lock = crate::test_env_lock::lock();
        clear_environment_keys();
        std::env::set_var("SDKWORK_DEPLOYMENT_MODE", "private");
        assert_eq!(
            canonical_iam_environment(),
            IamRuntimeEnvironment::Production
        );
        assert!(!iam_allows_plaintext_secret_refs());
        clear_environment_keys();
    }

    #[test]
    fn desktop_deployment_mode_allows_plaintext_secret_refs() {
        let _lock = crate::test_env_lock::lock();
        clear_environment_keys();
        std::env::set_var("SDKWORK_DEPLOYMENT_MODE", "desktop");
        assert!(iam_allows_plaintext_secret_refs());
        clear_environment_keys();
    }
}
