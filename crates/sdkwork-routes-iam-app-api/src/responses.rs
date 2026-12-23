use axum::{http::StatusCode, response::Response};
use sdkwork_iam_web_adapter::{iam_api_created, iam_api_error, iam_api_success};
use sdkwork_web_core::WebRequestContext;
use sqlx::PgPool;

pub(crate) fn appbase_ok(data: serde_json::Value) -> Response {
    iam_api_success(data)
}

/// `201 Created` for a create operation that persists a resource (API_SPEC §15.4).
pub(crate) fn appbase_created(data: serde_json::Value) -> Response {
    iam_api_created(data)
}

pub(crate) fn appbase_error(status: StatusCode, code: &str, message: &str) -> Response {
    iam_api_error(status, code, message)
}

pub(crate) fn iam_session_required_error() -> Response {
    appbase_error(
        StatusCode::UNAUTHORIZED,
        "iam_session_required",
        "current IAM session is required",
    )
}

pub(crate) fn iam_permission_forbidden_error() -> Response {
    appbase_error(
        StatusCode::FORBIDDEN,
        "iam_permission_forbidden",
        "required IAM permission is missing from the current session",
    )
}

#[allow(dead_code)]
pub(crate) fn password_credential_unavailable_error() -> Response {
    appbase_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "iam_password_credential_unavailable",
        "password credential could not be processed",
    )
}

pub(crate) fn password_policy_violation_error(config: &crate::state::LocalIamConfig) -> Response {
    appbase_error(
        StatusCode::BAD_REQUEST,
        "iam_password_policy_violation",
        &crate::passwords::password_policy_description(config),
    )
}

pub(crate) fn oauth_unavailable_error() -> Response {
    appbase_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "iam_oauth_unavailable",
        "OAuth login requires a configured provider verification service",
    )
}

pub(crate) fn require_credential_entry_tenant_id(
    ctx: &WebRequestContext,
) -> Result<&str, Response> {
    ctx.require_tenant_id().map_err(|_| {
        appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_access_token_required",
            "credential entry routes require a valid Access-Token JWT for tenant isolation",
        )
    })
}

const OAUTH_HOST_APP_WORKSPACE_PREFIX: &str = "iam-oauth-host-app:";

/// Marks a hosted OAuth request whose policy target differs from the
/// application that owns the resulting login session. The stash lives in the
/// otherwise-unused workspace slot of the request-scoped principal; the
/// authenticating bootstrap application remains available there while the
/// runtime application anchor is the OAuth relying party being authorized.
pub(crate) fn oauth_host_app_workspace_value(app_id: &str) -> String {
    format!("{OAUTH_HOST_APP_WORKSPACE_PREFIX}{app_id}")
}

/// The application anchor that owns a credential-entry session.
///
/// A hosted OAuth flow resolves the relying party as its policy/SSO target
/// while the resulting browser session stays bound to the host application
/// named by the bootstrap credential.
pub(crate) fn credential_entry_runtime_app_id(ctx: &WebRequestContext) -> Option<&str> {
    let principal = ctx.principal.as_ref()?;
    if let Some(host) = principal
        .app
        .workspace_id
        .as_deref()
        .and_then(|value| value.strip_prefix(OAUTH_HOST_APP_WORKSPACE_PREFIX))
    {
        let host = host.trim();
        if !host.is_empty() {
            return Some(host);
        }
    }
    let app_id = principal.app_id().trim();
    (!app_id.is_empty()).then_some(app_id)
}

pub(crate) fn require_credential_entry_runtime_app_id(
    ctx: &WebRequestContext,
) -> Result<&str, Response> {
    // The claim is the installation's deploy application anchor
    // (`APPLICATION_IDENTITY_SPEC.md` §4): a credential that names the IAM
    // runtime app id no longer satisfies the routes below.
    credential_entry_runtime_app_id(ctx).ok_or_else(|| {
        appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_runtime_app_id_required",
            "credential entry routes require a bootstrap Access-Token naming the installation's deploy application",
        )
    })
}

pub(crate) async fn resolve_credential_entry_runtime_app(
    pg: &PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
) -> Result<String, Response> {
    let runtime_app_id = require_credential_entry_runtime_app_id(ctx)?;
    sdkwork_iam_web_adapter::validate_enabled_tenant_runtime_app(pg, tenant_id, runtime_app_id)
        .await
        .map_err(|error| {
            appbase_error(
                StatusCode::UNAUTHORIZED,
                "iam_runtime_app_id_invalid",
                &error,
            )
        })?;
    Ok(runtime_app_id.to_owned())
}

pub(crate) fn invalid_credentials_error() -> Response {
    appbase_error(
        StatusCode::UNAUTHORIZED,
        "iam_invalid_credentials",
        "invalid username or password",
    )
}

pub(crate) fn invalid_password_reset_error() -> Response {
    appbase_error(
        StatusCode::UNAUTHORIZED,
        "iam_invalid_password_reset_challenge",
        "invalid or expired password reset request",
    )
}
