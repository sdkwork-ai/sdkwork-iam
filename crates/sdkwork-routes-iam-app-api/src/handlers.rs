use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post},
    Json, Router,
};
use sdkwork_iam_context_service::{
    is_platform_organization_id, LoginScope, PLATFORM_ORGANIZATION_ID,
};
use sdkwork_iam_web_adapter::{
    account_binding_policy_to_json, apply_official_account_login_config, contact_binding_allowed,
    default_account_binding_policy, issue_application_access_credential,
    issued_access_credential_to_json, load_account_binding_policy,
    load_official_account_login_config_for_runtime_app, merge_account_binding_policy,
    oauth_binding_allowed, oauth_login_allowed, validate_enabled_tenant_runtime_app,
    AccessTokenActor, AccountBindingPolicyDocument, AppTokenExchangeError,
    ContactBindingActionKind, OauthBindingActionKind, OfficialAccountLoginConfig,
    UserApplicationTokenRequest,
};
use sdkwork_web_core::{WebEnvironment, WebRequestContext};
use serde_json::{json, Value};
use sqlx::{PgPool, Row};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use crate::{
    contacts::*,
    directory::*,
    login_binding::{self, PendingLoginBinding, SessionPhase},
    oauth_wechat_payment::{
        handle_wechat_payment_oauth_callback, start_wechat_payment_oauth,
        start_wechat_payment_oauth_for_cashier,
    },
    password_session_bridge::PasswordSessionBridgeResult,
    passwords::*,
    responses::*,
    state::*,
    tokens::*,
    utils::*,
    web_bootstrap::*,
};

/// Builds the executable local/private `sdkwork-iam-app-api` router.
///
/// This router is owned by `sdkwork-iam` so product runtimes can compose
/// IAM app-api in embedded mode without duplicating route crates.
pub(crate) async fn build_sdkwork_iam_app_api_router() -> Result<Router, String> {
    LocalIamState::from_env()
        .await
        .map(build_sdkwork_iam_app_api_router_with_state)
}

pub(crate) async fn build_sdkwork_iam_app_api_router_with_web_resolver<R>(
    resolver: R,
) -> Result<Router, String>
where
    R: sdkwork_web_core::WebRequestContextResolver + Clone + Send + Sync + 'static,
{
    LocalIamState::from_env()
        .await
        .map(|state| build_sdkwork_iam_app_api_router_with_state_and_resolver(state, resolver))
}

pub(crate) async fn build_sdkwork_iam_app_api_router_with_local_directory(
) -> Result<(Router, SdkworkIamLocalIamDirectory), String> {
    let state = LocalIamState::from_env().await?;
    let directory = SdkworkIamLocalIamDirectory {
        state: state.clone(),
    };
    Ok((
        build_sdkwork_iam_app_api_router_with_state(state),
        directory,
    ))
}

pub(crate) async fn build_sdkwork_iam_app_api_router_with_pool(
    pool: sdkwork_database_sqlx::DatabasePool,
) -> Result<Router, String> {
    LocalIamState::from_pool(pool)
        .await
        .map(build_sdkwork_iam_app_api_router_with_state)
}

pub(crate) async fn build_sdkwork_iam_app_api_router_with_initialized_pool(
    pool: sdkwork_database_sqlx::DatabasePool,
) -> Result<Router, String> {
    LocalIamState::from_initialized_pool(pool)
        .await
        .map(build_sdkwork_iam_app_api_router_with_state)
}

/// Builds the IAM App API router from an initialized pool with the product's
/// per-tenant login-credential lifetime policy.
pub(crate) async fn build_sdkwork_iam_app_api_router_with_initialized_pool_and_session_ttl_policy(
    pool: sdkwork_database_sqlx::DatabasePool,
    session_ttl_policy: Arc<dyn SessionTtlPolicy>,
) -> Result<Router, String> {
    LocalIamState::from_initialized_pool_with_session_ttl_policy(pool, Some(session_ttl_policy))
        .await
        .map(build_sdkwork_iam_app_api_router_with_state)
}

/// Builds the IAM App API router from an initialized pool with both product
/// policies: the per-tenant login-credential lifetime and the personal /
/// enterprise account-type policy.
pub(crate) async fn build_sdkwork_iam_app_api_router_with_initialized_pool_and_auth_policies(
    pool: sdkwork_database_sqlx::DatabasePool,
    session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
    account_scope_policy: Option<Arc<dyn crate::state::AccountScopePolicy>>,
) -> Result<Router, String> {
    LocalIamState::from_initialized_pool_with_auth_policies(
        pool,
        session_ttl_policy,
        account_scope_policy,
    )
    .await
    .map(build_sdkwork_iam_app_api_router_with_state)
}

pub(crate) async fn build_sdkwork_iam_app_api_business_router_with_pool(
    pool: sdkwork_database_sqlx::DatabasePool,
) -> Result<Router, String> {
    LocalIamState::from_pool(pool)
        .await
        .map(build_sdkwork_iam_app_api_core_router)
}

pub(crate) async fn build_sdkwork_iam_app_api_business_router_with_initialized_pool(
    pool: sdkwork_database_sqlx::DatabasePool,
) -> Result<Router, String> {
    LocalIamState::from_initialized_pool(pool)
        .await
        .map(build_sdkwork_iam_app_api_core_router)
}

pub(crate) async fn build_sdkwork_iam_app_api_business_router_with_auth_policies(
    pool: sdkwork_database_sqlx::DatabasePool,
    session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
    account_scope_policy: Option<Arc<dyn crate::state::AccountScopePolicy>>,
) -> Result<Router, String> {
    LocalIamState::from_initialized_pool_with_auth_policies(
        pool,
        session_ttl_policy,
        account_scope_policy,
    )
    .await
    .map(build_sdkwork_iam_app_api_core_router)
}

/// OAuth device-authorization (QR login) routes owned by IAM app-api.
pub fn oauth_device_authorization_routes() -> Router<LocalIamState> {
    Router::new()
        .route(
            "/app/v3/api/oauth/device_authorizations",
            post(create_oauth_device_authorization),
        )
        .route(
            "/app/v3/api/oauth/device_authorizations/{device_authorization_id}",
            get(retrieve_oauth_device_authorization),
        )
        .route(
            "/app/v3/api/oauth/device_authorizations/{device_authorization_id}/scans",
            post(create_oauth_device_authorization_scan),
        )
        .route(
            "/app/v3/api/oauth/device_authorizations/{device_authorization_id}/password_completions",
            post(create_oauth_device_authorization_password_completion),
        )
        .route(
            "/app/v3/api/oauth/device_authorizations/{device_authorization_id}/session_exchanges",
            post(create_oauth_device_authorization_session_exchange),
        )
        .route(
            "/app/v3/api/oauth/device_authorizations/{device_authorization_id}/session_completions",
            post(create_oauth_device_authorization_session_completion),
        )
}

fn build_sdkwork_iam_app_api_router_with_state(state: LocalIamState) -> Router {
    wrap_router_with_web_framework(&state, build_sdkwork_iam_app_api_core_router(state.clone()))
}

fn build_sdkwork_iam_app_api_router_with_state_and_resolver<R>(
    state: LocalIamState,
    resolver: R,
) -> Router
where
    R: sdkwork_web_core::WebRequestContextResolver + Clone + Send + Sync + 'static,
{
    wrap_router_with_web_framework_resolver(build_sdkwork_iam_app_api_core_router(state), resolver)
}

fn build_sdkwork_iam_app_api_core_router(state: LocalIamState) -> Router {
    Router::new()
        .route("/app/v3/api/auth/sessions", post(create_session))
        .route(
            "/app/v3/api/auth/sessions/login_context_selection",
            post(create_session_login_context_selection),
        )
        .route(
            "/app/v3/api/auth/sessions/organization_selection",
            post(create_session_organization_selection),
        )
        .route(
            "/app/v3/api/auth/sessions/current",
            delete(delete_current_session)
                .get(retrieve_current_session)
                .patch(update_current_session),
        )
        .route(
            "/app/v3/api/auth/sessions/current/logout",
            post(logout_current_session),
        )
        .route("/app/v3/api/auth/sessions/refresh", post(refresh_session))
        .route(
            "/app/v3/api/iam/app_access_tokens",
            post(create_app_access_token),
        )
        .route("/app/v3/api/auth/registrations", post(create_registration))
        .route(
            "/app/v3/api/auth/password_reset_requests",
            post(create_password_reset_request),
        )
        .route(
            "/app/v3/api/auth/verification_code_requests",
            post(create_verification_code_request),
        )
        .route(
            "/app/v3/api/auth/binding_sessions/verification_code_requests",
            post(create_login_binding_verification_code_request),
        )
        .route(
            "/app/v3/api/auth/binding_sessions",
            post(complete_login_binding_session),
        )
        .route(
            "/app/v3/api/auth/password_resets",
            post(create_password_reset),
        )
        .route("/app/v3/api/oauth/providers", get(list_oauth_providers))
        .route(
            "/app/v3/api/oauth/scan_login_modes",
            get(list_scan_login_modes),
        )
        .route(
            "/app/v3/api/oauth/login_follow_qr",
            get(get_login_follow_qr),
        )
        .route(
            "/app/v3/api/oauth/authorization_urls",
            post(create_oauth_authorization_url),
        )
        .merge(oauth_device_authorization_routes())
        .route(
            "/app/v3/api/oauth/callbacks/{provider_code}",
            get(handle_oauth_callback_get).post(handle_oauth_callback_post),
        )
        .route(
            "/app/v3/api/oauth/wechat/payment/start",
            get(start_wechat_payment_oauth),
        )
        .route(
            "/app/v3/api/oauth/wechat/payment/cashier/start",
            get(start_wechat_payment_oauth_for_cashier),
        )
        .route(
            "/app/v3/api/oauth/wechat/payment/callback",
            get(handle_wechat_payment_oauth_callback),
        )
        .route(
            "/app/v3/api/oauth/mini_program_sessions",
            post(create_oauth_mini_program_session),
        )
        .route("/app/v3/api/oauth/sessions", post(create_oauth_session))
        .route(
            "/app/v3/api/oauth/phone_binding_sessions",
            post(create_oauth_phone_binding_session),
        )
        .route(
            "/app/v3/api/oauth/phone_binding_sessions/verification_code_requests",
            post(create_oauth_phone_binding_verification_code_request),
        )
        .route(
            "/app/v3/api/oauth/account_links",
            get(list_oauth_account_links),
        )
        .route(
            "/app/v3/api/oauth/account_links/{account_link_id}",
            delete(delete_oauth_account_link),
        )
        .route("/app/v3/api/oauth/grants", get(list_oauth_grants))
        .route(
            "/app/v3/api/oauth/grants/{grant_id}",
            delete(delete_oauth_grant),
        )
        .route(
            "/app/v3/api/oauth/authorizations",
            post(create_oauth_authorization),
        )
        .route(
            "/app/v3/api/oauth/authorizations/{authorization_state_id}/completions",
            post(complete_oauth_authorization),
        )
        .route(
            "/app/v3/api/oauth/session_exchanges",
            post(create_oauth_session_exchange),
        )
        .route(
            "/app/v3/api/iam/users/current",
            get(retrieve_current_user).patch(update_current_user),
        )
        .route(
            "/app/v3/api/iam/users/current/password",
            patch(update_current_user_password),
        )
        .route(
            "/app/v3/api/iam/users/current/email_bindings",
            post(create_current_user_email_binding).delete(delete_current_user_email_binding),
        )
        .route(
            "/app/v3/api/iam/users/current/phone_bindings",
            post(create_current_user_phone_binding).delete(delete_current_user_phone_binding),
        )
        .route("/app/v3/api/iam/organizations", get(list_organizations))
        .route(
            "/app/v3/api/iam/organizations/tree",
            get(retrieve_organization_tree),
        )
        .route(
            "/app/v3/api/iam/organizations/{organization_id}/members",
            get(list_organization_members),
        )
        .route(
            "/app/v3/api/iam/organization_memberships",
            get(list_organization_memberships),
        )
        .route("/app/v3/api/iam/departments", get(list_departments))
        .route(
            "/app/v3/api/iam/departments/tree",
            get(retrieve_department_tree),
        )
        .route(
            "/app/v3/api/iam/department_assignments",
            get(list_department_assignments),
        )
        .route("/app/v3/api/iam/positions", get(list_positions))
        .route(
            "/app/v3/api/iam/position_assignments",
            get(list_position_assignments),
        )
        .route("/app/v3/api/iam/role_bindings", get(list_role_bindings))
        .merge(crate::persona::persona_routes())
        .merge(crate::official_accounts::official_account_routes())
        // Self-service enterprise (company) certification: the applicant half of
        // the organization verification flow. The operator half lives in the
        // backend-api surface and writes the same tables.
        .merge(crate::enterprise_certification::enterprise_certification_routes())
        // Invite program: policy lookup, code validation and acceptance, and the
        // signed-in invite center. The admin half lives in the backend-api
        // surface and writes the same tables through the same domain service.
        .merge(crate::invite::invite_routes())
        .route("/app/v3/api/system/iam/runtime", get(retrieve_runtime))
        .route(
            "/app/v3/api/system/iam/verification_policy",
            get(retrieve_verification_policy),
        )
        .route(
            "/app/v3/api/system/iam/account_binding_policy",
            get(retrieve_account_binding_policy),
        )
        .with_state(state.clone())
        .layer(axum::middleware::from_fn_with_state(
            state,
            apply_oauth_target_policy_context,
        ))
}

pub(crate) fn postgres_pool_or_error(state: &LocalIamState) -> Result<&PgPool, Response> {
    state.pool.as_postgres().ok_or_else(|| {
        appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_database_unavailable",
            "local IAM app-api requires a PostgreSQL database pool",
        )
    })
}

/// Resolves the OAuth relying party carried by a hosted credential-entry
/// request. The page's bootstrap credential still names Cloud Router, so the
/// account-scope and SSO checks must be told which application is being
/// authorized. The original anchor is stashed in the request principal so the
/// resulting browser session keeps its host application binding.
async fn apply_oauth_target_policy_context(
    State(state): State<LocalIamState>,
    mut request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let path = request.uri().path();
    if !path.starts_with("/app/v3/api/auth/")
        && !path.starts_with("/app/v3/api/oauth/")
        && path != "/app/v3/api/system/iam/verification_policy"
    {
        return next.run(request).await;
    }
    let Ok(Query(query)) = Query::<HashMap<String, String>>::try_from_uri(request.uri()) else {
        return next.run(request).await;
    };
    let Some(client_id) = query
        .get("oauth_client_id")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
    else {
        return next.run(request).await;
    };
    let Some(mut ctx) = request.extensions().get::<WebRequestContext>().cloned() else {
        return next.run(request).await;
    };
    let Some(tenant_id) = ctx
        .tenant_id()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
    else {
        return next.run(request).await;
    };
    let Some(pg) = state.pool.as_postgres() else {
        // SQLite embedded deployments do not carry per-application policy
        // rows; keep their existing deployment-policy behavior.
        return next.run(request).await;
    };
    let client = match sdkwork_iam_web_adapter::resolve_relying_party_client(
        pg,
        &client_id,
        Some(&tenant_id),
    )
    .await
    {
        Ok(client) => client,
        Err(error) => {
            return appbase_error(StatusCode::BAD_REQUEST, "iam_oauth_client_invalid", &error)
        }
    };
    let Some(target_app_id) = client
        .deploy_application_id
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    else {
        return next.run(request).await;
    };
    let host_app_id = ctx
        .principal
        .as_ref()
        .map(|principal| principal.app_id().trim().to_owned())
        .filter(|value| !value.is_empty());
    let Some(host_app_id) = host_app_id else {
        return next.run(request).await;
    };
    if let Some(principal) = ctx.principal.as_mut() {
        principal.app.workspace_id = Some(oauth_host_app_workspace_value(&host_app_id));
        principal.app.app_id = target_app_id;
    }
    request.extensions_mut().insert(ctx);
    next.run(request).await
}

async fn effective_account_binding_policy(
    state: &LocalIamState,
    pg: &PgPool,
    tenant_id: Option<&str>,
) -> AccountBindingPolicyDocument {
    let stored = if let Some(tenant_id) = tenant_id.filter(|value| !value.is_empty()) {
        load_account_binding_policy(pg, tenant_id)
            .await
            .unwrap_or_else(|_| default_account_binding_policy())
    } else {
        default_account_binding_policy()
    };
    merge_account_binding_policy(stored, &state.config.account_binding_policy_overrides())
}

async fn effective_public_account_binding_policy(
    state: &LocalIamState,
    pg: &PgPool,
    tenant_id: Option<&str>,
) -> AccountBindingPolicyDocument {
    // No tenant in the verified credential means no tenant policy: never
    // guess a tenant for a public policy read (IAM_SPEC section 5.1).
    effective_account_binding_policy(state, pg, tenant_id).await
}

/// The Deploy lifecycle environment of the application behind the request.
///
/// Access tokens carry the environment they were issued for; the App Center
/// binding is keyed by the same lifecycle value, so login policy resolution must
/// use it instead of guessing from the IAM process environment.
fn request_runtime_environment(ctx: &WebRequestContext) -> Option<&'static str> {
    let environment = &ctx.principal.as_ref()?.app.environment;
    Some(match environment {
        WebEnvironment::Dev => "development",
        WebEnvironment::Test => "test",
        WebEnvironment::Prod => "production",
    })
}

/// Resolve the environment-scoped application SSO login entry advertised by
/// `iam.runtime.retrieve`. The database row is optional and means LOCAL; a
/// present but unreadable or no-longer-matching binding means UNAVAILABLE.
async fn resolve_runtime_login_entry(
    pg: &PgPool,
    tenant_id: &str,
    app_id: &str,
    environment: &str,
) -> Value {
    let unavailable = || json!({ "state": "UNAVAILABLE" });
    let row = match sqlx::query(
        "SELECT sso_login_enabled, sso_login_origin, sso_authority_id, \
                sso_authority_revision, revision \
         FROM iam_application_sso_login_policy \
         WHERE tenant_id = $1 AND organization_id = '0' AND application_id = $2 \
           AND environment = $3 LIMIT 1",
    )
    .bind(tenant_id)
    .bind(app_id)
    .bind(environment)
    .fetch_optional(pg)
    .await
    {
        Ok(row) => row,
        Err(error) => {
            tracing::warn!(%error, "runtime SSO login policy read failed");
            return unavailable();
        }
    };
    let Some(row) = row else {
        return json!({ "state": "LOCAL", "policyRevision": "0" });
    };
    let enabled = row.try_get::<bool, _>("sso_login_enabled").unwrap_or(false);
    let revision = row.try_get::<i64, _>("revision").unwrap_or(0);
    let policy_revision = revision.to_string();
    if !enabled {
        return json!({ "state": "LOCAL", "policyRevision": policy_revision });
    }
    let Ok(Some(origin)) = row.try_get::<Option<String>, _>("sso_login_origin") else {
        return unavailable();
    };
    let Some(origin) = canonical_runtime_origin(origin) else {
        return unavailable();
    };
    let Ok(Some(authority_id)) = row.try_get::<Option<String>, _>("sso_authority_id") else {
        return unavailable();
    };
    let Ok(Some(authority_revision)) = row.try_get::<Option<i64>, _>("sso_authority_revision")
    else {
        return unavailable();
    };
    let rows = match sqlx::query(
        "SELECT i.id AS integration_id, i.version AS integration_version, i.environment, \
                COALESCE(NULLIF(c.issuer_override, ''), NULLIF(cat.issuer, ''), \
                         NULLIF(c.authorization_endpoint_override, ''), \
                         NULLIF(cat.authorization_endpoint, '')) AS issuer_or_endpoint \
         FROM iam_oauth_integration i \
         JOIN iam_oauth_client c ON c.integration_id = i.id AND c.tenant_id = i.tenant_id \
              AND c.organization_id = '0' AND c.enabled = 1 AND c.status = 'active' \
         JOIN iam_oauth_provider_catalog cat ON cat.id = i.provider_catalog_id \
         WHERE i.tenant_id = $1 AND i.organization_id = '0' AND i.app_id = $2 \
           AND i.provider_code = 'sdkwork' AND i.enabled = 1 AND i.status = 'active'",
    )
    .bind(tenant_id)
    .bind(app_id)
    .fetch_all(pg)
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!(%error, "runtime SSO authority lookup failed");
            return unavailable();
        }
    };
    let mut candidates: Vec<(String, i64, Option<String>)> = Vec::new();
    for row in rows {
        let Ok(integration_id) = row.try_get::<String, _>("integration_id") else {
            return unavailable();
        };
        let Ok(integration_version) = row.try_get::<i64, _>("integration_version") else {
            return unavailable();
        };
        let Ok(row_environment) = row.try_get::<String, _>("environment") else {
            return unavailable();
        };
        let Ok(issuer) = row.try_get::<Option<String>, _>("issuer_or_endpoint") else {
            return unavailable();
        };
        if sdkwork_iam_web_adapter::canonical_environment_key(&row_environment) != environment {
            continue;
        }
        let candidate = issuer.as_deref().and_then(runtime_issuer_origin);
        let entry = (integration_id, integration_version, candidate);
        if !candidates.contains(&entry) {
            candidates.push(entry);
        }
    }
    if candidates.len() != 1 {
        return unavailable();
    }
    let Some((matched_id, matched_revision, matched_origin)) = candidates.pop() else {
        return unavailable();
    };
    let Some(matched_origin) = matched_origin else {
        return unavailable();
    };
    if matched_origin != origin {
        return unavailable();
    }
    if matched_id != authority_id || matched_revision != authority_revision {
        return unavailable();
    }
    json!({
        "state": "SSO",
        "policyRevision": policy_revision,
        "ssoAuthorityId": matched_id,
        "ssoAuthorityRevision": matched_revision.to_string(),
        "ssoLoginOrigin": matched_origin,
    })
}

/// Refuse a non-SSO interactive login while this application/environment is in
/// SSO mode. The SSO provider exchange itself uses `provider=sdkwork` and is
/// deliberately allowed through this gate.
async fn enforce_sso_login_entry(
    state: &LocalIamState,
    ctx: &WebRequestContext,
) -> Option<Response> {
    let tenant_id = ctx.tenant_id().filter(|value| !value.is_empty())?;
    let app_id = ctx.app_id().filter(|value| !value.is_empty())?;
    let environment = request_runtime_environment(ctx)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            sdkwork_iam_web_adapter::canonical_environment_key(&state.config.environment)
        });
    let pg = match postgres_pool_or_error(state) {
        Ok(pg) => pg,
        Err(response) => return Some(response),
    };
    let entry = resolve_runtime_login_entry(pg, tenant_id, app_id, &environment).await;
    match entry.get("state").and_then(Value::as_str) {
        Some("SSO") => Some(appbase_error(
            StatusCode::FORBIDDEN,
            "iam_sso_login_required",
            "SSO login is required for this application",
        )),
        Some("UNAVAILABLE") => Some(appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_sso_unavailable",
            "SSO login is unavailable; the configured SSO authority could not be validated",
        )),
        _ => None,
    }
}

fn canonical_runtime_origin(raw: String) -> Option<String> {
    let origin = sdkwork_iam_web_adapter::normalize_origin(&raw).ok()?;
    if let Some(host) = origin
        .strip_prefix("https://")
        .and_then(|value| value.strip_suffix(":443"))
    {
        return Some(format!("https://{host}"));
    }
    if let Some(host) = origin
        .strip_prefix("http://")
        .and_then(|value| value.strip_suffix(":80"))
    {
        return Some(format!("http://{host}"));
    }
    Some(origin)
}

fn runtime_issuer_origin(raw: &str) -> Option<String> {
    let value = raw.trim();
    let (scheme, rest) = value.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    canonical_runtime_origin(format!("{scheme}://{authority}"))
}

/// Effective official-account login policy for one runtime application.
///
/// The tenant policy remains the outer gate; the application binding can only
/// narrow it and chooses the scope and association channel for that application.
async fn effective_public_account_binding_policy_for_runtime_app(
    state: &LocalIamState,
    pg: &PgPool,
    tenant_id: Option<&str>,
    runtime_app_id: Option<&str>,
    environment: Option<&str>,
    provider: Option<&str>,
) -> Result<AccountBindingPolicyDocument, String> {
    let resolved_tenant_id = tenant_id
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned);
    let policy = effective_account_binding_policy(state, pg, resolved_tenant_id.as_deref()).await;
    // The application binding configures the official-account entry. Applying
    // it to a Google/GitHub sign-in would let an official-account choice
    // disable that provider's registration or change its association rules.
    if provider.is_some_and(|provider| !provider.eq_ignore_ascii_case("wechat")) {
        return Ok(policy);
    }
    let Some(config) = load_official_account_login_config_for_runtime_app(
        pg,
        resolved_tenant_id
            .as_deref()
            .unwrap_or(LOCAL_EPHEMERAL_SCOPE),
        runtime_app_id,
        environment,
    )
    .await?
    else {
        return Ok(policy);
    };
    Ok(apply_official_account_login_config(policy, &config))
}

/// The configured official-account login policy, if this application bound one.
async fn load_runtime_official_account_login_config(
    pg: &PgPool,
    tenant_id: &str,
    runtime_app_id: &str,
    environment: Option<&str>,
) -> Result<Option<OfficialAccountLoginConfig>, String> {
    load_official_account_login_config_for_runtime_app(
        pg,
        tenant_id,
        Some(runtime_app_id),
        environment,
    )
    .await
}

fn contact_binding_action_for_user(
    user: &LocalIamUser,
    kind: ContactBindingKind,
    unbind: bool,
) -> ContactBindingActionKind {
    if unbind {
        return match kind {
            ContactBindingKind::Email => ContactBindingActionKind::UnbindEmail,
            ContactBindingKind::Phone => ContactBindingActionKind::UnbindPhone,
        };
    }

    match kind {
        ContactBindingKind::Email => {
            if user
                .email
                .as_ref()
                .is_some_and(|value| !crate::is_blank(Some(value)))
            {
                ContactBindingActionKind::ChangeEmail
            } else {
                ContactBindingActionKind::BindEmail
            }
        }
        ContactBindingKind::Phone => {
            if user
                .phone
                .as_ref()
                .is_some_and(|value| !crate::is_blank(Some(value)))
            {
                ContactBindingActionKind::ChangePhone
            } else {
                ContactBindingActionKind::BindPhone
            }
        }
    }
}

/// Rate-limit bucket key derived from a client-supplied continuation token.
///
/// The token is credential material and may contain multi-byte characters, so
/// the key is a hash prefix rather than a byte slice: slicing
/// `len().min(16)` panics when the boundary falls inside a character, and the
/// continuation endpoints are reachable without a session.
fn continuation_rate_limit_bucket(continuation_token: &str) -> String {
    hash_token(continuation_token).chars().take(16).collect()
}

async fn enforce_rate_limit(
    state: &LocalIamState,
    tenant_id: &str,
    bucket: &str,
) -> Option<Response> {
    let scope_tenant_id = if tenant_id.trim().is_empty() {
        LOCAL_EPHEMERAL_SCOPE
    } else {
        tenant_id
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return Some(
            postgres_pool_or_error(&state)
                .err()
                .expect("error response"),
        );
    };
    match crate::ephemeral::check_rate_limit(
        pg,
        scope_tenant_id,
        bucket,
        state.config.rate_limit_max_requests,
        state.config.rate_limit_window_seconds,
    )
    .await
    {
        Ok(true) => None,
        Ok(false) => Some(appbase_error(
            StatusCode::TOO_MANY_REQUESTS,
            "iam_rate_limited",
            "too many requests — try again later",
        )),
        Err(_) => Some(appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            "ephemeral IAM state is temporarily unavailable",
        )),
    }
}

/// Client-address component for anonymous pre-auth rate-limit buckets.
///
/// Public device-authorization calls have no session and no tenant; a single
/// constant bucket let one client exhaust the allowance for every browser on
/// the platform (the observed production `42901` burst). The gateway publishes
/// the verified client address in the forwarded headers; hashing it keeps raw
/// addresses out of ephemeral artifact keys.
fn client_ip_rate_limit_key(headers: &HeaderMap) -> String {
    let address = headers
        .get("x-real-ip")
        .or_else(|| headers.get("x-forwarded-for"))
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match address {
        Some(address) => hash_token(address).chars().take(24).collect(),
        None => "unknown".to_owned(),
    }
}

async fn enforce_ephemeral_rate_limit(state: &LocalIamState, bucket: &str) -> Option<Response> {
    match crate::ephemeral_pool::check_rate_limit(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        bucket,
        state.config.rate_limit_max_requests,
        state.config.rate_limit_window_seconds,
    )
    .await
    {
        Ok(true) => None,
        Ok(false) => Some(appbase_error(
            StatusCode::TOO_MANY_REQUESTS,
            "iam_rate_limited",
            "too many requests — try again later",
        )),
        Err(_) => Some(appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            "ephemeral IAM state is temporarily unavailable",
        )),
    }
}

async fn create_session(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let tenant_id = match require_credential_entry_tenant_id(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    if let Some(response) = enforce_sso_login_entry(&state, &ctx).await {
        return response;
    }
    // Invite-code admission runs before any credential is read, so a scope that
    // requires an invitation cannot be probed for valid passwords or issued
    // sessions by someone who was never invited.
    if let Some(response) = enforce_login_invite_admission(&state, &ctx, &body, tenant_id).await {
        return response;
    }
    // A credential-entry client that omits `grantType` means the default
    // password grant: the platform's hosted login posts `email` + `password`
    // without it, and requiring the field would reject a valid sign-in before
    // the credentials are even read. Unknown explicit values still fail closed.
    let grant_type = resolve_login_grant_type(&body).unwrap_or_else(|| "password".to_string());
    // "Personal vs enterprise" is a policy the product's admin settings own, so
    // a disabled channel is refused before the credentials are read: nobody can
    // probe a closed account type for valid passwords or issue a session.
    let requested_scope = match requested_login_account_scope(&body) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    if let Some(scope) = requested_scope {
        let policy = state
            .account_scope_policy_for_app(tenant_id, ctx.app_id())
            .await;
        if !policy.login_enabled(scope) {
            return account_scope_login_disabled_error(scope);
        }
    }
    match grant_type.as_str() {
        "password" => {
            create_password_login_session(&state, &ctx, &body, &tenant_id, requested_scope).await
        }
        "phone_code" | "email_code" => {
            create_code_login_session(&state, &ctx, &body, &tenant_id, requested_scope).await
        }
        _ => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_unsupported_grant_type",
            "unsupported authentication grant type",
        ),
    }
}

/// Reads the invite code a client attached to a credential-entry request.
///
/// Both `inviteCode` and the legacy `invite_code` spelling are accepted so an
/// older client keeps working during a rollout, and the value is only ever read
/// from the request body — never from a header, which would have to be added to
/// the shared CORS allow-list (`I18N_SPEC.md` §4).
fn request_invite_code(body: &Value) -> Option<&str> {
    body.get("inviteCode")
        .and_then(Value::as_str)
        .or_else(|| body.get("invite_code").and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Reads the account type a credential-entry request targets.
///
/// `loginScope` / `login_scope` is the session-scope vocabulary and
/// `accountType` / `account_type` is the registration vocabulary; both name the
/// same two account types, so either spelling is accepted. An unknown value is
/// rejected instead of being silently treated as "no preference": a client that
/// asks for an account type the server does not understand must not receive a
/// session of a different type.
fn requested_login_account_scope(body: &Value) -> Result<Option<LoginAccountScope>, Response> {
    let Some(raw) = optional_string(body.get("loginScope"))
        .or_else(|| optional_string(body.get("login_scope")))
        .or_else(|| optional_string(body.get("accountType")))
        .or_else(|| optional_string(body.get("account_type")))
    else {
        return Ok(None);
    };
    match LoginAccountScope::parse(&raw) {
        Some(scope) => Ok(Some(scope)),
        None => Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_account_type_invalid",
            "loginScope must be personal or enterprise",
        )),
    }
}

fn account_scope_login_disabled_error(scope: LoginAccountScope) -> Response {
    match scope {
        LoginAccountScope::Personal => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_personal_login_disabled",
            "Personal login is disabled for this application. Sign in with an organization account instead.",
        ),
        LoginAccountScope::Enterprise => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_enterprise_login_disabled",
            "enterprise login is disabled for this deployment",
        ),
    }
}

fn account_scope_registration_disabled_error(scope: LoginAccountScope) -> Response {
    match scope {
        LoginAccountScope::Personal => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_personal_registration_disabled",
            "personal registration is disabled for this deployment",
        ),
        LoginAccountScope::Enterprise => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_enterprise_registration_disabled",
            "enterprise registration is disabled for this deployment",
        ),
    }
}

/// Enforces the invite policy at registration.
///
/// Returns a response when the request must be rejected. When the acceptance
/// itself succeeds, the invitee is bound to the inviter here — before the account
/// exists — so the relation is recorded against the account the registration is
/// about to create and a failing registration cannot leave a dangling reward.
async fn enforce_registration_invite_admission(
    state: &LocalIamState,
    ctx: &WebRequestContext,
    body: &Value,
    tenant_id: &str,
) -> Option<Response> {
    let scope = sdkwork_iam_invite_service::InviteScope::new(
        tenant_id,
        crate::invite_scope::organization_scope(ctx),
    );
    let service = crate::invite::invite_service(state)?;
    match service
        .admit(
            &scope,
            sdkwork_iam_invite_service::AuthSurface::Registration,
            request_invite_code(body),
        )
        .await
    {
        Ok(_) => None,
        Err(error) => Some(crate::invite::invite_error_response(error)),
    }
}

/// Enforces the invite policy at login.
///
/// The check answers "may this request reach the credential check at all". An
/// already-bound user logging in normally is not asked for a code again: the
/// policy gates *admission to the tenant*, and binding already established that.
async fn enforce_login_invite_admission(
    state: &LocalIamState,
    ctx: &WebRequestContext,
    body: &Value,
    tenant_id: &str,
) -> Option<Response> {
    let scope = sdkwork_iam_invite_service::InviteScope::new(
        tenant_id,
        crate::invite_scope::organization_scope(ctx),
    );
    let service = crate::invite::invite_service(state)?;

    // Resolve the policy first: a disabled program must cost one read, not a
    // binding lookup, on every login.
    let policy = match service.policy_for_scope(&scope).await {
        Ok(policy) => policy,
        Err(error) => return Some(crate::invite::invite_error_response(error)),
    };
    if !policy.requires_code(sdkwork_iam_invite_service::AuthSurface::Login) {
        return None;
    }

    let supplied_code = request_invite_code(body);
    // A caller presenting a code is admitted on that code. A caller without one is
    // admitted only if the account is already bound: the binding is the durable
    // proof they were invited.
    if supplied_code.is_some() {
        return match service
            .admit(
                &scope,
                sdkwork_iam_invite_service::AuthSurface::Login,
                supplied_code,
            )
            .await
        {
            Ok(_) => None,
            Err(error) => Some(crate::invite::invite_error_response(error)),
        };
    }

    let account = optional_string(body.get("username"))
        .or_else(|| optional_string(body.get("email")))
        .or_else(|| optional_string(body.get("phone")))
        .or_else(|| optional_string(body.get("account")));
    let Some(account) = account else {
        // No account to look up yet; the credential check will reject it with the
        // documentated missing-account error, which is a better message than an
        // invite error for a request that never named an account.
        return None;
    };
    let Ok(pg) = postgres_pool_or_error(state) else {
        return None;
    };
    let Some(user) = load_user_by_account_global(pg, &account).await else {
        // Unknown account: let the normal authentication path answer with its
        // uniform invalid-credentials response, which must not reveal whether the
        // account exists or whether it is invited.
        return None;
    };
    match service.is_invitee_bound(&scope, &user.id).await {
        Ok(true) => None,
        Ok(false) => Some(crate::invite::invite_error_response(
            sdkwork_iam_invite_service::InviteDomainError::rejected(
                sdkwork_iam_invite_service::InviteRejectReason::CodeRequired,
            ),
        )),
        Err(error) => Some(crate::invite::invite_error_response(error)),
    }
}

async fn create_password_login_session(
    state: &LocalIamState,
    ctx: &WebRequestContext,
    body: &Value,
    tenant_id: &str,
    requested_scope: Option<LoginAccountScope>,
) -> Response {
    #[cfg(feature = "sqlite")]
    if let Some(sqlite) = state.pool.as_sqlite() {
        let runtime_app_id = match credential_entry_runtime_app_id(ctx) {
            Some(app_id) => app_id,
            None => {
                return appbase_error(
                    StatusCode::UNAUTHORIZED,
                    "iam_credential_entry_app_required",
                    "credential entry app context is required",
                )
            }
        };
        let username = resolve_login_username(body);
        if username.is_empty() {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invalid_login",
                "username, email, or phone is required",
            );
        }
        let Some(password) = read_password(body.get("password")) else {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_password_required",
                "password is required",
            );
        };
        if let Some(response) = enforce_ephemeral_rate_limit(
            state,
            &format!("auth:login:{}", canonical_identity(&username)),
        )
        .await
        {
            return response;
        }
        let session_ttl_seconds = state.session_ttl_seconds(tenant_id).await;
        return match crate::sqlite_sessions::authenticate_password_and_create_session(
            sqlite,
            &state.config,
            tenant_id,
            runtime_app_id,
            &username,
            &password,
            session_ttl_seconds,
            requested_scope,
        )
        .await
        {
            crate::sqlite_sessions::SqlitePasswordSessionOutcome::Authenticated(session) => {
                appbase_ok(session_to_json(&session))
            }
            crate::sqlite_sessions::SqlitePasswordSessionOutcome::AccountLocked => {
                invalid_credentials_error()
            }
            crate::sqlite_sessions::SqlitePasswordSessionOutcome::EnterpriseMembershipRequired => {
                appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_enterprise_membership_required",
                    "This account does not belong to an active organization. Ask an administrator to add you to an organization before signing in to this application.",
                )
            }
            crate::sqlite_sessions::SqlitePasswordSessionOutcome::OrganizationSelectionRequired(
                organizations,
            ) => {
                tracing::warn!(
                    eligible_organizations = organizations.len(),
                    "embedded enterprise login requires an organization selection"
                );
                appbase_error(
                    StatusCode::CONFLICT,
                    "iam_organization_selection_required",
                    "enterprise login requires an organization selection",
                )
            }
            crate::sqlite_sessions::SqlitePasswordSessionOutcome::InvalidCredentials => {
                invalid_credentials_error()
            }
            crate::sqlite_sessions::SqlitePasswordSessionOutcome::Failed(error) => {
                tracing::error!(%error, "SQLite IAM session creation failed");
                appbase_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "iam_session_create_failed",
                    "session creation failed",
                )
            }
        };
    }
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let runtime_app_id = match resolve_credential_entry_runtime_app(pg, ctx, tenant_id).await {
        Ok(app_id) => app_id,
        Err(response) => return response,
    };

    let username = resolve_login_username(body);
    if username.is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invalid_login",
            "username, email, or phone is required",
        );
    }
    let Some(password) = read_password(body.get("password")) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_password_required",
            "password is required",
        );
    };
    if let Some(response) = enforce_rate_limit(
        state,
        tenant_id,
        &format!("auth:login:{}", canonical_identity(&username)),
    )
    .await
    {
        return response;
    }

    match authenticate_password(pg, tenant_id, &username, &password, &state.config).await {
        PasswordAuthenticationOutcome::Authenticated(user) => {
            record_successful_password_login(pg, &state.config, &user, &username).await;
            let device_id = resolve_request_device_id(body);
            create_authenticated_session_response(
                state,
                &user,
                &runtime_app_id,
                ctx.app_id().unwrap_or(&runtime_app_id),
                device_id.as_deref(),
                requested_scope,
                SessionPhase::Login,
            )
            .await
        }
        PasswordAuthenticationOutcome::AccountLocked => invalid_credentials_error(),
        PasswordAuthenticationOutcome::InvalidCredentials => {
            crate::security_events::record_login_failed(
                pg,
                tenant_id,
                &canonical_identity(&username),
                "invalid_credentials",
            )
            .await;
            invalid_credentials_error()
        }
    }
}

async fn create_code_login_session(
    state: &LocalIamState,
    ctx: &WebRequestContext,
    body: &Value,
    tenant_id: &str,
    requested_scope: Option<LoginAccountScope>,
) -> Response {
    let Some(grant_type) = resolve_login_grant_type(body) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_unsupported_grant_type",
            "unsupported authentication grant type",
        );
    };
    let account = resolve_code_login_account(body, &grant_type);
    if account.is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invalid_login",
            "phone or email is required",
        );
    }
    let Some(code) = optional_string(body.get("code")) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_verification_code_required",
            "verification code is required",
        );
    };
    #[cfg(feature = "sqlite")]
    if let Some(sqlite) = state.pool.as_sqlite() {
        let runtime_app_id = match credential_entry_runtime_app_id(ctx) {
            Some(app_id) => app_id,
            None => {
                return appbase_error(
                    StatusCode::UNAUTHORIZED,
                    "iam_credential_entry_app_required",
                    "credential entry app context is required",
                )
            }
        };
        if let Some(response) = enforce_ephemeral_rate_limit(
            state,
            &format!("auth:login:{}", canonical_identity(&account)),
        )
        .await
        {
            return response;
        }
        let session_ttl_seconds = state.session_ttl_seconds(tenant_id).await;
        return match crate::sqlite_sessions::authenticate_code_and_create_session(
            sqlite,
            &state.config,
            tenant_id,
            runtime_app_id,
            &account,
            &code,
            &grant_type,
            session_ttl_seconds,
            requested_scope,
        )
        .await
        {
            crate::sqlite_sessions::SqliteCodeSessionOutcome::Authenticated(session) => {
                appbase_ok(session_to_json(&session))
            }
            crate::sqlite_sessions::SqliteCodeSessionOutcome::InvalidCredentials => {
                invalid_credentials_error()
            }
            crate::sqlite_sessions::SqliteCodeSessionOutcome::EnterpriseMembershipRequired => {
                appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_enterprise_membership_required",
                    "This account does not belong to an active organization. Ask an administrator to add you to an organization before signing in to this application.",
                )
            }
            crate::sqlite_sessions::SqliteCodeSessionOutcome::OrganizationSelectionRequired(
                organizations,
            ) => {
                tracing::warn!(
                    eligible_organizations = organizations.len(),
                    "embedded enterprise login requires an organization selection"
                );
                appbase_error(
                    StatusCode::CONFLICT,
                    "iam_organization_selection_required",
                    "enterprise login requires an organization selection",
                )
            }
            crate::sqlite_sessions::SqliteCodeSessionOutcome::NotConfigured => appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_code_login_verification_unavailable",
                "verification code login is not configured",
            ),
            crate::sqlite_sessions::SqliteCodeSessionOutcome::Failed(error) => appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_session_create_failed",
                &error,
            ),
        };
    }
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let runtime_app_id = match resolve_credential_entry_runtime_app(pg, ctx, tenant_id).await {
        Ok(app_id) => app_id,
        Err(response) => return response,
    };
    if let Some(response) = enforce_rate_limit(
        state,
        tenant_id,
        &format!("auth:login:{}", canonical_identity(&account)),
    )
    .await
    {
        return response;
    }
    let Some(user) = load_user_by_account(pg, tenant_id, &account).await else {
        return invalid_credentials_error();
    };
    if !code_login_contact_verified(&user, &account, &grant_type) {
        return invalid_credentials_error();
    }
    if let Err(error) = verify_code_login(pg, &state.config, &user, &account, &code).await {
        return match error {
            CodeLoginVerificationError::InvalidChallenge => invalid_credentials_error(),
            CodeLoginVerificationError::NotConfigured => appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_code_login_verification_unavailable",
                "verification code login is not configured",
            ),
            CodeLoginVerificationError::Storage(error) => {
                tracing::error!(%error, "code login verification storage failed");
                appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_code_login_verification_unavailable",
                    "verification code login is temporarily unavailable",
                )
            }
        };
    }
    crate::security_events::record_login_success(
        pg,
        &user.tenant_id,
        &user.id,
        &canonical_identity(&account),
        &grant_type,
    )
    .await;
    crate::audit_events::record_login_success(
        pg,
        &state.config,
        &user.tenant_id,
        &user.id,
        &canonical_identity(&account),
        &grant_type,
    )
    .await;
    let device_id = resolve_request_device_id(body);
    create_authenticated_session_response(
        state,
        &user,
        &runtime_app_id,
        ctx.app_id().unwrap_or(&runtime_app_id),
        device_id.as_deref(),
        requested_scope,
        SessionPhase::Login,
    )
    .await
}

/// Reads the pending login-binding continuation token from a request body.
fn login_binding_token(body: &Value) -> Option<String> {
    optional_string(body.get("continuationToken"))
        .or_else(|| optional_string(body.get("continuation_token")))
        .or_else(|| optional_string(body.get("bindingContinuationToken")))
        .or_else(|| optional_string(body.get("binding_continuation_token")))
}

/// Contact channel carried by a login-binding request (`phone` or `email`).
fn login_binding_contact_channel(body: &Value) -> Option<&'static str> {
    let raw = optional_string(body.get("channel"))
        .or_else(|| optional_string(body.get("verifyType")))
        .or_else(|| optional_string(body.get("verify_type")))?;
    match raw.trim().to_ascii_lowercase().as_str() {
        "phone" | "sms" => Some("phone"),
        "email" => Some("email"),
        _ => None,
    }
}

fn login_binding_contact_kind(channel: &str) -> Option<ContactBindingKind> {
    match channel {
        "phone" => Some(ContactBindingKind::Phone),
        "email" => Some(ContactBindingKind::Email),
        _ => None,
    }
}

fn login_binding_contact_target(body: &Value, channel: &str) -> Option<String> {
    let key = match channel {
        "phone" => "phone",
        "email" => "email",
        _ => return None,
    };
    optional_string(body.get(key))
        .or_else(|| optional_string(body.get("target")))
        .or_else(|| optional_string(body.get("account")))
}

fn login_binding_error_response(status: StatusCode, code: &str, message: &str) -> Response {
    appbase_error(status, code, message)
}

/// Issues the verification code for a pending login/registration binding
/// challenge. The continuation token authorizes the request; no session is
/// required (or accepted).
async fn create_login_binding_verification_code_request(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let Some(token) = login_binding_token(&body) else {
        return login_binding_error_response(
            StatusCode::BAD_REQUEST,
            "iam_login_binding_token_required",
            "login binding continuation token is required",
        );
    };
    let Some(channel) = login_binding_contact_channel(&body) else {
        return login_binding_error_response(
            StatusCode::BAD_REQUEST,
            "iam_login_binding_channel_invalid",
            "channel must be phone or email for this endpoint",
        );
    };
    let Some(kind) = login_binding_contact_kind(channel) else {
        return login_binding_error_response(
            StatusCode::BAD_REQUEST,
            "iam_login_binding_channel_invalid",
            "channel must be phone or email for this endpoint",
        );
    };
    let Some(raw_target) = login_binding_contact_target(&body, channel) else {
        return login_binding_error_response(
            StatusCode::BAD_REQUEST,
            if channel == "phone" {
                "iam_phone_required"
            } else {
                "iam_email_required"
            },
            "contact target is required",
        );
    };
    let normalized_target = match normalize_contact_target(kind, &raw_target) {
        Ok(value) => value,
        Err(error) => {
            return login_binding_error_response(
                StatusCode::BAD_REQUEST,
                if channel == "phone" {
                    "iam_phone_invalid"
                } else {
                    "iam_email_invalid"
                },
                &error,
            );
        }
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let ticket = match login_binding::load_ticket(pg, &token).await {
        Ok(Some(ticket)) => ticket,
        Ok(None) => {
            return login_binding_error_response(
                StatusCode::UNAUTHORIZED,
                "iam_login_binding_invalid",
                "invalid or expired login binding continuation",
            );
        }
        Err(error) => {
            return login_binding_error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    };
    if let Some(request_tenant) = ctx.tenant_id().filter(|value| !value.trim().is_empty()) {
        if request_tenant != ticket.tenant_id {
            return login_binding_error_response(
                StatusCode::UNAUTHORIZED,
                "iam_login_binding_invalid",
                "invalid or expired login binding continuation",
            );
        }
    }
    if let Some(response) = enforce_rate_limit(
        &state,
        &ticket.tenant_id,
        &format!(
            "auth:login_binding:code:{}:{}",
            channel,
            canonical_identity(&normalized_target)
        ),
    )
    .await
    {
        return response;
    }
    if let Some(response) = enforce_rate_limit(
        &state,
        &ticket.tenant_id,
        &format!(
            "auth:login_binding:code:{}:ip:{}",
            channel,
            client_ip_rate_limit_key(&headers)
        ),
    )
    .await
    {
        return response;
    }

    let user = match load_user_by_id(pg, &ticket.tenant_id, &ticket.user_id).await {
        Ok(Some(user)) => user,
        Ok(None) => {
            return login_binding_error_response(
                StatusCode::UNAUTHORIZED,
                "iam_login_binding_account_unavailable",
                "the account for this binding is no longer available",
            );
        }
        Err(error) => {
            return login_binding_error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_login_binding_unavailable",
                &error,
            );
        }
    };
    let policy = effective_account_binding_policy(&state, pg, Some(&ticket.tenant_id)).await;
    let evaluation =
        match login_binding::evaluate_login_binding(pg, &policy, &user, ticket.phase).await {
            Ok(evaluation) => evaluation,
            Err(error) => {
                return login_binding_error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_login_binding_unavailable",
                    &error,
                );
            }
        };
    if !evaluation
        .required_channels
        .iter()
        .any(|item| item == channel)
        || !evaluation
            .missing_channels
            .iter()
            .any(|item| item == channel)
    {
        return login_binding_error_response(
            StatusCode::CONFLICT,
            "iam_login_binding_not_required",
            "this binding channel is no longer required for the account",
        );
    }

    let fixed_allowed = fixed_verification_code_allowed(&state.config);
    let can_fixed = fixed_allowed && state.config.dev_fixed_verify_code.is_some();
    let messaging_usable = sdkwork_iam_web_adapter::messaging_verification_usable(
        pg,
        &ticket.tenant_id,
        "0",
        fixed_allowed,
    )
    .await;
    if !messaging_usable && !can_fixed {
        return login_binding_error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_verification_unavailable",
            "verification code delivery is not configured for this environment",
        );
    }
    let code = if can_fixed {
        state
            .config
            .dev_fixed_verify_code
            .clone()
            .unwrap_or_else(generate_verification_code)
    } else {
        generate_verification_code()
    };
    let (scene, delivery_channel) = match kind {
        ContactBindingKind::Phone => (
            sdkwork_iam_web_adapter::MESSAGING_VERIFICATION_SCENE_BIND_PHONE,
            "sms",
        ),
        ContactBindingKind::Email => (
            sdkwork_iam_web_adapter::MESSAGING_VERIFICATION_SCENE_BIND_EMAIL,
            "email",
        ),
    };
    let mut expires_at = None;
    let mut code_id = None;
    if messaging_usable {
        match sdkwork_iam_web_adapter::issue_messaging_verification_challenge(
            pg,
            &sdkwork_iam_web_adapter::MessagingVerificationIssueRequest {
                tenant_id: &ticket.tenant_id,
                organization_id: "0",
                scene_code: scene,
                channel: delivery_channel,
                target: &normalized_target,
                code: &code,
            },
        )
        .await
        {
            Ok(issued) => {
                expires_at = Some(issued.expires_at);
                code_id = Some(issued.challenge_id);
            }
            Err(error) => {
                tracing::error!(%error, "issue login binding verification challenge failed");
                return login_binding_error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_verification_unavailable",
                    "verification code issuance is temporarily unavailable",
                );
            }
        }
    }
    let mut ticket = ticket;
    ticket
        .requested_targets
        .insert(channel.to_owned(), normalized_target.clone());
    if let Err(error) = login_binding::persist_ticket(pg, &token, &ticket).await {
        return login_binding_error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            &error,
        );
    }
    let mut payload = serde_json::Map::new();
    payload.insert("accepted".to_string(), json!(true));
    payload.insert("scene".to_string(), json!(scene));
    payload.insert("channel".to_string(), json!(channel));
    payload.insert("deliveryChannel".to_string(), json!(delivery_channel));
    if let Some(expires_at) = expires_at {
        payload.insert("expiresAt".to_string(), json!(expires_at));
    }
    if let Some(code_id) = code_id {
        payload.insert("codeId".to_string(), json!(code_id));
    }
    if fixed_allowed {
        payload.insert("devCode".to_string(), json!(code));
    }
    appbase_ok(Value::Object(payload))
}

/// Continues a session after a binding step succeeded.
///
/// The normal session factory runs again: remaining required bindings,
/// account-type policy and multi-organization selection are still decided by
/// the same authority. For a QR-login completion the resulting session or
/// challenge is written back onto the QR session exactly like the other QR
/// completion paths.
async fn finish_login_binding_session(
    state: &LocalIamState,
    ticket: PendingLoginBinding,
    user: &LocalIamUser,
) -> Response {
    if ticket.tenant_id != user.tenant_id || ticket.user_id != user.id {
        return login_binding_error_response(
            StatusCode::UNAUTHORIZED,
            "iam_login_binding_invalid",
            "invalid or expired login binding continuation",
        );
    }
    finish_authenticated_session_for_surface(
        state,
        user,
        ticket.qr_session_key.as_deref(),
        &ticket.runtime_app_id,
        &ticket.policy_app_id,
        ticket.device_id.as_deref(),
        ticket.requested_scope,
        ticket.phase,
    )
    .await
}

/// Wire status for a QR session that is waiting on a credential continuation.
fn qr_challenge_status(challenge: &Value) -> &'static str {
    match challenge.get("challengeType").and_then(Value::as_str) {
        Some("LOGIN_BINDING_REQUIRED") => "login_binding_required",
        Some("OAUTH_PHONE_BINDING_REQUIRED" | "OAUTH_EMAIL_BINDING_REQUIRED") => {
            "oauth_contact_binding_required"
        }
        _ => "login_context_selection_required",
    }
}

/// Issues the session (or remaining challenge) for a completed credential step
/// and mirrors the result onto the pending QR session when one is attached.
///
/// The caller that holds the continuation gets the session or challenge
/// directly; the waiting QR poller observes the same outcome through the QR
/// session (and exchanges the completed session with its poll secret).
async fn finish_authenticated_session_for_surface(
    state: &LocalIamState,
    user: &LocalIamUser,
    qr_session_key: Option<&str>,
    runtime_app_id: &str,
    policy_app_id: &str,
    device_id: Option<&str>,
    requested_scope: Option<LoginAccountScope>,
    phase: SessionPhase,
) -> Response {
    match create_authenticated_session_or_challenge(
        state,
        user,
        qr_session_key.map(str::to_owned),
        runtime_app_id,
        policy_app_id,
        device_id,
        requested_scope,
        phase,
    )
    .await
    {
        AuthenticatedSessionOutcome::Session(session) => {
            if let Some(qr_session_key) = qr_session_key {
                let session_for_qr = session.clone();
                match crate::ephemeral_pool::mutate_qr_session(
                    &state.pool,
                    LOCAL_EPHEMERAL_SCOPE,
                    qr_session_key,
                    |qr_session| {
                        qr_session.completed_session = Some(session_for_qr);
                        qr_session.organization_selection = None;
                        qr_session.status = "completed".to_string();
                    },
                )
                .await
                {
                    Ok(Some(_)) => appbase_ok(session_to_json(&session)),
                    Ok(None) => login_binding_error_response(
                        StatusCode::NOT_FOUND,
                        "iam_oauth_device_authorization_not_found",
                        "invalid or expired OAuth device authorization",
                    ),
                    Err(error) => login_binding_error_response(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_ephemeral_unavailable",
                        &error,
                    ),
                }
            } else {
                appbase_ok(session_to_json(&session))
            }
        }
        AuthenticatedSessionOutcome::Challenge(challenge) => {
            if let Some(qr_session_key) = qr_session_key {
                let challenge_for_qr = challenge.clone();
                let challenge_status = qr_challenge_status(&challenge_for_qr);
                match crate::ephemeral_pool::mutate_qr_session(
                    &state.pool,
                    LOCAL_EPHEMERAL_SCOPE,
                    qr_session_key,
                    |qr_session| {
                        qr_session.completed_session = None;
                        qr_session.organization_selection = Some(challenge_for_qr);
                        qr_session.status = challenge_status.to_string();
                    },
                )
                .await
                {
                    Ok(Some(_)) => appbase_ok(challenge),
                    Ok(None) => login_binding_error_response(
                        StatusCode::NOT_FOUND,
                        "iam_oauth_device_authorization_not_found",
                        "invalid or expired OAuth device authorization",
                    ),
                    Err(error) => login_binding_error_response(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_ephemeral_unavailable",
                        &error,
                    ),
                }
            } else {
                appbase_ok(challenge)
            }
        }
        AuthenticatedSessionOutcome::Error(response) => response,
    }
}

async fn release_login_binding_ticket(
    pg: &PgPool,
    token: &str,
    ticket: &PendingLoginBinding,
    reason: Response,
) -> Response {
    if let Err(error) = login_binding::release_ticket(pg, token, ticket).await {
        tracing::warn!(%error, "failed to release rejected login binding ticket");
    }
    reason
}

/// Completes a phone/email binding step for a pending login/registration
/// challenge and continues toward session issuance. The continuation token is
/// single-use; a rejected code returns it to storage so the person can retry.
async fn complete_login_binding_session(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let Some(token) = login_binding_token(&body) else {
        return login_binding_error_response(
            StatusCode::BAD_REQUEST,
            "iam_login_binding_token_required",
            "login binding continuation token is required",
        );
    };
    let Some(channel) = login_binding_contact_channel(&body) else {
        return login_binding_error_response(
            StatusCode::BAD_REQUEST,
            "iam_login_binding_channel_invalid",
            "channel must be phone or email for this endpoint",
        );
    };
    let Some(kind) = login_binding_contact_kind(channel) else {
        return login_binding_error_response(
            StatusCode::BAD_REQUEST,
            "iam_login_binding_channel_invalid",
            "channel must be phone or email for this endpoint",
        );
    };
    let Some(raw_target) = login_binding_contact_target(&body, channel) else {
        return login_binding_error_response(
            StatusCode::BAD_REQUEST,
            if channel == "phone" {
                "iam_phone_required"
            } else {
                "iam_email_required"
            },
            "contact target is required",
        );
    };
    let normalized_target = match normalize_contact_target(kind, &raw_target) {
        Ok(value) => value,
        Err(error) => {
            return login_binding_error_response(
                StatusCode::BAD_REQUEST,
                if channel == "phone" {
                    "iam_phone_invalid"
                } else {
                    "iam_email_invalid"
                },
                &error,
            );
        }
    };
    let Some(code) = optional_string(body.get("verificationCode"))
        .or_else(|| optional_string(body.get("verification_code")))
        .or_else(|| optional_string(body.get("code")))
    else {
        return login_binding_error_response(
            StatusCode::BAD_REQUEST,
            "iam_verification_code_required",
            "verification code is required",
        );
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!(
            "auth:login_binding:complete:{}",
            crate::tokens::hash_token(&token)
        ),
    )
    .await
    {
        return response;
    }
    let taken = match login_binding::take_ticket(pg, &token).await {
        Ok(ticket) => ticket,
        Err(error) => {
            return login_binding_error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    };
    let Some(ticket) = taken else {
        return login_binding_error_response(
            StatusCode::UNAUTHORIZED,
            "iam_login_binding_invalid",
            "invalid or expired login binding continuation",
        );
    };
    if let Some(request_tenant) = ctx.tenant_id().filter(|value| !value.trim().is_empty()) {
        if request_tenant != ticket.tenant_id {
            return release_login_binding_ticket(
                pg,
                &token,
                &ticket,
                login_binding_error_response(
                    StatusCode::UNAUTHORIZED,
                    "iam_login_binding_invalid",
                    "invalid or expired login binding continuation",
                ),
            )
            .await;
        }
    }
    match ticket.requested_targets.get(channel) {
        Some(requested) if requested != &normalized_target => {
            return release_login_binding_ticket(
                pg,
                &token,
                &ticket,
                login_binding_error_response(
                    StatusCode::BAD_REQUEST,
                    "iam_login_binding_target_mismatch",
                    "the verification code was issued for a different contact target",
                ),
            )
            .await;
        }
        None if !fixed_verification_code_allowed(&state.config) => {
            return release_login_binding_ticket(
                pg,
                &token,
                &ticket,
                login_binding_error_response(
                    StatusCode::BAD_REQUEST,
                    "iam_login_binding_code_not_requested",
                    "request a verification code for this contact before completing the binding",
                ),
            )
            .await;
        }
        _ => {}
    }
    let user = match load_user_by_id(pg, &ticket.tenant_id, &ticket.user_id).await {
        Ok(Some(user)) => user,
        Ok(None) => {
            return login_binding_error_response(
                StatusCode::UNAUTHORIZED,
                "iam_login_binding_account_unavailable",
                "the account for this binding is no longer available",
            );
        }
        Err(error) => {
            return login_binding_error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_login_binding_unavailable",
                &error,
            );
        }
    };
    let policy = effective_account_binding_policy(&state, pg, Some(&ticket.tenant_id)).await;
    let evaluation =
        match login_binding::evaluate_login_binding(pg, &policy, &user, ticket.phase).await {
            Ok(evaluation) => evaluation,
            Err(error) => {
                return release_login_binding_ticket(
                    pg,
                    &token,
                    &ticket,
                    login_binding_error_response(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_login_binding_unavailable",
                        &error,
                    ),
                )
                .await;
            }
        };
    if !evaluation
        .required_channels
        .iter()
        .any(|item| item == channel)
        || !evaluation
            .missing_channels
            .iter()
            .any(|item| item == channel)
    {
        return release_login_binding_ticket(
            pg,
            &token,
            &ticket,
            login_binding_error_response(
                StatusCode::CONFLICT,
                "iam_login_binding_not_required",
                "this binding channel is no longer required for the account",
            ),
        )
        .await;
    }

    let bound_user = match bind_contact_for_user(
        pg,
        &state.config,
        &user,
        kind,
        &normalized_target,
        Some(&code),
        true,
    )
    .await
    {
        Ok(user) => user,
        Err(error) => {
            let response = if error.contains("verification code is invalid")
                || error.contains("verification code is required")
            {
                login_binding_error_response(
                    StatusCode::BAD_REQUEST,
                    "iam_verification_code_invalid",
                    &error,
                )
            } else if error.contains("already bound") {
                login_binding_error_response(
                    StatusCode::CONFLICT,
                    "iam_contact_already_bound",
                    &error,
                )
            } else if error.contains("email address is invalid") {
                login_binding_error_response(StatusCode::BAD_REQUEST, "iam_email_invalid", &error)
            } else if error.contains("phone number is invalid") {
                login_binding_error_response(StatusCode::BAD_REQUEST, "iam_phone_invalid", &error)
            } else if error.contains("not configured") {
                login_binding_error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_verification_unavailable",
                    &error,
                )
            } else {
                login_binding_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "iam_contact_bind_failed",
                    &error,
                )
            };
            return release_login_binding_ticket(pg, &token, &ticket, response).await;
        }
    };
    // Reload so the session factory observes the just-verified contact flags
    // from the same row the bind wrote.
    let refreshed = match load_user_by_id(pg, &ticket.tenant_id, &ticket.user_id).await {
        Ok(Some(user)) => user,
        Ok(None) => bound_user,
        Err(_) => bound_user,
    };
    finish_login_binding_session(&state, ticket, &refreshed).await
}

async fn create_session_organization_selection(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let Some(continuation_token) = optional_string(body.get("continuationToken"))
        .or_else(|| optional_string(body.get("continuation_token")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_login_continuation_required",
            "login continuation token is required",
        );
    };
    let Some(organization_id) = optional_string(body.get("organizationId"))
        .or_else(|| optional_string(body.get("organization_id")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_organization_required",
            "organization id is required",
        );
    };
    if is_platform_organization_id(&organization_id) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_organization_invalid",
            "organization id 0 is reserved for platform login; use login context selection with TENANT scope",
        );
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!(
            "auth:org_selection:{}",
            continuation_rate_limit_bucket(&continuation_token)
        ),
    )
    .await
    {
        return response;
    }

    let continuation = match crate::ephemeral::take_login_continuation(
        pg,
        LOCAL_EPHEMERAL_SCOPE,
        &continuation_token,
    )
    .await
    {
        Ok(continuation) => continuation,
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    };
    let Some(continuation) = continuation else {
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_login_continuation_invalid",
            "invalid or expired login continuation",
        );
    };
    if continuation.expire_time < current_millis() {
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_login_continuation_expired",
            "invalid or expired login continuation",
        );
    }
    if continuation.continuation_kind != "organization"
        && continuation.continuation_kind != "login_context"
    {
        return release_rejected_login_continuation(
            pg,
            &continuation_token,
            continuation,
            appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_login_continuation_invalid",
                "invalid login continuation for organization selection",
            ),
        )
        .await;
    }
    // Selecting an organization is an enterprise login. A deployment that
    // switched enterprise login off must refuse the completion, not only hide
    // the option on the login page.
    let policy = state
        .account_scope_policy_for_app(
            &continuation.user.tenant_id,
            Some(continuation.policy_app_id.as_str()),
        )
        .await;
    if !policy.login_enabled(LoginAccountScope::Enterprise) {
        return release_rejected_login_continuation(
            pg,
            &continuation_token,
            continuation,
            appbase_error(
                StatusCode::FORBIDDEN,
                "iam_enterprise_login_disabled",
                "enterprise login is disabled for this deployment",
            ),
        )
        .await;
    }
    if continuation.tenant_id != continuation.user.tenant_id
        || !continuation
            .organization_ids
            .iter()
            .any(|allowed_id| allowed_id == &organization_id)
    {
        return release_rejected_login_continuation(
            pg,
            &continuation_token,
            continuation,
            appbase_error(
                StatusCode::FORBIDDEN,
                "iam_organization_selection_forbidden",
                "selected organization is not allowed for this login",
            ),
        )
        .await;
    }
    match organization_status(pg, &continuation.user.tenant_id, &organization_id)
        .await
        .as_deref()
    {
        Some("active") => {}
        Some(_) => {
            return release_rejected_login_continuation(
                pg,
                &continuation_token,
                continuation,
                appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_login_organization_disabled",
                    "selected organization is disabled",
                ),
            )
            .await;
        }
        None => {
            return release_rejected_login_continuation(
                pg,
                &continuation_token,
                continuation,
                appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_organization_selection_forbidden",
                    "selected organization is no longer available",
                ),
            )
            .await;
        }
    }
    if !has_active_organization_membership(
        pg,
        &continuation.user.tenant_id,
        &organization_id,
        &continuation.user.id,
    )
    .await
    {
        return release_rejected_login_continuation(
            pg,
            &continuation_token,
            continuation,
            appbase_error(
                StatusCode::FORBIDDEN,
                "iam_organization_selection_forbidden",
                "selected organization membership is not active",
            ),
        )
        .await;
    }

    issue_login_continuation_session(
        &state,
        pg,
        &continuation_token,
        continuation,
        Some(organization_id),
    )
    .await
}

async fn create_session_login_context_selection(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let Some(continuation_token) = optional_string(body.get("continuationToken"))
        .or_else(|| optional_string(body.get("continuation_token")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_login_continuation_required",
            "login continuation token is required",
        );
    };
    let login_scope = optional_string(body.get("loginScope"))
        .or_else(|| optional_string(body.get("login_scope")))
        .map(|value| value.to_ascii_uppercase());
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!(
            "auth:login_context:{}",
            continuation_rate_limit_bucket(&continuation_token)
        ),
    )
    .await
    {
        return response;
    }

    let continuation =
        match take_login_continuation_for_context_selection(pg, &continuation_token).await {
            Ok(continuation) => continuation,
            Err(response) => return response,
        };

    // A login-context selection completes the account type the user originally
    // asked for. Refuse a channel the operator switched off even when the
    // continuation itself is still valid.
    let policy = state
        .account_scope_policy_for_app(
            &continuation.user.tenant_id,
            Some(continuation.policy_app_id.as_str()),
        )
        .await;
    match login_scope.as_deref() {
        Some("TENANT") if !policy.login_enabled(LoginAccountScope::Personal) => {
            return release_rejected_login_continuation(
                pg,
                &continuation_token,
                continuation,
                account_scope_login_disabled_error(LoginAccountScope::Personal),
            )
            .await;
        }
        Some("ORGANIZATION") if !policy.login_enabled(LoginAccountScope::Enterprise) => {
            return release_rejected_login_continuation(
                pg,
                &continuation_token,
                continuation,
                account_scope_login_disabled_error(LoginAccountScope::Enterprise),
            )
            .await;
        }
        _ => {}
    }

    let organization_id =
        match resolve_login_context_selection(pg, &continuation, login_scope.as_deref(), &body)
            .await
        {
            Ok(organization_id) => organization_id,
            Err(response) => {
                return release_rejected_login_continuation(
                    pg,
                    &continuation_token,
                    continuation,
                    response,
                )
                .await;
            }
        };

    issue_login_continuation_session(
        &state,
        pg,
        &continuation_token,
        continuation,
        organization_id,
    )
    .await
}

/// Validates one login-context selection against the consumed continuation.
///
/// Split from the handler so a rejection can hand the continuation back to the
/// browser instead of burning the single-use token.
///
/// `organizationId` is only genuinely required when the continuation allows
/// more than one organization: with a single allowed organization the token
/// already fixes the target, so an implicit selection is resolved here instead
/// of failing a login that has nothing to choose.
async fn resolve_login_context_selection(
    pg: &PgPool,
    continuation: &LocalLoginContinuation,
    login_scope: Option<&str>,
    body: &Value,
) -> Result<Option<String>, Response> {
    let organization_id = match login_scope {
        Some("TENANT") => None,
        Some("ORGANIZATION") => {
            let organization_id = optional_string(body.get("organizationId"))
                .or_else(|| optional_string(body.get("organization_id")))
                .or_else(|| sole_allowed_organization_id(&continuation.organization_ids));
            let Some(organization_id) = organization_id else {
                return Err(appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_organization_required",
                    "organization id is required for organization login",
                ));
            };
            if is_platform_organization_id(&organization_id) {
                return Err(appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_organization_invalid",
                    "organization id 0 is reserved for platform login; use login context selection with TENANT scope",
                ));
            }
            if !continuation
                .organization_ids
                .iter()
                .any(|allowed_id| allowed_id == &organization_id)
            {
                return Err(appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_login_context_forbidden",
                    "selected organization is not allowed for this login",
                ));
            }
            match organization_status(pg, &continuation.user.tenant_id, &organization_id)
                .await
                .as_deref()
            {
                Some("active") => {}
                Some(_) => {
                    return Err(appbase_error(
                        StatusCode::FORBIDDEN,
                        "iam_login_organization_disabled",
                        "selected organization is disabled",
                    ));
                }
                None => {
                    return Err(appbase_error(
                        StatusCode::FORBIDDEN,
                        "iam_login_context_forbidden",
                        "selected organization is no longer available",
                    ));
                }
            }
            if !has_active_organization_membership(
                pg,
                &continuation.user.tenant_id,
                &organization_id,
                &continuation.user.id,
            )
            .await
            {
                return Err(appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_login_context_forbidden",
                    "selected organization membership is not active",
                ));
            }
            Some(organization_id)
        }
        _ => {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_login_scope_required",
                "login scope must be TENANT or ORGANIZATION",
            ));
        }
    };

    Ok(organization_id)
}

/// Returns the only organization a continuation allows, when there is exactly one.
///
/// A legacy continuation (minted while a single eligible organization still
/// produced a selection challenge) names exactly one possible target, so the
/// client cannot add information by echoing it. Surfaces that render
/// `organizations[]` but submit an id from their own empty selection state used
/// to get `iam_organization_required` for a login with no actual choice; the
/// token already carries the answer. Multiple allowed organizations still
/// require an explicit choice: picking one here would sign the person into an
/// organization they did not select.
fn sole_allowed_organization_id(organization_ids: &[String]) -> Option<String> {
    match organization_ids {
        [only] => Some(only.clone()),
        _ => None,
    }
}

/// Returns a rejected selection's continuation to storage before answering.
///
/// A storage failure keeps the original rejection body: the user can still
/// restart from credential entry, which is strictly safer than reporting a
/// success that did not happen.
async fn release_rejected_login_continuation(
    pg: &PgPool,
    continuation_token: &str,
    continuation: LocalLoginContinuation,
    response: Response,
) -> Response {
    // The continuation artifact is stored under the ephemeral scope
    // (`LOCAL_EPHEMERAL_SCOPE`), not under the user's tenant: `take_login_continuation`
    // reads and deletes it by that key. Releasing it under
    // `continuation.tenant_id` would write the row back under a DIFFERENT key,
    // so the browser's token would stay gone even though every caller believed
    // it had been handed back. Both sides must use the same scope key.
    let scope = LOCAL_EPHEMERAL_SCOPE;
    if let Err(error) =
        crate::ephemeral::release_login_continuation(pg, scope, continuation_token, &continuation)
            .await
    {
        tracing::warn!(%error, "failed to release rejected login continuation");
    }
    response
}

async fn take_login_continuation_for_context_selection(
    pg: &PgPool,
    continuation_token: &str,
) -> Result<LocalLoginContinuation, Response> {
    let continuation = match crate::ephemeral::take_login_continuation(
        pg,
        LOCAL_EPHEMERAL_SCOPE,
        continuation_token,
    )
    .await
    {
        Ok(continuation) => continuation,
        Err(error) => {
            return Err(appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            ));
        }
    };
    let Some(continuation) = continuation else {
        return Err(appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_login_continuation_invalid",
            "invalid or expired login continuation",
        ));
    };
    // `take_login_continuation` removed the token as it read it. Every rejection
    // below happens AFTER that take, so the token must be handed back: the
    // continuation is the browser's only proof that the password step already
    // succeeded, and a rejected choice ("租户管理" against a mismatched scope, a
    // stale organization id, a tenant mismatch) would otherwise force the user
    // to sign in again from scratch.
    if continuation.expire_time < current_millis() {
        return Err(release_rejected_login_continuation(
            pg,
            continuation_token,
            continuation,
            appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_login_continuation_expired",
                "invalid or expired login continuation",
            ),
        )
        .await);
    }
    if continuation.continuation_kind != "login_context"
        && continuation.continuation_kind != "organization"
    {
        return Err(release_rejected_login_continuation(
            pg,
            continuation_token,
            continuation,
            appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_login_continuation_invalid",
                "invalid login continuation for login context selection",
            ),
        )
        .await);
    }
    if continuation.tenant_id != continuation.user.tenant_id {
        return Err(release_rejected_login_continuation(
            pg,
            continuation_token,
            continuation,
            appbase_error(
                StatusCode::FORBIDDEN,
                "iam_login_context_forbidden",
                "login continuation tenant does not match verified user",
            ),
        )
        .await);
    }
    Ok(continuation)
}

async fn issue_login_continuation_session(
    state: &LocalIamState,
    pg: &PgPool,
    continuation_token: &str,
    continuation: LocalLoginContinuation,
    organization_id: Option<String>,
) -> Response {
    let session_ttl_seconds = state
        .session_ttl_seconds(&continuation.user.tenant_id)
        .await;
    let session = match create_session_record_with_device(
        pg,
        &state.config,
        &continuation.user,
        organization_id,
        continuation.runtime_app_id.as_str(),
        continuation.device_id.as_deref(),
        session_ttl_seconds,
    )
    .await
    {
        Ok(session) => session,
        Err(error) => {
            // Hand the continuation back: a transient issuance failure must
            // not burn the single-use token and strand the user at
            // credential entry with "invalid or expired" on every retry.
            return release_rejected_login_continuation(
                pg,
                continuation_token,
                continuation,
                appbase_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "iam_session_create_failed",
                    "session creation failed",
                ),
            )
            .await;
        }
    };

    if let Some(qr_session_key) = continuation.qr_session_key.clone() {
        let session_for_qr = session.clone();
        if let Err(error) = crate::ephemeral::mutate_qr_session(
            pg,
            LOCAL_EPHEMERAL_SCOPE,
            &qr_session_key,
            |qr_session| {
                qr_session.completed_session = Some(session_for_qr);
                qr_session.organization_selection = None;
                qr_session.status = "completed".to_string();
            },
        )
        .await
        {
            return release_rejected_login_continuation(
                pg,
                continuation_token,
                continuation,
                appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    "ephemeral IAM state is temporarily unavailable",
                ),
            )
            .await;
        }
    }

    record_successful_password_login(
        pg,
        &state.config,
        &continuation.user,
        &continuation.user.username,
    )
    .await;

    appbase_ok(session_to_json(&session))
}

async fn retrieve_current_session(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
) -> Response {
    #[cfg(feature = "sqlite")]
    if let Some(sqlite) = state.pool.as_sqlite() {
        return match crate::sqlite_sessions::resolve_session_from_headers(
            &state.pool,
            sqlite,
            &headers,
        )
        .await
        {
            Some(session) => appbase_ok(session_to_json(&session)),
            None => iam_session_required_error(),
        };
    }
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    match resolve_session_from_headers(pg, &headers).await {
        Some(mut session) => {
            if let Err(error) =
                crate::tokens::refresh_session_scopes_from_rbac(pg, &state.config, &mut session)
                    .await
            {
                return appbase_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "iam_session_scope_refresh_failed",
                    &error,
                );
            }
            appbase_ok(session_to_json(&session))
        }
        None => iam_session_required_error(),
    }
}

async fn update_current_session(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_headers(pg, &headers).await else {
        return iam_session_required_error();
    };

    let login_scope = optional_string(body.get("loginScope"))
        .or_else(|| optional_string(body.get("login_scope")))
        .map(|value| value.to_ascii_uppercase());
    let organization_id = optional_string(body.get("organizationId"))
        .or_else(|| optional_string(body.get("organization_id")));
    let organization_code = optional_string(body.get("organizationCode"))
        .or_else(|| optional_string(body.get("organization_code")));

    if login_scope.is_none() && organization_id.is_none() && organization_code.is_none() {
        return appbase_ok(session_to_json(&session));
    }

    let wants_personal_login = login_scope.as_deref() == Some("TENANT")
        || organization_id
            .as_deref()
            .is_some_and(is_platform_organization_id);

    // The deployment channel policy binds context switches too: a channel
    // the operator switched off cannot be entered by PATCHing an existing
    // session of the other channel.
    let switch_policy = state
        .account_scope_policy_for_app(&session.user.tenant_id, ctx.app_id())
        .await;
    if wants_personal_login && !switch_policy.login_enabled(LoginAccountScope::Personal) {
        return account_scope_login_disabled_error(LoginAccountScope::Personal);
    }
    if !wants_personal_login && !switch_policy.login_enabled(LoginAccountScope::Enterprise) {
        return account_scope_login_disabled_error(LoginAccountScope::Enterprise);
    }

    let session_ttl_seconds = state.session_ttl_seconds(&session.user.tenant_id).await;

    if wants_personal_login {
        if session.context.login_scope == LoginScope::Tenant {
            return appbase_ok(session_to_json(&session));
        }
        return match rotate_current_session_context(
            pg,
            &state.config,
            &session,
            SessionContextSwitch::Personal,
            session_ttl_seconds,
        )
        .await
        {
            Ok(updated_session) => appbase_ok(session_to_json(&updated_session)),
            Err(error) => appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_session_update_failed",
                &error,
            ),
        };
    }

    if organization_id.is_some() && organization_code.is_some() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_session_update_conflict",
            "organizationId and organizationCode cannot both be provided",
        );
    }

    let resolved_organization = match crate::authorization::resolve_session_organization_for_user(
        pg,
        &session.user.tenant_id,
        &session.user.id,
        organization_id.as_deref(),
        organization_code.as_deref(),
    )
    .await
    {
        Ok(resolved) => resolved,
        Err(error) => {
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_session_update_failed",
                &error,
            );
        }
    };

    let Some(target_organization_id) = resolved_organization else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_session_organization_unavailable",
            "organization is not available for current user",
        );
    };

    if session.context.organization_id.as_deref() == Some(target_organization_id.as_str()) {
        return appbase_ok(session_to_json(&session));
    }

    match rotate_current_session_context(
        pg,
        &state.config,
        &session,
        SessionContextSwitch::Organization(target_organization_id),
        session_ttl_seconds,
    )
    .await
    {
        Ok(updated_session) => appbase_ok(session_to_json(&updated_session)),
        Err(error) => appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_session_update_failed",
            &error,
        ),
    }
}

/// Per-user throttle for application credential minting.
///
/// Minting persists a session, so an unthrottled caller could flood `iam_session`
/// and the tenant signing path. The bucket is per (tenant, user) and reuses the IAM
/// rate-limit window configuration; a storage failure fails closed so a degraded
/// limiter cannot silently remove the guard.
async fn enforce_app_token_rate_limit(
    state: &LocalIamState,
    session: &LocalSession,
) -> Option<Response> {
    let pg = match postgres_pool_or_error(state) {
        Ok(pg) => pg,
        Err(response) => return Some(response),
    };
    let bucket = format!("app-token:{}", session.user.id);
    match crate::ephemeral::check_rate_limit(
        pg,
        &session.context.tenant_id,
        &bucket,
        state.config.rate_limit_max_requests,
        state.config.rate_limit_window_seconds,
    )
    .await
    {
        Ok(true) => None,
        Ok(false) => Some(appbase_error(
            StatusCode::TOO_MANY_REQUESTS,
            "iam_rate_limited",
            "too many application access token requests — try again later",
        )),
        Err(_) => Some(appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            "ephemeral IAM state is temporarily unavailable",
        )),
    }
}

/// `appAccessTokens.create` — mint an application access token for the caller.
///
/// Ownership is the control, not an operator permission: a `USER` installation
/// only answers its owner, an `ORGANIZATION` installation its active members, and
/// a `TENANT` installation any active member of the caller's tenant. The signed
/// access/auth pair comes from the single issuance path and expires after one
/// hour, so it is revocable and auditable like every other IAM session.
async fn create_app_access_token(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let Some(session) = resolve_session_from_headers(pg, &headers).await else {
        return iam_session_required_error();
    };
    if let Some(response) = enforce_app_token_rate_limit(&state, &session).await {
        return response;
    }
    let request = match UserApplicationTokenRequest::parse(&body) {
        Ok(request) => request,
        Err(error) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_app_access_token_invalid",
                &error,
            )
        }
    };
    let actor = AccessTokenActor::from_iam_context(&session.context);
    // The installation's release scope decides the entitlement and the capability
    // class: tenant-level needs a tenant-scope capability, organization-level needs
    // the administrative capability granted for that organization, and a personal
    // installation answers its owner alone.
    match issue_application_access_credential(pg, &actor, &request).await {
        Ok(issued) => appbase_created(issued_access_credential_to_json(&issued)),
        Err(error) => {
            let status = match &error {
                AppTokenExchangeError::Unauthenticated(_) => StatusCode::UNAUTHORIZED,
                AppTokenExchangeError::Denied(_) => StatusCode::FORBIDDEN,
                AppTokenExchangeError::NotFound(_) => StatusCode::NOT_FOUND,
                AppTokenExchangeError::Conflict(_) => StatusCode::CONFLICT,
                // A repairable state, not a transient conflict: the detail names
                // the defect codes and `installations.reconcile`, and the
                // dedicated wire code tells a client it may repair and retry.
                AppTokenExchangeError::NotReady(_) => StatusCode::CONFLICT,
                AppTokenExchangeError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
            };
            let wire_code = match &error {
                AppTokenExchangeError::NotReady(_) => "iam_app_access_token_not_ready",
                _ => "iam_app_access_token_denied",
            };
            appbase_error(status, wire_code, error.message())
        }
    }
}

async fn delete_current_session(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
) -> Response {
    #[cfg(feature = "sqlite")]
    if let Some(sqlite) = state.pool.as_sqlite() {
        let Some(session) =
            crate::sqlite_sessions::resolve_session_from_headers(&state.pool, sqlite, &headers)
                .await
        else {
            return StatusCode::NO_CONTENT.into_response();
        };
        return match crate::sqlite_sessions::revoke_session(
            sqlite,
            &session.session_id,
            &session.context.tenant_id,
            &session.user.id,
        )
        .await
        {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(error) => appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_session_revoke_failed",
                &error,
            ),
        };
    }
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_headers(pg, &headers).await else {
        return StatusCode::NO_CONTENT.into_response();
    };
    if let Err(error) = remove_session(pg, &state.config, &session).await {
        return appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_session_revoke_failed",
            &error,
        );
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn logout_current_session(
    State(state): State<LocalIamState>,
    Json(body): Json<Value>,
) -> Response {
    // Logout must revoke the server session even when the short-lived access
    // token already expired: the refresh token is the long-lived credential
    // that still authorizes the session, so it is the proof accepted here.
    let Some(refresh_token) = optional_string(body.get("refreshToken"))
        .or_else(|| optional_string(body.get("refresh_token")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_refresh_token_required",
            "refresh token is required",
        );
    };
    let refresh_token_hash = hash_token(&refresh_token);
    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!("auth:logout:{}", &refresh_token_hash[..16]),
    )
    .await
    {
        return response;
    }
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    match revoke_session_by_refresh_token(pg, &state.config, &refresh_token_hash).await {
        // `logout` is classified as a command (`API_SPEC.md` section 15.4), so it
        // answers `200` with `data.accepted` instead of a bodiless `204`: a command
        // result is JSON, and the SDK shape stays `Record<string, unknown>`.
        Ok(()) => appbase_ok(json!({ "accepted": true })),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_session_revoke_failed",
            &error,
        ),
    }
}

async fn refresh_session(State(state): State<LocalIamState>, Json(body): Json<Value>) -> Response {
    let Some(refresh_token) = optional_string(body.get("refreshToken"))
        .or_else(|| optional_string(body.get("refresh_token")))
    else {
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_refresh_token_required",
            "refresh token is required",
        );
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    // Per-token bucket: a single global refresh bucket would let any
    // unauthenticated caller lock out refresh for every user in the tenant.
    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!("auth:refresh:{}", crate::tokens::hash_token(&refresh_token)),
    )
    .await
    {
        return response;
    }
    match claim_session_for_refresh(pg, &refresh_token).await {
        Ok(Some(existing_session)) => {
            let previous_session_id = existing_session.session_id.clone();
            // The rotation must keep the device binding: the "one session per
            // application per device" invariant is enforced by revoking sessions
            // that carry the same device id, so dropping it here would let a
            // rotated session survive the next sign-in on that device.
            let session_ttl_seconds = state
                .session_ttl_seconds(&existing_session.user.tenant_id)
                .await;
            match create_session_record_with_device(
                pg,
                &state.config,
                &existing_session.user,
                existing_session.context.organization_id.clone(),
                existing_session.context.app_id.as_str(),
                existing_session.device_id.as_deref(),
                session_ttl_seconds,
            )
            .await
            {
                Ok(session) => {
                    crate::security_events::record_session_refreshed(
                        pg,
                        &session.user.tenant_id,
                        session.context.organization_id.as_deref(),
                        &session.user.id,
                        &previous_session_id,
                        &session.session_id,
                    )
                    .await;
                    appbase_ok(session_to_json(&session))
                }
                Err(error) => {
                    tracing::error!(%error, "IAM session creation during refresh failed");
                    appbase_error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "iam_session_create_failed",
                        "session creation failed",
                    )
                }
            }
        }
        Ok(None) => {
            let _ = handle_refresh_token_reuse(pg, &refresh_token).await;
            appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_refresh_token_invalid",
                "invalid or expired refresh token",
            )
        }
        Err(error) => {
            tracing::error!(%error, "IAM session refresh failed");
            appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_session_refresh_failed",
                "session refresh failed",
            )
        }
    }
}

async fn create_registration(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let bootstrap_tenant_id = match require_credential_entry_tenant_id(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    // An invite-only scope must reject an uninvited registration before any
    // account is created, and must reject an invalid code instead of creating a
    // half-invited account that can never earn its inviter a reward.
    if let Some(response) =
        enforce_registration_invite_admission(&state, &ctx, &body, bootstrap_tenant_id).await
    {
        return response;
    }
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let runtime_app_id =
        match resolve_credential_entry_runtime_app(pg, &ctx, bootstrap_tenant_id).await {
            Ok(app_id) => app_id,
            Err(response) => return response,
        };

    let Some(username) = resolve_registration_username(&body) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_registration_account_required",
            "username, email, or phone is required",
        );
    };
    let Some(password) = read_password(body.get("password")) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_password_required",
            "password is required",
        );
    };
    if !password_is_within_policy(&password, &state.config) {
        return password_policy_violation_error(&state.config);
    }
    let mut email_code_verified = false;
    if state.config.email_verification_required {
        let registration_email = optional_string(body.get("email"))
            .or_else(|| username.contains('@').then(|| username.clone()));
        if let Some(registration_email) = registration_email {
            let Some(code) = optional_string(body.get("verificationCode"))
                .or_else(|| optional_string(body.get("verification_code")))
            else {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_verification_code_required",
                    "verification code is required",
                );
            };
            if sdkwork_iam_web_adapter::messaging_verification_usable(
                pg,
                bootstrap_tenant_id,
                "0",
                fixed_verification_code_allowed(&state.config),
            )
            .await
            {
                let verification = sdkwork_iam_web_adapter::verify_and_consume_messaging_challenge(
                    pg,
                    &sdkwork_iam_web_adapter::MessagingVerificationRequest {
                        tenant_id: bootstrap_tenant_id,
                        organization_id: "0",
                        scene_code: sdkwork_iam_web_adapter::MESSAGING_VERIFICATION_SCENE_REGISTER,
                        channel: "email",
                        target: &registration_email,
                        code: &code,
                    },
                )
                .await;
                match verification {
                    Ok(()) => {
                        email_code_verified = true;
                    }
                    Err(error) if error.contains("verification code") => {
                        return appbase_error(
                            StatusCode::BAD_REQUEST,
                            "iam_verification_code_invalid",
                            "verification code is invalid",
                        );
                    }
                    Err(error) => {
                        tracing::error!(%error, "registration email verification storage failed");
                        return appbase_error(
                            StatusCode::SERVICE_UNAVAILABLE,
                            "iam_verification_unavailable",
                            "email verification is temporarily unavailable",
                        );
                    }
                }
            } else if fixed_verification_code_allowed(&state.config) {
                if let Some(expected) = &state.config.dev_fixed_verify_code {
                    if code != *expected {
                        return appbase_error(
                            StatusCode::BAD_REQUEST,
                            "iam_verification_code_invalid",
                            "verification code is invalid",
                        );
                    }
                    email_code_verified = true;
                }
            } else {
                return appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_verification_unavailable",
                    "email verification is not configured for this environment",
                );
            }
        }
    }
    let mut phone_code_verified = false;
    if state.config.phone_verification_required {
        let registration_phone = optional_string(body.get("phone")).or_else(|| {
            if !username.contains('@')
                && username.len() >= 7
                && username.chars().all(|ch| ch.is_ascii_digit() || ch == '+')
            {
                Some(username.clone())
            } else {
                None
            }
        });
        if let Some(registration_phone) = registration_phone {
            let Some(code) = optional_string(body.get("verificationCode"))
                .or_else(|| optional_string(body.get("verification_code")))
            else {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_verification_code_required",
                    "verification code is required",
                );
            };
            if sdkwork_iam_web_adapter::messaging_verification_usable(
                pg,
                bootstrap_tenant_id,
                "0",
                fixed_verification_code_allowed(&state.config),
            )
            .await
            {
                let verification = sdkwork_iam_web_adapter::verify_and_consume_messaging_challenge(
                    pg,
                    &sdkwork_iam_web_adapter::MessagingVerificationRequest {
                        tenant_id: bootstrap_tenant_id,
                        organization_id: "0",
                        scene_code: sdkwork_iam_web_adapter::MESSAGING_VERIFICATION_SCENE_REGISTER,
                        channel: "sms",
                        target: &registration_phone,
                        code: &code,
                    },
                )
                .await;
                match verification {
                    Ok(()) => {
                        phone_code_verified = true;
                    }
                    Err(error) if error.contains("verification code") => {
                        return appbase_error(
                            StatusCode::BAD_REQUEST,
                            "iam_verification_code_invalid",
                            "verification code is invalid",
                        );
                    }
                    Err(error) => {
                        tracing::error!(%error, "registration phone verification storage failed");
                        return appbase_error(
                            StatusCode::SERVICE_UNAVAILABLE,
                            "iam_verification_unavailable",
                            "phone verification is temporarily unavailable",
                        );
                    }
                }
            } else if fixed_verification_code_allowed(&state.config) {
                if let Some(expected) = &state.config.dev_fixed_verify_code {
                    if code != *expected {
                        return appbase_error(
                            StatusCode::BAD_REQUEST,
                            "iam_verification_code_invalid",
                            "verification code is invalid",
                        );
                    }
                    phone_code_verified = true;
                }
            } else {
                return appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_verification_unavailable",
                    "phone verification is not configured for this environment",
                );
            }
        }
    }
    let Some(confirm_password) = read_password(body.get("confirmPassword"))
        .or_else(|| read_password(body.get("confirm_password")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_password_confirmation_required",
            "password confirmation is required",
        );
    };
    if password != confirm_password {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_password_confirmation_mismatch",
            "password confirmation does not match",
        );
    }
    if let Some(response) = enforce_rate_limit(
        &state,
        bootstrap_tenant_id,
        &format!("auth:register:{username}"),
    )
    .await
    {
        return response;
    }

    let requested_tenant_id =
        optional_string(body.get("tenantId")).or_else(|| optional_string(body.get("tenant_id")));
    let tenant_id = match resolve_bootstrap_registration_tenant(
        pg,
        bootstrap_tenant_id,
        requested_tenant_id.as_deref(),
    )
    .await
    {
        Ok(tenant_id) => tenant_id,
        Err(error) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_registration_tenant_unavailable",
                &error,
            )
        }
    };

    // Registration defaults to the personal account type, which is the flow
    // every existing client performs. A request may instead ask for an
    // enterprise account, and either channel can be switched off by the
    // deployment's saved authentication settings.
    let account_scope = match requested_login_account_scope(&body) {
        Ok(scope) => scope.unwrap_or(LoginAccountScope::Personal),
        Err(response) => return response,
    };
    let scope_policy = state
        .account_scope_policy_for_app(&tenant_id, ctx.app_id())
        .await;
    if !scope_policy.registration_enabled(account_scope) {
        return account_scope_registration_disabled_error(account_scope);
    }
    let enterprise_organization_name = match account_scope {
        LoginAccountScope::Enterprise => {
            let name = optional_string(body.get("organizationName"))
                .or_else(|| optional_string(body.get("organization_name")))
                .or_else(|| optional_string(body.get("companyName")))
                .or_else(|| optional_string(body.get("company_name")));
            let Some(name) = name else {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_organization_name_required",
                    "organizationName is required for enterprise registration",
                );
            };
            match normalize_enterprise_organization_name(&name) {
                Ok(name) => Some(name),
                Err(message) => {
                    return appbase_error(
                        StatusCode::BAD_REQUEST,
                        "iam_organization_name_invalid",
                        message,
                    )
                }
            }
        }
        LoginAccountScope::Personal => None,
    };

    match identity_exists(pg, &tenant_id, &username).await {
        Ok(true) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_account_already_exists",
                "account already exists",
            )
        }
        Err(error) => {
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_identity_lookup_failed",
                &error,
            )
        }
        Ok(false) => {}
    }
    for identity in [
        optional_string(body.get("email")),
        optional_string(body.get("phone")),
    ]
    .into_iter()
    .flatten()
    {
        match identity_exists(pg, &tenant_id, &identity).await {
            Ok(true) => {
                return appbase_error(
                    StatusCode::CONFLICT,
                    "iam_account_already_exists",
                    "account already exists",
                )
            }
            Err(error) => {
                return appbase_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "iam_identity_lookup_failed",
                    &error,
                )
            }
            Ok(false) => {}
        }
    }

    let directory_seed = match DirectorySeedContext::resolve_for_registration(pg, &tenant_id).await
    {
        Ok(seed) => seed,
        Err(error) => {
            tracing::error!(%error, tenant_id = %tenant_id, "registration directory seed resolution failed");
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_directory_seed_failed",
                "registration failed",
            );
        }
    };
    // Materialize the tenant role catalog before creating the account: a
    // catalog/configuration failure must fail the request without leaving a
    // half-registered account that turns every retry into a conflict.
    if let Err(error) = sdkwork_iam_bootstrap::upsert_postgres_standard_roles(pg, &tenant_id).await
    {
        tracing::error!(%error, tenant_id = %tenant_id, "registration role catalog materialization failed");
        return appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_registration_failed",
            "registration failed",
        );
    }

    let Some(mut user) = local_user_with_contacts(
        &username,
        optional_string(body.get("email")),
        optional_string(body.get("phone")),
    ) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_registration_account_required",
            "username, email, or phone is required",
        );
    };
    user.tenant_id = tenant_id.clone();
    // A contact whose ownership was just proven with a verification code
    // is registered as verified, so code login can use it immediately.
    user.email_verified = email_code_verified;
    user.phone_verified = phone_code_verified;
    if let Err(error) = set_user_password(pg, &user, &password, &state.config).await {
        if error == "account already exists" {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_account_already_exists",
                "account already exists",
            );
        }
        tracing::error!(%error, tenant_id = %tenant_id, username = %username, "registration user credential persistence failed");
        return appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_registration_failed",
            "registration failed",
        );
    }
    let directory_grant = match crate::directory::resolve_registration_directory_grant(
        pg, &tenant_id,
    )
    .await
    {
        Ok(grant) => grant,
        Err(error) => {
            if let Err(rollback_error) =
                crate::directory::rollback_registered_user(pg, &tenant_id, &user.id).await
            {
                tracing::error!(%rollback_error, tenant_id = %tenant_id, user_id = %user.id, "registration rollback after directory grant failure failed");
            }
            tracing::error!(%error, tenant_id = %tenant_id, "registration directory grant resolution failed");
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_directory_grant_failed",
                "registration failed",
            );
        }
    };
    if let Err(error) =
        ensure_user_directory_db(pg, &directory_seed, &state.config, &user, directory_grant).await
    {
        let rollback = crate::directory::rollback_registered_user(pg, &tenant_id, &user.id).await;
        if let Err(rollback_error) = rollback {
            tracing::error!(%rollback_error, tenant_id = %tenant_id, user_id = %user.id, "registration rollback after directory seed failure failed");
        }
        tracing::error!(%error, tenant_id = %tenant_id, "registration directory seeding failed");
        return appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_directory_seed_failed",
            "registration failed",
        );
    }
    // An enterprise registration creates the organization the new account owns.
    // It runs after the personal record exists so the owner membership points at
    // a real user, and the organization plus its owner membership commit
    // together: a crash cannot leave an organization with no administrator.
    if let Some(organization_name) = enterprise_organization_name.as_deref() {
        if let Err(error) = create_self_service_enterprise_organization(
            pg,
            &user.tenant_id,
            &user.id,
            organization_name,
        )
        .await
        {
            let rollback =
                crate::directory::rollback_registered_user(pg, &tenant_id, &user.id).await;
            if let Err(rollback_error) = rollback {
                tracing::error!(%rollback_error, tenant_id = %tenant_id, user_id = %user.id, "registration rollback after enterprise organization failure failed");
            }
            tracing::error!(%error, tenant_id = %tenant_id, "registration enterprise organization creation failed");
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_enterprise_registration_failed",
                "registration failed",
            );
        }
    }
    crate::audit_events::record_registration(
        pg,
        &state.config,
        &user.tenant_id,
        &user.id,
        &user.username,
        user.email.as_deref(),
        user.phone.as_deref(),
    )
    .await;
    record_successful_password_login(pg, &state.config, &user, &username).await;
    let device_id = resolve_request_device_id(&body);
    let qr_session_key = optional_string(body.get("qrSessionKey"))
        .or_else(|| optional_string(body.get("qr_session_key")));
    match create_authenticated_session_or_challenge(
        &state,
        &user,
        qr_session_key,
        &runtime_app_id,
        ctx.app_id().unwrap_or(&runtime_app_id),
        device_id.as_deref(),
        Some(account_scope),
        SessionPhase::Register,
    )
    .await
    {
        AuthenticatedSessionOutcome::Session(session) => appbase_ok(session_to_json(&session)),
        AuthenticatedSessionOutcome::Challenge(challenge) => appbase_ok(challenge),
        AuthenticatedSessionOutcome::Error(response) => {
            tracing::error!(
                status = response.status().as_u16(),
                tenant_id = %user.tenant_id,
                user_id = %user.id,
                "registration session issuance failed after account creation"
            );
            response
        }
    }
}

/// Validates the organization name an enterprise registration creates.
///
/// The name becomes the workspace's public label in the directory and in every
/// organization picker, so blank-looking, too-short, oversized or
/// control-character values are rejected at the boundary instead of persisting
/// an entry an administrator would later have to repair by hand.
fn normalize_enterprise_organization_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    let length = name.chars().count();
    if length < 2 || length > 128 {
        return Err("organizationName must be 2-128 characters");
    }
    if name.chars().any(char::is_control) {
        return Err("organizationName must not contain control characters");
    }
    Ok(name.to_owned())
}

/// Creates the organization an enterprise self-service registration owns.
///
/// The account becomes the organization's `owner` with an organization
/// admin binding, the organization is a real directory entry with its own
/// closure row, and `verification_status` starts `unverified`: workspace
/// creation is not a claim of certification. Enterprise *certification*
/// (KYB evidence, legal representative, review) remains the separate
/// `iam_enterprise_certification` flow that gates certified-only
/// capabilities; login eligibility depends on organization/membership
/// being active, not on certification state.
async fn create_self_service_enterprise_organization(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    organization_name: &str,
) -> Result<String, String> {
    // Canonical snowflake organization id (SUBJECT_ID_SPEC / IAM_SPEC
    // §5.2), matching tenant/user minting.
    let organization_id = sdkwork_iam_bootstrap::new_iam_organization_id();
    let membership_id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let closure_id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    // The organization code is the stable directory handle. It is generated
    // rather than derived from the display name so two companies with the same
    // name can still register, and it is short enough to remain a usable path
    // segment.
    let code = format!(
        "ent-{}",
        organization_id
            .trim_start_matches("iamorg-")
            .chars()
            .filter(|value| value.is_ascii_alphanumeric())
            .take(12)
            .collect::<String>()
            .to_ascii_lowercase()
    );
    let path = format!("/{code}");
    let now = current_timestamp_utc().to_rfc3339();
    sdkwork_iam_bootstrap::upsert_postgres_standard_roles(pg, tenant_id)
        .await
        .map_err(|error| format!("upsert standard roles failed: {error}"))?;
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("enterprise registration transaction failed: {error}"))?;

    sqlx::query(
        "INSERT INTO iam_organization \
         (id, tenant_id, parent_organization_id, code, name, organization_kind, \
          tenant_boundary_kind, data_boundary_kind, app_boundary_enabled, \
          verification_status, path, status, created_at, updated_at) \
         VALUES ($1, $2, NULL, $3, $4, 'enterprise', 'shared', 'organization', 0, \
                 'unverified', $5, 'active', $6, $6)",
    )
    .bind(&organization_id)
    .bind(tenant_id)
    .bind(&code)
    .bind(organization_name)
    .bind(&path)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("enterprise organization insert failed: {error}"))?;

    sqlx::query(
        "INSERT INTO iam_organization_closure \
         (id, tenant_id, ancestor_organization_id, descendant_organization_id, depth, created_at) \
         VALUES ($1, $2, $3, $3, 0, $4)",
    )
    .bind(&closure_id)
    .bind(tenant_id)
    .bind(&organization_id)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("enterprise organization closure insert failed: {error}"))?;

    sqlx::query(
        "INSERT INTO iam_organization_membership \
         (id, tenant_id, organization_id, user_id, membership_kind, is_primary, \
          status, joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'owner', 1, 'active', $5, $5, $5)",
    )
    .bind(&membership_id)
    .bind(tenant_id)
    .bind(&organization_id)
    .bind(user_id)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("enterprise owner membership insert failed: {error}"))?;

    // The creator administers the organization they just created: grant
    // the organization-scoped org_admin binding in the same transaction so
    // a crash cannot leave an organization with a powerless owner.
    let org_admin_role_id = sdkwork_iam_bootstrap::standard_role_id(
        tenant_id,
        sdkwork_iam_context_service::ORG_ADMIN_ROLE_CODE,
    );
    let binding_id = local_role_binding_id(
        &membership_id,
        "organization",
        &organization_id,
        sdkwork_iam_context_service::ORG_ADMIN_ROLE_CODE,
    );
    sqlx::query(
        "INSERT INTO iam_role_binding \
         (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
          scope_kind, scope_id, effect, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'organization_membership', $5, 'organization', $6, 'allow', 'active', $7, $8) \
         ON CONFLICT (tenant_id, role_id, principal_kind, principal_id, scope_kind, scope_id) DO NOTHING",
    )
    .bind(&binding_id)
    .bind(tenant_id)
    .bind(&organization_id)
    .bind(&org_admin_role_id)
    .bind(&membership_id)
    .bind(&organization_id)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("enterprise owner role binding insert failed: {error}"))?;

    tx.commit()
        .await
        .map_err(|error| format!("enterprise registration commit failed: {error}"))?;
    Ok(organization_id)
}

async fn create_password_reset_request(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let Some(account) = resolve_password_reset_account(&body) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_account_required",
            "account is required",
        );
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        // The bucket must use the canonical identity: keying on the raw input
        // let `User@Example.com` and `user@example.com` occupy separate buckets
        // and bypass the reset-request limit for the same account.
        &format!("auth:password_reset:{}", canonical_identity(&account)),
    )
    .await
    {
        return response;
    }

    if let Some(user) = load_user_by_account_global(pg, &account).await {
        let fixed_allowed = fixed_verification_code_allowed(&state.config);
        let code = if fixed_allowed {
            state
                .config
                .dev_fixed_verify_code
                .clone()
                .unwrap_or_else(generate_verification_code)
        } else {
            generate_verification_code()
        };
        if fixed_allowed {
            let reset_request = LocalPasswordResetRequest {
                code: code.clone(),
                expire_time: current_millis() + PASSWORD_RESET_TTL_MILLIS,
                username: user.username.clone(),
            };
            if let Err(error) = crate::ephemeral::upsert_password_reset_request(
                pg,
                &user.tenant_id,
                &canonical_identity(&user.username),
                &reset_request,
            )
            .await
            {
                return appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                );
            }
        }
        // Record-first messaging issuance for the phone/email reset code:
        // the send record and pending challenge land before dispatch, so
        // an unconfigured provider still leaves a visible record whose
        // detail carries the code.
        if sdkwork_iam_web_adapter::messaging_verification_tables_available(pg).await
            && sdkwork_iam_web_adapter::messaging_verification_scope_numeric(&user.tenant_id, "0")
        {
            let (channel, target) = password_reset_channel_for_account(&account, &user);
            // Clients legitimately request a reset code twice (the
            // verification-code endpoint and this one). A pending code
            // issued moments ago for the same target must not be
            // superseded by a second message: the first code stays valid.
            let tenant_numeric: i64 = user.tenant_id.trim().parse().unwrap_or(0);
            let target_hash =
                sdkwork_iam_web_adapter::messaging_verification_target_hash(&target, channel);
            let recent_pending: i64 = sqlx::query_scalar(
                "SELECT COUNT(1) FROM messaging_verification_challenge \
                 WHERE tenant_id = $1 AND organization_id = 0 \
                   AND scene_code = 'RESET_PASSWORD' AND channel = $2 \
                   AND target_hash = $3 AND status = 'pending' \
                   AND created_at > CURRENT_TIMESTAMP - INTERVAL '60 seconds'",
            )
            .bind(tenant_numeric)
            .bind(channel)
            .bind(&target_hash)
            .fetch_one(pg)
            .await
            .unwrap_or(0);
            if recent_pending == 0 {
                if let Err(error) = sdkwork_iam_web_adapter::issue_messaging_verification_challenge(
                    pg,
                    &sdkwork_iam_web_adapter::MessagingVerificationIssueRequest {
                        tenant_id: &user.tenant_id,
                        organization_id: "0",
                        scene_code:
                            sdkwork_iam_web_adapter::MESSAGING_VERIFICATION_SCENE_RESET_PASSWORD,
                        channel,
                        target: &target,
                        code: &code,
                    },
                )
                .await
                {
                    if error.starts_with("invalid") {
                        return appbase_error(
                            StatusCode::BAD_REQUEST,
                            "iam_email_invalid",
                            "email address is invalid",
                        );
                    }
                    tracing::error!(%error, "issue messaging password-reset challenge failed");
                    return appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_verification_unavailable",
                        "verification code issuance is temporarily unavailable",
                    );
                }
            }
        }
    }

    appbase_ok(json!({ "accepted": true }))
}

/// Requests a verification code for a pre-auth scene
/// (`LOGIN`/`REGISTER`/`RESET_PASSWORD`).
///
/// Issuance is record-first: when the messaging store is co-deployed, the
/// outbound send record, its queued delivery attempt and the pending
/// challenge are committed before any provider is called. The provider
/// dispatch then flips the record to `sent`, or keeps it `queued`
/// (sending, with `providerConfigStatus` in its send parameters) when
/// no SMS/email provider is configured — the code stays readable in
/// the send-record detail and verifiable, so phone flows complete
/// either way. Without a
/// messaging store, local/test deployments stage the fixed dev code in
/// the ephemeral artifact store as before; a production deployment with
/// neither store fails closed instead of pretending to accept.
///
/// `LOGIN`/`RESET_PASSWORD` codes are only issued for existing accounts
/// (account-enumeration hygiene); `REGISTER` issues for a new phone or
/// email, which is exactly the phone-registration flow.
async fn create_verification_code_request(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let Some(target) = optional_string(body.get("target"))
        .or_else(|| optional_string(body.get("account")))
        .or_else(|| optional_string(body.get("phone")))
        .or_else(|| optional_string(body.get("email")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_account_required",
            "account is required",
        );
    };
    let scene = optional_string(body.get("scene")).unwrap_or_else(|| "LOGIN".to_string());
    if !matches!(
        scene.as_str(),
        "LOGIN" | "REGISTER" | "RESET_PASSWORD" | "BIND_EMAIL" | "BIND_PHONE"
    ) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_unsupported_verification_scene",
            "unsupported verification code scene",
        );
    }
    let channel = match optional_string(body.get("channel"))
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| matches!(value.as_str(), "sms" | "email"))
    {
        Some(channel) => channel,
        None => match optional_string(body.get("verifyType"))
            .map(|value| value.trim().to_ascii_uppercase())
            .as_deref()
        {
            Some("PHONE") => "sms".to_string(),
            Some("EMAIL") => "email".to_string(),
            _ => {
                if target.contains('@') {
                    "email".to_string()
                } else {
                    "sms".to_string()
                }
            }
        },
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!("auth:verification_code:{}", canonical_identity(&target)),
    )
    .await
    {
        return response;
    }
    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!(
            "auth:verification_code:ip:{}",
            client_ip_rate_limit_key(&headers)
        ),
    )
    .await
    {
        return response;
    }

    let fixed_allowed = fixed_verification_code_allowed(&state.config);
    let code = if fixed_allowed {
        state
            .config
            .dev_fixed_verify_code
            .clone()
            .unwrap_or_else(generate_verification_code)
    } else {
        generate_verification_code()
    };
    let user = load_user_by_account_global(pg, &target).await;
    let tenant_id = user
        .as_ref()
        .map(|user| user.tenant_id.clone())
        .or_else(|| {
            ctx.tenant_id()
                .filter(|value| !value.trim().is_empty())
                .map(str::to_string)
        });

    let messaging_tables =
        sdkwork_iam_web_adapter::messaging_verification_tables_available(pg).await;
    let scope_numeric = tenant_id.as_deref().is_some_and(|tenant| {
        sdkwork_iam_web_adapter::messaging_verification_scope_numeric(tenant, "0")
    });
    let may_issue = messaging_tables && scope_numeric && (scene == "REGISTER" || user.is_some());

    let mut issued = None;
    if may_issue {
        let tenant_id = tenant_id.as_deref().expect("numeric tenant scope checked");
        match sdkwork_iam_web_adapter::issue_messaging_verification_challenge(
            pg,
            &sdkwork_iam_web_adapter::MessagingVerificationIssueRequest {
                tenant_id,
                organization_id: "0",
                scene_code: scene.as_str(),
                channel: &channel,
                target: &target,
                code: &code,
            },
        )
        .await
        {
            Ok(result) => issued = Some(result),
            Err(error) => {
                if error.starts_with("invalid") {
                    return appbase_error(
                        StatusCode::BAD_REQUEST,
                        "iam_email_invalid",
                        "email address is invalid",
                    );
                }
                tracing::error!(%error, "issue messaging verification challenge failed");
                return appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_verification_unavailable",
                    "verification code issuance is temporarily unavailable",
                );
            }
        }
    }

    if fixed_allowed && matches!(scene.as_str(), "LOGIN" | "RESET_PASSWORD") {
        if let Some(user) = &user {
            let request = LocalPasswordResetRequest {
                code: code.clone(),
                expire_time: current_millis() + PASSWORD_RESET_TTL_MILLIS,
                username: user.username.clone(),
            };
            let result = match scene.as_str() {
                "LOGIN" => {
                    crate::ephemeral::upsert_code_login_request(
                        pg,
                        &user.tenant_id,
                        &canonical_identity(&target),
                        &request,
                    )
                    .await
                }
                _ => {
                    crate::ephemeral::upsert_password_reset_request(
                        pg,
                        &user.tenant_id,
                        &canonical_identity(&user.username),
                        &request,
                    )
                    .await
                }
            };
            if let Err(error) = result {
                return appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                );
            }
        }
    }

    if issued.is_none()
        && !fixed_allowed
        && !(messaging_tables && scope_numeric && user.is_none() && scene != "REGISTER")
    {
        // No store can ever verify this code: fail closed instead of
        // reporting an acceptance that silently drops the request. The
        // one exception is an unknown account in LOGIN/RESET_PASSWORD
        // against a usable store, which stays enumeration-safe.
        return appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_verification_unavailable",
            "verification code delivery is not configured for this environment",
        );
    }

    let mut payload = serde_json::Map::new();
    payload.insert("accepted".to_string(), json!(true));
    payload.insert("scene".to_string(), json!(scene));
    payload.insert("channel".to_string(), json!(channel));
    if fixed_allowed {
        payload.insert("devCode".to_string(), json!(code));
    }
    if let Some(issued) = issued {
        payload.insert("codeId".to_string(), json!(issued.challenge_id));
        payload.insert("expiresAt".to_string(), json!(issued.expires_at));
        payload.insert("deliveryStatus".to_string(), json!(issued.delivery_status));
        payload.insert(
            "sendRecordId".to_string(),
            json!(issued.outbound_message_id.to_string()),
        );
        if let Some(provider) = issued.provider {
            payload.insert("provider".to_string(), json!(provider));
        }
    }
    appbase_ok(Value::Object(payload))
}

async fn create_password_reset(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let Some(account) = resolve_password_reset_account(&body) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_account_required",
            "account is required",
        );
    };
    let Some(code) = optional_string(body.get("code"))
        .or_else(|| optional_string(body.get("verificationCode")))
        .or_else(|| optional_string(body.get("verification_code")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_verification_code_required",
            "verification code is required",
        );
    };
    let Some(new_password) = read_password(body.get("newPassword"))
        .or_else(|| read_password(body.get("password")))
        .or_else(|| read_password(body.get("new_password")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_new_password_required",
            "new password is required",
        );
    };
    if !password_is_within_policy(&new_password, &state.config) {
        return password_policy_violation_error(&state.config);
    }
    let Some(confirm_password) = read_password(body.get("confirmPassword"))
        .or_else(|| read_password(body.get("confirm_password")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_password_confirmation_required",
            "password confirmation is required",
        );
    };
    if new_password != confirm_password {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_password_confirmation_mismatch",
            "password confirmation does not match",
        );
    }
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!(
            "auth:password_reset_complete:{}",
            canonical_identity(&account)
        ),
    )
    .await
    {
        return response;
    }
    let Some(user) = load_user_by_account_global(pg, &account).await else {
        return invalid_password_reset_error();
    };

    if let Err(error) = crate::passwords::validate_password_reset_verification(
        pg,
        &state.config,
        &user,
        &account,
        &code,
    )
    .await
    {
        return match error {
            crate::passwords::PasswordResetVerificationError::InvalidChallenge => {
                invalid_password_reset_error()
            }
            crate::passwords::PasswordResetVerificationError::NotConfigured => appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_password_reset_verification_unavailable",
                "password reset verification is not configured",
            ),
            crate::passwords::PasswordResetVerificationError::Storage(error) => {
                tracing::error!(%error, "password reset verification storage failed");
                appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_password_reset_verification_unavailable",
                    "password reset verification is temporarily unavailable",
                )
            }
        };
    }
    if let Err(error) = replace_user_password(pg, &state.config, &user.id, &new_password).await {
        return appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_password_reset_failed",
            &error,
        );
    }
    if let Err(error) = revoke_sessions_for_username(pg, &user.tenant_id, &user.username).await {
        return appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_session_revoke_failed",
            &error,
        );
    }
    crate::security_events::record_password_reset_completed(
        pg,
        &user.tenant_id,
        &user.id,
        &account,
    )
    .await;
    appbase_ok(json!({ "completed": true }))
}

/// Lists the scan-login modes available to the login page QR panel
/// (from the tenant's scan-login mode registry; falls back to the default
/// list). Mirrors `oauth/providers` auth so the tenant resolves from the
/// credential-entry context.
async fn list_scan_login_modes(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let tenant_id = ctx
        .tenant_id()
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "__local__".to_string());
    let enabled = match crate::scan_login::load_scan_login_enabled(pg, &tenant_id).await {
        Ok(value) => value,
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_oauth_scan_login_modes_failed",
                &error,
            );
        }
    };
    match crate::scan_login::load_scan_login_modes(pg, &tenant_id).await {
        Ok(modes) => appbase_ok(json!({
            "enabled": enabled,
            "modes": modes
                .iter()
                .filter(|mode| mode.enabled)
                .map(crate::scan_login::scan_login_mode_to_json)
                .collect::<Vec<_>>(),
        })),
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_scan_login_modes_failed",
            &error,
        ),
    }
}

/// Reads the follow QR the hosted login-success page renders.
///
/// Anonymous by construction (the page runs after the desktop authorization
/// completed, but before the app has any session): the response carries only
/// the operator-published image URL and the account display name.
async fn get_login_follow_qr(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let tenant_id = ctx
        .tenant_id()
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "__local__".to_string());
    match crate::login_follow_qr::load_login_follow_qr(pg, &tenant_id).await {
        Ok(Some(qr)) => appbase_ok(json!({
            "accountName": qr.account_name,
            "enabled": true,
            "qrCode": qr.image_url,
            "scene": qr.scene,
        })),
        Ok(None) => appbase_ok(json!({
            "accountName": "",
            "enabled": false,
            "qrCode": "",
            "scene": "",
        })),
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_login_follow_qr_failed",
            &error,
        ),
    }
}

async fn list_oauth_providers(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let environment = request_runtime_environment(&ctx);
    let runtime_app_id = ctx.app_id().filter(|value| !value.is_empty());
    let request_tenant = ctx.tenant_id().filter(|value| !value.is_empty());
    let (policy, official_account_login) = match postgres_pool_or_error(&state) {
        Ok(pg) => {
            let resolved_tenant = request_tenant.map(str::to_owned);
            let policy = match effective_public_account_binding_policy_for_runtime_app(
                &state,
                pg,
                resolved_tenant.as_deref(),
                runtime_app_id,
                environment,
                None,
            )
            .await
            {
                Ok(policy) => policy,
                Err(error) => {
                    return appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_oauth_application_policy_invalid",
                        &error,
                    );
                }
            };
            let official_account_login = match (runtime_app_id, resolved_tenant.as_deref()) {
                (Some(app_id), Some(tenant_id)) => {
                    match load_runtime_official_account_login_config(
                        pg,
                        tenant_id,
                        app_id,
                        environment,
                    )
                    .await
                    {
                        Ok(config) => config,
                        Err(error) => {
                            return appbase_error(
                                StatusCode::SERVICE_UNAVAILABLE,
                                "iam_oauth_application_policy_invalid",
                                &error,
                            );
                        }
                    }
                }
                _ => None,
            };
            (policy, official_account_login)
        }
        Err(_) => (default_account_binding_policy(), None),
    };

    if !policy.oauth_login.enabled {
        return match paginate_bounded_json_values(Vec::new(), &query) {
            Ok(payload) => appbase_ok(payload),
            Err(response) => response,
        };
    }

    let pg = state.pool.as_postgres();
    let tenant_id = ctx
        .tenant_id()
        .filter(|value| !value.is_empty())
        .unwrap_or(LOCAL_EPHEMERAL_SCOPE);
    match crate::oauth_login::list_login_enabled_providers(
        pg,
        tenant_id,
        runtime_app_id,
        &policy,
        &state.oauth_login,
        official_account_login.as_ref(),
    )
    .await
    {
        Ok(items) => match paginate_bounded_json_values(items, &query) {
            Ok(payload) => appbase_ok(payload),
            Err(response) => response,
        },
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_providers_list_failed",
            &error,
        ),
    }
}

async fn create_oauth_authorization_url(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let tenant_id = match require_credential_entry_tenant_id(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };

    let provider = optional_string(body.get("provider"))
        .or_else(|| optional_string(body.get("providerCode")))
        .or_else(|| optional_string(body.get("provider_code")));
    let Some(provider) = provider else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_provider_required",
            "OAuth provider is required",
        );
    };
    let redirect_uri = optional_string(body.get("redirectUri"))
        .or_else(|| optional_string(body.get("redirect_uri")))
        .or_else(|| optional_string(body.get("redirectURL")));

    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let runtime_app_id = match resolve_credential_entry_runtime_app(pg, &ctx, tenant_id).await {
        Ok(app_id) => app_id,
        Err(response) => return response,
    };
    // The caller's own origin is optional: an omitted callback falls back to
    // the deployment's login entry page so an official account with only a
    // default callback still completes the authorization round trip.
    let redirect_uri = match redirect_uri {
        Some(value) => value,
        None => match sdkwork_iam_web_adapter::default_oauth_callback_uri() {
            Some(value) => value,
            None => {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_oauth_redirect_uri_required",
                    "OAuth redirectUri is required",
                )
            }
        },
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        &tenant_id,
        &format!(
            "oauth:authorize:{}:{}:{}",
            canonical_identity(&provider),
            canonical_identity(&runtime_app_id),
            crate::tokens::hash_token(&redirect_uri)
        ),
    )
    .await
    {
        return response;
    }
    let environment = request_runtime_environment(&ctx);
    let policy = match effective_public_account_binding_policy_for_runtime_app(
        &state,
        pg,
        Some(tenant_id),
        Some(&runtime_app_id),
        environment,
        Some(provider.as_str()),
    )
    .await
    {
        Ok(policy) => policy,
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_oauth_application_policy_invalid",
                &error,
            );
        }
    };
    if !oauth_login_allowed(&policy, Some(provider.as_str())) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_oauth_login_disabled",
            "OAuth login is disabled for this provider",
        );
    }
    let official_account_login = match load_runtime_official_account_login_config(
        pg,
        tenant_id,
        &runtime_app_id,
        environment,
    )
    .await
    {
        Ok(config) => config,
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_oauth_application_policy_invalid",
                &error,
            );
        }
    };

    let integration_tenant = match crate::oauth_login::find_active_integration_tenant_for_tenant(
        pg,
        tenant_id,
        &provider,
        Some(&runtime_app_id),
    )
    .await
    {
        Ok(tenant) => tenant,
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_oauth_provider_lookup_failed",
                &error,
            );
        }
    };
    if let Err(error) = sdkwork_iam_web_adapter::validate_oauth_redirect_uri_for_runtime_app(
        Some(pg),
        integration_tenant.as_deref(),
        &provider,
        &redirect_uri,
        Some(runtime_app_id.as_str()),
    )
    .await
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_redirect_uri_invalid",
            &error,
        );
    }

    // A client-supplied `state` (e.g. a scan-login QR session key that must
    // survive the authorization round trip so the H5 callback screen can
    // recover and complete the QR session) is used verbatim; otherwise a
    // fresh opaque state is generated. The state is stored server-side
    // either way, so `oauth.sessions.create` can validate the exchange.
    let oauth_state = optional_string(body.get("state"))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && value.len() <= 256)
        .unwrap_or_else(|| crate::tokens::generate_opaque_token("oauthstate"));
    let resource_account_id = optional_string(body.get("accountId"))
        .or_else(|| optional_string(body.get("resourceAccountId")))
        .or_else(|| optional_string(body.get("oauthAccountId")))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    // The application's binding owns the WeChat scope. A client-supplied value
    // is only a fallback for a tenant-owned integration that has no application
    // binding; once an app config exists the operator's choice wins.
    let oauth_scope = if provider.eq_ignore_ascii_case("wechat") {
        if resource_account_id.is_some() {
            optional_string(body.get("scope"))
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        } else {
            official_account_login
                .as_ref()
                .map(|config| config.scope.as_snsapi_scope().to_string())
                .or_else(|| {
                    optional_string(body.get("scope"))
                        .map(|value| value.trim().to_string())
                        .filter(|value| !value.is_empty())
                })
        }
    } else {
        optional_string(body.get("scope"))
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let (pkce_verifier, pkce_challenge) = crate::oauth_login::create_oauth_pkce(&provider)
        .map(|(verifier, challenge)| (Some(verifier), Some(challenge)))
        .unwrap_or((None, None));
    let binding_continuation_token = login_binding_token(&body);
    if let Some(token) = binding_continuation_token.as_deref() {
        let ticket = match login_binding::load_ticket(pg, token).await {
            Ok(Some(ticket)) => ticket,
            Ok(None) => {
                return login_binding_error_response(
                    StatusCode::UNAUTHORIZED,
                    "iam_login_binding_invalid",
                    "invalid or expired login binding continuation",
                );
            }
            Err(error) => {
                return login_binding_error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                );
            }
        };
        if ticket.tenant_id != tenant_id || ticket.runtime_app_id != runtime_app_id {
            return login_binding_error_response(
                StatusCode::UNAUTHORIZED,
                "iam_login_binding_invalid",
                "invalid or expired login binding continuation",
            );
        }
        let user = match load_user_by_id(pg, &ticket.tenant_id, &ticket.user_id).await {
            Ok(Some(user)) => user,
            Ok(None) => {
                return login_binding_error_response(
                    StatusCode::UNAUTHORIZED,
                    "iam_login_binding_account_unavailable",
                    "the account for this binding is no longer available",
                );
            }
            Err(error) => {
                return login_binding_error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_login_binding_unavailable",
                    &error,
                );
            }
        };
        let binding_policy =
            effective_account_binding_policy(&state, pg, Some(&ticket.tenant_id)).await;
        let evaluation =
            match login_binding::evaluate_login_binding(pg, &binding_policy, &user, ticket.phase)
                .await
            {
                Ok(evaluation) => evaluation,
                Err(error) => {
                    return login_binding_error_response(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_login_binding_unavailable",
                        &error,
                    );
                }
            };
        let candidates = login_binding::binding_channels_for_oauth_provider(&provider);
        if !evaluation
            .missing_channels
            .iter()
            .any(|missing| candidates.iter().any(|candidate| candidate == missing))
        {
            return login_binding_error_response(
                StatusCode::CONFLICT,
                "iam_login_binding_not_required",
                "this OAuth provider is not a missing required binding",
            );
        }
    }
    match crate::ephemeral::upsert_oauth_state(
        pg,
        LOCAL_EPHEMERAL_SCOPE,
        &crate::ephemeral::OAuthStateRecord {
            pkce_verifier,
            provider: provider.clone(),
            redirect_uri: redirect_uri.clone(),
            resource_account_id: resource_account_id.clone(),
            scope: oauth_scope.clone(),
            state: oauth_state.clone(),
            tenant_id: tenant_id.to_owned(),
            runtime_app_id: runtime_app_id.clone(),
            binding_continuation_token: binding_continuation_token.clone(),
        },
    )
    .await
    {
        Ok(true) => {}
        Ok(false) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_state_conflict",
                "OAuth state is already bound to a different authorization request",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    }

    match crate::oauth_login::create_oauth_authorization_url(
        Some(pg),
        &state.config,
        &policy,
        &state.oauth_login,
        tenant_id,
        &runtime_app_id,
        environment,
        &provider,
        &redirect_uri,
        Some(oauth_state.as_str()),
        pkce_challenge.as_deref(),
        oauth_scope.as_deref(),
        resource_account_id.as_deref(),
    )
    .await
    {
        Ok(auth_url) => appbase_ok(json!({
            "authUrl": auth_url,
            "url": auth_url,
            "state": oauth_state,
        })),
        Err(error) if error.contains("not configured") => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_provider_not_configured",
            &error,
        ),
        Err(error) => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_authorization_url_failed",
            &error,
        ),
    }
}

async fn create_oauth_session(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    // A signed-in browser must be able to complete a provider authorization:
    // the exchange is authorized by the OAuth state (tenant/app), never by the
    // request credential. Credentials are ignored here; the client compares the
    // resolved user with its current session and keeps that session when the
    // provider account belongs to someone else.
    let provider = optional_string(body.get("provider"))
        .or_else(|| optional_string(body.get("providerCode")))
        .or_else(|| optional_string(body.get("provider_code")));
    let Some(provider) = provider else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_provider_required",
            "OAuth provider is required",
        );
    };
    if !provider.trim().eq_ignore_ascii_case("sdkwork") {
        if let Some(response) = enforce_sso_login_entry(&state, &ctx).await {
            return response;
        }
    }
    let Some(code) = optional_string(body.get("code")) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_code_required",
            "OAuth authorization code is required",
        );
    };
    let redirect_uri = optional_string(body.get("redirectUri"))
        .or_else(|| optional_string(body.get("redirect_uri")))
        .or_else(|| optional_string(body.get("redirectURL")));

    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!(
            "oauth:session:{}:{}",
            canonical_identity(&provider),
            crate::tokens::hash_token(&code)
        ),
    )
    .await
    {
        return response;
    }

    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };

    let Some(oauth_state) = optional_string(body.get("state")) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_state_required",
            "OAuth state is required",
        );
    };
    let stored_state =
        match crate::ephemeral::take_oauth_state(pg, LOCAL_EPHEMERAL_SCOPE, &oauth_state).await {
            Ok(Some(record)) => record,
            Ok(None) => {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_oauth_state_invalid",
                    "OAuth state is invalid or expired",
                );
            }
            Err(error) => {
                return appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                );
            }
        };
    if stored_state.provider != provider {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_state_provider_mismatch",
            "OAuth state does not match provider",
        );
    }
    let (tenant_id, runtime_app_id) =
        if !stored_state.tenant_id.is_empty() && !stored_state.runtime_app_id.is_empty() {
            (
                stored_state.tenant_id.clone(),
                stored_state.runtime_app_id.clone(),
            )
        } else {
            let tenant_id = match require_credential_entry_tenant_id(&ctx) {
                Ok(tenant_id) => tenant_id.to_owned(),
                Err(response) => return response,
            };
            let runtime_app_id =
                match resolve_credential_entry_runtime_app(pg, &ctx, &tenant_id).await {
                    Ok(app_id) => app_id,
                    Err(response) => return response,
                };
            (tenant_id, runtime_app_id)
        };
    if let Err(error) = validate_enabled_tenant_runtime_app(pg, &tenant_id, &runtime_app_id).await {
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_runtime_app_id_invalid",
            &error,
        );
    }

    // Optional current session: a signed-in browser may complete a provider
    // authorization. It never authorizes the exchange (the OAuth state does),
    // but it decides whether the resolved identity may replace the session.
    let current_session = crate::tokens::resolve_session_from_headers(pg, &headers).await;
    // A pending login/registration binding is authorized by its one-time
    // ticket: the OAuth exchange uses the ticket's account as the signed-in
    // link target, so the person can prove provider ownership before a session
    // exists. The ticket is consumed before the exchange; any failure returns
    // it so the scan can be retried.
    let mut binding_ticket: Option<(String, PendingLoginBinding)> = None;
    if let Some(token) = stored_state.binding_continuation_token.as_deref() {
        let ticket = match login_binding::take_ticket(pg, token).await {
            Ok(Some(ticket)) => ticket,
            Ok(None) => {
                return login_binding_error_response(
                    StatusCode::UNAUTHORIZED,
                    "iam_login_binding_invalid",
                    "invalid or expired login binding continuation",
                );
            }
            Err(error) => {
                return login_binding_error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                );
            }
        };
        if ticket.tenant_id != tenant_id || ticket.runtime_app_id != runtime_app_id {
            let _ = login_binding::release_ticket(pg, token, &ticket).await;
            return login_binding_error_response(
                StatusCode::UNAUTHORIZED,
                "iam_login_binding_invalid",
                "invalid or expired login binding continuation",
            );
        }
        match load_user_by_id(pg, &ticket.tenant_id, &ticket.user_id).await {
            Ok(Some(_)) => {}
            Ok(None) => {
                return login_binding_error_response(
                    StatusCode::UNAUTHORIZED,
                    "iam_login_binding_account_unavailable",
                    "the account for this binding is no longer available",
                );
            }
            Err(error) => {
                let _ = login_binding::release_ticket(pg, token, &ticket).await;
                return login_binding_error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_login_binding_unavailable",
                    &error,
                );
            }
        }
        binding_ticket = Some((token.to_owned(), ticket));
    }
    let current_user_id = binding_ticket
        .as_ref()
        .map(|(_, ticket)| ticket.user_id.as_str())
        .or_else(|| {
            current_session
                .as_ref()
                .filter(|session| session.user.tenant_id == tenant_id)
                .map(|session| session.user.id.as_str())
        });

    let environment = request_runtime_environment(&ctx);
    let policy = match effective_public_account_binding_policy_for_runtime_app(
        &state,
        pg,
        Some(&tenant_id),
        Some(&runtime_app_id),
        environment,
        Some(provider.as_str()),
    )
    .await
    {
        Ok(policy) => policy,
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_oauth_application_policy_invalid",
                &error,
            );
        }
    };
    if !oauth_login_allowed(&policy, Some(provider.as_str())) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_oauth_login_disabled",
            "OAuth login is disabled for this provider",
        );
    }

    let expected_redirect_uri = stored_state.redirect_uri.trim().to_string();
    let redirect_uri = redirect_uri
        .or(Some(expected_redirect_uri.clone()))
        .filter(|value| !value.trim().is_empty());
    let Some(redirect_uri) = redirect_uri else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_redirect_uri_required",
            "OAuth redirectUri is required",
        );
    };
    if redirect_uri.trim() != expected_redirect_uri {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_redirect_uri_mismatch",
            "OAuth redirectUri does not match authorization request",
        );
    }

    // The account type chosen on the login surface travels with the OAuth
    // exchange body so the session issuance honors it like password login.
    let requested_scope = match requested_login_account_scope(&body) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let resolution = match crate::oauth_login::resolve_oauth_login_user(
        pg,
        &state.config,
        &policy,
        &state.oauth_login,
        &tenant_id,
        &runtime_app_id,
        environment,
        &provider,
        &code,
        Some(redirect_uri.as_str()),
        stored_state.pkce_verifier.as_deref(),
        stored_state.scope.as_deref(),
        current_user_id,
        stored_state.resource_account_id.as_deref(),
    )
    .await
    {
        Ok(resolution) => resolution,
        Err(error) => {
            if let Some((token, ticket)) = binding_ticket.as_ref() {
                let _ = login_binding::release_ticket(pg, token, ticket).await;
            }
            return if error.contains("not configured") || error.contains("exchange") {
                oauth_unavailable_error()
            } else if error.contains("auto registration") {
                appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_oauth_auto_registration_disabled",
                    &error,
                )
            } else {
                appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_oauth_session_create_failed",
                    &error,
                )
            };
        }
    };
    if let Some((token, ticket)) = binding_ticket.as_ref() {
        match resolution {
            crate::oauth_login::OAuthLoginResolution::User(user) if user.id == ticket.user_id => {
                return finish_login_binding_session(&state, ticket.clone(), &user).await;
            }
            _ => {
                let _ = login_binding::release_ticket(pg, token, ticket).await;
                return login_binding_error_response(
                    StatusCode::CONFLICT,
                    "iam_login_binding_account_conflict",
                    "the provider account could not be linked to the account completing this binding",
                );
            }
        }
    }
    let device_id = resolve_request_device_id(&body);
    respond_oauth_login_resolution(
        &state,
        pg,
        resolution,
        &tenant_id,
        &runtime_app_id,
        ctx.app_id().unwrap_or(&runtime_app_id),
        &format!("oauth:{provider}"),
        device_id.as_deref(),
        requested_scope,
    )
    .await
}

/// Turns an OAuth identity resolution into an HTTP response.
///
/// A resolved identity records the login audit trail and issues the session; a
/// pending phone association is persisted as a one-time ticket and answered
/// with a challenge body that carries no session tokens at all.
async fn respond_oauth_login_resolution(
    state: &LocalIamState,
    pg: &PgPool,
    resolution: crate::oauth_login::OAuthLoginResolution,
    tenant_id: &str,
    runtime_app_id: &str,
    policy_app_id: &str,
    login_channel: &str,
    device_id: Option<&str>,
    requested_scope: Option<LoginAccountScope>,
) -> Response {
    let challenge = match resolution {
        crate::oauth_login::OAuthLoginResolution::User(user) => {
            crate::security_events::record_login_success(
                pg,
                &user.tenant_id,
                &user.id,
                login_channel,
                "oauth",
            )
            .await;
            crate::audit_events::record_login_success(
                pg,
                &state.config,
                &user.id,
                login_channel,
                "oauth",
                &user.tenant_id,
            )
            .await;
            return create_authenticated_session_response(
                state,
                &user,
                runtime_app_id,
                policy_app_id,
                device_id,
                requested_scope,
                SessionPhase::Login,
            )
            .await;
        }
        crate::oauth_login::OAuthLoginResolution::PhoneBindingRequired(challenge) => challenge,
        crate::oauth_login::OAuthLoginResolution::AccountConflict => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_account_link_conflict",
                "the provider account is already linked to another IAM account; sign out or use that account",
            )
        }
    };

    let binding = crate::oauth_phone_binding::PendingOAuthPhoneBinding::new(
        tenant_id,
        runtime_app_id,
        &challenge.profile,
        &challenge.integration_id,
        challenge.reason.as_str(),
        challenge.channel,
        challenge.masked_phone.clone(),
        challenge.masked_email.clone(),
        crate::ephemeral::OAUTH_PHONE_BINDING_TTL_MILLIS,
        device_id,
    );
    match crate::oauth_phone_binding::issue_ticket(pg, &binding).await {
        Ok(token) => appbase_ok(crate::oauth_phone_binding::challenge_json(&token, &binding)),
        Err(crate::oauth_phone_binding::OAuthPhoneBindingError::Storage(error)) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            &error,
        ),
        Err(_) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_phone_binding_unavailable",
            "OAuth phone binding is temporarily unavailable",
        ),
    }
}

async fn handle_oauth_callback_get(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Path(provider_code): Path<String>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    // Same as `create_oauth_session`: the signed-in client may carry its
    // session credentials through the provider callback; the OAuth state still
    // authorizes the exchange, not the credential.
    let code = query.get("code").cloned();
    let Some(code) = code else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_code_required",
            "OAuth authorization code is required",
        );
    };
    create_oauth_session(
        State(state),
        ctx,
        headers,
        Json(json!({
            "provider": provider_code,
            "code": code,
            "state": query.get("state").cloned(),
        })),
    )
    .await
}

async fn handle_oauth_callback_post(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Path(provider_code): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }

    let mut payload = body;
    if payload.get("provider").is_none() {
        payload["provider"] = json!(provider_code);
    }

    create_oauth_session(State(state), ctx, headers, Json(payload)).await
}

async fn create_oauth_mini_program_session(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let code = optional_string(body.get("jsCode"))
        .or_else(|| optional_string(body.get("js_code")))
        .or_else(|| optional_string(body.get("code")));
    let Some(code) = code else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_wechat_mini_program_code_required",
            "WeChat mini program jsCode is required",
        );
    };
    let surface_code = optional_string(body.get("surfaceCode"))
        .or_else(|| optional_string(body.get("surface_code")));
    // The mini program may attach a `getPhoneNumber` grant. WeChat minted that
    // code only after the person confirmed the phone prompt, so the resulting
    // number is verified and may anchor the account association.
    let phone_code =
        optional_string(body.get("phoneCode")).or_else(|| optional_string(body.get("phone_code")));
    let tenant_id = match require_credential_entry_tenant_id(&ctx) {
        Ok(tenant_id) => tenant_id.to_owned(),
        Err(response) => return response,
    };
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let runtime_app_id = match resolve_credential_entry_runtime_app(pg, &ctx, &tenant_id).await {
        Ok(app_id) => app_id,
        Err(response) => return response,
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        &tenant_id,
        &format!(
            "oauth:wechat_mini_program:session:{}",
            crate::tokens::hash_token(&code)
        ),
    )
    .await
    {
        return response;
    }
    let policy = effective_account_binding_policy(&state, pg, Some(&tenant_id)).await;
    match crate::oauth_login::resolve_wechat_mini_program_login_user(
        pg,
        &policy,
        &tenant_id,
        &runtime_app_id,
        surface_code.as_deref(),
        &code,
        phone_code.as_deref(),
    )
    .await
    {
        Ok(resolution) => {
            let device_id = resolve_request_device_id(&body);
            respond_oauth_login_resolution(
                &state,
                pg,
                resolution,
                &tenant_id,
                &runtime_app_id,
                ctx.app_id().unwrap_or(&runtime_app_id),
                "wechat_mini_program",
                device_id.as_deref(),
                match requested_login_account_scope(&body) {
                    Ok(scope) => scope,
                    Err(response) => return response,
                },
            )
            .await
        }
        Err(error) if error.contains("not configured") => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_wechat_mini_program_not_configured",
            &error,
        ),
        Err(error) if error.contains("disabled") => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_wechat_mini_program_login_disabled",
            &error,
        ),
        Err(error) if error.contains("auto registration") => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_oauth_auto_registration_disabled",
            &error,
        ),
        Err(error) => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_wechat_mini_program_session_create_failed",
            &error,
        ),
    }
}

/// Requests the ownership-proof verification code for a pending OAuth phone
/// binding.
///
/// The ticket proves an OAuth identity is mid-association; it carries no
/// session. Only a phone the person can receive a code on is accepted, which is
/// exactly the proof that makes phone-based account association safe.
async fn create_oauth_phone_binding_verification_code_request(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let Some(token) = oauth_phone_binding_token(&body) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_phone_binding_token_required",
            "OAuth phone binding token is required",
        );
    };
    let channel = oauth_binding_channel(&body);
    let Some(target) = oauth_binding_target(&body, channel) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            match channel {
                sdkwork_iam_web_adapter::OauthAssociationChannel::Phone => "iam_phone_required",
                sdkwork_iam_web_adapter::OauthAssociationChannel::Email => "iam_email_required",
            },
            match channel {
                sdkwork_iam_web_adapter::OauthAssociationChannel::Phone => {
                    "phone number is required"
                }
                sdkwork_iam_web_adapter::OauthAssociationChannel::Email => {
                    "email address is required"
                }
            },
        );
    };
    let tenant_id = match require_credential_entry_tenant_id(&ctx) {
        Ok(tenant_id) => tenant_id.to_owned(),
        Err(response) => return response,
    };
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        &tenant_id,
        &format!(
            "oauth:{}_binding:code:{}",
            channel.as_str(),
            canonical_identity(&target)
        ),
    )
    .await
    {
        return response;
    }
    if let Some(response) = enforce_rate_limit(
        &state,
        &tenant_id,
        &format!(
            "oauth:{}_binding:code:ip:{}",
            channel.as_str(),
            client_ip_rate_limit_key(&headers)
        ),
    )
    .await
    {
        return response;
    }

    match crate::oauth_phone_binding::request_code(
        pg,
        &state.config,
        &tenant_id,
        &token,
        &target,
        channel,
    )
    .await
    {
        Ok(dev_code) => {
            let mut payload = serde_json::Map::new();
            payload.insert("accepted".to_string(), json!(true));
            payload.insert("scene".to_string(), json!(channel.verification_scene()));
            payload.insert("channel".to_string(), json!(channel.as_str()));
            payload.insert(
                "deliveryChannel".to_string(),
                json!(match channel {
                    sdkwork_iam_web_adapter::OauthAssociationChannel::Phone => "sms",
                    sdkwork_iam_web_adapter::OauthAssociationChannel::Email => "email",
                }),
            );
            if let Some(code) = dev_code {
                payload.insert("devCode".to_string(), json!(code));
            }
            appbase_ok(Value::Object(payload))
        }
        Err(error) => oauth_phone_binding_error_response(error),
    }
}

/// Completes a pending OAuth phone binding and issues the session.
async fn create_oauth_phone_binding_session(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let Some(token) = oauth_phone_binding_token(&body) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_phone_binding_token_required",
            "OAuth phone binding token is required",
        );
    };
    let channel = oauth_binding_channel(&body);
    let Some(target) = oauth_binding_target(&body, channel) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            match channel {
                sdkwork_iam_web_adapter::OauthAssociationChannel::Phone => "iam_phone_required",
                sdkwork_iam_web_adapter::OauthAssociationChannel::Email => "iam_email_required",
            },
            match channel {
                sdkwork_iam_web_adapter::OauthAssociationChannel::Phone => {
                    "phone number is required"
                }
                sdkwork_iam_web_adapter::OauthAssociationChannel::Email => {
                    "email address is required"
                }
            },
        );
    };
    let Some(code) = optional_string(body.get("verificationCode"))
        .or_else(|| optional_string(body.get("verification_code")))
        .or_else(|| optional_string(body.get("code")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_verification_code_required",
            "verification code is required",
        );
    };
    let tenant_id = match require_credential_entry_tenant_id(&ctx) {
        Ok(tenant_id) => tenant_id.to_owned(),
        Err(response) => return response,
    };
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    if let Some(response) = enforce_rate_limit(
        &state,
        &tenant_id,
        &format!(
            "oauth:{}_binding:complete:{}",
            channel.as_str(),
            canonical_identity(&target)
        ),
    )
    .await
    {
        return response;
    }

    let environment = request_runtime_environment(&ctx);
    let runtime_app_id = match resolve_credential_entry_runtime_app(pg, &ctx, &tenant_id).await {
        Ok(app_id) => app_id,
        Err(response) => return response,
    };
    let policy = match effective_public_account_binding_policy_for_runtime_app(
        &state,
        pg,
        Some(&tenant_id),
        Some(&runtime_app_id),
        environment,
        None,
    )
    .await
    {
        Ok(policy) => policy,
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_oauth_application_policy_invalid",
                &error,
            );
        }
    };
    match crate::oauth_phone_binding::complete(
        pg,
        &state.config,
        &policy,
        &tenant_id,
        &token,
        &target,
        channel,
        &code,
    )
    .await
    {
        Ok(completed) => {
            if let Err(error) = sdkwork_iam_web_adapter::validate_enabled_tenant_runtime_app(
                pg,
                &completed.tenant_id,
                &completed.runtime_app_id,
            )
            .await
            {
                return appbase_error(
                    StatusCode::UNAUTHORIZED,
                    "iam_runtime_app_id_invalid",
                    &error,
                );
            }
            crate::security_events::record_login_success(
                pg,
                &completed.user.tenant_id,
                &completed.user.id,
                &format!("oauth:{}", completed.provider),
                "oauth_phone_binding",
            )
            .await;
            crate::audit_events::record_login_success(
                pg,
                &state.config,
                &completed.user.id,
                &format!("oauth:{}", completed.provider),
                "oauth_phone_binding",
                &completed.user.tenant_id,
            )
            .await;
            let requested_scope = match requested_login_account_scope(&body) {
                Ok(scope) => scope,
                Err(response) => return response,
            };
            let policy_app_id = completed
                .policy_app_id
                .as_deref()
                .unwrap_or_else(|| ctx.app_id().unwrap_or(&completed.runtime_app_id));
            finish_authenticated_session_for_surface(
                &state,
                &completed.user,
                completed.qr_session_key.as_deref(),
                &completed.runtime_app_id,
                policy_app_id,
                completed.device_id.as_deref(),
                requested_scope,
                SessionPhase::Login,
            )
            .await
        }
        Err(error) => oauth_phone_binding_error_response(error),
    }
}

fn oauth_phone_binding_token(body: &Value) -> Option<String> {
    optional_string(body.get("continuationToken"))
        .or_else(|| optional_string(body.get("continuation_token")))
        .or_else(|| optional_string(body.get("oauthPhoneBindingToken")))
        .or_else(|| optional_string(body.get("oauth_phone_binding_token")))
}

/// The ownership-proof channel of a pending OAuth association.
///
/// Omitted means `phone`, preserving the original phone-only contract. The
/// channel always comes from the application's policy; this field only confirms
/// which challenge the client is completing.
fn oauth_binding_channel(body: &Value) -> sdkwork_iam_web_adapter::OauthAssociationChannel {
    let raw = optional_string(body.get("channel"))
        .or_else(|| optional_string(body.get("verifyType")))
        .or_else(|| optional_string(body.get("verify_type")))
        .unwrap_or_default();
    if raw.trim().eq_ignore_ascii_case("email") {
        sdkwork_iam_web_adapter::OauthAssociationChannel::Email
    } else {
        sdkwork_iam_web_adapter::OauthAssociationChannel::Phone
    }
}

fn oauth_binding_target(
    body: &Value,
    channel: sdkwork_iam_web_adapter::OauthAssociationChannel,
) -> Option<String> {
    let by_channel = match channel {
        sdkwork_iam_web_adapter::OauthAssociationChannel::Phone => {
            optional_string(body.get("phone"))
                .or_else(|| optional_string(body.get("phoneNumber")))
                .or_else(|| optional_string(body.get("phone_number")))
        }
        sdkwork_iam_web_adapter::OauthAssociationChannel::Email => {
            optional_string(body.get("email"))
                .or_else(|| optional_string(body.get("emailAddress")))
                .or_else(|| optional_string(body.get("email_address")))
        }
    };
    by_channel.or_else(|| optional_string(body.get("target")))
}

fn oauth_phone_binding_error_response(
    error: crate::oauth_phone_binding::OAuthPhoneBindingError,
) -> Response {
    use crate::oauth_phone_binding::OAuthPhoneBindingError as Error;
    match error {
        Error::TicketInvalid => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_phone_binding_invalid",
            "OAuth phone binding is invalid or expired",
        ),
        Error::PhoneInvalid(message) => {
            appbase_error(StatusCode::BAD_REQUEST, "iam_phone_invalid", &message)
        }
        Error::EmailInvalid(message) => {
            appbase_error(StatusCode::BAD_REQUEST, "iam_email_invalid", &message)
        }
        Error::CodeInvalid => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_verification_code_invalid",
            "verification code is invalid or expired",
        ),
        Error::VerificationUnavailable => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_contact_binding_verification_unavailable",
            "contact verification is not configured on this deployment",
        ),
        Error::RegistrationDisabled => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_oauth_auto_registration_disabled",
            "OAuth auto registration is disabled for this tenant",
        ),
        Error::AccountUnavailable => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_oauth_account_unavailable",
            "the contact belongs to an account that is not available for sign-in",
        ),
        Error::Storage(message) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            &message,
        ),
        Error::Resolution(message) => {
            tracing::error!(%message, "oauth phone binding resolution failed");
            appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_oauth_phone_binding_failed",
                "OAuth phone binding could not be completed",
            )
        }
    }
}

async fn list_oauth_account_links(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_headers(pg, &headers).await else {
        return iam_session_required_error();
    };

    let policy = effective_account_binding_policy(&state, pg, Some(&session.user.tenant_id)).await;
    if !oauth_binding_allowed(&policy, OauthBindingActionKind::List, None) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_oauth_binding_disabled",
            "OAuth account binding is disabled for this tenant",
        );
    }

    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, provider_code, integration_id, external_account_display_snapshot, linked_at, status, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_oauth_account_link \
         WHERE tenant_id = $1 AND user_id = $2 AND status = 'active' AND unlinked_at IS NULL \
         ORDER BY linked_at DESC \
         LIMIT $3 OFFSET $4"
 )   ))
    .bind(&session.user.tenant_id)
    .bind(&session.user.id)
    .bind(params.page_size)
    .bind(params.offset)
    .fetch_all(pg)
    .await;

    match rows {
        Ok(rows) => {
            let total = total_from_rows(&rows);
            let items: Vec<Value> = rows
                .into_iter()
                .map(|row| {
                    json!({
                        "accountLinkId": row.get::<String, _>(0),
                        "id": row.get::<String, _>(0),
                        "providerCode": row.get::<String, _>(1),
                        "integrationId": row.get::<String, _>(2),
                        "externalAccountDisplay": row.get::<Option<String>, _>(3),
                        "linkedAt": row.get::<String, _>(4),
                        "status": row.get::<String, _>(5),
                    })
                })
                .collect();
            appbase_ok(list_page_json(items, total, &params))
        }
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_account_links_list_failed",
            &format!("list oauth account links failed: {error}"),
        ),
    }
}

async fn delete_oauth_account_link(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Path(account_link_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_headers(pg, &headers).await else {
        return iam_session_required_error();
    };

    let policy = effective_account_binding_policy(&state, pg, Some(&session.user.tenant_id)).await;
    if !oauth_binding_allowed(&policy, OauthBindingActionKind::Unlink, None) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_oauth_binding_unlink_disabled",
            "OAuth account unlink is disabled for this tenant",
        );
    }

    let provider_code = sqlx::query_scalar::<_, String>(
        "SELECT provider_code FROM iam_oauth_account_link \
         WHERE id = $1 AND tenant_id = $2 AND user_id = $3 AND status = 'active' AND unlinked_at IS NULL \
         LIMIT 1",
    )
    .bind(&account_link_id)
    .bind(&session.user.tenant_id)
    .bind(&session.user.id)
    .fetch_optional(pg)
    .await;

    let provider_code = match provider_code {
        Ok(Some(provider_code)) => provider_code,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_oauth_account_link_not_found",
                "OAuth account link was not found",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_oauth_account_link_lookup_failed",
                &format!("lookup oauth account link failed: {error}"),
            );
        }
    };

    if !oauth_binding_allowed(
        &policy,
        OauthBindingActionKind::Unlink,
        Some(provider_code.as_str()),
    ) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_oauth_provider_unlink_disabled",
            "OAuth unlink is disabled for this provider",
        );
    }

    // Unlinking the last sign-in method would strand the account: the person
    // keeps their data but has no way left to authenticate.
    match crate::contacts::count_remaining_login_methods(
        pg,
        &session.user,
        None,
        Some(&account_link_id),
    )
    .await
    {
        Ok(0) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_last_login_method_required",
                "cannot unlink the last sign-in method of the account",
            );
        }
        Ok(_) => {}
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_oauth_account_link_lookup_failed",
                &error,
            );
        }
    }

    let now = chrono::Utc::now().to_rfc3339();
    let updated = sqlx::query(
        "UPDATE iam_oauth_account_link \
         SET status = 'unlinked', unlinked_at = $4, updated_at = $4 \
         WHERE id = $1 AND tenant_id = $2 AND user_id = $3 AND status = 'active' AND unlinked_at IS NULL",
    )
    .bind(&account_link_id)
    .bind(&session.user.tenant_id)
    .bind(&session.user.id)
    .bind(&now)
    .execute(pg)
    .await;

    match updated {
        Ok(result) if result.rows_affected() > 0 => StatusCode::NO_CONTENT.into_response(),
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_account_link_not_found",
            "OAuth account link was not found",
        ),
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_account_link_unlink_failed",
            &format!("unlink oauth account link failed: {error}"),
        ),
    }
}

async fn list_oauth_grants(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_headers(pg, &headers).await else {
        return iam_session_required_error();
    };

    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search = list_search_pattern(&query);
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, provider_code, integration_id, grant_owner_kind, flow_kind, status, issued_at, created_at, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_oauth_grant \
         WHERE tenant_id = $1 AND user_id = $2 AND status = 'active' \
           AND ($5::text IS NULL OR LOWER(provider_code) LIKE $5 OR LOWER(integration_id) LIKE $5) \
         ORDER BY created_at DESC, id \
         LIMIT $3 OFFSET $4"
 )   ))
    .bind(&session.user.tenant_id)
    .bind(&session.user.id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(search)
    .fetch_all(pg)
    .await;

    match rows {
        Ok(rows) => {
            let total = total_from_rows(&rows);
            let items: Vec<Value> = rows
                .into_iter()
                .map(|row| {
                    json!({
                        "createdAt": row.get::<String, _>(7),
                        "flowKind": row.get::<String, _>(4),
                        "grantId": row.get::<String, _>(0),
                        "grantOwnerKind": row.get::<String, _>(3),
                        "id": row.get::<String, _>(0),
                        "integrationId": row.get::<String, _>(2),
                        "issuedAt": row.get::<Option<String>, _>(6),
                        "providerCode": row.get::<String, _>(1),
                        "status": row.get::<String, _>(5),
                    })
                })
                .collect();
            appbase_ok(list_page_json(items, total, &params))
        }
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_grants_list_failed",
            &format!("list oauth grants failed: {error}"),
        ),
    }
}

async fn delete_oauth_grant(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Path(grant_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_headers(pg, &headers).await else {
        return iam_session_required_error();
    };

    let now = chrono::Utc::now().to_rfc3339();
    let updated = sqlx::query(
        "UPDATE iam_oauth_grant \
         SET status = 'revoked', revoked_at = $4, updated_at = $4 \
         WHERE id = $1 AND tenant_id = $2 AND user_id = $3 AND status = 'active'",
    )
    .bind(&grant_id)
    .bind(&session.user.tenant_id)
    .bind(&session.user.id)
    .bind(&now)
    .execute(pg)
    .await;

    match updated {
        Ok(result) if result.rows_affected() > 0 => StatusCode::NO_CONTENT.into_response(),
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_grant_not_found",
            "OAuth grant was not found",
        ),
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_oauth_grant_delete_failed",
            &format!("revoke oauth grant failed: {error}"),
        ),
    }
}

async fn retrieve_current_user(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    match resolve_session_from_context(pg, &ctx).await {
        Some(session) => appbase_ok(user_to_json(&session.user)),
        None => iam_session_required_error(),
    }
}

async fn update_current_user(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };

    if body.get("email").is_some() || body.get("phone").is_some() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_contact_update_forbidden",
            "email and phone must be updated through contact binding endpoints",
        );
    }

    let display_name = optional_string(body.get("displayName"))
        .or_else(|| optional_string(body.get("display_name")))
        .or_else(|| optional_string(body.get("nickname")))
        .or_else(|| optional_string(body.get("name")));

    match update_current_user_profile(pg, &session.user, display_name).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_user_update_failed",
            &error,
        ),
    }
}

async fn update_current_user_password(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };

    if let Some(response) = enforce_rate_limit(
        &state,
        &session.user.tenant_id,
        &format!("iam:password_update:{}", session.user.id),
    )
    .await
    {
        return response;
    }

    let Some(current_password) = read_password(body.get("oldPassword"))
        .or_else(|| read_password(body.get("currentPassword")))
        .or_else(|| read_password(body.get("old_password")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_current_password_required",
            "current password is required",
        );
    };
    let Some(new_password) = read_password(body.get("newPassword"))
        .or_else(|| read_password(body.get("password")))
        .or_else(|| read_password(body.get("new_password")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_new_password_required",
            "new password is required",
        );
    };
    let Some(confirm_password) = read_password(body.get("confirmPassword"))
        .or_else(|| read_password(body.get("confirm_password")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_password_confirmation_required",
            "password confirmation is required",
        );
    };
    if new_password != confirm_password {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_password_confirmation_mismatch",
            "password confirmation does not match",
        );
    }
    if !password_is_within_policy(&new_password, &state.config) {
        return password_policy_violation_error(&state.config);
    }

    match change_current_user_password(
        pg,
        &state.config,
        &session.user,
        &current_password,
        &new_password,
    )
    .await
    {
        Ok(()) => {
            // A password change invalidates every other credential holder: a
            // stolen session must not outlive the rotation. The session that
            // performed the change keeps working so the caller is not logged
            // out of the device it just used.
            if let Err(error) = revoke_sessions_except(
                pg,
                &session.user.tenant_id,
                &session.user.id,
                Some(&session.session_id),
            )
            .await
            {
                return appbase_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "iam_session_revoke_failed",
                    &error,
                );
            }
            crate::security_events::record_password_changed(
                pg,
                &session.user.tenant_id,
                &session.user.id,
            )
            .await;
            appbase_ok(json!({ "updated": true }))
        }
        Err(error) if error.contains("invalid") => appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_current_password_invalid",
            "current password is invalid",
        ),
        Err(error) if error.contains("policy") => password_policy_violation_error(&state.config),
        Err(error) if error.contains("recently") => {
            appbase_error(StatusCode::BAD_REQUEST, "iam_password_reused", &error)
        }
        Err(error) if error.contains("differ") => {
            appbase_error(StatusCode::BAD_REQUEST, "iam_password_unchanged", &error)
        }
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_password_update_failed",
            &error,
        ),
    }
}

async fn create_current_user_email_binding(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    create_current_user_contact_binding(&state, &ctx, ContactBindingKind::Email, &body).await
}

async fn create_current_user_phone_binding(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    create_current_user_contact_binding(&state, &ctx, ContactBindingKind::Phone, &body).await
}

async fn create_current_user_contact_binding(
    state: &LocalIamState,
    ctx: &WebRequestContext,
    kind: ContactBindingKind,
    body: &Value,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let Some(session) = resolve_session_from_context(pg, ctx).await else {
        return iam_session_required_error();
    };

    let policy = effective_account_binding_policy(state, pg, Some(&session.user.tenant_id)).await;
    let action = contact_binding_action_for_user(&session.user, kind, false);
    if !contact_binding_allowed(&policy, action) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_contact_binding_disabled",
            "contact binding is disabled for this tenant",
        );
    }

    if let Some(response) = enforce_rate_limit(
        state,
        &session.user.tenant_id,
        &contact_rate_limit_bucket(kind, &session.user.id),
    )
    .await
    {
        return response;
    }

    let target_key = match kind {
        ContactBindingKind::Email => "email",
        ContactBindingKind::Phone => "phone",
    };
    let Some(target) = optional_string(body.get(target_key)) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_contact_target_required",
            "contact target is required",
        );
    };
    let verification_code = optional_string(body.get("verificationCode"))
        .or_else(|| optional_string(body.get("verification_code")))
        .or_else(|| optional_string(body.get("code")));
    let require_verification = policy.contact_binding.require_verification;
    if require_verification
        && verification_code
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty())
            .is_none()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_verification_code_required",
            "verification code is required",
        );
    }

    match bind_contact_for_user(
        pg,
        &state.config,
        &session.user,
        kind,
        &target,
        verification_code.as_deref(),
        require_verification,
    )
    .await
    {
        Ok(user) => appbase_ok(user_to_json(&user)),
        Err(error) if error.contains("verification code is invalid") => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_verification_code_invalid",
            &error,
        ),
        Err(error) if error.contains("not configured") => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_verification_unavailable",
            &error,
        ),
        Err(error) if error.contains("already bound") => {
            appbase_error(StatusCode::CONFLICT, "iam_contact_already_bound", &error)
        }
        Err(error) if error.contains("email address is invalid") => {
            appbase_error(StatusCode::BAD_REQUEST, "iam_email_invalid", &error)
        }
        Err(error) if error.contains("phone number is invalid") => {
            appbase_error(StatusCode::BAD_REQUEST, "iam_phone_invalid", &error)
        }
        Err(error) if error.contains("required") => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_contact_target_required",
            &error,
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_contact_bind_failed",
            &error,
        ),
    }
}

async fn delete_current_user_email_binding(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    delete_current_user_contact_binding(&state, &ctx, ContactBindingKind::Email, &body).await
}

async fn delete_current_user_phone_binding(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    delete_current_user_contact_binding(&state, &ctx, ContactBindingKind::Phone, &body).await
}

async fn delete_current_user_contact_binding(
    state: &LocalIamState,
    ctx: &WebRequestContext,
    kind: ContactBindingKind,
    body: &Value,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let Some(session) = resolve_session_from_context(pg, ctx).await else {
        return iam_session_required_error();
    };

    let policy = effective_account_binding_policy(state, pg, Some(&session.user.tenant_id)).await;
    let action = contact_binding_action_for_user(&session.user, kind, true);
    if !contact_binding_allowed(&policy, action) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_contact_binding_unbind_disabled",
            "contact unbind is disabled for this tenant",
        );
    }

    if let Some(response) = enforce_rate_limit(
        state,
        &session.user.tenant_id,
        &contact_rate_limit_bucket(kind, &session.user.id),
    )
    .await
    {
        return response;
    }

    let Some(password) = read_password(body.get("password"))
        .or_else(|| read_password(body.get("currentPassword")))
        .or_else(|| read_password(body.get("oldPassword")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_current_password_required",
            "current password is required to unbind contact",
        );
    };

    match unbind_contact_for_user(pg, &session.user, kind, &password).await {
        Ok(user) => appbase_ok(user_to_json(&user)),
        Err(error) if error.contains("invalid") => appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_current_password_invalid",
            "current password is invalid",
        ),
        Err(error) if error.contains("last login contact") => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_contact_unbind_forbidden",
            &error,
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_contact_unbind_failed",
            &error,
        ),
    }
}

/// Create the pending authorization state the hosted web login completes.
///
/// This is the anonymous bootstrap for the first-party desktop browser login:
/// the hosted OAuth page stays on its own origin, calls this endpoint with the
/// authorization request, authenticates the user, and then completes the state
/// through `authorizations.completions.create`. It never redirects; the OAuth
/// protocol GET endpoint remains the standard redirecting entry for external
/// clients.
async fn create_oauth_authorization(
    State(state): State<LocalIamState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(client_id) = optional_string(body.get("clientId").or_else(|| body.get("client_id")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_authorize_invalid",
            "OAuth clientId is required",
        );
    };

    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!("oauth:authorize:{client_id}"),
    )
    .await
    {
        return response;
    }

    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };

    let Some(redirect_uri) =
        optional_string(body.get("redirectUri").or_else(|| body.get("redirect_uri")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_authorize_invalid",
            "OAuth redirect_uri is required",
        );
    };
    let Some(state_param) = optional_string(body.get("state")) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_authorize_invalid",
            "OAuth state is required",
        );
    };
    let Some(code_challenge) = optional_string(
        body.get("codeChallenge")
            .or_else(|| body.get("code_challenge")),
    ) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_authorize_invalid",
            "OAuth code_challenge is required for public clients",
        );
    };

    let request = sdkwork_iam_web_adapter::AuthorizeRequest {
        client_id,
        redirect_uri,
        response_type: optional_string(
            body.get("responseType")
                .or_else(|| body.get("response_type")),
        )
        .unwrap_or_else(|| "code".to_string()),
        scope: optional_string(body.get("scope"))
            .unwrap_or_else(|| "openid profile offline_access".to_string()),
        state: Some(state_param),
        code_challenge: Some(code_challenge),
        code_challenge_method: optional_string(
            body.get("codeChallengeMethod")
                .or_else(|| body.get("code_challenge_method")),
        )
        .or_else(|| Some("S256".to_string())),
        tenant_id: optional_string(body.get("tenantId").or_else(|| body.get("tenant_id"))),
    };

    let client = match sdkwork_iam_web_adapter::resolve_relying_party_client(
        pg,
        &request.client_id,
        request.tenant_id.as_deref(),
    )
    .await
    {
        Ok(client) => client,
        Err(error) => {
            return appbase_error(StatusCode::BAD_REQUEST, "iam_oauth_client_invalid", &error)
        }
    };
    let scopes = match sdkwork_iam_web_adapter::validate_authorize_request(&request, &client) {
        Ok(scopes) => scopes,
        Err(error) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_oauth_authorize_invalid",
                &error,
            )
        }
    };

    match sdkwork_iam_web_adapter::create_pending_authorization_state(
        pg, &client, &request, &scopes,
    )
    .await
    {
        Ok((authorization_state_id, _login_url)) => {
            let expires_at = chrono::Utc::now()
                + chrono::Duration::seconds(
                    sdkwork_iam_web_adapter::AUTHORIZATION_CODE_TTL_SECONDS,
                );
            appbase_created(json!({
                "item": {
                    "authorizationStateId": authorization_state_id,
                    "expiresAt": expires_at.to_rfc3339(),
                },
            }))
        }
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_oauth_authorization_create_failed",
            &error,
        ),
    }
}

async fn complete_oauth_authorization(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Path(authorization_state_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_headers(pg, &headers).await else {
        return iam_session_required_error();
    };

    match sdkwork_iam_web_adapter::complete_authorization_state(
        pg,
        &authorization_state_id,
        &session.context,
    )
    .await
    {
        Ok(completion) => appbase_created(json!({
            "item": {
                "authorizationCode": completion.authorization_code,
                "redirectUrl": completion.redirect_url,
            },
        })),
        Err(error) => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_authorization_completion_failed",
            &error,
        ),
    }
}

/// Unified browser/native OAuth session exchange: Web, desktop, and mobile
/// clients open the OAuth authorize endpoint, complete login on the hosted
/// web surface, and return `code` + `state` to their redirect URI. This
/// endpoint redeems that PKCE-bound authorization code for a standard
/// dual-token IAM session; the optional `surface` parameter identifies the
/// app surface (`web`, `h5`, `desktop`, `ios`, `android`) and is validated
/// against the registered redirect URI.
async fn create_oauth_session_exchange(
    State(state): State<LocalIamState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(client_id) = optional_string(body.get("clientId"))
        .or_else(|| optional_string(body.get("client_id")))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_client_required",
            "OAuth clientId is required",
        );
    };
    let Some(authorization_code) = optional_string(body.get("authorizationCode"))
        .or_else(|| optional_string(body.get("authorization_code")))
        .or_else(|| optional_string(body.get("code")))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_code_required",
            "OAuth authorizationCode is required",
        );
    };
    let Some(redirect_uri) = optional_string(body.get("redirectUri"))
        .or_else(|| optional_string(body.get("redirect_uri")))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_redirect_uri_required",
            "OAuth redirectUri is required",
        );
    };
    let surface = optional_string(body.get("surface"))
        .or_else(|| optional_string(body.get("surfaceKind")))
        .or_else(|| optional_string(body.get("surface_kind")));
    if let Err(error) = sdkwork_iam_web_adapter::validate_session_exchange_surface(
        surface.as_deref(),
        &redirect_uri,
    ) {
        return appbase_error(StatusCode::BAD_REQUEST, "iam_oauth_surface_invalid", &error);
    }
    let code_verifier = optional_string(body.get("codeVerifier"))
        .or_else(|| optional_string(body.get("code_verifier")));
    let client_secret = optional_string(body.get("clientSecret"))
        .or_else(|| optional_string(body.get("client_secret")));
    let device_id =
        optional_string(body.get("deviceId")).or_else(|| optional_string(body.get("device_id")));
    let device_id = match normalize_session_device_id(device_id.as_deref()) {
        Ok(device_id) => device_id,
        Err(error) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_oauth_device_id_invalid",
                &error,
            );
        }
    };

    if let Some(response) = enforce_rate_limit(
        &state,
        LOCAL_EPHEMERAL_SCOPE,
        &format!("oauth:session_exchange:{}", canonical_identity(&client_id)),
    )
    .await
    {
        return response;
    }

    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };

    let client =
        match sdkwork_iam_web_adapter::resolve_relying_party_client(&pg, &client_id, None).await {
            Ok(client) => client,
            Err(error) => {
                return appbase_error(StatusCode::UNAUTHORIZED, "iam_oauth_client_invalid", &error);
            }
        };

    let redeemed = match sdkwork_iam_web_adapter::redeem_authorization_code_session_context(
        &pg,
        &client,
        &authorization_code,
        &redirect_uri,
        code_verifier.as_deref(),
        client_secret.as_deref(),
    )
    .await
    {
        Ok(redeemed) => redeemed,
        Err(error) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_oauth_session_exchange_failed",
                &error,
            );
        }
    };

    let Some(user) = load_user_by_id(&pg, &redeemed.tenant_id, &redeemed.user_id)
        .await
        .ok()
        .flatten()
    else {
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_oauth_session_exchange_failed",
            "OAuth authorization code owner is not an active user",
        );
    };

    // The hosted web surface already resolved the personal/organization login
    // choice before completing the authorization, so the grant's organization
    // scope (platform sentinel "0" for personal login) becomes the session
    // scope directly — no second login-context challenge.
    let organization_id =
        if redeemed.organization_id.trim().is_empty() || redeemed.organization_id.trim() == "0" {
            None
        } else {
            Some(redeemed.organization_id.clone())
        };
    let session_ttl_seconds = state.session_ttl_seconds(&user.tenant_id).await;
    let session = match create_session_record_with_device(
        &pg,
        &state.config,
        &user,
        organization_id,
        &redeemed.app_id,
        device_id.as_deref(),
        session_ttl_seconds,
    )
    .await
    {
        Ok(session) => session,
        Err(error) => {
            tracing::error!(%error, "desktop browser-login session creation failed");
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_session_create_failed",
                &error,
            );
        }
    };

    crate::security_events::record_login_success(
        &pg,
        &user.tenant_id,
        &user.id,
        "oauth:sdkwork",
        "oauth",
    )
    .await;
    crate::audit_events::record_login_success(
        &pg,
        &state.config,
        &user.id,
        "oauth:sdkwork",
        "oauth",
        &user.tenant_id,
    )
    .await;

    appbase_created(json!({ "item": session_to_json(&session) }))
}

async fn retrieve_runtime(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let defaults = sdkwork_iam_web_adapter::RuntimeAuthMetadataInput {
        environment: state.config.environment.clone(),
        deployment_mode: "saas".to_string(),
        supports_local_credentials: true,
        supports_session_exchange: true,
        sdkwork_oauth_provider_enabled: true,
    };

    let pg_result = postgres_pool_or_error(&state);
    let mut effective_tenant_id = ctx
        .tenant_id()
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let mut effective_app_id = ctx
        .app_id()
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    // The hosted OAuth authorization page is rendered by the platform
    // application, but the account-type and SSO policy it must honour belongs
    // to the relying party being authorized. Resolve that client's deploy
    // application anchor here; the caller's own app context would otherwise
    // apply the platform's policy to every native client.
    let requested_client_id = query
        .get("client_id")
        .or_else(|| query.get("clientId"))
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if let Some(client_id) = requested_client_id {
        let pg = match pg_result.as_ref() {
            Ok(pg) => *pg,
            Err(_) => {
                return postgres_pool_or_error(&state)
                    .err()
                    .expect("error response")
            }
        };
        match sdkwork_iam_web_adapter::resolve_relying_party_client(
            pg,
            &client_id,
            effective_tenant_id.as_deref(),
        )
        .await
        {
            Ok(client) => {
                effective_tenant_id = Some(client.tenant_id);
                effective_app_id = client.deploy_application_id;
            }
            Err(error) => {
                return appbase_error(StatusCode::BAD_REQUEST, "iam_oauth_client_invalid", &error);
            }
        }
    }

    let payload = match pg_result.as_ref() {
        Ok(pg) => {
            let pg = *pg;
            let resolved_tenant_id = effective_tenant_id.clone();

            let input = if let (Some(tenant_id), Some(app_id)) =
                (resolved_tenant_id.as_deref(), effective_app_id.as_deref())
            {
                sdkwork_iam_web_adapter::load_runtime_auth_metadata_input(
                    pg, tenant_id, app_id, &defaults,
                )
                .await
                .unwrap_or(defaults)
            } else {
                defaults
            };

            let policy =
                effective_public_account_binding_policy(&state, pg, resolved_tenant_id.as_deref())
                    .await;
            let oauth_tenant_id = resolved_tenant_id
                .as_deref()
                .filter(|value| !value.is_empty())
                .unwrap_or(LOCAL_EPHEMERAL_SCOPE);
            let oauth_providers = match crate::oauth_login::list_login_enabled_providers(
                Some(pg),
                oauth_tenant_id,
                effective_app_id.as_deref(),
                &policy,
                &crate::oauth_login::OAuthLoginContext::new(),
                None,
            )
            .await
            {
                Ok(items) => items
                    .into_iter()
                    .map(|provider| {
                        json!({
                            "providerCode": provider.get("providerCode").cloned().unwrap_or(Value::Null),
                            "regionGroup": provider.get("regionGroup").cloned().unwrap_or(Value::Null),
                        })
                    })
                    .collect::<Vec<_>>(),
                Err(error) => {
                    return appbase_error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "iam_runtime_oauth_providers_failed",
                        &error,
                    );
                }
            };
            sdkwork_iam_web_adapter::build_runtime_auth_metadata_json(
                &policy,
                &oauth_providers,
                &input,
            )
        }
        Err(_) => sdkwork_iam_web_adapter::default_runtime_auth_metadata_json(&defaults),
    };

    // Per-application login verification configuration: the saved row for the
    // application this request targets (deployment default when none exists).
    // The login surface reads this to offer only the enabled account types;
    // enforcement happens again server-side on every credential entry.
    let mut payload = payload;
    let runtime_environment = request_runtime_environment(&ctx)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            sdkwork_iam_web_adapter::canonical_environment_key(&state.config.environment)
        });
    let login_entry = match (
        pg_result.as_ref().map(|pg| *pg),
        effective_tenant_id.as_deref(),
        effective_app_id.as_deref(),
    ) {
        (Ok(pg), Some(tenant_id), Some(app_id)) => {
            resolve_runtime_login_entry(pg, tenant_id, app_id, &runtime_environment).await
        }
        _ => json!({ "state": "UNAVAILABLE" }),
    };
    if let Some(auth) = payload.get_mut("auth").and_then(Value::as_object_mut) {
        auth.insert("loginEntry".to_owned(), login_entry);
    }
    let scope_policy = state
        .account_scope_policy_for_app(
            effective_tenant_id
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(LOCAL_EPHEMERAL_SCOPE),
            effective_app_id.as_deref(),
        )
        .await;
    let scope_policy_json = json!({
        "personalLoginEnabled": scope_policy.personal_login_enabled,
        "enterpriseLoginEnabled": scope_policy.enterprise_login_enabled,
        "personalRegistrationEnabled": scope_policy.personal_registration_enabled,
        "enterpriseRegistrationEnabled": scope_policy.enterprise_registration_enabled,
    });
    if let Some(object) = payload.as_object_mut() {
        // The policy is reported twice on purpose: at the top level for hosts
        // that merge the whole runtime document, and inside `auth` so a host
        // that hands `data.auth` straight to the canonical metadata resolver
        // still gets the per-application registration switches alongside the
        // method list. Without the nested copy that resolver would advertise
        // both account types even when the application closed one.
        object.insert("accountScopePolicy".to_owned(), scope_policy_json.clone());
        if let Some(auth) = object.get_mut("auth").and_then(Value::as_object_mut) {
            auth.insert("accountScopePolicy".to_owned(), scope_policy_json);
        }
    }

    appbase_ok(payload)
}

async fn retrieve_verification_policy(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
) -> Response {
    let account_binding = match postgres_pool_or_error(&state) {
        Ok(pg) => {
            let policy = effective_public_account_binding_policy(
                &state,
                pg,
                ctx.tenant_id().filter(|value| !value.is_empty()),
            )
            .await;
            account_binding_policy_to_json(&policy)
        }
        Err(_) => account_binding_policy_to_json(&default_account_binding_policy()),
    };
    // Code login is available with a dev fixed code, an explicitly
    // enabled messaging store, or a co-deployed messaging database —
    // matching the consumer-side `messaging_verification_usable` gate so
    // the login UI never hides a method the server would accept.
    let code_login_enabled = code_login_enabled_for_config(&state.config)
        || match postgres_pool_or_error(&state) {
            Ok(pg) => sdkwork_iam_web_adapter::messaging_verification_tables_available(pg).await,
            Err(_) => false,
        };
    // The QR login capability follows the tenant master switch configured in
    // the backend-admin scan-login settings; a database failure keeps the
    // previous fail-open behavior so the login surface stays usable.
    let qr_login_enabled = match postgres_pool_or_error(&state) {
        Ok(pg) => {
            let tenant_id = ctx
                .tenant_id()
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| "__local__".to_string());
            crate::scan_login::load_scan_login_enabled(pg, &tenant_id)
                .await
                .unwrap_or(true)
        }
        Err(_) => true,
    };
    // Registration availability is a saved per-application policy, not a
    // constant: the sign-up surface must not advertise registration when the
    // deployment switched both account types off. A database failure keeps the
    // historical permissive answer, because the registration endpoint enforces
    // the policy again and hiding the whole feature on a transient read error
    // would be the worse failure.
    let registration_enabled = match postgres_pool_or_error(&state) {
        Ok(_pg) => {
            let scope_policy = state
                .account_scope_policy_for_app(
                    ctx.tenant_id()
                        .filter(|value| !value.trim().is_empty())
                        .unwrap_or(LOCAL_EPHEMERAL_SCOPE),
                    ctx.app_id(),
                )
                .await;
            scope_policy.registration_enabled(LoginAccountScope::Personal)
                || scope_policy.registration_enabled(LoginAccountScope::Enterprise)
        }
        Err(_) => true,
    };

    appbase_ok(json!({
        "accountBinding": account_binding,
        "emailCodeLoginEnabled": code_login_enabled,
        "emailRegisterVerificationRequired": state.config.email_verification_required,
        "emailRegistrationVerificationRequired": state.config.email_verification_required,
        "passwordLoginEnabled": true,
        "phoneCodeLoginEnabled": code_login_enabled,
        "phoneRegisterVerificationRequired": state.config.phone_verification_required,
        "phoneRegistrationVerificationRequired": state.config.phone_verification_required,
        "qrLoginEnabled": qr_login_enabled,
        "registrationEnabled": registration_enabled
    }))
}

fn code_login_enabled_for_config(config: &LocalIamConfig) -> bool {
    fixed_verification_code_allowed(config)
        || sdkwork_iam_web_adapter::messaging_verification_enabled()
}

async fn retrieve_account_binding_policy(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
) -> Response {
    let policy = match postgres_pool_or_error(&state) {
        Ok(pg) => {
            effective_public_account_binding_policy(
                &state,
                pg,
                ctx.tenant_id().filter(|value| !value.is_empty()),
            )
            .await
        }
        Err(_) => default_account_binding_policy(),
    };

    appbase_ok(account_binding_policy_to_json(&policy))
}

async fn create_oauth_device_authorization(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    if let Some(response) = enforce_ephemeral_rate_limit(
        &state,
        &format!(
            "oauth:device_authorization:create:{}",
            client_ip_rate_limit_key(&headers)
        ),
    )
    .await
    {
        return response;
    }
    let purpose = optional_string(body.get("purpose")).unwrap_or_else(|| "login".to_string());
    if purpose != "login" && purpose != "register" {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_device_authorization_purpose_invalid",
            "OAuth device authorization purpose must be login or register",
        );
    }
    // The browser login entry is an anonymous QR operation. The application
    // `Access-Token`, when the caller sends one, scopes the QR session to that
    // tenant (the framework resolves it as optional tenant context on the
    // anonymous route); without one the session binds to the deployment's
    // resolved default tenant. The scanner proves identity when it completes
    // the flow; user credentials (`Authorization`, `X-API-Key`) are still
    // rejected above.
    let tenant_id = match ctx
        .tenant_id()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
    {
        Some(tenant_id) => tenant_id,
        None => {
            let pg = match postgres_pool_or_error(&state) {
                Ok(pg) => pg,
                Err(response) => return response,
            };
            match crate::directory::resolve_open_registration_tenant_id(pg).await {
                Ok(tenant_id) => tenant_id,
                Err(error) => {
                    return appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_oauth_device_authorization_tenant_unavailable",
                        &error,
                    );
                }
            }
        }
    };

    // The tenant master switch disables the whole QR surface. Existing QR
    // sessions (already scanned or waiting for scan) remain valid so a phone
    // that scanned just before the switch-off can still finish; only new QR
    // sessions are refused.
    if let Ok(pg) = postgres_pool_or_error(&state) {
        match crate::scan_login::load_scan_login_enabled(pg, &tenant_id).await {
            Ok(true) => {}
            Ok(false) => {
                return appbase_error(
                    StatusCode::CONFLICT,
                    "iam_oauth_scan_login_disabled",
                    "Scan login is disabled; enable it in admin first",
                );
            }
            Err(error) => {
                return appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_oauth_scan_login_modes_failed",
                    &error,
                );
            }
        }
    }

    let (qr_mode, mode_entry) =
        match resolve_oauth_device_authorization_qr_mode(&state, &body, &tenant_id, &purpose).await
        {
            Ok(mode) => mode,
            Err(error) => {
                return appbase_error(
                    StatusCode::CONFLICT,
                    "iam_oauth_scan_login_mode_unavailable",
                    &error,
                );
            }
        };
    let (qr_kind, provider_code) = crate::scan_login::parse_scan_login_qr_mode(&qr_mode);
    // The legacy `url_login_enabled` switch also gates the URL mode: an admin
    // that turned the switch off must not get URL-mode QR codes from the
    // login page (the registry filtering in `load_scan_login_modes` handles
    // auto-selected modes; this rejects an explicit `qrMode=url` request).
    if qr_kind == crate::scan_login::SCAN_LOGIN_MODE_URL {
        let Ok(pg) = postgres_pool_or_error(&state) else {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                "database pool is unavailable",
            );
        };
        match crate::scan_login::load_scan_login_url_login_enabled(pg, &tenant_id).await {
            Ok(true) => {}
            Ok(false) => {
                return appbase_error(
                    StatusCode::CONFLICT,
                    "iam_oauth_url_scan_login_disabled",
                    "URL scan login is disabled; enable it in admin first",
                );
            }
            Err(error) => {
                return appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_oauth_scan_login_modes_failed",
                    &error,
                );
            }
        }
    }
    let session_key = crate::tokens::generate_qr_session_key();
    let poll_secret = generate_opaque_token("qrpoll");
    let mut scan_token = crate::tokens::generate_scan_token();
    // WeChat's unrestricted mini-program code (getwxacodeunlimit) cannot carry
    // a query string on `page`; all per-code context must fit in the 32-char
    // `scene`. The scene therefore carries the purpose and the session key,
    // and for this mode the session key doubles as the scanner credential.
    if qr_kind == "mini_program_code" {
        scan_token = session_key.clone();
    }
    let fallback_url = build_oauth_device_authorization_entry_url(
        &headers,
        &session_key,
        &purpose,
        &poll_secret,
        &scan_token,
    );
    let (qr_content, qr_content_mode, qr_image_url) = match qr_kind.as_str() {
        "official_account" => {
            let requested_account = mode_entry
                .as_ref()
                .and_then(|mode| mode.account_id.as_deref())
                .map(str::to_string)
                .or_else(|| optional_string(body.get("accountId")));
            match create_official_account_qr_login(
                &state,
                &session_key,
                &tenant_id,
                requested_account.as_deref(),
            )
            .await
            {
                Ok(image_url) => (
                    image_url.clone(),
                    "official_account_image".to_string(),
                    Some(image_url),
                ),
                Err(error) => {
                    return appbase_error(
                        StatusCode::CONFLICT,
                        "iam_oauth_official_account_qr_unavailable",
                        &error,
                    );
                }
            }
        }
        "official_account_oauth" => {
            let account_id = mode_entry
                .as_ref()
                .and_then(|mode| mode.account_id.as_deref())
                .map(str::to_string)
                .or_else(|| optional_string(body.get("accountId")));
            let oauth_scope = mode_entry
                .as_ref()
                .and_then(|mode| mode.oauth_scope.as_deref());
            (
                build_oauth_device_authorization_h5_oauth_entry_url(
                    &headers,
                    &session_key,
                    &purpose,
                    &poll_secret,
                    &resolve_scan_login_h5_origin(&state, &headers, &tenant_id).await,
                    &scan_token,
                    account_id.as_deref(),
                    oauth_scope,
                ),
                "official_account_oauth".to_string(),
                None,
            )
        }
        "provider" => {
            match create_provider_scan_login(
                &state,
                &headers,
                provider_code.as_deref(),
                &session_key,
                &scan_token,
                &tenant_id,
            )
            .await
            {
                Ok(auth_url) => (
                    auth_url.clone(),
                    format!("provider:{}", provider_code.unwrap_or_default()),
                    None,
                ),
                Err(error) => {
                    return appbase_error(
                        StatusCode::CONFLICT,
                        "iam_oauth_provider_scan_login_unavailable",
                        &error,
                    );
                }
            }
        }
        "app" => (
            crate::directory::build_oauth_device_authorization_app_entry_url(
                mode_entry
                    .as_ref()
                    .and_then(|mode| mode.app_scheme.as_deref())
                    .unwrap_or("sdkwork-auth"),
                &session_key,
                &purpose,
                &scan_token,
            ),
            "app".to_string(),
            None,
        ),
        "deeplink" => (
            build_oauth_device_authorization_entry_url(
                &headers,
                &session_key,
                &purpose,
                "",
                &scan_token,
            ),
            "deeplink".to_string(),
            None,
        ),
        "mini_program_code" | "mini_program_url" => {
            match create_mini_program_scan_login_qr(
                &state,
                &tenant_id,
                &session_key,
                &purpose,
                &scan_token,
                mode_entry.as_ref(),
                qr_kind.as_str(),
            )
            .await
            {
                Ok((content, content_mode, image_url)) => (content, content_mode, image_url),
                Err(error) => {
                    return appbase_error(
                        StatusCode::CONFLICT,
                        "iam_oauth_mini_program_qr_unavailable",
                        &error,
                    );
                }
            }
        }
        _ => (
            build_oauth_device_authorization_h5_entry_url(
                &headers,
                &session_key,
                &purpose,
                &poll_secret,
                &resolve_scan_login_h5_origin(&state, &headers, &tenant_id).await,
                &scan_token,
            ),
            "url".to_string(),
            None,
        ),
    };
    // The device-authorization create operation is anonymous (no bootstrap
    // credential), so the request middleware cannot resolve the relying party
    // from a principal. Resolve its optional hosted-OAuth target here so a
    // follow-confirmed QR login still enforces that application's policy.
    let policy_app_id = match ctx
        .app_id()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
    {
        Some(app_id) => Some(app_id),
        None => {
            let requested_client_id = query
                .get("oauth_client_id")
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            match (requested_client_id, state.pool.as_postgres()) {
                (Some(client_id), Some(pg)) => {
                    match sdkwork_iam_web_adapter::resolve_relying_party_client(
                        pg,
                        &client_id,
                        Some(&tenant_id),
                    )
                    .await
                    {
                        Ok(client) => client.deploy_application_id,
                        Err(error) => {
                            return appbase_error(
                                StatusCode::BAD_REQUEST,
                                "iam_oauth_client_invalid",
                                &error,
                            )
                        }
                    }
                }
                _ => None,
            }
        }
    };
    let qr_session = LocalQrSession {
        completed_session: None,
        expire_time: current_millis() + 300_000,
        fallback_url,
        follow_login: None,
        organization_selection: None,
        owner_tenant_id: Some(tenant_id.clone()),
        policy_app_id,
        poll_secret,
        purpose,
        qr_content,
        qr_content_mode,
        qr_image_url,
        scan_token,
        session_exchanged: false,
        session_key,
        status: "pending".to_string(),
    };
    if let Err(error) =
        crate::ephemeral_pool::upsert_qr_session(&state.pool, LOCAL_EPHEMERAL_SCOPE, &qr_session)
            .await
    {
        return appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            &error,
        );
    }
    if let Ok(pg) = postgres_pool_or_error(&state) {
        crate::security_events::record_security_event(
            pg,
            &tenant_id,
            Some("0"),
            None,
            None,
            "oauth.qr.create",
            "info",
            json!({
                "purpose": &qr_session.purpose,
                "qrMode": &qr_mode,
            }),
        )
        .await;
    }
    appbase_ok(qr_session_create_json(&qr_session))
}

/// Resolves the requested QR login mode.
///
/// `qrMode` may be `url`, `official_account`, or `provider:<providerCode>`.
/// Explicit request values (and the `SDKWORK_IAM_DEFAULT_QR_LOGIN_MODE` env
/// override) win; otherwise the tenant's scan-login registry decides —
/// honoring a pinned `default_qr_mode` first, then the first enabled mode.
async fn resolve_oauth_device_authorization_qr_mode(
    state: &LocalIamState,
    body: &Value,
    tenant_id: &str,
    purpose: &str,
) -> Result<(String, Option<crate::scan_login::ScanLoginMode>), String> {
    let explicit_request =
        optional_string(body.get("qrMode")).or_else(|| optional_string(body.get("qr_mode")));
    let requested = explicit_request.clone().or_else(|| {
        std::env::var("SDKWORK_IAM_DEFAULT_QR_LOGIN_MODE")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    });
    let Ok(pg) = postgres_pool_or_error(state) else {
        return Ok((requested.unwrap_or_else(|| "url".to_string()), None));
    };
    let modes = crate::scan_login::load_scan_login_modes(pg, tenant_id)
        .await
        .unwrap_or_default();
    if let Some(requested) = requested.filter(|value| !value.trim().is_empty()) {
        let requested = requested.trim().to_string();
        if purpose == "register"
            && crate::scan_login::parse_scan_login_qr_mode(&requested).0 == "official_account"
        {
            return Err(format!(
                "scan login mode {requested} does not support the {purpose} purpose"
            ));
        }
        let matching = modes
            .iter()
            .find(|mode| mode.enabled && mode.qr_mode_value() == requested);
        if matching.is_some_and(|mode| !scan_login_mode_supports_purpose(mode, purpose)) {
            return Err(format!(
                "scan login mode {requested} does not support the {purpose} purpose"
            ));
        }
        let entry = matching.cloned();
        if entry.is_none() && explicit_request.is_some() && !modes.is_empty() {
            return Err(format!(
                "scan login mode {requested} is not enabled for this tenant"
            ));
        }
        // An env override naming a mode the administrator disabled must not
        // bypass the tenant registry, so an unmatched env value falls through
        // to the registry default instead of being honoured.
        if entry.is_some() || explicit_request.is_some() {
            return Ok((requested, entry));
        }
    }
    // A pinned default mode wins over the registry order.
    if let Some(pinned) = crate::scan_login::load_scan_login_default_mode(pg, tenant_id).await? {
        if let Some(mode) = modes.iter().find(|mode| {
            mode.enabled
                && mode.qr_mode_value() == pinned
                && scan_login_mode_supports_purpose(mode, purpose)
        }) {
            return Ok((mode.qr_mode_value(), Some(mode.clone())));
        }
    }
    let first_supported = modes
        .iter()
        .find(|mode| mode.enabled && scan_login_mode_supports_purpose(mode, purpose));
    match first_supported {
        Some(mode) => Ok((mode.qr_mode_value(), Some(mode.clone()))),
        // Follow-only official-account QR uses the webhook to resolve or create
        // a WeChat identity without going through the registration policy, so
        // it is never a registration mode. When the registry has enabled modes
        // but none supports registration, refuse instead of bypassing the
        // admin's disabled configuration with an implicit legacy `url` mode.
        None if purpose == "register" && modes.iter().any(|mode| mode.enabled) => {
            Err("no enabled scan login mode supports the register purpose".to_string())
        }
        None => Ok(("url".to_string(), None)),
    }
}

/// Whether a configured scan-login mode can serve the requested QR purpose.
///
/// `official_account` is the follow/SCAN event flow: it resolves (or creates)
/// the WeChat identity directly from the webhook and cannot run the explicit
/// registration policy. Every other mode either shows the H5/app registration
/// UI or completes through the scanner's own authenticated registration.
fn scan_login_mode_supports_purpose(
    mode: &crate::scan_login::ScanLoginMode,
    purpose: &str,
) -> bool {
    if purpose != "register" {
        return true;
    }
    crate::scan_login::parse_scan_login_qr_mode(&mode.qr_mode_value()).0 != "official_account"
}

/// Resolves the H5 mobile login origin for scan-login QR content: tenant
/// registry config first, then env override, then the request origin.
async fn resolve_scan_login_h5_origin(
    state: &LocalIamState,
    headers: &HeaderMap,
    tenant_id: &str,
) -> String {
    if let Ok(pg) = postgres_pool_or_error(state) {
        if let Ok(Some(origin)) = crate::scan_login::load_scan_login_h5_origin(pg, tenant_id).await
        {
            return origin;
        }
    }
    crate::directory::resolve_oauth_h5_login_entry_origin(headers)
}

/// Builds the OAuth authorization URL for a `provider:<code>` scan-login
/// mode. The QR content is the provider's authorization URL; scanning opens
/// it on the phone, the provider redirects back to the H5 callback screen
/// with `code`+`state`, and the H5 screen exchanges the code and completes
/// the QR session.
async fn create_provider_scan_login(
    state: &LocalIamState,
    headers: &HeaderMap,
    provider_code: Option<&str>,
    session_key: &str,
    scan_token: &str,
    requested_tenant: &str,
) -> Result<String, String> {
    let Some(provider_code) = provider_code.filter(|value| !value.trim().is_empty()) else {
        return Err("provider scan login requires a provider code".to_string());
    };
    let pg =
        postgres_pool_or_error(state).map_err(|_| "postgres pool is unavailable".to_string())?;
    let normalized = sdkwork_iam_web_adapter::normalize_oauth_provider_code(provider_code)
        .ok_or_else(|| "OAuth provider is invalid".to_string())?;

    let integration_tenant = if requested_tenant.is_empty() || requested_tenant == "__local__" {
        find_any_active_integration_tenant(pg, &normalized).await?
    } else {
        crate::oauth_login::find_active_integration_tenant_for_tenant(
            pg,
            requested_tenant,
            &normalized,
            None,
        )
        .await?
    };
    let Some(integration_tenant) = integration_tenant else {
        return Err(format!(
            "OAuth provider {normalized} is not configured for scan login"
        ));
    };

    let policy = effective_account_binding_policy(state, pg, Some(&integration_tenant)).await;
    if !oauth_login_allowed(&policy, Some(&normalized)) {
        return Err(format!("OAuth login is disabled for provider {normalized}"));
    }

    let h5_origin = resolve_scan_login_h5_origin(state, headers, requested_tenant).await;
    let redirect_uri = format!("{h5_origin}/oauth/callback");
    // The state carries the QR session key and the short scanner token, never
    // the desktop poll secret, so the H5 callback screen (which in provider
    // mode never visits the H5 login URL) can complete the QR session after
    // exchanging the authorization code.
    let oauth_state = format!("p:{normalized}:{session_key}:{scan_token}");
    // The session issued after the callback is bound to the installation's
    // deploy application anchor; the platform installation is bootstrapped from
    // configuration, never from a synthesized IAM runtime app id.
    let platform_deploy_application_id =
        sdkwork_iam_web_adapter::platform_deploy_application_id_for_tenant(pg, &integration_tenant)
            .await?;
    let (scan_pkce_verifier, scan_pkce_challenge) =
        crate::oauth_login::create_oauth_pkce(&normalized)
            .map(|(verifier, challenge)| (Some(verifier), Some(challenge)))
            .unwrap_or((None, None));
    // Register the state server-side: the exchange endpoint validates the
    // echoed state against this record (provider / redirect / tenant / app).
    match crate::ephemeral::upsert_oauth_state(
        pg,
        LOCAL_EPHEMERAL_SCOPE,
        &crate::ephemeral::OAuthStateRecord {
            pkce_verifier: scan_pkce_verifier,
            provider: normalized.clone(),
            redirect_uri: redirect_uri.clone(),
            resource_account_id: None,
            scope: None,
            state: oauth_state.clone(),
            tenant_id: integration_tenant.clone(),
            runtime_app_id: platform_deploy_application_id,
            binding_continuation_token: None,
        },
    )
    .await
    {
        Ok(true) => {}
        Ok(false) => {
            return Err(
                "scan login oauth state is already bound to a different request".to_string(),
            );
        }
        Err(error) => {
            return Err(format!("store scan login oauth state failed: {error}"));
        }
    }
    let url = crate::oauth_login::create_oauth_authorization_url(
        Some(pg),
        &state.config,
        &policy,
        &state.oauth_login,
        &integration_tenant,
        "",
        None,
        &normalized,
        &redirect_uri,
        Some(&oauth_state),
        scan_pkce_challenge.as_deref(),
        None,
        None,
    )
    .await?;
    Ok(url)
}

/// Finds the tenant of any active integration for the provider (global
/// scan-login deployments without an explicit tenant).
async fn find_any_active_integration_tenant(
    pg: &PgPool,
    provider_code: &str,
) -> Result<Option<String>, String> {
    sqlx::query_scalar::<_, String>(
        "SELECT tenant_id FROM iam_oauth_integration \
         WHERE provider_code = $1 AND enabled = 1 AND status = 'active' \
         ORDER BY tenant_id LIMIT 1",
    )
    .bind(provider_code)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("lookup global oauth integration failed: {error}"))
}

/// Creates the WeChat parameterized temp QR for the default (or requested)
/// official account and returns its image URL.
async fn create_official_account_qr_login(
    state: &LocalIamState,
    session_key: &str,
    tenant_id: &str,
    account_id: Option<&str>,
) -> Result<String, String> {
    let pg =
        postgres_pool_or_error(state).map_err(|_| "postgres pool is unavailable".to_string())?;
    let tenant_filter = tenant_id.trim();
    let tenant_filter = (!tenant_filter.is_empty() && tenant_filter != LOCAL_EPHEMERAL_SCOPE)
        .then_some(tenant_filter);
    let account_id = account_id.map(str::trim).filter(|value| !value.is_empty());
    let row = sqlx::query(
        "SELECT ra.integration_id, ra.tenant_id \
         FROM iam_oauth_resource_account ra \
         WHERE ra.provider_code = 'wechat' \
           AND ra.resource_account_kind = 'official_account' \
           -- Scan login renders a WeChat parameterized QR (qrcode/create),
           -- which WeChat only grants to certified service accounts, so the
           -- login page must never select a subscription account.
           AND ra.provider_account_type = 'service' \
           AND ra.enabled = 1 AND ra.status = 'active' \
           AND ($1::text IS NOT NULL OR ra.qr_default_enabled = 1) \
           -- A self-service channel only participates when an operator
           -- explicitly promoted it; it is never picked up implicitly.
           AND (ra.access_mode <> 'self_managed_account' OR ra.qr_default_enabled = 1 OR $1::text IS NOT NULL) \
           AND ($1::text IS NULL OR ra.id = $1) \
           AND ra.tenant_id = COALESCE(NULLIF($2::text, ''), ra.tenant_id) \
         ORDER BY ra.updated_at DESC \
         LIMIT 1",
    )
    .bind(account_id)
    .bind(tenant_filter)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("find official account QR login account failed: {error}"))?;
    let Some(row) = row else {
        return Err(
            "official account scan login is not configured; enable an official account in admin first"
                .to_string(),
        );
    };
    let integration_id: String = row.get(0);
    let tenant_id: String = row.get(1);
    let Some(ctx) =
        sdkwork_iam_web_adapter::load_oauth_integration_exchange_context_for_integration(
            pg,
            &tenant_id,
            &integration_id,
        )
        .await?
    else {
        return Err("official account integration is not configured".to_string());
    };
    let qr = sdkwork_iam_web_adapter::create_wechat_mp_temp_qr_code(
        pg,
        &ctx.provider_client_id,
        &ctx.client_secret,
        session_key,
        300,
    )
    .await?;
    Ok(qr.image_url)
}

/// Creates the QR content for the mini-program login modes.
///
/// `mini_program_code` calls WeChat's `wxa/getwxacodeunlimit` and returns the
/// image as a data URL; `mini_program_url` calls `wxa/generate_urllink` and
/// returns the link as QR content. Both carry the QR session key, purpose and
/// short scan token in the mini-program launch query so the mini program can
/// complete the desktop session after its own IAM login.
async fn create_mini_program_scan_login_qr(
    state: &LocalIamState,
    tenant_id: &str,
    session_key: &str,
    purpose: &str,
    scan_token: &str,
    mode_entry: Option<&crate::scan_login::ScanLoginMode>,
    kind: &str,
) -> Result<(String, String, Option<String>), String> {
    let pg =
        postgres_pool_or_error(state).map_err(|_| "postgres pool is unavailable".to_string())?;
    let account_id = mode_entry
        .and_then(|mode| mode.account_id.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let tenant_filter = tenant_id.trim();
    let tenant_filter = (!tenant_filter.is_empty() && tenant_filter != LOCAL_EPHEMERAL_SCOPE)
        .then_some(tenant_filter);
    let row = sqlx::query(
        "SELECT ra.id \
         FROM iam_oauth_resource_account ra \
         JOIN iam_oauth_integration i \
           ON i.id = ra.integration_id AND i.tenant_id = ra.tenant_id \
          AND i.enabled = 1 AND i.status = 'active' \
         WHERE ra.provider_code = 'wechat_mini_program' \
           AND ra.resource_account_kind = 'mini_program' \
           AND ra.enabled = 1 AND ra.status = 'active' \
           AND (ra.access_mode <> 'self_managed_account' OR ra.qr_default_enabled = 1 OR $2::text IS NOT NULL) \
           AND ra.tenant_id = COALESCE(NULLIF($1::text, ''), ra.tenant_id) \
           AND ($2::text IS NULL OR ra.id = $2) \
         ORDER BY ra.updated_at DESC \
         LIMIT 1",
    )
    .bind(tenant_filter)
    .bind(account_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("find mini program QR login account failed: {error}"))?;
    let Some(row) = row else {
        return Err(
            "WeChat mini program scan login is not configured; select an enabled mini program account first"
                .to_string(),
        );
    };
    let resource_account_id: String = row.get(0);
    let Some(ctx) = sdkwork_iam_web_adapter::load_oauth_resource_account_exchange_context(
        pg,
        tenant_id,
        &resource_account_id,
    )
    .await?
    else {
        return Err("WeChat mini program integration is not configured".to_string());
    };
    let configured_page = mode_entry
        .and_then(|mode| mode.page_path.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("pages/login/index");
    // Both getwxacodeunlimit `page` and generate_urllink `path` must be a
    // bare page path: no leading slash and no query string. The URL Link
    // carries the parameters in its separate `query` field and the code
    // carries them in `scene`.
    let page_path = configured_page
        .split('?')
        .next()
        .unwrap_or(configured_page)
        .trim_start_matches('/')
        .to_string();
    let env_version = mode_entry.and_then(|mode| mode.env_version.as_deref());
    let query = format!(
        "session_key={}&scan_token={}&purpose={}",
        crate::directory::percent_encode_query_component(session_key),
        crate::directory::percent_encode_query_component(scan_token),
        crate::directory::percent_encode_query_component(purpose),
    );
    match kind {
        "mini_program_code" => {
            let scene = mini_program_code_scene(&purpose, &session_key);
            let code = sdkwork_iam_web_adapter::create_wechat_mini_program_code(
                pg,
                &ctx.provider_client_id,
                &ctx.client_secret,
                &scene,
                &page_path,
                env_version,
            )
            .await?;
            Ok((
                code.image_data_url.clone(),
                "mini_program_code_image".to_string(),
                Some(code.image_data_url),
            ))
        }
        "mini_program_url" => {
            let link = sdkwork_iam_web_adapter::create_wechat_mini_program_url_link(
                pg,
                &ctx.provider_client_id,
                &ctx.client_secret,
                &page_path,
                &query,
                env_version,
            )
            .await?;
            Ok((link.url_link, "mini_program_url".to_string(), None))
        }
        _ => Err(format!("unsupported mini program scan login mode: {kind}")),
    }
}

/// WeChat unrestricted mini-program codes carry all per-code context in the
/// 32-char `scene` (the `page` cannot contain a query string). `<L|R>` selects
/// login vs registration; the rest is the QR session key, which is also the
/// scanner credential for this mode.
fn mini_program_code_scene(purpose: &str, session_key: &str) -> String {
    let purpose_prefix = if purpose == "register" { "R" } else { "L" };
    format!("{purpose_prefix}{session_key}")
}

async fn retrieve_oauth_device_authorization(
    State(state): State<LocalIamState>,
    Path(device_authorization_id): Path<String>,
) -> Response {
    let _ = crate::ephemeral_pool::cleanup_expired_artifacts(&state.pool).await;
    match crate::ephemeral_pool::get_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        &device_authorization_id,
    )
    .await
    {
        Ok(Some(session)) => {
            // `follow_confirmed` starts a lazy resolution; `resolving` lets
            // the stale-reclaim logic inside `complete_follow_login_scan`
            // take over when a previous resolver crashed or timed out.
            if (session.status == "follow_confirmed" || session.status == "resolving")
                && session.completed_session.is_none()
                && !session.session_exchanged
            {
                return complete_follow_login_scan(&state, &device_authorization_id, &session)
                    .await;
            }
            appbase_ok(qr_session_poll_json(&session))
        }
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_device_authorization_not_found",
            "invalid or expired OAuth device authorization",
        ),
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            &error,
        ),
    }
}

/// Lazily completes a QR session confirmed by the WeChat official-account
/// webhook (`follow_confirmed`). The first polling request flips the status
/// to `resolving` inside the artifact transaction, resolves/creates the IAM
/// user for the openid (subject identity matches web-authorization login),
/// and stores the authenticated session (or the login-context challenge).
/// On resolution failure the session flips back so the next poll retries.
///
/// A `resolving` session older than `FOLLOW_LOGIN_RESOLVING_STALE_MS` is
/// reclaimed by the next poll (the resolver may have crashed or timed out),
/// so the session can never get stuck mid-resolution.
const FOLLOW_LOGIN_RESOLVING_STALE_MS: u128 = 30_000;

async fn complete_follow_login_scan(
    state: &LocalIamState,
    device_authorization_id: &str,
    _current: &LocalQrSession,
) -> Response {
    let now = current_millis();
    let mut claimed_resolution = false;
    let claimed = match crate::ephemeral_pool::mutate_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        device_authorization_id,
        |session| {
            let stale = session.status == "resolving"
                && session
                    .follow_login
                    .as_ref()
                    .and_then(|follow| follow.get("resolvingAt").and_then(Value::as_u64))
                    .map(|started| {
                        now.saturating_sub(started as u128) > FOLLOW_LOGIN_RESOLVING_STALE_MS
                    })
                    .unwrap_or(true);
            if session.status == "follow_confirmed" || stale {
                session.status = "resolving".to_string();
                if let Some(follow) = session.follow_login.as_mut() {
                    if let Some(record) = follow.as_object_mut() {
                        record.insert("resolvingAt".to_string(), json!(now));
                    }
                }
                claimed_resolution = true;
            }
        },
    )
    .await
    {
        Ok(session) => session,
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    };
    let Some(claimed) = claimed else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_device_authorization_not_found",
            "invalid or expired OAuth device authorization",
        );
    };
    // Another poll won the race (already fresh resolving/completed) or a
    // completion raced ahead; surface the current poll payload without
    // starting a second identity resolution.
    if !claimed_resolution {
        return appbase_ok(qr_session_poll_json(&claimed));
    }
    if claimed.purpose == "register" {
        let _ = crate::ephemeral_pool::mutate_qr_session(
            &state.pool,
            LOCAL_EPHEMERAL_SCOPE,
            device_authorization_id,
            |session| {
                session.status = "failed".to_string();
            },
        )
        .await;
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_follow_login_registration_unsupported",
            "official account follow scan login only supports the login purpose",
        );
    }

    let follow = claimed.follow_login.clone().unwrap_or_default();
    let openid = optional_string(follow.get("openid"));
    let tenant_id = optional_string(follow.get("tenantId"));
    let integration_id = optional_string(follow.get("integrationId"));
    let provider = optional_string(follow.get("provider")).unwrap_or_else(|| "wechat".to_string());
    let union_id = optional_string(follow.get("unionId"));
    let union_scope_id = optional_string(follow.get("unionScopeId"));
    let configured_app_id = optional_string(follow.get("appId"));
    let Some(openid) = openid else {
        return reset_follow_login_and_error(
            &state,
            device_authorization_id,
            "iam_oauth_follow_login_incomplete",
            "follow login event did not carry a user openid",
        )
        .await;
    };
    let Some(tenant_id) = tenant_id else {
        return reset_follow_login_and_error(
            &state,
            device_authorization_id,
            "iam_oauth_follow_login_incomplete",
            "follow login event did not carry a tenant",
        )
        .await;
    };
    let Some(integration_id) = integration_id else {
        return reset_follow_login_and_error(
            &state,
            device_authorization_id,
            "iam_oauth_follow_login_incomplete",
            "follow login event did not carry an integration",
        )
        .await;
    };

    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    // The webhook has no request-side application context, so the session is
    // issued for the tenant's platform application when the integration did
    // not pin a specific runtime app id ("0" means any/default).
    let app_id = match configured_app_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "0")
    {
        Some(value) => value.to_string(),
        None => {
            // The webhook has no request-side application context, so the
            // session is issued for the tenant's platform installation — whose
            // deploy application anchor is configured, not synthesized.
            match sdkwork_iam_web_adapter::platform_deploy_application_id_for_tenant(pg, &tenant_id)
                .await
            {
                Ok(deploy_application_id) => deploy_application_id,
                Err(error) => {
                    return reset_follow_login_and_error(
                        &state,
                        device_authorization_id,
                        "iam_oauth_follow_login_incomplete",
                        &error,
                    )
                    .await;
                }
            }
        }
    };
    let policy_app_id = claimed
        .policy_app_id
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(app_id.as_str());
    let policy = effective_account_binding_policy(state, pg, Some(&tenant_id)).await;
    let profile = sdkwork_iam_web_adapter::LocalOAuthProviderProfile {
        avatar: None,
        email: None,
        name: None,
        open_id: Some(openid.clone()),
        phone: None,
        phone_verified: false,
        provider,
        subject: openid,
        union_id,
        union_scope_id,
    };
    let resolution = match crate::oauth_login::resolve_oauth_login_identity(
        pg,
        &policy,
        &tenant_id,
        &profile,
        &integration_id,
        None,
    )
    .await
    {
        Ok(resolution) => resolution,
        Err(error) => {
            return reset_follow_login_and_error(
                &state,
                device_authorization_id,
                "iam_oauth_follow_login_failed",
                &error,
            )
            .await;
        }
    };
    let qr_device_id = qr_session_device_id(device_authorization_id);
    let user = match resolution {
        crate::oauth_login::OAuthLoginResolution::User(user) => *user,
        crate::oauth_login::OAuthLoginResolution::AccountConflict => {
            return reset_follow_login_and_error(
                &state,
                device_authorization_id,
                "iam_oauth_account_link_conflict",
                "the WeChat account is already linked to another IAM account; sign out or use that account",
            )
            .await;
        }
        crate::oauth_login::OAuthLoginResolution::PhoneBindingRequired(challenge) => {
            let binding = crate::oauth_phone_binding::PendingOAuthPhoneBinding::new(
                &tenant_id,
                &app_id,
                &challenge.profile,
                &challenge.integration_id,
                challenge.reason.as_str(),
                challenge.channel,
                challenge.masked_phone.clone(),
                challenge.masked_email.clone(),
                crate::ephemeral::OAUTH_PHONE_BINDING_TTL_MILLIS,
                Some(&qr_device_id),
            )
            .with_qr_session(device_authorization_id, Some(policy_app_id));
            let token = match crate::oauth_phone_binding::issue_ticket(pg, &binding).await {
                Ok(token) => token,
                Err(crate::oauth_phone_binding::OAuthPhoneBindingError::Storage(error)) => {
                    return reset_follow_login_and_error(
                        &state,
                        device_authorization_id,
                        "iam_ephemeral_unavailable",
                        &error,
                    )
                    .await;
                }
                Err(_) => {
                    return reset_follow_login_and_error(
                        &state,
                        device_authorization_id,
                        "iam_oauth_phone_binding_unavailable",
                        "OAuth contact binding is temporarily unavailable",
                    )
                    .await;
                }
            };
            let challenge_for_qr = crate::oauth_phone_binding::challenge_json(&token, &binding);
            let challenge_status = qr_challenge_status(&challenge_for_qr);
            let challenge_type = challenge_for_qr["challengeType"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let challenge_channel = challenge_for_qr["channel"]
                .as_str()
                .unwrap_or("")
                .to_string();
            match crate::ephemeral_pool::mutate_qr_session(
                &state.pool,
                LOCAL_EPHEMERAL_SCOPE,
                device_authorization_id,
                |qr_session| {
                    qr_session.completed_session = None;
                    qr_session.organization_selection = Some(challenge_for_qr);
                    qr_session.status = challenge_status.to_string();
                },
            )
            .await
            {
                Ok(Some(qr_session)) => {
                    crate::security_events::record_security_event(
                        pg,
                        &tenant_id,
                        Some("0"),
                        None,
                        None,
                        "oauth.binding.required",
                        "info",
                        json!({
                            "challengeType": challenge_type,
                            "channel": challenge_channel,
                            "reason": challenge.reason.as_str(),
                        }),
                    )
                    .await;
                    return appbase_ok(qr_session_poll_json(&qr_session));
                }
                Ok(None) => {
                    return appbase_error(
                        StatusCode::NOT_FOUND,
                        "iam_oauth_device_authorization_not_found",
                        "invalid or expired OAuth device authorization",
                    );
                }
                Err(error) => {
                    return appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_ephemeral_unavailable",
                        &error,
                    );
                }
            }
        }
    };
    crate::security_events::record_login_success(
        pg,
        &user.tenant_id,
        &user.id,
        "oauth:wechat:follow",
        "oauth",
    )
    .await;
    crate::security_events::record_security_event(
        pg,
        &user.tenant_id,
        None,
        Some(&user.id),
        None,
        "oauth.qr.scan.confirmed",
        "info",
        json!({
            "method": "wechat_official_account_follow",
            "integrationId": &integration_id,
        }),
    )
    .await;
    crate::audit_events::record_login_success(
        pg,
        &state.config,
        &user.id,
        "oauth:wechat:follow",
        "oauth",
        &user.tenant_id,
    )
    .await;

    match create_authenticated_session_or_challenge(
        state,
        &user,
        Some(device_authorization_id.to_string()),
        &app_id,
        policy_app_id,
        Some(&qr_device_id),
        None,
        SessionPhase::Login,
    )
    .await
    {
        AuthenticatedSessionOutcome::Session(session) => {
            let session_for_qr = session.clone();
            match crate::ephemeral_pool::mutate_qr_session(
                &state.pool,
                LOCAL_EPHEMERAL_SCOPE,
                device_authorization_id,
                |qr_session| {
                    qr_session.completed_session = Some(session_for_qr);
                    qr_session.organization_selection = None;
                    qr_session.status = "completed".to_string();
                },
            )
            .await
            {
                Ok(Some(qr_session)) => appbase_ok(qr_session_poll_json(&qr_session)),
                Ok(None) => appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_oauth_device_authorization_not_found",
                    "invalid or expired OAuth device authorization",
                ),
                Err(error) => appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                ),
            }
        }
        AuthenticatedSessionOutcome::Challenge(challenge) => {
            let challenge_for_qr = challenge.clone();
            let challenge_status = qr_challenge_status(&challenge_for_qr);
            match crate::ephemeral_pool::mutate_qr_session(
                &state.pool,
                LOCAL_EPHEMERAL_SCOPE,
                device_authorization_id,
                |qr_session| {
                    qr_session.completed_session = None;
                    qr_session.organization_selection = Some(challenge_for_qr);
                    qr_session.status = challenge_status.to_string();
                },
            )
            .await
            {
                Ok(Some(qr_session)) => appbase_ok(qr_session_poll_json(&qr_session)),
                Ok(None) => appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_oauth_device_authorization_not_found",
                    "invalid or expired OAuth device authorization",
                ),
                Err(error) => appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                ),
            }
        }
        AuthenticatedSessionOutcome::Error(response) => {
            let _ = crate::ephemeral_pool::mutate_qr_session(
                &state.pool,
                LOCAL_EPHEMERAL_SCOPE,
                device_authorization_id,
                |qr_session| {
                    qr_session.status = "follow_confirmed".to_string();
                },
            )
            .await;
            response
        }
    }
}

async fn reset_follow_login_and_error(
    state: &LocalIamState,
    device_authorization_id: &str,
    error_code: &str,
    message: &str,
) -> Response {
    let _ = crate::ephemeral_pool::mutate_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        device_authorization_id,
        |qr_session| {
            qr_session.status = "follow_confirmed".to_string();
        },
    )
    .await;
    appbase_error(StatusCode::BAD_REQUEST, error_code, message)
}

async fn create_oauth_device_authorization_scan(
    State(state): State<LocalIamState>,
    Path(device_authorization_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let _ = crate::ephemeral_pool::cleanup_expired_artifacts(&state.pool).await;
    let qr_session = match crate::ephemeral_pool::get_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        &device_authorization_id,
    )
    .await
    {
        Ok(Some(session)) => session,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_oauth_device_authorization_not_found",
                "invalid or expired OAuth device authorization",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    };
    if let Err(response) = validate_qr_completion_credential(&qr_session, &body) {
        return response;
    }
    match crate::ephemeral_pool::mutate_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        &device_authorization_id,
        |session| {
            if session.status == "pending" {
                session.status = "scanned".to_string();
            }
        },
    )
    .await
    {
        Ok(Some(session)) => appbase_ok(qr_session_poll_json(&session)),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_device_authorization_not_found",
            "invalid or expired OAuth device authorization",
        ),
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            &error,
        ),
    }
}

/// Validates the credential a scanner presents when it completes or records a
/// scan of a QR session.
///
/// The desktop holds the long-lived `pollSecret` and never publishes it. The
/// QR content carries the shorter `scanToken`, which only authorizes scan and
/// completion calls; it can never exchange the completed session for tokens.
/// Both are accepted here for backward compatibility with existing clients.
fn validate_qr_completion_credential(
    session: &LocalQrSession,
    body: &Value,
) -> Result<(), Response> {
    let poll_secret = optional_string(body.get("pollSecret"))
        .or_else(|| optional_string(body.get("poll_secret")));
    let scan_token =
        optional_string(body.get("scanToken")).or_else(|| optional_string(body.get("scan_token")));
    if poll_secret.is_none() && scan_token.is_none() {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_poll_secret_required",
            "poll secret is required",
        ));
    }
    // Either secret is accepted under either field name for scan/completion:
    // older H5 content carried the desktop secret in a fragment while the
    // provider callback passes its OAuth state credential through the
    // `pollSecret` field. The session-exchange endpoint still requires the
    // desktop `pollSecret` itself and never accepts the scanner token.
    let candidates = [poll_secret.as_deref(), scan_token.as_deref()];
    let matches_poll_secret = candidates
        .iter()
        .flatten()
        .any(|value| secure_compare_secrets(&session.poll_secret, value));
    let matches_scan_token = candidates.iter().flatten().any(|value| {
        !session.scan_token.is_empty() && secure_compare_secrets(&session.scan_token, value)
    });
    if matches_poll_secret || matches_scan_token {
        return Ok(());
    }
    Err(appbase_error(
        StatusCode::UNAUTHORIZED,
        "iam_poll_secret_invalid",
        "invalid poll secret",
    ))
}

/// Stable per-QR device slot.
///
/// Sessions issued by a QR completion use this device id so completing one QR
/// never revokes the scanner's own browser/app session, while a repeated
/// completion for the same QR still replaces only that QR's previous session.
fn qr_session_device_id(device_authorization_id: &str) -> String {
    format!("qr-session:{device_authorization_id}")
}

async fn create_oauth_device_authorization_session_exchange(
    State(state): State<LocalIamState>,
    Path(device_authorization_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(poll_secret) = optional_string(body.get("pollSecret"))
        .or_else(|| optional_string(body.get("poll_secret")))
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_poll_secret_required",
            "poll secret is required",
        );
    };

    let _ = crate::ephemeral_pool::cleanup_expired_artifacts(&state.pool).await;
    let qr_session = match crate::ephemeral_pool::get_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        &device_authorization_id,
    )
    .await
    {
        Ok(Some(session)) => session,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_oauth_device_authorization_not_found",
                "invalid or expired OAuth device authorization",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    };
    if !secure_compare_secrets(&qr_session.poll_secret, &poll_secret) {
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_poll_secret_invalid",
            "invalid poll secret",
        );
    }
    if qr_session.session_exchanged {
        // Idempotency: the first exchange may have succeeded while its
        // response was lost (network); hand back the same completed session
        // instead of failing the desktop retry with a consumed-secret error.
        if let Some(session) = qr_session.completed_session.clone() {
            return appbase_ok(session_to_json(&session));
        }
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_poll_secret_consumed",
            "session exchange already completed",
        );
    }
    let Some(session) = qr_session.completed_session.clone() else {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_device_authorization_not_ready",
            "OAuth device authorization session is not ready for exchange",
        );
    };
    match crate::ephemeral_pool::mutate_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        &device_authorization_id,
        |qr_session| {
            qr_session.session_exchanged = true;
        },
    )
    .await
    {
        Ok(Some(_)) => appbase_ok(session_to_json(&session)),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_device_authorization_not_found",
            "invalid or expired OAuth device authorization",
        ),
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            &error,
        ),
    }
}

/// Authenticated completion for URL scan login: the mobile H5 page logs in
/// (password or WeChat authorization), then completes the QR session with
/// its session token and the session `pollSecret`. The QR polling side sees
/// `sessionReady` and exchanges the session.
async fn create_oauth_device_authorization_session_completion(
    State(state): State<LocalIamState>,
    Path(device_authorization_id): Path<String>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = enforce_ephemeral_rate_limit(
        &state,
        &format!(
            "oauth:device_authorization:session_completion:{}",
            client_ip_rate_limit_key(&headers)
        ),
    )
    .await
    {
        return response;
    }
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = resolve_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    let runtime_app_id =
        match resolve_credential_entry_runtime_app(pg, &ctx, &session.user.tenant_id).await {
            Ok(app_id) => app_id,
            Err(response) => return response,
        };

    let _ = crate::ephemeral_pool::cleanup_expired_artifacts(&state.pool).await;
    let qr_session = match crate::ephemeral_pool::get_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        &device_authorization_id,
    )
    .await
    {
        Ok(Some(session)) => session,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_oauth_device_authorization_not_found",
                "invalid or expired OAuth device authorization",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    };
    if let Err(response) = validate_qr_completion_credential(&qr_session, &body) {
        return response;
    }
    if qr_session.session_exchanged {
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_poll_secret_consumed",
            "session exchange already completed",
        );
    }
    // Idempotency: a repeated completion (e.g. the H5 page is reloaded or the
    // WeChat authorization redirect lands twice) must not re-issue the
    // session — `create_session_record` revokes the previous session, which
    // would kick the desktop side out after it already exchanged.
    if qr_session.status == "completed" && qr_session.completed_session.is_some() {
        return appbase_ok(qr_session_completion_json(&qr_session));
    }

    let qr_device_id = qr_session_device_id(&device_authorization_id);
    match create_authenticated_session_or_challenge(
        &state,
        &session.user,
        Some(device_authorization_id.clone()),
        &runtime_app_id,
        ctx.app_id().unwrap_or(&runtime_app_id),
        Some(&qr_device_id),
        None,
        SessionPhase::Login,
    )
    .await
    {
        AuthenticatedSessionOutcome::Session(completed) => {
            let session_for_qr = completed.clone();
            match crate::ephemeral_pool::mutate_qr_session(
                &state.pool,
                LOCAL_EPHEMERAL_SCOPE,
                &device_authorization_id,
                |qr_session| {
                    qr_session.completed_session = Some(session_for_qr);
                    qr_session.organization_selection = None;
                    qr_session.status = "completed".to_string();
                },
            )
            .await
            {
                Ok(Some(qr_session)) => appbase_ok(qr_session_completion_json(&qr_session)),
                Ok(None) => appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_oauth_device_authorization_not_found",
                    "invalid or expired OAuth device authorization",
                ),
                Err(error) => appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                ),
            }
        }
        AuthenticatedSessionOutcome::Challenge(challenge) => {
            let challenge_for_qr = challenge.clone();
            let challenge_status = qr_challenge_status(&challenge_for_qr);
            match crate::ephemeral_pool::mutate_qr_session(
                &state.pool,
                LOCAL_EPHEMERAL_SCOPE,
                &device_authorization_id,
                |qr_session| {
                    qr_session.completed_session = None;
                    qr_session.organization_selection = Some(challenge_for_qr);
                    qr_session.status = challenge_status.to_string();
                },
            )
            .await
            {
                Ok(Some(qr_session)) => appbase_ok(qr_session_poll_json(&qr_session)),
                Ok(None) => appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_oauth_device_authorization_not_found",
                    "invalid or expired OAuth device authorization",
                ),
                Err(error) => appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                ),
            }
        }
        AuthenticatedSessionOutcome::Error(response) => response,
    }
}

async fn create_oauth_device_authorization_password_completion(
    State(state): State<LocalIamState>,
    Path(device_authorization_id): Path<String>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(response) = reject_login_credential_headers(&headers) {
        return response;
    }
    let tenant_id = match require_credential_entry_tenant_id(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let runtime_app_id = match resolve_credential_entry_runtime_app(pg, &ctx, tenant_id).await {
        Ok(app_id) => app_id,
        Err(response) => return response,
    };
    let username = resolve_login_username(&body);
    if username.is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_login_account_required",
            "username, email, or phone is required",
        );
    }
    if let Some(response) = enforce_ephemeral_rate_limit(
        &state,
        &format!("auth:qr_login:{}", canonical_identity(&username)),
    )
    .await
    {
        return response;
    }
    let Some(password) = read_password(body.get("password")) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_password_required",
            "password is required",
        );
    };
    let _ = crate::ephemeral_pool::cleanup_expired_artifacts(&state.pool).await;
    let qr_session = match crate::ephemeral_pool::get_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        &device_authorization_id,
    )
    .await
    {
        Ok(Some(session)) => session,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_oauth_device_authorization_not_found",
                "invalid or expired OAuth device authorization",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    };
    if let Err(response) = validate_qr_completion_credential(&qr_session, &body) {
        return response;
    }
    if qr_session.session_exchanged {
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_poll_secret_consumed",
            "session exchange already completed",
        );
    }
    // A password retry after the session was already created is idempotent:
    // never revoke the QR-issued session the desktop may already have consumed.
    if qr_session.status == "completed" && qr_session.completed_session.is_some() {
        return appbase_ok(qr_session_completion_json(&qr_session));
    }
    if qr_session.status != "scanned" {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_device_authorization_not_scanned",
            "scan the QR code from the mobile surface before completing password login",
        );
    }
    if qr_session.purpose == "register" {
        return complete_qr_registration(&state, ctx, headers, &device_authorization_id, &body)
            .await;
    }

    let requested_scope = match requested_login_account_scope(&body) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let qr_device_id = qr_session_device_id(&device_authorization_id);
    match resolve_password_login_session_outcome(
        &state,
        tenant_id,
        &username,
        &password,
        Some(device_authorization_id.clone()),
        &runtime_app_id,
        ctx.app_id().unwrap_or(&runtime_app_id),
        requested_scope,
        Some(&qr_device_id),
    )
    .await
    {
        PasswordLoginSessionOutcome::Session(session) => {
            let session_for_qr = session.clone();
            let qr_session = match crate::ephemeral_pool::mutate_qr_session(
                &state.pool,
                LOCAL_EPHEMERAL_SCOPE,
                &device_authorization_id,
                |qr_session| {
                    qr_session.completed_session = Some(session_for_qr);
                    qr_session.organization_selection = None;
                    qr_session.status = "completed".to_string();
                },
            )
            .await
            {
                Ok(session) => session,
                Err(error) => {
                    return appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_ephemeral_unavailable",
                        &error,
                    );
                }
            };
            let Some(qr_session) = qr_session else {
                return appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_oauth_device_authorization_not_found",
                    "invalid or expired OAuth device authorization",
                );
            };
            appbase_ok(qr_session_completion_json(&qr_session))
        }
        PasswordLoginSessionOutcome::Challenge(challenge) => {
            let challenge_for_qr = challenge.clone();
            let challenge_status = qr_challenge_status(&challenge_for_qr);
            let qr_session = match crate::ephemeral_pool::mutate_qr_session(
                &state.pool,
                LOCAL_EPHEMERAL_SCOPE,
                &device_authorization_id,
                |qr_session| {
                    qr_session.completed_session = None;
                    qr_session.organization_selection = Some(challenge_for_qr);
                    qr_session.status = challenge_status.to_string();
                },
            )
            .await
            {
                Ok(session) => session,
                Err(error) => {
                    return appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_ephemeral_unavailable",
                        &error,
                    );
                }
            };
            let Some(qr_session) = qr_session else {
                return appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_oauth_device_authorization_not_found",
                    "invalid or expired OAuth device authorization",
                );
            };
            appbase_ok(qr_session_poll_json(&qr_session))
        }
        PasswordLoginSessionOutcome::AccountLocked => invalid_credentials_error(),
        PasswordLoginSessionOutcome::InvalidCredentials => invalid_credentials_error(),
        PasswordLoginSessionOutcome::Error(response) => response,
    }
}

enum PasswordLoginSessionOutcome {
    Session(LocalSession),
    Challenge(Value),
    AccountLocked,
    InvalidCredentials,
    Error(Response),
}

/// Completes a `purpose=register` QR session through the same registration
/// policy as `POST /app/v3/api/auth/registrations`.
///
/// The registration handler stays the single authority for invite codes,
/// verification codes, account-type policy and enterprise organization
/// creation; this wrapper only captures its session/challenge result and
/// stores it on the QR session. The injected `deviceId` is the per-QR slot, so
/// registration never revokes the scanner's own session.
async fn complete_qr_registration(
    state: &LocalIamState,
    ctx: WebRequestContext,
    headers: HeaderMap,
    device_authorization_id: &str,
    body: &Value,
) -> Response {
    let mut registration_body = body.clone();
    registration_body["deviceId"] = json!(qr_session_device_id(device_authorization_id));
    registration_body["qrSessionKey"] = json!(device_authorization_id);
    let response =
        create_registration(State(state.clone()), ctx, headers, Json(registration_body)).await;
    let status = response.status();
    let bytes = match axum::body::to_bytes(response.into_body(), usize::MAX).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_session_create_failed",
                "registration response could not be read",
            );
        }
    };
    if !status.is_success() {
        let mut passthrough = Response::new(axum::body::Body::from(bytes));
        *passthrough.status_mut() = status;
        passthrough.headers_mut().insert(
            axum::http::header::CONTENT_TYPE,
            axum::http::HeaderValue::from_static("application/problem+json"),
        );
        return passthrough;
    }
    let payload: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let data = payload.get("data").cloned().unwrap_or(payload);
    if let Some(completed) = crate::ephemeral_pool::local_session_from_json(&data) {
        let session_for_qr = completed.clone();
        let qr_session = match crate::ephemeral_pool::mutate_qr_session(
            &state.pool,
            LOCAL_EPHEMERAL_SCOPE,
            device_authorization_id,
            |qr_session| {
                qr_session.completed_session = Some(session_for_qr);
                qr_session.organization_selection = None;
                qr_session.status = "completed".to_string();
            },
        )
        .await
        {
            Ok(Some(qr_session)) => qr_session,
            Ok(None) => {
                return appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_oauth_device_authorization_not_found",
                    "invalid or expired OAuth device authorization",
                );
            }
            Err(error) => {
                return appbase_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "iam_ephemeral_unavailable",
                    &error,
                );
            }
        };
        return appbase_ok(qr_session_completion_json(&qr_session));
    }
    // A registration can still produce a login-context challenge (for
    // example an enterprise account with multiple organizations); keep the
    // same challenge handoff the password-login path uses.
    let challenge_status = qr_challenge_status(&data);
    let qr_session = match crate::ephemeral_pool::mutate_qr_session(
        &state.pool,
        LOCAL_EPHEMERAL_SCOPE,
        device_authorization_id,
        |qr_session| {
            qr_session.completed_session = None;
            qr_session.organization_selection = Some(data.clone());
            qr_session.status = challenge_status.to_string();
        },
    )
    .await
    {
        Ok(Some(qr_session)) => qr_session,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_oauth_device_authorization_not_found",
                "invalid or expired OAuth device authorization",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_ephemeral_unavailable",
                &error,
            );
        }
    };
    appbase_ok(qr_session_poll_json(&qr_session))
}

async fn resolve_password_login_session_outcome(
    state: &LocalIamState,
    tenant_id: &str,
    username: &str,
    password: &str,
    qr_session_key: Option<String>,
    runtime_app_id: &str,
    policy_app_id: &str,
    requested_scope: Option<LoginAccountScope>,
    device_id: Option<&str>,
) -> PasswordLoginSessionOutcome {
    if let Some(pg) = state.pool.as_postgres() {
        return match authenticate_password(pg, tenant_id, username, password, &state.config).await {
            PasswordAuthenticationOutcome::Authenticated(user) => {
                record_successful_password_login(pg, &state.config, &user, username).await;
                match create_authenticated_session_or_challenge(
                    state,
                    &user,
                    qr_session_key,
                    runtime_app_id,
                    policy_app_id,
                    device_id,
                    requested_scope,
                    SessionPhase::Login,
                )
                .await
                {
                    AuthenticatedSessionOutcome::Session(session) => {
                        PasswordLoginSessionOutcome::Session(session)
                    }
                    AuthenticatedSessionOutcome::Challenge(challenge) => {
                        PasswordLoginSessionOutcome::Challenge(challenge)
                    }
                    AuthenticatedSessionOutcome::Error(response) => {
                        PasswordLoginSessionOutcome::Error(response)
                    }
                }
            }
            PasswordAuthenticationOutcome::AccountLocked => {
                PasswordLoginSessionOutcome::AccountLocked
            }
            PasswordAuthenticationOutcome::InvalidCredentials => {
                PasswordLoginSessionOutcome::InvalidCredentials
            }
        };
    }

    if let Some(bridge) = state.password_session_bridge.as_ref() {
        return match bridge
            .authenticate_password_and_issue_session(username, password)
            .await
        {
            PasswordSessionBridgeResult::Authenticated(session_json) => {
                if let Some(session) = crate::ephemeral_pool::local_session_from_json(&session_json)
                {
                    PasswordLoginSessionOutcome::Session(session)
                } else {
                    PasswordLoginSessionOutcome::Error(appbase_error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "iam_session_create_failed",
                        "product password session bridge returned invalid session payload",
                    ))
                }
            }
            PasswordSessionBridgeResult::OrganizationSelectionRequired(challenge) => {
                PasswordLoginSessionOutcome::Challenge(challenge)
            }
            PasswordSessionBridgeResult::InvalidCredentials => {
                PasswordLoginSessionOutcome::InvalidCredentials
            }
            PasswordSessionBridgeResult::AccountLocked => {
                PasswordLoginSessionOutcome::AccountLocked
            }
            PasswordSessionBridgeResult::Failed(error) => {
                PasswordLoginSessionOutcome::Error(appbase_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "iam_session_create_failed",
                    &error,
                ))
            }
        };
    }

    PasswordLoginSessionOutcome::Error(postgres_pool_or_error(state).err().expect("error response"))
}

type DirectoryPagedResult<T> = Result<(Vec<T>, i64, ListPageParams), sqlx::Error>;

fn directory_query_error(error: sqlx::Error) -> Response {
    if matches!(error, sqlx::Error::Protocol(_)) {
        return list_page_invalid_parameter_error();
    }
    tracing::error!(%error, "directory query failed");
    appbase_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "iam_directory_query_failed",
        "directory query failed",
    )
}

async fn list_organizations(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(&session, &["iam.organizations.read"]) {
        return response;
    }
    let (organizations, total, params) =
        match paged_organizations_for_session(pg, &session, &query).await {
            Ok(value) => value,
            Err(error) => return directory_query_error(error),
        };
    appbase_ok(list_page_json(
        organizations.iter().map(organization_to_json).collect(),
        total,
        &params,
    ))
}

async fn retrieve_organization_tree(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(&session, &["iam.organizations.read"]) {
        return response;
    }
    let organizations = match scoped_organizations_for_session(pg, &session, &query).await {
        Ok(items) => items,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_organizations_tree_too_large",
                &message,
            );
        }
    };
    let nodes = organization_roots(&organizations, &query)
        .iter()
        .map(|organization| organization_node_to_json(organization, &organizations))
        .collect::<Vec<_>>();
    appbase_ok(tree_resource_json(nodes))
}

async fn list_organization_memberships(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(
        &session,
        &["iam.memberships.read", "iam.organizations.read", "iam:self"],
    ) {
        return response;
    }
    let (memberships, total, params) =
        match paged_organization_memberships(pg, &session, &query).await {
            Ok(value) => value,
            Err(error) => return directory_query_error(error),
        };
    appbase_ok(list_page_json(
        memberships
            .iter()
            .map(organization_membership_to_json)
            .collect(),
        total,
        &params,
    ))
}

/// Membership kinds an organization roster `role` filter may address.
const ORGANIZATION_MEMBER_ROLES: &[&str] = &["owner", "admin", "member"];

/// `GET /app/v3/api/iam/organizations/{organizationId}/members`.
///
/// Organization roster facts are owned by IAM: product surfaces compose them
/// from this operation instead of receiving a copy from another module. Two
/// rules decide what the caller may see:
///
/// 1. The caller must hold an active membership in the addressed organization
///    inside the session tenant, otherwise the roster is a 403 — the operation
///    is organization-scoped, not a directory-wide read.
/// 2. `email` is projected only when the caller's own membership in that
///    organization is `owner` or `admin`. A `member` caller still sees
///    `displayName`/`username` (needed to render a team page) but never the
///    contact address of colleagues.
async fn list_organization_members(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Path(organization_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(&session, &["iam.memberships.read"]) {
        return response;
    }
    let role = match optional_query_string(&query, &["role"]) {
        Some(role) if !ORGANIZATION_MEMBER_ROLES.contains(&role.as_str()) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_organization_member_role_invalid",
                "role must be one of owner, admin, or member",
            );
        }
        role => role,
    };
    let caller_membership_kind =
        match active_organization_membership_kind(pg, &session, &organization_id).await {
            Ok(value) => value,
            Err(error) => return directory_query_error(error),
        };
    let Some(caller_membership_kind) = caller_membership_kind else {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_organization_membership_required",
            "an active membership in the addressed organization is required",
        );
    };
    let include_email = organization_member_contact_reader(&caller_membership_kind);
    let (members, total, params) =
        match paged_organization_members(pg, &session, &organization_id, role.as_deref(), &query)
            .await
        {
            Ok(value) => value,
            Err(error) => return directory_query_error(error),
        };
    appbase_ok(list_page_json(
        members
            .iter()
            .map(|member| organization_member_to_json(member, include_email))
            .collect(),
        total,
        &params,
    ))
}

/// Whether the caller's own organization membership may read roster emails.
fn organization_member_contact_reader(caller_membership_kind: &str) -> bool {
    matches!(caller_membership_kind, "owner" | "admin")
}

async fn list_departments(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(&session, &["iam.departments.read"]) {
        return response;
    }
    let (departments, total, params) =
        match paged_departments_for_session(pg, &session, &query).await {
            Ok(value) => value,
            Err(error) => return directory_query_error(error),
        };
    appbase_ok(list_page_json(
        departments.iter().map(department_to_json).collect(),
        total,
        &params,
    ))
}

async fn retrieve_department_tree(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(&session, &["iam.departments.read"]) {
        return response;
    }
    let departments = match scoped_departments_for_session(pg, &session, &query).await {
        Ok(items) => items,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_departments_tree_too_large",
                &message,
            );
        }
    };
    let nodes = department_roots(&departments, &query)
        .iter()
        .map(|department| department_node_to_json(department, &departments))
        .collect::<Vec<_>>();
    appbase_ok(tree_resource_json(nodes))
}

async fn list_department_assignments(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(&session, &["iam.assignments.read"]) {
        return response;
    }
    let (assignments, total, params) =
        match paged_department_assignments(pg, &session, &query).await {
            Ok(value) => value,
            Err(error) => return directory_query_error(error),
        };
    appbase_ok(list_page_json(
        assignments
            .iter()
            .map(department_assignment_to_json)
            .collect(),
        total,
        &params,
    ))
}

async fn list_positions(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(&session, &["iam.positions.read"]) {
        return response;
    }
    let (positions, total, params) = match paged_positions(pg, &session, &query).await {
        Ok(value) => value,
        Err(error) => return directory_query_error(error),
    };
    appbase_ok(list_page_json(
        positions.iter().map(position_to_json).collect(),
        total,
        &params,
    ))
}

async fn list_position_assignments(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(&session, &["iam.assignments.read"]) {
        return response;
    }
    let (assignments, total, params) = match paged_position_assignments(pg, &session, &query).await
    {
        Ok(value) => value,
        Err(error) => return directory_query_error(error),
    };
    appbase_ok(list_page_json(
        assignments
            .iter()
            .map(position_assignment_to_json)
            .collect(),
        total,
        &params,
    ))
}

async fn list_role_bindings(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Some(session) = require_session_from_context(pg, &ctx).await else {
        return iam_session_required_error();
    };
    if let Some(response) = ensure_directory_permission(&session, &["iam.role_bindings.read"]) {
        return response;
    }
    let (bindings, total, params) = match paged_role_bindings(pg, &session, &query).await {
        Ok(value) => value,
        Err(error) => return directory_query_error(error),
    };
    appbase_ok(list_page_json(
        bindings.iter().map(role_binding_to_json).collect(),
        total,
        &params,
    ))
}

async fn create_authenticated_session_response(
    state: &LocalIamState,
    user: &LocalIamUser,
    runtime_app_id: &str,
    policy_app_id: &str,
    device_id: Option<&str>,
    requested_scope: Option<LoginAccountScope>,
    phase: SessionPhase,
) -> Response {
    match create_authenticated_session_or_challenge(
        state,
        user,
        None,
        runtime_app_id,
        policy_app_id,
        device_id,
        requested_scope,
        phase,
    )
    .await
    {
        AuthenticatedSessionOutcome::Session(session) => appbase_ok(session_to_json(&session)),
        AuthenticatedSessionOutcome::Challenge(challenge) => appbase_ok(challenge),
        AuthenticatedSessionOutcome::Error(response) => response,
    }
}

/// Reads the optional opaque client device identity from a login command.
///
/// Every interactive login surface accepts `deviceId`; the session factory uses
/// it to replace only the previous session of that application on that device
/// instead of every session of the application.
fn resolve_request_device_id(body: &Value) -> Option<String> {
    let raw = optional_string(body.get("deviceId"))
        .or_else(|| optional_string(body.get("device_id")))
        .or_else(|| optional_string(body.get("deviceID")));
    normalize_session_device_id(raw.as_deref()).ok().flatten()
}

async fn record_successful_password_login(
    pg: &PgPool,
    config: &LocalIamConfig,
    user: &LocalIamUser,
    account: &str,
) {
    let account = canonical_identity(account);
    crate::security_events::record_login_success(
        pg,
        &user.tenant_id,
        &user.id,
        &account,
        "password",
    )
    .await;
    crate::audit_events::record_login_success(
        pg,
        config,
        &user.tenant_id,
        &user.id,
        &account,
        "password",
    )
    .await;
}

enum AuthenticatedSessionOutcome {
    Session(LocalSession),
    Challenge(Value),
    Error(Response),
}

async fn create_authenticated_session_or_challenge(
    state: &LocalIamState,
    user: &LocalIamUser,
    qr_session_key: Option<String>,
    runtime_app_id: &str,
    policy_app_id: &str,
    device_id: Option<&str>,
    requested_scope: Option<LoginAccountScope>,
    phase: SessionPhase,
) -> AuthenticatedSessionOutcome {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return AuthenticatedSessionOutcome::Error(
            postgres_pool_or_error(state).err().expect("error response"),
        );
    };
    let memberships =
        match active_organization_memberships_for_user(pg, &user.tenant_id, user).await {
            Ok(items) => items,
            Err(error) => {
                return AuthenticatedSessionOutcome::Error(directory_query_error(error));
            }
        };
    // One entry per organization, not one per membership row: the decision
    // below counts the enterprises this person can actually sign in to.
    let eligible_memberships = login_eligible_organization_memberships(memberships);
    let session_ttl_seconds = state.session_ttl_seconds(&user.tenant_id).await;
    // A surface that does not ask for an account type (OAuth, QR completion,
    // session bridge) still has to honour the deployment policy: when the
    // operator left exactly one login channel open, that channel is the only
    // possible outcome, so the implicit request resolves to it.
    // The effective policy binds every grant that funnels into this decision
    // (password, code, OAuth, QR completion, mini-program, session bridge),
    // not only the credential-entry handler that pre-checks it: an explicit
    // request for a disabled channel is refused here, and an implicit request
    // resolves to the sole open channel when exactly one is enabled.
    let policy = state
        .account_scope_policy_for_app(&user.tenant_id, Some(policy_app_id))
        .await;
    if let Some(scope) = requested_scope {
        if !policy.login_enabled(scope) {
            return AuthenticatedSessionOutcome::Error(account_scope_login_disabled_error(scope));
        }
    }
    let requested_scope = match requested_scope {
        Some(scope) => Some(scope),
        None => match (
            policy.personal_login_enabled,
            policy.enterprise_login_enabled,
        ) {
            (true, false) => Some(LoginAccountScope::Personal),
            (false, true) => Some(LoginAccountScope::Enterprise),
            _ => None,
        },
    };
    // The binding gate runs after account-type validation and before any
    // organization picker or session is issued. It is shared by every grant
    // (password, code, OAuth, QR completion, mini program, session bridge) so a
    // requirement cannot be bypassed by choosing a different login surface.
    let binding_policy = effective_account_binding_policy(state, pg, Some(&user.tenant_id)).await;
    match login_binding::challenge_if_required(
        pg,
        &binding_policy,
        user,
        phase,
        runtime_app_id,
        policy_app_id,
        device_id,
        requested_scope,
        qr_session_key.clone(),
    )
    .await
    {
        Ok(Some(challenge)) => return AuthenticatedSessionOutcome::Challenge(challenge),
        Ok(None) => {}
        Err(error) => {
            tracing::error!(%error, "login binding policy evaluation failed");
            return AuthenticatedSessionOutcome::Error(appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_login_binding_unavailable",
                "login binding policy is temporarily unavailable",
            ));
        }
    }
    // The account-type decision lives here, once, so the 0/1/many rule is
    // readable in one place:
    //
    //   * personal — explicit, or an implicit login that named no account type
    //     (OAuth, QR completion, code login, session bridge): the platform
    //     context is what was asked for and is issued directly. Entering an
    //     organization is always an explicit act, never a picker forced on a
    //     personal login.
    //   * enterprise with 0 eligible organizations — there is nothing to sign
    //     in to, and inventing a personal session would silently ignore the
    //     requested account type.
    //   * enterprise with exactly 1 — nothing to choose, so sign in directly
    //     instead of showing a one-option picker.
    //   * enterprise with more than 1 — only the person may choose.
    let enterprise_decision = decide_enterprise_login(&eligible_memberships);
    let target_organization_id = if requested_scope == Some(LoginAccountScope::Enterprise) {
        match enterprise_decision {
            EnterpriseLoginDecision::Organization(organization_id) => Some(organization_id),
            EnterpriseLoginDecision::MembershipRequired => {
                return AuthenticatedSessionOutcome::Error(appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_enterprise_membership_required",
                    "This account does not belong to an active organization. Ask an administrator to add you to an organization before signing in to this application.",
                ));
            }
            EnterpriseLoginDecision::SelectionRequired => {
                return match login_context_selection_challenge_json(
                    state,
                    user,
                    eligible_memberships,
                    qr_session_key,
                    runtime_app_id,
                    policy_app_id,
                    device_id,
                    // This picker is reached only for an explicit enterprise
                    // login with several organizations. Offering the personal
                    // option here would silently turn "sign in to my company"
                    // into a mixed context picker; personal login is a
                    // separate explicit choice on the login surface.
                    false,
                )
                .await
                {
                    Ok(challenge) => AuthenticatedSessionOutcome::Challenge(challenge),
                    Err(error) => AuthenticatedSessionOutcome::Error(appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_ephemeral_unavailable",
                        &error,
                    )),
                };
            }
        }
    } else {
        None
    };
    match create_session_record_with_device(
        pg,
        &state.config,
        user,
        target_organization_id,
        runtime_app_id,
        device_id,
        session_ttl_seconds,
    )
    .await
    {
        Ok(session) => AuthenticatedSessionOutcome::Session(session),
        Err(error) => {
            tracing::error!(%error, "authenticated session creation failed");
            AuthenticatedSessionOutcome::Error(appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_session_create_failed",
                &error,
            ))
        }
    }
}

/// One login candidate per organization, highest privilege first.
///
/// The 0/1/many login decision counts organizations, but
/// `iam_organization_membership` may legally hold several active rows for the
/// same organization (the uniqueness key includes `membership_kind`). Collapsing
/// by `organization_id` keeps a second row from turning one enterprise into a
/// two-option picker, and keeps the continuation's `organization_ids` free of
/// duplicates that would otherwise defeat the single-candidate completion.
fn login_eligible_organization_memberships(
    memberships: Vec<LocalOrganizationMembership>,
) -> Vec<LocalOrganizationMembership> {
    let mut ranked = memberships
        .into_iter()
        .filter(|membership| {
            !membership.organization_id.trim().is_empty()
                && !is_platform_organization_id(&membership.organization_id)
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| {
        membership_kind_rank(&left.membership_type)
            .cmp(&membership_kind_rank(&right.membership_type))
            .then_with(|| right.primary.cmp(&left.primary))
            .then_with(|| left.id.cmp(&right.id))
    });
    let mut seen = BTreeSet::new();
    ranked.retain(|membership| seen.insert(membership.organization_id.clone()));
    ranked.sort_by(|left, right| {
        right
            .primary
            .cmp(&left.primary)
            .then_with(|| left.organization_id.cmp(&right.organization_id))
    });
    ranked
}

/// Privilege order of a membership kind: an `owner` row must never be shadowed
/// by the person's own employee row in the same organization.
fn membership_kind_rank(kind: &str) -> u8 {
    match kind {
        "owner" => 0,
        "admin" => 1,
        _ => 2,
    }
}

/// What an explicit enterprise login may do, decided purely from the number of
/// distinct enterprises the account belongs to.
///
/// Kept separate from the session plumbing so the 0/1/many rule is a value a
/// test can assert instead of a side effect inside an async handler.
#[derive(Debug, PartialEq, Eq)]
enum EnterpriseLoginDecision {
    /// Zero eligible enterprises: the login is refused rather than downgraded
    /// to a personal session, which would ignore the requested account type.
    MembershipRequired,
    /// Exactly one enterprise: sign in to it directly, no picker.
    Organization(String),
    /// More than one enterprise: only the person may choose, so the server
    /// never resolves the target itself.
    SelectionRequired,
}

fn decide_enterprise_login(
    eligible_memberships: &[LocalOrganizationMembership],
) -> EnterpriseLoginDecision {
    let Some((only, rest)) = eligible_memberships.split_first() else {
        return EnterpriseLoginDecision::MembershipRequired;
    };
    if rest.is_empty() {
        return EnterpriseLoginDecision::Organization(only.organization_id.clone());
    }
    EnterpriseLoginDecision::SelectionRequired
}

/// Login-eligible memberships: active membership in an active organization.
/// KYB `verification_status` deliberately does not gate login (a workspace
/// exists before it is certified); it gates certified-only capabilities.
async fn active_organization_memberships_for_user(
    pg: &PgPool,
    tenant_id: &str,
    user: &LocalIamUser,
) -> Result<Vec<LocalOrganizationMembership>, sqlx::Error> {
    let row_limit = sdkwork_iam_bootstrap::IAM_ACTIVE_ORGANIZATION_MEMBERSHIP_ROW_LIMIT + 1;
    let rows = sqlx::query(
        "SELECT m.id, m.tenant_id, m.organization_id, m.user_id, m.membership_kind, m.is_primary, m.status \
         FROM iam_organization_membership m \
         JOIN iam_organization o ON o.tenant_id = m.tenant_id AND o.id = m.organization_id \
         WHERE m.tenant_id = $1 AND m.user_id = $2 AND m.status IN ('active', '1') \
           AND o.status = 'active' \
         ORDER BY m.is_primary DESC, m.organization_id, m.id \
         LIMIT $3",
    )
    .bind(tenant_id)
    .bind(&user.id)
    .bind(row_limit)
    .fetch_all(pg)
    .await?;

    if rows.len() > sdkwork_iam_bootstrap::IAM_ACTIVE_ORGANIZATION_MEMBERSHIP_ROW_LIMIT as usize {
        return Err(sqlx::Error::Protocol(
            "active organization membership row limit exceeded".into(),
        ));
    }

    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| LocalOrganizationMembership {
            id: row.get(0),
            tenant_id: row.get(1),
            organization_id: row.get(2),
            user_id: row.get(3),
            membership_type: row.get(4),
            primary: row.get::<i32, _>(5) != 0,
            status: row.get(6),
            order: index as i64,
            user: user.clone(),
        })
        .collect())
}

/// Resolves the caller's effective `membership_kind` in one organization.
///
/// Returns `None` when the caller holds no active membership there, which is
/// what turns the roster into a 403. A person can hold several active rows in
/// the same organization (the uniqueness key includes the kind), so the rows
/// are ranked and the highest privilege wins: an `owner` row must never be
/// shadowed by the person's own `member` row.
async fn active_organization_membership_kind(
    pg: &PgPool,
    session: &LocalSession,
    organization_id: &str,
) -> Result<Option<String>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT membership_kind FROM iam_organization_membership \
         WHERE tenant_id = $1 AND organization_id = $2 AND user_id = $3 \
           AND (status = 'active' OR status = '1') \
         ORDER BY CASE membership_kind WHEN 'owner' THEN 0 WHEN 'admin' THEN 1 ELSE 2 END, id \
         LIMIT 1",
    )
    .bind(&session.context.tenant_id)
    .bind(organization_id)
    .bind(&session.context.user_id)
    .fetch_optional(pg)
    .await?;
    Ok(row.map(|row| row.get(0)))
}

/// Legacy membership rows store `status = '1'`; the roster contract reports
/// `active` so a legacy row cannot leak its storage encoding onto the wire.
fn organization_membership_status(raw: String) -> String {
    if raw == "1" {
        "active".to_owned()
    } else {
        raw
    }
}

async fn organization_status(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
) -> Option<String> {
    sqlx::query_scalar::<_, String>(
        "SELECT status FROM iam_organization \
         WHERE tenant_id = $1 AND id = $2 \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
    .ok()
    .flatten()
}

async fn has_active_organization_membership(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    user_id: &str,
) -> bool {
    sqlx::query(
        "SELECT 1 FROM iam_organization_membership m \
         JOIN iam_organization o ON o.tenant_id = m.tenant_id AND o.id = m.organization_id \
         WHERE m.tenant_id = $1 AND m.organization_id = $2 AND m.user_id = $3 \
           AND m.status IN ('active', '1') AND o.status = 'active' \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(user_id)
    .fetch_optional(pg)
    .await
    .ok()
    .flatten()
    .is_some()
}

/// Whether the session may browse the tenant directory (organizations,
/// departments, memberships, role bindings).
///
/// Two principal kinds reach this surface and they must not be conflated:
///
/// 1. **Directory administrators** hold an explicit IAM directory permission
///    (`iam.organizations.read` and friends) or the organization admin role.
/// 2. **Tenant members** hold an active `iam_tenant_member` row but no
///    directory grant at all — the platform bootstrap owner is one of them.
///    They may read the directory structure; every write stays behind its own
///    permission check, so this only opens the read side of the tenant they
///    already belong to. Without this arm a platform super admin could sign in
///    (the login-context flow never offers an organization) and then be denied
///    the organization architecture screen the console links to.
fn session_can_read_directory(session: &LocalSession) -> bool {
    if crate::authorization::session_has_any_permission(session, &DIRECTORY_READ_PERMISSIONS)
        || session
            .context
            .standard_role_codes
            .iter()
            .any(|code| code == sdkwork_iam_context_service::ORG_ADMIN_ROLE_CODE)
    {
        return true;
    }
    sdkwork_iam_context_service::has_permission_in_scope(
        &session.context.permission_scope,
        sdkwork_iam_bootstrap::TENANT_DIRECTORY_READ_PERMISSION,
    )
}

const DIRECTORY_READ_PERMISSIONS: &[&str] = &[
    "iam.organizations.read",
    "iam.departments.read",
    "iam.memberships.read",
    "iam.assignments.read",
    "iam.positions.read",
    "iam.role_bindings.read",
    "iam.users.read",
];

fn ensure_directory_permission(session: &LocalSession, permissions: &[&str]) -> Option<Response> {
    if crate::authorization::session_has_any_permission(session, permissions)
        || session
            .context
            .standard_role_codes
            .iter()
            .any(|code| code == sdkwork_iam_context_service::ORG_ADMIN_ROLE_CODE)
        || session_can_read_directory(session)
    {
        None
    } else {
        Some(iam_permission_forbidden_error())
    }
}

async fn persist_login_continuation(
    state: &LocalIamState,
    continuation_token: &str,
    continuation: &LocalLoginContinuation,
) -> Result<(), String> {
    let pg = state
        .pool
        .as_postgres()
        .ok_or_else(|| "login continuation requires PostgreSQL ephemeral storage".to_string())?;
    crate::ephemeral::insert_login_continuation(
        pg,
        LOCAL_EPHEMERAL_SCOPE,
        continuation_token,
        continuation,
    )
    .await
}

async fn login_context_selection_challenge_json(
    state: &LocalIamState,
    user: &LocalIamUser,
    memberships: Vec<LocalOrganizationMembership>,
    qr_session_key: Option<String>,
    runtime_app_id: &str,
    policy_app_id: &str,
    device_id: Option<&str>,
    include_personal_option: bool,
) -> Result<Value, String> {
    let organization_ids = memberships
        .iter()
        .map(|membership| membership.organization_id.clone())
        .collect::<Vec<_>>();
    let organizations = if let Some(pg) = state.pool.as_postgres() {
        match organizations_by_ids(pg, &user.tenant_id, &organization_ids).await {
            Ok(items) => items
                .into_iter()
                .filter_map(|organization| {
                    memberships
                        .iter()
                        .find(|membership| membership.organization_id == organization.id)
                        .map(|membership| {
                            let mut value = organization_to_json(&organization);
                            value["membershipId"] = json!(membership.id);
                            value["membershipKind"] = json!(membership.membership_type);
                            value["primary"] = json!(membership.primary);
                            value
                        })
                })
                .collect::<Vec<_>>(),
            Err(error) => {
                return Err(format!("load login organizations failed: {error}"));
            }
        }
    } else {
        Vec::new()
    };
    let continuation_token = generate_opaque_token("login-continuation");
    let expire_time = current_millis() + LOGIN_CONTINUATION_TTL_MILLIS;
    let continuation = LocalLoginContinuation {
        continuation_kind: "login_context".to_string(),
        device_id: device_id.map(str::to_string),
        expire_time,
        organization_ids,
        policy_app_id: policy_app_id.to_owned(),
        qr_session_key,
        runtime_app_id: runtime_app_id.to_owned(),
        tenant_id: user.tenant_id.clone(),
        user: user.clone(),
    };
    persist_login_continuation(state, &continuation_token, &continuation).await?;

    // One organization-login option per login-eligible organization. The option
    // carries the real organization id so a client never has to derive it from
    // the display list: a selection screen that shows organizations but submits
    // an empty id is rejected by `iam_organization_required`.
    let mut options = if include_personal_option {
        vec![json!({
            "loginScope": "TENANT",
            "organizationId": PLATFORM_ORGANIZATION_ID,
            "displayName": "Personal account"
        })]
    } else {
        Vec::new()
    };
    options.extend(organizations.iter().map(|organization| {
        let organization_id = optional_string(organization.get("organizationId"))
            .or_else(|| optional_string(organization.get("id")))
            .unwrap_or_default();
        let display_name = optional_string(organization.get("displayName"))
            .or_else(|| optional_string(organization.get("name")))
            .unwrap_or_else(|| organization_id.clone());
        json!({
            "loginScope": "ORGANIZATION",
            "organizationId": organization_id,
            "displayName": display_name,
            "requiresOrganizationSelection": true
        })
    }));

    Ok(json!({
        "accessToken": Value::Null,
        "authToken": Value::Null,
        "challengeType": if include_personal_option {
            "LOGIN_CONTEXT_SELECTION"
        } else {
            "ORGANIZATION_SELECTION"
        },
        "continuationToken": continuation_token,
        "expiresAt": expire_time,
        "user": user_to_json(user),
        "options": options,
        "organizations": organizations,
        "refreshToken": Value::Null
    }))
}

async fn organizations_by_ids(
    pg: &PgPool,
    tenant_id: &str,
    organization_ids: &[String],
) -> Result<Vec<LocalOrganization>, sqlx::Error> {
    if organization_ids.is_empty() {
        return Ok(Vec::new());
    }

    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, parent_organization_id, name, organization_kind, \
                tenant_boundary_kind, data_boundary_kind, app_boundary_enabled, \
                verification_status, status, {} \
         FROM iam_organization \
         WHERE tenant_id = $1 AND id = ANY($2) AND status = 'active' \
         ORDER BY name, id",
        crate::directory::ORGANIZATION_PROFILE_COLUMNS
    )))
    .bind(tenant_id)
    .bind(organization_ids)
    .fetch_all(pg)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| crate::directory::organization_from_row(&row, 0))
        .collect())
}

async fn load_organization(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
) -> Option<LocalOrganization> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, parent_organization_id, name, organization_kind, \
                tenant_boundary_kind, data_boundary_kind, app_boundary_enabled, \
                verification_status, status, {} \
         FROM iam_organization \
         WHERE tenant_id = $1 AND id = $2 AND status = 'active' \
         LIMIT 1",
        crate::directory::ORGANIZATION_PROFILE_COLUMNS
    )))
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
    .ok()??;
    Some(crate::directory::organization_from_row(&row, 0))
}

async fn accessible_organization_ids_for_session(
    pg: &PgPool,
    session: &LocalSession,
) -> Result<Vec<String>, sqlx::Error> {
    if let Some(organization_id) = session
        .context
        .organization_id
        .as_ref()
        .filter(|value| !crate::is_blank(Some(value)) && *value != "0")
    {
        return Ok(vec![organization_id.clone()]);
    }
    let memberships =
        active_organization_memberships_for_user(pg, &session.context.tenant_id, &session.user)
            .await?;
    Ok(login_eligible_organization_memberships(memberships)
        .into_iter()
        .map(|membership| membership.organization_id)
        .collect())
}

/// Resolves the organization scope of a directory list from the access token.
///
/// `API_SPEC` section 10 forbids a client query parameter from selecting the
/// current organization scope, so the scope is never read from `query`. An
/// organization-level token narrows the directory to its own organization; a
/// tenant-level token keeps every organization the caller may act in, which is
/// exactly the `accessible_organization_ids_for_session` set the list already
/// filters on.
fn session_organization_scope(session: &LocalSession) -> Option<String> {
    directory_organization_scope(session.context.organization_id.as_deref())
}

/// Classifies an access-token organization claim into a directory scope.
///
/// The `0` sentinel means "tenant level", so it is not an organization filter;
/// returning it would narrow an unnarrowed list to nothing.
fn directory_organization_scope(claim: Option<&str>) -> Option<String> {
    claim
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "0")
        .map(str::to_owned)
}

async fn scoped_organizations_for_session(
    pg: &PgPool,
    session: &LocalSession,
    query: &HashMap<String, String>,
) -> Result<Vec<LocalOrganization>, String> {
    let organization_ids = accessible_organization_ids_for_session(pg, session)
        .await
        .map_err(|error| format!("load accessible organizations failed: {error}"))?;
    if organization_ids.is_empty() {
        return Ok(Vec::new());
    }
    let org_id =
        optional_query_string(query, &["id"]).or_else(|| session_organization_scope(session));
    let parent_id = optional_query_string(
        query,
        &[
            "parentOrganizationId",
            "parent_organization_id",
            "parentId",
            "parent_id",
        ],
    );
    let tree_limit = sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES + 1;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, parent_organization_id, name, organization_kind, \
                tenant_boundary_kind, data_boundary_kind, app_boundary_enabled, \
                verification_status, status, {} \
         FROM iam_organization \
         WHERE tenant_id = $1 AND status = 'active' AND id = ANY($2) \
           AND ($3::text IS NULL OR id = $3) \
           AND ($4::text IS NULL OR parent_organization_id = $4) \
         ORDER BY name, id \
         LIMIT $5",
        crate::directory::ORGANIZATION_PROFILE_COLUMNS
    )))
    .bind(&session.context.tenant_id)
    .bind(&organization_ids)
    .bind(&org_id)
    .bind(&parent_id)
    .bind(tree_limit)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load organization tree failed: {error}"))?;
    if rows.len() > sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES as usize {
        return Err("organization tree exceeds configured node limit".to_string());
    }
    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| crate::directory::organization_from_row(&row, index as i64))
        .collect())
}

async fn paged_organizations_for_session(
    pg: &PgPool,
    session: &LocalSession,
    query: &HashMap<String, String>,
) -> DirectoryPagedResult<LocalOrganization> {
    let params = list_page_params_for_directory(query)?;
    let search_pattern = list_search_pattern(query);
    let organization_ids = accessible_organization_ids_for_session(pg, session).await?;
    if organization_ids.is_empty() {
        return Ok((Vec::new(), 0, params));
    }
    let org_id =
        optional_query_string(query, &["id"]).or_else(|| session_organization_scope(session));
    let parent_id = optional_query_string(
        query,
        &[
            "parentOrganizationId",
            "parent_organization_id",
            "parentId",
            "parent_id",
        ],
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, parent_organization_id, name, organization_kind, \
                tenant_boundary_kind, data_boundary_kind, app_boundary_enabled, \
                verification_status, status, {}, COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_organization \
         WHERE tenant_id = $1 AND status = 'active' AND id = ANY($2) \
           AND ($3::text IS NULL OR id = $3) \
           AND ($4::text IS NULL OR parent_organization_id = $4) \
           AND ($5::text IS NULL OR LOWER(name) LIKE $5 OR LOWER(id) LIKE $5) \
         ORDER BY name, id \
         LIMIT $6 OFFSET $7",
        crate::directory::ORGANIZATION_PROFILE_COLUMNS
    )))
    .bind(&session.context.tenant_id)
    .bind(&organization_ids)
    .bind(&org_id)
    .bind(&parent_id)
    .bind(&search_pattern)
    .bind(params.page_size)
    .bind(params.offset)
    .fetch_all(pg)
    .await?;
    let total = total_from_rows(&rows);
    let organizations = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| crate::directory::organization_from_row(&row, index as i64))
        .collect();
    Ok((organizations, total, params))
}

async fn paged_organization_memberships(
    pg: &PgPool,
    session: &LocalSession,
    query: &HashMap<String, String>,
) -> DirectoryPagedResult<LocalOrganizationMembership> {
    let params = list_page_params_for_directory(query)?;
    let search_pattern = list_search_pattern(query);
    let membership_id = optional_query_string(
        query,
        &[
            "membershipId",
            "membership_id",
            "organizationMembershipId",
            "organization_membership_id",
            "id",
        ],
    );
    let organization_id = session_organization_scope(session);
    let user_id = optional_query_string(query, &["userId", "user_id"]);
    let status = optional_query_string(query, &["status"]);
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT m.id, m.tenant_id, m.organization_id, m.user_id, m.membership_kind, \
                m.is_primary, m.status, u.username, u.display_name, u.email, u.phone, \
                u.email_verified, u.phone_verified, u.last_login_at, u.password_changed_at, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_organization_membership m \
         JOIN iam_user u ON u.id = m.user_id \
         WHERE m.tenant_id = $1 AND m.user_id = $2 AND m.status = 'active' \
           AND ($3::text IS NULL OR m.id = $3) \
           AND m.organization_id = COALESCE(NULLIF($4::text, ''), m.organization_id) \
           AND ($5::text IS NULL OR m.user_id = $5) \
           AND ($6::text IS NULL OR m.status = $6) \
           AND ($9::text IS NULL OR LOWER(u.username) LIKE $9 OR LOWER(u.display_name) LIKE $9 \
                OR LOWER(COALESCE(u.email, '')) LIKE $9) \
         ORDER BY m.is_primary DESC, u.display_name, m.id \
         LIMIT $7 OFFSET $8"
    )))
    .bind(&session.context.tenant_id)
    .bind(&session.context.user_id)
    .bind(&membership_id)
    .bind(&organization_id)
    .bind(&user_id)
    .bind(&status)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg)
    .await?;
    let total = total_from_rows(&rows);
    let memberships = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| {
            let user_id: String = row.get(3);
            let user = row_user_from_join(&row, &user_id, 7);
            LocalOrganizationMembership {
                id: row.get(0),
                tenant_id: row.get(1),
                organization_id: row.get(2),
                user_id: row.get(3),
                membership_type: row.get(4),
                primary: row.get::<i32, _>(5) != 0,
                status: row.get(6),
                order: index as i64,
                user,
            }
        })
        .collect();
    Ok((memberships, total, params))
}

/// Reads one page of the roster of a single organization.
///
/// Rows come from `iam_organization_membership` joined with `iam_user`, scoped
/// to the session tenant and the addressed organization, and restricted to
/// membership rows that are active (`'active'`, or the legacy `'1'` encoding).
/// All ids stay bound as text; nothing is interpolated into the statement.
async fn paged_organization_members(
    pg: &PgPool,
    session: &LocalSession,
    organization_id: &str,
    role: Option<&str>,
    query: &HashMap<String, String>,
) -> DirectoryPagedResult<LocalOrganizationMember> {
    let params = clamped_list_page_params_for_directory(query)?;
    let search_pattern = escaped_list_search_pattern(query);
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT m.id, m.user_id, m.membership_kind, m.status, m.is_primary, \
                u.display_name, u.username, u.email, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_organization_membership m \
         JOIN iam_user u ON u.id = m.user_id AND u.tenant_id = m.tenant_id \
         WHERE m.tenant_id = $1 AND m.organization_id = $2 \
           AND (m.status = 'active' OR m.status = '1') \
           AND ($3::text IS NULL OR m.membership_kind = $3) \
           AND ($4::text IS NULL OR LOWER(u.username) LIKE $4 ESCAPE '\\' \
                OR LOWER(u.display_name) LIKE $4 ESCAPE '\\' \
                OR LOWER(COALESCE(u.email, '')) LIKE $4 ESCAPE '\\') \
         ORDER BY m.is_primary DESC, u.display_name, m.id \
         LIMIT $5 OFFSET $6"
    )))
    .bind(&session.context.tenant_id)
    .bind(organization_id)
    .bind(role)
    .bind(&search_pattern)
    .bind(params.page_size)
    .bind(params.offset)
    .fetch_all(pg)
    .await?;
    let total = total_from_rows(&rows);
    let members = rows
        .into_iter()
        .map(|row| LocalOrganizationMember {
            membership_id: row.get(0),
            user_id: row.get(1),
            membership_kind: row.get(2),
            status: organization_membership_status(row.get(3)),
            primary: row.get::<i32, _>(4) != 0,
            display_name: row.get(5),
            username: row.get(6),
            email: row.get(7),
        })
        .collect();
    Ok((members, total, params))
}

async fn scoped_departments_for_session(
    pg: &PgPool,
    session: &LocalSession,
    query: &HashMap<String, String>,
) -> Result<Vec<LocalDepartment>, String> {
    let organization_ids = accessible_organization_ids_for_session(pg, session)
        .await
        .map_err(|error| format!("load accessible organizations failed: {error}"))?;
    if organization_ids.is_empty() {
        return Ok(Vec::new());
    }
    let organization_id = session_organization_scope(session);
    let department_id = optional_query_string(query, &["departmentId", "department_id", "id"]);
    let parent_id = optional_query_string(
        query,
        &[
            "parentDepartmentId",
            "parent_department_id",
            "parentId",
            "parent_id",
        ],
    );
    let tree_limit = sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES + 1;
    let rows = sqlx::query(
        "SELECT id, tenant_id, organization_id, parent_department_id, name, status \
         FROM iam_department \
         WHERE tenant_id = $1 AND status = 'active' AND organization_id = ANY($2) \
           AND organization_id = COALESCE(NULLIF($3::text, ''), organization_id) \
           AND ($4::text IS NULL OR id = $4) \
           AND ($5::text IS NULL OR parent_department_id = $5) \
         ORDER BY name, id \
         LIMIT $6",
    )
    .bind(&session.context.tenant_id)
    .bind(&organization_ids)
    .bind(&organization_id)
    .bind(&department_id)
    .bind(&parent_id)
    .bind(tree_limit)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load department tree failed: {error}"))?;
    if rows.len() > sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES as usize {
        return Err("department tree exceeds configured node limit".to_string());
    }
    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| LocalDepartment {
            id: row.get(0),
            tenant_id: row.get(1),
            organization_id: row.get(2),
            parent_department_id: row.get(3),
            name: row.get(4),
            status: row.get(5),
            order: index as i64,
            version: row.try_get::<i32, _>(6).unwrap_or(0),
        })
        .collect())
}

async fn paged_departments_for_session(
    pg: &PgPool,
    session: &LocalSession,
    query: &HashMap<String, String>,
) -> DirectoryPagedResult<LocalDepartment> {
    let params = list_page_params_for_directory(query)?;
    let search_pattern = list_search_pattern(query);
    let organization_ids = accessible_organization_ids_for_session(pg, session).await?;
    if organization_ids.is_empty() {
        return Ok((Vec::new(), 0, params));
    }
    let organization_id = session_organization_scope(session);
    let department_id = optional_query_string(query, &["departmentId", "department_id", "id"]);
    let parent_id = optional_query_string(
        query,
        &[
            "parentDepartmentId",
            "parent_department_id",
            "parentId",
            "parent_id",
        ],
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, organization_id, parent_department_id, name, status, sort_order, version, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_department \
         WHERE tenant_id = $1 AND status = 'active' AND organization_id = ANY($2) \
           AND organization_id = COALESCE(NULLIF($3::text, ''), organization_id) \
           AND ($4::text IS NULL OR id = $4) \
           AND ($5::text IS NULL OR parent_department_id = $5) \
           AND ($6::text IS NULL OR LOWER(name) LIKE $6 OR LOWER(id) LIKE $6) \
         ORDER BY sort_order, name, id \
         LIMIT $7 OFFSET $8"
    )))
    .bind(&session.context.tenant_id)
    .bind(&organization_ids)
    .bind(&organization_id)
    .bind(&department_id)
    .bind(&parent_id)
    .bind(&search_pattern)
    .bind(params.page_size)
    .bind(params.offset)
    .fetch_all(pg)
    .await?;
    let total = total_from_rows(&rows);
    let departments = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| LocalDepartment {
            id: row.get(0),
            tenant_id: row.get(1),
            organization_id: row.get(2),
            parent_department_id: row.get(3),
            name: row.get(4),
            status: row.get(5),
            // Persisted sibling order (migration 0049); falls back to the page
            // index only for the tree endpoint, which still maps by position.
            order: row
                .try_get::<i32, _>(6)
                .map(i64::from)
                .unwrap_or(index as i64),
            version: row.try_get::<i32, _>(7).unwrap_or(0),
        })
        .collect();
    Ok((departments, total, params))
}

async fn paged_department_assignments(
    pg: &PgPool,
    session: &LocalSession,
    query: &HashMap<String, String>,
) -> DirectoryPagedResult<LocalDepartmentAssignment> {
    let params = list_page_params_for_directory(query)?;
    let search_pattern = list_search_pattern(query);
    let assignment_id = optional_query_string(
        query,
        &[
            "assignmentId",
            "assignment_id",
            "departmentAssignmentId",
            "department_assignment_id",
            "id",
        ],
    );
    let organization_id = session_organization_scope(session);
    let department_id = optional_query_string(query, &["departmentId", "department_id"]);
    let membership_id = optional_query_string(
        query,
        &[
            "membershipId",
            "membership_id",
            "organizationMembershipId",
            "organization_membership_id",
        ],
    );
    let user_id = optional_query_string(query, &["userId", "user_id"]);
    let status = optional_query_string(query, &["status"]);
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT a.id, a.tenant_id, a.organization_id, a.organization_membership_id, \
                a.department_id, a.user_id, a.assignment_kind, a.status, \
                u.username, u.display_name, u.email, u.phone, u.email_verified, \
                u.phone_verified, u.last_login_at, u.password_changed_at, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_department_assignment a \
         JOIN iam_user u ON u.id = a.user_id \
         WHERE a.tenant_id = $1 AND a.user_id = $2 AND a.status = 'active' \
           AND ($3::text IS NULL OR a.id = $3) \
           AND a.organization_id = COALESCE(NULLIF($4::text, ''), a.organization_id) \
           AND ($5::text IS NULL OR a.department_id = $5) \
           AND ($6::text IS NULL OR a.organization_membership_id = $6) \
           AND ($7::text IS NULL OR a.user_id = $7) \
           AND ($8::text IS NULL OR a.status = $8) \
           AND ($11::text IS NULL OR LOWER(u.username) LIKE $11 OR LOWER(u.display_name) LIKE $11 \
                OR LOWER(COALESCE(u.email, '')) LIKE $11) \
         ORDER BY u.display_name, a.id \
         LIMIT $9 OFFSET $10"
    )))
    .bind(&session.context.tenant_id)
    .bind(&session.context.user_id)
    .bind(&assignment_id)
    .bind(&organization_id)
    .bind(&department_id)
    .bind(&membership_id)
    .bind(&user_id)
    .bind(&status)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg)
    .await?;
    let total = total_from_rows(&rows);
    let assignments = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| {
            let user_id: String = row.get(5);
            let user = row_user_from_join(&row, &user_id, 8);
            LocalDepartmentAssignment {
                id: row.get(0),
                tenant_id: row.get(1),
                organization_id: row.get(2),
                organization_membership_id: row.get(3),
                department_id: row.get(4),
                user_id: row.get(5),
                assignment_type: row.get(6),
                status: row.get(7),
                order: index as i64,
                user,
            }
        })
        .collect();
    Ok((assignments, total, params))
}

async fn paged_positions(
    pg: &PgPool,
    session: &LocalSession,
    query: &HashMap<String, String>,
) -> DirectoryPagedResult<LocalPosition> {
    let params = list_page_params_for_directory(query)?;
    let search_pattern = list_search_pattern(query);
    let organization_ids = accessible_organization_ids_for_session(pg, session).await?;
    if organization_ids.is_empty() {
        return Ok((Vec::new(), 0, params));
    }
    let organization_id = session_organization_scope(session);
    let position_id = optional_query_string(query, &["positionId", "position_id", "id"]);
    let status = optional_query_string(query, &["status"]);
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, organization_id, name, status, COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_position \
         WHERE tenant_id = $1 AND status = 'active' AND organization_id = ANY($2) \
           AND organization_id = COALESCE(NULLIF($3::text, ''), organization_id) \
           AND ($4::text IS NULL OR id = $4) \
           AND ($5::text IS NULL OR status = $5) \
           AND ($6::text IS NULL OR LOWER(name) LIKE $6 OR LOWER(id) LIKE $6) \
         ORDER BY name, id \
         LIMIT $7 OFFSET $8"
 )   ))
    .bind(&session.context.tenant_id)
    .bind(&organization_ids)
    .bind(&organization_id)
    .bind(&position_id)
    .bind(&status)
    .bind(&search_pattern)
    .bind(params.page_size)
    .bind(params.offset)
    .fetch_all(pg)
    .await?;
    let total = total_from_rows(&rows);
    let positions = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| LocalPosition {
            id: row.get(0),
            tenant_id: row.get(1),
            organization_id: row.get(2),
            name: row.get(3),
            status: row.get(4),
            order: index as i64,
        })
        .collect();
    Ok((positions, total, params))
}

async fn paged_position_assignments(
    pg: &PgPool,
    session: &LocalSession,
    query: &HashMap<String, String>,
) -> DirectoryPagedResult<LocalPositionAssignment> {
    let params = list_page_params_for_directory(query)?;
    let search_pattern = list_search_pattern(query);
    let assignment_id = optional_query_string(
        query,
        &[
            "positionAssignmentId",
            "position_assignment_id",
            "assignmentId",
            "assignment_id",
            "id",
        ],
    );
    let department_assignment_id = optional_query_string(
        query,
        &["departmentAssignmentId", "department_assignment_id"],
    );
    let organization_id = session_organization_scope(session);
    let department_id = optional_query_string(query, &["departmentId", "department_id"]);
    let position_id = optional_query_string(query, &["positionId", "position_id"]);
    let user_id = optional_query_string(query, &["userId", "user_id"]);
    let status = optional_query_string(query, &["status"]);
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT a.id, a.tenant_id, a.organization_id, a.department_assignment_id, \
                a.position_id, a.user_id, a.status, d.department_id, p.name, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_position_assignment a \
         LEFT JOIN iam_department_assignment d ON d.id = a.department_assignment_id \
         LEFT JOIN iam_position p ON p.id = a.position_id \
         WHERE a.tenant_id = $1 AND a.user_id = $2 AND a.status = 'active' \
           AND ($3::text IS NULL OR a.id = $3) \
           AND ($4::text IS NULL OR a.department_assignment_id = $4) \
           AND a.organization_id = COALESCE(NULLIF($5::text, ''), a.organization_id) \
           AND ($6::text IS NULL OR d.department_id = $6) \
           AND ($7::text IS NULL OR a.position_id = $7) \
           AND ($8::text IS NULL OR a.user_id = $8) \
           AND ($9::text IS NULL OR a.status = $9) \
           AND ($12::text IS NULL OR LOWER(COALESCE(p.name, '')) LIKE $12) \
         ORDER BY p.name, a.id \
         LIMIT $10 OFFSET $11"
    )))
    .bind(&session.context.tenant_id)
    .bind(&session.context.user_id)
    .bind(&assignment_id)
    .bind(&department_assignment_id)
    .bind(&organization_id)
    .bind(&department_id)
    .bind(&position_id)
    .bind(&user_id)
    .bind(&status)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg)
    .await?;
    let total = total_from_rows(&rows);
    let assignments = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| LocalPositionAssignment {
            id: row.get(0),
            tenant_id: row.get(1),
            organization_id: row.get(2),
            department_assignment_id: row.get(3),
            position_id: row.get(4),
            user_id: row.get(5),
            status: row.get(6),
            department_id: row.get::<Option<String>, _>(7).unwrap_or_default(),
            position_name: row.get::<Option<String>, _>(8).unwrap_or_default(),
            order: index as i64,
        })
        .collect();
    Ok((assignments, total, params))
}

async fn paged_role_bindings(
    pg: &PgPool,
    session: &LocalSession,
    query: &HashMap<String, String>,
) -> DirectoryPagedResult<LocalRoleBinding> {
    let params = list_page_params_for_directory(query)?;
    let search_pattern = list_search_pattern(query);
    let binding_id = optional_query_string(query, &["roleBindingId", "role_binding_id", "id"]);
    let principal_id = optional_query_string(query, &["principalId", "principal_id"]);
    let role_code = optional_query_string(query, &["roleCode", "role_code"]);
    let scope_kind = optional_query_string(query, &["scopeKind", "scope_kind"]);
    let scope_id = optional_query_string(query, &["scopeId", "scope_id"]);
    let status = optional_query_string(query, &["status"]);
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT b.id, b.tenant_id, b.principal_id, r.code, b.scope_kind, b.scope_id, b.status, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_role_binding b \
         JOIN iam_role r ON r.id = b.role_id AND r.tenant_id = b.tenant_id \
         WHERE b.tenant_id = $1 AND b.status = 'active' \
           AND ( \
             (b.principal_kind = 'organization_membership' AND b.principal_id IN ( \
               SELECT id FROM iam_organization_membership \
               WHERE tenant_id = $1 AND user_id = $2 AND status = 'active' \
             )) \
             OR (b.principal_kind = 'user' AND b.principal_id = $2) \
           ) \
           AND ($3::text IS NULL OR b.id = $3) \
           AND ($4::text IS NULL OR b.principal_id = $4) \
           AND ($5::text IS NULL OR r.code = $5) \
           AND ($6::text IS NULL OR b.scope_kind = $6) \
           AND ($7::text IS NULL OR b.scope_id = $7) \
           AND ($8::text IS NULL OR b.status = $8) \
           AND ($11::text IS NULL OR LOWER(r.code) LIKE $11 OR LOWER(b.principal_id) LIKE $11) \
         ORDER BY r.code, b.id \
         LIMIT $9 OFFSET $10"
    )))
    .bind(&session.context.tenant_id)
    .bind(&session.context.user_id)
    .bind(&binding_id)
    .bind(&principal_id)
    .bind(&role_code)
    .bind(&scope_kind)
    .bind(&scope_id)
    .bind(&status)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg)
    .await?;
    let total = total_from_rows(&rows);
    let bindings = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| LocalRoleBinding {
            id: row.get(0),
            tenant_id: row.get(1),
            principal_id: row.get(2),
            role_code: row.get(3),
            scope_kind: row.get(4),
            scope_id: row.get(5),
            status: row.get(6),
            order: index as i64,
        })
        .collect();
    Ok((bindings, total, params))
}

/// Loads the unique active user for a pre-authentication account lookup
/// (password reset, code login). The same email/phone may exist in several
/// tenants; when more than one active account matches, the lookup fails
/// closed (`None`) instead of silently picking an arbitrary tenant's
/// account to reset or sign in.
async fn load_user_by_account_global(pg: &PgPool, account: &str) -> Option<LocalIamUser> {
    let account_key = canonical_identity(account);
    let rows = sqlx::query(
        "SELECT id, tenant_id, username, display_name, email, phone, email_verified, phone_verified, \
                last_login_at, password_changed_at \
         FROM iam_user \
         WHERE (LOWER(username) = $1 OR LOWER(email) = $1 OR phone = $1) \
           AND status = 'active' AND is_deleted = 0 \
           AND NULLIF(TRIM(tenant_id), '') IS NOT NULL \
           AND EXISTS (SELECT 1 FROM iam_tenant t WHERE t.id = iam_user.tenant_id AND t.status = 'active') \
         LIMIT 2",
    )
    .bind(account_key)
    .fetch_all(pg)
    .await
    .ok()?;
    if rows.len() != 1 {
        return None;
    }
    let row = &rows[0];
    Some(LocalIamUser {
        id: row.get(0),
        tenant_id: row.get(1),
        username: row.get(2),
        display_name: row.get(3),
        email: row.get(4),
        phone: row.get(5),
        email_verified: row.get::<i32, _>(6) != 0,
        phone_verified: row.get::<i32, _>(7) != 0,
        last_login_at: row.get(8),
        password_changed_at: row.get(9),
    })
}

async fn load_user_by_account(pg: &PgPool, tenant_id: &str, account: &str) -> Option<LocalIamUser> {
    let account_key = canonical_identity(account);
    let row = sqlx::query(
        "SELECT id, tenant_id, username, display_name, email, phone, email_verified, phone_verified, \
                last_login_at, password_changed_at \
         FROM iam_user \
         WHERE tenant_id = $1 AND (LOWER(username) = $2 OR LOWER(email) = $2 OR phone = $2) \
           AND status = 'active' AND is_deleted = 0 \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(account_key)
    .fetch_optional(pg)
    .await
    .ok()??;
    Some(LocalIamUser {
        id: row.get(0),
        tenant_id: row.get(1),
        username: row.get(2),
        display_name: row.get(3),
        email: row.get(4),
        phone: row.get(5),
        email_verified: row.get::<i32, _>(6) != 0,
        phone_verified: row.get::<i32, _>(7) != 0,
        last_login_at: row.get(8),
        password_changed_at: row.get(9),
    })
}

fn row_user_from_join(row: &sqlx::postgres::PgRow, user_id: &str, offset: usize) -> LocalIamUser {
    LocalIamUser {
        id: user_id.to_string(),
        tenant_id: row.get(1),
        username: row.get(offset),
        display_name: row.get(offset + 1),
        email: row.get(offset + 2),
        phone: row.get(offset + 3),
        email_verified: row.get::<i32, _>(offset + 4) != 0,
        phone_verified: row.get::<i32, _>(offset + 5) != 0,
        last_login_at: row.get(offset + 6),
        password_changed_at: row.get(offset + 7),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        decide_enterprise_login, directory_organization_scope,
        login_eligible_organization_memberships, mini_program_code_scene,
        normalize_enterprise_organization_name, qr_challenge_status, sole_allowed_organization_id,
        EnterpriseLoginDecision,
    };
    use crate::state::{LocalIamUser, LocalOrganizationMembership};

    fn login_test_user() -> LocalIamUser {
        LocalIamUser {
            display_name: "Test".to_string(),
            email: None,
            email_verified: false,
            id: "user-1".to_string(),
            last_login_at: None,
            password_changed_at: None,
            phone: None,
            phone_verified: false,
            tenant_id: "tenant-1".to_string(),
            username: "tester".to_string(),
        }
    }

    fn login_test_membership(
        organization_id: &str,
        membership_kind: &str,
        primary: bool,
        id: &str,
    ) -> LocalOrganizationMembership {
        LocalOrganizationMembership {
            id: id.to_string(),
            membership_type: membership_kind.to_string(),
            order: 0,
            organization_id: organization_id.to_string(),
            primary,
            status: "active".to_string(),
            tenant_id: "tenant-1".to_string(),
            user: login_test_user(),
            user_id: "user-1".to_string(),
        }
    }

    /// The platform sentinel is the personal context, never an enterprise the
    /// person could be asked to choose, so it must not reach the 0/1/many count.
    #[test]
    fn platform_organization_is_not_a_login_candidate() {
        assert!(
            login_eligible_organization_memberships(vec![login_test_membership(
                "0", "owner", false, "m-0"
            )])
            .is_empty()
        );
        assert!(
            login_eligible_organization_memberships(vec![login_test_membership(
                "  ", "owner", false, "m-blank"
            )])
            .is_empty()
        );
    }

    #[test]
    fn qr_challenge_status_distinguishes_binding_from_organization_selection() {
        assert_eq!(
            qr_challenge_status(&serde_json::json!({
                "challengeType": "LOGIN_BINDING_REQUIRED"
            })),
            "login_binding_required"
        );
        assert_eq!(
            qr_challenge_status(&serde_json::json!({
                "challengeType": "OAUTH_PHONE_BINDING_REQUIRED"
            })),
            "oauth_contact_binding_required"
        );
        assert_eq!(
            qr_challenge_status(&serde_json::json!({
                "challengeType": "OAUTH_EMAIL_BINDING_REQUIRED"
            })),
            "oauth_contact_binding_required"
        );
        assert_eq!(
            qr_challenge_status(&serde_json::json!({
                "challengeType": "LOGIN_CONTEXT_SELECTION"
            })),
            "login_context_selection_required"
        );
    }

    #[test]
    fn mini_program_code_scene_fits_wechat_32_character_limit_and_carries_purpose() {
        let session_key = crate::tokens::generate_qr_session_key();
        let login_scene = mini_program_code_scene("login", &session_key);
        let register_scene = mini_program_code_scene("register", &session_key);
        assert!(
            login_scene.len() <= 32,
            "scene exceeds WeChat's 32 visible-character limit: {login_scene}"
        );
        assert_eq!(login_scene, format!("L{session_key}"));
        assert_eq!(register_scene, format!("R{session_key}"));
        assert_eq!(register_scene.len(), login_scene.len());
        assert!(
            login_scene
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || "-_".contains(ch)),
            "scene must only use WeChat-visible ASCII characters: {login_scene}"
        );
    }

    /// A person may hold several active rows in one organization (the uniqueness
    /// key includes `membership_kind`). The login decision counts organizations,
    /// so two rows must stay one candidate and keep the highest privilege.
    #[test]
    fn several_rows_in_one_organization_count_as_one_candidate() {
        let candidates = login_eligible_organization_memberships(vec![
            login_test_membership("org-a", "employee", true, "m-employee"),
            login_test_membership("org-a", "owner", false, "m-owner"),
        ]);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].organization_id, "org-a");
        assert_eq!(candidates[0].membership_type, "owner");
    }

    /// Distinct organizations each stay a candidate — more than one is what
    /// forces the caller to choose — and the primary organization leads.
    #[test]
    fn distinct_organizations_stay_distinct_and_primary_leads() {
        let candidates = login_eligible_organization_memberships(vec![
            login_test_membership("org-b", "employee", false, "m-b"),
            login_test_membership("org-a", "admin", true, "m-a"),
        ]);
        let ids = candidates
            .iter()
            .map(|candidate| candidate.organization_id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(ids, vec!["org-a", "org-b"]);
    }

    /// The enterprise-login rule itself: zero enterprises refuse the login,
    /// exactly one signs in directly, more than one is the caller's choice.
    #[test]
    fn enterprise_login_decision_follows_the_zero_one_many_rule() {
        assert_eq!(
            decide_enterprise_login(&[]),
            EnterpriseLoginDecision::MembershipRequired
        );
        assert_eq!(
            decide_enterprise_login(&[login_test_membership("org-a", "employee", false, "m-1")]),
            EnterpriseLoginDecision::Organization("org-a".to_string())
        );
        assert_eq!(
            decide_enterprise_login(&[
                login_test_membership("org-a", "employee", false, "m-1"),
                login_test_membership("org-b", "employee", false, "m-2"),
            ]),
            EnterpriseLoginDecision::SelectionRequired
        );
    }

    /// A tenant-level access token carries organization scope `0`. The directory
    /// list must then stay unnarrowed: binding `"0"` as an organization filter
    /// would return nothing instead of the caller's accessible organizations.
    #[test]
    fn tenant_level_claim_is_not_an_organization_scope() {
        assert_eq!(directory_organization_scope(Some("0")), None);
    }

    #[test]
    fn organization_level_claim_binds_its_organization() {
        assert_eq!(
            directory_organization_scope(Some(" 200001 ")),
            Some("200001".to_string())
        );
    }

    #[test]
    fn missing_blank_or_zero_width_claim_is_not_an_organization_scope() {
        for claim in [None, Some(""), Some("   ")] {
            assert_eq!(directory_organization_scope(claim), None);
        }
    }

    /// Only a single allowed organization can stand in for an explicit choice.
    ///
    /// One candidate is the whole selection, so the server may complete it from
    /// the continuation; zero or several candidates still need the caller to
    /// name the organization, and no candidate may be fabricated.
    #[test]
    fn sole_allowed_organization_resolves_only_a_single_candidate() {
        assert_eq!(
            sole_allowed_organization_id(&["org_solo".to_string()]),
            Some("org_solo".to_string())
        );
        assert_eq!(sole_allowed_organization_id(&[]), None);
        assert_eq!(
            sole_allowed_organization_id(&["org_a".to_string(), "org_b".to_string()]),
            None
        );
    }

    #[test]
    fn enterprise_organization_name_is_trimmed_and_bounded() {
        assert_eq!(
            normalize_enterprise_organization_name("  Acme Works  "),
            Ok("Acme Works".to_string())
        );
        assert_eq!(
            normalize_enterprise_organization_name("Acme"),
            Ok("Acme".to_string())
        );
        for invalid in ["", " ", "A", "   A   ", "Ac\nme", "Ac\tme"] {
            assert!(
                normalize_enterprise_organization_name(invalid).is_err(),
                "{invalid:?} must be rejected"
            );
        }
        let oversized = "n".repeat(129);
        assert!(normalize_enterprise_organization_name(&oversized).is_err());
        let boundary = "n".repeat(128);
        assert!(normalize_enterprise_organization_name(&boundary).is_ok());
    }
}
