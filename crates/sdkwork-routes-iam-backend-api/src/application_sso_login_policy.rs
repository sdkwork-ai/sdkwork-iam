//! Backend API environment-scoped application SSO login policy.
//!
//! The application-wide `iam_application_login_policy` row owns account-scope
//! channel switches and is intentionally shared by several environments. An
//! SSO authority origin is environment-specific, so this resource has its own
//! row keyed by tenant, deploy application anchor, and canonical environment.
//! No row is the safe default: `LOCAL`, the application's integrated IAM login.
//!
//! An enabled policy pins the one enabled SDKWORK OAuth integration whose
//! authorization/issuer origin equals the configured SSO login origin. The
//! runtime invalidates SSO if that integration is disabled, changed, or no
//! longer uniquely matched. This is an adapter over the existing OAuth
//! integration model; the broader `iam.ssoAuthorities` registry described by
//! IAM_SSO_SPEC is not implemented by this slice.

use std::collections::BTreeMap;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{PgPool, Row};

use sdkwork_iam_web_adapter::{
    canonical_environment_key, normalize_environment_key, normalize_origin, record_audit_event,
};
use sdkwork_web_core::WebRequestContext;

use crate::backend_sql::internal_handler_error;
use crate::handlers::{
    actor_user_id_from_context, appbase_error, appbase_ok, postgres_pool_or_error,
    tenant_id_from_context, BackendIamState,
};

const MAX_APPLICATION_ID_LEN: usize = 128;
const SDKWORK_OAUTH_PROVIDER_CODE: &str = "sdkwork";

pub(crate) fn apply_application_sso_login_policy_routes(
    router: Router<BackendIamState>,
) -> Router<BackendIamState> {
    router
        .route(
            "/backend/v3/api/iam/application_sso_login_policies/{applicationId}/{environment}",
            get(retrieve_application_sso_login_policy)
                .put(update_application_sso_login_policy),
        )
        .route(
            "/backend/v3/api/iam/application_sso_login_policies/{applicationId}/{environment}/reaccept",
            post(reaccept_application_sso_login_policy),
        )
}

#[derive(Clone, Debug, PartialEq)]
struct ApplicationSsoLoginPolicy {
    application_id: String,
    environment: String,
    sso_login_enabled: bool,
    sso_login_origin: Option<String>,
    sso_authority_id: Option<String>,
    sso_authority_revision: Option<i64>,
    revision: i64,
    configured: bool,
    updated_by: Option<String>,
    updated_at: Option<String>,
}

impl ApplicationSsoLoginPolicy {
    fn absent(application_id: &str, environment: &str) -> Self {
        Self {
            application_id: application_id.to_owned(),
            environment: environment.to_owned(),
            sso_login_enabled: false,
            sso_login_origin: None,
            sso_authority_id: None,
            sso_authority_revision: None,
            revision: 0,
            configured: false,
            updated_by: None,
            updated_at: None,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApplicationSsoLoginPolicyUpdateRequest {
    sso_login_enabled: Option<bool>,
    sso_login_origin: Option<Value>,
    expected_revision: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SsoAuthorityBinding {
    id: String,
    revision: i64,
    origin: String,
}

async fn retrieve_application_sso_login_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((application_id, environment)): Path<(String, String)>,
) -> Response {
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let application_id = match validate_application_id(&application_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let environment = match normalize_policy_environment(&environment) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    match load_policy(pg, &tenant_id, &application_id, &environment).await {
        Ok(policy) => appbase_ok(json!({ "item": policy_to_json(&policy) })),
        Err(error) => {
            internal_handler_error("iam_application_sso_login_policy_retrieve_failed", error)
        }
    }
}

async fn update_application_sso_login_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((application_id, environment)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let application_id = match validate_application_id(&application_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let environment = match normalize_policy_environment(&environment) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let request: ApplicationSsoLoginPolicyUpdateRequest = match parse_body(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let expected_revision = match parse_optional_revision(request.expected_revision.as_ref()) {
        Ok(value) => value,
        Err(message) => return invalid_policy(&message),
    };
    let current = match load_policy(pg, &tenant_id, &application_id, &environment).await {
        Ok(policy) => policy,
        Err(error) => {
            return internal_handler_error(
                "iam_application_sso_login_policy_retrieve_failed",
                error,
            );
        }
    };
    if let Some(expected) = expected_revision {
        let current_revision = if current.configured {
            current.revision
        } else {
            0
        };
        if expected != current_revision {
            return conflict();
        }
    }

    let mut merged = current.clone();
    if let Some(value) = request.sso_login_enabled {
        merged.sso_login_enabled = value;
    }
    if let Some(value) = request.sso_login_origin.as_ref() {
        match value {
            Value::String(raw) if raw.trim().is_empty() => merged.sso_login_origin = None,
            Value::String(raw) => match normalize_policy_origin(raw, &environment) {
                Ok(origin) => merged.sso_login_origin = Some(origin),
                Err(message) => return invalid_policy(&message),
            },
            _ => return invalid_policy("ssoLoginOrigin must be a string or empty to clear it"),
        }
    }
    let authority = if merged.sso_login_enabled {
        let Some(origin) = merged.sso_login_origin.as_deref() else {
            return invalid_policy("ssoLoginOrigin is required when SSO login is enabled");
        };
        match resolve_sso_authority(pg, &tenant_id, &application_id, &environment, origin).await {
            Ok(Some(binding)) => Some(binding),
            Ok(None) => {
                return invalid_policy(
                    "ssoLoginOrigin must match exactly one enabled SDKWork OAuth integration for this application and environment",
                );
            }
            Err(error) => {
                return internal_handler_error(
                    "iam_application_sso_login_policy_authority_lookup_failed",
                    error,
                );
            }
        }
    } else {
        None
    };
    if let Some(binding) = &authority {
        merged.sso_authority_id = Some(binding.id.clone());
        merged.sso_authority_revision = Some(binding.revision);
    } else {
        merged.sso_authority_id = None;
        merged.sso_authority_revision = None;
    }

    let actor = actor_user_id_from_context(&ctx);
    let row = sqlx::query(
        "INSERT INTO iam_application_sso_login_policy \
            (tenant_id, organization_id, application_id, environment, sso_login_enabled, \
             sso_login_origin, sso_authority_id, sso_authority_revision, revision, updated_by) \
         VALUES ($1, '0', $2, $3, $4, $5, $6, $7, 1, $8) \
         ON CONFLICT (tenant_id, organization_id, application_id, environment) \
         DO UPDATE SET sso_login_enabled = EXCLUDED.sso_login_enabled, \
             sso_login_origin = EXCLUDED.sso_login_origin, \
             sso_authority_id = EXCLUDED.sso_authority_id, \
             sso_authority_revision = EXCLUDED.sso_authority_revision, \
             revision = iam_application_sso_login_policy.revision + 1, \
             updated_by = EXCLUDED.updated_by, \
             updated_at = CURRENT_TIMESTAMP \
         WHERE $9::bigint IS NULL OR iam_application_sso_login_policy.revision = $9 \
         RETURNING application_id, environment, sso_login_enabled, sso_login_origin, \
             sso_authority_id, sso_authority_revision, revision, updated_by, \
             updated_at::text AS updated_at_text",
    )
    .bind(&tenant_id)
    .bind(&application_id)
    .bind(&environment)
    .bind(merged.sso_login_enabled)
    .bind(&merged.sso_login_origin)
    .bind(&merged.sso_authority_id)
    .bind(merged.sso_authority_revision)
    .bind(actor.as_deref())
    .bind(expected_revision)
    .fetch_optional(pg)
    .await;
    let row = match row {
        Ok(Some(row)) => row,
        Ok(None) => return conflict(),
        Err(error) => {
            return internal_handler_error("iam_application_sso_login_policy_update_failed", error);
        }
    };
    let saved = policy_from_row(&row);
    audit_policy_change(
        &ctx,
        pg,
        &tenant_id,
        "iam.application_sso_login_policy.update",
        &current,
        &saved,
    )
    .await;
    appbase_ok(json!({ "item": policy_to_json(&saved) }))
}

async fn reaccept_application_sso_login_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((application_id, environment)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let application_id = match validate_application_id(&application_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let environment = match normalize_policy_environment(&environment) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let body = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice::<Value>(&body) {
            Ok(value) => value,
            Err(error) => return invalid_policy(&format!("invalid JSON body: {error}")),
        }
    };
    let expected_revision = match parse_optional_revision(body.get("expectedRevision")) {
        Ok(value) => value,
        Err(message) => return invalid_policy(&message),
    };
    let current = match load_policy(pg, &tenant_id, &application_id, &environment).await {
        Ok(policy) => policy,
        Err(error) => {
            return internal_handler_error(
                "iam_application_sso_login_policy_retrieve_failed",
                error,
            );
        }
    };
    if !current.configured || !current.sso_login_enabled {
        return invalid_policy("only an enabled saved SSO policy can be revalidated");
    }
    if let Some(expected) = expected_revision {
        if expected != current.revision {
            return conflict();
        }
    }
    let Some(origin) = current.sso_login_origin.as_deref() else {
        return invalid_policy("ssoLoginOrigin is missing; disable and reconfigure SSO");
    };
    let binding = match resolve_sso_authority(pg, &tenant_id, &application_id, &environment, origin)
        .await
    {
        Ok(Some(binding)) => binding,
        Ok(None) => {
            return invalid_policy(
                "the saved SSO origin no longer matches exactly one enabled SDKWork OAuth integration",
            );
        }
        Err(error) => {
            return internal_handler_error(
                "iam_application_sso_login_policy_authority_lookup_failed",
                error,
            );
        }
    };
    let actor = actor_user_id_from_context(&ctx);
    let row = sqlx::query(
        "UPDATE iam_application_sso_login_policy \
         SET sso_authority_id = $4, sso_authority_revision = $5, \
             revision = revision + 1, updated_by = $6, updated_at = CURRENT_TIMESTAMP \
         WHERE tenant_id = $1 AND organization_id = '0' AND application_id = $2 \
           AND environment = $3 AND revision = $7 \
         RETURNING application_id, environment, sso_login_enabled, sso_login_origin, \
             sso_authority_id, sso_authority_revision, revision, updated_by, \
             updated_at::text AS updated_at_text",
    )
    .bind(&tenant_id)
    .bind(&application_id)
    .bind(&environment)
    .bind(&binding.id)
    .bind(binding.revision)
    .bind(actor.as_deref())
    .bind(current.revision)
    .fetch_optional(pg)
    .await;
    let row = match row {
        Ok(Some(row)) => row,
        Ok(None) => return conflict(),
        Err(error) => {
            return internal_handler_error(
                "iam_application_sso_login_policy_reaccept_failed",
                error,
            );
        }
    };
    let saved = policy_from_row(&row);
    audit_policy_change(
        &ctx,
        pg,
        &tenant_id,
        "iam.application_sso_login_policy.reaccept",
        &current,
        &saved,
    )
    .await;
    appbase_ok(json!({ "item": policy_to_json(&saved) }))
}

fn normalize_policy_environment(raw: &str) -> Result<String, Response> {
    let normalized = normalize_environment_key(raw)
        .map_err(|message| invalid_policy(&format!("environment is invalid: {message}")))?;
    Ok(canonical_environment_key(&normalized))
}

fn validate_application_id(raw: &str) -> Result<String, Response> {
    let application_id = raw.trim();
    let valid = !application_id.is_empty()
        && application_id.chars().count() <= MAX_APPLICATION_ID_LEN
        && application_id.chars().all(|character| {
            !character.is_control() && !character.is_whitespace() && character != '/'
        });
    if valid {
        Ok(application_id.to_owned())
    } else {
        Err(invalid_policy(
            "applicationId must be a non-empty id of at most 128 characters",
        ))
    }
}

fn normalize_policy_origin(raw: &str, environment: &str) -> Result<String, String> {
    let origin = canonicalize_origin(raw)?;
    if origin.starts_with("https://") {
        return Ok(origin);
    }
    if environment != "development" {
        return Err("ssoLoginOrigin must use https".to_owned());
    }
    let authority = origin.strip_prefix("http://").unwrap_or_default();
    let host = authority
        .rsplit_once(':')
        .map(|(host, _)| host)
        .unwrap_or(authority);
    let loopback = host == "localhost" || host == "127.0.0.1" || host == "[::1]";
    if loopback {
        Ok(origin)
    } else {
        Err(
            "http ssoLoginOrigin is allowed only for a loopback local-development deployment"
                .to_owned(),
        )
    }
}

fn canonicalize_origin(raw: &str) -> Result<String, String> {
    let origin = normalize_origin(raw)?;
    if let Some(host) = origin
        .strip_prefix("https://")
        .and_then(|value| value.strip_suffix(":443"))
    {
        return Ok(format!("https://{host}"));
    }
    if let Some(host) = origin
        .strip_prefix("http://")
        .and_then(|value| value.strip_suffix(":80"))
    {
        return Ok(format!("http://{host}"));
    }
    Ok(origin)
}

fn parse_optional_revision(value: Option<&Value>) -> Result<Option<i64>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let parsed = match value {
        Value::String(raw) => raw.trim().parse::<i64>().ok(),
        Value::Number(number) => number.as_i64(),
        _ => None,
    };
    match parsed {
        Some(revision) if revision >= 0 => Ok(Some(revision)),
        _ => Err("expectedRevision must be a non-negative int64 decimal string".to_owned()),
    }
}

fn parse_body<T: serde::de::DeserializeOwned>(body: &Bytes) -> Result<T, Response> {
    if body.is_empty() {
        return Err(invalid_policy("request body is required"));
    }
    serde_json::from_slice(body)
        .map_err(|error| invalid_policy(&format!("invalid JSON body: {error}")))
}

fn invalid_policy(message: &str) -> Response {
    appbase_error(
        StatusCode::BAD_REQUEST,
        "iam_application_sso_login_policy_invalid",
        message,
    )
}

fn conflict() -> Response {
    appbase_error(
        StatusCode::CONFLICT,
        "iam_application_sso_login_policy_conflict",
        "the application SSO login policy was changed by another administrator; reload and retry",
    )
}

async fn load_policy(
    pg: &PgPool,
    tenant_id: &str,
    application_id: &str,
    environment: &str,
) -> Result<ApplicationSsoLoginPolicy, sqlx::Error> {
    let row = sqlx::query(
        "SELECT application_id, environment, sso_login_enabled, sso_login_origin, \
                sso_authority_id, sso_authority_revision, revision, updated_by, \
                updated_at::text AS updated_at_text \
         FROM iam_application_sso_login_policy \
         WHERE tenant_id = $1 AND organization_id = '0' AND application_id = $2 \
           AND environment = $3 LIMIT 1",
    )
    .bind(tenant_id)
    .bind(application_id)
    .bind(environment)
    .fetch_optional(pg)
    .await?;
    Ok(match row {
        Some(row) => policy_from_row(&row),
        None => ApplicationSsoLoginPolicy::absent(application_id, environment),
    })
}

/// Resolves the exact one enabled SDKWork OAuth integration whose issuer/origin
/// matches the policy-selected origin for this tenant/application/environment.
async fn resolve_sso_authority(
    pg: &PgPool,
    tenant_id: &str,
    application_id: &str,
    environment: &str,
    selected_origin: &str,
) -> Result<Option<SsoAuthorityBinding>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT i.id AS integration_id, i.version AS integration_version, i.environment, \
                COALESCE(NULLIF(c.issuer_override, ''), NULLIF(cat.issuer, ''), \
                         NULLIF(c.authorization_endpoint_override, ''), \
                         NULLIF(cat.authorization_endpoint, '')) AS issuer_or_endpoint \
         FROM iam_oauth_integration i \
         JOIN iam_oauth_client c ON c.integration_id = i.id AND c.tenant_id = i.tenant_id \
              AND c.organization_id = '0' AND c.enabled = 1 AND c.status = 'active' \
         JOIN iam_oauth_provider_catalog cat ON cat.id = i.provider_catalog_id \
         WHERE i.tenant_id = $1 AND i.organization_id = '0' AND i.app_id = $2 \
           AND i.provider_code = $3 AND i.enabled = 1 AND i.status = 'active'",
    )
    .bind(tenant_id)
    .bind(application_id)
    .bind(SDKWORK_OAUTH_PROVIDER_CODE)
    .fetch_all(pg)
    .await?;

    let mut by_integration: BTreeMap<String, (i64, String, Option<String>)> = BTreeMap::new();
    for row in rows {
        let integration_id: String = row.try_get("integration_id")?;
        let version: i64 = row.try_get("integration_version")?;
        let row_environment: String = row.try_get("environment")?;
        let issuer: Option<String> = row.try_get("issuer_or_endpoint")?;
        let origin = issuer.as_deref().and_then(extract_origin);
        let key_environment = canonical_environment_key(&row_environment);
        let entry = by_integration
            .entry(integration_id)
            .or_insert_with(|| (version, key_environment.clone(), origin.clone()));
        if entry.0 != version || entry.1 != key_environment || entry.2 != origin {
            return Ok(None);
        }
    }
    let matches = by_integration
        .into_iter()
        .filter(|(_, (_, row_environment, _))| row_environment == environment)
        .collect::<Vec<_>>();
    if matches.len() != 1 {
        return Ok(None);
    }
    let Some((id, (revision, _, origin))) = matches.into_iter().next() else {
        return Ok(None);
    };
    let Some(origin) = origin else {
        return Ok(None);
    };
    if origin != selected_origin {
        return Ok(None);
    }
    Ok(Some(SsoAuthorityBinding {
        id,
        revision,
        origin,
    }))
}

fn extract_origin(raw: &str) -> Option<String> {
    let value = raw.trim();
    let (scheme, rest) = value.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    canonicalize_origin(&format!("{scheme}://{authority}")).ok()
}

fn policy_from_row(row: &sqlx::postgres::PgRow) -> ApplicationSsoLoginPolicy {
    ApplicationSsoLoginPolicy {
        application_id: row.try_get("application_id").unwrap_or_default(),
        environment: row.try_get("environment").unwrap_or_default(),
        sso_login_enabled: row.try_get("sso_login_enabled").unwrap_or(false),
        sso_login_origin: row
            .try_get::<Option<String>, _>("sso_login_origin")
            .ok()
            .flatten(),
        sso_authority_id: row
            .try_get::<Option<String>, _>("sso_authority_id")
            .ok()
            .flatten(),
        sso_authority_revision: row
            .try_get::<Option<i64>, _>("sso_authority_revision")
            .ok()
            .flatten(),
        revision: row.try_get("revision").unwrap_or(0),
        configured: true,
        updated_by: row
            .try_get::<Option<String>, _>("updated_by")
            .ok()
            .flatten(),
        updated_at: row
            .try_get::<Option<String>, _>("updated_at_text")
            .ok()
            .flatten(),
    }
}

fn policy_to_json(policy: &ApplicationSsoLoginPolicy) -> Value {
    json!({
        "applicationId": policy.application_id,
        "environment": policy.environment,
        "ssoLoginEnabled": policy.sso_login_enabled,
        "ssoLoginOrigin": policy.sso_login_origin,
        "ssoAuthorityId": policy.sso_authority_id,
        "ssoAuthorityRevision": policy.sso_authority_revision.map(|value| value.to_string()),
        "revision": policy.revision.to_string(),
        "configured": policy.configured,
        "updatedBy": policy.updated_by,
        "updatedAt": policy.updated_at,
    })
}

async fn audit_policy_change(
    ctx: &WebRequestContext,
    pg: &PgPool,
    tenant_id: &str,
    action: &str,
    previous: &ApplicationSsoLoginPolicy,
    policy: &ApplicationSsoLoginPolicy,
) {
    if let Err(error) = record_audit_event(
        pg,
        tenant_id,
        None,
        actor_user_id_from_context(ctx).as_deref(),
        action,
        "iam_application_sso_login_policy",
        Some(&policy.application_id),
        Some(ctx.request_id.0.as_str()),
        &policy.environment,
        json!({
            "environment": policy.environment,
            "before": {
                "ssoLoginEnabled": previous.sso_login_enabled,
                "ssoLoginOrigin": previous.sso_login_origin,
                "ssoAuthorityId": previous.sso_authority_id,
                "ssoAuthorityRevision": previous.sso_authority_revision,
                "revision": previous.revision.to_string(),
            },
            "after": {
                "ssoLoginEnabled": policy.sso_login_enabled,
                "ssoLoginOrigin": policy.sso_login_origin,
                "ssoAuthorityId": policy.sso_authority_id,
                "ssoAuthorityRevision": policy.sso_authority_revision,
                "revision": policy.revision.to_string(),
            },
        }),
    )
    .await
    {
        tracing::warn!(error = %error, "application SSO login policy audit failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_requires_https_except_loopback_development() {
        assert_eq!(
            normalize_policy_origin("HTTPS://SSO.Example.com:443", "production").unwrap(),
            "https://sso.example.com"
        );
        assert!(normalize_policy_origin("http://sso.example.com", "production").is_err());
        assert!(normalize_policy_origin("http://localhost:3000", "development").is_ok());
        assert!(normalize_policy_origin("http://localhost:3000", "production").is_err());
    }

    #[test]
    fn revision_accepts_decimal_string_and_legacy_number() {
        assert_eq!(parse_optional_revision(Some(&json!("4"))).unwrap(), Some(4));
        assert_eq!(parse_optional_revision(Some(&json!(4))).unwrap(), Some(4));
        assert_eq!(
            parse_optional_revision(Some(&json!(-1)))
                .unwrap_err()
                .is_empty(),
            false
        );
        assert_eq!(parse_optional_revision(None).unwrap(), None);
    }

    #[test]
    fn extracted_issuer_origin_drops_path_and_port_defaults() {
        assert_eq!(
            extract_origin("https://sso.example.com/realm/path?x=1").unwrap(),
            "https://sso.example.com"
        );
        assert!(extract_origin("not-a-url").is_none());
    }
}
