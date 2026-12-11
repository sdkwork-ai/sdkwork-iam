//! Production deployment detection and fail-closed hardening gates.
//!
//! Environment resolution defers to the canonical authority in
//! `sdkwork_iam_bootstrap::runtime_environment` so every crate decides
//! development-vs-production from the same ordered keys. Deployment mode
//! alone never opts a server deployment into development shortcuts: only
//! the single-user `desktop` surface keeps the local exception, while
//! `private`/`local` server deployments run hardened.

/// Returns true when IAM runs in the hardened production posture: the
/// canonical environment is production-like (including unset, unknown, and
/// `staging`) and the surface is not the single-user desktop deployment.
pub fn is_production_iam_deployment() -> bool {
    sdkwork_iam_bootstrap::canonical_iam_environment()
        == sdkwork_iam_bootstrap::IamRuntimeEnvironment::Production
        && !sdkwork_iam_bootstrap::iam_deployment_mode_is_desktop()
}

/// Returns true only when the deployment explicitly opts into development
/// behavior via the canonical environment (development/test/demo) or the
/// single-user desktop deployment mode.
///
/// Unset environment variables do **not** qualify — IAM defaults to hardened production posture.
pub fn is_explicit_development_iam_deployment() -> bool {
    sdkwork_iam_bootstrap::canonical_iam_environment().is_explicit_development()
        || sdkwork_iam_bootstrap::iam_deployment_mode_is_desktop()
}

/// Fail closed when unsafe shortcuts are enabled outside an explicit development profile.
pub fn assert_production_hardening() -> Result<(), String> {
    if is_explicit_development_iam_deployment() {
        return Ok(());
    }

    if read_env_value(&["SDKWORK_IAM_ALLOW_DEV_AUTH_FALLBACK"])
        .is_some_and(|value| matches!(value.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"))
    {
        return Err(
            "SDKWORK_IAM_ALLOW_DEV_AUTH_FALLBACK is forbidden outside explicit development IAM deployments"
                .to_string(),
        );
    }

    if read_env_value(&["SDKWORK_IAM_DEV_FIXED_VERIFY_CODE"])
        .filter(|value| !value.is_empty())
        .is_some()
    {
        return Err(
            "SDKWORK_IAM_DEV_FIXED_VERIFY_CODE is forbidden outside explicit development IAM deployments"
                .to_string(),
        );
    }

    if read_env_value(&[
        "SDKWORK_IAM_SUPER_ADMIN_PASSWORD",
        "SDKWORK_IAM_BOOTSTRAP_PASSWORD",
    ])
    .is_some()
    {
        return Err(
            "automatic super-admin password bootstrap is forbidden outside explicit development IAM deployments"
                .to_string(),
        );
    }

    if env_flag_enabled(&["SDKWORK_IAM_ALLOW_SUPER_ADMIN_DB_AUTH"]) {
        return Err(
            "SDKWORK_IAM_ALLOW_SUPER_ADMIN_DB_AUTH is forbidden outside explicit development IAM deployments"
                .to_string(),
        );
    }

    if oauth_client_secret_env_override_present() {
        return Err(
            "OAuth client secret environment overrides are forbidden outside explicit development IAM deployments"
                .to_string(),
        );
    }

    if env_flag_enabled(&["SDKWORK_IAM_EMAIL_VERIFICATION_REQUIRED"])
        && !env_flag_enabled(&["SDKWORK_IAM_MESSAGING_VERIFICATION_ENABLED"])
    {
        return Err(
            "email verification requires SDKWORK_IAM_MESSAGING_VERIFICATION_ENABLED outside explicit development IAM deployments"
                .to_string(),
        );
    }

    if read_env_value(&[
        "SDKWORK_IAM_OAUTH_WEBHOOK_VERIFICATION_TOKEN",
        "SDKWORK_IAM_OAUTH_WEBHOOK_VERIFY_TOKEN",
    ])
    .is_some()
    {
        return Err(
            "OAuth webhook verification env overrides are forbidden outside explicit development IAM deployments"
                .to_string(),
        );
    }

    match read_env_value(&["SDKWORK_IAM_SIGNING_MASTER_SECRET"]) {
        None => {
            return Err(
                "SDKWORK_IAM_SIGNING_MASTER_SECRET is required outside explicit development IAM deployments"
                    .to_string(),
            );
        }
        Some(secret) if secret.chars().count() < 32 => {
            return Err(
                "SDKWORK_IAM_SIGNING_MASTER_SECRET must be at least 32 characters outside explicit development IAM deployments"
                    .to_string(),
            );
        }
        Some(_) => {}
    }

    Ok(())
}

/// Returns true when OAuth inbound client secrets may be read from environment variables.
pub fn allows_oauth_client_secret_env_override() -> bool {
    is_explicit_development_iam_deployment()
}

fn oauth_client_secret_env_override_present() -> bool {
    if read_env_value(&["SDKWORK_IAM_OAUTH_CLIENT_SECRET"]).is_some() {
        return true;
    }

    std::env::vars().any(|(key, value)| {
        key.starts_with("SDKWORK_IAM_OAUTH_")
            && key.ends_with("_CLIENT_SECRET")
            && !value.trim().is_empty()
    })
}

fn env_flag_enabled(keys: &[&str]) -> bool {
    read_env_value(keys).is_some_and(|value| {
        matches!(
            value.as_str(),
            "1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON"
        )
    })
}

fn read_env_value(keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| std::env::var(key).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{
        assert_production_hardening, is_explicit_development_iam_deployment,
        is_production_iam_deployment,
    };

    fn clear_deployment_env_keys() {
        for (key, _) in std::env::vars() {
            if key.starts_with("SDKWORK_IAM_OAUTH_") && key.ends_with("_CLIENT_SECRET") {
                std::env::remove_var(&key);
            }
        }
        for key in [
            "SDKWORK_IM_ENVIRONMENT",
            "SDKWORK_ENV",
            "SDKWORK_ENVIRONMENT",
            "SDKWORK_DEPLOYMENT_MODE",
            "SDKWORK_IM_DEPLOYMENT_MODE",
            "SDKWORK_IAM_ALLOW_DEV_AUTH_FALLBACK",
            "SDKWORK_IAM_DEV_FIXED_VERIFY_CODE",
            "SDKWORK_IAM_SIGNING_MASTER_SECRET",
            "SDKWORK_IAM_ALLOW_SUPER_ADMIN_DB_AUTH",
            "SDKWORK_IAM_OAUTH_CLIENT_SECRET",
            "SDKWORK_IAM_EMAIL_VERIFICATION_REQUIRED",
            "SDKWORK_IAM_MESSAGING_VERIFICATION_ENABLED",
            "SDKWORK_IAM_SUPER_ADMIN_PASSWORD",
            "SDKWORK_IAM_BOOTSTRAP_PASSWORD",
            "SDKWORK_IAM_OAUTH_WEBHOOK_VERIFICATION_TOKEN",
            "SDKWORK_IAM_OAUTH_WEBHOOK_VERIFY_TOKEN",
        ] {
            std::env::remove_var(key);
        }
    }

    #[test]
    fn production_profile_detects_im_environment() {
        let _env_lock = crate::test_env_lock::lock();
        std::env::set_var("SDKWORK_IM_ENVIRONMENT", "production");
        assert!(is_production_iam_deployment());
        assert!(!is_explicit_development_iam_deployment());
        std::env::remove_var("SDKWORK_IM_ENVIRONMENT");
    }

    #[test]
    fn production_posture_requires_hardening_configuration() {
        let _env_lock = crate::test_env_lock::lock();
        clear_deployment_env_keys();
        std::env::set_var("SDKWORK_IM_ENVIRONMENT", "production");
        std::env::remove_var("SDKWORK_IAM_SIGNING_MASTER_SECRET");
        assert!(
            assert_production_hardening().is_err(),
            "production posture must fail closed without hardened configuration"
        );
        clear_deployment_env_keys();
    }

    #[test]
    fn explicit_development_skips_hardening_requirements() {
        let _env_lock = crate::test_env_lock::lock();
        clear_deployment_env_keys();
        std::env::set_var("SDKWORK_IM_ENVIRONMENT", "development");
        assert!(is_explicit_development_iam_deployment());
        assert!(assert_production_hardening().is_ok());
        clear_deployment_env_keys();
    }

    #[test]
    fn generic_development_environment_is_explicit_development() {
        let _env_lock = crate::test_env_lock::lock();
        clear_deployment_env_keys();
        std::env::set_var("SDKWORK_ENVIRONMENT", "development");
        assert!(is_explicit_development_iam_deployment());
        assert!(assert_production_hardening().is_ok());
        clear_deployment_env_keys();
    }

    #[test]
    fn production_hardening_rejects_dev_auth_fallback_override() {
        let _env_lock = crate::test_env_lock::lock();
        clear_deployment_env_keys();
        std::env::set_var(
            "SDKWORK_IAM_SIGNING_MASTER_SECRET",
            "test-signing-master-secret-0123456789ab",
        );
        std::env::set_var("SDKWORK_IAM_ALLOW_DEV_AUTH_FALLBACK", "1");
        let error = assert_production_hardening().expect_err("must reject dev auth fallback");
        assert!(error.contains("DEV_AUTH_FALLBACK"));
        clear_deployment_env_keys();
    }

    #[test]
    fn production_hardening_rejects_email_verification_without_messaging() {
        let _env_lock = crate::test_env_lock::lock();
        clear_deployment_env_keys();
        std::env::set_var(
            "SDKWORK_IAM_SIGNING_MASTER_SECRET",
            "test-signing-master-secret-0123456789ab",
        );
        std::env::set_var("SDKWORK_IAM_EMAIL_VERIFICATION_REQUIRED", "true");
        let error = assert_production_hardening()
            .expect_err("must reject email verification without messaging integration");
        assert!(error.contains("MESSAGING_VERIFICATION_ENABLED"));
        clear_deployment_env_keys();
    }

    #[test]
    fn private_deployment_mode_does_not_skip_production_hardening() {
        let _env_lock = crate::test_env_lock::lock();
        clear_deployment_env_keys();
        std::env::set_var("SDKWORK_DEPLOYMENT_MODE", "private");
        assert!(!is_explicit_development_iam_deployment());
        assert!(is_production_iam_deployment());
        assert!(
            assert_production_hardening().is_err(),
            "private server deployments must not opt out of hardening via deployment mode"
        );
        clear_deployment_env_keys();
    }

    #[test]
    fn short_signing_master_secret_is_rejected_in_production() {
        let _env_lock = crate::test_env_lock::lock();
        clear_deployment_env_keys();
        std::env::set_var("SDKWORK_IAM_SIGNING_MASTER_SECRET", "too-short");
        let error =
            assert_production_hardening().expect_err("must reject short signing master secret");
        assert!(error.contains("at least 32 characters"));
        clear_deployment_env_keys();
    }

    #[test]
    fn production_hardening_rejects_oauth_client_secret_env_override() {
        let _env_lock = crate::test_env_lock::lock();
        clear_deployment_env_keys();
        std::env::set_var(
            "SDKWORK_IAM_SIGNING_MASTER_SECRET",
            "test-signing-master-secret-0123456789ab",
        );
        std::env::set_var("SDKWORK_IAM_OAUTH_CLIENT_SECRET", "secret");
        let error = assert_production_hardening()
            .expect_err("must reject oauth client secret env override");
        assert!(error.contains("OAuth client secret"));
        clear_deployment_env_keys();
    }
}
