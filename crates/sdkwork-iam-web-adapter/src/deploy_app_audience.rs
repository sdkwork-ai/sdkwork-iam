//! Canonical application binding for an already-verified IAM session. The token
//! signature and lifecycle are verified by the framework and Deploy components.

use serde_json::Value;
use sdkwork_web_core::{WebLoginScope, WebRequestPrincipal};
use std::collections::BTreeMap;

const BINDING_KEYS: [&str; 6] = [
    "tenant_id", "user_id", "organization_id", "app_id", "session_id", "login_scope",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedDeployCredential {
    pub tenant_id: String,
    pub app_id: String,
    pub session_id: String,
    pub auth_app_id: String,
    pub access_app_id: String,
    pub auth_audience: String,
    pub access_audience: String,
    pub issuer: String,
    pub token_version: i64,
    pub principal: WebRequestPrincipal,
}

/// Secondary, post-authentication binding check. Callers may use it only with a
/// principal already obtained from the cryptographically verifying resolver.
pub struct IamDeployPairValidator {
    issuers: Vec<String>,
}
impl IamDeployPairValidator {
    #[must_use]
    pub fn new(issuers: Vec<String>) -> Self { Self { issuers } }
}
#[async_trait::async_trait]
impl sdkwork_web_core::DeployAppCredentialValidator for IamDeployPairValidator {
    async fn validate_verified(&self, principal: &WebRequestPrincipal, raw_auth: &str, raw_access: &str) -> Result<(), sdkwork_web_core::WebFrameworkError> {
        let credential = validated_deploy_credential(raw_auth, raw_access, principal)
            .map_err(sdkwork_web_core::WebFrameworkError::invalid_credentials)?;
        if credential.token_version != 1 || !self.issuers.contains(&credential.issuer)
            || credential.auth_audience != credential.app_id || credential.access_audience != credential.app_id
        { return Err(sdkwork_web_core::WebFrameworkError::invalid_credentials("Deploy credential must bind this application and a trusted issuer")); }
        Ok(())
    }
}

fn field<'a>(claims: &'a BTreeMap<String, Value>, key: &str) -> Result<&'a Value, String> {
    claims.get(key).ok_or_else(|| format!("dual token is missing {key}"))
}

fn string<'a>(claims: &'a BTreeMap<String, Value>, key: &str) -> Result<&'a str, String> {
    field(claims, key)?.as_str()
        .filter(|value| !value.is_empty() && *value == value.trim())
        .ok_or_else(|| format!("dual token requires a canonical string {key}"))
}

fn expected(principal: &WebRequestPrincipal, key: &str) -> Result<String, String> {
    Ok(match key {
        "tenant_id" => principal.tenant_id(),
        "user_id" => principal.user_id(),
        "organization_id" => return Ok(principal.tenancy.organization_scope()),
        "app_id" => principal.app_id(),
        "session_id" => principal.session_id().ok_or("verified session_id is missing")?,
        "login_scope" => match principal.tenancy.login_scope {
            WebLoginScope::Tenant => "TENANT",
            WebLoginScope::Organization => "ORGANIZATION",
        },
        _ => return Err("unsupported binding claim".to_owned()),
    }.to_owned())
}

fn numeric(claims: &BTreeMap<String, Value>, key: &str, limit: i64) -> Result<i64, String> {
    match field(claims, key)? {
        Value::Number(value) => value.as_i64().filter(|value| *value <= limit)
            .ok_or_else(|| format!("dual token {key} is outside the allowed range")),
        Value::String(value) if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) => {
            value.parse::<i64>().ok().filter(|value| *value <= limit)
                .ok_or_else(|| format!("dual token {key} is outside the allowed range"))
        }
        _ => Err(format!("dual token {key} must be an integer or decimal string")),
    }
}

/// Project the exact app anchor from both tokens onto the already-verified
/// principal. Never accepts anonymous or partial credentials, and never substitutes
/// a header, host, URL selector or runtime default for a signed claim.
pub fn validated_deploy_credential(
    raw_auth_token: &str,
    raw_access_token: &str,
    principal: &WebRequestPrincipal,
) -> Result<VerifiedDeployCredential, String> {
    let auth = sdkwork_web_core::decode_jwt_observations(raw_auth_token)
        .map_err(|_| "malformed auth token claims".to_owned())?;
    let access = sdkwork_web_core::decode_jwt_observations(raw_access_token)
        .map_err(|_| "malformed access token claims".to_owned())?;
    if auth.get("token_type").and_then(Value::as_str) != Some("auth")
        || access.get("token_type").and_then(Value::as_str) != Some("access")
    {
        return Err("dual token requires both auth and access token types".to_owned());
    }
    let auth_version = numeric(&auth, "token_version", i64::from(i32::MAX))?;
    let access_version = numeric(&access, "token_version", i64::from(i32::MAX))?;
    if auth_version != access_version || auth_version != 1 {
        return Err("dual token versions disagree or are unsupported".to_owned());
    }
    let issuer = string(&auth, "iss")?;
    if string(&access, "iss")? != issuer { return Err("dual-token issuers disagree".to_owned()); }
    for key in BINDING_KEYS {
        let want = expected(principal, key)?;
        let actual = string(&auth, key)?;
        if actual != want {
            return Err(format!("auth token {key} conflicts with the verified principal"));
        }
        let other = string(&access, key)?;
        // A canonical access token may omit the explicitly normalized zero.
        let canonical_zero = key == "organization_id" && want == "0"
            && matches!(field(&access, key)?, Value::Null) && !access.contains_key(key);
        if other != want && !canonical_zero {
            return Err(format!("access token {key} conflicts with the verified principal"));
        }
    }
    let app_id = string(&auth, "app_id")?;
    let auth_audience = string(&auth, "aud")?;
    let access_audience = string(&access, "aud")?;
    if access_audience != app_id || auth_audience != app_id {
        return Err("dual token deployment audience must equal app_id".to_owned());
    }
    if !(1..=6112).contains(&raw_auth_token.len()) || !(1..=6112).contains(&raw_access_token.len()) {
        return Err("dual token exceeds the credential header budget".to_owned());
    }
    Ok(VerifiedDeployCredential {
        tenant_id: expected(principal, "tenant_id")?,
        app_id: app_id.to_owned(),
        session_id: expected(principal, "session_id")?,
        auth_app_id: app_id.to_owned(),
        access_app_id: app_id.to_owned(),
        auth_audience: auth_audience.to_owned(),
        access_audience: access_audience.to_owned(),
        issuer: issuer.to_owned(),
        token_version: auth_version,
        principal: principal.clone(),
    })
}
