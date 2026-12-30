//! OAuth phone binding: the ownership-proof step that completes a
//! multi-surface account association.
//!
//! A person who registered on the PC owns one IAM account keyed by a verified
//! phone. When they later sign in from a WeChat mini program, an official
//! account, or any other OAuth provider, one of three things is true:
//!
//! 1. the external identity is already linked, and the OAuth flow issues a
//!    session directly (handled by `oauth_login`);
//! 2. the provider asserted a verified phone that already belongs to the
//!    account, and the tenant allows silent association (`oauth_login`);
//! 3. the identity cannot be linked without proof of phone ownership.
//!
//! Case 3 is this module. A short-lived ticket is issued instead of a session;
//! the client collects a phone number plus an SMS code, and only then is the
//! external identity attached to whichever account owns that phone (or a new
//! account created when none exists and registration is allowed). The ticket is
//! consumed exactly once, so a replayed completion cannot mint a second
//! session or a second link.

use serde_json::{json, Value};
use sqlx::PgPool;

use crate::{
    contacts::{normalize_contact_target, ContactBindingKind},
    oauth_login::{
        create_oauth_user, find_user_id_by_phone, link_oauth_identity, upsert_oauth_account_link,
    },
    state::{LocalIamConfig, LocalIamUser},
    utils::{current_millis, fixed_verification_code_allowed},
};

use sdkwork_iam_web_adapter::{
    issue_messaging_verification_challenge, messaging_verification_usable,
    verify_and_consume_messaging_challenge, AccountBindingPolicyDocument,
    LocalOAuthProviderProfile, MessagingVerificationIssueRequest, MessagingVerificationRequest,
    OauthAssociationChannel,
};

/// Wire challenge type returned while a phone-binding step is outstanding.
pub(crate) const OAUTH_PHONE_BINDING_CHALLENGE_TYPE: &str = "OAUTH_PHONE_BINDING_REQUIRED";
/// Wire challenge type returned while an email-binding step is outstanding.
pub(crate) const OAUTH_EMAIL_BINDING_CHALLENGE_TYPE: &str = "OAUTH_EMAIL_BINDING_REQUIRED";

/// The persisted pending association.
#[derive(Clone)]
pub(crate) struct PendingOAuthPhoneBinding {
    pub tenant_id: String,
    pub runtime_app_id: String,
    /// Client device identity captured when the challenge was raised, so the
    /// session issued after the ownership proof still replaces the previous
    /// session of that device instead of leaving a stale one behind.
    pub device_id: Option<String>,
    pub provider: String,
    pub integration_id: String,
    pub profile: LocalOAuthProviderProfile,
    /// `missing_phone` or `existing_account`; echoed to the client so the
    /// binding screen can explain why the extra step appeared.
    pub reason: String,
    /// Channel whose ownership must be proven.
    pub channel: OauthAssociationChannel,
    pub masked_phone: Option<String>,
    pub masked_email: Option<String>,
    pub expire_time_millis: u128,
    /// Development-only verification code staged by the code-request call.
    pub dev_code: Option<String>,
    /// Phone the code-request call sent the code to. Completion must bind the
    /// same number, so a code minted for one number cannot claim another.
    pub requested_phone: Option<String>,
    /// Email the code-request call sent the code to.
    pub requested_email: Option<String>,
    /// QR login session this association completes, when the challenge was
    /// raised by a scanned official-account follow login.
    pub qr_session_key: Option<String>,
    /// Application anchor whose account-scope policy governs the pending QR
    /// login, when it differs from the runtime app of the request.
    pub policy_app_id: Option<String>,
}

impl PendingOAuthPhoneBinding {
    pub(crate) fn new(
        tenant_id: &str,
        runtime_app_id: &str,
        profile: &LocalOAuthProviderProfile,
        integration_id: &str,
        reason: &str,
        channel: OauthAssociationChannel,
        masked_phone: Option<String>,
        masked_email: Option<String>,
        ttl_millis: u128,
        device_id: Option<&str>,
    ) -> Self {
        Self {
            tenant_id: tenant_id.to_owned(),
            runtime_app_id: runtime_app_id.to_owned(),
            device_id: device_id
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string),
            provider: profile.provider.clone(),
            integration_id: integration_id.to_owned(),
            profile: profile.clone(),
            reason: reason.to_owned(),
            channel,
            masked_phone,
            masked_email,
            expire_time_millis: current_millis() + ttl_millis,
            dev_code: None,
            requested_phone: None,
            requested_email: None,
            qr_session_key: None,
            policy_app_id: None,
        }
    }

    /// Binds this pending association to the QR login session whose polling
    /// side is waiting for the scan to complete.
    pub(crate) fn with_qr_session(
        mut self,
        qr_session_key: &str,
        policy_app_id: Option<&str>,
    ) -> Self {
        self.qr_session_key = Some(qr_session_key.to_owned());
        self.policy_app_id = policy_app_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        self
    }

    fn to_payload(&self) -> Value {
        json!({
            "channel": self.channel.as_str(),
            "expireTimeMs": self.expire_time_millis as u64,
            "integrationId": self.integration_id,
            "maskedEmail": self.masked_email,
            "maskedPhone": self.masked_phone,
            "profile": self.profile,
            "provider": self.provider,
            "reason": self.reason,
            "requestedEmail": self.requested_email,
            "requestedPhone": self.requested_phone,
            "runtimeAppId": self.runtime_app_id,
            "tenantId": self.tenant_id,
            "deviceId": self.device_id,
            "devCode": self.dev_code,
            "qrSessionKey": self.qr_session_key,
            "policyAppId": self.policy_app_id,
        })
    }

    fn from_payload(payload: &Value) -> Option<Self> {
        let expire_time_millis = payload.get("expireTimeMs").and_then(Value::as_u64)? as u128;
        let profile: LocalOAuthProviderProfile =
            serde_json::from_value(payload.get("profile")?.clone()).ok()?;
        Some(Self {
            tenant_id: payload.get("tenantId")?.as_str()?.to_string(),
            runtime_app_id: payload.get("runtimeAppId")?.as_str()?.to_string(),
            device_id: payload
                .get("deviceId")
                .and_then(Value::as_str)
                .map(str::to_string),
            provider: payload
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or(&profile.provider)
                .to_string(),
            integration_id: payload.get("integrationId")?.as_str()?.to_string(),
            profile,
            reason: payload
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("missing_phone")
                .to_string(),
            channel: payload
                .get("channel")
                .and_then(Value::as_str)
                .and_then(|value| match value {
                    "email" => Some(OauthAssociationChannel::Email),
                    "phone" => Some(OauthAssociationChannel::Phone),
                    _ => None,
                })
                .unwrap_or(OauthAssociationChannel::Phone),
            masked_phone: payload
                .get("maskedPhone")
                .and_then(Value::as_str)
                .map(str::to_string),
            masked_email: payload
                .get("maskedEmail")
                .and_then(Value::as_str)
                .map(str::to_string),
            expire_time_millis,
            dev_code: payload
                .get("devCode")
                .and_then(Value::as_str)
                .map(str::to_string),
            requested_phone: payload
                .get("requestedPhone")
                .and_then(Value::as_str)
                .map(str::to_string),
            requested_email: payload
                .get("requestedEmail")
                .and_then(Value::as_str)
                .map(str::to_string),
            qr_session_key: payload
                .get("qrSessionKey")
                .and_then(Value::as_str)
                .map(str::to_string),
            policy_app_id: payload
                .get("policyAppId")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }
}

/// Semantic failure kinds; the HTTP layer maps them onto problem details.
#[derive(Debug)]
pub(crate) enum OAuthPhoneBindingError {
    /// The ticket is unknown, expired, or already consumed.
    TicketInvalid,
    /// The submitted phone number is not a usable phone.
    PhoneInvalid(String),
    /// The submitted email address is not a usable email.
    EmailInvalid(String),
    /// The submitted verification code is wrong, expired, or replayed.
    CodeInvalid,
    /// No verification-code store is configured on this deployment.
    VerificationUnavailable,
    /// The tenant's policy forbids creating an account for this identity.
    RegistrationDisabled,
    /// The proven phone belongs to an account that cannot sign in.
    AccountUnavailable,
    /// Infrastructure failure while reading or writing the ticket.
    Storage(String),
    /// The link could not be created.
    Resolution(String),
}

/// Issues a fresh ticket for a pending association.
pub(crate) async fn issue_ticket(
    pg: &PgPool,
    binding: &PendingOAuthPhoneBinding,
) -> Result<String, OAuthPhoneBindingError> {
    let token = crate::tokens::generate_opaque_token("oauth-phone-binding");
    crate::ephemeral::upsert_oauth_phone_binding(
        pg,
        LOCAL_BINDING_SCOPE,
        &token,
        binding.expire_time_millis,
        &binding.to_payload(),
    )
    .await
    .map_err(OAuthPhoneBindingError::Storage)?;
    Ok(token)
}

/// Returns the challenge body emitted instead of a session.
pub(crate) fn challenge_json(token: &str, binding: &PendingOAuthPhoneBinding) -> Value {
    let challenge_type = match binding.channel {
        OauthAssociationChannel::Phone => OAUTH_PHONE_BINDING_CHALLENGE_TYPE,
        OauthAssociationChannel::Email => OAUTH_EMAIL_BINDING_CHALLENGE_TYPE,
    };
    json!({
        "accessToken": Value::Null,
        "authToken": Value::Null,
        "refreshToken": Value::Null,
        "challengeType": challenge_type,
        "channel": binding.channel.as_str(),
        "continuationToken": token,
        "expiresAt": binding.expire_time_millis as u64,
        "contactAssociation": {
            "reason": binding.reason,
            "channel": binding.channel.as_str(),
            "maskedPhone": binding.masked_phone,
            "maskedEmail": binding.masked_email,
            "provider": binding.provider,
            "verificationCodeScene": binding.channel.verification_scene(),
        },
        // Compatibility for clients built before the channel-general field.
        "phoneAssociation": {
            "reason": binding.reason,
            "maskedPhone": binding.masked_phone,
            "provider": binding.provider,
            "verificationCodeScene": binding.channel.verification_scene(),
        }
    })
}

/// Requests the ownership-proof code for the contact the client wants to bind.
///
/// `target` is a phone number or an email address, interpreted according to
/// `channel`. Returns the development code when the deployment runs the local
/// fixed-code mode, mirroring `auth/verification_code_requests`.
pub(crate) async fn request_code(
    pg: &PgPool,
    config: &LocalIamConfig,
    expected_tenant_id: &str,
    token: &str,
    target: &str,
    channel: OauthAssociationChannel,
) -> Result<Option<String>, OAuthPhoneBindingError> {
    let normalized =
        normalize_contact_target(contact_kind(channel), target).map_err(|error| match channel {
            OauthAssociationChannel::Phone => OAuthPhoneBindingError::PhoneInvalid(error),
            OauthAssociationChannel::Email => OAuthPhoneBindingError::EmailInvalid(error),
        })?;
    let Some(mut binding) = load_ticket(pg, token).await? else {
        return Err(OAuthPhoneBindingError::TicketInvalid);
    };
    if !ticket_belongs_to_tenant(&binding, expected_tenant_id) {
        return Err(OAuthPhoneBindingError::TicketInvalid);
    }
    if binding.channel != channel {
        return Err(OAuthPhoneBindingError::TicketInvalid);
    }

    let fixed_allowed = fixed_verification_code_allowed(config);
    let use_messaging =
        messaging_verification_usable(pg, expected_tenant_id, "0", fixed_allowed).await;
    if !use_messaging && !fixed_allowed {
        return Err(OAuthPhoneBindingError::VerificationUnavailable);
    }

    let mut dev_code = None;
    if use_messaging && !fixed_allowed {
        // Production issuance is record-first: the send record and pending
        // challenge land before provider dispatch, and completion consumes
        // the same challenge. No dev code is staged on the ticket.
        let code = generate_verification_code();
        issue_messaging_verification_challenge(
            pg,
            &MessagingVerificationIssueRequest {
                tenant_id: expected_tenant_id,
                organization_id: "0",
                scene_code: channel.verification_scene(),
                channel: match channel {
                    OauthAssociationChannel::Phone => "sms",
                    OauthAssociationChannel::Email => "email",
                },
                target: &normalized,
                code: &code,
            },
        )
        .await
        .map_err(OAuthPhoneBindingError::Storage)?;
        binding.dev_code = None;
    } else if fixed_allowed {
        let code = config
            .dev_fixed_verify_code
            .clone()
            .unwrap_or_else(generate_verification_code);
        binding.dev_code = Some(code.clone());
        dev_code = Some(code);
    }

    // Record the target on the ticket so the completion call cannot be steered
    // onto a different number/address than the one the code was sent to.
    match channel {
        OauthAssociationChannel::Phone => {
            binding.requested_phone = Some(normalized);
            binding.requested_email = None;
        }
        OauthAssociationChannel::Email => {
            binding.requested_email = Some(normalized);
            binding.requested_phone = None;
        }
    }
    crate::ephemeral::upsert_oauth_phone_binding(
        pg,
        LOCAL_BINDING_SCOPE,
        token,
        binding.expire_time_millis,
        &binding.to_payload(),
    )
    .await
    .map_err(OAuthPhoneBindingError::Storage)?;

    Ok(dev_code)
}

fn contact_kind(channel: OauthAssociationChannel) -> ContactBindingKind {
    match channel {
        OauthAssociationChannel::Phone => ContactBindingKind::Phone,
        OauthAssociationChannel::Email => ContactBindingKind::Email,
    }
}

/// A completed phone-binding association.
pub(crate) struct CompletedOAuthPhoneBinding {
    pub user: LocalIamUser,
    pub tenant_id: String,
    pub runtime_app_id: String,
    pub provider: String,
    pub device_id: Option<String>,
    pub qr_session_key: Option<String>,
    pub policy_app_id: Option<String>,
}

/// Completes the association after the ownership proof succeeded.
pub(crate) async fn complete(
    pg: &PgPool,
    config: &LocalIamConfig,
    policy: &AccountBindingPolicyDocument,
    expected_tenant_id: &str,
    token: &str,
    target: &str,
    channel: OauthAssociationChannel,
    code: &str,
) -> Result<CompletedOAuthPhoneBinding, OAuthPhoneBindingError> {
    let normalized =
        normalize_contact_target(contact_kind(channel), target).map_err(|error| match channel {
            OauthAssociationChannel::Phone => OAuthPhoneBindingError::PhoneInvalid(error),
            OauthAssociationChannel::Email => OAuthPhoneBindingError::EmailInvalid(error),
        })?;
    let code = code.trim();
    if code.is_empty() {
        return Err(OAuthPhoneBindingError::CodeInvalid);
    }

    // The ticket is consumed before verification so a burst of concurrent
    // completion attempts cannot each verify and each create a link.
    let Some(binding) = take_ticket(pg, token).await? else {
        return Err(OAuthPhoneBindingError::TicketInvalid);
    };
    if !ticket_belongs_to_tenant(&binding, expected_tenant_id) {
        return Err(OAuthPhoneBindingError::TicketInvalid);
    }
    if binding.channel != channel {
        return Err(OAuthPhoneBindingError::TicketInvalid);
    }

    verify_binding_code(pg, config, &binding, &normalized, channel, code).await?;

    // A code minted for one contact must not be replayed to claim another.
    let requested = match channel {
        OauthAssociationChannel::Phone => binding.requested_phone.as_deref(),
        OauthAssociationChannel::Email => binding.requested_email.as_deref(),
    };
    if let Some(requested) = requested {
        if requested != normalized {
            return Err(OAuthPhoneBindingError::CodeInvalid);
        }
    }

    let scope = CompletedScope {
        tenant_id: binding.tenant_id.clone(),
        runtime_app_id: binding.runtime_app_id.clone(),
        provider: binding.provider.clone(),
        device_id: binding.device_id.clone(),
        qr_session_key: binding.qr_session_key.clone(),
        policy_app_id: binding.policy_app_id.clone(),
    };

    if let Some(user_id) = crate::oauth_login::find_user_id_by_oauth_subject(
        pg,
        &binding.tenant_id,
        &binding.integration_id,
        &binding.profile,
    )
    .await
    .map_err(OAuthPhoneBindingError::Resolution)?
    {
        if let Some(user) = crate::contacts::load_user_by_id(pg, &binding.tenant_id, &user_id)
            .await
            .map_err(OAuthPhoneBindingError::Resolution)?
        {
            crate::oauth_login::upsert_oauth_account_link(
                pg,
                &user,
                &binding.profile,
                &binding.integration_id,
                match channel {
                    OauthAssociationChannel::Phone => "phone_binding",
                    OauthAssociationChannel::Email => "email_binding",
                },
            )
            .await
            .map_err(OAuthPhoneBindingError::Resolution)?;
            return Ok(scope.finish(user));
        }
    }

    let mut proven_profile = binding.profile.clone();
    let (owner_status, existing_user_id, link_source) = match channel {
        OauthAssociationChannel::Phone => {
            proven_profile.phone = Some(normalized.clone());
            proven_profile.phone_verified = true;
            (
                crate::oauth_login::phone_owner_status(pg, &binding.tenant_id, &normalized)
                    .await
                    .map_err(OAuthPhoneBindingError::Resolution)?,
                find_user_id_by_phone(pg, &binding.tenant_id, &normalized)
                    .await
                    .map_err(OAuthPhoneBindingError::Resolution)?,
                "phone_association",
            )
        }
        OauthAssociationChannel::Email => {
            proven_profile.email = Some(normalized.clone());
            (
                crate::oauth_login::email_owner_status(pg, &binding.tenant_id, &normalized)
                    .await
                    .map_err(OAuthPhoneBindingError::Resolution)?,
                crate::oauth_login::find_user_id_by_email(pg, &binding.tenant_id, &normalized)
                    .await
                    .map_err(OAuthPhoneBindingError::Resolution)?,
                "email_association",
            )
        }
    };

    // A contact owned by a disabled or suspended account must not be reused: the
    // unique index would fight the insert, and creating a second account would
    // resurrect an identity the operator took out of service.
    if let Some(status) = owner_status {
        if status != "active" {
            return Err(OAuthPhoneBindingError::AccountUnavailable);
        }
    }

    if let Some(user_id) = existing_user_id {
        let user = crate::contacts::load_user_by_id(pg, &binding.tenant_id, &user_id)
            .await
            .map_err(OAuthPhoneBindingError::Resolution)?
            .ok_or_else(|| {
                OAuthPhoneBindingError::Resolution(
                    "contact association target account is unavailable".to_string(),
                )
            })?;
        match channel {
            OauthAssociationChannel::Phone => {
                crate::contacts::mark_phone_verified(pg, &binding.tenant_id, &user.id, &normalized)
                    .await
                    .map_err(OAuthPhoneBindingError::Resolution)?;
            }
            OauthAssociationChannel::Email => {
                crate::contacts::mark_email_verified(pg, &binding.tenant_id, &user.id, &normalized)
                    .await
                    .map_err(OAuthPhoneBindingError::Resolution)?;
            }
        }
        link_oauth_identity(pg, &user, &proven_profile)
            .await
            .map_err(OAuthPhoneBindingError::Resolution)?;
        upsert_oauth_account_link(
            pg,
            &user,
            &proven_profile,
            &binding.integration_id,
            link_source,
        )
        .await
        .map_err(OAuthPhoneBindingError::Resolution)?;
        return Ok(scope.finish(user));
    }

    if !policy.oauth_login.auto_registration_enabled {
        return Err(OAuthPhoneBindingError::RegistrationDisabled);
    }

    let user = create_oauth_user(
        pg,
        &binding.tenant_id,
        &binding.integration_id,
        &proven_profile,
    )
    .await
    .map_err(OAuthPhoneBindingError::Resolution)?;
    link_oauth_identity(pg, &user, &proven_profile)
        .await
        .map_err(OAuthPhoneBindingError::Resolution)?;
    upsert_oauth_account_link(
        pg,
        &user,
        &proven_profile,
        &binding.integration_id,
        link_source,
    )
    .await
    .map_err(OAuthPhoneBindingError::Resolution)?;
    Ok(scope.finish(user))
}

struct CompletedScope {
    tenant_id: String,
    runtime_app_id: String,
    provider: String,
    device_id: Option<String>,
    qr_session_key: Option<String>,
    policy_app_id: Option<String>,
}

impl CompletedScope {
    fn finish(self, user: LocalIamUser) -> CompletedOAuthPhoneBinding {
        CompletedOAuthPhoneBinding {
            user,
            tenant_id: self.tenant_id,
            runtime_app_id: self.runtime_app_id,
            provider: self.provider,
            device_id: self.device_id,
            qr_session_key: self.qr_session_key,
            policy_app_id: self.policy_app_id,
        }
    }
}

async fn verify_binding_code(
    pg: &PgPool,
    config: &LocalIamConfig,
    binding: &PendingOAuthPhoneBinding,
    target: &str,
    channel: OauthAssociationChannel,
    code: &str,
) -> Result<(), OAuthPhoneBindingError> {
    if messaging_verification_usable(
        pg,
        &binding.tenant_id,
        "0",
        fixed_verification_code_allowed(config),
    )
    .await
    {
        return verify_and_consume_messaging_challenge(
            pg,
            &MessagingVerificationRequest {
                tenant_id: &binding.tenant_id,
                organization_id: "0",
                scene_code: channel.verification_scene(),
                channel: match channel {
                    OauthAssociationChannel::Phone => "sms",
                    OauthAssociationChannel::Email => "email",
                },
                target,
                code,
            },
        )
        .await
        .map_err(|error| {
            if error.contains("verification code") {
                OAuthPhoneBindingError::CodeInvalid
            } else {
                OAuthPhoneBindingError::Storage(error)
            }
        });
    }

    if fixed_verification_code_allowed(config) {
        let Some(expected) = config.dev_fixed_verify_code.as_deref() else {
            return Err(OAuthPhoneBindingError::VerificationUnavailable);
        };
        if code != expected {
            return Err(OAuthPhoneBindingError::CodeInvalid);
        }
        // The staged dev code is also compared, so a code requested for a
        // different pending ticket cannot be replayed here.
        if let Some(staged) = binding.dev_code.as_deref() {
            if !staged.is_empty() && !constant_time_eq(staged, code) {
                return Err(OAuthPhoneBindingError::CodeInvalid);
            }
        }
        return Ok(());
    }

    Err(OAuthPhoneBindingError::VerificationUnavailable)
}

async fn load_ticket(
    pg: &PgPool,
    token: &str,
) -> Result<Option<PendingOAuthPhoneBinding>, OAuthPhoneBindingError> {
    let Some(payload) = crate::ephemeral::get_oauth_phone_binding(pg, LOCAL_BINDING_SCOPE, token)
        .await
        .map_err(OAuthPhoneBindingError::Storage)?
    else {
        return Ok(None);
    };
    Ok(PendingOAuthPhoneBinding::from_payload(&payload))
}

async fn take_ticket(
    pg: &PgPool,
    token: &str,
) -> Result<Option<PendingOAuthPhoneBinding>, OAuthPhoneBindingError> {
    let Some(payload) = crate::ephemeral::take_oauth_phone_binding(pg, LOCAL_BINDING_SCOPE, token)
        .await
        .map_err(OAuthPhoneBindingError::Storage)?
    else {
        return Ok(None);
    };
    Ok(PendingOAuthPhoneBinding::from_payload(&payload))
}

/// Pending-binding tickets live in the shared pre-session ephemeral namespace,
/// like the OAuth authorization `state`: the caller has no session yet, so no
/// per-tenant artifact scope exists. The token is a 32-byte opaque value, the
/// payload carries the authoritative `tenantId`, and every redemption is
/// checked against the tenant presenting it.
const LOCAL_BINDING_SCOPE: &str = crate::utils::LOCAL_EPHEMERAL_SCOPE;

/// The ticket must belong to the tenant presenting it: the shared ephemeral
/// namespace makes the token globally addressable, and a token minted for one
/// tenant must never be redeemable in another.
fn ticket_belongs_to_tenant(binding: &PendingOAuthPhoneBinding, expected_tenant_id: &str) -> bool {
    let expected = expected_tenant_id.trim();
    // A ticket is always minted with a resolved tenant; tolerate a blank
    // caller scope only when the ticket also carries none.
    binding.tenant_id.trim() == expected
}

fn generate_verification_code() -> String {
    crate::utils::generate_verification_code()
}

fn constant_time_eq(expected: &str, actual: &str) -> bool {
    let expected = expected.as_bytes();
    let actual = actual.as_bytes();
    if expected.len() != actual.len() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in expected.iter().zip(actual.iter()) {
        diff |= left ^ right;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> LocalOAuthProviderProfile {
        LocalOAuthProviderProfile {
            provider: "wechat_mini_program".to_string(),
            subject: "openid-1".to_string(),
            open_id: Some("openid-1".to_string()),
            union_id: None,
            union_scope_id: None,
            email: None,
            phone: None,
            phone_verified: false,
            name: None,
            avatar: None,
        }
    }

    #[test]
    fn pending_binding_round_trips_through_its_payload() {
        let binding = PendingOAuthPhoneBinding::new(
            "1001",
            "app-1",
            &profile(),
            "integration-1",
            "missing_phone",
            OauthAssociationChannel::Phone,
            None,
            None,
            60_000,
            Some("web.pc-1"),
        )
        .with_qr_session("sdkwork-qr-session-1", Some("policy-app-1"));
        let decoded = PendingOAuthPhoneBinding::from_payload(&binding.to_payload())
            .expect("payload round trip");
        assert_eq!(decoded.tenant_id, "1001");
        assert_eq!(decoded.runtime_app_id, "app-1");
        assert_eq!(decoded.provider, "wechat_mini_program");
        assert_eq!(decoded.integration_id, "integration-1");
        assert_eq!(decoded.reason, "missing_phone");
        assert!(decoded.masked_phone.is_none());
        assert_eq!(decoded.profile.subject, "openid-1");
        // The device binding must survive the challenge: the session issued
        // after the ownership proof replaces that device's previous session.
        assert_eq!(decoded.device_id.as_deref(), Some("web.pc-1"));
        // A scanned QR login must keep the pending QR session and policy anchor
        // so the completion completes the waiting desktop exchange.
        assert_eq!(
            decoded.qr_session_key.as_deref(),
            Some("sdkwork-qr-session-1")
        );
        assert_eq!(decoded.policy_app_id.as_deref(), Some("policy-app-1"));
    }

    #[test]
    fn challenge_body_never_contains_a_session() {
        let binding = PendingOAuthPhoneBinding::new(
            "1001",
            "app-1",
            &profile(),
            "integration-1",
            "existing_account",
            OauthAssociationChannel::Phone,
            Some("138****8000".to_string()),
            None,
            60_000,
            None,
        );
        let body = challenge_json("ticket-1", &binding);
        assert_eq!(
            body["challengeType"],
            json!(OAUTH_PHONE_BINDING_CHALLENGE_TYPE)
        );
        assert_eq!(body["continuationToken"], json!("ticket-1"));
        assert!(body["accessToken"].is_null());
        assert!(body["authToken"].is_null());
        assert!(body["refreshToken"].is_null());
        assert_eq!(
            body["phoneAssociation"]["maskedPhone"],
            json!("138****8000")
        );
        assert_eq!(
            body["phoneAssociation"]["reason"],
            json!("existing_account")
        );
    }

    #[test]
    fn an_email_challenge_uses_the_email_contract_and_never_carries_a_session() {
        let binding = PendingOAuthPhoneBinding::new(
            "1001",
            "app-1",
            &profile(),
            "integration-1",
            "missing_phone",
            OauthAssociationChannel::Email,
            None,
            Some("us***@example.com".to_string()),
            60_000,
            None,
        );
        let body = challenge_json("ticket-email", &binding);
        assert_eq!(
            body["challengeType"],
            json!(OAUTH_EMAIL_BINDING_CHALLENGE_TYPE)
        );
        assert_eq!(body["channel"], json!("email"));
        assert_eq!(
            body["contactAssociation"]["maskedEmail"],
            json!("us***@example.com")
        );
        assert_eq!(
            body["contactAssociation"]["verificationCodeScene"],
            json!("OAUTH_EMAIL_BINDING")
        );
        assert!(body["accessToken"].is_null());
        let decoded = PendingOAuthPhoneBinding::from_payload(&binding.to_payload())
            .expect("email payload round trip");
        assert_eq!(decoded.channel, OauthAssociationChannel::Email);
        assert_eq!(decoded.masked_email.as_deref(), Some("us***@example.com"));
    }

    #[test]
    fn constant_time_comparison_matches_only_equal_strings() {
        assert!(constant_time_eq("123456", "123456"));
        assert!(!constant_time_eq("123456", "123457"));
        assert!(!constant_time_eq("123456", "12345"));
    }
}
