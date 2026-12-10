//! OIDC `id_token` signature verification (RS256 via provider JWKS).
//!
//! Providers such as Apple return the identity in a signed `id_token`
//! instead of a userinfo endpoint. The exchange validates the standard
//! claims, and this module proves the token was actually signed by the
//! provider: it fetches the provider's published keys (cached for an
//! hour), selects the key by `kid`, and verifies the RSA PKCS#1 v1.5 /
//! SHA-256 signature over `header.payload`. Providers without a known
//! JWKS endpoint fail closed rather than trusting claims alone.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::signature::Verifier;
use rsa::{BigUint, RsaPublicKey};
use serde_json::Value;
use sha2::Sha256;

/// Apple's published signing keys.
pub const APPLE_JWKS_URL: &str = "https://appleid.apple.com/auth/keys";

/// How long a fetched key set is reused before refetching.
const CACHE_TTL: Duration = Duration::from_secs(3600);

/// One RSA key of a JWKS document.
#[derive(Clone, Debug)]
pub struct Jwk {
    pub kid: Option<String>,
    /// Base64url-encoded modulus.
    pub n: String,
    /// Base64url-encoded public exponent.
    pub e: String,
}

fn cache() -> &'static Mutex<HashMap<String, (Instant, Vec<Jwk>)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<Jwk>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Well-known RS256 JWKS endpoints for the built-in OIDC providers whose
/// `id_token` may carry the resolved identity.
pub fn provider_jwks_url(provider_code: &str) -> Option<&'static str> {
    match provider_code.trim().to_ascii_lowercase().as_str() {
        "apple" => Some(APPLE_JWKS_URL),
        "google" => Some("https://www.googleapis.com/oauth2/v3/certs"),
        "microsoft" => Some("https://login.microsoftonline.com/common/discovery/v2.0/keys"),
        _ => None,
    }
}

/// Fetches (or reuses) the signing keys of an OIDC provider by code.
/// Providers without a known JWKS endpoint fail closed.
pub async fn provider_signing_keys(provider_code: &str) -> Result<Vec<Jwk>, String> {
    let provider = provider_code.trim().to_ascii_lowercase();
    let url = provider_jwks_url(&provider).ok_or_else(|| {
        format!("OIDC provider {provider} has no known JWKS endpoint for id_token verification")
    })?;
    if let Ok(guard) = cache().lock() {
        if let Some((fetched_at, keys)) = guard.get(&provider) {
            if fetched_at.elapsed() < CACHE_TTL {
                return Ok(keys.clone());
            }
        }
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|error| format!("create {provider} JWKS client failed: {error}"))?;
    let response = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|error| format!("{provider} JWKS request failed: {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("read {provider} JWKS response failed: {error}"))?;
    if !status.is_success() {
        return Err(format!(
            "{provider} JWKS request failed with status {}",
            status.as_u16()
        ));
    }
    let document: Value = serde_json::from_str(&body)
        .map_err(|_| "JWKS response is not valid JSON".to_string())?;
    let keys = parse_jwks(&document)?;
    if let Ok(mut guard) = cache().lock() {
        guard.insert(provider, (Instant::now(), keys.clone()));
    }
    Ok(keys)
}

/// Fetches (or reuses) Apple's signing keys.
pub async fn apple_signing_keys() -> Result<Vec<Jwk>, String> {
    provider_signing_keys("apple").await
}

/// Extracts the RSA keys of a JWKS document.
///
/// @param document - the parsed JWKS JSON.
/// @returns the RSA keys; non-RSA entries are skipped.
pub fn parse_jwks(document: &Value) -> Result<Vec<Jwk>, String> {
    let entries = document
        .get("keys")
        .and_then(Value::as_array)
        .ok_or_else(|| "JWKS is missing its keys".to_string())?;
    let mut keys = Vec::new();
    for entry in entries {
        if entry.get("kty").and_then(Value::as_str) != Some("RSA") {
            continue;
        }
        let Some(n) = entry.get("n").and_then(Value::as_str) else {
            continue;
        };
        let Some(e) = entry.get("e").and_then(Value::as_str) else {
            continue;
        };
        keys.push(Jwk {
            kid: entry.get("kid").and_then(Value::as_str).map(str::to_string),
            n: n.to_string(),
            e: e.to_string(),
        });
    }
    if keys.is_empty() {
        return Err("JWKS has no usable RSA keys".to_string());
    }
    Ok(keys)
}

/// Verifies a compact RS256 JWT against a key set and returns its claims.
///
/// @param token - the compact `header.payload.signature` id_token.
/// @param keys - the provider's RSA keys.
/// @returns the token payload; any structural, key, or signature failure is an
///   error (verification fails closed).
pub fn verify_rs256_id_token(token: &str, keys: &[Jwk]) -> Result<Value, String> {
    let mut segments = token.trim().split('.');
    let header_segment = segments
        .next()
        .ok_or_else(|| "id_token is malformed".to_string())?;
    let payload_segment = segments
        .next()
        .ok_or_else(|| "id_token is missing its payload".to_string())?;
    let signature_segment = segments
        .next()
        .ok_or_else(|| "id_token is missing its signature".to_string())?;

    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let header: Value = decode_json(&engine, header_segment)?;
    if header.get("alg").and_then(Value::as_str) != Some("RS256") {
        return Err("id_token is not signed with RS256".to_string());
    }
    let kid = header.get("kid").and_then(Value::as_str);
    let key = match kid {
        Some(kid) => keys.iter().find(|key| key.kid.as_deref() == Some(kid)),
        None => keys.first(),
    }
    .ok_or_else(|| "id_token signing key is not published by the provider".to_string())?;
    let public_key = rsa_public_key(key)?;

    let signature = engine
        .decode(signature_segment)
        .map_err(|_| "id_token signature is not valid base64url".to_string())?;
    let signature = Signature::try_from(signature.as_slice())
        .map_err(|_| "id_token signature has an invalid length".to_string())?;
    let signing_input = format!("{header_segment}.{payload_segment}");
    VerifyingKey::<Sha256>::new(public_key)
        .verify(signing_input.as_bytes(), &signature)
        .map_err(|_| "id_token signature is invalid".to_string())?;

    decode_json(&engine, payload_segment)
}

fn decode_json(
    engine: &base64::engine::general_purpose::GeneralPurpose,
    segment: &str,
) -> Result<Value, String> {
    let decoded = engine
        .decode(segment)
        .map_err(|_| "id_token segment is not valid base64url".to_string())?;
    serde_json::from_slice(&decoded).map_err(|_| "id_token segment is not valid JSON".to_string())
}

fn rsa_public_key(jwk: &Jwk) -> Result<RsaPublicKey, String> {
    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let modulus = engine
        .decode(&jwk.n)
        .map_err(|_| "JWK modulus is not valid base64url".to_string())?;
    let exponent = engine
        .decode(&jwk.e)
        .map_err(|_| "JWK exponent is not valid base64url".to_string())?;
    RsaPublicKey::new(
        BigUint::from_bytes_be(&modulus),
        BigUint::from_bytes_be(&exponent),
    )
    .map_err(|_| "JWK does not describe a usable RSA public key".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsa::pkcs8::EncodePrivateKey;
    use rsa::signature::{SignatureEncoding, Signer};
    use rsa::traits::PublicKeyParts;
    use rsa::RsaPrivateKey;
    use serde_json::json;

    fn signed_token(private: &RsaPrivateKey, kid: &str, claims: Value) -> String {
        let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let header = json!({ "alg": "RS256", "kid": kid, "typ": "JWT" });
        let header_segment = engine.encode(serde_json::to_vec(&header).expect("header"));
        let payload_segment = engine.encode(serde_json::to_vec(&claims).expect("claims"));
        let signing_input = format!("{header_segment}.{payload_segment}");
        let key = rsa::pkcs1v15::SigningKey::<Sha256>::new(private.clone());
        let signature = key.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", engine.encode(signature.to_bytes()))
    }

    fn jwks_for(private: &RsaPrivateKey, kid: &str) -> Value {
        let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let public = RsaPublicKey::from(private);
        json!({
            "keys": [{
                "kty": "RSA",
                "kid": kid,
                "use": "sig",
                "alg": "RS256",
                "n": engine.encode(public.n().to_bytes_be()),
                "e": engine.encode(public.e().to_bytes_be()),
            }]
        })
    }

    #[test]
    fn known_oidc_providers_have_jwks_endpoints() {
        assert_eq!(provider_jwks_url("apple"), Some(APPLE_JWKS_URL));
        assert!(provider_jwks_url("google").is_some());
        assert!(provider_jwks_url("microsoft").is_some());
        assert!(provider_jwks_url("unknown-provider").is_none());
    }

    #[tokio::test]
    async fn unknown_oidc_provider_fails_closed_without_jwks() {
        assert!(provider_signing_keys("unknown-provider").await.is_err());
    }

    #[test]
    fn verifies_a_signed_id_token_and_rejects_tampering() {
        let mut rng = rand_core::OsRng;
        let private = RsaPrivateKey::new(&mut rng, 2048).expect("key");
        let keys = parse_jwks(&jwks_for(&private, "key-1")).expect("jwks");
        let token = signed_token(
            &private,
            "key-1",
            json!({ "sub": "apple-sub-1", "iss": "https://appleid.apple.com" }),
        );

        let claims = verify_rs256_id_token(&token, &keys).expect("verified");
        assert_eq!(claims["sub"], "apple-sub-1");

        // Flip the payload: the signature no longer matches.
        let mut segments: Vec<String> = token.split('.').map(str::to_string).collect();
        let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        segments[1] = engine.encode(br#"{"sub":"attacker"}"#);
        assert!(verify_rs256_id_token(&segments.join("."), &keys).is_err());

        // Unknown kid cannot verify.
        let other = signed_token(&private, "key-2", json!({ "sub": "x" }));
        assert!(verify_rs256_id_token(&other, &keys).is_err());
    }

    #[test]
    fn key_generation_is_usable_for_a_round_trip_pem() {
        let mut rng = rand_core::OsRng;
        let private = RsaPrivateKey::new(&mut rng, 2048).expect("key");
        let pem = private
            .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
            .expect("pem");
        assert!(pem.starts_with("-----BEGIN PRIVATE KEY-----"));
    }

    #[test]
    fn rejects_a_jwks_without_rsa_keys() {
        let document = json!({ "keys": [{ "kty": "EC", "crv": "P-256" }] });
        assert!(parse_jwks(&document).is_err());
    }
}
