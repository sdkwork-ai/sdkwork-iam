use std::sync::Arc;

use axum::Router;
use sdkwork_database_sqlx::DatabasePool;

use crate::{
    directory::SdkworkIamLocalIamDirectory,
    handlers,
    password_session_bridge::PasswordSessionBridge,
    state::{AccountScopePolicy, LocalIamState, SessionTtlPolicy},
};

pub async fn build_sdkwork_iam_app_api_router() -> Result<Router, String> {
    handlers::build_sdkwork_iam_app_api_router().await
}

pub async fn build_sdkwork_iam_app_api_router_with_web_resolver<R>(
    resolver: R,
) -> Result<Router, String>
where
    R: sdkwork_web_core::WebRequestContextResolver + Clone + Send + Sync + 'static,
{
    handlers::build_sdkwork_iam_app_api_router_with_web_resolver(resolver).await
}

pub async fn build_sdkwork_iam_app_api_router_with_local_directory(
) -> Result<(Router, SdkworkIamLocalIamDirectory), String> {
    handlers::build_sdkwork_iam_app_api_router_with_local_directory().await
}

pub async fn build_sdkwork_iam_app_api_router_with_pool(
    pool: sdkwork_database_sqlx::DatabasePool,
) -> Result<Router, String> {
    handlers::build_sdkwork_iam_app_api_router_with_pool(pool).await
}

/// Builds the IAM App API router from a pool whose database lifecycle already completed.
pub async fn build_sdkwork_iam_app_api_router_with_initialized_pool(
    pool: sdkwork_database_sqlx::DatabasePool,
) -> Result<Router, String> {
    handlers::build_sdkwork_iam_app_api_router_with_initialized_pool(pool).await
}

/// Builds the IAM App API router with a product-supplied, per-tenant
/// login-credential lifetime policy.
///
/// The policy decides the lifetime of every newly issued login session (login,
/// refresh, organization switch, and QR/desktop completions) without changing
/// the platform default for products that do not supply one.
pub async fn build_sdkwork_iam_app_api_router_with_initialized_pool_and_session_ttl_policy(
    pool: sdkwork_database_sqlx::DatabasePool,
    session_ttl_policy: Arc<dyn SessionTtlPolicy>,
) -> Result<Router, String> {
    handlers::build_sdkwork_iam_app_api_router_with_initialized_pool_and_session_ttl_policy(
        pool,
        session_ttl_policy,
    )
    .await
}

/// Builds the IAM App API router with the product's account-type policy, and an
/// optional login-credential lifetime policy.
///
/// `account_scope_policy` decides whether personal and enterprise login and
/// registration are open. Products that embed IAM own those switches in their
/// admin surface; a `None` policy keeps every channel available.
pub async fn build_sdkwork_iam_app_api_router_with_initialized_pool_and_auth_policies(
    pool: sdkwork_database_sqlx::DatabasePool,
    session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
    account_scope_policy: Option<Arc<dyn AccountScopePolicy>>,
) -> Result<Router, String> {
    handlers::build_sdkwork_iam_app_api_router_with_initialized_pool_and_auth_policies(
        pool,
        session_ttl_policy,
        account_scope_policy,
    )
    .await
}

/// Builds the IAM App API business router without Web Framework or infrastructure layers.
///
/// API assemblies use this entrypoint and bind the combined route manifest once after all
/// selected owner contributions have been merged.
pub async fn build_sdkwork_iam_app_api_business_router_with_pool(
    pool: sdkwork_database_sqlx::DatabasePool,
) -> Result<Router, String> {
    handlers::build_sdkwork_iam_app_api_business_router_with_pool(pool).await
}

/// Builds the host-neutral business router from an already initialized IAM pool.
pub async fn build_sdkwork_iam_app_api_business_router_with_initialized_pool(
    pool: sdkwork_database_sqlx::DatabasePool,
) -> Result<Router, String> {
    handlers::build_sdkwork_iam_app_api_business_router_with_initialized_pool(pool).await
}

/// Builds the host-neutral business router with product auth policies
/// (login lifetime + personal/enterprise account-type switches).
pub async fn build_sdkwork_iam_app_api_business_router_with_auth_policies(
    pool: sdkwork_database_sqlx::DatabasePool,
    session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
    account_scope_policy: Option<Arc<dyn AccountScopePolicy>>,
) -> Result<Router, String> {
    handlers::build_sdkwork_iam_app_api_business_router_with_auth_policies(
        pool,
        session_ttl_policy,
        account_scope_policy,
    )
    .await
}

/// Mounts only IAM-owned OAuth device-authorization routes for product runtimes
/// that already host the remaining `/app/v3/api/auth/*` surface locally.
pub async fn build_sdkwork_iam_oauth_device_authorization_router_with_pool(
    pool: DatabasePool,
) -> Result<Router, String> {
    build_sdkwork_iam_oauth_device_authorization_router_with_pool_and_password_session_bridge(
        pool, None,
    )
    .await
}

pub async fn build_sdkwork_iam_oauth_device_authorization_router_with_pool_and_password_session_bridge(
    pool: DatabasePool,
    password_session_bridge: Option<Arc<dyn PasswordSessionBridge>>,
) -> Result<Router, String> {
    let state = LocalIamState::from_pool_for_oauth_device_routes_with_password_session_bridge(
        pool,
        password_session_bridge,
    )
    .await?;
    Ok(handlers::oauth_device_authorization_routes().with_state(state))
}
