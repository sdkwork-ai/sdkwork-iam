//! OIDC `id_token` verification compatibility shim.
//!
//! The canonical implementation (JWKS fetch/cache, RS256 verification) lives in
//! `sdkwork-open-libs` (`sdkwork_open::oauth`); this module re-exports it for IAM callers
//! per `OPEN_LIBS_SPEC.md`.

pub use sdkwork_open::oauth::{
    parse_jwks, provider_jwks_url, provider_signing_keys, verify_rs256_id_token, Jwk,
};

/// Fetches (or reuses) Apple's signing keys.
///
/// # Errors
///
/// Returns a message when the JWKS cannot be fetched or parsed.
pub async fn apple_signing_keys() -> Result<Vec<Jwk>, String> {
    sdkwork_open::oauth::provider_signing_keys("apple")
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsa::pkcs8::EncodePrivateKey;
    use rsa::signature::{SignatureEncoding, Signer};
    use rsa::traits::PublicKeyParts;
    use rsa::RsaPrivateKey;
    use serde_json::json;

    fn signed_token(private: &RsaPrivateKey, kid: &str, claims: serde_json::Value) -> String {
        let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine as _;
        let header = json!({ "alg": "RS256", "kid": kid, "typ": "JWT" });
        let header_segment = engine.encode(serde_json::to_vec(&header).expect("header"));
        let payload_segment = engine.encode(serde_json::to_vec(&claims).expect("claims"));
        let signing_input = format!("{header_segment}.{payload_segment}");
        let key = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(private.clone());
        let signature = key.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", engine.encode(signature.to_bytes()))
    }

    fn jwks_for(private: &RsaPrivateKey, kid: &str) -> serde_json::Value {
        let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine as _;
        let public = rsa::RsaPublicKey::from(private);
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
        assert_eq!(
            provider_jwks_url("apple"),
            Some("https://appleid.apple.com/auth/keys")
        );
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

        let mut segments: Vec<String> = token.split('.').map(str::to_string).collect();
        let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        {
            use base64::Engine as _;
            segments[1] = engine.encode(br#"{"sub":"attacker"}"#);
        }
        assert!(verify_rs256_id_token(&segments.join("."), &keys).is_err());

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
