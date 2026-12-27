//! Login/registration required-binding policy enforcement.
//!
//! The account-binding policy can require a verified phone, a verified email,
//! a linked WeChat identity, or another OAuth provider before a login or a
//! self-service registration may receive a session. When a requirement is
//! missing the issuer returns a `LOGIN_BINDING_REQUIRED` challenge carrying a
//! short-lived, single-use continuation ticket instead of a session.
//!
//! The ticket authorizes only the binding step for the authenticated person:
//! phone/email ownership is proven by a verification code, while WeChat/OAuth
//! ownership is proven by the provider authorization exchange. After the
//! binding succeeds the normal session factory runs again, so remaining
//! requirements, account-type policy and organization selection are still
//! decided by the same single authority.

use std::collections::BTreeMap;

use serde_json::{json, Value};
use sqlx::PgPool;

use sdkwork_iam_web_adapter::{
    login_binding_channel_satisfied, oauth_login_allowed, required_login_binding_channels,
    AccountBindingPolicyDocument,
};

use crate::{
    state::{LocalIamUser, LoginAccountScope},
    utils::{current_millis, LOCAL_EPHEMERAL_SCOPE},
};

/// Wire challenge type returned while required bindings are outstanding.
pub(crate) const LOGIN_BINDING_CHALLENGE_TYPE: &str = "LOGIN_BINDING_REQUIRED";
/// Lifetime of the pending binding ticket in milliseconds.
pub(crate) const LOGIN_BINDING_TTL_MILLIS: u128 = 10 * 60 * 1000;

/// The credential-entry phase whose binding policy applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SessionPhase {
    Login,
    Register,
}

impl SessionPhase {
    #[must_use]
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Register => "register",
        }
    }

    #[must_use]
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "login" => Some(Self::Login),
            "register" | "registration" => Some(Self::Register),
            _ => None,
        }
    }
}

/// The pending binding authorization persisted between login and completion.
#[derive(Clone, Debug)]
pub(crate) struct PendingLoginBinding {
    pub(crate) tenant_id: String,
    pub(crate) runtime_app_id: String,
    /// Application anchor whose account-scope policy governs the pending login.
    pub(crate) policy_app_id: String,
    pub(crate) user_id: String,
    pub(crate) device_id: Option<String>,
    pub(crate) requested_scope: Option<LoginAccountScope>,
    pub(crate) phase: SessionPhase,
    pub(crate) qr_session_key: Option<String>,
    pub(crate) expire_time_millis: u128,
    /// Contact target the verification code was issued to, per channel.
    pub(crate) requested_targets: BTreeMap<String, String>,
}

impl PendingLoginBinding {
    pub(crate) fn new(
        tenant_id: &str,
        runtime_app_id: &str,
        user: &LocalIamUser,
        phase: SessionPhase,
        device_id: Option<&str>,
        requested_scope: Option<LoginAccountScope>,
        qr_session_key: Option<String>,
    ) -> Self {
        Self {
            tenant_id: tenant_id.to_owned(),
            runtime_app_id: runtime_app_id.to_owned(),
            policy_app_id: runtime_app_id.to_owned(),
            user_id: user.id.clone(),
            device_id: device_id
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string),
            requested_scope,
            phase,
            qr_session_key,
            expire_time_millis: current_millis() + LOGIN_BINDING_TTL_MILLIS,
            requested_targets: BTreeMap::new(),
        }
    }

    fn to_payload(&self) -> Value {
        json!({
            "tenantId": self.tenant_id,
            "runtimeAppId": self.runtime_app_id,
            "policyAppId": self.policy_app_id,
            "userId": self.user_id,
            "deviceId": self.device_id,
            "requestedScope": scope_to_wire(self.requested_scope),
            "phase": self.phase.as_str(),
            "qrSessionKey": self.qr_session_key,
            "expireTimeMs": self.expire_time_millis as u64,
            "requestedTargets": self.requested_targets,
        })
    }

    fn from_payload(payload: &Value) -> Option<Self> {
        let expire_time_millis = payload.get("expireTimeMs")?.as_u64()? as u128;
        let phase = SessionPhase::parse(payload.get("phase")?.as_str()?)?;
        let requested_scope = payload
            .get("requestedScope")
            .and_then(Value::as_str)
            .and_then(LoginAccountScope::parse);
        let requested_targets = payload
            .get("requestedTargets")
            .and_then(Value::as_object)
            .map(|object| {
                object
                    .iter()
                    .filter_map(|(key, value)| {
                        value.as_str().map(|text| (key.clone(), text.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            tenant_id: payload.get("tenantId")?.as_str()?.to_owned(),
            runtime_app_id: payload.get("runtimeAppId")?.as_str()?.to_owned(),
            policy_app_id: payload
                .get("policyAppId")
                .and_then(Value::as_str)
                .filter(|value| !value.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    payload
                        .get("runtimeAppId")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                }),
            user_id: payload.get("userId")?.as_str()?.to_owned(),
            device_id: payload
                .get("deviceId")
                .and_then(Value::as_str)
                .map(str::to_owned),
            requested_scope,
            phase,
            qr_session_key: payload
                .get("qrSessionKey")
                .and_then(Value::as_str)
                .map(str::to_owned),
            expire_time_millis,
            requested_targets,
        })
    }
}

fn scope_to_wire(scope: Option<LoginAccountScope>) -> Option<&'static str> {
    match scope {
        Some(LoginAccountScope::Personal) => Some("personal"),
        Some(LoginAccountScope::Enterprise) => Some("enterprise"),
        None => None,
    }
}

/// The required-binding evaluation for one person and phase.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LoginBindingEvaluation {
    pub(crate) required_channels: Vec<String>,
    pub(crate) satisfied_channels: Vec<String>,
    pub(crate) missing_channels: Vec<String>,
}

impl LoginBindingEvaluation {
    #[must_use]
    pub(crate) fn is_satisfied(&self) -> bool {
        self.missing_channels.is_empty()
    }
}

/// True when the tenant policy actually permits binding this channel.
///
/// A requirement the person has no way to satisfy must not be enforced: that
/// would lock every user out after an unrelated policy switch changed. Such a
/// requirement is ignored at runtime until the operator repairs the policy.
#[must_use]
pub(crate) fn login_binding_channel_supported(
    policy: &AccountBindingPolicyDocument,
    channel: &str,
) -> bool {
    match channel {
        "phone" => policy.contact_binding.enabled && policy.contact_binding.phone_enabled,
        "email" => policy.contact_binding.enabled && policy.contact_binding.email_enabled,
        "wechat" => policy.oauth_login.enabled && oauth_login_allowed(policy, Some("wechat")),
        other => other.strip_prefix("oauth:").is_some_and(|provider| {
            policy.oauth_login.enabled && oauth_login_allowed(policy, Some(provider))
        }),
    }
}

/// The requirements effective for one phase, excluding channels the policy
/// makes impossible to bind.
#[must_use]
pub(crate) fn enforceable_login_binding_channels(
    policy: &AccountBindingPolicyDocument,
    phase: SessionPhase,
) -> Vec<String> {
    required_login_binding_channels(policy, phase.as_str())
        .into_iter()
        .filter(|channel| login_binding_channel_supported(policy, channel))
        .collect()
}

async fn active_oauth_providers(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
) -> Result<Vec<String>, String> {
    let rows = sqlx::query_scalar::<_, String>(
        "SELECT DISTINCT provider_code FROM iam_oauth_account_link \
         WHERE tenant_id = $1 AND user_id = $2 \
           AND status = 'active' AND unlinked_at IS NULL",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load active OAuth links failed: {error}"))?;
    Ok(rows)
}

/// Evaluates the effective required bindings for one user.
pub(crate) async fn evaluate_login_binding(
    pg: &PgPool,
    policy: &AccountBindingPolicyDocument,
    user: &LocalIamUser,
    phase: SessionPhase,
) -> Result<LoginBindingEvaluation, String> {
    let required = enforceable_login_binding_channels(policy, phase);
    if required.is_empty() {
        return Ok(LoginBindingEvaluation::default());
    }
    let providers = active_oauth_providers(pg, &user.tenant_id, &user.id).await?;
    let phone_verified = user
        .phone
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
        && user.phone_verified;
    let email_verified = user
        .email
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
        && user.email_verified;
    let mut satisfied = Vec::new();
    let mut missing = Vec::new();
    for channel in &required {
        if login_binding_channel_satisfied(channel, phone_verified, email_verified, &providers) {
            satisfied.push(channel.clone());
        } else {
            missing.push(channel.clone());
        }
    }
    Ok(LoginBindingEvaluation {
        required_channels: required,
        satisfied_channels: satisfied,
        missing_channels: missing,
    })
}

/// Issues a fresh pending binding ticket.
pub(crate) async fn issue_ticket(
    pg: &PgPool,
    binding: &PendingLoginBinding,
) -> Result<String, String> {
    let token = crate::tokens::generate_opaque_token("login-binding");
    crate::ephemeral::upsert_login_binding(
        pg,
        LOCAL_EPHEMERAL_SCOPE,
        &token,
        binding.expire_time_millis,
        &binding.to_payload(),
    )
    .await?;
    Ok(token)
}

/// Persists a changed pending ticket under its existing token.
pub(crate) async fn persist_ticket(
    pg: &PgPool,
    token: &str,
    binding: &PendingLoginBinding,
) -> Result<(), String> {
    crate::ephemeral::upsert_login_binding(
        pg,
        LOCAL_EPHEMERAL_SCOPE,
        token,
        binding.expire_time_millis,
        &binding.to_payload(),
    )
    .await
}

/// Reads the pending ticket without consuming it.
pub(crate) async fn load_ticket(
    pg: &PgPool,
    token: &str,
) -> Result<Option<PendingLoginBinding>, String> {
    let Some(payload) =
        crate::ephemeral::get_login_binding(pg, LOCAL_EPHEMERAL_SCOPE, token).await?
    else {
        return Ok(None);
    };
    Ok(PendingLoginBinding::from_payload(&payload))
}

/// Atomically consumes the pending ticket.
pub(crate) async fn take_ticket(
    pg: &PgPool,
    token: &str,
) -> Result<Option<PendingLoginBinding>, String> {
    let Some(payload) =
        crate::ephemeral::take_login_binding(pg, LOCAL_EPHEMERAL_SCOPE, token).await?
    else {
        return Ok(None);
    };
    Ok(PendingLoginBinding::from_payload(&payload))
}

/// Returns the ticket to storage after a rejected completion attempt.
pub(crate) async fn release_ticket(
    pg: &PgPool,
    token: &str,
    binding: &PendingLoginBinding,
) -> Result<(), String> {
    if binding.expire_time_millis < current_millis() {
        return Ok(());
    }
    persist_ticket(pg, token, binding).await
}

/// Builds the wire challenge body. It deliberately carries no session tokens.
#[must_use]
pub(crate) fn challenge_json(
    token: &str,
    binding: &PendingLoginBinding,
    evaluation: &LoginBindingEvaluation,
) -> Value {
    json!({
        "accessToken": Value::Null,
        "authToken": Value::Null,
        "refreshToken": Value::Null,
        "challengeType": LOGIN_BINDING_CHALLENGE_TYPE,
        "continuationToken": token,
        "expiresAt": binding.expire_time_millis as u64,
        "binding": {
            "phase": binding.phase.as_str(),
            "requiredChannels": evaluation.required_channels,
            "boundChannels": evaluation.satisfied_channels,
            "missingChannels": evaluation.missing_channels,
        },
    })
}

/// Evaluates the phase and issues a challenge when a binding is missing.
///
/// Returns `Ok(None)` when the person may proceed to session issuance.
pub(crate) async fn challenge_if_required(
    pg: &PgPool,
    policy: &AccountBindingPolicyDocument,
    user: &LocalIamUser,
    phase: SessionPhase,
    runtime_app_id: &str,
    policy_app_id: &str,
    device_id: Option<&str>,
    requested_scope: Option<LoginAccountScope>,
    qr_session_key: Option<String>,
) -> Result<Option<Value>, String> {
    let evaluation = evaluate_login_binding(pg, policy, user, phase).await?;
    if evaluation.is_satisfied() {
        return Ok(None);
    }
    let mut binding = PendingLoginBinding::new(
        &user.tenant_id,
        runtime_app_id,
        user,
        phase,
        device_id,
        requested_scope,
        qr_session_key,
    );
    binding.policy_app_id = policy_app_id.to_owned();
    let token = issue_ticket(pg, &binding).await?;
    Ok(Some(challenge_json(&token, &binding, &evaluation)))
}

/// The provider that completes a binding channel, when it is an OAuth channel.
#[cfg(test)]
#[must_use]
pub(crate) fn oauth_provider_for_channel(channel: &str) -> Option<String> {
    match channel {
        "wechat" => Some("wechat".to_owned()),
        other => other
            .strip_prefix("oauth:")
            .map(|provider| provider.to_owned()),
    }
}

/// Binding channels that a successful authorization with `provider` can satisfy.
#[must_use]
pub(crate) fn binding_channels_for_oauth_provider(provider: &str) -> Vec<String> {
    let normalized = sdkwork_iam_web_adapter::normalize_oauth_provider_code(provider)
        .unwrap_or_else(|| provider.trim().to_ascii_lowercase());
    let mut channels = vec![format!("oauth:{normalized}")];
    if matches!(
        normalized.as_str(),
        "wechat" | "wechat_mini_program" | "wechat_open"
    ) {
        channels.push("wechat".to_owned());
    }
    channels
}

#[cfg(test)]
mod tests {
    use super::*;
    use sdkwork_iam_web_adapter::{
        ContactBindingPolicy, LoginBindingPolicy, LoginBindingRule, OauthLoginPolicy,
    };

    fn policy_with_rules(rules: Vec<LoginBindingRule>) -> AccountBindingPolicyDocument {
        let mut policy = sdkwork_iam_web_adapter::default_account_binding_policy();
        policy.login_binding = LoginBindingPolicy { rules };
        policy
    }

    #[test]
    fn phase_round_trips_through_wire_tokens() {
        assert_eq!(SessionPhase::parse("LOGIN"), Some(SessionPhase::Login));
        assert_eq!(
            SessionPhase::parse(" registration "),
            Some(SessionPhase::Register)
        );
        assert_eq!(SessionPhase::parse("future"), None);
    }

    #[test]
    fn pending_ticket_round_trips_its_payload() {
        let user = LocalIamUser {
            display_name: "Test".to_owned(),
            email: None,
            email_verified: false,
            id: "user-1".to_owned(),
            last_login_at: None,
            password_changed_at: None,
            phone: None,
            phone_verified: false,
            tenant_id: "tenant-1".to_owned(),
            username: "tester".to_owned(),
        };
        let mut binding = PendingLoginBinding::new(
            "tenant-1",
            "app-1",
            &user,
            SessionPhase::Register,
            Some("device-1"),
            Some(LoginAccountScope::Enterprise),
            Some("qr-key".to_owned()),
        );
        binding
            .requested_targets
            .insert("phone".to_owned(), "13800138000".to_owned());
        let decoded = PendingLoginBinding::from_payload(&binding.to_payload()).expect("decode");
        assert_eq!(decoded.tenant_id, "tenant-1");
        assert_eq!(decoded.user_id, "user-1");
        assert_eq!(decoded.phase, SessionPhase::Register);
        assert_eq!(decoded.requested_scope, Some(LoginAccountScope::Enterprise));
        assert_eq!(decoded.qr_session_key.as_deref(), Some("qr-key"));
        assert_eq!(
            decoded.requested_targets.get("phone").map(String::as_str),
            Some("13800138000")
        );
    }

    #[test]
    fn challenge_carries_no_session_and_lists_every_channel_group() {
        let user = LocalIamUser {
            display_name: "Test".to_owned(),
            email: None,
            email_verified: false,
            id: "user-1".to_owned(),
            last_login_at: None,
            password_changed_at: None,
            phone: None,
            phone_verified: false,
            tenant_id: "tenant-1".to_owned(),
            username: "tester".to_owned(),
        };
        let binding = PendingLoginBinding::new(
            "tenant-1",
            "app-1",
            &user,
            SessionPhase::Login,
            None,
            None,
            None,
        );
        let evaluation = LoginBindingEvaluation {
            required_channels: vec!["phone".to_owned(), "wechat".to_owned()],
            satisfied_channels: vec!["wechat".to_owned()],
            missing_channels: vec!["phone".to_owned()],
        };
        let value = challenge_json("ticket-1", &binding, &evaluation);
        assert_eq!(value["challengeType"], json!(LOGIN_BINDING_CHALLENGE_TYPE));
        assert!(value["accessToken"].is_null());
        assert_eq!(value["binding"]["phase"], json!("login"));
        assert_eq!(value["binding"]["missingChannels"], json!(["phone"]));
        assert_eq!(value["binding"]["missingChannels"][0], json!("phone"));
        assert_eq!(value["binding"]["boundChannels"], json!(["wechat"]));
    }

    #[test]
    fn requirements_are_only_enforced_when_the_channel_can_be_bound() {
        let mut policy = policy_with_rules(vec![
            LoginBindingRule {
                phase: "login".to_owned(),
                channel: "phone".to_owned(),
            },
            LoginBindingRule {
                phase: "login".to_owned(),
                channel: "wechat".to_owned(),
            },
        ]);
        // OAuth login is disabled by default, so the WeChat requirement cannot
        // be satisfied and must not be enforced (fail-open, not lockout).
        assert_eq!(
            enforceable_login_binding_channels(&policy, SessionPhase::Login),
            vec!["phone".to_owned()]
        );
        policy.oauth_login = OauthLoginPolicy {
            enabled: true,
            ..OauthLoginPolicy::default()
        };
        assert_eq!(
            enforceable_login_binding_channels(&policy, SessionPhase::Login),
            vec!["phone".to_owned(), "wechat".to_owned()]
        );
        policy.contact_binding = ContactBindingPolicy {
            enabled: true,
            phone_enabled: false,
            ..ContactBindingPolicy::default()
        };
        assert_eq!(
            enforceable_login_binding_channels(&policy, SessionPhase::Login),
            vec!["wechat".to_owned()]
        );
    }

    #[test]
    fn oauth_channel_maps_to_its_provider() {
        assert_eq!(
            oauth_provider_for_channel("wechat").as_deref(),
            Some("wechat")
        );
        assert_eq!(
            oauth_provider_for_channel("oauth:google").as_deref(),
            Some("google")
        );
        assert_eq!(oauth_provider_for_channel("phone"), None);
    }

    #[test]
    fn oauth_provider_channels_cover_wechat_aliases() {
        assert_eq!(
            binding_channels_for_oauth_provider("wechat"),
            vec!["oauth:wechat".to_owned(), "wechat".to_owned()]
        );
        assert!(binding_channels_for_oauth_provider("WeChat-Mini-Program")
            .iter()
            .any(|channel| channel == "wechat"));
        assert_eq!(
            binding_channels_for_oauth_provider("google"),
            vec!["oauth:google".to_owned()]
        );
    }

    #[test]
    fn register_phase_only_uses_register_rules() {
        let policy = policy_with_rules(vec![
            LoginBindingRule {
                phase: "login".to_owned(),
                channel: "phone".to_owned(),
            },
            LoginBindingRule {
                phase: "register".to_owned(),
                channel: "email".to_owned(),
            },
        ]);
        assert_eq!(
            enforceable_login_binding_channels(&policy, SessionPhase::Register),
            vec!["email".to_owned()]
        );
        assert_eq!(
            enforceable_login_binding_channels(&policy, SessionPhase::Login),
            vec!["phone".to_owned()]
        );
    }
}
