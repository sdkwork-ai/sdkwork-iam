//! Per-deploy-application official-account login configuration.
//!
//! The App Center binds the WeChat official account an application environment
//! publishes through in `deploy_application_resource_link`. The same binding
//! carries the login authorization policy for that application:
//!
//! ```json
//! {
//!   "loginAuthorization": {
//!     "enabled": true,
//!     "scope": "base",
//!     "accountAssociation": {
//!       "enabled": true,
//!       "channel": "phone",
//!       "autoLinkVerifiedContact": true,
//!       "requireContactBinding": false
//!     },
//!     "autoRegistrationEnabled": true
//!   }
//! }
//! ```
//!
//! The configuration is read per runtime application and lifecycle environment,
//! not per tenant: two applications may bind the same official account and still
//! need different login scopes or account-association rules. A binding without a
//! `loginAuthorization` object keeps the tenant policy, which is the compatible
//! behavior for rows written before this capability existed.

use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row};

use crate::account_binding_policy::{OauthAssociationChannel, OauthLoginAccountAssociationPolicy};

/// WeChat official-account web-authorization scope exposed by the App Center.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OfficialAccountLoginScope {
    /// `snsapi_base`: silent authorization, openid only.
    #[default]
    Base,
    /// `snsapi_userinfo`: explicit consent, nickname/avatar available.
    Userinfo,
}

impl OfficialAccountLoginScope {
    #[must_use]
    pub const fn as_snsapi_scope(self) -> &'static str {
        match self {
            Self::Base => "snsapi_base",
            Self::Userinfo => "snsapi_userinfo",
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Userinfo => "userinfo",
        }
    }
}

/// Login authorization policy attached to one application's official-account
/// binding.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OfficialAccountLoginConfig {
    /// Whether the application exposes the official-account login entry at all.
    #[serde(default)]
    pub enabled: bool,
    /// Web-authorization scope the application's H5 login uses.
    #[serde(default)]
    pub scope: OfficialAccountLoginScope,
    /// Existing-account association policy for this application.
    #[serde(default)]
    pub account_association: OauthLoginAccountAssociationPolicy,
    /// Whether an unknown external identity may create an account.
    #[serde(default = "default_true")]
    pub auto_registration_enabled: bool,
}

impl Default for OfficialAccountLoginConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            scope: OfficialAccountLoginScope::Base,
            account_association: OauthLoginAccountAssociationPolicy::default(),
            auto_registration_enabled: true,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Loads the login configuration of the official account bound to one runtime
/// application environment.
///
/// Selection follows the same rules as the WeChat Pay exchange resolver: the
/// requested environment wins, then production, then the remaining lifecycle
/// environments. The Deploy schema may be absent from an IAM-only database; that
/// is "no application binding" and therefore `Ok(None)`.
///
/// A `loginAuthorization` object that exists but cannot be decoded is an error:
/// silently falling back to the tenant policy would ignore the operator's
/// explicit scope and association choice.
pub async fn load_official_account_login_config_for_runtime_app(
    pg: &PgPool,
    tenant_id: &str,
    runtime_app_id: Option<&str>,
    environment: Option<&str>,
) -> Result<Option<OfficialAccountLoginConfig>, String> {
    let Some(runtime_app_id) = runtime_app_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };
    let Ok(deploy_app_id) = runtime_app_id.parse::<i64>() else {
        return Ok(None);
    };
    if deploy_app_id <= 0 {
        return Ok(None);
    }
    let Ok(tenant_anchor) = tenant_id.trim().parse::<i64>() else {
        return Ok(None);
    };
    let preferred_environment = canonical_deploy_environment(environment).unwrap_or("");

    let row = match sqlx::query(
        "SELECT metadata::text AS metadata \
         FROM deploy_application_resource_link \
         WHERE app_id = $1 AND (tenant_id = $2 OR tenant_id = 0) \
           AND resource_kind = 'official_account' \
           AND binding_status = 'ACTIVE' AND deleted_at IS NULL \
         ORDER BY CASE env_key \
                      WHEN $3 THEN 0 \
                      WHEN 'production' THEN 1 \
                      WHEN 'staging' THEN 2 \
                      WHEN 'demo' THEN 3 \
                      WHEN 'test' THEN 4 \
                      WHEN 'development' THEN 5 \
                      ELSE 6 \
                  END, \
                  updated_at DESC, id \
         LIMIT 1",
    )
    .bind(deploy_app_id)
    .bind(tenant_anchor)
    .bind(preferred_environment)
    .fetch_optional(pg)
    .await
    {
        Ok(row) => row,
        Err(error) => {
            tracing::debug!(
                error = %error,
                deploy_app_id,
                "deploy resource link lookup unavailable; using the tenant login policy"
            );
            return Ok(None);
        }
    };
    let Some(row) = row else {
        return Ok(None);
    };
    let metadata = row.try_get::<String, _>("metadata").unwrap_or_default();
    let value: serde_json::Value = serde_json::from_str(&metadata).map_err(|error| {
        format!("application official-account binding metadata is not JSON: {error}")
    })?;
    let Some(login) = value.get("loginAuthorization") else {
        return Ok(None);
    };
    if login.is_null() {
        return Ok(None);
    }
    let config: OfficialAccountLoginConfig =
        serde_json::from_value(login.clone()).map_err(|error| {
            format!("application official-account login configuration is invalid: {error}")
        })?;
    Ok(Some(config))
}

/// Applies an application configuration over a tenant policy.
///
/// The tenant policy remains the outer gate: an application cannot enable a
/// login surface the tenant disabled. Everything else (scope, association
/// channel, auto-registration) is the application's explicit choice.
#[must_use]
pub fn apply_official_account_login_config(
    mut policy: crate::account_binding_policy::AccountBindingPolicyDocument,
    config: &OfficialAccountLoginConfig,
) -> crate::account_binding_policy::AccountBindingPolicyDocument {
    if !config.enabled {
        // The application setting is about the official-account entry only.
        // Disabling it must not switch off Google/GitHub/QQ login for the same
        // application, so it narrows the target provider rather than the tenant
        // master switch.
        policy.oauth_login.wechat_official_account_enabled = false;
    }
    policy.oauth_login.auto_registration_enabled = config.auto_registration_enabled;
    policy.oauth_login.account_association = config.account_association.clone();
    policy
}

/// The channel configured for an application's account association.
#[must_use]
pub fn application_association_channel(
    config: &OfficialAccountLoginConfig,
) -> OauthAssociationChannel {
    config.account_association.channel
}

/// Maps an IAM runtime environment onto the Deploy lifecycle key.
fn canonical_deploy_environment(environment: Option<&str>) -> Option<&'static str> {
    match environment?.trim().to_ascii_lowercase().as_str() {
        "prod" | "production" => Some("production"),
        "staging" | "stage" => Some("staging"),
        "demo" => Some("demo"),
        "test" | "testing" => Some("test"),
        "dev" | "development" | "local" => Some("development"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_full_application_configuration_deserializes() {
        let config: OfficialAccountLoginConfig = serde_json::from_value(json!({
            "enabled": true,
            "scope": "userinfo",
            "accountAssociation": {
                "enabled": true,
                "channel": "email",
                "autoLinkVerifiedContact": false,
                "requireContactBinding": true
            },
            "autoRegistrationEnabled": false
        }))
        .expect("valid application login configuration");
        assert!(config.enabled);
        assert_eq!(config.scope, OfficialAccountLoginScope::Userinfo);
        assert_eq!(config.scope.as_snsapi_scope(), "snsapi_userinfo");
        assert_eq!(
            config.account_association.channel,
            OauthAssociationChannel::Email
        );
        assert!(!config.auto_registration_enabled);
    }

    #[test]
    fn absent_association_channel_defaults_to_phone() {
        let config: OfficialAccountLoginConfig = serde_json::from_value(json!({
            "enabled": true,
            "scope": "base",
            "accountAssociation": { "enabled": true }
        }))
        .expect("defaults are valid");
        assert_eq!(config.scope, OfficialAccountLoginScope::Base);
        assert_eq!(
            config.account_association.channel,
            OauthAssociationChannel::Phone
        );
        assert!(config.account_association.auto_link_verified_contact);
    }

    #[test]
    fn invalid_scope_is_rejected_instead_of_silently_defaulted() {
        let result = serde_json::from_value::<OfficialAccountLoginConfig>(json!({
            "enabled": true,
            "scope": "snsapi_login"
        }));
        assert!(result.is_err());
    }

    #[test]
    fn a_disabled_application_config_only_closes_the_official_account_entry() {
        let mut tenant = crate::account_binding_policy::default_account_binding_policy();
        tenant.oauth_login.enabled = true;
        let config = OfficialAccountLoginConfig {
            enabled: false,
            ..OfficialAccountLoginConfig::default()
        };
        let effective = apply_official_account_login_config(tenant, &config);
        assert!(effective.oauth_login.enabled);
        assert!(!effective.oauth_login.wechat_official_account_enabled);
        assert!(crate::account_binding_policy::oauth_login_allowed(
            &effective,
            Some("google")
        ));
        assert!(!crate::account_binding_policy::oauth_login_allowed(
            &effective,
            Some("wechat")
        ));
    }

    #[test]
    fn applying_an_enabled_application_config_can_enable_only_within_the_tenant_gate() {
        let mut tenant = crate::account_binding_policy::default_account_binding_policy();
        tenant.oauth_login.enabled = true;
        let config = OfficialAccountLoginConfig {
            enabled: true,
            scope: OfficialAccountLoginScope::Userinfo,
            account_association: OauthLoginAccountAssociationPolicy {
                enabled: true,
                channel: OauthAssociationChannel::Email,
                auto_link_verified_contact: false,
                require_contact_binding: true,
            },
            auto_registration_enabled: false,
        };
        let effective = apply_official_account_login_config(tenant, &config);
        assert!(effective.oauth_login.enabled);
        assert!(!effective.oauth_login.auto_registration_enabled);
        assert_eq!(
            effective.oauth_login.account_association.channel,
            OauthAssociationChannel::Email
        );
    }
}
