use serde::{Deserialize, Serialize};

/// Requests the ownership-proof verification code for a pending OAuth account association. Unlike `auth/verification_code_requests` the caller is not yet authenticated; the pending-binding ticket is the authorization. `channel` selects the configured contact channel; the endpoint name retains `phone_binding_sessions` for wire compatibility.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct OauthPhoneBindingVerificationCodeRequestCommand {
    /// One-time `continuationToken` returned by the `OAUTH_PHONE_BINDING_REQUIRED` or `OAUTH_EMAIL_BINDING_REQUIRED` challenge.
    #[serde(rename = "continuationToken")]
    pub continuation_token: String,

    /// Contact channel to prove ownership of. Omitted means `phone` for compatibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,

    /// Phone number to prove ownership of. Required when `channel` is `phone`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,

    /// Email address to prove ownership of. Required when `channel` is `email`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}
