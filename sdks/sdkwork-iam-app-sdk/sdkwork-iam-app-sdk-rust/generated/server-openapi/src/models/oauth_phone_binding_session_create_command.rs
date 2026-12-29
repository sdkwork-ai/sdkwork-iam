use serde::{Deserialize, Serialize};

/// Completes a pending OAuth account association after the person proved ownership of the contact the application's policy configured (phone or email). Answered with the standard session payload, or with the `LOGIN_CONTEXT_SELECTION` challenge for an account that belongs to several organizations. The endpoint name retains `phone_binding_sessions` for wire compatibility; `channel` selects the configured contact channel.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct OauthPhoneBindingSessionCreateCommand {
    /// One-time `continuationToken` returned by the `OAUTH_PHONE_BINDING_REQUIRED` or `OAUTH_EMAIL_BINDING_REQUIRED` challenge of an OAuth, mini-program, or official-account session exchange.
    #[serde(rename = "continuationToken")]
    pub continuation_token: String,

    /// Contact channel whose ownership was proven. Must match the channel configured on the application binding; omitted means `phone` for compatibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,

    /// Phone number that owns the target IAM account. Required when `channel` is `phone`. When no account owns it yet, a new account is registered for the OAuth identity if the application allows OAuth auto-registration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,

    /// Email address that owns the target IAM account. Required when `channel` is `email`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,

    /// One-time verification code requested for this phone or email.
    #[serde(rename = "verificationCode")]
    pub verification_code: String,

    /// Originating client surface, recorded with the association.
    #[serde(rename = "surfaceCode")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_code: Option<String>,

    /// Opaque client device identity kept from the challenge. Omit it only when the original request did not send one; the session then binds no device slot.
    #[serde(rename = "deviceId")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
}
