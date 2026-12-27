//! Backend API per-application login verification configuration.
//!
//! One row per (tenant, deployed application) in `iam_application_login_policy`
//! decides which account-type channels that application offers: personal and
//! enterprise login, personal and enterprise registration. The row is optional
//! — an absent row means "deployment default" (environment/injected policy,
//! then all-open) — so this surface only ever *narrows* a deployment that an
//! operator deliberately configured.
//!
//! The App Center's per-application configuration page is the operator surface;
//! the IAM app-api reads the same table at credential-entry time through
//! `account_scope_policy_for_app`, so the saved switches and the enforced
//! switches cannot drift apart.
//!
//! Writes are merge-style (only supplied fields change) and revision-guarded:
//! a caller may send `expectedRevision` and a stale write is refused with 409
//! instead of silently overwriting another console's change. At least one
//! login channel must remain open — the database CHECK enforces the same rule,
//! the handler validates first so the client gets a named 400.
//!
//! Every handler derives the tenant from the verified principal
//! (`API_SPEC.md` §10): a caller can only ever read or write its own tenant's
//! application policies.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{types::Json as SqlxJson, PgPool, Row};

use sdkwork_iam_web_adapter::record_audit_event;
use sdkwork_web_core::WebRequestContext;

use crate::backend_sql::{
    internal_handler_error, list_page_params_or_error, list_search_pattern, page_json_from_rows,
    LIST_TOTAL_COLUMN,
};
use crate::handlers::{
    actor_user_id_from_context, appbase_error, appbase_ok, postgres_pool_or_error,
    tenant_id_from_context, BackendIamState,
};

/// Longest accepted application anchor, matching the column's practical width.
const MAX_APPLICATION_ID_LEN: usize = 128;

/// Builds the per-application login policy routes.
pub(crate) fn apply_application_login_policy_routes(
    router: Router<BackendIamState>,
) -> Router<BackendIamState> {
    router
        .route(
            "/backend/v3/api/iam/application_login_policies",
            get(list_application_login_policies),
        )
        .route(
            "/backend/v3/api/iam/application_login_policies/{applicationId}",
            get(retrieve_application_login_policy)
                .put(update_application_login_policy)
                .delete(reset_application_login_policy),
        )
}

/// One saved (or defaulted) application login policy.
#[derive(Clone, Debug, PartialEq)]
struct ApplicationLoginPolicy {
    application_id: String,
    personal_login_enabled: bool,
    enterprise_login_enabled: bool,
    personal_registration_enabled: bool,
    enterprise_registration_enabled: bool,
    extensions: Value,
    revision: i64,
    configured: bool,
    updated_by: Option<String>,
    updated_at: Option<String>,
}

impl ApplicationLoginPolicy {
    /// The deployment-default policy returned when no row is saved yet:
    /// every channel open, revision 0 ("must not exist yet" for writers).
    fn deployment_default(application_id: &str) -> Self {
        Self {
            application_id: application_id.to_owned(),
            personal_login_enabled: true,
            enterprise_login_enabled: true,
            personal_registration_enabled: true,
            enterprise_registration_enabled: true,
            extensions: json!({}),
            revision: 0,
            configured: false,
            updated_by: None,
            updated_at: None,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApplicationLoginPolicyUpdateRequest {
    personal_login_enabled: Option<bool>,
    enterprise_login_enabled: Option<bool>,
    personal_registration_enabled: Option<bool>,
    enterprise_registration_enabled: Option<bool>,
    extensions: Option<Value>,
    expected_revision: Option<i64>,
}

// ── Handlers ──────────────────────────────────────────────────────

async fn list_application_login_policies(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let params = match list_page_params_or_error(&query) {
        Ok(params) => params,
        Err(response) => return response,
    };
    let search_pattern = list_search_pattern(&query);
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT application_id, personal_login_enabled, enterprise_login_enabled, \
                personal_registration_enabled, enterprise_registration_enabled, \
                extensions_json, revision, updated_by, created_at::text AS created_at_text, \
                updated_at::text AS updated_at_text, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_application_login_policy \
         WHERE tenant_id = $1 AND organization_id = '0' \
           AND ($4::text IS NULL OR LOWER(application_id) LIKE $4) \
         ORDER BY updated_at DESC, application_id \
         LIMIT $2 OFFSET $3"
    )))
    .bind(&tenant_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg)
    .await;
    match rows {
        Ok(rows) => appbase_ok(page_json_from_rows(rows, &params, policy_row_to_json)),
        Err(error) => internal_handler_error("iam_application_login_policies_list_failed", error),
    }
}

async fn retrieve_application_login_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(application_id): Path<String>,
) -> Response {
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let application_id = match validate_application_id(&application_id) {
        Ok(application_id) => application_id,
        Err(response) => return response,
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    match load_policy(pg, &tenant_id, &application_id).await {
        Ok(policy) => appbase_ok(json!({ "item": policy_to_json(&policy) })),
        Err(error) => internal_handler_error("iam_application_login_policy_retrieve_failed", error),
    }
}

async fn update_application_login_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(application_id): Path<String>,
    body: Bytes,
) -> Response {
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let application_id = match validate_application_id(&application_id) {
        Ok(application_id) => application_id,
        Err(response) => return response,
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let request: ApplicationLoginPolicyUpdateRequest = match parse_body(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    if let Some(expected_revision) = request.expected_revision {
        if expected_revision < 0 {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_application_login_policy_invalid",
                "expectedRevision must not be negative",
            );
        }
    }
    if let Some(extensions) = &request.extensions {
        if !extensions.is_object() {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_application_login_policy_invalid",
                "extensions must be a JSON object",
            );
        }
    }

    let current = match load_policy(pg, &tenant_id, &application_id).await {
        Ok(policy) => policy,
        Err(error) => {
            return internal_handler_error("iam_application_login_policy_retrieve_failed", error)
        }
    };
    let merged = merge_policy(&current, &request);
    if let Err(message) = validate_policy(&merged) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_application_login_policy_invalid",
            &message,
        );
    }

    let actor = actor_user_id_from_context(&ctx);
    let row = sqlx::query(
        "INSERT INTO iam_application_login_policy \
            (tenant_id, organization_id, application_id, personal_login_enabled, \
             enterprise_login_enabled, personal_registration_enabled, \
             enterprise_registration_enabled, extensions_json, revision, updated_by) \
         VALUES ($1, '0', $2, $3, $4, $5, $6, $7, 1, $8) \
         ON CONFLICT (tenant_id, organization_id, application_id) \
         DO UPDATE SET personal_login_enabled = EXCLUDED.personal_login_enabled, \
             enterprise_login_enabled = EXCLUDED.enterprise_login_enabled, \
             personal_registration_enabled = EXCLUDED.personal_registration_enabled, \
             enterprise_registration_enabled = EXCLUDED.enterprise_registration_enabled, \
             extensions_json = EXCLUDED.extensions_json, \
             revision = iam_application_login_policy.revision + 1, \
             updated_by = EXCLUDED.updated_by, \
             updated_at = CURRENT_TIMESTAMP \
         WHERE $9::bigint IS NULL OR iam_application_login_policy.revision = $9 \
         RETURNING application_id, personal_login_enabled, enterprise_login_enabled, \
             personal_registration_enabled, enterprise_registration_enabled, \
             extensions_json, revision, updated_by, \
             created_at::text AS created_at_text, updated_at::text AS updated_at_text",
    )
    .bind(&tenant_id)
    .bind(&application_id)
    .bind(merged.personal_login_enabled)
    .bind(merged.enterprise_login_enabled)
    .bind(merged.personal_registration_enabled)
    .bind(merged.enterprise_registration_enabled)
    .bind(SqlxJson(merged.extensions.clone()))
    .bind(actor.as_deref())
    .bind(request.expected_revision)
    .fetch_optional(pg)
    .await;

    let row = match row {
        Ok(Some(row)) => row,
        Ok(None) => {
            // The conflict-update guard refused the write: another console
            // changed the row after the caller read it.
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_application_login_policy_conflict",
                "the application login policy was changed by another administrator; reload and retry",
            );
        }
        Err(error) => {
            return internal_handler_error("iam_application_login_policy_update_failed", error)
        }
    };

    let saved = policy_from_row(&row);
    audit_policy_update(&ctx, pg, &tenant_id, &saved).await;
    appbase_ok(json!({ "item": policy_to_json(&saved) }))
}

async fn reset_application_login_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(application_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let application_id = match validate_application_id(&application_id) {
        Ok(application_id) => application_id,
        Err(response) => return response,
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let expected_revision = match parse_expected_revision_query(&query) {
        Ok(value) => value,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_application_login_policy_invalid",
                message,
            )
        }
    };

    let current = match load_policy(pg, &tenant_id, &application_id).await {
        Ok(policy) => policy,
        Err(error) => {
            return internal_handler_error("iam_application_login_policy_retrieve_failed", error)
        }
    };
    if !current.configured {
        // Already following the deployment default: clearing is idempotent.
        return StatusCode::NO_CONTENT.into_response();
    }
    if let Some(expected_revision) = expected_revision {
        if current.revision != expected_revision {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_application_login_policy_conflict",
                "the application login policy was changed by another administrator; reload and retry",
            );
        }
    }

    let deleted = sqlx::query(
        "DELETE FROM iam_application_login_policy \
         WHERE tenant_id = $1 AND organization_id = '0' AND application_id = $2 \
           AND ($3::bigint IS NULL OR revision = $3)",
    )
    .bind(&tenant_id)
    .bind(&application_id)
    .bind(expected_revision)
    .execute(pg)
    .await;
    match deleted {
        Ok(result) => {
            if result.rows_affected() == 0 && expected_revision.is_some() {
                return appbase_error(
                    StatusCode::CONFLICT,
                    "iam_application_login_policy_conflict",
                    "the application login policy was changed by another administrator; reload and retry",
                );
            }
            if result.rows_affected() > 0 {
                audit_policy_reset(&ctx, pg, &tenant_id, &current).await;
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(error) => internal_handler_error("iam_application_login_policy_reset_failed", error),
    }
}

// ── Merge / validate ──────────────────────────────────────────────

fn merge_policy(
    current: &ApplicationLoginPolicy,
    request: &ApplicationLoginPolicyUpdateRequest,
) -> ApplicationLoginPolicy {
    let mut merged = current.clone();
    if let Some(value) = request.personal_login_enabled {
        merged.personal_login_enabled = value;
    }
    if let Some(value) = request.enterprise_login_enabled {
        merged.enterprise_login_enabled = value;
    }
    if let Some(value) = request.personal_registration_enabled {
        merged.personal_registration_enabled = value;
    }
    if let Some(value) = request.enterprise_registration_enabled {
        merged.enterprise_registration_enabled = value;
    }
    if let Some(extensions) = &request.extensions {
        merged.extensions = extensions.clone();
    }
    merged
}

fn validate_policy(policy: &ApplicationLoginPolicy) -> Result<(), String> {
    if !policy.personal_login_enabled && !policy.enterprise_login_enabled {
        return Err(
            "at least one login channel (personal or enterprise) must stay enabled".to_owned(),
        );
    }
    // Registration channels must align with login channels for a dedicated-mode
    // application: a channel whose login is disabled must not mint accounts
    // that can never sign in, unless the product records an explicit
    // register-then-convert flow in the row extensions.
    let register_then_convert = policy
        .extensions
        .get("registerThenConvert")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !register_then_convert {
        if !policy.personal_login_enabled && policy.personal_registration_enabled {
            return Err(
                "personal registration must be disabled when personal login is disabled \
                 (or record extensions.registerThenConvert for a register-then-convert flow)"
                    .to_owned(),
            );
        }
        if !policy.enterprise_login_enabled && policy.enterprise_registration_enabled {
            return Err(
                "enterprise registration must be disabled when enterprise login is disabled \
                 (or record extensions.registerThenConvert for a register-then-convert flow)"
                    .to_owned(),
            );
        }
    }
    Ok(())
}

fn validate_application_id(raw: &str) -> Result<String, Response> {
    let application_id = raw.trim();
    let valid = !application_id.is_empty()
        && application_id.chars().count() <= MAX_APPLICATION_ID_LEN
        && application_id
            .chars()
            .all(|ch| !ch.is_control() && !ch.is_whitespace() && ch != '/');
    if valid {
        Ok(application_id.to_owned())
    } else {
        Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_application_login_policy_invalid",
            "applicationId must be a non-empty id of at most 128 characters",
        ))
    }
}

fn parse_expected_revision_query(
    query: &HashMap<String, String>,
) -> Result<Option<i64>, &'static str> {
    match query
        .get("expected_revision")
        .or_else(|| query.get("expectedRevision"))
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        None => Ok(None),
        Some(raw) => match raw.parse::<i64>() {
            Ok(value) if value >= 0 => Ok(Some(value)),
            _ => Err("expected_revision must be a non-negative integer"),
        },
    }
}

fn parse_body<T: serde::de::DeserializeOwned>(body: &Bytes) -> Result<T, Response> {
    if body.is_empty() {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_application_login_policy_invalid",
            "request body is required",
        ));
    }
    serde_json::from_slice(body).map_err(|error| {
        appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_application_login_policy_invalid",
            &format!("invalid JSON body: {error}"),
        )
    })
}

// ── Persistence ───────────────────────────────────────────────────

async fn load_policy(
    pg: &PgPool,
    tenant_id: &str,
    application_id: &str,
) -> Result<ApplicationLoginPolicy, sqlx::Error> {
    let row = sqlx::query(
        "SELECT application_id, personal_login_enabled, enterprise_login_enabled, \
                personal_registration_enabled, enterprise_registration_enabled, \
                extensions_json, revision, updated_by, \
                created_at::text AS created_at_text, updated_at::text AS updated_at_text \
         FROM iam_application_login_policy \
         WHERE tenant_id = $1 AND organization_id = '0' AND application_id = $2 \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(application_id)
    .fetch_optional(pg)
    .await?;
    Ok(match row {
        Some(row) => policy_from_row(&row),
        None => ApplicationLoginPolicy::deployment_default(application_id),
    })
}

fn policy_from_row(row: &sqlx::postgres::PgRow) -> ApplicationLoginPolicy {
    let extensions: SqlxJson<Value> = row
        .try_get("extensions_json")
        .unwrap_or_else(|_| SqlxJson(json!({})));
    ApplicationLoginPolicy {
        application_id: row
            .try_get::<String, _>("application_id")
            .unwrap_or_default(),
        personal_login_enabled: row.try_get("personal_login_enabled").unwrap_or(true),
        enterprise_login_enabled: row.try_get("enterprise_login_enabled").unwrap_or(true),
        personal_registration_enabled: row.try_get("personal_registration_enabled").unwrap_or(true),
        enterprise_registration_enabled: row
            .try_get("enterprise_registration_enabled")
            .unwrap_or(true),
        extensions: extensions.0,
        revision: row.try_get::<i64, _>("revision").unwrap_or(0),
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

fn policy_row_to_json(row: &sqlx::postgres::PgRow) -> Value {
    policy_to_json(&policy_from_row(row))
}

fn policy_to_json(policy: &ApplicationLoginPolicy) -> Value {
    json!({
        "applicationId": policy.application_id,
        "personalLoginEnabled": policy.personal_login_enabled,
        "enterpriseLoginEnabled": policy.enterprise_login_enabled,
        "personalRegistrationEnabled": policy.personal_registration_enabled,
        "enterpriseRegistrationEnabled": policy.enterprise_registration_enabled,
        "extensions": policy.extensions,
        "revision": policy.revision,
        "configured": policy.configured,
        "updatedBy": policy.updated_by,
        "updatedAt": policy.updated_at,
    })
}

async fn audit_policy_update(
    ctx: &WebRequestContext,
    pg: &PgPool,
    tenant_id: &str,
    policy: &ApplicationLoginPolicy,
) {
    if let Err(error) = record_audit_event(
        pg,
        tenant_id,
        None,
        actor_user_id_from_context(ctx).as_deref(),
        "iam.application_login_policy.update",
        "iam_application_login_policy",
        Some(&policy.application_id),
        Some(ctx.request_id.0.as_str()),
        "prod",
        json!({
            "personalLoginEnabled": policy.personal_login_enabled,
            "enterpriseLoginEnabled": policy.enterprise_login_enabled,
            "personalRegistrationEnabled": policy.personal_registration_enabled,
            "enterpriseRegistrationEnabled": policy.enterprise_registration_enabled,
            "revision": policy.revision,
        }),
    )
    .await
    {
        tracing::warn!(error = %error, "application login policy audit failed");
    }
}

async fn audit_policy_reset(
    ctx: &WebRequestContext,
    pg: &PgPool,
    tenant_id: &str,
    policy: &ApplicationLoginPolicy,
) {
    if let Err(error) = record_audit_event(
        pg,
        tenant_id,
        None,
        actor_user_id_from_context(ctx).as_deref(),
        "iam.application_login_policy.reset",
        "iam_application_login_policy",
        Some(&policy.application_id),
        Some(ctx.request_id.0.as_str()),
        "prod",
        json!({
            "previousRevision": policy.revision,
            "personalLoginEnabled": policy.personal_login_enabled,
            "enterpriseLoginEnabled": policy.enterprise_login_enabled,
            "personalRegistrationEnabled": policy.personal_registration_enabled,
            "enterpriseRegistrationEnabled": policy.enterprise_registration_enabled,
        }),
    )
    .await
    {
        tracing::warn!(error = %error, "application login policy reset audit failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ApplicationLoginPolicyUpdateRequest {
        ApplicationLoginPolicyUpdateRequest {
            personal_login_enabled: Some(false),
            enterprise_login_enabled: None,
            personal_registration_enabled: None,
            enterprise_registration_enabled: Some(false),
            extensions: Some(json!({ "loginSecurity": { "mfaRequired": true } })),
            expected_revision: None,
        }
    }

    #[test]
    fn merge_changes_only_supplied_fields() {
        let current = ApplicationLoginPolicy::deployment_default("app-one");
        let merged = merge_policy(&current, &request());
        assert!(!merged.personal_login_enabled);
        assert!(merged.enterprise_login_enabled);
        assert!(merged.personal_registration_enabled);
        assert!(!merged.enterprise_registration_enabled);
        assert_eq!(
            merged.extensions["loginSecurity"]["mfaRequired"],
            json!(true)
        );
        assert_eq!(merged.application_id, "app-one");
    }

    #[test]
    fn closing_both_login_channels_is_invalid() {
        let mut policy = ApplicationLoginPolicy::deployment_default("app-one");
        policy.personal_login_enabled = false;
        policy.enterprise_login_enabled = false;
        assert!(validate_policy(&policy).is_err());
        policy.enterprise_login_enabled = true;
        // Reopening one login channel is enough only once registration is
        // aligned with it (personal login stays closed here).
        policy.personal_registration_enabled = false;
        assert!(validate_policy(&policy).is_ok());
        // Closing both registration channels stays valid (invite-only onboarding).
        policy.personal_registration_enabled = false;
        policy.enterprise_registration_enabled = false;
        assert!(validate_policy(&policy).is_ok());
    }

    #[test]
    fn dedicated_mode_registration_must_align_with_login_channels() {
        let mut policy = ApplicationLoginPolicy::deployment_default("app-one");
        policy.personal_login_enabled = false;
        // Personal registration stays open while personal login is closed: the
        // minted accounts could never sign in to this application.
        assert!(validate_policy(&policy).is_err());
        policy.personal_registration_enabled = false;
        assert!(validate_policy(&policy).is_ok());
        // An explicit register-then-convert extension records the exception.
        policy.personal_registration_enabled = true;
        policy.extensions = json!({ "registerThenConvert": true });
        assert!(validate_policy(&policy).is_ok());
    }

    #[test]
    fn deployment_default_opens_every_channel_unconfigured() {
        let policy = ApplicationLoginPolicy::deployment_default("app-one");
        assert!(policy.personal_login_enabled);
        assert!(policy.enterprise_login_enabled);
        assert!(policy.personal_registration_enabled);
        assert!(policy.enterprise_registration_enabled);
        assert!(!policy.configured);
        assert_eq!(policy.revision, 0);
    }

    #[test]
    fn application_id_validation_rejects_blanks_and_separators() {
        assert!(validate_application_id("sdkwork-iam-pc").is_ok());
        assert!(validate_application_id("  app-1 ").is_ok());
        assert!(validate_application_id("").is_err());
        assert!(validate_application_id("a/b").is_err());
        assert!(validate_application_id("a b").is_err());
        assert!(validate_application_id(&"x".repeat(129)).is_err());
    }

    #[test]
    fn reset_expected_revision_query_is_optional_and_non_negative() {
        let mut query = std::collections::HashMap::new();
        assert_eq!(parse_expected_revision_query(&query), Ok(None));
        query.insert("expected_revision".to_owned(), " 0 ".to_owned());
        assert_eq!(parse_expected_revision_query(&query), Ok(Some(0)));
        query.insert("expected_revision".to_owned(), "7".to_owned());
        assert_eq!(parse_expected_revision_query(&query), Ok(Some(7)));
        query.insert("expected_revision".to_owned(), "-1".to_owned());
        assert!(parse_expected_revision_query(&query).is_err());
        query.insert("expected_revision".to_owned(), "not-a-number".to_owned());
        assert!(parse_expected_revision_query(&query).is_err());
    }
}
