//! Canonical application binding for an already-verified IAM session. The token
//! signature and lifecycle are verified by the framework and Deploy components.

use sdkwork_web_core::{WebLoginScope, WebRequestPrincipal};
use serde_json::Value;
use std::collections::BTreeMap;

const BINDING_KEYS: [&str; 6] = [
    "tenant_id",
    "user_id",
    "organization_id",
    "app_id",
    "session_id",
    "login_scope",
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
#[derive(Clone)]
pub struct IamDeployPairValidator {
    issuers: Vec<String>,
    resolver: std::sync::Arc<crate::resolver::IamWebRequestContextResolver>,
}
fn canonical_credential(value: &str) -> Option<&str> {
    let trimmed = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .unwrap_or(value)
        .trim();
    (!trimmed.is_empty() && trimmed.len() <= 6112 && !trimmed.chars().any(char::is_whitespace))
        .then_some(trimmed)
}

impl IamDeployPairValidator {
    #[must_use]
    pub fn with_resolver(
        issuers: Vec<String>,
        resolver: crate::resolver::IamWebRequestContextResolver,
    ) -> Self {
        Self {
            issuers,
            resolver: std::sync::Arc::new(resolver),
        }
    }
    #[must_use]
    pub fn new(issuers: Vec<String>) -> Self {
        Self::with_resolver(
            issuers,
            crate::resolver::IamWebRequestContextResolver::from_database_pool(None),
        )
    }
}
#[async_trait::async_trait]
impl sdkwork_web_core::DeployCredentialVerifier for IamDeployPairValidator {
    async fn verify_deploy_pair(
        &self,
        principal: &WebRequestPrincipal,
        raw_auth: &str,
        raw_access: &str,
    ) -> Result<(), sdkwork_web_core::WebFrameworkError> {
        let Some(pg) = self.resolver.postgres_pool() else {
            return Err(sdkwork_web_core::WebFrameworkError::dependency_unavailable(
                "IAM deploy verifier requires an authoritative PostgreSQL key and session store",
            ));
        };
        let auth = canonical_credential(raw_auth).ok_or_else(|| {
            sdkwork_web_core::WebFrameworkError::invalid_credentials("Invalid deploy credential")
        })?;
        let access = canonical_credential(raw_access).ok_or_else(|| {
            sdkwork_web_core::WebFrameworkError::invalid_credentials("Invalid deploy credential")
        })?;
        let context =
            crate::iam_session::resolve_iam_app_context_from_dual_tokens(pg, auth, access)
                .await
                .ok_or_else(|| {
                    sdkwork_web_core::WebFrameworkError::invalid_credentials(
                        "IAM session signature, lifecycle or application binding is invalid",
                    )
                })?;
        let verified = self.resolver.authorize_verified_context(context).await?;
        let matched = |left: &WebRequestPrincipal, right: &WebRequestPrincipal| {
            left.verification.is_some()
                && left.verification == right.verification
                && left.tenancy == right.tenancy
                && left.app == right.app
                && left.subject.user_id == right.subject.user_id
                && left.subject.subject_type == right.subject.subject_type
                && left.auth == right.auth
        };
        if !matched(principal, &verified) {
            return Err(sdkwork_web_core::WebFrameworkError::invalid_credentials(
                "IAM verification disagreement",
            ));
        }
        sdkwork_web_core::DeployAppCredentialValidator::validate_verified(
            self, principal, raw_auth, raw_access,
        )
        .await
    }

    fn verifier_capability(
        &self,
    ) -> Option<std::sync::Arc<dyn sdkwork_web_core::DeployVerificationCapability>> {
        Some(std::sync::Arc::new(self.clone()))
    }
}
#[async_trait::async_trait]
impl sdkwork_web_core::DeployVerificationCapability for IamDeployPairValidator {
    async fn resolve_authenticated_pair(
        &self,
        raw_auth: &str,
        raw_access: &str,
    ) -> Result<WebRequestPrincipal, sdkwork_web_core::WebFrameworkError> {
        let pg = self.resolver.postgres_pool().ok_or_else(|| {
            sdkwork_web_core::WebFrameworkError::dependency_unavailable(
                "IAM deploy verifier has no session store",
            )
        })?;
        let auth = canonical_credential(raw_auth).ok_or_else(|| {
            sdkwork_web_core::WebFrameworkError::invalid_credentials("Invalid deploy credential")
        })?;
        let access = canonical_credential(raw_access).ok_or_else(|| {
            sdkwork_web_core::WebFrameworkError::invalid_credentials("Invalid deploy credential")
        })?;
        let context =
            crate::iam_session::resolve_iam_app_context_from_dual_tokens(pg, auth, access)
                .await
                .ok_or_else(|| {
                    sdkwork_web_core::WebFrameworkError::invalid_credentials(
                        "IAM session verification failed",
                    )
                })?;
        let principal = self.resolver.authorize_verified_context(context).await?;
        let credential = validated_deploy_credential(auth, access, &principal)
            .map_err(sdkwork_web_core::WebFrameworkError::invalid_credentials)?;
        if credential.token_version != 1
            || !self.issuers.contains(&credential.issuer)
            || credential.auth_audience != credential.app_id
            || credential.access_audience != credential.app_id
            || credential.principal.api_key_id().is_some()
            || credential.principal.subject.subject_type != sdkwork_web_core::WebSubjectType::User
        {
            return Err(sdkwork_web_core::WebFrameworkError::invalid_credentials(
                "Deploy credential binding rejected",
            ));
        }
        let mut verified = credential.principal;
        verified.verification = Some(sdkwork_web_core::WebCredentialVerification::AppJwt);
        Ok(verified)
    }
}
#[async_trait::async_trait]
impl sdkwork_web_core::DeployAppCredentialValidator for IamDeployPairValidator {
    async fn validate_verified(
        &self,
        principal: &WebRequestPrincipal,
        raw_auth: &str,
        raw_access: &str,
    ) -> Result<(), sdkwork_web_core::WebFrameworkError> {
        let credential = validated_deploy_credential(raw_auth, raw_access, principal)
            .map_err(sdkwork_web_core::WebFrameworkError::invalid_credentials)?;
        if credential.token_version != 1
            || !self.issuers.contains(&credential.issuer)
            || credential.auth_audience != credential.app_id
            || credential.access_audience != credential.app_id
        {
            return Err(sdkwork_web_core::WebFrameworkError::invalid_credentials(
                "Deploy credential must bind this application and a trusted issuer",
            ));
        }
        Ok(())
    }
}

fn field<'a>(claims: &'a BTreeMap<String, Value>, key: &str) -> Result<&'a Value, String> {
    claims
        .get(key)
        .ok_or_else(|| format!("dual token is missing {key}"))
}

fn string<'a>(claims: &'a BTreeMap<String, Value>, key: &str) -> Result<&'a str, String> {
    field(claims, key)?
        .as_str()
        .filter(|value| !value.is_empty() && *value == value.trim())
        .ok_or_else(|| format!("dual token requires a canonical string {key}"))
}

fn expected(principal: &WebRequestPrincipal, key: &str) -> Result<String, String> {
    Ok(match key {
        "tenant_id" => principal.tenant_id(),
        "user_id" => principal.user_id(),
        "organization_id" => return Ok(principal.tenancy.organization_scope()),
        "app_id" => principal.app_id(),
        "session_id" => principal
            .session_id()
            .ok_or("verified session_id is missing")?,
        "login_scope" => match principal.tenancy.login_scope {
            WebLoginScope::Tenant => "TENANT",
            WebLoginScope::Organization => "ORGANIZATION",
        },
        _ => return Err("unsupported binding claim".to_owned()),
    }
    .to_owned())
}

fn numeric(claims: &BTreeMap<String, Value>, key: &str, limit: i64) -> Result<i64, String> {
    match field(claims, key)? {
        Value::Number(value) => value
            .as_i64()
            .filter(|value| *value <= limit)
            .ok_or_else(|| format!("dual token {key} is outside the allowed range")),
        Value::String(value) => value
            .parse::<i64>()
            .ok()
            .filter(|value| *value <= limit)
            .ok_or_else(|| format!("dual token {key} is outside the allowed range")),
        _ => Err(format!(
            "dual token {key} must be an integer or decimal string"
        )),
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
    let auth_version = numeric(&auth, "token_version", 1)?;
    let access_version = numeric(&access, "token_version", 1)?;
    if auth_version != access_version || auth_version != 1 {
        return Err("dual token versions disagree or are unsupported".to_owned());
    }
    let issuer = string(&auth, "iss")?;
    if string(&access, "iss")? != issuer {
        return Err("dual-token issuers disagree".to_owned());
    }
    for key in BINDING_KEYS {
        let want = expected(principal, key)?;
        // TENANT tokens use canonical sentinel zero, which the issuing path
        // can omit from either channel. For organization logins, a missing
        // claim never falls back to the tenant-global sentinel.
        for (kind, claims) in [("auth", &auth), ("access", &access)] {
            let claim = claims.get(key).filter(|value| !value.is_null());
            let value = claim
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty() && *v == v.trim());
            let canonical_zero = claim.is_none() && key == "organization_id" && want == "0";
            if value != Some(want.as_str()) && !canonical_zero {
                return Err(format!(
                    "{kind} token {key} conflicts with the verified principal"
                ));
            }
        }
    }
    let has_other_authentication = principal.api_key_id().is_some()
        || matches!(
            principal.subject.subject_type,
            sdkwork_web_core::WebSubjectType::ApiKey
        )
        || principal.tenancy.login_scope == WebLoginScope::Organization
            && principal
                .tenancy
                .organization_scope()
                .chars()
                .all(|c| c == '0' || c == '-' || c == '+')
        || principal.verification
            == Some(sdkwork_web_core::WebCredentialVerification::Compatibility);
    if has_other_authentication {
        return Err("deploy application binding requires an interactive user principal".into());
    }
    let app_id = string(&auth, "app_id")?;
    let auth_audience = string(&auth, "aud")?;
    let access_audience = string(&access, "aud")?;
    if access_audience != app_id || auth_audience != app_id {
        return Err("dual token deployment audience must equal app_id".to_owned());
    }
    if !(1..=6112).contains(&raw_auth_token.len()) || !(1..=6112).contains(&raw_access_token.len())
    {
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
        principal: {
            let mut verified = principal.clone();
            // This is only a public binding projection, not a request proof.
            verified.verification = None;
            verified
        },
    })
}
