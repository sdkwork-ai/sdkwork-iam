//! PostgreSQL integration coverage for SDKWork OAuth authorization-server flows.
//!
//! Run with `--test-threads 1` alongside other IAM app-api integration tests.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use http_body_util::BodyExt;
use sdkwork_iam_context_service::{AuthLevel, DeploymentMode, Environment, IamAppContext};
use sdkwork_iam_web_adapter::{
    build_userinfo_claims, complete_authorization_state, create_pending_authorization_state,
    ensure_platform_tenant_application_with_deploy_application, exchange_authorization_code,
    exchange_refresh_token, load_oauth_bearer_scopes, oauth_login_base_url,
    parse_relying_party_config, resolve_relying_party_client, revoke_oauth_token,
    seed_builtin_oauth_provider_catalog, validate_authorize_request, AuthorizeRequest,
};
use sdkwork_web_core::bootstrap_access_token_jwt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::sync::{Mutex, MutexGuard, OnceLock};
use tower::ServiceExt;

#[path = "unified_database_env.rs"]
mod unified_database_env;

/// Deploy application anchor of a PostgreSQL test tenant.
///
/// Access tokens name the installation by its anchor, so a fixture token and the
/// installation row it authenticates against must use the same value.
fn test_deploy_application_id(tenant_id: &str) -> String {
    format!("deploy_{tenant_id}")
}

const OAUTH_E2E_TENANT_ID: &str = "tenant_oauth_pkce_e2e";
const OAUTH_E2E_CLIENT_APP_ID: &str = "app_oauth_partner_e2e";
const OAUTH_E2E_DEPLOY_APPLICATION_ID: &str = "deploy_oauth_e2e_partner";
const OAUTH_E2E_USERNAME: &str = "oauth-pkce-e2e@sdkwork-iam.test";
const OAUTH_E2E_PASSWORD: &str = "OAuthPkce#2026";
const OAUTH_E2E_REDIRECT_URI: &str = "https://partner.sdkwork.test/oauth/callback";

fn local_iam_env_lock() -> &'static Mutex<()> {
    static ENV_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    ENV_LOCK.get_or_init(|| Mutex::new(()))
}

fn lock_local_iam_env() -> MutexGuard<'static, ()> {
    local_iam_env_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn configure_integration_signing_env() {
    unsafe {
        std::env::set_var("SDKWORK_IAM_RATE_LIMIT_MAX_REQUESTS", "10000");
        std::env::set_var("SDKWORK_IAM_RATE_LIMIT_WINDOW_SECONDS", "60");
        // The login leg authenticates through the credential-entry bootstrap
        // profile with the unsigned fixture tokens from
        // `sdkwork_web_core::jwt_fixtures` ("integration tests only"). The
        // framework accepts those tokens only in an explicitly test/dev
        // deployment, so the suite declares its own environment instead of
        // depending on an ambient shell variable.
        std::env::set_var("SDKWORK_ENV", "test");
        std::env::set_var("SDKWORK_IAM_ALLOW_DEV_AUTH_FALLBACK", "true");
    }
}

async fn postgres_pool_for_tests() -> PgPool {
    unified_database_env::apply_workspace_postgres_env();
    unified_database_env::configure_integration_test_database_pool();
    unified_database_env::postgres_pool_for_integration_tests().await
}

async fn cleanup_oauth_e2e_fixtures() {
    let pg = postgres_pool_for_tests().await;
    for statement in [
        "DELETE FROM iam_oauth_callback_event WHERE tenant_id = $1",
        "DELETE FROM iam_oauth_grant WHERE tenant_id = $1",
        "DELETE FROM iam_oauth_authorization_state WHERE tenant_id = $1",
        "DELETE FROM iam_session WHERE tenant_id = $1",
        "DELETE FROM iam_credential WHERE tenant_id = $1",
        "DELETE FROM iam_tenant_member WHERE tenant_id = $1",
        "DELETE FROM iam_user WHERE tenant_id = $1",
        "DELETE FROM iam_tenant_signing_key WHERE tenant_id = $1",
        "DELETE FROM iam_application_installation WHERE tenant_id = $1",
        "DELETE FROM iam_tenant WHERE id = $1",
    ] {
        let _ = sqlx::query(statement)
            .bind(OAUTH_E2E_TENANT_ID)
            .execute(&pg)
            .await;
    }
}

async fn seed_oauth_e2e_fixtures() {
    use argon2::password_hash::{rand_core::OsRng, PasswordHasher, SaltString};
    use argon2::Argon2;

    let pg = postgres_pool_for_tests().await;
    cleanup_oauth_e2e_fixtures().await;

    let now = chrono::Utc::now();
    let user_id = format!("iamu_{}", uuid::Uuid::now_v7());
    let member_id = format!("iamtm_{}", uuid::Uuid::now_v7());
    let password_hash = Argon2::default()
        .hash_password(
            OAUTH_E2E_PASSWORD.as_bytes(),
            &SaltString::generate(&mut OsRng),
        )
        .expect("hash oauth e2e password")
        .to_string();
    let runtime_config = json!({
        "oauth": {
            "relyingParty": {
                "enabled": true,
                "redirectUris": [OAUTH_E2E_REDIRECT_URI],
                "allowedScopes": ["openid", "profile", "email"],
                "confidential": false
            }
        }
    });

    sqlx::query(
        "INSERT INTO iam_tenant (id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'active', $4, $4) \
         ON CONFLICT (code) DO UPDATE SET \
           name = EXCLUDED.name, \
           status = EXCLUDED.status, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(OAUTH_E2E_TENANT_ID)
    .bind(OAUTH_E2E_TENANT_ID)
    .bind("OAuth PKCE E2E Tenant")
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert oauth e2e tenant");

    sdkwork_iam_bootstrap::ensure_postgres_tenant_signing_key(&pg, OAUTH_E2E_TENANT_ID)
        .await
        .expect("provision oauth e2e tenant signing key");

    // NOTE: personal-login sessions persist organization_id "0", and
    // `iam_session_org_fk` requires that (tenant_id, "0") to exist in
    // `iam_organization`. Because `iam_organization` currently uses a global
    // `id` primary key, only the bootstrapped default tenant can own the
    // sentinel row — see `oauth_desktop_session_integration.rs`, whose
    // desktop-session fixture therefore runs against the default tenant.
    // The credential-entry login leg resolves its runtime app scope through
    // the tenant's platform application (`app_<tenant>`); on a fresh test
    // database nothing else provisions it.
    ensure_platform_tenant_application_with_deploy_application(
        &pg,
        OAUTH_E2E_TENANT_ID,
        test_deploy_application_id(OAUTH_E2E_TENANT_ID).as_str(),
    )
    .await
    .expect("provision oauth e2e platform tenant application");

    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, email, phone, \
                email_verified, phone_verified, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, NULL, 1, 0, 'active', $6, $6)",
    )
    .bind(&user_id)
    .bind(OAUTH_E2E_TENANT_ID)
    .bind(OAUTH_E2E_USERNAME)
    .bind("OAuth PKCE E2E User")
    .bind(OAUTH_E2E_USERNAME)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert oauth e2e user");

    sqlx::query(
        "INSERT INTO iam_credential (id, tenant_id, user_id, credential_type, credential_hash, \
                failed_attempts, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'password', $4, 0, 'active', $5, $5)",
    )
    .bind(format!("iamc_{}", uuid::Uuid::now_v7()))
    .bind(OAUTH_E2E_TENANT_ID)
    .bind(&user_id)
    .bind(&password_hash)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert oauth e2e credential");

    sqlx::query(
        "INSERT INTO iam_tenant_member (id, tenant_id, user_id, member_kind, status, joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, 'member', 'active', $4, $4, $4)",
    )
    .bind(&member_id)
    .bind(OAUTH_E2E_TENANT_ID)
    .bind(&user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert oauth e2e tenant member");

    sdkwork_iam_web_adapter::ensure_platform_tenant_application_with_deploy_application(
        &pg,
        OAUTH_E2E_TENANT_ID,
        test_deploy_application_id(OAUTH_E2E_TENANT_ID).as_str(),
    )
    .await
    .expect("ensure platform tenant application for oauth e2e tenant");

    seed_builtin_oauth_provider_catalog(&pg)
        .await
        .expect("seed builtin oauth provider catalog for oauth e2e tenant");

    let catalog_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM iam_oauth_provider_catalog \
         WHERE owner_tenant_id = '0' AND provider_code = 'sdkwork' AND status = 'active'",
    )
    .fetch_one(&pg)
    .await
    .expect("count sdkwork oauth provider catalog row");
    assert_eq!(
        catalog_count, 1,
        "sdkwork provider catalog entry must exist"
    );

    sqlx::query(
        "INSERT INTO iam_application_installation (id, app_id, tenant_id, organization_id, instance_key, \
         display_name, environment, status, primary_domain, domain_config_json, \
         access_permissions_json, runtime_config_json, provisioned_at, activated_at, \
         created_at, updated_at, deploy_application_id) \
         VALUES ($1, $2, $3, '0', 'oauth-partner', 'OAuth Partner', 'prod', 'enabled', \
         'partner.sdkwork.test', '{}'::jsonb, '[\"iam:self\"]'::jsonb, $4::jsonb, $5, $5, $5, $5, $6) \
         ON CONFLICT (id) DO UPDATE SET runtime_config_json = EXCLUDED.runtime_config_json, \
         deploy_application_id = EXCLUDED.deploy_application_id, \
         status = 'enabled', updated_at = EXCLUDED.updated_at",
    )
    .bind(format!("tapp_{OAUTH_E2E_TENANT_ID}_oauth_partner"))
    .bind(OAUTH_E2E_CLIENT_APP_ID)
    .bind(OAUTH_E2E_TENANT_ID)
    .bind(runtime_config.to_string())
    .bind(&now)
    .bind(OAUTH_E2E_DEPLOY_APPLICATION_ID)
    .execute(&pg)
    .await
    .expect("insert oauth relying party tenant application");

    let parsed = parse_relying_party_config(&runtime_config);
    assert!(
        parsed.enabled,
        "oauth relying party fixture must be enabled"
    );
}

async fn login_oauth_e2e_session(app: &axum::Router) -> Value {
    let access_token = bootstrap_access_token_jwt(
        OAUTH_E2E_TENANT_ID,
        test_deploy_application_id(OAUTH_E2E_TENANT_ID).as_str(),
    );
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/app/v3/api/auth/sessions")
                .header("content-type", "application/json")
                .header("access-token", access_token)
                .body(Body::from(
                    json!({
                        "grantType": "password",
                        "username": OAUTH_E2E_USERNAME,
                        "password": OAUTH_E2E_PASSWORD
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("oauth e2e login request");
    let login_status = response.status();
    let body = read_json(response).await;
    assert_eq!(
        login_status,
        StatusCode::OK,
        "oauth e2e login failed: {}",
        serde_json::to_string(&body).unwrap_or_default()
    );
    assert_eq!(body["code"].as_i64(), Some(0));
    body["data"].clone()
}

fn iam_context_from_login_data(data: &Value) -> IamAppContext {
    let context = &data["context"];
    IamAppContext::new(
        context["tenantId"].as_str().expect("tenantId"),
        context.get("organizationId").and_then(Value::as_str),
        context["userId"].as_str().expect("userId"),
        context["sessionId"].as_str().expect("sessionId"),
        context["appId"].as_str().expect("appId"),
        Environment::Prod,
        DeploymentMode::Saas,
        AuthLevel::Password,
        vec![],
        vec!["iam:self".to_string()],
    )
}

fn pkce_pair(verifier: &str) -> (String, String) {
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier.to_string(), challenge)
}

fn sha256_hex(value: &str) -> String {
    use std::fmt::Write;
    Sha256::digest(value.as_bytes())
        .iter()
        .fold(String::new(), |mut output, byte| {
            write!(&mut output, "{byte:02x}").expect("write hash byte");
            output
        })
}

async fn authorize_and_exchange(
    pg: &PgPool,
    session: &IamAppContext,
    verifier: &str,
) -> (Value, String) {
    let client =
        resolve_relying_party_client(pg, OAUTH_E2E_CLIENT_APP_ID, Some(OAUTH_E2E_TENANT_ID))
            .await
            .expect("resolve oauth relying party client");
    let (code_verifier, code_challenge) = pkce_pair(verifier);
    let request = AuthorizeRequest {
        client_id: OAUTH_E2E_CLIENT_APP_ID.to_string(),
        redirect_uri: OAUTH_E2E_REDIRECT_URI.to_string(),
        response_type: "code".to_string(),
        scope: "openid profile".to_string(),
        state: Some("oauth-session-binding".to_string()),
        code_challenge: Some(code_challenge),
        code_challenge_method: Some("S256".to_string()),
        tenant_id: Some(OAUTH_E2E_TENANT_ID.to_string()),
    };
    let scopes = validate_authorize_request(&request, &client).expect("authorize request");
    let (state_id, _) = create_pending_authorization_state(pg, &client, &request, &scopes)
        .await
        .expect("create pending authorization state");
    let completion = complete_authorization_state(pg, &state_id, session)
        .await
        .expect("complete authorization state");
    let tokens = exchange_authorization_code(
        pg,
        &client,
        &completion.authorization_code,
        OAUTH_E2E_REDIRECT_URI,
        Some(code_verifier.as_str()),
        None,
    )
    .await
    .expect("exchange authorization code");
    let grant_id = sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_oauth_grant WHERE access_token_hash = $1",
    )
    .bind(sha256_hex(
        tokens["access_token"].as_str().expect("access token"),
    ))
    .fetch_one(pg)
    .await
    .expect("load exchanged grant");
    (tokens, grant_id)
}

fn jwt_payload(token: &str) -> Value {
    let payload = token.split('.').nth(1).expect("JWT payload");
    let decoded = URL_SAFE_NO_PAD.decode(payload).expect("decode JWT payload");
    serde_json::from_slice(&decoded).expect("JWT payload JSON")
}

async fn read_json(response: axum::response::Response) -> Value {
    let body = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&body).expect("json response")
}

async fn build_oauth_integration_app() -> axum::Router {
    let pool = unified_database_env::integration_database_pool_for_router().await;
    sdkwork_routes_iam_app_api::build_sdkwork_iam_app_api_router_with_initialized_pool(pool)
        .await
        .expect("oauth e2e router should build")
}

#[tokio::test]
async fn oauth_authorization_code_pkce_exchange_userinfo_and_revocation() {
    let _guard = lock_local_iam_env();
    configure_integration_signing_env();
    seed_oauth_e2e_fixtures().await;

    let app = build_oauth_integration_app().await;
    let login_data = login_oauth_e2e_session(&app).await;
    let session = iam_context_from_login_data(&login_data);
    let pg = postgres_pool_for_tests().await;

    // Personal login in a non-bootstrap tenant stores the "0" sentinel; the
    // organization row is tenant-scoped, not the bootstrap tenant's row.
    let session_organization: String = sqlx::query_scalar(
        "SELECT s.organization_id FROM iam_session s \
         JOIN iam_user u ON u.id = s.user_id AND u.tenant_id = s.tenant_id \
         WHERE u.tenant_id = $1 AND u.email = $2 AND s.revoked_at IS NULL \
         ORDER BY s.created_at DESC LIMIT 1",
    )
    .bind(OAUTH_E2E_TENANT_ID)
    .bind(OAUTH_E2E_USERNAME)
    .fetch_one(&pg)
    .await
    .expect("oauth tenant personal session");
    assert_eq!(session_organization, "0");

    let sentinel_tenant: String = sqlx::query_scalar(
        "SELECT tenant_id FROM iam_organization WHERE tenant_id = $1 AND id = '0'",
    )
    .bind(OAUTH_E2E_TENANT_ID)
    .fetch_one(&pg)
    .await
    .expect("oauth tenant personal-login sentinel");
    assert_eq!(sentinel_tenant, OAUTH_E2E_TENANT_ID);

    let client =
        resolve_relying_party_client(&pg, OAUTH_E2E_CLIENT_APP_ID, Some(OAUTH_E2E_TENANT_ID))
            .await
            .expect("resolve oauth relying party client");
    let (code_verifier, code_challenge) = pkce_pair("oauth-pkce-verifier-with-sufficient-length-1");
    let authorize_request = AuthorizeRequest {
        client_id: OAUTH_E2E_CLIENT_APP_ID.to_string(),
        redirect_uri: OAUTH_E2E_REDIRECT_URI.to_string(),
        response_type: "code".to_string(),
        scope: "openid profile email".to_string(),
        state: Some("oauth-e2e-state".to_string()),
        code_challenge: Some(code_challenge),
        code_challenge_method: Some("S256".to_string()),
        tenant_id: Some(OAUTH_E2E_TENANT_ID.to_string()),
    };
    let scopes =
        validate_authorize_request(&authorize_request, &client).expect("authorize request");
    let (authorization_state_id, _login_url) =
        create_pending_authorization_state(&pg, &client, &authorize_request, &scopes)
            .await
            .expect("create pending authorization state");

    let completion = complete_authorization_state(&pg, &authorization_state_id, &session)
        .await
        .expect("complete authorization state");
    assert!(completion.redirect_url.contains("code="));
    assert!(completion.redirect_url.contains("state=oauth-e2e-state"));

    let token_response = exchange_authorization_code(
        &pg,
        &client,
        &completion.authorization_code,
        OAUTH_E2E_REDIRECT_URI,
        Some(code_verifier.as_str()),
        None,
    )
    .await
    .expect("exchange authorization code");
    let access_token = token_response["access_token"]
        .as_str()
        .expect("access token");
    assert_eq!(token_response["token_type"], "Bearer");
    assert!(token_response
        .get("refresh_token")
        .and_then(Value::as_str)
        .is_some());

    let bearer = format!("Bearer {access_token}");
    let oauth_context =
        sdkwork_iam_web_adapter::resolve_iam_app_context_from_oauth_bearer(&pg, &bearer)
            .await
            .expect("oauth bearer should resolve to IAM context");
    assert_eq!(oauth_context.user_id, session.user_id);
    assert_eq!(oauth_context.tenant_id, session.tenant_id);

    let loaded_scopes = load_oauth_bearer_scopes(&pg, &bearer).await;
    assert!(loaded_scopes.iter().any(|scope| scope == "openid"));
    assert!(loaded_scopes.iter().any(|scope| scope == "email"));

    let userinfo = build_userinfo_claims(&pg, &session, &loaded_scopes)
        .await
        .expect("build userinfo claims");
    assert_eq!(userinfo["sub"], session.user_id);
    assert_eq!(userinfo["email"], OAUTH_E2E_USERNAME);
    assert!(userinfo.get("name").is_some());

    let profile_only = build_userinfo_claims(
        &pg,
        &session,
        &["openid".to_string(), "profile".to_string()],
    )
    .await
    .expect("build profile-only userinfo");
    assert!(profile_only.get("email").is_none());
    assert!(profile_only.get("name").is_some());

    revoke_oauth_token(
        &pg,
        access_token,
        Some(OAUTH_E2E_CLIENT_APP_ID),
        Some(OAUTH_E2E_TENANT_ID),
        None,
    )
    .await
    .expect("revoke oauth access token");

    assert!(load_oauth_bearer_scopes(&pg, &bearer).await.is_empty());
    let revoked_introspection = sdkwork_iam_web_adapter::introspect_oauth_token(
        &pg,
        access_token,
        Some(OAUTH_E2E_CLIENT_APP_ID),
        Some(OAUTH_E2E_TENANT_ID),
        None,
    )
    .await
    .expect("introspect revoked oauth access token");
    assert_eq!(revoked_introspection["active"], false);

    let reused = exchange_authorization_code(
        &pg,
        &client,
        &completion.authorization_code,
        OAUTH_E2E_REDIRECT_URI,
        Some(code_verifier.as_str()),
        None,
    )
    .await;
    assert!(
        reused.is_err(),
        "authorization code must be one-time consumable"
    );
}

#[tokio::test]
async fn oauth_code_and_refresh_use_the_authorizing_session_and_current_authorization() {
    let _guard = lock_local_iam_env();
    configure_integration_signing_env();
    seed_oauth_e2e_fixtures().await;
    let app = build_oauth_integration_app().await;
    let authorizing_session = iam_context_from_login_data(&login_oauth_e2e_session(&app).await);
    let newer_session = iam_context_from_login_data(&login_oauth_e2e_session(&app).await);
    let pg = postgres_pool_for_tests().await;
    sqlx::query(
        "UPDATE iam_session SET updated_at = CURRENT_TIMESTAMP + interval '1 hour' WHERE id = $1",
    )
    .bind(&newer_session.session_id)
    .execute(&pg)
    .await
    .expect("make newer session unambiguous");
    let client =
        resolve_relying_party_client(&pg, OAUTH_E2E_CLIENT_APP_ID, Some(OAUTH_E2E_TENANT_ID))
            .await
            .expect("resolve oauth relying party client");
    let (code_verifier, code_challenge) =
        pkce_pair("oauth-exact-session-verifier-with-sufficient-length");
    let request = AuthorizeRequest {
        client_id: OAUTH_E2E_CLIENT_APP_ID.to_string(),
        redirect_uri: OAUTH_E2E_REDIRECT_URI.to_string(),
        response_type: "code".to_string(),
        scope: "openid profile".to_string(),
        state: Some("oauth-exact-session".to_string()),
        code_challenge: Some(code_challenge),
        code_challenge_method: Some("S256".to_string()),
        tenant_id: Some(OAUTH_E2E_TENANT_ID.to_string()),
    };
    let scopes = validate_authorize_request(&request, &client).expect("authorize request");
    let (state_id, _) = create_pending_authorization_state(&pg, &client, &request, &scopes)
        .await
        .expect("create pending authorization state");
    let completion = complete_authorization_state(&pg, &state_id, &authorizing_session)
        .await
        .expect("complete authorization state");
    let bound_session = sqlx::query_scalar::<_, String>(
        "SELECT g.authorization_session_id FROM iam_oauth_grant g \
         JOIN iam_oauth_authorization_state a ON g.id = split_part(a.return_path, 'grant:', 2) \
         WHERE a.id = $1",
    )
    .bind(&state_id)
    .fetch_one(&pg)
    .await
    .expect("load authorizing session binding");
    assert_eq!(bound_session, authorizing_session.session_id);
    assert_ne!(bound_session, newer_session.session_id);

    let tokens = exchange_authorization_code(
        &pg,
        &client,
        &completion.authorization_code,
        OAUTH_E2E_REDIRECT_URI,
        Some(code_verifier.as_str()),
        None,
    )
    .await
    .expect("exchange authorization code");
    assert_eq!(
        jwt_payload(tokens["access_token"].as_str().expect("access token"))["session_id"],
        authorizing_session.session_id
    );
    let refresh_token = tokens["refresh_token"].as_str().expect("refresh token");
    exchange_refresh_token(&pg, &client, refresh_token, None)
        .await
        .expect("refresh with current authorizing session");

    sqlx::query("UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1")
        .execute(&pg)
        .await
        .expect("advance authorization epoch");
    let error = exchange_refresh_token(&pg, &client, refresh_token, None)
        .await
        .expect_err("stale authorization epoch must fail closed");
    assert!(error.contains("authorization"), "{error}");
}

#[tokio::test]
async fn oauth_refresh_reuse_revokes_only_the_reused_grant() {
    let _guard = lock_local_iam_env();
    configure_integration_signing_env();
    seed_oauth_e2e_fixtures().await;
    let app = build_oauth_integration_app().await;
    let session = iam_context_from_login_data(&login_oauth_e2e_session(&app).await);
    let pg = postgres_pool_for_tests().await;
    let client =
        resolve_relying_party_client(&pg, OAUTH_E2E_CLIENT_APP_ID, Some(OAUTH_E2E_TENANT_ID))
            .await
            .expect("resolve oauth relying party client");
    let (first_tokens, first_grant_id) = authorize_and_exchange(
        &pg,
        &session,
        "oauth-first-grant-verifier-with-sufficient-length",
    )
    .await;
    let (second_tokens, second_grant_id) = authorize_and_exchange(
        &pg,
        &session,
        "oauth-second-grant-verifier-with-sufficient-length",
    )
    .await;
    let reused_refresh = first_tokens["refresh_token"]
        .as_str()
        .expect("refresh token");
    exchange_refresh_token(&pg, &client, reused_refresh, None)
        .await
        .expect("rotate first grant");
    let error = exchange_refresh_token(&pg, &client, reused_refresh, None)
        .await
        .expect_err("reused refresh token must fail");
    assert!(error.contains("reuse"), "{error}");
    let first_status =
        sqlx::query_scalar::<_, String>("SELECT status FROM iam_oauth_grant WHERE id = $1")
            .bind(&first_grant_id)
            .fetch_one(&pg)
            .await
            .expect("load first grant status");
    let second_status =
        sqlx::query_scalar::<_, String>("SELECT status FROM iam_oauth_grant WHERE id = $1")
            .bind(&second_grant_id)
            .fetch_one(&pg)
            .await
            .expect("load second grant status");
    assert_eq!(first_status, "revoked");
    assert_eq!(second_status, "active");
    exchange_refresh_token(
        &pg,
        &client,
        second_tokens["refresh_token"]
            .as_str()
            .expect("refresh token"),
        None,
    )
    .await
    .expect("unrelated grant remains refreshable");
}

#[tokio::test]
async fn oauth_open_api_http_token_and_userinfo_endpoints_exchange_pkce_flow() {
    let _guard = lock_local_iam_env();
    configure_integration_signing_env();
    seed_oauth_e2e_fixtures().await;

    let app = build_oauth_integration_app().await;
    let login_data = login_oauth_e2e_session(&app).await;
    let session = iam_context_from_login_data(&login_data);
    let pg = postgres_pool_for_tests().await;

    let client =
        resolve_relying_party_client(&pg, OAUTH_E2E_CLIENT_APP_ID, Some(OAUTH_E2E_TENANT_ID))
            .await
            .expect("resolve oauth relying party client");
    let (code_verifier, code_challenge) = pkce_pair("oauth-pkce-verifier-with-sufficient-length-1");
    let authorize_request = AuthorizeRequest {
        client_id: OAUTH_E2E_CLIENT_APP_ID.to_string(),
        redirect_uri: OAUTH_E2E_REDIRECT_URI.to_string(),
        response_type: "code".to_string(),
        scope: "openid profile email".to_string(),
        state: Some("oauth-http-e2e".to_string()),
        code_challenge: Some(code_challenge),
        code_challenge_method: Some("S256".to_string()),
        tenant_id: Some(OAUTH_E2E_TENANT_ID.to_string()),
    };
    let scopes =
        validate_authorize_request(&authorize_request, &client).expect("authorize request");
    let (authorization_state_id, _) =
        create_pending_authorization_state(&pg, &client, &authorize_request, &scopes)
            .await
            .expect("create pending authorization state");
    let completion = complete_authorization_state(&pg, &authorization_state_id, &session)
        .await
        .expect("complete authorization state");

    let open_router =
        sdkwork_routes_iam_open_api::build_sdkwork_iam_open_api_router_from_env().await;
    let token_response = open_router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/iam/v3/api/oauth/token")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "grant_type": "authorization_code",
                        "client_id": OAUTH_E2E_CLIENT_APP_ID,
                        "code": completion.authorization_code,
                        "redirect_uri": OAUTH_E2E_REDIRECT_URI,
                        "code_verifier": code_verifier,
                        "tenant_id": OAUTH_E2E_TENANT_ID
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .expect("open-api token request");
    let token_status = token_response.status();
    let token_body = read_json(token_response).await;
    assert_eq!(token_status, StatusCode::OK, "token body: {token_body}");
    let access_token = token_body["access_token"]
        .as_str()
        .expect("open-api token response access_token");

    let userinfo_response = open_router
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/iam/v3/api/oauth/userinfo")
                .header("Authorization", format!("Bearer {access_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("open-api userinfo request");
    let userinfo_status = userinfo_response.status();
    let userinfo_body = read_json(userinfo_response).await;
    assert_eq!(
        userinfo_status,
        StatusCode::OK,
        "userinfo body: {userinfo_body}"
    );
    assert_eq!(userinfo_body["sub"], session.user_id);
    assert_eq!(userinfo_body["email"], OAUTH_E2E_USERNAME);
}

#[tokio::test]
async fn oauth_public_client_token_exchange_rejects_invalid_pkce_verifier() {
    let _guard = lock_local_iam_env();
    configure_integration_signing_env();
    seed_oauth_e2e_fixtures().await;

    let app = build_oauth_integration_app().await;
    let login_data = login_oauth_e2e_session(&app).await;
    let session = iam_context_from_login_data(&login_data);
    let pg = postgres_pool_for_tests().await;

    let client =
        resolve_relying_party_client(&pg, OAUTH_E2E_CLIENT_APP_ID, Some(OAUTH_E2E_TENANT_ID))
            .await
            .expect("resolve oauth relying party client");
    let (_code_verifier, code_challenge) =
        pkce_pair("oauth-pkce-verifier-with-sufficient-length-1");
    let authorize_request = AuthorizeRequest {
        client_id: OAUTH_E2E_CLIENT_APP_ID.to_string(),
        redirect_uri: OAUTH_E2E_REDIRECT_URI.to_string(),
        response_type: "code".to_string(),
        scope: "openid".to_string(),
        state: Some("oauth-pkce-invalid-verifier-test".to_string()),
        code_challenge: Some(code_challenge),
        code_challenge_method: Some("S256".to_string()),
        tenant_id: Some(OAUTH_E2E_TENANT_ID.to_string()),
    };
    let scopes =
        validate_authorize_request(&authorize_request, &client).expect("authorize request");
    let (authorization_state_id, _) =
        create_pending_authorization_state(&pg, &client, &authorize_request, &scopes)
            .await
            .expect("create pending authorization state");
    let completion = complete_authorization_state(&pg, &authorization_state_id, &session)
        .await
        .expect("complete authorization state");

    let err = exchange_authorization_code(
        &pg,
        &client,
        &completion.authorization_code,
        OAUTH_E2E_REDIRECT_URI,
        Some("wrong-pkce-verifier-with-sufficient-length"),
        None,
    )
    .await
    .expect_err("invalid pkce verifier must fail");
    assert!(err.contains("PKCE") || err.contains("pkce") || err.contains("verifier"));
}

/// RFC 6749 section 4.1.2.1: an authorization error returns to a trusted
/// redirect URI with `state`; an unregistered redirect keeps a local error.
#[tokio::test]
async fn oauth_authorize_errors_follow_rfc6749_redirect_semantics() {
    let _env_guard = lock_local_iam_env();
    configure_integration_signing_env();
    seed_oauth_e2e_fixtures().await;
    let router = sdkwork_routes_iam_open_api::build_sdkwork_iam_open_api_router_from_env().await;
    let challenge = "z".repeat(43);
    let encoded_redirect = "https%3A%2F%2Fpartner.sdkwork.test%2Foauth%2Fcallback";

    // Trusted client + registered redirect + unsupported response_type: the
    // error must be delivered through the redirect URI, keeping the state.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/iam/v3/api/oauth/authorize?response_type=token&client_id={OAUTH_E2E_CLIENT_APP_ID}\
                     &redirect_uri={encoded_redirect}&scope=openid&state=state-bad-type\
                     &code_challenge={challenge}&code_challenge_method=S256"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("authorize error request");
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    let location = response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .expect("authorize error location")
        .to_owned();
    assert!(
        location.starts_with(OAUTH_E2E_REDIRECT_URI),
        "error must return to the registered redirect: {location}"
    );
    assert!(location.contains("error=invalid_request"), "{location}");
    assert!(location.contains("state=state-bad-type"), "{location}");

    // Unregistered redirect: no trusted destination, so the local problem body
    // keeps the RFC 6749 error instead of a generic 40002-only document.
    let response = router
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/iam/v3/api/oauth/authorize?response_type=code&client_id={OAUTH_E2E_CLIENT_APP_ID}\
                     &redirect_uri=https%3A%2F%2Fevil.example%2Fcallback&scope=openid&state=s\
                     &code_challenge={challenge}&code_challenge_method=S256"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("authorize unregistered redirect request");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = read_json(response).await;
    assert_eq!(body["error"], json!("invalid_request"), "{body}");
    assert!(
        body["error_description"]
            .as_str()
            .is_some_and(|value| !value.is_empty()),
        "{body}"
    );
    assert_eq!(body["code"], json!(40002), "{body}");
}

/// A valid authorization request redirects into the configured hosted login,
/// and the pending state it creates is what that login later completes.
#[tokio::test]
async fn oauth_authorize_redirects_into_the_configured_hosted_login() {
    let _env_guard = lock_local_iam_env();
    configure_integration_signing_env();
    std::env::set_var(
        "SDKWORK_IAM_LOGIN_BASE_URL",
        "https://platform.birdcoder.com/oauth",
    );
    seed_oauth_e2e_fixtures().await;
    let router = sdkwork_routes_iam_open_api::build_sdkwork_iam_open_api_router_from_env().await;
    let challenge = "z".repeat(43);

    let response = router
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/iam/v3/api/oauth/authorize?response_type=code&client_id={OAUTH_E2E_CLIENT_APP_ID}\
                     &redirect_uri=https%3A%2F%2Fpartner.sdkwork.test%2Foauth%2Fcallback\
                     &scope=openid+profile&state=state-ok\
                     &code_challenge={challenge}&code_challenge_method=S256"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("authorize request");
    let status = response.status();
    let location = response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    std::env::remove_var("SDKWORK_IAM_LOGIN_BASE_URL");

    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert!(
        location
            .starts_with("https://platform.birdcoder.com/oauth/login?oauthAuthorizationStateId="),
        "authorize must enter the configured OAuth login step: {location}"
    );
    assert!(
        location.contains("client_id="),
        "the login step must keep the relying party so its application login policy is resolved: {location}"
    );

    // The state id in that URL owns a real pending row for the login to finish.
    let state_id = location
        .split("oauthAuthorizationStateId=")
        .nth(1)
        .expect("authorization state id")
        .split('&')
        .next()
        .expect("authorization state id value")
        .to_owned();
    let pg = postgres_pool_for_tests().await;
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_oauth_authorization_state WHERE id = $1 AND status = 'pending'",
    )
    .bind(&state_id)
    .fetch_one(&pg)
    .await
    .expect("count pending authorization state");
    assert_eq!(pending, 1, "the hosted login needs a pending state row");
}

/// The OAuth login step never lands on the account surface.
///
/// A deployment that still points `SDKWORK_IAM_LOGIN_BASE_URL` at `/auth` (the
/// pre-split shape) is migrated to its `/oauth` sibling: `/auth/login` no longer
/// completes an OAuth authorization, so the browser would otherwise land on a
/// page that cannot hand the code back.
#[test]
fn legacy_account_surface_login_base_migrates_to_the_oauth_namespace() {
    let _env_guard = lock_local_iam_env();

    std::env::set_var(
        "SDKWORK_IAM_LOGIN_BASE_URL",
        "https://platform.birdcoder.com/auth/",
    );
    assert_eq!(
        oauth_login_base_url(),
        "https://platform.birdcoder.com/oauth",
    );

    std::env::set_var(
        "SDKWORK_IAM_LOGIN_BASE_URL",
        "https://platform.birdcoder.com/oauth",
    );
    assert_eq!(
        oauth_login_base_url(),
        "https://platform.birdcoder.com/oauth",
    );

    std::env::remove_var("SDKWORK_IAM_LOGIN_BASE_URL");
    assert_eq!(oauth_login_base_url(), "/oauth");
}
