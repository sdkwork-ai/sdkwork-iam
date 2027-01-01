//! Compatibility shim for Alipay OAuth signing helpers.
//!
//! The canonical implementation lives in `sdkwork-open-libs` (`sdkwork_open::alipay`);
//! this module only re-exports it for existing IAM callers (OPEN_LIBS_SPEC.md).

use std::collections::BTreeMap;

pub use sdkwork_open::alipay::AlipayOAuthToken;
pub use sdkwork_open::alipay::ALIPAY_GATEWAY;

/// Builds the canonical string Alipay signs/verifies.
#[must_use]
pub fn canonical_sign_content(params: &BTreeMap<String, String>) -> String {
    sdkwork_open::alipay::sign_request_content(params)
}

/// Loads an Alipay application private key from a PKCS#8 or PKCS#1 PEM body.
///
/// # Errors
///
/// Returns a message when the PEM is empty or not a valid RSA key.
pub fn load_alipay_private_key(pem: &str) -> Result<rsa::RsaPrivateKey, String> {
    sdkwork_open::alipay::load_private_key(pem).map_err(|error| error.to_string())
}

/// Signs the canonical content with the application private key (RSA2).
///
/// # Errors
///
/// Returns a message when the key is invalid.
pub fn sign_request(
    params: &BTreeMap<String, String>,
    private_key_pem: &str,
) -> Result<String, String> {
    sdkwork_open::alipay::sign_params(params, private_key_pem).map_err(|error| error.to_string())
}

/// Adds `sign` (and the fixed RSA2 metadata) to an OAuth request.
///
/// # Errors
///
/// Returns a message for a missing method/app id or an invalid key.
pub fn build_signed_request(
    method: &str,
    app_id: &str,
    params: BTreeMap<String, String>,
    private_key_pem: &str,
    timestamp: &str,
) -> Result<BTreeMap<String, String>, String> {
    sdkwork_open::alipay::build_signed_request(method, app_id, params, private_key_pem, timestamp)
        .map_err(|error| error.to_string())
}

/// Parses `alipay.system.oauth.token` and surfaces `error_response` details.
///
/// # Errors
///
/// Returns a provider or response-format error message.
pub fn parse_oauth_token_response(body: &str) -> Result<AlipayOAuthToken, String> {
    sdkwork_open::alipay::parse_oauth_token_body(body).map_err(|error| error.to_string())
}
