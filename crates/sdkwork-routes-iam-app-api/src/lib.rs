mod audit_events;
mod authorization;
mod contacts;
mod directory;
mod enterprise_certification;
mod ephemeral;
mod ephemeral_pool;
#[allow(dead_code)]
mod handlers;
mod invite;
mod invite_scope;
mod login_binding;
mod login_follow_qr;
mod manifest;
mod oauth_login;
mod oauth_phone_binding;
mod oauth_wechat_payment;
mod official_accounts;
mod password_session_bridge;
#[allow(dead_code)]
mod passwords;
mod paths;
#[allow(dead_code)]
mod permissions;
mod persona;
mod responses;
mod routes;
mod scan_login;
mod security_events;
#[cfg(feature = "sqlite")]
mod sqlite_sessions;
#[allow(dead_code)]
mod state;
mod tokens;
#[allow(dead_code)]
mod utils;
mod web_bootstrap;

pub(crate) use sdkwork_utils_rust::is_blank;

pub use directory::{
    DirectorySearchError, SdkworkIamLocalIamDirectory, SdkworkIamLocalIamUserProfile,
};
pub use enterprise_certification::{
    approve_attempt, expire_lapsed_certifications, is_valid_cn_id_document,
    is_valid_unified_social_credit_code, reject_attempt,
};
pub use manifest::{
    app_routes, iam_app_api_route_manifest, sdkwork_iam_app_api_routes,
    IAM_ANONYMOUS_OPERATION_IDS, IAM_CREDENTIAL_ENTRY_OPERATION_IDS,
    IAM_FRAMEWORK_SESSION_OPERATION_IDS,
};
pub use password_session_bridge::{PasswordSessionBridge, PasswordSessionBridgeResult};
pub use paths::APP_API_PREFIX;
pub use routes::{
    build_sdkwork_iam_app_api_business_router_with_auth_policies,
    build_sdkwork_iam_app_api_business_router_with_initialized_pool,
    build_sdkwork_iam_app_api_business_router_with_pool, build_sdkwork_iam_app_api_router,
    build_sdkwork_iam_app_api_router_with_initialized_pool,
    build_sdkwork_iam_app_api_router_with_initialized_pool_and_auth_policies,
    build_sdkwork_iam_app_api_router_with_initialized_pool_and_session_ttl_policy,
    build_sdkwork_iam_app_api_router_with_local_directory,
    build_sdkwork_iam_app_api_router_with_pool, build_sdkwork_iam_app_api_router_with_web_resolver,
    build_sdkwork_iam_oauth_device_authorization_router_with_pool,
    build_sdkwork_iam_oauth_device_authorization_router_with_pool_and_password_session_bridge,
};
pub use sdkwork_iam_web_adapter::{web_request_principal_from_iam, IamWebRequestContextResolver};
pub use sdkwork_web_contract::{HttpMethod, HttpRoute, HttpRoute as IamHttpRoute, RouteAuth};
pub use state::{
    AccountScopePolicy, AuthAccountScopePolicy, EnvAccountScopePolicy, LoginAccountScope,
    SessionTtlPolicy, DEFAULT_SESSION_TTL_SECONDS, MAX_SESSION_TTL_SECONDS,
    MIN_SESSION_TTL_SECONDS,
};
pub use tokens::resolve_iam_app_context_from_dual_tokens;

pub fn required_dual_token_headers() -> [&'static str; 2] {
    ["Authorization", "Access-Token"]
}

pub fn gateway_route_manifest() -> sdkwork_web_core::HttpRouteManifest {
    iam_app_api_route_manifest()
}

pub async fn gateway_mount() -> axum::Router {
    build_sdkwork_iam_app_api_router()
        .await
        .expect("gateway_mount failed to build route crate router")
}
