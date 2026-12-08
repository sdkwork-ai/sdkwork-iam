//! Alipay OAuth 2.0 gateway signing (RSA2 / SHA256withRSA).
//!
//! Alipay's OAuth calls are not a plain OAuth2 token endpoint: every request is
//! a `gateway.do` form whose parameters carry an RSA2 (`SHA256withRSA`)
//! signature, and every response wraps the payload in a method-specific object
//! (`alipay_system_oauth_token_response` / `alipay_user_info_share_response`),
//! with failures reported as `error_response`.
//!
//! This module owns the canonical string, the PKCS#8/PKCS#1 private-key
//! loading, signing, and response parsing. The HTTP request itself stays in the
//! exchange adapter.

use std::collections::BTreeMap;

use base64::Engine;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use rsa::RsaPrivateKey;
use sha2::Sha256;

/// Alipay gateway that serves every OAuth method.
pub const ALIPAY_GATEWAY: &str = "https://openapi.alipay.com/gateway.do";

/// Builds the canonical string Alipay signs/verifies.
///
/// Rules (Alipay open-platform contract): sort keys in ASCII order, join
/// `key=value` with `&`, drop `sign`, and drop parameters whose value is empty.
/// Values are the *raw* values, not URL-encoded.
#[must_use]
pub fn canonical_sign_content(params: &BTreeMap<String, String>) -> String {
    params
        .iter()
        .filter(|(key, value)| key.as_str() != "sign" && !value.trim().is_empty())
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

/// Loads an Alipay application private key from a PKCS#8 or PKCS#1 PEM body.
///
/// Alipay's key tool emits either `BEGIN PRIVATE KEY` (PKCS#8) or
/// `BEGIN RSA PRIVATE KEY` (PKCS#1), so both encodings are accepted.
pub fn load_alipay_private_key(pem: &str) -> Result<RsaPrivateKey, String> {
    let trimmed = pem.trim();
    if trimmed.is_empty() {
        return Err("Alipay application private key is empty".to_string());
    }
    RsaPrivateKey::from_pkcs8_pem(trimmed)
        .or_else(|_| RsaPrivateKey::from_pkcs1_pem(trimmed))
        .map_err(|_| "Alipay application private key is not a valid RSA PEM key".to_string())
}

/// Signs the canonical content with the application private key (RSA2).
///
/// @param params - the complete request parameter set.
/// @param private_key_pem - the app private key in PKCS#8 or PKCS#1 PEM.
/// @returns the base64 `sign` value.
pub fn sign_request(
    params: &BTreeMap<String, String>,
    private_key_pem: &str,
) -> Result<String, String> {
    let key = load_alipay_private_key(private_key_pem)?;
    let signing_key = SigningKey::<Sha256>::new(key);
    let signature = signing_key.sign(canonical_sign_content(params).as_bytes());
    Ok(base64::engine::general_purpose::STANDARD.encode(signature.to_bytes()))
}

/// Adds `sign` (and the fixed RSA2 metadata) to an OAuth request.
///
/// @param method - the gateway method, for example `alipay.system.oauth.token`.
/// @param app_id - the Alipay application id.
/// @param params - method-specific parameters.
/// @param private_key_pem - the app private key in PKCS#8 or PKCS#1 PEM.
/// @param timestamp - the request timestamp in Alipay's `yyyy-MM-dd HH:mm:ss`.
/// @returns the signed parameter set ready to be form-encoded.
pub fn build_signed_request(
    method: &str,
    app_id: &str,
    mut params: BTreeMap<String, String>,
    private_key_pem: &str,
    timestamp: &str,
) -> Result<BTreeMap<String, String>, String> {
    if method.trim().is_empty() || app_id.trim().is_empty() {
        return Err("Alipay method and app id are required".to_string());
    }
    params.insert("app_id".to_string(), app_id.trim().to_string());
    params.insert("method".to_string(), method.trim().to_string());
    params.insert("format".to_string(), "JSON".to_string());
    params.insert("charset".to_string(), "utf-8".to_string());
    params.insert("sign_type".to_string(), "RSA2".to_string());
    params.insert("timestamp".to_string(), timestamp.to_string());
    params.insert("version".to_string(), "1.0".to_string());
    let sign = sign_request(&params, private_key_pem)?;
    params.insert("sign".to_string(), sign);
    Ok(params)
}

/// The OAuth token Alipay returns from `alipay.system.oauth.token`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlipayOAuthToken {
    pub access_token: String,
    /// Alipay's stable user id (`user_id`), used as the IAM subject.
    pub user_id: String,
    pub refresh_token: Option<String>,
    pub expires_in: Option<u64>,
}

/// Parses `alipay.system.oauth.token` and surfaces `error_response` details.
///
/// @param body - the raw gateway response body.
pub fn parse_oauth_token_response(body: &str) -> Result<AlipayOAuthToken, String> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| "Alipay token response is not valid JSON".to_string())?;
    if let Some(error) = value.get("error_response") {
        return Err(format!(
            "Alipay token exchange failed ({})",
            describe_error(error)
        ));
    }
    let payload = value
        .get("alipay_system_oauth_token_response")
        .ok_or_else(|| "Alipay token response is missing its payload".to_string())?;
    let access_token = payload
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Alipay token response is missing access_token".to_string())?;
    let user_id = payload
        .get("user_id")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Alipay token response is missing user_id".to_string())?;
    Ok(AlipayOAuthToken {
        access_token: access_token.to_string(),
        user_id: user_id.to_string(),
        refresh_token: payload
            .get("refresh_token")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .filter(|value| !value.is_empty()),
        expires_in: payload
            .get("expires_in")
            .and_then(serde_json::Value::as_u64),
    })
}

fn describe_error(error: &serde_json::Value) -> String {
    let code = error
        .get("code")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown");
    let message = error
        .get("sub_msg")
        .or_else(|| error.get("msg"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown error");
    format!("{code}: {message}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand_core::OsRng;
    use rsa::pkcs1v15::{Signature, VerifyingKey};
    use rsa::signature::Verifier;
    use rsa::RsaPublicKey;

    fn params(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect()
    }

    #[test]
    fn canonical_content_sorts_drops_sign_and_skips_empty_values() {
        let content = canonical_sign_content(&params(&[
            ("method", "alipay.system.oauth.token"),
            ("sign", "ignored"),
            ("app_id", "2021000000000000"),
            ("empty", ""),
            ("code", "auth-code"),
        ]));
        assert_eq!(
            content,
            "app_id=2021000000000000&code=auth-code&method=alipay.system.oauth.token"
        );
    }

    #[test]
    fn signs_and_verifies_with_a_generated_rsa_key() {
        let mut rng = OsRng;
        let private = RsaPrivateKey::new(&mut rng, 2048).expect("key");
        let public = RsaPublicKey::from(&private);
        let pem = {
            use rsa::pkcs8::EncodePrivateKey;
            private
                .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
                .expect("pem")
                .to_string()
        };

        let signed = build_signed_request(
            "alipay.system.oauth.token",
            "2021000000000000",
            params(&[("grant_type", "authorization_code"), ("code", "auth-code")]),
            &pem,
            "2026-01-01 00:00:00",
        )
        .expect("signed");
        let sign = signed.get("sign").expect("sign present").clone();
        assert!(!sign.is_empty());

        let verifying = VerifyingKey::<Sha256>::new(public);
        let signature = Signature::try_from(
            base64::engine::general_purpose::STANDARD
                .decode(&sign)
                .expect("signature")
                .as_slice(),
        )
        .expect("signature bytes");
        verifying
            .verify(canonical_sign_content(&signed).as_bytes(), &signature)
            .expect("signature verifies");
    }

    #[test]
    fn parses_success_and_error_responses() {
        let token = parse_oauth_token_response(
            r#"{"alipay_system_oauth_token_response":{"access_token":"a1","user_id":"2088000000000000","refresh_token":"r1","expires_in":14400}}"#,
        )
        .expect("token");
        assert_eq!(token.access_token, "a1");
        assert_eq!(token.user_id, "2088000000000000");
        assert_eq!(token.refresh_token.as_deref(), Some("r1"));
        assert_eq!(token.expires_in, Some(14400));

        let error = parse_oauth_token_response(
            r#"{"error_response":{"code":"40002","msg":"Invalid Arguments","sub_msg":"code is invalid"}}"#,
        )
        .expect_err("error");
        assert!(error.contains("40002"));
        assert!(error.contains("code is invalid"));
    }

    #[test]
    fn rejects_a_malformed_private_key() {
        assert!(load_alipay_private_key("not-a-pem").is_err());
    }
}
