//! Apple `client_secret` generation (ES256 JWT).
//!
//! Apple is the one built-in provider whose token endpoint does not accept a
//! static client secret: the secret is a short-lived ES256 JWT signed with the
//! operator's `.p8` private key (Team ID as issuer, Key ID in the header,
//! Services ID as subject). Operators may still paste a pre-signed JWT; the
//! helpers here only produce one when the stored secret is a PEM private key.
//!
//! Wiring note: the exchange path must hand the stored `.p8` body plus the
//! Team ID / Key ID to [`generate_apple_client_secret`] before calling Apple's
//! token endpoint. The credential fields that carry those two identifiers are
//! part of the provider-connection contract; until they land, the module is
//! exported for that wiring and covered by its own tests.

use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};

/// Apple's fixed token audience.
const APPLE_AUDIENCE: &str = "https://appleid.apple.com";

/// Lifetime of a generated secret. Apple accepts up to six months; one hour
/// keeps a leaked value short-lived while remaining well inside that window.
const APPLE_CLIENT_SECRET_TTL_SECONDS: u64 = 3600;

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
///
/// Only a PEM PKCS#8 key is converted; anything else (a JWT, or a secret for a
/// different provider) is passed to the token endpoint unchanged.
#[must_use]
pub fn is_apple_private_key(secret: &str) -> bool {
    secret.trim().starts_with("-----BEGIN PRIVATE KEY-----")
}

/// Builds the ES256 `client_secret` Apple expects at its token endpoint.
///
/// @param config - the Services ID plus the `.p8` key material.
/// @param issued_at - unix seconds to stamp; the secret expires one hour later.
/// @returns the compact JWT `header.payload.signature`.
pub fn generate_apple_client_secret(
    config: &AppleClientSecretConfig<'_>,
    issued_at: u64,
) -> Result<String, String> {
    if config.client_id.trim().is_empty()
        || config.team_id.trim().is_empty()
        || config.key_id.trim().is_empty()
    {
        return Err("Apple client id, team id, and key id are required".to_string());
    }
    let der = decode_pem_private_key(config.private_key_pem)?;
    let key_pair = EcdsaKeyPair::from_pkcs8(
        &ECDSA_P256_SHA256_FIXED_SIGNING,
        &der,
        &SystemRandom::new(),
    )
    .map_err(|_| "Apple private key is not a valid P-256 PKCS#8 key".to_string())?;

    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let header = serde_json::json!({ "alg": "ES256", "kid": config.key_id });
    let claims = serde_json::json!({
        "iss": config.team_id,
        "iat": issued_at,
        "exp": issued_at + APPLE_CLIENT_SECRET_TTL_SECONDS,
        "aud": APPLE_AUDIENCE,
        "sub": config.client_id,
    });
    let header_segment =
        engine.encode(serde_json::to_vec(&header).map_err(|error| error.to_string())?);
    let claims_segment =
        engine.encode(serde_json::to_vec(&claims).map_err(|error| error.to_string())?);
    let signing_input = format!("{header_segment}.{claims_segment}");

    let signature = key_pair
        .sign(&SystemRandom::new(), signing_input.as_bytes())
        .map_err(|_| "Apple client_secret signing failed".to_string())?;
    Ok(format!(
        "{signing_input}.{}",
        engine.encode(signature.as_ref())
    ))
}

fn decode_pem_private_key(pem: &str) -> Result<Vec<u8>, String> {
    let body: String = pem
        .lines()
        .filter(|line| !line.trim_start().starts_with("-----"))
        .collect::<Vec<_>>()
        .join("");
    if body.is_empty() {
        return Err("Apple private key is empty".to_string());
    }
    base64::engine::general_purpose::STANDARD
        .decode(body.as_bytes())
        .map_err(|_| "Apple private key is not valid base64".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{KeyPair, UnparsedPublicKey};

    /// A throwaway P-256 key generated for this test only.
    const TEST_KEY_PEM: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQggEbkAnPzZ2M9dQXL
uBqCiEt5/esnERvC6FFBag55YZ+hRANCAAQsobzcZB2o+tbt9AD/x/NpXYl9RZuB
wFidKi09dY25POaisL4E9fhO8VJIDI8NOdPGFh2YhDy4x1X3fzpA4PFw
-----END PRIVATE KEY-----";

    fn config() -> AppleClientSecretConfig<'static> {
        AppleClientSecretConfig {
            client_id: "com.example.web",
            team_id: "TEAM123456",
            key_id: "KEY1234567",
            private_key_pem: TEST_KEY_PEM,
        }
    }

    #[test]
    fn generates_a_verifiable_es256_client_secret() {
        let secret = generate_apple_client_secret(&config(), 1_700_000_000).expect("secret");
        let segments: Vec<&str> = secret.split('.').collect();
        assert_eq!(segments.len(), 3, "compact JWT has three segments");

        let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let header: serde_json::Value =
            serde_json::from_slice(&engine.decode(segments[0]).expect("header")).expect("json");
        assert_eq!(header["alg"], "ES256");
        assert_eq!(header["kid"], "KEY1234567");

        let claims: serde_json::Value =
            serde_json::from_slice(&engine.decode(segments[1]).expect("claims")).expect("json");
        assert_eq!(claims["iss"], "TEAM123456");
        assert_eq!(claims["sub"], "com.example.web");
        assert_eq!(claims["aud"], "https://appleid.apple.com");
        assert_eq!(claims["iat"], 1_700_000_000u64);
        assert_eq!(
            claims["exp"].as_u64().expect("exp"),
            1_700_000_000 + APPLE_CLIENT_SECRET_TTL_SECONDS
        );

        // The signature must verify against the key's own public point.
        let key_pair = EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            &decode_pem_private_key(TEST_KEY_PEM).expect("der"),
            &SystemRandom::new(),
        )
        .expect("key pair");
        let public_key = UnparsedPublicKey::new(
            &ring::signature::ECDSA_P256_SHA256_FIXED,
            key_pair.public_key().as_ref(),
        );
        let signature = engine.decode(segments[2]).expect("signature");
        public_key
            .verify(
                format!("{}.{}", segments[0], segments[1]).as_bytes(),
                &signature,
            )
            .expect("signature verifies");
    }

    #[test]
    fn detects_pem_keys_but_not_presigned_tokens() {
        assert!(is_apple_private_key(TEST_KEY_PEM));
        assert!(!is_apple_private_key("header.payload.signature"));
        assert!(!is_apple_private_key(""));
    }

    #[test]
    fn rejects_a_malformed_key() {
        let broken = AppleClientSecretConfig {
            client_id: "com.example.web",
            team_id: "TEAM123456",
            key_id: "KEY1234567",
            private_key_pem: "-----BEGIN PRIVATE KEY-----\nnot-base64\n-----END PRIVATE KEY-----",
        };
        assert!(generate_apple_client_secret(&broken, 1).is_err());
    }
}
