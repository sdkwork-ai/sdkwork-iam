//! Compatibility shim for Sign in with Apple client-secret helpers.
//!
//! The canonical implementation lives in `sdkwork-open-libs` (`sdkwork_open::apple`);
//! this module only re-exports it for existing IAM callers (OPEN_LIBS_SPEC.md).

/// The signing material an Apple provider connection carries.
#[derive(Clone, Debug)]
pub struct AppleClientSecretConfig<'a> {
    /// The Services ID (the OAuth `client_id` Apple issued).
    pub client_id: &'a str,
    /// The Apple Developer Team ID (`iss`).
    pub team_id: &'a str,
    /// The Key ID of the `.p8` key (`kid`).
    pub key_id: &'a str,
    /// The PKCS#8 PEM body of the `.p8` key.
    pub private_key_pem: &'a str,
}

/// Whether a stored secret is an Apple private key rather than a pre-signed JWT.
#[must_use]
pub fn is_apple_private_key(secret: &str) -> bool {
    sdkwork_open::apple::is_private_key(secret)
}

/// Builds the ES256 `client_secret` Apple expects at its token endpoint.
///
/// # Errors
///
/// Returns a message when the key or inputs are invalid.
pub fn generate_apple_client_secret(
    config: &AppleClientSecretConfig<'_>,
    issued_at: u64,
) -> Result<String, String> {
    sdkwork_open::apple::generate_client_secret(
        config.team_id,
        config.key_id,
        config.private_key_pem,
        config.client_id,
        issued_at,
        3600,
    )
    .map_err(|error| error.to_string())
}
