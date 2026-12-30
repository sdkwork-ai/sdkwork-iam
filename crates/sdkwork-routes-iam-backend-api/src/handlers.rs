use std::collections::HashMap;
use std::sync::Arc;

use crate::is_blank;
use axum::{
    extract::{Path, Query, Request, State},
    http::{Method, StatusCode},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use sdkwork_iam_bootstrap::DEFAULT_IAM_TENANT_ID;
use sdkwork_iam_database_host;
use sdkwork_iam_web_adapter::{
    account_binding_policy_to_json, disable_tenant_application,
    disable_tenant_application_by_deploy_application_id, enable_tenant_application,
    ensure_actor_tenant_scope, ensure_bootstrap_permission, iam_api_error, iam_api_success,
    installation_readiness_to_json, installation_reconcile_outcome_to_json,
    is_provision_attribute_error, issue_delegated_access_credential,
    issued_access_credential_to_json, load_account_binding_policy, load_installation_readiness,
    oauth_relying_party_summary, parse_access_credential_create_request,
    parse_account_binding_policy, parse_installation_reconcile_command,
    parse_tenant_application_provision_command, parse_tenant_application_update_command,
    provision_tenant_application, reconcile_installation, resolve_bootstrap_actor,
    resolve_tenant_application, save_account_binding_policy, tenant_application_to_json,
    update_tenant_application, AccountBindingPolicyDocument, InstallationReadinessError,
    InstallationReconcileError, IAM_ACCESS_CREDENTIALS_CREATE_PERMISSION,
    IAM_INSTALLATIONS_DISABLE_PERMISSION, IAM_INSTALLATIONS_ENABLE_PERMISSION,
    IAM_INSTALLATIONS_PROVISION_PERMISSION, IAM_INSTALLATIONS_RECONCILE_PERMISSION,
    IAM_INSTALLATIONS_UPDATE_PERMISSION,
};
use sdkwork_utils_rust::sdkwork_resource_json;
use sdkwork_web_core::{WebLoginScope, WebRequestContext};
use serde_json::{json, Value};
use sqlx::{types::Json as SqlJson, PgPool, Row};

use crate::backend_sql::{
    internal_handler_error, list_page_params_or_error, list_search_pattern, page_json_from_rows,
    LIST_TOTAL_COLUMN,
};
use crate::manifest::iam_backend_api_route_manifest;
use crate::web_bootstrap::wrap_router_with_web_framework;

#[derive(Clone)]
pub(crate) struct BackendIamState {
    pool: Option<Arc<PgPool>>,
}

use crate::management;
use crate::oauth_management;

const BACKEND_EPHEMERAL_SCOPE: &str = "iam-backend";
const BACKEND_RATE_LIMIT_DEFAULT_MAX_REQUESTS: u32 = 60;
const BACKEND_RATE_LIMIT_DEFAULT_WINDOW_SECONDS: u32 = 60;

/// Backend write rate limits are operator-tunable via
/// `SDKWORK_IAM_RATE_LIMIT_MAX_REQUESTS` / `SDKWORK_IAM_RATE_LIMIT_WINDOW_SECONDS`
/// (integration suites raise them so shared-database runs are not throttled
/// by neighboring tests); unset or invalid values fall back to the
/// conservative defaults.
fn backend_rate_limit_max_requests() -> u32 {
    std::env::var("SDKWORK_IAM_RATE_LIMIT_MAX_REQUESTS")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .filter(|value: &u32| *value > 0)
        .unwrap_or(BACKEND_RATE_LIMIT_DEFAULT_MAX_REQUESTS)
}

fn backend_rate_limit_window_seconds() -> u32 {
    std::env::var("SDKWORK_IAM_RATE_LIMIT_WINDOW_SECONDS")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .filter(|value: &u32| *value > 0)
        .unwrap_or(BACKEND_RATE_LIMIT_DEFAULT_WINDOW_SECONDS)
}

async fn backend_write_rate_limit_middleware(
    State(state): State<BackendIamState>,
    request: Request,
    next: Next,
) -> Response {
    if matches!(
        request.method(),
        &Method::POST | &Method::PUT | &Method::PATCH | &Method::DELETE
    ) {
        if let Some(pg) = state.pool.as_deref() {
            let bucket = backend_rate_limit_bucket(&request);
            if let Some(response) = enforce_backend_rate_limit(pg, &bucket).await {
                return response;
            }
        } else {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_database_unavailable",
                "backend IAM API requires a PostgreSQL database pool",
            );
        }
    }
    next.run(request).await
}

fn backend_rate_limit_bucket(request: &Request) -> String {
    let path = request.uri().path();
    if let Some(ctx) = request.extensions().get::<WebRequestContext>() {
        let tenant_id = ctx
            .principal()
            .map(|principal| principal.tenant_id())
            .unwrap_or("anonymous");
        let actor_id = ctx.user_id().unwrap_or("anonymous");
        return format!("backend:write:{tenant_id}:{actor_id}:{path}");
    }
    format!("backend:write:anonymous:{path}")
}

async fn enforce_backend_rate_limit(pg: &PgPool, bucket: &str) -> Option<Response> {
    match sdkwork_iam_web_adapter::check_rate_limit(
        pg,
        BACKEND_EPHEMERAL_SCOPE,
        bucket,
        backend_rate_limit_max_requests(),
        backend_rate_limit_window_seconds(),
    )
    .await
    {
        Ok(true) => None,
        Ok(false) => Some(appbase_error(
            StatusCode::TOO_MANY_REQUESTS,
            "iam_rate_limited",
            "too many requests — try again later",
        )),
        Err(error) => Some(appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_ephemeral_unavailable",
            &error,
        )),
    }
}

/// Builds a fail-closed local/private `sdkwork-iam-backend-api` router.
///
/// Backend API routes require an admin/operator IAM service implementation.
///
/// # Deprecated
///
/// This fail-closed constructor mounts the backend surface without a database
/// pool, so every mutating operation returns `503 iam_database_unavailable`.
/// Integration applications must use [`build_sdkwork_iam_backend_api_router_from_env`]
/// (or the assembly-level [`sdkwork_api_iam_assembly::bootstrap_iam_for_application`])
/// so the backend API resolves the IAM database pool and can serve authenticated
/// traffic from the first request.
#[deprecated(
    since = "0.1.0",
    note = "use build_sdkwork_iam_backend_api_router_from_env or bootstrap_iam_for_application; the fail-closed variant returns 503 on every mutating operation"
)]
pub fn build_sdkwork_iam_backend_api_router() -> Router {
    wrap_router_with_web_framework(Router::new().with_state(BackendIamState { pool: None }))
}

pub(crate) fn build_sdkwork_iam_backend_api_business_router_with_pool(
    pool: sdkwork_database_sqlx::DatabasePool,
) -> Result<Router, String> {
    let pool = pool
        .as_postgres()
        .cloned()
        .map(Arc::new)
        .ok_or_else(|| "IAM backend API requires a PostgreSQL database pool".to_owned())?;
    Ok(build_sdkwork_iam_backend_api_business_router_with_state(
        BackendIamState { pool: Some(pool) },
    ))
}

/// Builds the backend IAM router with an IAM database pool from environment when configured.
pub async fn build_sdkwork_iam_backend_api_router_from_env() -> Router {
    let pool = match sdkwork_iam_database_host::bootstrap_iam_database_from_env().await {
        Ok(host) => host.postgres_pool().ok().map(|pool| Arc::new(pool.clone())),
        Err(error) => {
            tracing::warn!(error = %error, "IAM database bootstrap unavailable for backend API");
            None
        }
    };

    let state = BackendIamState { pool };
    let router = build_sdkwork_iam_backend_api_business_router_with_state(state);

    sdkwork_iam_web_adapter::wrap_router_with_iam_backend_web_framework_from_env(
        router,
        iam_backend_api_route_manifest(),
    )
    .await
}

fn build_sdkwork_iam_backend_api_business_router_with_state(state: BackendIamState) -> Router {
    let router = Router::new()
        .route(
            "/backend/v3/api/iam/account_binding_policy",
            get(retrieve_account_binding_policy).patch(update_account_binding_policy),
        )
        .route(
            "/backend/v3/api/iam/access_credentials",
            post(create_access_credential),
        )
        // Canonical installation surface. The legacy `installations` routes
        // above stay bound to the same handlers for the transport migration
        // window; remove them when the window closes
        // (`IAM_APPLICATION_BOOTSTRAP_SPEC.md` §2).
        .route(
            "/backend/v3/api/iam/installations",
            post(provision_tenant_application_handler),
        )
        .route(
            "/backend/v3/api/iam/installations/{installationId}",
            get(retrieve_tenant_application_handler).patch(update_tenant_application_handler),
        )
        .route(
            "/backend/v3/api/iam/installations/{installationId}/enable",
            post(enable_tenant_application_handler),
        )
        .route(
            "/backend/v3/api/iam/installations/{installationId}/readiness",
            get(retrieve_installation_readiness_handler),
        )
        .route(
            "/backend/v3/api/iam/installations/{installationId}/reconcile",
            post(reconcile_installation_handler),
        )
        .route(
            "/backend/v3/api/iam/installations/by_deploy_application/{deployApplicationId}/disable",
            post(disable_tenant_application_by_deploy_application_handler),
        )
        .route(
            "/backend/v3/api/iam/tenants/{tenantId}/installations",
            get(list_installations_handler),
        )
        .route(
            "/backend/v3/api/iam/tenants/{tenantId}/installations/summary",
            get(retrieve_tenant_application_summary_handler),
        )
        .route(
            "/backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}",
            axum::routing::patch(update_tenant_application_management_handler),
        )
        .route(
            "/backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/enable",
            post(enable_tenant_application_management_handler),
        )
        .route(
            "/backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/disable",
            post(disable_tenant_application_management_handler),
        );

    // Enterprise certification review queue: the operator half of the
    // applicant flow the app-api surface exposes.
    crate::application_sso_login_policy::apply_application_sso_login_policy_routes(
    crate::application_login_policy::apply_application_login_policy_routes(
        crate::enterprise_certification_review::apply_enterprise_certification_review_routes(
        crate::application_enterprise_order::apply_application_enterprise_order_routes(
            crate::installation_lifecycle::apply_installation_lifecycle_routes(
                crate::invite_admin::apply_invite_admin_routes(oauth_management::apply_oauth_routes(
                    crate::template_catalog::apply_template_catalog_routes(
                        management::apply_management_routes(
                            crate::provider_accounts::apply_provider_account_routes(
                                crate::service_account_credentials::apply_service_account_credential_routes(
                                    router,
                                ),
                            ),
                        ),
                    ),
                )),
            ),
        ),
        ),
    ))
    .with_state(state.clone())
    .layer(middleware::from_fn_with_state(
        state,
        backend_write_rate_limit_middleware,
    ))
}

pub(crate) fn postgres_pool_or_error(state: &BackendIamState) -> Result<&PgPool, Response> {
    state.pool.as_deref().ok_or_else(|| {
        appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_database_unavailable",
            "backend IAM API requires a PostgreSQL database pool",
        )
    })
}

fn principal_from_context(
    ctx: &WebRequestContext,
) -> Result<&sdkwork_web_core::WebRequestPrincipal, Response> {
    ctx.principal.as_ref().ok_or_else(|| {
        appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_principal_required",
            "authenticated admin principal is required",
        )
    })
}

pub(crate) fn tenant_id_from_context(ctx: &WebRequestContext) -> Result<String, Response> {
    Ok(principal_from_context(ctx)?.tenant_id().to_owned())
}

/// Enforces tenant data isolation for path-scoped tenant operations.
///
/// Only platform operators may cross tenants: a default-tenant session
/// reaches another tenant only when its permission scope carries a
/// platform grant (`*` from platform_super_admin, or the `iam.*` platform
/// system-admin patterns). Ordinary default-tenant members stay in their
/// own tenant like everyone else.
pub(crate) fn ensure_target_tenant_access(
    ctx: &WebRequestContext,
    target_tenant_id: &str,
) -> Result<(), Response> {
    let session_tenant_id = tenant_id_from_context(ctx)?;
    if session_tenant_id.trim() == target_tenant_id.trim() {
        return Ok(());
    }
    if session_tenant_id.trim() == DEFAULT_IAM_TENANT_ID && has_platform_tenant_bypass(ctx) {
        return Ok(());
    }
    Err(appbase_error(
        StatusCode::FORBIDDEN,
        "iam_tenant_access_denied",
        "tenant access denied",
    ))
}

fn has_platform_tenant_bypass(ctx: &WebRequestContext) -> bool {
    let Ok(principal) = principal_from_context(ctx) else {
        return false;
    };
    principal.scopes.permission_scope.iter().any(|pattern| {
        matches!(
            pattern.as_str(),
            "*" | "iam.*" | "iam.tenants.read" | "iam.tenants.*"
        )
    })
}

/// Enforces organization isolation for organization-scoped directory
/// operations: an ORGANIZATION-session may only act on its own
/// organization. A TENANT (personal) session is bound by its per-route
/// permissions instead; organization-scope bindings never reach it.
pub(crate) fn ensure_session_organization_matches(
    ctx: &WebRequestContext,
    target_organization_id: &str,
) -> Result<(), Response> {
    let session_organization_id = organization_id_from_context(ctx)
        .filter(|value| !value.trim().is_empty() && value.trim() != "0");
    if let Some(session_organization_id) = session_organization_id {
        if session_organization_id.trim() != target_organization_id.trim() {
            return Err(appbase_error(
                StatusCode::FORBIDDEN,
                "iam_organization_access_denied",
                "session organization does not match the target organization",
            ));
        }
    }
    Ok(())
}

/// Global permission catalog mutations are restricted to the platform tenant.
pub(crate) fn ensure_platform_catalog_access(ctx: &WebRequestContext) -> Result<(), Response> {
    let session_tenant_id = tenant_id_from_context(ctx)?;
    if session_tenant_id.trim() == DEFAULT_IAM_TENANT_ID {
        return Ok(());
    }
    Err(appbase_error(
        StatusCode::FORBIDDEN,
        "iam_permission_catalog_forbidden",
        "permission catalog mutations require platform tenant access",
    ))
}

pub(crate) fn organization_id_from_context(ctx: &WebRequestContext) -> Option<String> {
    ctx.organization_id()
        .map(str::trim)
        .filter(|value| !is_blank(Some(value)))
        .map(str::to_owned)
}

/// Resolves the verified login scope into the organization scope bound by
/// organization-scoped SQL. A `TENANT` login binds the sentinel `"0"`; an
/// `ORGANIZATION` login must carry a non-zero organization id. A missing or
/// contradictory scope fails closed instead of being widened or treated as
/// tenant-global.
pub(crate) fn resolved_organization_scope_from_context(
    ctx: &WebRequestContext,
) -> Result<String, Response> {
    let Some(principal) = ctx.principal.as_ref() else {
        return Err(appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_principal_required",
            "authenticated admin principal is required",
        ));
    };
    let scope = principal.organization_scope();
    let tenant_level = sdkwork_iam_context_service::is_platform_organization_id(&scope);
    match principal.login_scope() {
        WebLoginScope::Tenant if tenant_level => Ok(scope),
        WebLoginScope::Organization if !tenant_level => Ok(scope),
        _ => Err(appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_login_scope_invalid",
            "verified login scope does not match the resolved organization scope",
        )),
    }
}

pub(crate) fn actor_user_id_from_context(ctx: &WebRequestContext) -> Option<String> {
    ctx.user_id().map(str::to_owned)
}

pub(crate) fn assigner_permission_scope(ctx: &WebRequestContext) -> Result<Vec<String>, Response> {
    Ok(principal_from_context(ctx)?.scopes.permission_scope.clone())
}

async fn create_access_credential(
    State(state): State<BackendIamState>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) =
        enforce_backend_rate_limit(pg, "backend:access_credentials:create").await
    {
        return response;
    }

    let request = match parse_access_credential_create_request(&body) {
        Ok(request) => request,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_access_credential_create_invalid",
                &message,
            );
        }
    };

    let actor = match resolve_bootstrap_actor(pg, &body).await {
        Ok(actor) => actor,
        Err(message) if message.contains("invalid") || message.contains("required") => {
            return appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_super_admin_auth_failed",
                &message,
            );
        }
        Err(message)
            if message.contains("not a bootstrap operator")
                || message.contains("not a super admin") =>
        {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_access_credentials_create_forbidden",
                &message,
            );
        }
        Err(message) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_super_admin_auth_unavailable",
                &message,
            );
        }
    };

    if let Err(message) =
        ensure_bootstrap_permission(pg, &actor, IAM_ACCESS_CREDENTIALS_CREATE_PERMISSION).await
    {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_access_credentials_create_forbidden",
            &message,
        );
    }
    if let Err(message) = ensure_actor_tenant_scope(&actor, &request.tenant_id) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_access_credentials_create_forbidden",
            &message,
        );
    }

    match issue_delegated_access_credential(pg, &actor, &request).await {
        Ok(issued) => appbase_ok(issued_access_credential_to_json(&issued)),
        Err(message) if message.contains("was not found") => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_access_credential_create_target_not_found",
            &message,
        ),
        Err(message) if message.contains("must be enabled") => appbase_error(
            StatusCode::CONFLICT,
            "iam_access_credential_create_not_enabled",
            &message,
        ),
        Err(message) => {
            tracing::warn!(error = %message, "delegated access credential issuance failed");
            appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_access_credential_create_failed",
                &message,
            )
        }
    }
}

async fn provision_tenant_application_handler(
    State(state): State<BackendIamState>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_backend_rate_limit(pg, "backend:installations:provision").await
    {
        return response;
    }

    let command = match parse_tenant_application_provision_command(&body) {
        Ok(command) => command,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_provision_invalid",
                &message,
            );
        }
    };

    let actor = match resolve_bootstrap_actor(pg, &body).await {
        Ok(actor) => actor,
        Err(message) if message.contains("invalid") || message.contains("required") => {
            return appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_super_admin_auth_failed",
                &message,
            );
        }
        Err(message)
            if message.contains("not a bootstrap operator")
                || message.contains("not a super admin") =>
        {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_installation_provision_forbidden",
                &message,
            );
        }
        Err(message) => {
            tracing::error!(
                error = %message,
                wire_code = "iam_super_admin_auth_unavailable",
                "bootstrap actor resolution failed while provisioning an installation"
            );
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_super_admin_auth_unavailable",
                &message,
            );
        }
    };

    if let Err(message) =
        ensure_bootstrap_permission(pg, &actor, IAM_INSTALLATIONS_PROVISION_PERMISSION).await
    {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_provision_forbidden",
            &message,
        );
    }
    if let Err(message) = ensure_actor_tenant_scope(&actor, &command.tenant_id) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_provision_forbidden",
            &message,
        );
    }

    match provision_tenant_application(pg, &command).await {
        Ok(application) => appbase_created(sdkwork_resource_json(tenant_application_to_json(
            &application,
        ))),
        Err(message) if is_provision_conflict_error(&message) => {
            tracing::warn!(
                error = %message,
                wire_code = "iam_installation_provision_conflict",
                tenant_id = %command.tenant_id,
                "tenant application provisioning conflicted with an existing immutable binding"
            );
            appbase_error(
                StatusCode::CONFLICT,
                "iam_installation_provision_conflict",
                PROVISION_CONFLICT_DETAIL,
            )
        }
        Err(message)
            if is_provision_attribute_error(&message)
                || is_provision_validation_error(&message) =>
        {
            tracing::warn!(
                error = %message,
                wire_code = "iam_installation_provision_invalid",
                tenant_id = %command.tenant_id,
                "tenant application provisioning rejected invalid attributes"
            );
            appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_provision_invalid",
                &message,
            )
        }
        Err(message) => {
            tracing::error!(
                error = %message,
                wire_code = "iam_installation_provision_failed",
                tenant_id = %command.tenant_id,
                "tenant application provisioning failed"
            );
            appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_installation_provision_failed",
                PROVISION_FAILED_DETAIL,
            )
        }
    }
}

/// Safe client-facing detail for provisioning conflicts. The raw database
/// constraint text is logged with the trace only; returning it would expose
/// internal SQL identifiers (API_SPEC §15.1).
const PROVISION_CONFLICT_DETAIL: &str =
    "installation conflicts with an existing deploy application binding or primaryDomain";

/// Safe client-facing detail for unexpected provisioning failures.
const PROVISION_FAILED_DETAIL: &str = "installation provisioning is temporarily unavailable";

/// Classifies provisioning failures that contradict an already-persisted
/// installation identity or binding. These are caller-resolvable conflicts, not
/// service outages.
fn is_provision_conflict_error(message: &str) -> bool {
    message.contains("already bound to deploy application")
        || message.contains("must not overwrite the existing deploy application link")
        || message.contains("is immutable")
        || message.contains("is released to organization")
        || message.contains("already registered by another tenant application")
        || message.contains("duplicate key value violates unique constraint")
}

/// Classifies provisioning failures caused by invalid request attributes so they
/// return a stable 4xx instead of a misleading 503.
fn is_provision_validation_error(message: &str) -> bool {
    message.contains("invalid tenant application appId")
        || message.contains("accessPermissionGroups")
        || message.contains("permission group")
        || message.contains("runtimeConfig")
        || message.contains("relyingParty")
        || message.contains("redirectUri")
        || message.contains("OAuth")
}

async fn update_tenant_application_handler(
    State(state): State<BackendIamState>,
    Path(tenant_application_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_backend_rate_limit(pg, "backend:installations:update").await {
        return response;
    }

    let tenant_id = match read_required_string(&body, &["tenantId", "tenant_id"]) {
        Ok(tenant_id) => tenant_id,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_update_invalid",
                &message,
            );
        }
    };

    let command = match parse_tenant_application_update_command(&body) {
        Ok(command) => command,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_update_invalid",
                &message,
            );
        }
    };

    let actor = match resolve_bootstrap_actor(pg, &body).await {
        Ok(actor) => actor,
        Err(message) if message.contains("invalid") || message.contains("required") => {
            return appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_super_admin_auth_failed",
                &message,
            );
        }
        Err(message)
            if message.contains("not a bootstrap operator")
                || message.contains("not a super admin") =>
        {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_installation_update_forbidden",
                &message,
            );
        }
        Err(message) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_super_admin_auth_unavailable",
                &message,
            );
        }
    };

    if let Err(message) =
        ensure_bootstrap_permission(pg, &actor, IAM_INSTALLATIONS_UPDATE_PERMISSION).await
    {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_update_forbidden",
            &message,
        );
    }
    if let Err(message) = ensure_actor_tenant_scope(&actor, &tenant_id) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_update_forbidden",
            &message,
        );
    }

    match update_tenant_application(pg, &tenant_id, &tenant_application_id, &command).await {
        Ok(application) => appbase_ok(sdkwork_resource_json(tenant_application_to_json(
            &application,
        ))),
        Err(message) if message.contains("not found") => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_installation_not_found",
            &message,
        ),
        // A bind that loses the one-to-one relation is the caller's conflict to
        // resolve (the requested deploy application serves another installation,
        // or this one was linked meanwhile), not an outage.
        Err(message)
            if message.contains("is already bound to deploy application")
                || message.contains("was linked to another deploy application concurrently") =>
        {
            appbase_error(
                StatusCode::CONFLICT,
                "iam_installation_update_conflict",
                &message,
            )
        }
        Err(message) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_installation_update_failed",
            &message,
        ),
    }
}

/// Reads one installation's readiness document.
///
/// This is the "check every detail" entry point: a caller reads it before a
/// login or a credential issue and learns which defect — an unbound deploy
/// anchor, a disabled lifecycle, a missing relying party, an empty access scope
/// — makes the flow fail, together with the operation that repairs it.
async fn retrieve_installation_readiness_handler(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(installation_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_backend_rate_limit(pg, "backend:installations:readiness").await
    {
        return response;
    }

    let Ok(context_tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let tenant_id = query
        .get("tenantId")
        .or_else(|| query.get("tenant_id"))
        .cloned()
        .filter(|value| !is_blank(Some(value.as_str())))
        .unwrap_or(context_tenant_id);
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }

    match load_installation_readiness(pg, &tenant_id, &installation_id).await {
        Ok(readiness) => appbase_ok(sdkwork_resource_json(installation_readiness_to_json(
            &readiness,
        ))),
        Err(InstallationReadinessError::NotFound(message)) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_installation_not_found",
            &message,
        ),
        Err(InstallationReadinessError::Internal(message)) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_installation_readiness_failed",
            &message,
        ),
    }
}

/// Repairs one installation in place: binds a missing deploy anchor, applies an
/// explicit runtime config, and re-enables the lifecycle.
///
/// The whitelist is the point of this route: it never re-points an existing
/// anchor, never deletes a field, and never touches release scope, ownership, or
/// tenant. `dryRun` reports the same plan without writing, so a caller can show
/// the intended repair before a human approves it.
async fn reconcile_installation_handler(
    State(state): State<BackendIamState>,
    Path(installation_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_backend_rate_limit(pg, "backend:installations:reconcile").await
    {
        return response;
    }

    let tenant_id = match read_required_string(&body, &["tenantId", "tenant_id"]) {
        Ok(tenant_id) => tenant_id,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_reconcile_invalid",
                &message,
            );
        }
    };
    let command = match parse_installation_reconcile_command(&body) {
        Ok(command) => command,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_reconcile_invalid",
                &message,
            );
        }
    };
    if command.is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_installation_reconcile_invalid",
            "no repair requested: supply deployApplicationId, runtimeConfig, and/or enable",
        );
    }

    let actor = match resolve_bootstrap_actor(pg, &body).await {
        Ok(actor) => actor,
        Err(message) if message.contains("invalid") || message.contains("required") => {
            return appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_super_admin_auth_failed",
                &message,
            );
        }
        Err(message)
            if message.contains("not a bootstrap operator")
                || message.contains("not a super admin") =>
        {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_installation_reconcile_forbidden",
                &message,
            );
        }
        Err(message) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_super_admin_auth_unavailable",
                &message,
            );
        }
    };

    if let Err(message) =
        ensure_bootstrap_permission(pg, &actor, IAM_INSTALLATIONS_RECONCILE_PERMISSION).await
    {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_reconcile_forbidden",
            &message,
        );
    }
    if let Err(message) = ensure_actor_tenant_scope(&actor, &tenant_id) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_reconcile_forbidden",
            &message,
        );
    }

    match reconcile_installation(pg, &tenant_id, &installation_id, &command).await {
        Ok(outcome) => {
            // A dry run reads; only a write leaves a trail. The audit names the
            // anchor transition so an identity change is auditable even when the
            // caller only reports the outcome to a user.
            if !outcome.dry_run && outcome.changed {
                let environment = format!("{:?}", actor.environment).to_ascii_lowercase();
                if let Err(error) = sdkwork_iam_web_adapter::record_audit_event_tx(
                    pg,
                    &tenant_id,
                    None,
                    Some(actor.user_id.as_str()),
                    "iam.installation.reconciled",
                    "installations",
                    Some(outcome.installation_id.as_str()),
                    None,
                    environment.as_str(),
                    json!({
                        "permission": IAM_INSTALLATIONS_RECONCILE_PERMISSION,
                        "idempotencyKey": outcome.idempotency_key,
                        "deployApplicationIdBefore": outcome.readiness_before.deploy_application_id,
                        "deployApplicationIdAfter": outcome.readiness_after.deploy_application_id,
                        "readyAfter": outcome.readiness_after.ready,
                        "steps": outcome
                            .steps
                            .iter()
                            .map(|step| json!({
                                "field": step.field,
                                "status": step.status.as_str(),
                            }))
                            .collect::<Vec<_>>(),
                    }),
                )
                .await
                {
                    // The repair already committed; a failed audit write must be
                    // visible but must not turn a completed repair into an error
                    // the caller retries against an already-repaired installation.
                    tracing::error!(
                        tenant_id = %tenant_id,
                        installation_id = %outcome.installation_id,
                        %error,
                        "IAM installation reconcile audit write failed"
                    );
                }
            }
            appbase_ok(sdkwork_resource_json(
                installation_reconcile_outcome_to_json(&outcome),
            ))
        }
        Err(InstallationReconcileError::NotFound(message)) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_installation_not_found",
            &message,
        ),
        Err(InstallationReconcileError::Conflict(message)) => appbase_error(
            StatusCode::CONFLICT,
            "iam_installation_reconcile_conflict",
            &message,
        ),
        Err(InstallationReconcileError::Invalid(message)) => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_installation_reconcile_invalid",
            &message,
        ),
        Err(InstallationReconcileError::Internal(message)) => {
            // The problem document masks 5xx detail for the client, so the cause
            // must be logged here or it is lost.
            tracing::error!(
                tenant_id = %tenant_id,
                installation_id = %installation_id,
                error = %message,
                "IAM installation reconcile failed"
            );
            appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_installation_reconcile_failed",
                &message,
            )
        }
    }
}

async fn retrieve_tenant_application_handler(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(tenant_application_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_backend_rate_limit(pg, "backend:installations:retrieve").await {
        return response;
    }

    let Ok(context_tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let tenant_id = query
        .get("tenantId")
        .or_else(|| query.get("tenant_id"))
        .cloned()
        .filter(|value| !is_blank(Some(value.as_str())))
        .unwrap_or(context_tenant_id.clone());
    if tenant_id != context_tenant_id {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_retrieve_forbidden",
            "tenant application retrieve is limited to the authenticated tenant scope",
        );
    }

    match resolve_tenant_application(pg, &tenant_id, Some(&tenant_application_id), None, None).await
    {
        Ok(Some(application)) => appbase_ok(sdkwork_resource_json(tenant_application_to_json(
            &application,
        ))),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_installation_not_found",
            "tenant application was not found",
        ),
        Err(message) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_installation_retrieve_failed",
            &message,
        ),
    }
}

async fn list_installations_handler(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(tenant_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    let status = normalized_query_filter(&query, "status");
    let environment = normalized_query_filter(&query, "environment");
    let application_type = normalized_query_filter(&query, "application_type");
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, app_id, tenant_id, organization_id, \
                instance_key, display_name, environment, status, primary_domain, \
                access_permissions_json, created_at::text, updated_at::text, \
                application_type, runtime_config_json, COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_application_installation \
         WHERE tenant_id = $1 \
           AND ($4::text IS NULL OR LOWER(display_name) LIKE $4 OR LOWER(app_id) LIKE $4 \
                OR LOWER(instance_key) LIKE $4 OR LOWER(COALESCE(primary_domain, '')) LIKE $4) \
           AND ($5::text IS NULL OR status = $5) \
           AND ($6::text IS NULL OR environment = $6) \
           AND ($7::text IS NULL OR application_type = $7) \
         ORDER BY updated_at DESC, id \
         LIMIT $2 OFFSET $3"
    )))
    .bind(&tenant_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .bind(&status)
    .bind(&environment)
    .bind(&application_type)
    .fetch_all(pg)
    .await;

    match rows {
        Ok(rows) => appbase_ok(page_json_from_rows(
            rows,
            &params,
            tenant_application_list_row_to_json,
        )),
        Err(error) => internal_handler_error("iam_installations_list_failed", error),
    }
}

async fn retrieve_tenant_application_summary_handler(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(tenant_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }

    let row = sqlx::query(
        "SELECT COUNT(*)::BIGINT, \
                COUNT(*) FILTER (WHERE status = 'enabled')::BIGINT, \
                COUNT(*) FILTER (WHERE status = 'disabled')::BIGINT, \
                COUNT(*) FILTER (WHERE status NOT IN ('enabled', 'disabled'))::BIGINT \
         FROM iam_application_installation WHERE tenant_id = $1",
    )
    .bind(&tenant_id)
    .fetch_one(pg)
    .await;

    match row {
        Ok(row) => appbase_ok(sdkwork_resource_json(json!({
            "disabled": row.get::<i64, _>(2),
            "enabled": row.get::<i64, _>(1),
            "pending": row.get::<i64, _>(3),
            "tenantId": tenant_id,
            "total": row.get::<i64, _>(0),
        }))),
        Err(error) => internal_handler_error("iam_installations_summary_failed", error),
    }
}

async fn provision_tenant_application_management_handler(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(tenant_id): Path<String>,
    Json(mut body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    let Some(object) = body.as_object_mut() else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_installation_management_provision_invalid",
            "request body must be an object",
        );
    };
    object.insert("tenantId".to_string(), Value::String(tenant_id.clone()));

    let command = match parse_tenant_application_provision_command(&body) {
        Ok(command) => command,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_management_provision_invalid",
                &message,
            );
        }
    };

    match provision_tenant_application(pg, &command).await {
        Ok(application) => appbase_created(sdkwork_resource_json(tenant_application_to_json(
            &application,
        ))),
        Err(message) if is_provision_attribute_error(&message) => appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_installation_management_provision_invalid",
            &message,
        ),
        Err(message) if message.contains("duplicate") || message.contains("unique") => {
            tracing::warn!(
                error = %message,
                wire_code = "iam_installation_conflict",
                tenant_id = %tenant_id,
                "tenant application management provisioning conflicted with an existing binding"
            );
            appbase_error(
                StatusCode::CONFLICT,
                "iam_installation_conflict",
                PROVISION_CONFLICT_DETAIL,
            )
        }
        Err(message) => {
            tracing::error!(
                error = %message,
                wire_code = "iam_installation_management_provision_failed",
                tenant_id = %tenant_id,
                "tenant application management provisioning failed"
            );
            appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_installation_management_provision_failed",
                PROVISION_FAILED_DETAIL,
            )
        }
    }
}

async fn update_tenant_application_management_handler(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((tenant_id, tenant_application_id)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    let command = match parse_tenant_application_update_command(&body) {
        Ok(command) => command,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_management_update_invalid",
                &message,
            );
        }
    };

    match update_tenant_application(pg, &tenant_id, &tenant_application_id, &command).await {
        Ok(application) => appbase_ok(sdkwork_resource_json(tenant_application_to_json(
            &application,
        ))),
        Err(message) if message.contains("not found") => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_installation_not_found",
            &message,
        ),
        // Same conflict boundary as `installations.update`: the one-to-one deploy
        // relation is the caller's to resolve.
        Err(message)
            if message.contains("is already bound to deploy application")
                || message.contains("was linked to another deploy application concurrently") =>
        {
            appbase_error(
                StatusCode::CONFLICT,
                "iam_installation_management_update_conflict",
                &message,
            )
        }
        Err(message) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_installation_management_update_failed",
            &message,
        ),
    }
}

async fn enable_tenant_application_management_handler(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((tenant_id, tenant_application_id)): Path<(String, String)>,
    Json(_body): Json<Value>,
) -> Response {
    transition_tenant_application_status(&state, &ctx, &tenant_id, &tenant_application_id, true)
        .await
}

async fn disable_tenant_application_management_handler(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((tenant_id, tenant_application_id)): Path<(String, String)>,
    Json(_body): Json<Value>,
) -> Response {
    transition_tenant_application_status(&state, &ctx, &tenant_id, &tenant_application_id, false)
        .await
}

/// Machine-facing disable addressed by the deploy anchor.
///
/// The deploy plane stores `deploy_app.id` and never the IAM installation id, so
/// a split deployment cannot call the id-addressed management route. This route
/// is the anchor-addressed counterpart the deploy HTTP lifecycle adapter uses; it
/// authenticates like the provisioning route (`authToken` in the body, bootstrap
/// super-admin permission) instead of borrowing a dual-token session, because the
/// caller is a background machine command with no end-user request.
async fn disable_tenant_application_by_deploy_application_handler(
    State(state): State<BackendIamState>,
    Path(deploy_application_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) =
        enforce_backend_rate_limit(pg, "backend:installations:disable_by_deploy").await
    {
        return response;
    }
    let tenant_id = match body
        .get("tenantId")
        .or_else(|| body.get("tenant_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => value.to_owned(),
        None => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_disable_invalid",
                "tenantId is required",
            );
        }
    };
    let actor = match resolve_bootstrap_actor(pg, &body).await {
        Ok(actor) => actor,
        Err(message) if message.contains("invalid") || message.contains("required") => {
            return appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_super_admin_auth_failed",
                &message,
            );
        }
        Err(message)
            if message.contains("not a bootstrap operator")
                || message.contains("not a super admin") =>
        {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_installation_disable_forbidden",
                &message,
            );
        }
        Err(message) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_super_admin_auth_unavailable",
                &message,
            );
        }
    };
    if let Err(message) =
        ensure_bootstrap_permission(pg, &actor, IAM_INSTALLATIONS_DISABLE_PERMISSION).await
    {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_disable_forbidden",
            &message,
        );
    }

    match disable_tenant_application_by_deploy_application_id(
        pg,
        &tenant_id,
        &deploy_application_id,
    )
    .await
    {
        Ok(application) => {
            // Machine calls still need a trail: the deploy uninstall records its
            // own audit on the deployment side, and IAM records the identity-side
            // step here so the two histories can be correlated by the
            // installation id.
            // The IAM `Environment` enum has no display impl and the backend crate
            // does not depend on the context-service crate directly; the Debug
            // spelling is stable (`Dev`/`Test`/`Prod`) and the audit column stores
            // the lowercase form.
            let environment = format!("{:?}", actor.environment).to_ascii_lowercase();
            if let Err(error) = sdkwork_iam_web_adapter::record_audit_event_tx(
                pg,
                &tenant_id,
                None,
                Some(actor.user_id.as_str()),
                "iam.tenantApplications.disableByDeployApplication",
                "tenantApplications",
                Some(application.id.as_str()),
                None,
                environment.as_str(),
                serde_json::json!({
                    "deployApplicationId": deploy_application_id,
                    "installationId": application.id,
                    "permission": IAM_INSTALLATIONS_DISABLE_PERMISSION,
                }),
            )
            .await
            {
                // The disable already committed; a failed audit write must be
                // visible but must not turn a successful stop into an error the
                // caller retries against an already-disabled installation.
                tracing::error!(
                    tenant_id = %tenant_id,
                    deploy_application_id = %deploy_application_id,
                    %error,
                    "IAM installation disable audit write failed"
                );
            }
            appbase_ok(tenant_application_to_json(&application))
        }
        Err(message) if message.contains("not found") => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_installation_not_found",
            &message,
        ),
        Err(message) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_installation_disable_failed",
            &message,
        ),
    }
}

async fn transition_tenant_application_status(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    tenant_id: &str,
    tenant_application_id: &str,
    enabled: bool,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(ctx, tenant_id) {
        return response;
    }
    let result = if enabled {
        enable_tenant_application(pg, tenant_id, tenant_application_id).await
    } else {
        disable_tenant_application(pg, tenant_id, tenant_application_id).await
    };

    match result {
        Ok(application) => appbase_ok(tenant_application_to_json(&application)),
        Err(message) if message.contains("not found") => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_installation_not_found",
            &message,
        ),
        Err(message) if message.contains("must be configured") => appbase_error(
            StatusCode::CONFLICT,
            "iam_installation_not_configured",
            &message,
        ),
        Err(message) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            if enabled {
                "iam_installation_management_enable_failed"
            } else {
                "iam_installation_management_disable_failed"
            },
            &message,
        ),
    }
}

fn normalized_query_filter(query: &HashMap<String, String>, key: &str) -> Option<String> {
    query
        .get(key)
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty() && value != "all")
}

fn tenant_application_list_row_to_json(row: &sqlx::postgres::PgRow) -> Value {
    let access_permissions = row
        .try_get::<SqlJson<Vec<String>>, _>(9)
        .map(|value| value.0)
        .unwrap_or_default();
    let runtime_config = row
        .try_get::<SqlJson<Value>, _>(13)
        .map(|value| value.0)
        .unwrap_or_else(|_| json!({}));
    json!({
        "accessPermissions": access_permissions,
        "appId": row.get::<String, _>(1),
        "applicationType": row.get::<String, _>(12),
        "createdAt": row.get::<String, _>(10),
        "displayName": row.get::<String, _>(5),
        "environment": row.get::<String, _>(6),
        "instanceKey": row.get::<String, _>(4),
        "oauthRelyingParty": oauth_relying_party_summary(&runtime_config),
        "organizationId": row.get::<String, _>(3),
        "primaryDomain": row.get::<Option<String>, _>(8),
        "status": row.get::<String, _>(7),
        "installationId": row.get::<String, _>(0),
        "tenantId": row.get::<String, _>(2),
        "updatedAt": row.get::<String, _>(11),
    })
}

async fn enable_tenant_application_handler(
    State(state): State<BackendIamState>,
    Path(tenant_application_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Some(response) = enforce_backend_rate_limit(pg, "backend:installations:enable").await {
        return response;
    }

    let tenant_id = match read_required_string(&body, &["tenantId", "tenant_id"]) {
        Ok(tenant_id) => tenant_id,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_installation_enable_invalid",
                &message,
            );
        }
    };

    let actor = match resolve_bootstrap_actor(pg, &body).await {
        Ok(actor) => actor,
        Err(message) if message.contains("invalid") || message.contains("required") => {
            return appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_super_admin_auth_failed",
                &message,
            );
        }
        Err(message)
            if message.contains("not a bootstrap operator")
                || message.contains("not a super admin") =>
        {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_installation_enable_forbidden",
                &message,
            );
        }
        Err(message) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_super_admin_auth_unavailable",
                &message,
            );
        }
    };

    if let Err(message) =
        ensure_bootstrap_permission(pg, &actor, IAM_INSTALLATIONS_ENABLE_PERMISSION).await
    {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_enable_forbidden",
            &message,
        );
    }
    if let Err(message) = ensure_actor_tenant_scope(&actor, &tenant_id) {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_installation_enable_forbidden",
            &message,
        );
    }

    match enable_tenant_application(pg, &tenant_id, &tenant_application_id).await {
        Ok(application) => appbase_ok(tenant_application_to_json(&application)),
        Err(message) if message.contains("not found") => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_installation_not_found",
            &message,
        ),
        Err(message) if message.contains("must be configured") => appbase_error(
            StatusCode::CONFLICT,
            "iam_installation_enable_incomplete",
            &message,
        ),
        Err(message) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_installation_enable_failed",
            &message,
        ),
    }
}

async fn retrieve_account_binding_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };

    match load_account_binding_policy(pg, &tenant_id).await {
        Ok(policy) => appbase_ok(account_binding_policy_to_json(&policy)),
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_account_binding_policy_load_failed",
            &error,
        ),
    }
}

async fn update_account_binding_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };

    let current = match load_account_binding_policy(pg, &tenant_id).await {
        Ok(policy) => policy,
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_account_binding_policy_load_failed",
                &error,
            );
        }
    };
    let merged = match merge_account_binding_policy_patch(current, &body) {
        Ok(merged) => merged,
        Err(error) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_account_binding_policy_invalid",
                &error,
            );
        }
    };

    match save_account_binding_policy(pg, &tenant_id, &merged).await {
        Ok(()) => appbase_ok(account_binding_policy_to_json(&merged)),
        Err(error) => appbase_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "iam_account_binding_policy_save_failed",
            &error,
        ),
    }
}

fn merge_account_binding_policy_patch(
    mut current: AccountBindingPolicyDocument,
    body: &Value,
) -> Result<AccountBindingPolicyDocument, String> {
    if let Some(contact_binding) = body
        .get("contactBinding")
        .or_else(|| body.get("contact_binding"))
    {
        current.contact_binding = parse_account_binding_policy(&json!({
            "contactBinding": contact_binding,
        }))
        .contact_binding;
    }

    if let Some(oauth_login) = body.get("oauthLogin").or_else(|| body.get("oauth_login")) {
        current.oauth_login = parse_account_binding_policy(&json!({
            "oauthLogin": oauth_login,
        }))
        .oauth_login;
    }

    if let Some(oauth_binding) = body
        .get("oauthBinding")
        .or_else(|| body.get("oauth_binding"))
    {
        current.oauth_binding = parse_account_binding_policy(&json!({
            "oauthBinding": oauth_binding,
        }))
        .oauth_binding;
    }

    if let Some(login_binding) = body
        .get("loginBinding")
        .or_else(|| body.get("login_binding"))
    {
        current.login_binding = sdkwork_iam_web_adapter::parse_login_binding_policy(login_binding)?;
    }

    Ok(current)
}

fn read_required_string(body: &Value, keys: &[&str]) -> Result<String, String> {
    keys.iter()
        .find_map(|key| {
            body.get(*key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !is_blank(Some(value)))
                .map(str::to_owned)
        })
        .ok_or_else(|| format!("{} is required", keys[0]))
}

pub(crate) fn appbase_ok(data: Value) -> Response {
    iam_api_success(data)
}

pub(crate) fn appbase_created(data: Value) -> Response {
    let mut response = iam_api_success(data);
    *response.status_mut() = StatusCode::CREATED;
    response
}

pub(crate) fn appbase_error(status: StatusCode, code: &str, message: &str) -> Response {
    iam_api_error(status, code, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provision_error_details_keep_database_internals_out_of_the_wire() {
        for detail in [PROVISION_CONFLICT_DETAIL, PROVISION_FAILED_DETAIL] {
            assert!(!detail.contains("duplicate key"));
            assert!(!detail.contains("constraint"));
            assert!(!detail.contains("uk_iam_"));
            assert!(!detail.contains("error returned from database"));
        }
        assert!(PROVISION_CONFLICT_DETAIL.contains("conflicts"));
    }

    #[test]
    fn account_binding_patch_merges_and_validates_login_binding_rules() {
        let body = json!({
            "loginBinding": {
                "rules": [
                    { "phase": "login", "channel": "PHONE" },
                    { "phase": "register", "channel": "oauth:google" }
                ]
            }
        });
        let merged = merge_account_binding_policy_patch(
            sdkwork_iam_web_adapter::default_account_binding_policy(),
            &body,
        )
        .expect("valid login binding rules must merge");
        assert_eq!(
            sdkwork_iam_web_adapter::required_login_binding_channels(&merged, "login"),
            vec!["phone".to_owned()]
        );
        assert_eq!(
            sdkwork_iam_web_adapter::required_login_binding_channels(&merged, "register"),
            vec!["oauth:google".to_owned()]
        );

        let invalid = json!({
            "loginBinding": {
                "rules": [{ "phase": "login", "channel": "not a channel" }]
            }
        });
        assert!(
            merge_account_binding_policy_patch(merged, &invalid).is_err(),
            "an unknown channel must be rejected instead of saved"
        );
    }

    #[tokio::test]
    async fn installations_list_route_reaches_the_backend_handler() {
        use axum::body::Body;
        use http_body_util::BodyExt;
        use sdkwork_web_core::{
            ServerRequestId, WebApiSurface, WebAuthMode, WebLoginScope, WebRequestPrincipal,
            WebTransportFacts,
        };
        use tower::ServiceExt;

        let router = build_sdkwork_iam_backend_api_business_router_with_state(BackendIamState {
            pool: None,
        });
        let path = "/backend/v3/api/iam/tenants/tenant-1/installations";
        let mut request = Request::builder()
            .method(Method::GET)
            .uri(path)
            .body(Body::empty())
            .expect("valid installations list request");
        request.extensions_mut().insert(WebRequestContext {
            request_id: ServerRequestId("req-installations-list".to_owned()),
            api_surface: WebApiSurface::BackendApi,
            auth_mode: WebAuthMode::DualToken,
            transport: WebTransportFacts {
                path: path.to_owned(),
                method: "GET".to_owned(),
                auth_token_present: true,
                access_token_present: true,
                api_key_present: false,
                ingress_token_present: false,
                oauth_bearer_present: false,
                agent_token_present: false,
            },
            principal: Some(
                WebRequestPrincipal::builder()
                    .tenant_id("tenant-1")
                    .organization_id(None)
                    .login_scope(WebLoginScope::Tenant)
                    .user_id("admin-1")
                    .app_id("app-1")
                    .build(),
            ),
            locale: None,
            client_kind: None,
            operation: None,
            trace_id: None,
            idempotency_key: None,
        });
        let response = router
            .oneshot(request)
            .await
            .expect("installations list route response");

        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("installations list response body")
            .to_bytes();
        let body = String::from_utf8_lossy(&body);
        assert_eq!(
            status,
            StatusCode::SERVICE_UNAVAILABLE,
            "unexpected installations list response: {body}"
        );
        assert!(
            body.contains("A required dependency is temporarily unavailable"),
            "the installations list route must reach its handler instead of falling through to 404"
        );
    }
}
