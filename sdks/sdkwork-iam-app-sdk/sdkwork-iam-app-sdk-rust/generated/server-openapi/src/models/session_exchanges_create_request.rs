use serde::{Deserialize, Serialize};

/// Unified browser/native exchange of an OAuth authorization code for a dual-token IAM session.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct SessionExchangesCreateRequest {
    #[serde(rename = "clientId")]
    pub client_id: String,

    #[serde(rename = "authorizationCode")]
    pub authorization_code: String,

    #[serde(rename = "codeVerifier")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_verifier: Option<String>,

    /// Registered redirect URI for the client surface; the authorization code must have been issued for this exact redirect URI.
    #[serde(rename = "redirectUri")]
    pub redirect_uri: String,

    /// Client application surface. The server validates it against the redirect URI; browser surfaces require HTTP(S) redirects and native surfaces accept custom-scheme, loopback, or HTTPS universal/app-link redirects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,

    #[serde(rename = "clientSecret")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,

    /// Stable opaque per-install device identity. A new login replaces only this device's previous session for the same application.
    #[serde(rename = "deviceId")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
}
