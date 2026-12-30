//! PostgreSQL integration coverage for SDKWork IAM backend-api management routes.
//!
//! Run with `--test-threads 1` alongside other IAM backend integration tests.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use sdkwork_iam_bootstrap::rbac_scope::DataScope;
use sdkwork_iam_bootstrap::DEFAULT_IAM_TENANT_ID;
use sdkwork_routes_iam_backend_api::build_sdkwork_iam_backend_api_router_from_env;
use sdkwork_web_core::{
    ServerRequestId, WebApiSurface, WebAuthMode, WebLoginScope, WebRequestContext,
    WebRequestPrincipal, WebTransportFacts,
};
use serde_json::{json, Value};
use sqlx::{PgPool, Row};
use std::sync::{Mutex, MutexGuard, OnceLock};
use tower::ServiceExt;
use uuid::Uuid;

#[path = "unified_database_env.rs"]
mod unified_database_env;

#[path = "backend_postgres_bootstrap.rs"]
mod backend_postgres_bootstrap;

fn local_iam_env_lock() -> &'static Mutex<()> {
    static ENV_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    ENV_LOCK.get_or_init(|| Mutex::new(()))
}

fn lock_local_iam_env() -> MutexGuard<'static, ()> {
    local_iam_env_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn iam_postgres_url() -> Option<String> {
    unified_database_env::apply_workspace_postgres_env();
    std::env::var("SDKWORK_DATABASE_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

async fn connect_iam_postgres() -> PgPool {
    let database_url =
        iam_postgres_url().expect("IAM postgres URL must be configured for integration tests");
    sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("connect postgres for backend IAM integration tests")
}

#[tokio::test]
async fn backend_postgres_router_wires_database_pool_for_user_list() {
    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_router_wires_database_pool_for_user_list: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    let pg = connect_iam_postgres().await;
    sdkwork_iam_bootstrap::upsert_postgres_default_subject(&pg)
        .await
        .expect("seed default IAM tenant and organization");

    let router = build_sdkwork_iam_backend_api_router_from_env().await;
    let (status, body_text, _payload) =
        request_backend_route(router, Method::GET, "/backend/v3/api/iam/users", None).await;

    assert_ne!(
        StatusCode::SERVICE_UNAVAILABLE,
        status,
        "backend user list must not fail with missing postgres pool: {body_text}"
    );
    assert_eq!(
        StatusCode::UNAUTHORIZED,
        status,
        "backend user list must require authenticated principal when postgres is wired: {body_text}"
    );
    assert!(
        body_text.contains("\"code\":40101")
            || body_text.contains("40101")
            || body_text.contains("iam_principal_required")
            || body_text.contains("missing-credentials")
            || body_text.contains("Unauthorized")
            || body_text.contains("Authentication required")
            || body_text.contains("Access-Token JWT"),
        "backend user list must fail closed on missing principal: {body_text}"
    );
}

#[tokio::test]
async fn backend_postgres_user_list_query_reads_seeded_directory_rows() {
    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_user_list_query_reads_seeded_directory_rows: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    let pg = connect_iam_postgres().await;
    sdkwork_iam_bootstrap::upsert_postgres_default_subject(&pg)
        .await
        .expect("seed default IAM tenant and organization");

    let unique = Uuid::now_v7().to_string();
    let user_id = format!("iamu_{unique}");
    let username = format!("backend-integration-{unique}");

    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, email, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'active', 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
    )
    .bind(&user_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&username)
    .bind("Backend Integration User")
    .bind(format!("{username}@sdkwork-iam.test"))
    .execute(&pg)
    .await
    .expect("insert integration test user");

    let rows = sqlx::query(
        "SELECT id, tenant_id, username, display_name, email, phone, status \
         FROM iam_user \
         WHERE tenant_id = $1 AND COALESCE(is_deleted, 0) = 0 AND username = $2 \
         LIMIT 1",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&username)
    .fetch_all(&pg)
    .await
    .expect("query seeded backend user rows");

    assert_eq!(
        1,
        rows.len(),
        "seeded user must be readable through postgres directory query"
    );
    assert_eq!(user_id, rows[0].get::<String, _>("id"));

    let _ = sqlx::query("DELETE FROM iam_user WHERE id = $1")
        .bind(&user_id)
        .execute(&pg)
        .await;
}

#[tokio::test]
async fn backend_postgres_authenticated_user_list_roundtrip() {
    use backend_postgres_bootstrap::{
        configure_backend_integration_runtime_env, integration_access_credential_request_body,
        seed_backend_integration_bootstrap_owner, INTEGRATION_BOOTSTRAP_EMAIL,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_authenticated_user_list_roundtrip: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();

    let pg = connect_iam_postgres().await;
    let seeded_user_id = seed_backend_integration_bootstrap_owner(&pg).await;

    let router = build_sdkwork_iam_backend_api_router_from_env().await;
    let credential_body = integration_access_credential_request_body();
    let (credential_status, credential_text, credential_payload) = request_backend_route(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/access_credentials",
        Some(&credential_body),
    )
    .await;

    assert_eq!(
        StatusCode::OK,
        credential_status,
        "bootstrap access credential issuance must succeed: {credential_text}"
    );
    let access_token = credential_payload["data"]["accessToken"]
        .as_str()
        .or_else(|| credential_payload["data"]["accessCredential"].as_str())
        .expect("access credential response must include accessToken");
    let auth_token = credential_payload["data"]["authToken"]
        .as_str()
        .expect("access credential response must include authToken");

    let response = router
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/backend/v3/api/iam/users")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {auth_token}"))
                .header("access-token", access_token)
                .body(Body::from(String::new()))
                .unwrap(),
        )
        .await
        .unwrap();
    let list_status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let list_text = String::from_utf8(bytes.to_vec()).unwrap();
    let list_payload = serde_json::from_str(&list_text).unwrap_or(Value::Null);

    assert_eq!(
        StatusCode::OK,
        list_status,
        "authenticated backend user list must succeed: {list_text}"
    );
    assert_eq!(
        list_payload["code"], 0,
        "authenticated backend user list must return appbase success envelope: {list_text}"
    );

    let items = list_payload["data"]["items"]
        .as_array()
        .expect("authenticated backend user list must return page items");

    assert!(
        items.iter().any(|item| {
            item["id"].as_str() == Some(seeded_user_id.as_str())
                || item["email"].as_str() == Some(INTEGRATION_BOOTSTRAP_EMAIL)
        }),
        "authenticated backend user list must include seeded bootstrap owner: {list_text}"
    );
}

#[tokio::test]
async fn backend_postgres_group_authorization_changes_advance_epoch() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_group_authorization_changes_advance_epoch: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;
    let router = build_backend_integration_business_router().await;
    let unique = Uuid::now_v7().simple().to_string();
    let group_id = format!("iamg_epoch_{unique}");
    let member_id = format!("iamgrpm_epoch_{unique}");
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO iam_group (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Authorization epoch group', 'active', $4, $4)",
    )
    .bind(&group_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("seed authorization epoch group");
    sqlx::query(
        "INSERT INTO iam_group_member \
            (id, tenant_id, group_id, principal_kind, principal_id, status, joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, 'user', '1', 'active', $4, $4, $4)",
    )
    .bind(&member_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&group_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("seed authorization epoch group member");
    let epoch = || async {
        sqlx::query_scalar::<_, i64>("SELECT epoch FROM iam_authz_epoch WHERE id = 1")
            .fetch_one(&pg)
            .await
            .expect("read authorization epoch")
    };
    let before_patch = epoch().await;
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/groups/{group_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(r#"{"name":"Updated authorization epoch group"}"#),
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(epoch().await, before_patch + 1);
    let before_delete = epoch().await;
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/groups/{group_id}/members/{member_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::NO_CONTENT, status, "{text}");
    assert_eq!(epoch().await, before_delete + 1);
    sqlx::query("DELETE FROM iam_group_member WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&member_id)
        .execute(&pg)
        .await
        .expect("clean group member epoch fixture");
    sqlx::query("DELETE FROM iam_group WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&group_id)
        .execute(&pg)
        .await
        .expect("clean group epoch fixture");
}

#[tokio::test]
async fn backend_postgres_principal_lifecycle_revokes_active_role_bindings() {
    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_principal_lifecycle_revokes_active_role_bindings: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    let pg = connect_iam_postgres().await;
    let unique = Uuid::now_v7().simple().to_string();
    let role_id = format!("iamr_lifecycle_{unique}");
    let user_id = format!("iamu_lifecycle_{unique}");
    let membership_id = format!("iamom_lifecycle_{unique}");
    let group_id = format!("iamg_lifecycle_{unique}");
    let account_id = format!("iamsa_lifecycle_{unique}");
    let binding_ids = [
        format!("iamrb_user_lifecycle_{unique}"),
        format!("iamrb_membership_lifecycle_{unique}"),
        format!("iamrb_group_lifecycle_{unique}"),
        format!("iamrb_account_lifecycle_{unique}"),
    ];
    let now = chrono::Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Principal lifecycle role', 'active', $3, $3)",
    )
    .bind(&role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert principal lifecycle role");
    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Principal lifecycle user', 'active', 0, $3, $3)",
    )
    .bind(&user_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert principal lifecycle user");
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'active', $5, $5, $5)",
    )
    .bind(&membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(sdkwork_iam_bootstrap::DEFAULT_IAM_ORGANIZATION_ID)
    .bind(&user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert principal lifecycle membership");
    sqlx::query(
        "INSERT INTO iam_group (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Principal lifecycle group', 'active', $3, $3)",
    )
    .bind(&group_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert principal lifecycle group");
    sqlx::query(
        "INSERT INTO iam_service_account (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Principal lifecycle account', 'active', $3, $3)",
    )
    .bind(&account_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert principal lifecycle service account");

    for (binding_id, principal_kind, principal_id) in [
        (&binding_ids[0], "user", &user_id),
        (&binding_ids[1], "organization_membership", &membership_id),
        (&binding_ids[2], "group", &group_id),
        (&binding_ids[3], "service_account", &account_id),
    ] {
        sqlx::query(
            "INSERT INTO iam_role_binding \
                (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
                 scope_kind, scope_id, effect, status, created_at, updated_at) \
             VALUES ($1, $2, '0', $3, $4, $5, 'tenant', '0', 'allow', 'active', $6, $6)",
        )
        .bind(binding_id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_id)
        .bind(principal_kind)
        .bind(principal_id)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert principal lifecycle role binding");
    }

    let binding_status = |binding_id: &String| {
        let pg = &pg;
        let binding_id = binding_id.clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2",
            )
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(binding_id)
            .fetch_one(pg)
            .await
            .expect("read principal lifecycle binding")
        }
    };
    for (binding_id, update_sql, id) in [
        (
            &binding_ids[2],
            "UPDATE iam_group SET status = 'disabled' WHERE id = $1",
            &group_id,
        ),
        (
            &binding_ids[3],
            "UPDATE iam_service_account SET status = 'disabled' WHERE id = $1",
            &account_id,
        ),
        (
            &binding_ids[1],
            "UPDATE iam_organization_membership SET status = 'disabled' WHERE id = $1",
            &membership_id,
        ),
    ] {
        sqlx::query(update_sql)
            .bind(id)
            .execute(&pg)
            .await
            .expect("disable lifecycle principal");
        assert_eq!(binding_status(binding_id).await, "revoked");
    }
    assert_eq!(binding_status(&binding_ids[0]).await, "active");
    sqlx::query("UPDATE iam_user SET status = 'disabled' WHERE id = $1")
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("disable lifecycle user");
    assert_eq!(binding_status(&binding_ids[0]).await, "revoked");
    assert_eq!(binding_status(&binding_ids[1]).await, "revoked");

    for binding_id in &binding_ids {
        sqlx::query("DELETE FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(binding_id)
            .execute(&pg)
            .await
            .expect("clean principal lifecycle binding");
    }
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&membership_id)
        .execute(&pg)
        .await
        .expect("clean principal lifecycle membership");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean principal lifecycle user");
    sqlx::query("DELETE FROM iam_group WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&group_id)
        .execute(&pg)
        .await
        .expect("clean principal lifecycle group");
    sqlx::query("DELETE FROM iam_service_account WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&account_id)
        .execute(&pg)
        .await
        .expect("clean principal lifecycle service account");
    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_id)
        .execute(&pg)
        .await
        .expect("clean principal lifecycle role");
}

#[tokio::test]
async fn backend_postgres_scope_lifecycle_revokes_bindings_sessions_and_oauth_grants() {
    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_scope_lifecycle_revokes_bindings_sessions_and_oauth_grants: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    let pg = connect_iam_postgres().await;
    sdkwork_iam_bootstrap::upsert_postgres_default_subject(&pg)
        .await
        .expect("seed default IAM subject");
    let unique = Uuid::now_v7().simple().to_string();
    let organization_id = format!("iamorg_scope_{unique}");
    let department_id = format!("iamdept_scope_{unique}");
    let child_department_id = format!("iamdept_child_{unique}");
    let user_id = format!("iamu_scope_{unique}");
    let membership_id = format!("iamom_scope_{unique}");
    let role_id = format!("iamr_scope_{unique}");
    let session_id = format!("iams_scope_{unique}");
    let grant_id = format!("iamog_scope_{unique}");
    let binding_ids = [
        format!("iamrb_org_scope_{unique}"),
        format!("iamrb_dept_scope_{unique}"),
        format!("iamrb_child_scope_{unique}"),
    ];
    let now = chrono::Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO iam_organization \
            (id, tenant_id, code, name, organization_kind, tenant_boundary_kind, \
             data_boundary_kind, verification_status, path, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Scope lifecycle organization', 'company', 'tenant', \
                 'organization', 'verified', '/scope', 'active', $3, $3)",
    )
    .bind(&organization_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert scope lifecycle organization");
    for (id, parent_id, code) in [
        (&department_id, None::<&str>, "root"),
        (&child_department_id, Some(department_id.as_str()), "child"),
    ] {
        sqlx::query(
            "INSERT INTO iam_department \
                (id, tenant_id, organization_id, parent_department_id, code, name, \
                 department_kind, path, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $5, 'standard', $6, 'active', $7, $7)",
        )
        .bind(id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&organization_id)
        .bind(parent_id)
        .bind(code)
        .bind(if parent_id.is_some() {
            "/scope/root/child"
        } else {
            "/scope/root"
        })
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert scope lifecycle department");
    }
    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Scope lifecycle user', 'active', 0, $3, $3)",
    )
    .bind(&user_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert scope lifecycle user");
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'employee', 1, 'active', $5, $5, $5)",
    )
    .bind(&membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_id)
    .bind(&user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert scope lifecycle membership");
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Scope lifecycle role', 'active', $3, $3)",
    )
    .bind(&role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert scope lifecycle role");
    for (binding_id, scope_kind, scope_id) in [
        (&binding_ids[0], "organization", &organization_id),
        (&binding_ids[1], "department", &department_id),
        (&binding_ids[2], "department", &child_department_id),
    ] {
        sqlx::query(
            "INSERT INTO iam_role_binding \
                (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
                 scope_kind, scope_id, effect, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'organization_membership', $5, $6, $7, \
                     'allow', 'active', $8, $8)",
        )
        .bind(binding_id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&organization_id)
        .bind(&role_id)
        .bind(&membership_id)
        .bind(scope_kind)
        .bind(scope_id)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert scope lifecycle binding");
    }
    sqlx::query(
        "INSERT INTO iam_session \
            (id, tenant_id, organization_id, login_scope, user_id, principal_kind, principal_id, \
             app_id, environment, \
             deployment_mode, auth_level, auth_token_hash, auth_token_kid, access_token_hash, \
             access_token_kid, sharding_key, sharding_strategy, data_scope_json, \
             permission_scope_json, expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, 'ORGANIZATION', $4, 'user', $4, 'scope-app', 'development', 'local', \
                 'password', 'scope-auth', 'scope-kid', 'scope-access', 'scope-kid', \
                 $2, 'tenant', '[]', '[]', '2999-01-01T00:00:00Z', $5, $5)",
    )
    .bind(&session_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_id)
    .bind(&user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert scope lifecycle session");
    sqlx::query(
        "INSERT INTO iam_oauth_grant \
            (id, uuid, tenant_id, organization_id, grant_owner_kind, user_id, provider_code, \
             integration_id, oauth_client_id, flow_kind, authorized_scopes_json, \
             access_token_hash, token_expires_at, issued_at, status, created_at, updated_at) \
         VALUES ($1, $1, $2, $3, 'user', $4, 'sdkwork', 'scope-integration', \
                 'scope-client', 'authorization_code', '[\"openid\"]', 'scope-token', \
                 '2999-01-01T00:00:00Z', $5, 'active', $5, $5)",
    )
    .bind(&grant_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_id)
    .bind(&user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert scope lifecycle OAuth grant");

    let epoch_before: i64 = sqlx::query_scalar("SELECT epoch FROM iam_authz_epoch WHERE id = 1")
        .fetch_one(&pg)
        .await
        .expect("read epoch before scope disablement");
    sqlx::query("UPDATE iam_department SET status = 'disabled' WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&department_id)
        .execute(&pg)
        .await
        .expect("disable root department");
    for binding_id in [&binding_ids[1], &binding_ids[2]] {
        let status: String = sqlx::query_scalar(
            "SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2",
        )
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(binding_id)
        .fetch_one(&pg)
        .await
        .expect("read department binding after disablement");
        assert_eq!(status, "revoked");
    }
    let organization_binding: String =
        sqlx::query_scalar("SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&binding_ids[0])
            .fetch_one(&pg)
            .await
            .expect("read organization binding after department disablement");
    assert_eq!(organization_binding, "active");

    sqlx::query("UPDATE iam_organization SET status = 'disabled' WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&organization_id)
        .execute(&pg)
        .await
        .expect("disable organization");
    let organization_binding: String =
        sqlx::query_scalar("SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&binding_ids[0])
            .fetch_one(&pg)
            .await
            .expect("read organization binding after disablement");
    assert_eq!(organization_binding, "revoked");
    let revoked_session: Option<String> =
        sqlx::query_scalar("SELECT revoked_at FROM iam_session WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&session_id)
            .fetch_one(&pg)
            .await
            .expect("read session after organization disablement");
    assert!(revoked_session.is_some());
    let grant_status: String =
        sqlx::query_scalar("SELECT status FROM iam_oauth_grant WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&grant_id)
            .fetch_one(&pg)
            .await
            .expect("read OAuth grant after organization disablement");
    assert_eq!(grant_status, "revoked");
    let epoch_after: i64 = sqlx::query_scalar("SELECT epoch FROM iam_authz_epoch WHERE id = 1")
        .fetch_one(&pg)
        .await
        .expect("read epoch after scope disablement");
    assert!(epoch_after > epoch_before);

    for binding_id in &binding_ids {
        sqlx::query("DELETE FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(binding_id)
            .execute(&pg)
            .await
            .expect("clean scope lifecycle binding");
    }
    sqlx::query("DELETE FROM iam_oauth_grant WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&grant_id)
        .execute(&pg)
        .await
        .expect("clean scope lifecycle grant");
    sqlx::query("DELETE FROM iam_session WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&session_id)
        .execute(&pg)
        .await
        .expect("clean scope lifecycle session");
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&membership_id)
        .execute(&pg)
        .await
        .expect("clean scope lifecycle membership");
    sqlx::query("DELETE FROM iam_department WHERE tenant_id = $1 AND organization_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&organization_id)
        .execute(&pg)
        .await
        .expect("clean scope lifecycle departments");
    sqlx::query("DELETE FROM iam_organization WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&organization_id)
        .execute(&pg)
        .await
        .expect("clean scope lifecycle organization");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean scope lifecycle user");
    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_id)
        .execute(&pg)
        .await
        .expect("clean scope lifecycle role");
}

#[tokio::test]
async fn backend_postgres_target_data_scope_is_tenant_and_organization_isolated() {
    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_target_data_scope_is_tenant_and_organization_isolated: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    let pg = connect_iam_postgres().await;
    sdkwork_iam_bootstrap::upsert_postgres_default_subject(&pg)
        .await
        .expect("seed default IAM subject");
    let unique = Uuid::now_v7().simple().to_string();
    let organization_ids = [
        format!("iamorg_data_a_{unique}"),
        format!("iamorg_data_b_{unique}"),
    ];
    let department_id = format!("iamdept_data_{unique}");
    let user_id = format!("iamu_data_{unique}");
    let membership_id = format!("iamom_data_{unique}");
    let assignment_id = format!("iamda_data_{unique}");
    let role_id = format!("iamr_data_{unique}");
    let permission_id = format!("iamp_data_{unique}");
    let permission_code = format!("iam.memberships.read.data.{unique}");
    let role_permission_id = format!("iamrp_data_{unique}");
    let binding_id = format!("iamrb_data_{unique}");
    let now = chrono::Utc::now().to_rfc3339();

    for organization_id in &organization_ids {
        sqlx::query(
            "INSERT INTO iam_organization \
                (id, tenant_id, code, name, organization_kind, tenant_boundary_kind, \
                 data_boundary_kind, verification_status, path, status, created_at, updated_at) \
             VALUES ($1, $2, $1, 'Data scope organization', 'company', 'tenant', \
                     'organization', 'verified', '/data-scope', 'active', $3, $3)",
        )
        .bind(organization_id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert data scope organization");
    }
    sqlx::query(
        "INSERT INTO iam_department \
            (id, tenant_id, organization_id, parent_department_id, code, name, \
             department_kind, path, status, created_at, updated_at) \
         VALUES ($1, $2, $3, NULL, 'root', 'Data scope department', 'standard', \
                 '/data-scope/root', 'active', $4, $4)",
    )
    .bind(&department_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_ids[0])
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert data scope department");
    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Data scope user', 'active', 0, $3, $3)",
    )
    .bind(&user_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert data scope user");
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'employee', 1, 'active', $5, $5, $5)",
    )
    .bind(&membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_ids[0])
    .bind(&user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert data scope membership");
    sqlx::query(
        "INSERT INTO iam_permission (id, code, name, resource, action, created_at) \
         VALUES ($1, $2, 'Data scope permission', 'iam.memberships', 'read', $3)",
    )
    .bind(&permission_id)
    .bind(&permission_code)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert data scope permission");
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Data scope role', 'active', $3, $3)",
    )
    .bind(&role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert data scope role");
    sqlx::query(
        "INSERT INTO iam_role_permission (id, tenant_id, role_id, permission_id, created_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(&role_permission_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&role_id)
    .bind(&permission_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert data scope role permission");
    sqlx::query(
        "INSERT INTO iam_role_binding \
            (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
             scope_kind, scope_id, effect, data_scope_kind, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'organization_membership', $5, 'organization', $3, \
                 'allow', 'scope', 'active', $6, $6)",
    )
    .bind(&binding_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_ids[0])
    .bind(&role_id)
    .bind(&membership_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert data scope binding");

    async fn data_scope_for(
        pg: &PgPool,
        user_id: &str,
        permission_code: &str,
        target_organization_id: &str,
    ) -> DataScope {
        sdkwork_iam_bootstrap::rbac_scope::resolve_principal_data_scope(
            pg,
            DEFAULT_IAM_TENANT_ID,
            user_id,
            permission_code,
            target_organization_id,
        )
        .await
        .expect("resolve target data scope")
    }
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[0]).await,
        DataScope::Organization
    );
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[1]).await,
        DataScope::SelfOnly
    );

    sqlx::query(
        "UPDATE iam_role_binding SET principal_kind = 'user', principal_id = $2 WHERE id = $1",
    )
    .bind(&binding_id)
    .bind(&user_id)
    .execute(&pg)
    .await
    .expect("switch binding to direct user");
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[0]).await,
        DataScope::Organization
    );
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[1]).await,
        DataScope::SelfOnly
    );

    sqlx::query(
        "UPDATE iam_role_binding SET scope_kind = 'department', scope_id = $2, data_scope_kind = 'department' WHERE id = $1",
    )
    .bind(&binding_id)
    .bind(&department_id)
    .execute(&pg)
    .await
    .expect("narrow binding to department");
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[0]).await,
        DataScope::SelfOnly,
        "a department binding without an active assignment must fail closed"
    );
    sqlx::query(
        "INSERT INTO iam_department_assignment \
            (id, tenant_id, organization_id, organization_membership_id, department_id, \
             user_id, assignment_kind, is_primary, effective_from, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'primary', 1, $7, 'active', $7, $7)",
    )
    .bind(&assignment_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_ids[0])
    .bind(&membership_id)
    .bind(&department_id)
    .bind(&user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("assign user to bound department");
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[0]).await,
        DataScope::Department
    );
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[1]).await,
        DataScope::SelfOnly
    );

    sqlx::query(
        "UPDATE iam_role_binding SET data_scope_kind = 'department_and_children' WHERE id = $1",
    )
    .bind(&binding_id)
    .execute(&pg)
    .await
    .expect("include department descendants");
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[0]).await,
        DataScope::DepartmentAndChildren
    );

    sqlx::query("UPDATE iam_department_assignment SET status = 'inactive' WHERE id = $1")
        .bind(&assignment_id)
        .execute(&pg)
        .await
        .expect("deactivate bound department assignment");
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[0]).await,
        DataScope::SelfOnly
    );
    sqlx::query("UPDATE iam_department_assignment SET status = 'active' WHERE id = $1")
        .bind(&assignment_id)
        .execute(&pg)
        .await
        .expect("reactivate bound department assignment");

    sqlx::query("UPDATE iam_role_binding SET data_scope_kind = 'self' WHERE id = $1")
        .bind(&binding_id)
        .execute(&pg)
        .await
        .expect("narrow binding to self");
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[0]).await,
        DataScope::SelfOnly
    );

    sqlx::query(
        "UPDATE iam_role_binding \
         SET scope_kind = 'tenant', scope_id = '0', organization_id = '0', data_scope_kind = 'scope' \
         WHERE id = $1",
    )
    .bind(&binding_id)
    .execute(&pg)
    .await
    .expect("widen binding to tenant");
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[1]).await,
        DataScope::Tenant
    );

    sqlx::query(
        "UPDATE iam_role_binding \
         SET principal_kind = 'organization_membership', principal_id = $2, \
             organization_id = $3, scope_kind = 'organization', scope_id = $3 \
         WHERE id = $1",
    )
    .bind(&binding_id)
    .bind(&membership_id)
    .bind(&organization_ids[0])
    .execute(&pg)
    .await
    .expect("restore organization membership binding");
    sqlx::query("UPDATE iam_organization_membership SET status = 'disabled' WHERE id = $1")
        .bind(&membership_id)
        .execute(&pg)
        .await
        .expect("disable data scope membership");
    assert_eq!(
        data_scope_for(&pg, &user_id, &permission_code, &organization_ids[0]).await,
        DataScope::SelfOnly
    );

    sqlx::query("DELETE FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&binding_id)
        .execute(&pg)
        .await
        .expect("clean data scope binding");
    sqlx::query("DELETE FROM iam_role_permission WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_permission_id)
        .execute(&pg)
        .await
        .expect("clean data scope role permission");
    sqlx::query("DELETE FROM iam_department_assignment WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&assignment_id)
        .execute(&pg)
        .await
        .expect("clean data scope department assignment");
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&membership_id)
        .execute(&pg)
        .await
        .expect("clean data scope membership");
    sqlx::query("DELETE FROM iam_department WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&department_id)
        .execute(&pg)
        .await
        .expect("clean data scope department");
    for organization_id in &organization_ids {
        sqlx::query("DELETE FROM iam_organization WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(organization_id)
            .execute(&pg)
            .await
            .expect("clean data scope organization");
    }
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean data scope user");
    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_id)
        .execute(&pg)
        .await
        .expect("clean data scope role");
    sqlx::query("DELETE FROM iam_permission WHERE id = $1")
        .bind(&permission_id)
        .execute(&pg)
        .await
        .expect("clean data scope permission");
}

#[tokio::test]
async fn backend_postgres_role_binding_crud_enforces_patch_contract_and_audits() {
    use backend_postgres_bootstrap::{
        configure_backend_integration_runtime_env, integration_access_credential_request_body,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };
    use sdkwork_iam_bootstrap::{standard_role_id, DEFAULT_IAM_ORGANIZATION_ID};

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_role_binding_crud_enforces_patch_contract_and_audits: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    let owner_id = seed_backend_integration_bootstrap_owner(&pg).await;
    let router = build_sdkwork_iam_backend_api_router_from_env().await;
    let credential_body = integration_access_credential_request_body();
    let (credential_status, credential_text, credential_payload) = request_backend_route(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/access_credentials",
        Some(&credential_body),
    )
    .await;
    assert_eq!(StatusCode::OK, credential_status, "{credential_text}");
    let auth_token = credential_payload["data"]["authToken"]
        .as_str()
        .expect("auth token")
        .to_owned();
    let access_token = credential_payload["data"]["accessToken"]
        .as_str()
        .expect("access token")
        .to_owned();

    let membership_id = format!("iamom_owner_{owner_id}");
    let inactive_user_id = format!("iamu_inactive_binding_{}", Uuid::now_v7());
    let inactive_membership_id = format!("iamom_inactive_binding_{}", Uuid::now_v7());
    let role_id = standard_role_id(DEFAULT_IAM_TENANT_ID, "org_admin");
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Inactive Membership Binding Fixture', 'active', 0, $3, $3)",
    )
    .bind(&inactive_user_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert inactive membership binding user fixture");
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'inactive', $5, $5, $5)",
    )
    .bind(&inactive_membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&inactive_user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert inactive membership binding fixture");
    let create_body = serde_json::json!({
        "roleId": role_id,
        "principalKind": "organization_membership",
        "principalId": membership_id,
        "scopeKind": "organization",
        "scopeId": INTEGRATION_ORGANIZATION_ID,
        "effect": "allow",
        "dataScopeKind": "scope",
        "effectiveFrom": "2026-01-01T00:00:00Z",
        "effectiveTo": "2027-01-01T00:00:00Z"
    })
    .to_string();
    let invalid_scope_body = serde_json::json!({
        "roleId": role_id,
        "principalKind": "organization_membership",
        "principalId": membership_id,
        "scopeKind": "tenant",
        "scopeId": "0",
        "effect": "deny"
    })
    .to_string();
    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        &auth_token,
        &access_token,
        Some(&invalid_scope_body),
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");

    let (status, text, payload, _) = authenticated_backend_request(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        &auth_token,
        &access_token,
        Some(&create_body),
    )
    .await;
    assert_eq!(
        StatusCode::CREATED,
        status,
        "create must return 201: {text}"
    );
    assert_eq!(payload["code"], 0, "{text}");
    let binding_id = payload["data"]["item"]["id"]
        .as_str()
        .expect("created binding id")
        .to_owned();
    assert_eq!(payload["data"]["item"]["roleId"], role_id);
    assert!(payload["data"].get("items").is_none());

    let inactive_binding_body = serde_json::json!({
        "roleId": role_id,
        "principalKind": "organization_membership",
        "principalId": inactive_membership_id,
        "scopeKind": "organization",
        "scopeId": INTEGRATION_ORGANIZATION_ID,
        "effect": "deny"
    })
    .to_string();
    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        &auth_token,
        &access_token,
        Some(&inactive_binding_body),
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        status,
        "inactive memberships must not receive new role bindings: {text}"
    );

    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
        &auth_token,
        &access_token,
        Some("{}"),
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");

    let invalid_window = serde_json::json!({
        "effectiveFrom": "2027-02-01T00:00:00Z",
        "effectiveTo": "2027-01-01T00:00:00Z"
    })
    .to_string();
    let (status, text, payload, content_type) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
        &auth_token,
        &access_token,
        Some(&invalid_window),
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    assert_eq!(content_type.as_deref(), Some("application/problem+json"));
    assert!(payload["code"].as_i64().unwrap_or_default() > 0);

    let update_body = serde_json::json!({
        "effect": "deny",
        "dataScopeKind": "self",
        "effectiveFrom": null,
        "effectiveTo": null
    })
    .to_string();
    let (status, text, payload, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
        &auth_token,
        &access_token,
        Some(&update_body),
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(payload["data"]["item"]["effect"], "deny");
    assert_eq!(payload["data"]["item"]["id"], binding_id);
    assert_eq!(payload["data"]["item"]["tenantId"], DEFAULT_IAM_TENANT_ID);
    assert_eq!(
        payload["data"]["item"]["organizationId"],
        INTEGRATION_ORGANIZATION_ID
    );
    assert_eq!(payload["data"]["item"]["status"], "active");
    assert_eq!(payload["data"]["item"]["dataScopeKind"], "self");
    assert!(payload["data"]["item"]["effectiveFrom"].is_null());
    assert!(payload["data"]["item"]["effectiveTo"].is_null());
    assert_eq!(payload["data"]["item"]["roleId"], role_id);

    // The deny patch above targeted the operator's own membership binding;
    // sessions re-resolve scopes per request, so restore it before the
    // remaining authenticated patches in this scenario.
    sqlx::query("UPDATE iam_role_binding SET effect = 'allow' WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&binding_id)
        .execute(&pg)
        .await
        .expect("restore operator binding effect for remaining patches");

    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
        &auth_token,
        &access_token,
        Some(&serde_json::json!({ "principalId": inactive_membership_id }).to_string()),
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        status,
        "active bindings must not be reassigned to inactive memberships: {text}"
    );
    let unchanged_principal: String = sqlx::query_scalar(
        "SELECT principal_id FROM iam_role_binding WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&binding_id)
    .fetch_one(&pg)
    .await
    .expect("read binding after rejected inactive membership assignment");
    assert_eq!(unchanged_principal, membership_id);

    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
        &auth_token,
        &access_token,
        Some(r#"{"scopeKind":"tenant","scopeId":"iamorg-1"}"#),
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");

    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
        &auth_token,
        &access_token,
        Some(r#"{"roleId":"role-immutable"}"#),
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");

    // Organization-scoped callers cannot create or promote a tenant-wide grant.
    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
        &auth_token,
        &access_token,
        Some(r#"{"scopeKind":"tenant","scopeId":"0"}"#),
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    let unchanged_scope: String = sqlx::query_scalar(
        "SELECT scope_kind FROM iam_role_binding WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&binding_id)
    .fetch_one(&pg)
    .await
    .expect("read binding after rejected tenant scope update");
    assert_eq!(unchanged_scope, "organization");

    // Another organization's active binding is indistinguishable from a
    // missing row for this organization-scoped caller.
    let foreign_binding_id = format!("iamrb-foreign-{}", Uuid::now_v7());
    let foreign_membership_id = format!("iamom-foreign-{}", Uuid::now_v7());
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'active', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
    )
    .bind(&foreign_membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(&owner_id)
    .execute(&pg)
    .await
    .expect("seed foreign organization membership fixture");
    sqlx::query(
        "INSERT INTO iam_role_binding \
         (id, tenant_id, organization_id, role_id, principal_kind, principal_id, scope_kind, scope_id, \
          effect, data_scope_kind, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'organization_membership', $5, 'organization', $3, 'deny', 'scope', \
                 'active', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
    )
    .bind(&foreign_binding_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(&role_id)
    .bind(&foreign_membership_id)
    .execute(&pg)
    .await
    .expect("seed foreign organization role binding");
    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{foreign_binding_id}"),
        &auth_token,
        &access_token,
        Some(r#"{"effect":"allow"}"#),
    )
    .await;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");

    // SoD is evaluated against the merged final allow binding.
    let auditor_role_id = standard_role_id(DEFAULT_IAM_TENANT_ID, "org_auditor");
    let auditor_body = serde_json::json!({
        "roleId": auditor_role_id,
        "principalKind": "user",
        "principalId": owner_id,
        "scopeKind": "organization",
        "scopeId": INTEGRATION_ORGANIZATION_ID,
        "effect": "deny"
    })
    .to_string();
    let (status, text, auditor_payload, _) = authenticated_backend_request(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        &auth_token,
        &access_token,
        Some(&auditor_body),
    )
    .await;
    assert_eq!(StatusCode::CREATED, status, "{text}");
    let auditor_binding_id = auditor_payload["data"]["item"]["id"]
        .as_str()
        .expect("auditor binding id")
        .to_owned();
    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{auditor_binding_id}"),
        &auth_token,
        &access_token,
        Some(r#"{"effect":"allow"}"#),
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        status,
        "SoD must block final allow: {text}"
    );

    // Assigner scope is likewise rechecked when a denied binding becomes an
    // allow. This custom role carries a permission outside org_admin's scope.
    let unique = Uuid::now_v7().to_string();
    let custom_role_id = format!("role-assigner-{unique}");
    let custom_permission_id = format!("perm-assigner-{unique}");
    let custom_permission_code = format!("system.settings.write.{unique}");
    let custom_binding_id = format!("iamrb-assigner-{unique}");
    sqlx::query(
        "INSERT INTO iam_permission (id, code, name, resource, action, created_at) \
         VALUES ($1, $2, 'Assignee scope test', 'system.settings', 'write', CURRENT_TIMESTAMP)",
    )
    .bind(&custom_permission_id)
    .bind(&custom_permission_code)
    .execute(&pg)
    .await
    .expect("seed custom permission");
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Assignee scope test', 'active', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
    )
    .bind(&custom_role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(format!("assigner_scope_{unique}"))
    .execute(&pg)
    .await
    .expect("seed custom role");
    sqlx::query(
        "INSERT INTO iam_role_permission (id, tenant_id, role_id, permission_id, created_at) \
         VALUES ($1, $2, $3, $4, CURRENT_TIMESTAMP)",
    )
    .bind(format!("rp-assigner-{unique}"))
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&custom_role_id)
    .bind(&custom_permission_id)
    .execute(&pg)
    .await
    .expect("seed custom role permission");
    sqlx::query(
        "INSERT INTO iam_role_binding \
         (id, tenant_id, organization_id, role_id, principal_kind, principal_id, scope_kind, scope_id, \
          effect, data_scope_kind, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'user', $5, 'organization', $3, 'deny', 'scope', \
                 'active', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
    )
    .bind(&custom_binding_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&custom_role_id)
    .bind(&owner_id)
    .execute(&pg)
    .await
    .expect("seed custom denied binding");
    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{custom_binding_id}"),
        &auth_token,
        &access_token,
        Some(r#"{"effect":"allow"}"#),
    )
    .await;
    assert_eq!(
        StatusCode::FORBIDDEN,
        status,
        "assigner scope must block final allow: {text}"
    );

    let delete_response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/backend/v3/api/iam/role_bindings/{binding_id}"))
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {auth_token}"))
                .header("access-token", &access_token)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let delete_status = delete_response.status();
    let delete_bytes = delete_response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    assert_eq!(StatusCode::NO_CONTENT, delete_status);
    assert!(
        delete_bytes.is_empty(),
        "delete must not return a JSON body"
    );
    let revoked: String =
        sqlx::query_scalar("SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&binding_id)
            .fetch_one(&pg)
            .await
            .expect("read revoked role binding");
    assert_eq!(revoked, "revoked");

    let (status, text, restored_payload, _) = authenticated_backend_request(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        &auth_token,
        &access_token,
        Some(&create_body),
    )
    .await;
    assert_eq!(StatusCode::CREATED, status, "{text}");
    assert_eq!(restored_payload["data"]["item"]["id"], binding_id);
    assert_eq!(restored_payload["data"]["item"]["status"], "active");

    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        &auth_token,
        &access_token,
        Some(&create_body),
    )
    .await;
    assert_eq!(StatusCode::CONFLICT, status, "{text}");

    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
        &auth_token,
        &access_token,
        None,
    )
    .await;
    assert_eq!(StatusCode::NO_CONTENT, status, "{text}");

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_audit_event \
         WHERE tenant_id = $1 AND action = 'iam_role_binding.update' AND resource_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&binding_id)
    .fetch_one(&pg)
    .await
    .expect("count role binding update audit events");
    assert!(audit_count >= 1);

    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        &auth_token,
        &access_token,
        Some(&create_body),
    )
    .await;
    assert_eq!(StatusCode::CREATED, status, "{text}");

    // Role disable/re-enable lifecycle runs on a custom role: standard
    // roles are platform-managed, so their status cannot be toggled here.
    // Disabling revokes live bindings; re-enabling does not resurrect them.
    let lifecycle_role_id = format!("iamr-lifecycle-{}", Uuid::now_v7());
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Lifecycle Role Fixture', 'active', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
    )
    .bind(&lifecycle_role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .execute(&pg)
    .await
    .expect("insert lifecycle role fixture");
    let lifecycle_body = serde_json::json!({
        "roleId": lifecycle_role_id,
        "principalKind": "organization_membership",
        "principalId": membership_id,
        "scopeKind": "organization",
        "scopeId": INTEGRATION_ORGANIZATION_ID,
        "effect": "allow",
        "dataScopeKind": "scope"
    })
    .to_string();
    let (status, text, lifecycle_payload, _) = authenticated_backend_request(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        &auth_token,
        &access_token,
        Some(&lifecycle_body),
    )
    .await;
    assert_eq!(StatusCode::CREATED, status, "{text}");
    let lifecycle_binding_id = lifecycle_payload["data"]["item"]["id"]
        .as_str()
        .expect("lifecycle binding id")
        .to_owned();
    for status in ["disabled", "active"] {
        let (patch_status, patch_text, _, _) = backend_request_with_context(
            router.clone(),
            Method::PATCH,
            &format!("/backend/v3/api/iam/roles/{lifecycle_role_id}"),
            Some(INTEGRATION_ORGANIZATION_ID),
            Some(&json!({ "status": status }).to_string()),
        )
        .await;
        assert_eq!(StatusCode::OK, patch_status, "{patch_text}");
    }
    let binding_status_after_reenable: String =
        sqlx::query_scalar("SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&lifecycle_binding_id)
            .fetch_one(&pg)
            .await
            .expect("read binding after role disable and re-enable");
    assert_eq!(binding_status_after_reenable, "revoked");
    sqlx::query("DELETE FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&lifecycle_binding_id)
        .execute(&pg)
        .await
        .expect("remove lifecycle binding fixture");
    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&lifecycle_role_id)
        .execute(&pg)
        .await
        .expect("remove lifecycle role fixture");

    for id in [
        &binding_id,
        &foreign_binding_id,
        &auditor_binding_id,
        &custom_binding_id,
    ] {
        sqlx::query("DELETE FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(id)
            .execute(&pg)
            .await
            .expect("remove role binding integration fixture");
    }
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&inactive_membership_id)
        .execute(&pg)
        .await
        .expect("remove inactive membership binding fixture");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&inactive_user_id)
        .execute(&pg)
        .await
        .expect("remove inactive membership binding user fixture");
    sqlx::query("DELETE FROM iam_role_permission WHERE tenant_id = $1 AND role_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&custom_role_id)
        .execute(&pg)
        .await
        .expect("remove custom role permission fixture");
    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&custom_role_id)
        .execute(&pg)
        .await
        .expect("remove custom role fixture");
    sqlx::query("DELETE FROM iam_permission WHERE id = $1")
        .bind(&custom_permission_id)
        .execute(&pg)
        .await
        .expect("remove custom permission fixture");
}

#[tokio::test]
async fn backend_postgres_oauth_lists_succeed_with_and_without_search_query() {
    use backend_postgres_bootstrap::{
        configure_backend_integration_runtime_env, integration_access_credential_request_body,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_oauth_lists_succeed_with_and_without_search_query: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();

    let pg = connect_iam_postgres().await;
    let _ = seed_backend_integration_bootstrap_owner(&pg).await;

    // Seed one integration row so the list has data to return.
    let integration_id = format!("iomi_{}", Uuid::now_v7());
    sqlx::query(
        "INSERT INTO iam_oauth_integration \
         (id, uuid, tenant_id, organization_id, app_id, environment, deployment_mode, \
          provider_code, provider_catalog_id, integration_code, display_name, purpose_json, \
          capability_json, region_group, protocol_family, account_operation_enabled, \
          operator_authorization_enabled, enabled, health_status, status, created_at, updated_at, version) \
         VALUES ($1, $2, $3, $4, '0', 'development', 'standalone', 'wechat', 'c_direct_0000000000', \
          'wechat-official', 'WeChat Official Account', '[]', '[]', 'cn', 'web_authorization', 0, 0, 1, \
          'healthy', 'enabled', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 1)",
    )
    .bind(&integration_id)
    .bind(Uuid::now_v7().to_string())
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .execute(&pg)
    .await
    .expect("insert integration test oauth integration row");

    let router = build_sdkwork_iam_backend_api_router_from_env().await;
    let credential_body = integration_access_credential_request_body();
    let (credential_status, credential_text, credential_payload) = request_backend_route(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/access_credentials",
        Some(&credential_body),
    )
    .await;

    assert_eq!(
        StatusCode::OK,
        credential_status,
        "bootstrap access credential issuance must succeed: {credential_text}"
    );
    let access_token = credential_payload["data"]["accessToken"]
        .as_str()
        .or_else(|| credential_payload["data"]["accessCredential"].as_str())
        .expect("access credential response must include accessToken");
    let auth_token = credential_payload["data"]["authToken"]
        .as_str()
        .expect("access credential response must include authToken");

    // Regression: the oauth list SQL must bind the search placeholder even
    // when no `q` query parameter is supplied, or the positional binds shift
    // and the list endpoint fails with a 50001 internal error. Every
    // corresponding search column must also exist on its table (flow configs
    // have no provider_code).
    let list_paths = [
        "/backend/v3/api/iam/oauth/integrations",
        "/backend/v3/api/iam/oauth/clients",
        "/backend/v3/api/iam/oauth/secrets",
        "/backend/v3/api/iam/oauth/surfaces",
        "/backend/v3/api/iam/oauth/flow_configs",
        "/backend/v3/api/iam/oauth/scope_profiles",
        "/backend/v3/api/iam/oauth/claim_mappings",
        "/backend/v3/api/iam/oauth/policies",
        "/backend/v3/api/iam/oauth/tenant_bindings",
        "/backend/v3/api/iam/oauth/operator_platforms",
        "/backend/v3/api/iam/oauth/resource_accounts",
        "/backend/v3/api/iam/oauth/resource_authorizations",
        "/backend/v3/api/iam/oauth/webhook_configs",
        "/backend/v3/api/iam/oauth/operational_resources",
        "/backend/v3/api/iam/oauth/account_links",
        "/backend/v3/api/iam/oauth/grants",
        "/backend/v3/api/iam/oauth/callback_events",
        "/backend/v3/api/iam/oauth/diagnostic_runs",
    ];
    for base_path in list_paths {
        for suffix in ["", "?q=wechat"] {
            let path = format!("{base_path}{suffix}");
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(Method::GET)
                        .uri(&path)
                        .header("content-type", "application/json")
                        .header("authorization", format!("Bearer {auth_token}"))
                        .header("access-token", access_token)
                        .body(Body::from(String::new()))
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            let body_text = String::from_utf8(bytes.to_vec()).unwrap();
            let payload = serde_json::from_str(&body_text).unwrap_or(Value::Null);
            assert_eq!(
                StatusCode::OK,
                status,
                "authenticated oauth list must succeed for {path}: {body_text}"
            );
            assert_eq!(
                payload["code"], 0,
                "authenticated oauth list must return appbase success envelope for {path}: {body_text}"
            );
            let items = payload["data"]["items"]
                .as_array()
                .expect("oauth list must return page items");
            if base_path == "/backend/v3/api/iam/oauth/integrations" && suffix.is_empty() {
                assert!(
                    items
                        .iter()
                        .any(|item| item["id"].as_str() == Some(integration_id.as_str())),
                    "integrations list must include the seeded row: {body_text}"
                );
            }
        }
    }

    let _ = sqlx::query("DELETE FROM iam_oauth_integration WHERE id = $1")
        .bind(&integration_id)
        .execute(&pg)
        .await;
}

/// Developer management must not let an organization session read or mutate a
/// sibling organization's OAuth login integrations or resource accounts.
#[tokio::test]
async fn backend_postgres_oauth_developer_management_is_bound_to_the_login_organization() {
    use backend_postgres_bootstrap::{
        configure_backend_integration_runtime_env, seed_backend_integration_bootstrap_owner,
        INTEGRATION_ORGANIZATION_ID,
    };
    use sdkwork_routes_iam_backend_api::build_sdkwork_iam_backend_api_business_router_with_pool;

    const SIBLING_ORGANIZATION_ID: &str = "910002";

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_oauth_developer_management_is_bound_to_the_login_organization: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pool = sdkwork_database_sqlx::create_pool_from_env("IAM")
        .await
        .expect("connect backend integration PostgreSQL pool")
        .expect("backend integration PostgreSQL pool is configured");
    let pg = pool
        .as_postgres()
        .expect("backend integration PostgreSQL pool")
        .clone();
    let _ = seed_backend_integration_bootstrap_owner(&pg).await;
    let router = build_sdkwork_iam_backend_api_business_router_with_pool(pool)
        .expect("build backend integration business router");

    let unique = Uuid::now_v7().simple().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let integration_own = format!("iomi_scope_own_{unique}");
    let integration_sibling = format!("iomi_scope_sibling_{unique}");
    let integration_tenant = format!("iomi_scope_tenant_{unique}");
    let account_own = format!("iamora_scope_own_{unique}");
    let account_sibling = format!("iamora_scope_sibling_{unique}");
    let account_tenant = format!("iamora_scope_tenant_{unique}");

    for (integration_id, organization_id, suffix, app_id) in [
        (
            integration_own.as_str(),
            INTEGRATION_ORGANIZATION_ID,
            "own",
            format!("wx-own-{unique}"),
        ),
        (
            integration_sibling.as_str(),
            SIBLING_ORGANIZATION_ID,
            "sibling",
            format!("wx-sibling-{unique}"),
        ),
        (
            integration_tenant.as_str(),
            "0",
            "tenant",
            format!("wx-tenant-{unique}"),
        ),
    ] {
        sqlx::query(
            "INSERT INTO iam_oauth_integration \
                (id, uuid, tenant_id, organization_id, app_id, environment, deployment_mode, \
                 provider_code, provider_catalog_id, integration_code, display_name, purpose_json, \
                 capability_json, region_group, protocol_family, account_operation_enabled, \
                 operator_authorization_enabled, enabled, health_status, status, created_at, updated_at, version) \
             VALUES ($1, $2, $3, $4, '0', 'development', 'standalone', 'wechat', 'c_direct_0000000000', \
                 $5, $6, '[]', '[]', 'cn', 'web_authorization', 0, 0, 1, 'healthy', 'enabled', $7, $7, 1)",
        )
        .bind(integration_id)
        .bind(Uuid::now_v7().to_string())
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(format!("wechat-{suffix}-{unique}"))
        .bind(format!("Scoped WeChat {suffix} {unique}"))
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert scoped oauth integration");
        sqlx::query(
            "INSERT INTO iam_oauth_resource_account \
                (id, uuid, tenant_id, organization_id, integration_id, provider_code, \
                 resource_account_code, resource_account_kind, access_mode, display_name, \
                 provider_account_id, verification_status, authorization_status, \
                 self_managed_config_status, operator_authorization_status, webhook_verify_status, \
                 domain_verify_status, enabled, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, 'wechat', $6, 'official_account', \
                 'self_managed_account', $7, $8, 'pending', 'pending', 'missing', 'pending', \
                 'pending', 'pending', 0, 'active', $9, $9)",
        )
        .bind(if organization_id == INTEGRATION_ORGANIZATION_ID {
            account_own.as_str()
        } else if organization_id == SIBLING_ORGANIZATION_ID {
            account_sibling.as_str()
        } else {
            account_tenant.as_str()
        })
        .bind(Uuid::now_v7().to_string())
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(integration_id)
        .bind(format!("wechat-account-{suffix}-{unique}"))
        .bind(format!("Scoped Account {suffix} {unique}"))
        .bind(app_id)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert scoped oauth resource account");
    }

    for (path, own_id, sibling_id, tenant_id) in [
        (
            "/backend/v3/api/iam/oauth/integrations?page=1&page_size=200",
            integration_own.as_str(),
            integration_sibling.as_str(),
            integration_tenant.as_str(),
        ),
        (
            "/backend/v3/api/iam/oauth/resource_accounts?page=1&page_size=200",
            account_own.as_str(),
            account_sibling.as_str(),
            account_tenant.as_str(),
        ),
    ] {
        let ids_for = |payload: &Value| {
            payload["data"]["items"]
                .as_array()
                .expect("oauth list items")
                .iter()
                .filter_map(|item| item["id"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        };

        let (status, text, payload, _) = backend_request_with_context(
            router.clone(),
            Method::GET,
            path,
            Some(INTEGRATION_ORGANIZATION_ID),
            None,
        )
        .await;
        assert_eq!(StatusCode::OK, status, "organization list failed: {text}");
        let organization_ids = ids_for(&payload);
        assert!(organization_ids.iter().any(|id| id == own_id), "{path}");
        assert!(
            !organization_ids.iter().any(|id| id == sibling_id),
            "{path}"
        );
        assert!(!organization_ids.iter().any(|id| id == tenant_id), "{path}");

        let (status, text, payload, _) =
            backend_request_with_context(router.clone(), Method::GET, path, None, None).await;
        assert_eq!(StatusCode::OK, status, "tenant list failed: {text}");
        let tenant_ids = ids_for(&payload);
        assert!(tenant_ids.iter().any(|id| id == tenant_id), "{path}");
        assert!(!tenant_ids.iter().any(|id| id == own_id), "{path}");
        assert!(!tenant_ids.iter().any(|id| id == sibling_id), "{path}");
    }

    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/oauth/resource_accounts/{account_sibling}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(r#"{"displayName":"Cross-organization overwrite"}"#),
    )
    .await;
    assert_eq!(
        StatusCode::NOT_FOUND,
        status,
        "organization must not patch a sibling account: {text}"
    );

    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/oauth/integrations/{integration_sibling}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(r#"{"displayName":"Cross-organization overwrite"}"#),
    )
    .await;
    assert_eq!(
        StatusCode::NOT_FOUND,
        status,
        "organization must not patch a sibling integration: {text}"
    );

    let sibling_display_name: String =
        sqlx::query_scalar("SELECT display_name FROM iam_oauth_integration WHERE id = $1")
            .bind(&integration_sibling)
            .fetch_one(&pg)
            .await
            .expect("read sibling integration after rejected patch");
    assert!(sibling_display_name.starts_with("Scoped WeChat sibling "));

    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/oauth/resource_accounts/{account_sibling}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(
        StatusCode::NOT_FOUND,
        status,
        "organization must not delete a sibling account: {text}"
    );
    let sibling_account_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM iam_oauth_resource_account WHERE id = $1)",
    )
    .bind(&account_sibling)
    .fetch_one(&pg)
    .await
    .expect("read sibling account after rejected delete");
    assert!(sibling_account_exists);

    // The create path must project the same verified scope: one organization
    // login creates its own organization's integration/account, while a TENANT
    // login creates tenant-global rows with organization_id `0`.
    let catalog_id = format!("c_scope_{unique}");
    let created_provider_code = format!("wechat_scope_{unique}");
    sqlx::query(
        "INSERT INTO iam_oauth_provider_catalog \
            (id, uuid, owner_tenant_id, provider_code, provider_family, provider_name, \
             provider_display_name, region_group, protocol_family, status, created_at, updated_at) \
         VALUES ($1, $2, '0', $3, 'wechat', 'WeChat', 'WeChat', 'cn', \
                 'web_authorization', 'active', $4, $4)",
    )
    .bind(&catalog_id)
    .bind(Uuid::now_v7().to_string())
    .bind(&created_provider_code)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert scoped oauth provider catalog fixture");

    let created_id = |payload: &Value| {
        payload["data"]["id"]
            .as_str()
            .or_else(|| payload["data"]["item"]["id"].as_str())
            .map(str::to_owned)
            .expect("oauth create response must return the created id")
    };
    let mut created_integrations = Vec::new();
    let mut created_accounts = Vec::new();

    for (organization_context, suffix) in
        [(Some(INTEGRATION_ORGANIZATION_ID), "org"), (None, "tenant")]
    {
        let provider_client_id = format!("wx-created-{suffix}-{unique}");
        let integration_body = serde_json::json!({
            "providerCode": created_provider_code.clone(),
            "integrationCode": format!("created-{suffix}-{unique}"),
            "displayName": format!("Created {suffix} {unique}"),
            "providerClientId": provider_client_id.clone(),
            "providerClientSecret": "scoped-test-secret",
            "surfaceKind": "web",
            "enabled": 1
        })
        .to_string();
        let (status, text, payload, _) = backend_request_with_context(
            router.clone(),
            Method::POST,
            "/backend/v3/api/iam/oauth/integrations",
            organization_context,
            Some(&integration_body),
        )
        .await;
        assert!(
            status.is_success(),
            "creating an integration failed for {suffix}: {text}"
        );
        let integration_id = created_id(&payload);
        let stored_organization: String =
            sqlx::query_scalar("SELECT organization_id FROM iam_oauth_integration WHERE id = $1")
                .bind(&integration_id)
                .fetch_one(&pg)
                .await
                .expect("read created integration organization");
        assert_eq!(
            stored_organization,
            organization_context.unwrap_or("0"),
            "integration create must bind the verified login scope"
        );

        let account_body = serde_json::json!({
            "integrationId": integration_id.clone(),
            "providerCode": created_provider_code.clone(),
            "resourceAccountCode": format!("account-{suffix}-{unique}"),
            "resourceAccountKind": "official_account",
            "displayName": format!("Created Account {suffix} {unique}"),
            "providerAccountId": provider_client_id,
            "accessMode": "self_managed_account",
            "enabled": 1,
            "config": {}
        })
        .to_string();
        let (status, text, payload, _) = backend_request_with_context(
            router.clone(),
            Method::POST,
            "/backend/v3/api/iam/oauth/resource_accounts",
            organization_context,
            Some(&account_body),
        )
        .await;
        assert!(
            status.is_success(),
            "creating a resource account failed for {suffix}: {text}"
        );
        let account_id = created_id(&payload);
        let stored_account_organization: String = sqlx::query_scalar(
            "SELECT organization_id FROM iam_oauth_resource_account WHERE id = $1",
        )
        .bind(&account_id)
        .fetch_one(&pg)
        .await
        .expect("read created resource-account organization");
        assert_eq!(
            stored_account_organization,
            organization_context.unwrap_or("0"),
            "resource-account create must bind the verified login scope"
        );
        created_accounts.push(account_id);
        created_integrations.push(integration_id);
    }

    let mut all_accounts = vec![
        account_own.clone(),
        account_sibling.clone(),
        account_tenant.clone(),
    ];
    all_accounts.extend(created_accounts);
    let mut all_integrations = vec![
        integration_own.clone(),
        integration_sibling.clone(),
        integration_tenant.clone(),
    ];
    all_integrations.extend(created_integrations);

    for statement in [
        "DELETE FROM iam_oauth_secret \
         WHERE oauth_client_id IN (SELECT id FROM iam_oauth_client WHERE integration_id = ANY($1))",
        "DELETE FROM iam_oauth_surface WHERE integration_id = ANY($1)",
        "DELETE FROM iam_oauth_client WHERE integration_id = ANY($1)",
        "DELETE FROM iam_oauth_resource_account WHERE integration_id = ANY($1)",
    ] {
        let _ = sqlx::query(statement)
            .bind(&all_integrations)
            .execute(&pg)
            .await;
    }
    let _ = sqlx::query("DELETE FROM iam_oauth_resource_account WHERE id = ANY($1)")
        .bind(&all_accounts)
        .execute(&pg)
        .await;
    let _ = sqlx::query("DELETE FROM iam_oauth_integration WHERE id = ANY($1)")
        .bind(&all_integrations)
        .execute(&pg)
        .await;
    let _ = sqlx::query("DELETE FROM iam_oauth_provider_catalog WHERE id = $1")
        .bind(&catalog_id)
        .execute(&pg)
        .await;
}

#[tokio::test]
async fn backend_postgres_user_create_and_update_roundtrip_with_profile_fields() {
    use backend_postgres_bootstrap::{
        configure_backend_integration_runtime_env, integration_access_credential_request_body,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_user_create_and_update_roundtrip_with_profile_fields: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();

    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;

    // The shared harness scopes the integration owner to read-only directory
    // permissions; this roundtrip also exercises the create/update surface, so
    // widen the tenant application's access permissions before the credential
    // is issued.
    sqlx::query(
        "UPDATE iam_application_installation \
         SET access_permissions_json = '[\"iam:self\", \"iam.users.read\", \"iam.users.create\", \"iam.users.update\", \"iam.oauth.read\"]'::jsonb, updated_at = CURRENT_TIMESTAMP \
         WHERE tenant_id = $1 AND organization_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .execute(&pg)
    .await
    .expect("widen integration tenant application access permissions for user create/update roundtrip");

    let router = build_sdkwork_iam_backend_api_router_from_env().await;
    let credential_body = integration_access_credential_request_body();
    let (credential_status, credential_text, credential_payload) = request_backend_route(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/access_credentials",
        Some(&credential_body),
    )
    .await;

    assert_eq!(
        StatusCode::OK,
        credential_status,
        "bootstrap access credential issuance must succeed: {credential_text}"
    );
    let access_token = credential_payload["data"]["accessToken"]
        .as_str()
        .or_else(|| credential_payload["data"]["accessCredential"].as_str())
        .expect("access credential response must include accessToken");
    let auth_token = credential_payload["data"]["authToken"]
        .as_str()
        .expect("access credential response must include authToken");
    let auth_headers = move |request: axum::http::request::Builder| {
        request
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {auth_token}"))
            .header("access-token", access_token)
    };

    let unique = Uuid::now_v7().to_string();
    let username = format!("backend-profile-{unique}");
    let create_body = serde_json::json!({
        "username": username,
        "displayName": "Backend Profile User",
        "email": format!("{username}@sdkwork-iam.test"),
        "phone": "+8613800000000",
        "gender": "female",
        "birthDate": "1998-07-15",
        "country": "CN",
        "avatarUrl": "https://cdn.sdkwork.test/avatars/backend-profile.png",
        "initialPassword": "Initial#2026Pass",
    });

    let response = router
        .clone()
        .oneshot(
            auth_headers(
                Request::builder()
                    .method(Method::POST)
                    .uri("/backend/v3/api/iam/users"),
            )
            .body(Body::from(create_body.to_string()))
            .unwrap(),
        )
        .await
        .unwrap();
    let create_status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let create_text = String::from_utf8(bytes.to_vec()).unwrap();
    let create_payload = serde_json::from_str::<Value>(&create_text).unwrap_or(Value::Null);

    assert!(
        create_status.is_success(),
        "authenticated user create must succeed: {create_text}"
    );
    assert_eq!(
        create_payload["code"], 0,
        "user create must return appbase success envelope: {create_text}"
    );
    let created = create_payload["data"]
        .as_object()
        .expect("user create must return data");
    let created_user_id = created["userId"]
        .as_str()
        .or_else(|| created["id"].as_str())
        .expect("user create must return userId")
        .to_owned();
    assert_eq!(
        Some("female"),
        created["gender"].as_str(),
        "create must echo gender: {create_text}"
    );
    assert_eq!(
        Some("1998-07-15"),
        created["birthDate"].as_str(),
        "create must echo birthDate: {create_text}"
    );
    assert_eq!(
        Some("CN"),
        created["country"].as_str(),
        "create must echo country: {create_text}"
    );
    assert_eq!(
        Some("https://cdn.sdkwork.test/avatars/backend-profile.png"),
        created["avatarUrl"].as_str(),
        "create must echo avatarUrl: {create_text}"
    );

    let credential_row = sqlx::query(
        "SELECT credential_hash FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password' LIMIT 1",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&created_user_id)
    .fetch_optional(&pg)
    .await
    .expect("query created password credential");

    let credential_hash = credential_row
        .expect("initial password must create an iam_credential row")
        .get::<String, _>("credential_hash");
    assert!(
        credential_hash.starts_with("$argon2"),
        "initial password must be stored as an argon2 hash: {credential_hash}"
    );

    let password_changed_row =
        sqlx::query("SELECT password_changed_at FROM iam_user WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&created_user_id)
            .fetch_optional(&pg)
            .await
            .expect("query password_changed_at")
            .expect("created user row must exist");
    assert!(
        password_changed_row
            .get::<Option<String>, _>("password_changed_at")
            .is_some(),
        "initial password must stamp password_changed_at"
    );

    let update_body = serde_json::json!({
        "displayName": "Backend Profile User (updated)",
        "gender": "male",
        "birthDate": "1999-01-02",
        "country": "JP",
    });
    let response = router
        .clone()
        .oneshot(
            auth_headers(
                Request::builder()
                    .method(Method::PATCH)
                    .uri(format!("/backend/v3/api/iam/users/{created_user_id}").as_str()),
            )
            .body(Body::from(update_body.to_string()))
            .unwrap(),
        )
        .await
        .unwrap();
    let update_status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let update_text = String::from_utf8(bytes.to_vec()).unwrap();
    let update_payload = serde_json::from_str::<Value>(&update_text).unwrap_or(Value::Null);

    assert!(
        update_status.is_success(),
        "authenticated user update must succeed: {update_text}"
    );
    assert_eq!(
        Some("male"),
        update_payload["data"]["gender"].as_str(),
        "update must apply gender: {update_text}"
    );
    assert_eq!(
        Some("1999-01-02"),
        update_payload["data"]["birthDate"].as_str(),
        "update must apply birthDate: {update_text}"
    );
    assert_eq!(
        Some("JP"),
        update_payload["data"]["country"].as_str(),
        "update must apply country: {update_text}"
    );

    let list_response = router
        .clone()
        .oneshot(
            auth_headers(
                Request::builder()
                    .method(Method::GET)
                    .uri(format!("/backend/v3/api/iam/users?q={username}").as_str()),
            )
            .body(Body::from(String::new()))
            .unwrap(),
        )
        .await
        .unwrap();
    let list_status = list_response.status();
    let bytes = list_response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let list_text = String::from_utf8(bytes.to_vec()).unwrap();
    let list_payload = serde_json::from_str::<Value>(&list_text).unwrap_or(Value::Null);

    assert_eq!(
        StatusCode::OK,
        list_status,
        "authenticated user list must succeed: {list_text}"
    );
    let items = list_payload["data"]["items"]
        .as_array()
        .expect("user list must return page items");
    let listed = items
        .iter()
        .find(|item| item["id"].as_str() == Some(created_user_id.as_str()))
        .expect("user list must include the created user");
    assert_eq!(
        Some("JP"),
        listed["country"].as_str(),
        "list must carry profile columns: {list_text}"
    );
    assert!(
        listed["avatarUrl"].is_string(),
        "list must carry the avatar delivery URL: {list_text}"
    );

    let _ = sqlx::query("DELETE FROM iam_credential WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&created_user_id)
        .execute(&pg)
        .await;
    let _ = sqlx::query("DELETE FROM iam_tenant_member WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&created_user_id)
        .execute(&pg)
        .await;
    let _ = sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&created_user_id)
        .execute(&pg)
        .await;
}

#[tokio::test]
async fn backend_postgres_role_crud_protects_standard_roles_and_redacts_database_errors() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };
    use sdkwork_iam_bootstrap::standard_role_id;

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_role_crud_protects_standard_roles_and_redacts_database_errors: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;
    let router = build_backend_integration_business_router().await;

    let standard_role_id = standard_role_id(DEFAULT_IAM_TENANT_ID, "org_admin");
    let original_role: (String, String, String, i32) = sqlx::query_as(
        "SELECT code, name, status, standard FROM iam_role WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&standard_role_id)
    .fetch_one(&pg)
    .await
    .expect("read seeded standard role");
    assert_eq!(original_role.3, 1);

    for body in [
        serde_json::json!({ "name": "Standard role rename attempt" }),
        serde_json::json!({ "code": format!("standard_role_rename_{}", Uuid::now_v7()) }),
        serde_json::json!({ "status": "disabled" }),
    ] {
        let (status, text, _, content_type) = backend_request_with_context(
            router.clone(),
            Method::PATCH,
            &format!("/backend/v3/api/iam/roles/{standard_role_id}"),
            Some(INTEGRATION_ORGANIZATION_ID),
            Some(&body.to_string()),
        )
        .await;
        assert_eq!(StatusCode::CONFLICT, status, "{text}");
        assert!(
            text.contains("standard roles are platform-managed"),
            "{text}"
        );
        assert!(content_type.is_some_and(|value| value.starts_with("application/problem+json")));
    }
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/roles/{standard_role_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::CONFLICT, status, "{text}");
    assert!(
        text.contains("standard roles are platform-managed"),
        "{text}"
    );

    let unchanged_role: (String, String, String, i32) = sqlx::query_as(
        "SELECT code, name, status, standard FROM iam_role WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&standard_role_id)
    .fetch_one(&pg)
    .await
    .expect("read standard role after rejected mutations");
    assert_eq!(unchanged_role, original_role);

    let unique = Uuid::now_v7().simple().to_string();
    let duplicate_code = format!("role_duplicate_{unique}");
    let duplicate_role_id = format!("iamr_duplicate_{unique}");
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'Duplicate Role Fixture', 'active', $5, $5)",
    )
    .bind(&duplicate_role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&duplicate_code)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert duplicate-code role fixture");

    let duplicate_body = serde_json::json!({
        "code": duplicate_code,
        "name": "Duplicate Role Attempt",
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router,
        Method::POST,
        "/backend/v3/api/iam/roles",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&duplicate_body),
    )
    .await;
    assert_eq!(StatusCode::CONFLICT, status, "{text}");
    assert!(text.contains("role code already exists"), "{text}");
    assert!(
        !text.contains("duplicate key value violates unique constraint"),
        "{text}"
    );
    assert!(!text.contains("iam_role_tenant_id_code_key"), "{text}");
    assert!(!text.contains("uk_iam_role_tenant_org_code"), "{text}");
    assert!(!text.contains("INSERT INTO"), "{text}");

    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&duplicate_role_id)
        .execute(&pg)
        .await
        .expect("clean duplicate-code role fixture");
}

#[tokio::test]
async fn backend_postgres_role_list_organization_scope_separates_current_and_system_roles() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_role_list_organization_scope_separates_current_and_system_roles: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;
    let router = build_backend_integration_business_router().await;

    let unique = Uuid::now_v7().simple().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let org_role_id = format!("iamr_scope_org_{unique}");
    let system_role_id = format!("iamr_scope_system_{unique}");
    for (role_id, organization_id, code) in [
        (
            &org_role_id,
            INTEGRATION_ORGANIZATION_ID,
            format!("scope_org_{unique}"),
        ),
        (&system_role_id, "0", format!("scope_system_{unique}")),
    ] {
        sqlx::query(
            "INSERT INTO iam_role (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'Scope Fixture Role', 'active', $5, $5)",
        )
        .bind(role_id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(&code)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert scoped role fixture");
    }

    let list_codes = |payload: &serde_json::Value| -> Vec<String> {
        payload["data"]["items"]
            .as_array()
            .expect("role items")
            .iter()
            .filter_map(|item| item["code"].as_str().map(str::to_owned))
            .collect()
    };
    let org_code = format!("scope_org_{unique}");
    let system_code = format!("scope_system_{unique}");

    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!(
            "/backend/v3/api/iam/roles?page=1&page_size=20&q={unique}&organization_scope=current_organization"
        ),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(list_codes(&payload), vec![org_code.clone()], "{text}");

    // A tenant-level session lists the tenant-global system roles.
    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!(
            "/backend/v3/api/iam/roles?page=1&page_size=20&q={unique}&organization_scope=system"
        ),
        None,
        None,
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(list_codes(&payload), vec![system_code.clone()], "{text}");

    // An ORGANIZATION session may not widen into tenant-level system roles.
    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!(
            "/backend/v3/api/iam/roles?page=1&page_size=20&q={unique}&organization_scope=system"
        ),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::FORBIDDEN, status, "{text}");
    assert_eq!(payload["code"], 40304, "{text}");

    // A tenant-level session has no current organization to resolve.
    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!(
            "/backend/v3/api/iam/roles?page=1&page_size=20&q={unique}&organization_scope=current_organization"
        ),
        None,
        None,
    )
    .await;
    assert_eq!(StatusCode::FORBIDDEN, status, "{text}");
    assert_eq!(payload["code"], 40304, "{text}");

    // The organization list is the login scope's only readable lane; an
    // explicit foreign target is rejected instead of widening the query.
    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!(
            "/backend/v3/api/iam/roles?page=1&page_size=20&q={unique}&organization_id=other-org"
        ),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::FORBIDDEN, status, "{text}");
    assert_eq!(payload["code"], 40304, "{text}");

    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!(
            "/backend/v3/api/iam/roles?page=1&page_size=20&q={unique}&organization_scope=bogus"
        ),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    assert_eq!(payload["code"], 40003, "{text}");

    // Enterprise-owned roles stay editable and deletable by their
    // organization, including a standard-flagged clone of a preset role:
    // the standard lock only protects tenant-level platform templates.
    let clone_role_id = format!("iamr_scope_clone_{unique}");
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, organization_id, code, name, status, standard, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'Org Admin Clone', 'active', 1, $5, $5)",
    )
    .bind(&clone_role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(format!("org_admin_{unique}"))
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert enterprise-owned standard clone fixture");
    for role_id in [&org_role_id, &clone_role_id] {
        let (status, text, _, _) = backend_request_with_context(
            router.clone(),
            Method::PATCH,
            &format!("/backend/v3/api/iam/roles/{role_id}"),
            Some(INTEGRATION_ORGANIZATION_ID),
            Some(r#"{"name":"Renamed Scope Role"}"#),
        )
        .await;
        assert_eq!(StatusCode::OK, status, "{text}");
        let (status, text, _, _) = backend_request_with_context(
            router.clone(),
            Method::DELETE,
            &format!("/backend/v3/api/iam/roles/{role_id}"),
            Some(INTEGRATION_ORGANIZATION_ID),
            None,
        )
        .await;
        assert_eq!(StatusCode::NO_CONTENT, status, "{text}");
    }
    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&clone_role_id)
        .execute(&pg)
        .await
        .expect("clean enterprise-owned standard clone fixture");

    for role_id in [&org_role_id, &system_role_id] {
        sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(role_id)
            .execute(&pg)
            .await
            .expect("clean scoped role fixture");
    }
}

#[tokio::test]
async fn backend_postgres_role_resource_catalog_filters_and_relation_integrity() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_role_resource_catalog_filters_and_relation_integrity: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    let owner_id = seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let role_id = format!("iamr_resource_{unique}");
    let permission_ids = [
        format!("iamp_resource_a_{unique}"),
        format!("iamp_resource_b_{unique}"),
        format!("iamp_resource_c_{unique}"),
    ];
    let resources = [
        format!("resource-{unique}-a"),
        format!("resource-{unique}-b"),
        format!("resource-{unique}-b"),
    ];
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Resource Integration Role', 'active', $4, $4)",
    )
    .bind(&role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(format!("resource_integration_{unique}"))
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert resource integration role");
    for (index, permission_id) in permission_ids.iter().enumerate() {
        sqlx::query(
            "INSERT INTO iam_permission (id, code, name, resource, action, created_at) \
             VALUES ($1, $2, $3, $4, 'read', $5)",
        )
        .bind(permission_id)
        .bind(format!("iam.resource{index}.read.{unique}"))
        .bind(format!("Resource permission {index}"))
        .bind(&resources[index])
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert resource integration permission");
    }
    sqlx::query(
        "INSERT INTO iam_role_permission (id, tenant_id, role_id, permission_id, created_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(format!("iamrp_resource_{unique}"))
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&role_id)
    .bind(&permission_ids[0])
    .bind(&now)
    .execute(&pg)
    .await
    .expect("grant resource integration permission");

    let router = build_backend_integration_business_router().await;
    let prefix = format!("resource-{unique}");
    let page_router = router.clone();
    let get_page = |path: String| {
        let router = page_router.clone();
        async move {
            backend_request_with_context(
                router,
                Method::GET,
                &path,
                Some(INTEGRATION_ORGANIZATION_ID),
                None,
            )
            .await
        }
    };

    let (status, text, payload, _) = get_page(
        format!("/backend/v3/api/iam/permissions/resources?page=1&page_size=1&q={prefix}")
            .to_string(),
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(payload["data"]["pageInfo"]["totalItems"], "2");
    assert_eq!(payload["data"]["items"][0]["resource"], resources[0]);
    assert_eq!(payload["data"]["items"][0]["permissionCount"], "1");
    let (status, text, payload, _) = get_page(
        format!("/backend/v3/api/iam/permissions/resources?page=2&page_size=1&q={prefix}")
            .to_string(),
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(payload["data"]["items"][0]["resource"], resources[1]);
    assert_eq!(payload["data"]["items"][0]["permissionCount"], "2");

    let (status, text, payload, _) = get_page(
        format!(
            "/backend/v3/api/iam/permissions?page=1&page_size=20&resource={}",
            resources[1]
        )
        .to_string(),
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(payload["data"]["items"].as_array().map(Vec::len), Some(2));
    let (status, text, payload, _) = get_page(
        format!(
            "/backend/v3/api/iam/permissions?page=1&page_size=20&resource={}-A",
            prefix
        )
        .to_string(),
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(payload["data"]["items"], serde_json::json!([]));

    for (assigned, expected_ids) in [
        (true, vec![permission_ids[0].as_str()]),
        (
            false,
            vec![permission_ids[1].as_str(), permission_ids[2].as_str()],
        ),
    ] {
        let (status, text, payload, _) = get_page(format!(
            "/backend/v3/api/iam/permissions?page=1&page_size=20&role_id={role_id}&assigned={assigned}&q={unique}"
        ).to_string())
        .await;
        assert_eq!(StatusCode::OK, status, "{text}");
        let ids: Vec<&str> = payload["data"]["items"]
            .as_array()
            .expect("permission items")
            .iter()
            .map(|item| item["id"].as_str().expect("permission id"))
            .collect();
        assert_eq!(ids, expected_ids);
    }
    let (status, text, payload, _) = get_page(format!(
        "/backend/v3/api/iam/permissions?page=1&page_size=20&role_id=missing-{unique}&assigned=false&q={unique}"
    ).to_string())
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(payload["data"]["items"], serde_json::json!([]));
    let (status, text, payload, _) = get_page(
        format!(
            "/backend/v3/api/iam/roles/{role_id}/permissions?page=1&page_size=20&resource={}",
            resources[1]
        )
        .to_string(),
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert_eq!(payload["data"]["items"], serde_json::json!([]));
    let (status, text, error_payload, content_type) =
        get_page("/backend/v3/api/iam/permissions/resources?page=1&page_size=201".to_owned()).await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    assert_eq!(error_payload["code"], 40003);
    assert!(content_type.is_some_and(|value| value.starts_with("application/problem+json")));
    let (status, text, error_payload, _) =
        get_page("/backend/v3/api/iam/permissions?page=1&page_size=20&assigned=true".to_owned())
            .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    assert_eq!(error_payload["code"], 40003);

    let binding_id = format!("iamrb_resource_{unique}");
    sqlx::query(
        "INSERT INTO iam_role_binding (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
         scope_kind, scope_id, effect, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'user', $5, 'organization', $3, 'allow', 'active', $6, $6)",
    )
    .bind(&binding_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&role_id)
    .bind(&owner_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert role binding for delete regression");
    let duplicate_grant = sqlx::query(
        "INSERT INTO iam_role_permission (id, tenant_id, role_id, permission_id, created_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(format!("iamrp_duplicate_{unique}"))
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&role_id)
    .bind(&permission_ids[0])
    .bind(&now)
    .execute(&pg)
    .await;
    assert!(duplicate_grant.as_ref().is_err_and(|error| {
        error
            .as_database_error()
            .is_some_and(|error| error.code().as_deref() == Some("23505"))
    }));

    for organization_id in [Some(INTEGRATION_ORGANIZATION_ID), None] {
        let (status, text, payload, _) = backend_request_with_context(
            router.clone(),
            Method::GET,
            &format!(
                "/backend/v3/api/iam/role_bindings?page=1&page_size=20&role_id={role_id}&principal_kind=user"
            ),
            organization_id,
            None,
        )
        .await;
        assert_eq!(StatusCode::OK, status, "{text}");
        assert_eq!(payload["data"]["items"][0]["id"], binding_id);
    }

    let tenant_binding_id = format!("iamrb_tenant_visible_{unique}");
    sqlx::query(
        "INSERT INTO iam_role_binding \
            (id, tenant_id, organization_id, role_id, principal_kind, principal_id, scope_kind, scope_id, \
             effect, data_scope_kind, status, created_at, updated_at) \
         VALUES ($1, $2, '0', $3, 'user', $4, 'tenant', '0', 'deny', 'scope', 'active', $5, $5)",
    )
    .bind(&tenant_binding_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&role_id)
    .bind(&owner_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("seed tenant binding that is read-visible to the organization");
    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!("/backend/v3/api/iam/role_bindings?page=1&page_size=20&role_id={role_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert!(payload["data"]["items"]
        .as_array()
        .expect("role binding items")
        .iter()
        .any(|item| item["id"] == tenant_binding_id));
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/role_bindings/{tenant_binding_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    let tenant_binding_status: String =
        sqlx::query_scalar("SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&tenant_binding_id)
            .fetch_one(&pg)
            .await
            .expect("read tenant binding after rejected organization delete");
    assert_eq!(tenant_binding_status, "active");
    let tenant_delete_audits: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_audit_event \
         WHERE tenant_id = $1 AND action = 'iam_role_binding.delete' AND resource_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&tenant_binding_id)
    .fetch_one(&pg)
    .await
    .expect("count rejected tenant binding delete audits");
    assert_eq!(tenant_delete_audits, 0);

    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/roles/{role_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::NO_CONTENT, status, "{text}");
    let role_status: String =
        sqlx::query_scalar("SELECT status FROM iam_role WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&role_id)
            .fetch_one(&pg)
            .await
            .expect("read soft-deleted role");
    assert_eq!(role_status, "disabled");
    let binding_status: String =
        sqlx::query_scalar("SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&binding_id)
            .fetch_one(&pg)
            .await
            .expect("read revoked role binding after role delete");
    assert_eq!(binding_status, "revoked");
    let retained_grants: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_role_permission WHERE tenant_id = $1 AND role_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&role_id)
    .fetch_one(&pg)
    .await
    .expect("count retained role permissions after role delete");
    assert_eq!(retained_grants, 1);

    let disabled_binding_body = serde_json::json!({
        "roleId": role_id,
        "principalKind": "user",
        "principalId": format!("iamu_missing_{unique}"),
        "scopeKind": "organization",
        "scopeId": INTEGRATION_ORGANIZATION_ID,
        "effect": "allow",
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&disabled_binding_body),
    )
    .await;
    assert_eq!(StatusCode::CONFLICT, status, "{text}");
    let active_bindings: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_role_binding \
         WHERE tenant_id = $1 AND role_id = $2 AND status = 'active'",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&role_id)
    .fetch_one(&pg)
    .await
    .expect("count active bindings after disabled-role assignment rejection");
    assert_eq!(active_bindings, 0);

    let orphan_role_id = format!("iamr_other_tenant_{unique}");
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, 'other-tenant', $2, 'Other Tenant Role', 'active', $3, $3)",
    )
    .bind(&orphan_role_id)
    .bind(format!("other_resource_{unique}"))
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert cross-tenant role fixture");
    let cross_tenant = sqlx::query(
        "INSERT INTO iam_role_permission (id, tenant_id, role_id, permission_id, created_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(format!("iamrp_cross_{unique}"))
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&orphan_role_id)
    .bind(&permission_ids[0])
    .bind(&now)
    .execute(&pg)
    .await;
    assert!(cross_tenant.as_ref().is_err_and(|error| {
        error
            .as_database_error()
            .is_some_and(|error| error.code().as_deref() == Some("23503"))
    }));
    let orphan_binding = sqlx::query(
        "INSERT INTO iam_role_binding (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
         scope_kind, scope_id, effect, status, created_at, updated_at) \
         VALUES ($1, $2, '0', $3, 'user', $4, 'tenant', '0', 'allow', 'active', $5, $5)",
    )
    .bind(format!("iamrb_cross_{unique}"))
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&orphan_role_id)
    .bind(&owner_id)
    .bind(&now)
    .execute(&pg)
    .await;
    assert!(orphan_binding.as_ref().is_err_and(|error| {
        error
            .as_database_error()
            .is_some_and(|error| error.code().as_deref() == Some("23503"))
    }));

    sqlx::query("DELETE FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&binding_id)
        .execute(&pg)
        .await
        .ok();
    sqlx::query("DELETE FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&tenant_binding_id)
        .execute(&pg)
        .await
        .ok();
    sqlx::query("DELETE FROM iam_role_permission WHERE tenant_id = $1 AND role_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_id)
        .execute(&pg)
        .await
        .ok();
    sqlx::query("DELETE FROM iam_role WHERE id = $1")
        .bind(&role_id)
        .execute(&pg)
        .await
        .ok();
    sqlx::query("DELETE FROM iam_role WHERE id = $1")
        .bind(&orphan_role_id)
        .execute(&pg)
        .await
        .ok();
    for permission_id in &permission_ids {
        sqlx::query("DELETE FROM iam_permission WHERE id = $1")
            .bind(permission_id)
            .execute(&pg)
            .await
            .ok();
    }
}

#[tokio::test]
async fn backend_postgres_role_binding_filters_without_organization_context() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };
    use sdkwork_iam_bootstrap::DEFAULT_IAM_ORGANIZATION_ID;

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_role_binding_filters_without_organization_context: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let role_id = format!("iamr_binding_filter_{unique}");
    let binding_id = format!("iamrb_binding_filter_{unique}");
    let membership_binding_id = format!("iamrb_membership_filter_{unique}");
    let department_binding_id = format!("iamrb_department_filter_{unique}");
    let foreign_department_binding_id = format!("iamrb_foreign_department_filter_{unique}");
    let department_id = format!("iamdept_binding_filter_{unique}");
    let foreign_department_id = format!("iamdept_foreign_binding_filter_{unique}");
    let principal_id = format!("iamu_binding_filter_{unique}");
    let membership_id = format!("iamom_binding_filter_{unique}");
    let default_membership_id = format!("iamom_binding_filter_default_{unique}");
    let username = format!("binding_filter_{unique}");
    let display_name = format!("Binding Filter User {unique}");
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'active', 0, $5, $5)",
    )
    .bind(&principal_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&username)
    .bind(&display_name)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert binding-filter user fixture");
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'active', $5, $5, $5)",
    )
    .bind(&membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&principal_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert binding-filter membership fixture");
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'active', $5, $5, $5)",
    )
    .bind(&default_membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(&principal_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert binding-filter default-organization membership fixture");
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Binding Filter Role', 'active', $4, $4)",
    )
    .bind(&role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(format!("binding_filter_{unique}"))
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert binding-filter role fixture");
    sqlx::query(
        "INSERT INTO iam_role_binding \
            (id, tenant_id, organization_id, role_id, principal_kind, principal_id, scope_kind, scope_id, \
             effect, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'user', $5, 'organization', $3, 'allow', 'active', $6, $6)",
    )
    .bind(&binding_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&role_id)
    .bind(&principal_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert binding-filter fixture");
    sqlx::query(
        "INSERT INTO iam_role_binding \
            (id, tenant_id, organization_id, role_id, principal_kind, principal_id, scope_kind, scope_id, \
             effect, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'organization_membership', $5, 'organization', $3, 'allow', 'active', $6, $6)",
    )
    .bind(&membership_binding_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&role_id)
    .bind(&membership_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert binding-filter membership fixture");

    for (id, organization_id, code) in [
        (
            &department_id,
            INTEGRATION_ORGANIZATION_ID,
            "binding_filter_department",
        ),
        (
            &foreign_department_id,
            DEFAULT_IAM_ORGANIZATION_ID,
            "binding_filter_foreign_department",
        ),
    ] {
        sqlx::query(
            "INSERT INTO iam_department \
                (id, tenant_id, organization_id, code, name, department_kind, path, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $4, 'department', '/', 'active', $5, $5)",
        )
        .bind(id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(format!("{code}_{unique}"))
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert binding-filter department fixture");
    }
    for (id, organization_id, department_id) in [
        (
            &department_binding_id,
            INTEGRATION_ORGANIZATION_ID,
            &department_id,
        ),
        (
            &foreign_department_binding_id,
            DEFAULT_IAM_ORGANIZATION_ID,
            &foreign_department_id,
        ),
    ] {
        sqlx::query(
            "INSERT INTO iam_role_binding \
                (id, tenant_id, organization_id, role_id, principal_kind, principal_id, scope_kind, scope_id, \
                 effect, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'user', $5, 'department', $6, 'allow', 'active', $7, $7)",
        )
        .bind(id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(&role_id)
        .bind(&principal_id)
        .bind(department_id)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert binding-filter department relationship fixture");
    }

    let router = build_backend_integration_business_router().await;
    for organization_id in [Some(INTEGRATION_ORGANIZATION_ID), None] {
        let context_name = if organization_id.is_some() {
            "organization"
        } else {
            "tenant"
        };
        let (status, text, payload, _) = backend_request_with_context(
            router.clone(),
            Method::GET,
            &format!(
                "/backend/v3/api/iam/role_bindings?page=1&page_size=20&role_id={role_id}&principal_kind=user&principal_id={principal_id}"
            ),
            organization_id,
            None,
        )
        .await;
        assert_eq!(StatusCode::OK, status, "{context_name}: {text}");
        assert_eq!(
            payload["data"]["items"].as_array().map(Vec::len),
            Some(if organization_id.is_some() { 2 } else { 3 }),
            "{context_name}: {text}"
        );
        assert!(payload["data"]["items"]
            .as_array()
            .expect("filtered role bindings")
            .iter()
            .any(|item| item["id"] == binding_id));
        assert!(payload["data"]["items"]
            .as_array()
            .expect("filtered role bindings")
            .iter()
            .any(|item| item["id"] == department_binding_id));
        assert_eq!(
            payload["data"]["items"]
                .as_array()
                .expect("filtered role bindings")
                .iter()
                .any(|item| item["id"] == foreign_department_binding_id),
            organization_id.is_none(),
            "{context_name}: {text}"
        );
        assert_eq!(
            payload["data"]["items"][0]["principalDisplayName"], display_name,
            "{context_name}: {text}"
        );
        assert_eq!(
            payload["data"]["items"][0]["principalUsername"], username,
            "{context_name}: {text}"
        );

        let (status, text, payload, _) = backend_request_with_context(
            router.clone(),
            Method::GET,
            &format!("/backend/v3/api/iam/role_bindings?page=1&page_size=20&role_id={role_id}"),
            organization_id,
            None,
        )
        .await;
        assert_eq!(StatusCode::OK, status, "{context_name}: {text}");
        let items = payload["data"]["items"]
            .as_array()
            .expect("role binding list items");
        assert_eq!(
            items.len(),
            if organization_id.is_some() { 3 } else { 4 },
            "{context_name}: {text}"
        );
        let membership_binding = items
            .iter()
            .find(|item| item["id"] == membership_binding_id)
            .expect("membership role binding");
        assert_eq!(
            membership_binding["principalDisplayName"], display_name,
            "{context_name}: {text}"
        );
        assert_eq!(
            membership_binding["principalUsername"], username,
            "{context_name}: {text}"
        );
    }

    sqlx::query("DELETE FROM iam_role_binding WHERE tenant_id = $1 AND role_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_id)
        .execute(&pg)
        .await
        .expect("clean binding-filter fixtures");
    for department_id in [&department_id, &foreign_department_id] {
        sqlx::query("DELETE FROM iam_department WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(department_id)
            .execute(&pg)
            .await
            .expect("clean binding-filter department fixture");
    }
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&membership_id)
        .execute(&pg)
        .await
        .expect("clean binding-filter membership fixture");
    // A shared dev database may hold other memberships for the fixture user
    // (parallel runs); clear them so the user delete below cannot trip the
    // membership foreign key during cleanup.
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&principal_id)
        .execute(&pg)
        .await
        .expect("clean binding-filter memberships by user");
    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_id)
        .execute(&pg)
        .await
        .expect("clean binding-filter role fixture");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&principal_id)
        .execute(&pg)
        .await
        .expect("clean binding-filter user fixture");
}

#[tokio::test]
async fn backend_postgres_disabled_role_cannot_receive_active_bindings() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_disabled_role_cannot_receive_active_bindings: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    let owner_id = seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let role_id = format!("iamr_disabled_binding_{unique}");
    let binding_id = format!("iamrb_disabled_binding_{unique}");
    let principal_id = owner_id;
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Disabled Binding Role', 'active', $4, $4)",
    )
    .bind(&role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(format!("disabled_binding_{unique}"))
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert disabled-binding role fixture");
    sqlx::query(
        "INSERT INTO iam_role_binding \
            (id, tenant_id, organization_id, role_id, principal_kind, principal_id, scope_kind, scope_id, \
             effect, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'user', $5, 'organization', $3, 'allow', 'active', $6, $6)",
    )
    .bind(&binding_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&role_id)
    .bind(&principal_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert disabled-binding role binding fixture");

    let router = build_backend_integration_business_router().await;
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/roles/{role_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::NO_CONTENT, status, "{text}");
    let binding_status: String =
        sqlx::query_scalar("SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&binding_id)
            .fetch_one(&pg)
            .await
            .expect("read revoked binding after role disable");
    assert_eq!(binding_status, "revoked");

    let body = serde_json::json!({
        "roleId": role_id,
        "principalKind": "user",
        "principalId": principal_id,
        "scopeKind": "organization",
        "scopeId": INTEGRATION_ORGANIZATION_ID,
        "effect": "allow",
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router,
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert_eq!(StatusCode::CONFLICT, status, "{text}");
    let active_bindings: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_role_binding \
         WHERE tenant_id = $1 AND role_id = $2 AND status = 'active'",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&role_id)
    .fetch_one(&pg)
    .await
    .expect("count active bindings after rejected assignment");
    assert_eq!(active_bindings, 0);

    sqlx::query("DELETE FROM iam_role_binding WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&binding_id)
        .execute(&pg)
        .await
        .expect("clean disabled-binding role binding fixture");
    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_id)
        .execute(&pg)
        .await
        .expect("clean disabled-binding role fixture");
}

#[tokio::test]
async fn backend_postgres_membership_delete_deactivates_only_the_organization_relationship() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_membership_delete_deactivates_only_the_organization_relationship: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    let owner_id = seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let target_user_id = format!("iamu_membership_delete_{unique}");
    let target_membership_id = format!("iamom_membership_delete_{unique}");
    let report_user_id = format!("iamu_membership_report_{unique}");
    let report_membership_id = format!("iamom_membership_report_{unique}");
    let foreign_user_id = format!("iamu_membership_foreign_{unique}");
    let foreign_membership_id = format!("iamom_membership_foreign_{unique}");
    let foreign_organization_id = format!("iamo_membership_foreign_{unique}");
    let other_tenant_id = format!("iamt_membership_other_{unique}");
    let other_tenant_user_id = format!("iamu_membership_other_{unique}");
    let other_tenant_membership_id = format!("iamom_membership_other_{unique}");
    let other_tenant_organization_id = format!("iamo_membership_other_{unique}");
    let department_id = format!("iamd_membership_delete_{unique}");
    let assignment_id = format!("iamda_membership_delete_{unique}");
    let position_id = format!("iamp_membership_delete_{unique}");
    let position_assignment_id = format!("iampa_membership_delete_{unique}");
    let organization_session_id = format!("iams_membership_delete_org_{unique}");
    let tenant_session_id = format!("iams_membership_delete_tenant_{unique}");
    let report_session_id = format!("iams_membership_delete_report_{unique}");
    let role_id = format!("iamr_membership_delete_{unique}");
    let membership_binding_id = format!("iamrb_membership_delete_{unique}");
    let membership_tenant_binding_id = format!("iamrb_membership_tenant_delete_{unique}");
    let membership_foreign_binding_id = format!("iamrb_membership_foreign_delete_{unique}");
    let user_binding_id = format!("iamrb_user_delete_{unique}");
    let group_binding_id = format!("iamrb_group_delete_{unique}");
    let group_id = format!("iamg_membership_delete_{unique}");
    let foreign_binding_id = format!("iamrb_foreign_delete_{unique}");
    let now = chrono::Utc::now().to_rfc3339();

    let manager_membership_id: String = sqlx::query_scalar(
        "SELECT id FROM iam_organization_membership \
         WHERE tenant_id = $1 AND organization_id = $2 AND user_id = $3 AND status = 'active' \
         ORDER BY is_primary DESC LIMIT 1",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&owner_id)
    .fetch_one(&pg)
    .await
    .expect("find integration owner membership");

    // The other-tenant fixture user carries a tenant FK; its tenant row
    // must exist before the user insert below.
    sqlx::query(
        "INSERT INTO iam_tenant (id, code, name, status, created_at, updated_at) \
         VALUES ($1, $1, 'Membership Delete Other Tenant', 'active', $2, $2) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&other_tenant_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert membership delete other tenant fixture");
    for (user_id, username) in [
        (&target_user_id, format!("membership_delete_{unique}")),
        (&report_user_id, format!("membership_report_{unique}")),
        (&foreign_user_id, format!("membership_foreign_{unique}")),
        (&other_tenant_user_id, format!("membership_other_{unique}")),
    ] {
        let tenant_id = if user_id == &other_tenant_user_id {
            &other_tenant_id
        } else {
            DEFAULT_IAM_TENANT_ID
        };
        sqlx::query(
            "INSERT INTO iam_user \
                (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'active', 0, $5, $5)",
        )
        .bind(user_id)
        .bind(tenant_id)
        .bind(&username)
        .bind(format!("Membership Delete Fixture {username}"))
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert membership delete user fixture");
    }

    for (organization_id, tenant_id) in [
        (&foreign_organization_id, DEFAULT_IAM_TENANT_ID),
        (&other_tenant_organization_id, &other_tenant_id),
    ] {
        sqlx::query(
            "INSERT INTO iam_organization \
                (id, tenant_id, code, name, organization_kind, tenant_boundary_kind, \
                 data_boundary_kind, verification_status, path, status, created_at, updated_at) \
             VALUES ($1, $2, $1, 'Membership Delete Foreign Organization', 'enterprise', 'tenant', \
                     'organization', 'verified', $1, 'active', $3, $3)",
        )
        .bind(organization_id)
        .bind(tenant_id)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert membership delete organization fixture");
    }

    for (membership_id, user_id, organization_id, tenant_id, manager_id) in [
        (
            &target_membership_id,
            &target_user_id,
            INTEGRATION_ORGANIZATION_ID,
            DEFAULT_IAM_TENANT_ID,
            Some(&manager_membership_id),
        ),
        (
            &report_membership_id,
            &report_user_id,
            INTEGRATION_ORGANIZATION_ID,
            DEFAULT_IAM_TENANT_ID,
            Some(&target_membership_id),
        ),
        (
            &foreign_membership_id,
            &foreign_user_id,
            foreign_organization_id.as_str(),
            DEFAULT_IAM_TENANT_ID,
            None,
        ),
        (
            &other_tenant_membership_id,
            &other_tenant_user_id,
            other_tenant_organization_id.as_str(),
            other_tenant_id.as_str(),
            None,
        ),
    ] {
        sqlx::query(
            "INSERT INTO iam_organization_membership \
                (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
                 joined_at, reports_to_membership_id, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'member', $5, 'active', $6, $7, $6, $6)",
        )
        .bind(membership_id)
        .bind(tenant_id)
        .bind(organization_id)
        .bind(user_id)
        .bind(i32::from(membership_id == &target_membership_id))
        .bind(&now)
        .bind(manager_id)
        .execute(&pg)
        .await
        .expect("insert membership delete relationship fixture");
    }

    let session_expires_at = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
    for (session_id, session_organization_id, login_scope, session_user_id) in [
        (
            &organization_session_id,
            INTEGRATION_ORGANIZATION_ID,
            "ORGANIZATION",
            &target_user_id,
        ),
        (&tenant_session_id, "0", "TENANT", &target_user_id),
        (
            &report_session_id,
            INTEGRATION_ORGANIZATION_ID,
            "ORGANIZATION",
            &report_user_id,
        ),
    ] {
        sqlx::query(
            "INSERT INTO iam_session \
                (id, tenant_id, organization_id, login_scope, user_id, principal_kind, principal_id, \
                 app_id, environment, \
                 deployment_mode, auth_level, auth_token_hash, auth_token_kid, access_token_hash, \
                 access_token_kid, sharding_key, sharding_strategy, data_scope_json, \
                 permission_scope_json, scope_kind, expires_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, 'user', $5, $6, 'dev', 'standalone', 'password', $7, 'test-kid', \
                     $8, 'test-kid', $2, 'tenant', '{}', '{}', \
                     CASE WHEN $3 = '0' THEN 'TENANT' ELSE 'ORGANIZATION' END, $9, $10, $10)",
        )
        .bind(session_id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(session_organization_id)
        .bind(login_scope)
        .bind(session_user_id)
        .bind(backend_postgres_bootstrap::INTEGRATION_DEPLOY_APPLICATION_ID)
        .bind(format!("auth-{session_id}"))
        .bind(format!("access-{session_id}"))
        .bind(&session_expires_at)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert membership delete session fixture");
    }

    sqlx::query(
        "INSERT INTO iam_department \
            (id, tenant_id, organization_id, code, name, department_kind, path, \
             manager_membership_id, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Membership Delete Department', 'department', $1, $4, \
                 'active', $5, $5)",
    )
    .bind(&department_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&target_membership_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert membership delete department fixture");

    sqlx::query(
        "INSERT INTO iam_department_assignment \
            (id, tenant_id, organization_id, organization_membership_id, department_id, user_id, \
             assignment_kind, is_primary, effective_from, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'standard', 1, $7, 'active', $7, $7)",
    )
    .bind(&assignment_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&target_membership_id)
    .bind(&department_id)
    .bind(&target_user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert membership delete department assignment fixture");

    sqlx::query(
        "INSERT INTO iam_position \
            (id, tenant_id, organization_id, department_id, code, name, position_kind, status, \
             created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $1, 'Membership Delete Position', 'staff', 'active', $5, $5)",
    )
    .bind(&position_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&department_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert membership delete position fixture");

    sqlx::query(
        "INSERT INTO iam_position_assignment \
            (id, tenant_id, organization_id, department_assignment_id, position_id, user_id, \
             is_primary, effective_from, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 1, $7, 'active', $7, $7)",
    )
    .bind(&position_assignment_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&assignment_id)
    .bind(&position_id)
    .bind(&target_user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert membership delete position assignment fixture");

    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Membership Delete Role', 'active', $3, $3)",
    )
    .bind(&role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert membership delete role fixture");

    sqlx::query(
        "INSERT INTO iam_group (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Membership Delete Group', 'active', $4, $4)",
    )
    .bind(&group_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert membership delete group fixture");

    // One fixture row is a legacy cross-organization membership binding
    // (principal in the integration org, binding in the foreign org) that
    // current writes reject; it exists to prove membership deletion still
    // revokes it. Load it with the principal-integrity trigger disabled,
    // then restore the trigger before exercising the API.
    sqlx::query(
        "ALTER TABLE iam_role_binding DISABLE TRIGGER trg_iam_role_binding_principal_integrity",
    )
    .execute(&pg)
    .await
    .expect("disable binding principal trigger for legacy cross-org fixture");
    for (binding_id, principal_kind, principal_id, organization_id, scope_kind, scope_id) in [
        (
            &membership_binding_id,
            "organization_membership",
            target_membership_id.as_str(),
            INTEGRATION_ORGANIZATION_ID,
            "organization",
            INTEGRATION_ORGANIZATION_ID,
        ),
        (
            &membership_tenant_binding_id,
            "organization_membership",
            target_membership_id.as_str(),
            "0",
            "tenant",
            "0",
        ),
        (
            &membership_foreign_binding_id,
            "organization_membership",
            target_membership_id.as_str(),
            foreign_organization_id.as_str(),
            "organization",
            foreign_organization_id.as_str(),
        ),
        (
            &user_binding_id,
            "user",
            target_user_id.as_str(),
            INTEGRATION_ORGANIZATION_ID,
            "organization",
            INTEGRATION_ORGANIZATION_ID,
        ),
        (
            &group_binding_id,
            "group",
            group_id.as_str(),
            INTEGRATION_ORGANIZATION_ID,
            "organization",
            INTEGRATION_ORGANIZATION_ID,
        ),
        (
            &foreign_binding_id,
            "organization_membership",
            foreign_membership_id.as_str(),
            foreign_organization_id.as_str(),
            "organization",
            foreign_organization_id.as_str(),
        ),
    ] {
        sqlx::query(
            "INSERT INTO iam_role_binding \
                (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
                 scope_kind, scope_id, effect, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $8, $9, 'allow', 'active', $7, $7)",
        )
        .bind(binding_id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(&role_id)
        .bind(principal_kind)
        .bind(principal_id)
        .bind(&now)
        .bind(scope_kind)
        .bind(scope_id)
        .execute(&pg)
        .await
        .expect("insert membership delete role binding fixture");
    }
    sqlx::query(
        "ALTER TABLE iam_role_binding ENABLE TRIGGER trg_iam_role_binding_principal_integrity",
    )
    .execute(&pg)
    .await
    .expect("restore binding principal trigger after legacy fixture");

    let router = build_backend_integration_business_router().await;
    let target_path =
        format!("/backend/v3/api/iam/organization_memberships/{target_membership_id}");
    let membership_path =
        format!("/backend/v3/api/iam/organization_memberships/{target_membership_id}");

    for (manager_id, expected_status, error_code) in [
        (
            target_membership_id.as_str(),
            StatusCode::BAD_REQUEST,
            "cannot report to itself",
        ),
        (
            report_membership_id.as_str(),
            StatusCode::BAD_REQUEST,
            "would create a cycle",
        ),
        (
            foreign_membership_id.as_str(),
            StatusCode::BAD_REQUEST,
            "manager must belong to the same organization",
        ),
        (
            "missing-manager",
            StatusCode::NOT_FOUND,
            "does not reference an active membership",
        ),
    ] {
        let body = json!({ "reportsToMembershipId": manager_id }).to_string();
        let (status, text, _, _) = backend_request_with_context(
            router.clone(),
            Method::PATCH,
            &membership_path,
            Some(INTEGRATION_ORGANIZATION_ID),
            Some(&body),
        )
        .await;
        assert_eq!(status, expected_status, "{text}");
        assert!(text.contains(error_code), "{text}");
    }

    let body = json!({ "organizationId": foreign_organization_id }).to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::PATCH,
        &membership_path,
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    assert!(
        text.contains(
            "membership identity and organization fields cannot be changed through update"
        ),
        "{text}"
    );

    for (body, error_code) in [
        (
            json!({
                "organizationId": INTEGRATION_ORGANIZATION_ID,
                "userId": &report_user_id,
                "departmentId": &department_id,
                "organizationMembershipId": &target_membership_id,
            }),
            "assignment user must match the organization membership",
        ),
        (
            json!({
                "organizationId": &foreign_organization_id,
                "userId": &target_user_id,
                "departmentId": &department_id,
                "organizationMembershipId": &target_membership_id,
            }),
            "assignment organization must match the organization membership",
        ),
    ] {
        let (status, text, _, _) = backend_request_with_context(
            router.clone(),
            Method::POST,
            "/backend/v3/api/iam/department_assignments",
            Some(INTEGRATION_ORGANIZATION_ID),
            Some(&body.to_string()),
        )
        .await;
        assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
        assert!(text.contains(error_code), "{text}");
    }

    let body = json!({
        "organizationId": INTEGRATION_ORGANIZATION_ID,
        "departmentAssignmentId": &assignment_id,
        "positionId": &position_id,
        "userId": &report_user_id,
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/position_assignments",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    assert!(
        text.contains("assignment user must match the organization membership"),
        "{text}"
    );

    let (status, text, _, _) =
        backend_request_with_context(router.clone(), Method::DELETE, &target_path, None, None)
            .await;
    assert_eq!(StatusCode::FORBIDDEN, status, "{text}");

    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/organization_memberships/{foreign_membership_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");

    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/organization_memberships/{other_tenant_membership_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");

    let denied_audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_audit_event \
         WHERE tenant_id = $1 AND action = 'iam_organization_membership.delete' \
           AND resource_id IN ($2, $3, $4)",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&target_membership_id)
    .bind(&foreign_membership_id)
    .bind(&other_tenant_membership_id)
    .fetch_one(&pg)
    .await
    .expect("count denied membership delete audit events");
    assert_eq!(denied_audit_count, 0);

    let (status, text, _, content_type) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &target_path,
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::NO_CONTENT, status, "{text}");
    assert!(
        text.is_empty(),
        "membership DELETE must return an empty body: {text}"
    );
    assert!(
        content_type.is_none(),
        "membership DELETE must not return JSON: {content_type:?}"
    );

    let membership = sqlx::query(
        "SELECT status, left_at, is_primary, reports_to_membership_id \
         FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&target_membership_id)
    .fetch_one(&pg)
    .await
    .expect("read deactivated membership");
    assert_eq!(membership.get::<String, _>("status"), "inactive");
    assert!(membership.get::<Option<String>, _>("left_at").is_some());
    assert_eq!(membership.get::<i32, _>("is_primary"), 0);
    assert_eq!(
        membership.get::<Option<String>, _>("reports_to_membership_id"),
        None
    );

    for (session_id, should_be_revoked) in [
        (&organization_session_id, true),
        (&tenant_session_id, false),
        (&report_session_id, false),
    ] {
        let revoked_at: Option<String> = sqlx::query_scalar(
            "SELECT revoked_at FROM iam_session WHERE tenant_id = $1 AND id = $2",
        )
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(session_id)
        .fetch_one(&pg)
        .await
        .expect("read session after membership removal");
        assert_eq!(
            revoked_at.is_some(),
            should_be_revoked,
            "session {session_id}"
        );
    }

    let assignment = sqlx::query(
        "SELECT status, is_primary, effective_to FROM iam_department_assignment \
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&assignment_id)
    .fetch_one(&pg)
    .await
    .expect("read deactivated department assignment");
    assert_eq!(assignment.get::<String, _>("status"), "inactive");
    assert_eq!(assignment.get::<i32, _>("is_primary"), 0);
    assert!(assignment
        .get::<Option<String>, _>("effective_to")
        .is_some());

    let position_assignment = sqlx::query(
        "SELECT status, is_primary, effective_to FROM iam_position_assignment \
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&position_assignment_id)
    .fetch_one(&pg)
    .await
    .expect("read deactivated position assignment");
    assert_eq!(position_assignment.get::<String, _>("status"), "inactive");
    assert_eq!(position_assignment.get::<i32, _>("is_primary"), 0);
    assert!(position_assignment
        .get::<Option<String>, _>("effective_to")
        .is_some());

    for binding_id in [
        &membership_binding_id,
        &membership_tenant_binding_id,
        &membership_foreign_binding_id,
        &user_binding_id,
        &group_binding_id,
        &foreign_binding_id,
    ] {
        let binding_status: String = sqlx::query_scalar(
            "SELECT status FROM iam_role_binding WHERE tenant_id = $1 AND id = $2",
        )
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(binding_id)
        .fetch_one(&pg)
        .await
        .expect("read role binding after membership removal");
        // Membership-principal bindings are revoked by the delete handler
        // in every organization; the organization-scoped user binding is
        // revoked by the membership lifecycle trigger (its membership in
        // that organization just ended). Group and foreign-organization
        // bindings survive.
        let expected = if [
            &membership_binding_id,
            &membership_tenant_binding_id,
            &membership_foreign_binding_id,
            &user_binding_id,
        ]
        .contains(&binding_id)
        {
            "revoked"
        } else {
            "active"
        };
        assert_eq!(binding_status, expected, "binding {binding_id}");
    }

    let manager_reference: Option<String> = sqlx::query_scalar(
        "SELECT manager_membership_id FROM iam_department WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&department_id)
    .fetch_one(&pg)
    .await
    .expect("read department manager reference");
    assert_eq!(manager_reference, None);

    let report_reference: Option<String> = sqlx::query_scalar(
        "SELECT reports_to_membership_id FROM iam_organization_membership \
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&report_membership_id)
    .fetch_one(&pg)
    .await
    .expect("read direct report reference");
    assert_eq!(report_reference, None);

    let user =
        sqlx::query("SELECT status, is_deleted FROM iam_user WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&target_user_id)
            .fetch_one(&pg)
            .await
            .expect("read global user after membership removal");
    assert_eq!(user.get::<String, _>("status"), "active");
    assert_eq!(user.get::<i32, _>("is_deleted"), 0);

    for (membership_id, tenant_id) in [
        (&foreign_membership_id, DEFAULT_IAM_TENANT_ID),
        (&other_tenant_membership_id, other_tenant_id.as_str()),
    ] {
        let status: String = sqlx::query_scalar(
            "SELECT status FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(membership_id)
        .fetch_one(&pg)
        .await
        .expect("read out-of-scope membership after denied removal");
        assert_eq!(status, "active");
    }

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_audit_event \
         WHERE tenant_id = $1 AND action = 'iam_organization_membership.delete' AND resource_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&target_membership_id)
    .fetch_one(&pg)
    .await
    .expect("count membership delete audit events");
    assert_eq!(audit_count, 1);

    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &target_path,
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    let repeated_audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_audit_event \
         WHERE tenant_id = $1 AND action = 'iam_organization_membership.delete' AND resource_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&target_membership_id)
    .fetch_one(&pg)
    .await
    .expect("count membership delete audit events after retry");
    assert_eq!(repeated_audit_count, 1);

    let body = json!({ "status": "active" }).to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::PATCH,
        &membership_path,
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    assert!(text.contains("organization membership not found"), "{text}");

    for (path, body, error_code) in [
        (
            format!("/backend/v3/api/iam/department_assignments/{assignment_id}"),
            json!({ "status": "active" }),
            "organization membership must be active",
        ),
        (
            format!("/backend/v3/api/iam/position_assignments/{position_assignment_id}"),
            json!({ "status": "active" }),
            "organization membership must be active",
        ),
    ] {
        let (status, text, _, _) = backend_request_with_context(
            router.clone(),
            Method::PATCH,
            &path,
            Some(INTEGRATION_ORGANIZATION_ID),
            Some(&body.to_string()),
        )
        .await;
        assert_eq!(StatusCode::CONFLICT, status, "{text}");
        assert!(text.contains(error_code), "{text}");
    }

    let body = json!({
        "organizationId": INTEGRATION_ORGANIZATION_ID,
        "userId": &target_user_id,
        "departmentId": &department_id,
        "organizationMembershipId": &target_membership_id,
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/department_assignments",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert_eq!(StatusCode::CONFLICT, status, "{text}");
    assert!(
        text.contains("organization membership must be active"),
        "{text}"
    );

    let body = json!({
        "organizationId": INTEGRATION_ORGANIZATION_ID,
        "departmentAssignmentId": &assignment_id,
        "positionId": &position_id,
        "userId": &target_user_id,
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/position_assignments",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert_eq!(StatusCode::CONFLICT, status, "{text}");
    assert!(
        text.contains("organization membership must be active"),
        "{text}"
    );

    let report_membership_path =
        format!("/backend/v3/api/iam/organization_memberships/{report_membership_id}");
    let body = json!({ "status": "inactive", "membershipKind": "member" }).to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::PATCH,
        &report_membership_path,
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    let report_membership: (String, Option<String>) = sqlx::query_as(
        "SELECT status, left_at FROM iam_organization_membership \
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&report_membership_id)
    .fetch_one(&pg)
    .await
    .expect("read membership deactivated through update");
    assert_eq!(report_membership.0, "inactive");
    assert!(report_membership.1.is_some());
    let report_session_revoked_at: Option<String> =
        sqlx::query_scalar("SELECT revoked_at FROM iam_session WHERE tenant_id = $1 AND id = $2")
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(&report_session_id)
            .fetch_one(&pg)
            .await
            .expect("read session after membership update deactivation");
    assert!(report_session_revoked_at.is_some());
    let update_audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_audit_event \
         WHERE tenant_id = $1 AND action = 'iam_organization_membership.update' \
           AND resource_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&report_membership_id)
    .fetch_one(&pg)
    .await
    .expect("count membership update deactivation audit events");
    assert_eq!(update_audit_count, 1);

    sqlx::query("DELETE FROM iam_position_assignment WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&position_assignment_id)
        .execute(&pg)
        .await
        .expect("clean membership delete position assignment fixture");
    sqlx::query("DELETE FROM iam_department_assignment WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&assignment_id)
        .execute(&pg)
        .await
        .expect("clean membership delete department assignment fixture");
    // Position rows reference the department, so they are removed first.
    sqlx::query("DELETE FROM iam_position WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&position_id)
        .execute(&pg)
        .await
        .expect("clean membership delete position fixture");
    sqlx::query("DELETE FROM iam_department WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&department_id)
        .execute(&pg)
        .await
        .expect("clean membership delete department fixture");
    sqlx::query(
        "DELETE FROM iam_role_binding WHERE tenant_id = $1 AND id IN ($2, $3, $4, $5, $6, $7)",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&membership_binding_id)
    .bind(&membership_tenant_binding_id)
    .bind(&membership_foreign_binding_id)
    .bind(&user_binding_id)
    .bind(&group_binding_id)
    .bind(&foreign_binding_id)
    .execute(&pg)
    .await
    .expect("clean membership delete role binding fixtures");
    sqlx::query(
        "DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id IN ($2, $3, $4)",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&target_membership_id)
    .bind(&report_membership_id)
    .bind(&foreign_membership_id)
    .execute(&pg)
    .await
    .expect("clean membership delete relationship fixtures");
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(&other_tenant_id)
        .bind(&other_tenant_membership_id)
        .execute(&pg)
        .await
        .expect("clean foreign-tenant membership delete fixture");
    sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&role_id)
        .execute(&pg)
        .await
        .expect("clean membership delete role fixture");
    sqlx::query("DELETE FROM iam_session WHERE tenant_id = $1 AND id IN ($2, $3, $4)")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&organization_session_id)
        .bind(&tenant_session_id)
        .bind(&report_session_id)
        .execute(&pg)
        .await
        .expect("clean membership delete session fixtures");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id IN ($2, $3, $4)")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&target_user_id)
        .bind(&report_user_id)
        .bind(&foreign_user_id)
        .execute(&pg)
        .await
        .expect("clean membership delete user fixtures");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(&other_tenant_id)
        .bind(&other_tenant_user_id)
        .execute(&pg)
        .await
        .expect("clean foreign-tenant membership delete user fixture");
    sqlx::query("DELETE FROM iam_organization WHERE tenant_id = $1 AND id IN ($2, $3)")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&foreign_organization_id)
        .bind(&other_tenant_organization_id)
        .execute(&pg)
        .await
        .expect("clean membership delete organization fixtures");
    sqlx::query("DELETE FROM iam_organization WHERE tenant_id = $1 AND id = $2")
        .bind(&other_tenant_id)
        .bind(&other_tenant_organization_id)
        .execute(&pg)
        .await
        .expect("clean foreign-tenant membership delete organization fixture");
    sqlx::query(
        "DELETE FROM iam_audit_event WHERE tenant_id = $1 \
         AND action = 'iam_organization_membership.delete' AND resource_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&target_membership_id)
    .execute(&pg)
    .await
    .expect("clean membership delete audit fixture");
    sqlx::query(
        "DELETE FROM iam_audit_event WHERE tenant_id = $1 \
         AND action = 'iam_organization_membership.update' AND resource_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&report_membership_id)
    .execute(&pg)
    .await
    .expect("clean membership update audit fixture");
}

async fn backend_request_with_context(
    router: axum::Router,
    method: Method,
    path: &str,
    organization_id: Option<&str>,
    body: Option<&str>,
) -> (StatusCode, String, Value, Option<String>) {
    let mut principal = WebRequestPrincipal::builder()
        .tenant_id(DEFAULT_IAM_TENANT_ID)
        .user_id("1")
        .login_scope(if organization_id.is_some() {
            WebLoginScope::Organization
        } else {
            WebLoginScope::Tenant
        })
        .organization_id(organization_id.map(str::to_owned))
        .app_id(backend_postgres_bootstrap::INTEGRATION_DEPLOY_APPLICATION_ID)
        .build();
    if organization_id.is_none() {
        // The builder applies the tenant sentinel; this branch must stay absent.
        principal.tenancy.organization_id = None;
    }
    let context = WebRequestContext {
        request_id: ServerRequestId(format!("req-{}", Uuid::now_v7().simple())),
        api_surface: WebApiSurface::BackendApi,
        auth_mode: WebAuthMode::DualToken,
        principal: Some(principal),
        transport: WebTransportFacts {
            path: path.to_owned(),
            method: method.as_str().to_owned(),
            auth_token_present: true,
            access_token_present: true,
            api_key_present: false,
            ingress_token_present: false,
            oauth_bearer_present: false,
            agent_token_present: false,
        },
        locale: None,
        client_kind: None,
        operation: None,
        trace_id: None,
        idempotency_key: None,
    };
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.unwrap_or_default().to_owned()))
        .unwrap();
    request.extensions_mut().insert(context);
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body_text = String::from_utf8(bytes.to_vec()).unwrap();
    let payload = serde_json::from_str(&body_text).unwrap_or(Value::Null);
    (status, body_text, payload, content_type)
}

#[tokio::test]
async fn backend_postgres_audit_events_project_actor_name_without_dropping_actor_id() {
    use backend_postgres_bootstrap::{
        configure_backend_integration_runtime_env, INTEGRATION_ORGANIZATION_ID,
    };
    use sdkwork_routes_iam_backend_api::build_sdkwork_iam_backend_api_business_router_with_pool;

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_audit_events_project_actor_name_without_dropping_actor_id: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pool = sdkwork_database_sqlx::create_pool_from_env("IAM")
        .await
        .expect("connect backend integration PostgreSQL pool")
        .expect("backend integration PostgreSQL pool is configured");
    let pg = pool
        .as_postgres()
        .expect("backend integration PostgreSQL pool")
        .clone();
    let router = build_sdkwork_iam_backend_api_business_router_with_pool(pool)
        .expect("build backend integration business router");

    let unique = Uuid::now_v7().simple().to_string();
    let actor_id = format!("iamu_audit_actor_{unique}");
    let actor_name = "审计操作人";
    let event_id = format!("iamae_audit_name_{unique}");
    let anonymous_event_id = format!("iamae_audit_anonymous_{unique}");
    let action = format!("iam.audit.{unique}");
    let now = chrono::Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO iam_user \
            (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'active', 0, $5, $5)",
    )
    .bind(&actor_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&actor_id)
    .bind(actor_name)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert audit actor fixture");

    for (id, actor_user_id) in [
        (event_id.as_str(), Some(actor_id.as_str())),
        (anonymous_event_id.as_str(), None),
    ] {
        sqlx::query(
            "INSERT INTO iam_audit_event \
                (id, tenant_id, organization_id, actor_user_id, action, resource_type, \
                 resource_id, environment, detail_json, created_at) \
             VALUES ($1, $2, $3, $4, $5, 'iam_user', $1, 'production', '{}', $6)",
        )
        .bind(id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(INTEGRATION_ORGANIZATION_ID)
        .bind(actor_user_id)
        .bind(&action)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert audit event fixture");
    }

    let list_path = format!(
        "/backend/v3/api/iam/audit_events?page=1&page_size=20&q={}",
        unique
    );
    let (list_status, list_text, list_payload, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &list_path,
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::OK, list_status, "{list_text}");
    let items = list_payload["data"]["items"]
        .as_array()
        .expect("audit event list items");
    let listed = items
        .iter()
        .find(|item| item["id"] == event_id)
        .expect("audit event with named actor");
    assert_eq!(listed["actorUserId"], actor_id);
    assert_eq!(listed["actorName"], actor_name);
    let anonymous = items
        .iter()
        .find(|item| item["id"] == anonymous_event_id)
        .expect("audit event without actor");
    assert!(anonymous["actorUserId"].is_null());
    assert!(anonymous["actorName"].is_null());

    let detail_path = format!("/backend/v3/api/iam/audit_events/{event_id}");
    let (detail_status, detail_text, detail_payload, _) = backend_request_with_context(
        router,
        Method::GET,
        &detail_path,
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(StatusCode::OK, detail_status, "{detail_text}");
    assert_eq!(detail_payload["data"]["item"]["actorUserId"], actor_id);
    assert_eq!(detail_payload["data"]["item"]["actorName"], actor_name);

    let _ = sqlx::query("DELETE FROM iam_audit_event WHERE id = $1 OR id = $2")
        .bind(&event_id)
        .bind(&anonymous_event_id)
        .execute(&pg)
        .await;
    let _ = sqlx::query("DELETE FROM iam_user WHERE id = $1")
        .bind(&actor_id)
        .execute(&pg)
        .await;
}

#[tokio::test]
async fn backend_postgres_role_binding_create_and_update_validate_all_principal_kinds() {
    use backend_postgres_bootstrap::{
        configure_backend_integration_runtime_env, integration_access_credential_request_body,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };
    use sdkwork_iam_bootstrap::DEFAULT_IAM_ORGANIZATION_ID;

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_role_binding_create_and_update_validate_all_principal_kinds: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    let owner_id = seed_backend_integration_bootstrap_owner(&pg).await;
    let router = build_sdkwork_iam_backend_api_router_from_env().await;
    let credential_body = integration_access_credential_request_body();
    let (credential_status, credential_text, credential_payload) = request_backend_route(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/access_credentials",
        Some(&credential_body),
    )
    .await;
    assert_eq!(StatusCode::OK, credential_status, "{credential_text}");
    let auth_token = credential_payload["data"]["authToken"]
        .as_str()
        .expect("auth token")
        .to_owned();
    let access_token = credential_payload["data"]["accessToken"]
        .as_str()
        .expect("access token")
        .to_owned();

    let unique = Uuid::now_v7().to_string();
    let role_id = format!("role-principal-integrity-{unique}");
    let foreign_tenant_id = format!("tenant-principal-foreign-{unique}");
    let foreign_user_id = format!("iamu-foreign-{unique}");
    let foreign_group_id = format!("iamg-foreign-{unique}");
    let foreign_account_id = format!("iamsa-foreign-{unique}");
    let foreign_membership_id = format!("iamom-foreign-{unique}");
    let disabled_user_id = format!("iamu-disabled-{unique}");
    let disabled_group_id = format!("iamg-disabled-{unique}");
    let disabled_account_id = format!("iamsa-disabled-{unique}");
    let disabled_membership_id = format!("iamom-disabled-{unique}");
    let mismatch_user_id = format!("iamu-mismatch-{unique}");
    let mismatch_group_id = format!("iamg-mismatch-{unique}");
    let mismatch_account_id = format!("iamsa-mismatch-{unique}");
    let mismatch_membership_id = format!("iamom-mismatch-{unique}");
    let group_id = format!("iamg-valid-{unique}");
    let account_id = format!("iamsa-valid-{unique}");
    let membership_id = format!("iamom_owner_{owner_id}");
    let department_id = format!("iamd-principal-{unique}");
    let now = chrono::Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Principal integrity test', 'active', $3, $3)",
    )
    .bind(&role_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert principal integrity role");

    // The foreign tenant must exist as a row: iam_user carries a tenant FK
    // since the principal-integrity migration, unlike the fixture era.
    sqlx::query(
        "INSERT INTO iam_tenant (id, code, name, status, created_at, updated_at) \
         VALUES ($1, $1, 'Foreign Principal Tenant', 'active', $2, $2) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&foreign_tenant_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert foreign principal tenant fixture");
    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Foreign Principal', 'active', 0, $3, $3)",
    )
    .bind(&foreign_user_id)
    .bind(&foreign_tenant_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert foreign principal user");
    sqlx::query(
        "INSERT INTO iam_group (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Foreign Principal Group', 'active', $3, $3)",
    )
    .bind(&foreign_group_id)
    .bind(&foreign_tenant_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert foreign principal group");
    sqlx::query(
        "INSERT INTO iam_service_account (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Foreign Principal Account', 'active', $3, $3)",
    )
    .bind(&foreign_account_id)
    .bind(&foreign_tenant_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert foreign principal service account");
    // Membership rows carry an organization FK; the foreign tenant needs
    // its own organization row before the foreign membership lands.
    // (The global '0' organization id is already taken by the default
    // tenant's root row, so the foreign tenant gets a dedicated id.)
    let foreign_organization_id = format!("iamorg-foreign-{unique}");
    sqlx::query(
        "INSERT INTO iam_organization \
         (id, tenant_id, code, name, organization_kind, tenant_boundary_kind, \
          data_boundary_kind, verification_status, path, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Foreign Root', 'enterprise', 'shared', \
                 'organization', 'unverified', '/foreign-root', 'active', $3, $3) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&foreign_organization_id)
    .bind(&foreign_tenant_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert foreign tenant root organization fixture");
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'active', $5, $5, $5)",
    )
    .bind(&foreign_membership_id)
    .bind(&foreign_tenant_id)
    .bind(&foreign_organization_id)
    .bind(&foreign_user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert foreign principal membership");

    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Disabled Principal', 'disabled', 0, $3, $3)",
    )
    .bind(&disabled_user_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert disabled principal user");
    sqlx::query(
        "INSERT INTO iam_group (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Disabled Principal Group', 'disabled', $3, $3)",
    )
    .bind(&disabled_group_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert disabled principal group");
    sqlx::query(
        "INSERT INTO iam_service_account (id, tenant_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Disabled Principal Account', 'disabled', $3, $3)",
    )
    .bind(&disabled_account_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert disabled principal service account");
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'disabled', $5, $5, $5)",
    )
    .bind(&disabled_membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&disabled_user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert disabled principal membership");

    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $1, 'Mismatched Principal', 'active', 0, $3, $3)",
    )
    .bind(&mismatch_user_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert organization-mismatched principal user");
    sqlx::query(
        "INSERT INTO iam_group (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Mismatched Principal Group', 'active', $4, $4)",
    )
    .bind(&mismatch_group_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert organization-mismatched principal group");
    sqlx::query(
        "INSERT INTO iam_service_account (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Mismatched Principal Account', 'active', $4, $4)",
    )
    .bind(&mismatch_account_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert organization-mismatched principal service account");
    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'active', $5, $5, $5)",
    )
    .bind(&mismatch_membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(&mismatch_user_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert organization-mismatched principal membership");

    sqlx::query(
        "INSERT INTO iam_group (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Valid Principal Group', 'active', $4, $4)",
    )
    .bind(&group_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert valid principal group");
    sqlx::query(
        "INSERT INTO iam_service_account (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Valid Principal Account', 'active', $4, $4)",
    )
    .bind(&account_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert valid principal service account");
    sqlx::query(
        "INSERT INTO iam_department \
            (id, tenant_id, organization_id, code, name, department_kind, path, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Principal Department', 'team', $4, 'active', $5, $5)",
    )
    .bind(&department_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(format!("/{department_id}"))
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert principal department");

    let invalid_cases = [
        (
            "user",
            format!("missing-user-{unique}"),
            StatusCode::CONFLICT,
        ),
        (
            "group",
            format!("missing-group-{unique}"),
            StatusCode::CONFLICT,
        ),
        (
            "service_account",
            format!("missing-account-{unique}"),
            StatusCode::CONFLICT,
        ),
        (
            "organization_membership",
            format!("missing-membership-{unique}"),
            StatusCode::CONFLICT,
        ),
        ("user", foreign_user_id.clone(), StatusCode::CONFLICT),
        ("group", foreign_group_id.clone(), StatusCode::CONFLICT),
        (
            "service_account",
            foreign_account_id.clone(),
            StatusCode::CONFLICT,
        ),
        (
            "organization_membership",
            foreign_membership_id.clone(),
            StatusCode::CONFLICT,
        ),
        ("user", disabled_user_id.clone(), StatusCode::CONFLICT),
        ("group", disabled_group_id.clone(), StatusCode::CONFLICT),
        (
            "service_account",
            disabled_account_id.clone(),
            StatusCode::CONFLICT,
        ),
        (
            "organization_membership",
            disabled_membership_id.clone(),
            StatusCode::CONFLICT,
        ),
        ("user", mismatch_user_id.clone(), StatusCode::BAD_REQUEST),
        ("group", mismatch_group_id.clone(), StatusCode::BAD_REQUEST),
        (
            "service_account",
            mismatch_account_id.clone(),
            StatusCode::BAD_REQUEST,
        ),
        (
            "organization_membership",
            mismatch_membership_id.clone(),
            StatusCode::BAD_REQUEST,
        ),
    ];

    let valid_cases = [
        ("user", owner_id.clone()),
        ("group", group_id.clone()),
        ("service_account", account_id.clone()),
        ("organization_membership", membership_id.clone()),
    ];
    let mut binding_id = String::new();
    for (index, (principal_kind, principal_id)) in valid_cases.iter().enumerate() {
        let mut body = serde_json::json!({
            "principalKind": principal_kind,
            "principalId": principal_id,
            "scopeKind": "organization",
            "scopeId": INTEGRATION_ORGANIZATION_ID,
            "effect": "deny"
        });
        if index == 0 {
            body["roleId"] = serde_json::json!(role_id);
        }
        let body = body.to_string();
        let (status, text, payload) = if index == 0 {
            let (status, text, payload, _) = authenticated_backend_request(
                router.clone(),
                Method::POST,
                "/backend/v3/api/iam/role_bindings",
                &auth_token,
                &access_token,
                Some(&body),
            )
            .await;
            (status, text, Some(payload))
        } else {
            let (status, text, payload, _) = authenticated_backend_request(
                router.clone(),
                Method::PATCH,
                &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
                &auth_token,
                &access_token,
                Some(&body),
            )
            .await;
            (status, text, Some(payload))
        };
        let expected = if index == 0 {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        };
        assert_eq!(expected, status, "valid {principal_kind} principal: {text}");
        binding_id = payload.expect("binding response")["data"]["item"]["id"]
            .as_str()
            .expect("binding id")
            .to_owned();
    }

    for (principal_kind, principal_id, expected_status) in &invalid_cases {
        let create_body = serde_json::json!({
            "roleId": role_id,
            "principalKind": principal_kind,
            "principalId": principal_id,
            "scopeKind": "organization",
            "scopeId": INTEGRATION_ORGANIZATION_ID,
            "effect": "deny"
        })
        .to_string();
        let (status, text, _, _) = authenticated_backend_request(
            router.clone(),
            Method::POST,
            "/backend/v3/api/iam/role_bindings",
            &auth_token,
            &access_token,
            Some(&create_body),
        )
        .await;
        assert_eq!(
            *expected_status, status,
            "create {principal_kind}/{principal_id}: {text}"
        );

        let update_body = serde_json::json!({
            "principalKind": principal_kind,
            "principalId": principal_id
        })
        .to_string();
        let (status, text, _, _) = authenticated_backend_request(
            router.clone(),
            Method::PATCH,
            &format!("/backend/v3/api/iam/role_bindings/{binding_id}"),
            &auth_token,
            &access_token,
            Some(&update_body),
        )
        .await;
        assert_eq!(
            *expected_status, status,
            "update {principal_kind}/{principal_id}: {text}"
        );
    }

    let department_body = serde_json::json!({
        "roleId": role_id,
        "principalKind": "group",
        "principalId": group_id,
        "scopeKind": "department",
        "scopeId": department_id,
        "effect": "deny"
    })
    .to_string();
    let (status, text, payload, _) = authenticated_backend_request(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/role_bindings",
        &auth_token,
        &access_token,
        Some(&department_body),
    )
    .await;
    assert_eq!(
        StatusCode::CREATED,
        status,
        "valid department principal: {text}"
    );
    let department_binding_id = payload["data"]["item"]["id"]
        .as_str()
        .expect("department binding id")
        .to_owned();
    assert_eq!(
        payload["data"]["item"]["organizationId"],
        INTEGRATION_ORGANIZATION_ID
    );

    let (status, text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::PATCH,
        &format!("/backend/v3/api/iam/role_bindings/{department_binding_id}"),
        &auth_token,
        &access_token,
        Some(&serde_json::json!({ "principalId": mismatch_group_id }).to_string()),
    )
    .await;
    assert_eq!(
        StatusCode::BAD_REQUEST,
        status,
        "department must use its resolved organization: {text}"
    );
}

#[tokio::test]
async fn backend_postgres_role_relation_constraints_guard_active_principals_and_exclusions() {
    use sdkwork_iam_bootstrap::DEFAULT_IAM_ORGANIZATION_ID;

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_role_relation_constraints_guard_active_principals_and_exclusions: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    let pg = connect_iam_postgres().await;
    sdkwork_iam_bootstrap::upsert_postgres_default_subject(&pg)
        .await
        .expect("seed default IAM tenant and organization");
    let unique = Uuid::now_v7().to_string();
    let role_id = format!("role-db-principal-{unique}");
    let excluded_role_id = format!("role-db-excluded-{unique}");
    let foreign_role_id = format!("role-db-foreign-{unique}");
    let foreign_tenant_id = format!("tenant-db-foreign-{unique}");
    let user_id = format!("iamu-db-valid-{unique}");
    let disabled_user_id = format!("iamu-db-disabled-{unique}");
    let foreign_user_id = format!("iamu-db-foreign-{unique}");
    let mismatch_user_id = format!("iamu-db-mismatch-{unique}");
    let membership_id = format!("iamom-db-valid-{unique}");
    let mismatch_membership_id = format!("iamom-db-mismatch-{unique}");
    let group_id = format!("iamg-db-valid-{unique}");
    let mismatch_group_id = format!("iamg-db-mismatch-{unique}");
    let account_id = format!("iamsa-db-valid-{unique}");
    let mismatch_account_id = format!("iamsa-db-mismatch-{unique}");
    let department_id = format!("iamd-db-valid-{unique}");
    let now = chrono::Utc::now().to_rfc3339();

    // Foreign-tenant fixtures need their tenant row first (iam_user_tenant_fk).
    sqlx::query(
        "INSERT INTO iam_tenant (id, code, name, status, created_at, updated_at) \
         VALUES ($1, $1, 'DB Relation Foreign Tenant', 'active', $2, $2) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&foreign_tenant_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert DB relation foreign tenant fixture");
    for (id, tenant_id) in [
        (&role_id, DEFAULT_IAM_TENANT_ID),
        (&excluded_role_id, DEFAULT_IAM_TENANT_ID),
        (&foreign_role_id, &foreign_tenant_id),
    ] {
        sqlx::query(
            "INSERT INTO iam_role (id, tenant_id, code, name, status, created_at, updated_at) \
             VALUES ($1, $2, $1, 'DB relation test', 'active', $3, $3)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert DB relation test role");
    }
    for (id, tenant_id, status) in [
        (&user_id, DEFAULT_IAM_TENANT_ID, "active"),
        (&disabled_user_id, DEFAULT_IAM_TENANT_ID, "disabled"),
        (&foreign_user_id, &foreign_tenant_id, "active"),
        (&mismatch_user_id, DEFAULT_IAM_TENANT_ID, "active"),
    ] {
        sqlx::query(
            "INSERT INTO iam_user (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
             VALUES ($1, $2, $1, 'DB relation test user', $3, 0, $4, $4)",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(status)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert DB relation test user");
    }
    // Membership/group/account fixtures reference organizations; the
    // mismatch organization needs its row under the default tenant first.
    sqlx::query(
        "INSERT INTO iam_organization \
         (id, tenant_id, code, name, organization_kind, tenant_boundary_kind, \
          data_boundary_kind, verification_status, path, status, created_at, updated_at) \
         VALUES ('other-organization', $1, 'other-organization', 'Other Organization', 'enterprise', \
                 'shared', 'organization', 'unverified', '/other-organization', 'active', $2, $2) \
         ON CONFLICT (tenant_id, id) DO NOTHING",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert DB relation other organization fixture");
    for (id, user_id, organization_id) in [
        (&membership_id, &user_id, DEFAULT_IAM_ORGANIZATION_ID),
        (
            &mismatch_membership_id,
            &mismatch_user_id,
            "other-organization",
        ),
    ] {
        sqlx::query(
            "INSERT INTO iam_organization_membership \
                (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
                 joined_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'member', 0, 'active', $5, $5, $5)",
        )
        .bind(id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(user_id)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert DB relation test membership");
    }
    for (id, organization_id) in [
        (&group_id, DEFAULT_IAM_ORGANIZATION_ID),
        (&mismatch_group_id, "other-organization"),
    ] {
        sqlx::query(
            "INSERT INTO iam_group (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $1, 'DB relation test group', 'active', $4, $4)",
        )
        .bind(id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert DB relation test group");
    }
    for (id, organization_id) in [
        (&account_id, DEFAULT_IAM_ORGANIZATION_ID),
        (&mismatch_account_id, "other-organization"),
    ] {
        sqlx::query(
            "INSERT INTO iam_service_account (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $1, 'DB relation test account', 'active', $4, $4)",
        )
        .bind(id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert DB relation test service account");
    }
    sqlx::query(
        "INSERT INTO iam_department \
            (id, tenant_id, organization_id, code, name, department_kind, path, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'DB relation test department', 'team', $4, 'active', $5, $5)",
    )
    .bind(&department_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(DEFAULT_IAM_ORGANIZATION_ID)
    .bind(format!("/{department_id}"))
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert DB relation test department");

    for (index, (kind, principal_id)) in [
        ("user", user_id.as_str()),
        ("organization_membership", membership_id.as_str()),
        ("group", group_id.as_str()),
        ("service_account", account_id.as_str()),
    ]
    .into_iter()
    .enumerate()
    {
        insert_test_role_binding(
            &pg,
            &format!("iamrb-db-valid-{unique}-{index}"),
            DEFAULT_IAM_TENANT_ID,
            DEFAULT_IAM_ORGANIZATION_ID,
            &role_id,
            kind,
            principal_id,
            "organization",
            DEFAULT_IAM_ORGANIZATION_ID,
            "active",
        )
        .await
        .expect("valid active principal must be accepted by the database trigger");
    }

    for (index, (kind, principal_id)) in [
        ("user", "missing-user"),
        ("group", "missing-group"),
        ("service_account", "missing-account"),
        ("organization_membership", "missing-membership"),
        ("user", foreign_user_id.as_str()),
        ("user", disabled_user_id.as_str()),
        // Note: at the tenant ('0') scope used by this loop the trigger
        // deliberately does not compare principal organizations (a
        // tenant-scope binding may reference a principal from any
        // organization); mismatch rejection is verified below at a
        // concrete organization scope.
    ]
    .into_iter()
    .enumerate()
    {
        let error = insert_test_role_binding(
            &pg,
            &format!("iamrb-db-invalid-{unique}-{index}"),
            DEFAULT_IAM_TENANT_ID,
            DEFAULT_IAM_ORGANIZATION_ID,
            &role_id,
            kind,
            principal_id,
            "organization",
            DEFAULT_IAM_ORGANIZATION_ID,
            "active",
        )
        .await
        .expect_err(&format!("invalid active principal {kind}/{principal_id} must be rejected by the database trigger"));
        assert_eq!(
            postgres_error_code(&error),
            Some("23514".to_owned()),
            "{kind}/{principal_id}: {error}"
        );
    }

    // Organization mismatch is rejected at a concrete organization scope:
    // a membership from "other-organization" cannot bind into a third
    // organization's scope.
    sqlx::query(
        "INSERT INTO iam_organization \
         (id, tenant_id, code, name, organization_kind, tenant_boundary_kind, \
          data_boundary_kind, verification_status, path, status, created_at, updated_at) \
         VALUES ('third-organization', $1, 'third-organization', 'Third Organization', 'enterprise', \
                 'shared', 'organization', 'unverified', '/third-organization', 'active', $2, $2) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert DB relation third organization fixture");
    let error = insert_test_role_binding(
        &pg,
        &format!("iamrb-db-org-mismatch-{unique}"),
        DEFAULT_IAM_TENANT_ID,
        "third-organization",
        &role_id,
        "organization_membership",
        &mismatch_membership_id,
        "organization",
        "third-organization",
        "active",
    )
    .await
    .expect_err(
        "membership from another organization must be rejected at a concrete organization scope",
    );
    assert_eq!(
        postgres_error_code(&error),
        Some("23514".to_owned()),
        "{error}"
    );

    let error = insert_test_role_binding(
        &pg,
        &format!("iamrb-db-department-mismatch-{unique}"),
        DEFAULT_IAM_TENANT_ID,
        "other-organization",
        &role_id,
        "group",
        &group_id,
        "department",
        &department_id,
        "active",
    )
    .await
    .expect_err("department binding organization must match the department organization");
    assert_eq!(
        postgres_error_code(&error),
        Some("23514".to_owned()),
        "{error}"
    );
    insert_test_role_binding(
        &pg,
        &format!("iamrb-db-department-valid-{unique}"),
        DEFAULT_IAM_TENANT_ID,
        DEFAULT_IAM_ORGANIZATION_ID,
        &role_id,
        "group",
        &group_id,
        "department",
        &department_id,
        "active",
    )
    .await
    .expect("department binding with its resolved organization must be accepted");

    let revoked_id = format!("iamrb-db-revoked-{unique}");
    insert_test_role_binding(
        &pg,
        &revoked_id,
        DEFAULT_IAM_TENANT_ID,
        "0",
        &role_id,
        "user",
        "missing-revoked-user",
        "tenant",
        "0",
        "revoked",
    )
    .await
    .expect("revoked history with a missing principal must be preserved");
    sqlx::query("UPDATE iam_role_binding SET effect = 'deny' WHERE id = $1")
        .bind(&revoked_id)
        .execute(&pg)
        .await
        .expect("unrelated updates to revoked history must remain allowed");
    let error = sqlx::query("UPDATE iam_role_binding SET status = 'active' WHERE id = $1")
        .bind(&revoked_id)
        .execute(&pg)
        .await
        .expect_err("reactivating a dangling principal must be rejected");
    assert_eq!(
        postgres_error_code(&error),
        Some("23514".to_owned()),
        "{error}"
    );
    let revoked_status: String =
        sqlx::query_scalar("SELECT status FROM iam_role_binding WHERE id = $1")
            .bind(&revoked_id)
            .fetch_one(&pg)
            .await
            .expect("read revoked binding after rejected reactivation");
    assert_eq!(revoked_status, "revoked");

    let exclusion_id = format!("iamre-db-{unique}");
    sqlx::query(
        "INSERT INTO iam_role_exclusion (id, tenant_id, role_id, excludes_role_id, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'active', $5, $5)",
    )
    .bind(&exclusion_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&role_id)
    .bind(&excluded_role_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert valid role exclusion");
    for constraint_name in [
        "fk_iam_role_exclusion_role",
        "fk_iam_role_exclusion_excludes_role",
    ] {
        let validated: bool = sqlx::query_scalar(
            "SELECT convalidated FROM pg_constraint \
             WHERE conrelid = 'iam_role_exclusion'::regclass AND conname = $1",
        )
        .bind(constraint_name)
        .fetch_one(&pg)
        .await
        .expect("read role exclusion constraint validation state");
        assert!(validated, "{constraint_name} must be validated");
    }
    for (role_column, role_value) in [
        ("role_id", &foreign_role_id),
        ("excludes_role_id", &foreign_role_id),
    ] {
        let role_id_value = if role_column == "role_id" {
            role_value
        } else {
            &role_id
        };
        let excluded_role_id_value = if role_column == "excludes_role_id" {
            role_value
        } else {
            &excluded_role_id
        };
        let error = sqlx::query(
            "INSERT INTO iam_role_exclusion (id, tenant_id, role_id, excludes_role_id, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'active', $5, $5)",
        )
            .bind(format!("iamre-db-cross-tenant-{unique}-{role_column}"))
            .bind(DEFAULT_IAM_TENANT_ID)
            .bind(role_id_value)
            .bind(excluded_role_id_value)
            .bind(&now)
            .execute(&pg)
            .await
            .expect_err("cross-tenant role exclusion reference must be rejected");
        assert_eq!(
            postgres_error_code(&error),
            Some("23503".to_owned()),
            "{error}"
        );
    }
    let error = sqlx::query("DELETE FROM iam_role WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&excluded_role_id)
        .execute(&pg)
        .await
        .expect_err("role exclusion must restrict role deletion");
    assert_eq!(
        postgres_error_code(&error),
        Some("23503".to_owned()),
        "{error}"
    );
}

async fn insert_test_role_binding(
    pg: &PgPool,
    id: &str,
    tenant_id: &str,
    organization_id: &str,
    role_id: &str,
    principal_kind: &str,
    principal_id: &str,
    scope_kind: &str,
    scope_id: &str,
    status: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO iam_role_binding \
            (id, tenant_id, organization_id, role_id, principal_kind, principal_id, scope_kind, scope_id, \
             effect, data_scope_kind, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'deny', 'scope', $9, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(organization_id)
    .bind(role_id)
    .bind(principal_kind)
    .bind(principal_id)
    .bind(scope_kind)
    .bind(scope_id)
    .bind(status)
    .execute(pg)
    .await
    .map(|_| ())
}

fn postgres_error_code(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(|code| code.into_owned())
        }
        _ => None,
    }
}

async fn authenticated_backend_request(
    router: axum::Router,
    method: Method,
    path: &str,
    auth_token: &str,
    access_token: &str,
    body: Option<&str>,
) -> (StatusCode, String, Value, Option<String>) {
    let response = router
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {auth_token}"))
                .header("access-token", access_token)
                .body(Body::from(body.unwrap_or_default().to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body_text = String::from_utf8(bytes.to_vec()).unwrap();
    let payload = serde_json::from_str(&body_text).unwrap_or(Value::Null);
    (status, body_text, payload, content_type)
}

async fn request_backend_route(
    router: axum::Router,
    method: Method,
    path: &str,
    body: Option<&str>,
) -> (StatusCode, String, Value) {
    let response = router
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .body(Body::from(body.unwrap_or_default().to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body_text = String::from_utf8(bytes.to_vec()).unwrap();
    let payload = serde_json::from_str(&body_text).unwrap_or(Value::Null);
    (status, body_text, payload)
}

/// Regression for the "created organization never appears" report.
///
/// `POST /backend/v3/api/iam/organizations` created the organization row and
/// its closure row but no membership for the caller. The app surface lists
/// `GET /app/v3/api/iam/organizations` through the caller's active
/// memberships, and a tenant-scoped session contributes no organization ids of
/// its own, so the console showed an empty list for an organization that was
/// already committed. The creator must own the organization it creates.
///
/// Skips when no PostgreSQL is reachable so the workspace unit-test run stays
/// portable (`RUST_CODE_SPEC` section 12).
#[tokio::test]
async fn backend_postgres_create_organization_grants_the_creator_ownership() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_create_organization_grants_the_creator_ownership: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    // The seeded owner makes the tenant/app fixtures exist; the request below
    // authenticates as `backend_request_with_context`'s principal (`user_id`
    // `"1"`), which is the creator that must end up owning the organization.
    seed_backend_integration_bootstrap_owner(&pg).await;
    let creator_user_id = "1";
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO iam_user \
            (id, tenant_id, username, display_name, status, is_deleted, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'active', 0, $5, $5) \
         ON CONFLICT (tenant_id, id) DO NOTHING",
    )
    .bind(creator_user_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind("org_create_owner_fixture")
    .bind("Organization Create Owner Fixture")
    .bind(&now)
    .execute(&pg)
    .await
    .expect("seed organization creator fixture");

    let unique = Uuid::now_v7().simple().to_string();
    let organization_code = format!("org_create_owner_{unique}");
    let router = build_backend_integration_business_router().await;

    let body = json!({ "code": organization_code, "name": "Create Owner Fixture" }).to_string();
    let (status, text, payload, _) = backend_request_with_context(
        router,
        Method::POST,
        "/backend/v3/api/iam/organizations",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert_eq!(StatusCode::OK, status, "{text}");
    let organization_id = payload["data"]["item"]["organizationId"]
        .as_str()
        .or_else(|| payload["data"]["organizationId"].as_str())
        .expect("created organization id")
        .to_owned();

    // The creator owns the new organization, in the same transaction.
    let membership_kind: Option<String> = sqlx::query_scalar(
        "SELECT membership_kind FROM iam_organization_membership \
         WHERE tenant_id = $1 AND organization_id = $2 AND user_id = $3 AND status = 'active' \
         LIMIT 1",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_id)
    .bind(creator_user_id)
    .fetch_optional(&pg)
    .await
    .expect("read creator membership");

    // Cleanup runs before the assertion so a failing run never leaves the
    // fixture organization behind to collide with the next run's code.
    sqlx::query(
        "DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND organization_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_id)
    .execute(&pg)
    .await
    .expect("clean creator membership fixture");
    sqlx::query("DELETE FROM iam_organization_closure WHERE tenant_id = $1 AND descendant_organization_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&organization_id)
        .execute(&pg)
        .await
        .expect("clean organization closure fixture");
    sqlx::query("DELETE FROM iam_organization WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&organization_id)
        .execute(&pg)
        .await
        .expect("clean organization fixture");

    assert_eq!(
        Some("owner".to_owned()),
        membership_kind,
        "creating an organization must grant the creator an active owner membership"
    );
}

/// Regression for the organization member picker's 40001.
///
/// `POST /backend/v3/api/iam/department_assignments` compares the body's
/// `organizationId` with the organization that owns `organizationMembershipId`
/// and rejects the write with `iam_assignment_organization_mismatch` when they
/// differ. The console used to omit `organizationId` from the picker's body and
/// relied on the server falling back to the caller's own organization, which is
/// a different organization from the one being edited — the operator saw
/// "assignment organization must match the organization membership" and the
/// member never reached the department.
///
/// The contract this pins down:
///
/// 1. naming the membership's own organization creates the assignment;
/// 2. naming any other organization is rejected with the mismatch code and
///    inserts nothing;
/// 3. the console must therefore always send the organization it is editing.
#[tokio::test]
async fn backend_postgres_department_assignment_requires_the_membership_organization() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_department_assignment_requires_the_membership_organization: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    let owner_id = seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let department_id = format!("iamd_assignment_org_{unique}");
    let membership_id = format!("iamom_assignment_org_{unique}");

    sqlx::query(
        "INSERT INTO iam_department \
            (id, tenant_id, organization_id, code, name, department_kind, path, status, \
             created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Assignment Organization Department', 'department', $1, \
                 'active', $4, $4)",
    )
    .bind(&department_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert assignment organization department fixture");

    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'active', $5, $5, $5)",
    )
    .bind(&membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&owner_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert assignment organization membership fixture");

    let router = build_backend_integration_business_router().await;

    // 1. A foreign organization is rejected and nothing is written.
    let foreign_body = json!({
        "organizationId": format!("iamo_assignment_org_foreign_{unique}"),
        "userId": &owner_id,
        "departmentId": &department_id,
        "organizationMembershipId": &membership_id,
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/department_assignments",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&foreign_body),
    )
    .await;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    assert!(
        text.contains("assignment organization must match the organization membership"),
        "a foreign organization must be reported as a membership mismatch: {text}"
    );
    let assignments_after_rejection: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_department_assignment \
         WHERE tenant_id = $1 AND department_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&department_id)
    .fetch_one(&pg)
    .await
    .expect("count assignments after rejection");
    assert_eq!(
        0, assignments_after_rejection,
        "a rejected write must insert nothing"
    );

    // 2. The membership's own organization is accepted.
    let accepted_body = json!({
        "organizationId": INTEGRATION_ORGANIZATION_ID,
        "userId": &owner_id,
        "departmentId": &department_id,
        "organizationMembershipId": &membership_id,
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router,
        Method::POST,
        "/backend/v3/api/iam/department_assignments",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&accepted_body),
    )
    .await;
    assert!(
        status.is_success(),
        "the membership organization must be accepted: {text}"
    );

    let assignment_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_department_assignment \
         WHERE tenant_id = $1 AND department_id = $2 AND organization_membership_id = $3",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&department_id)
    .bind(&membership_id)
    .fetch_one(&pg)
    .await
    .expect("count accepted assignments");

    // Cleanup runs before the assertion so a failing run never leaves fixtures
    // behind to collide with the next run's ids.
    sqlx::query(
        "DELETE FROM iam_department_assignment WHERE tenant_id = $1 AND department_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&department_id)
    .execute(&pg)
    .await
    .expect("clean assignment fixture");
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&membership_id)
        .execute(&pg)
        .await
        .expect("clean membership fixture");
    sqlx::query("DELETE FROM iam_department WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&department_id)
        .execute(&pg)
        .await
        .expect("clean department fixture");

    assert_eq!(
        1, assignment_count,
        "the membership's own organization must create the assignment"
    );
}

/// Regression for the member picker's "join the organization" step.
///
/// `POST /backend/v3/api/iam/organization_memberships` used to map every failure
/// to `500 / 50001`. Joining an organization the person already belongs to is an
/// ordinary outcome of the picker (a retry after a partial batch, a double
/// click, another tab), so the console showed "operation failed" for a state
/// that is simply already true. The contract this pins down:
///
/// 1. a duplicate join answers `409` with `iam_membership_already_exists`;
/// 2. an unknown user id answers `400`, not an internal failure.
#[tokio::test]
async fn backend_postgres_organization_membership_create_reports_a_duplicate_join_as_conflict() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_organization_membership_create_reports_a_duplicate_join_as_conflict: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    let owner_id = seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    // The caller session is scoped to the integration organization, and the
    // membership-create guard requires the target organization to match the
    // session organization; the duplicate scenario therefore lives in that
    // organization (seeded by the bootstrap owner fixture).
    let organization_id = INTEGRATION_ORGANIZATION_ID.to_string();
    let membership_id = format!("iamom_membership_dup_{unique}");

    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'active', $5, $5, $5)",
    )
    .bind(&membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&organization_id)
    .bind(&owner_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert membership duplicate fixture");

    let router = build_backend_integration_business_router().await;

    // 1. Joining the same organization again is a conflict, not a server fault.
    //
    //    The unique key on the table is
    //    `(tenant_id, organization_id, user_id, membership_kind)`, so a duplicate
    //    is only a *key* violation when the kind matches too. The handler must
    //    therefore reject "already a member" on the identity, not lean on the
    //    index: joining again with a different `membershipKind` used to create a
    //    second active membership for the same person in the same organization.
    let duplicate_body = json!({
        "membershipKind": "member",
        "organizationId": &organization_id,
        "userId": &owner_id,
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/organization_memberships",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&duplicate_body),
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        status,
        "a duplicate join must be reported as a conflict: {text}"
    );

    // 2. An unknown user is a missing referent, so `404` — never an internal
    //    failure. (The framework maps the `_not_found` code to 404; what matters
    //    is that it is a client-visible, actionable answer.)
    let unknown_user_body = json!({
        "organizationId": &organization_id,
        "userId": format!("iamu_does_not_exist_{unique}"),
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router,
        Method::POST,
        "/backend/v3/api/iam/organization_memberships",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&unknown_user_body),
    )
    .await;
    assert_eq!(
        StatusCode::NOT_FOUND,
        status,
        "an unknown user must be reported as missing, not as an internal failure: {text}"
    );

    // Cleanup before asserting so a failing run leaves nothing behind.
    // Only this test's membership fixture is removed; the shared
    // integration organization itself belongs to the bootstrap seed.
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&membership_id)
        .execute(&pg)
        .await
        .expect("clean membership duplicate fixture");
}

/// Regression for assigning the same member twice.
///
/// The assignment table carries a unique key over
/// `(tenant_id, organization_id, organization_membership_id, department_id,
/// assignment_kind)`. Re-sending the same assignment is a state operators reach
/// routinely (a retry after a partial batch, two tabs, a double submit). It used
/// to surface as `500 / 50001` — "internal error" for something that is simply
/// already true — so the console showed an opaque failure instead of "already
/// assigned". It must be a `409` the caller can recognise.
#[tokio::test]
async fn backend_postgres_duplicate_department_assignment_is_a_conflict() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_duplicate_department_assignment_is_a_conflict: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    let owner_id = seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let department_id = format!("iamd_dup_assign_{unique}");
    let membership_id = format!("iamom_dup_assign_{unique}");

    sqlx::query(
        "INSERT INTO iam_department \
            (id, tenant_id, organization_id, code, name, department_kind, path, status, \
             created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Duplicate Assignment Department', 'department', $1, \
                 'active', $4, $4)",
    )
    .bind(&department_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert duplicate assignment department fixture");

    sqlx::query(
        "INSERT INTO iam_organization_membership \
            (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
             joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'member', 0, 'active', $5, $5, $5)",
    )
    .bind(&membership_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&owner_id)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert duplicate assignment membership fixture");

    let router = build_backend_integration_business_router().await;
    let body = json!({
        "organizationId": INTEGRATION_ORGANIZATION_ID,
        "userId": &owner_id,
        "departmentId": &department_id,
        "organizationMembershipId": &membership_id,
    })
    .to_string();

    let (first_status, first_text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/department_assignments",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert!(
        first_status.is_success(),
        "the first assignment must succeed: {first_text}"
    );

    let (second_status, second_text, _, _) = backend_request_with_context(
        router,
        Method::POST,
        "/backend/v3/api/iam/department_assignments",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        second_status,
        "re-assigning the same member must be a conflict, not an internal error: {second_text}"
    );

    // Cleanup before asserting so a failing run leaves nothing behind.
    sqlx::query(
        "DELETE FROM iam_department_assignment WHERE tenant_id = $1 AND department_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&department_id)
    .execute(&pg)
    .await
    .expect("clean duplicate assignment fixture");
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&membership_id)
        .execute(&pg)
        .await
        .expect("clean duplicate assignment membership fixture");
    sqlx::query("DELETE FROM iam_department WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&department_id)
        .execute(&pg)
        .await
        .expect("clean duplicate assignment department fixture");
}

/// A created member must be able to sign in, and a malformed or duplicated
/// identity must be refused with a code the console can localise.
///
/// The console's "new member" form produces an account the operator hands out, so
/// "created" has to mean "has a password credential". This also pins the identity
/// validation: an email in the phone box used to be stored as a phone number and
/// produced an account nobody could reach.
#[tokio::test]
async fn backend_postgres_created_user_is_login_capable_and_identity_is_validated() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_created_user_is_login_capable_and_identity_is_validated: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let router = build_backend_integration_business_router().await;

    let username = format!("login-capable-{unique}");
    let email = format!("login-capable-{unique}@example.com");
    let password = "Passw0rd!Admin";

    // 1. A well-formed draft with a password creates a usable account.
    let body = json!({
        "displayName": "Login Capable",
        "email": email,
        "initialPassword": password,
        "username": username,
    })
    .to_string();
    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&body),
    )
    .await;
    assert!(
        status.is_success(),
        "creating a member must succeed: {text}"
    );
    let user_id = payload["data"]["item"]["userId"]
        .as_str()
        .or_else(|| payload["data"]["userId"].as_str())
        .expect("created user id")
        .to_owned();

    let credential_types: Vec<String> = sqlx::query_scalar(
        "SELECT credential_type FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&user_id)
    .fetch_all(&pg)
    .await
    .expect("read created credentials");
    assert!(
        credential_types.iter().any(|kind| kind == "password"),
        "a created member must carry a password credential so it can sign in: {credential_types:?}"
    );

    // The credential has to verify against the password the operator typed —
    // that is exactly what the login handler does (`verify_password` on the
    // active `password` row), so this is the difference between "a row exists"
    // and "this person can actually sign in".
    let password_hash: String = sqlx::query_scalar(
        "SELECT credential_hash FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password' AND status = 'active'",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&user_id)
    .fetch_one(&pg)
    .await
    .expect("read created password credential");
    {
        use argon2::password_hash::{PasswordHash, PasswordVerifier};
        let parsed =
            PasswordHash::new(&password_hash).expect("stored credential must be an argon2 hash");
        argon2::Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .expect("the issued password must verify, or the member cannot sign in");
        assert!(
            argon2::Argon2::default()
                .verify_password(b"definitely-not-the-password", &parsed)
                .is_err(),
            "an unrelated password must not verify against the credential"
        );
    }

    // The credential alone is not enough: login joins `iam_tenant_member` with
    // `status = 'active'`. A created account without that row verifies its
    // password in isolation and still fails every sign-in, so the membership is
    // part of "this member can log in", not an unrelated administrative row.
    let tenant_member_status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM iam_tenant_member \
         WHERE tenant_id = $1 AND user_id = $2 AND member_kind = 'member' LIMIT 1",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&user_id)
    .fetch_optional(&pg)
    .await
    .expect("read created tenant membership");
    assert_eq!(
        Some("active".to_owned()),
        tenant_member_status,
        "a created member must hold an active tenant membership, otherwise the login join finds no row"
    );

    // 1b. The directory search must find that account by phone, or the console's
    //     "is this taken?" pre-check can never report a duplicate phone number
    //     while the operator types.
    let phone_owner = format!("phone-owner-{unique}");
    // Unique per run: a fixed number would collide with the row a previous
    // (possibly panicked) run left behind and make the suite non-rerunnable.
    let phone_digits: String = unique
        .chars()
        .take(10)
        .map(|character| {
            let value = character.to_digit(16).unwrap_or(0);
            char::from(b'0' + (value % 10) as u8)
        })
        .collect();
    let owned_phone = format!("1{phone_digits}");
    let phone_body = json!({
        "displayName": "Phone Owner",
        "initialPassword": password,
        "phone": owned_phone,
        "username": phone_owner,
    })
    .to_string();
    let (status, text, phone_payload, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&phone_body),
    )
    .await;
    assert!(
        status.is_success(),
        "creating a member with a phone must succeed: {text}"
    );
    let phone_user_id = phone_payload["data"]["item"]["userId"]
        .as_str()
        .or_else(|| phone_payload["data"]["userId"].as_str())
        .expect("created phone user id")
        .to_owned();

    let (status, text, page, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!("/backend/v3/api/iam/users?q={owned_phone}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert!(status.is_success(), "directory search must succeed: {text}");
    let found = page["data"]["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .any(|item| item["userId"].as_str() == Some(phone_user_id.as_str()))
        })
        .unwrap_or(false);
    assert!(
        found,
        "the directory search must match a phone number, otherwise duplicates go undetected: {text}"
    );

    sqlx::query("DELETE FROM iam_credential WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&phone_user_id)
        .execute(&pg)
        .await
        .expect("clean phone owner credential");
    sqlx::query("DELETE FROM iam_tenant_member WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&phone_user_id)
        .execute(&pg)
        .await
        .expect("clean phone owner tenant membership");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&phone_user_id)
        .execute(&pg)
        .await
        .expect("clean phone owner");

    // 2. An identity that is not a phone number is refused, not stored.
    let bad_phone = json!({
        "displayName": "Bad Phone",
        "initialPassword": password,
        "phone": format!("bad-{unique}@example.com"),
        "username": format!("bad-phone-{unique}"),
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&bad_phone),
    )
    .await;
    assert_eq!(
        StatusCode::BAD_REQUEST,
        status,
        "an email is not a phone number: {text}"
    );

    // 3. A duplicate email is a conflict naming that identity.
    let duplicate_email = json!({
        "displayName": "Duplicate Email",
        "email": email,
        "initialPassword": password,
        "username": format!("dup-email-{unique}"),
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&duplicate_email),
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        status,
        "a duplicate email must conflict: {text}"
    );
    // The problem envelope carries the numeric platform code (`40901`) and the
    // human detail; the per-field wire code is not projected onto the wire. The
    // console therefore identifies the field from this detail, which is why the
    // wording must keep naming the identity.
    assert!(
        text.contains("a user with this email already exists"),
        "the conflict detail must name the email identity: {text}"
    );

    // 4. No password and no contact would be an unreachable account.
    let unreachable = json!({
        "displayName": "No Login Path",
        "username": format!("no-login-{unique}"),
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router,
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&unreachable),
    )
    .await;
    assert_eq!(
        StatusCode::BAD_REQUEST,
        status,
        "an account with no sign-in path must be refused: {text}"
    );

    // Cleanup before asserting so a failing run leaves nothing behind.
    sqlx::query("DELETE FROM iam_credential WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean created credential");
    sqlx::query(
        "DELETE FROM iam_tenant_member WHERE tenant_id = $1 AND user_id IN \
         (SELECT id FROM iam_user WHERE tenant_id = $1 AND username LIKE $2)",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(format!("%-{unique}"))
    .execute(&pg)
    .await
    .expect("clean created tenant memberships");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND username LIKE $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(format!("%-{unique}"))
        .execute(&pg)
        .await
        .expect("clean created users");
}

/// The tenant-membership command surface must answer like a product API, not
/// like a raw table write.
///
/// `POST /backend/v3/api/iam/tenants/{tenantId}/members` used to insert an
/// `iam_tenant_member` row with no existence checks: an unknown user produced a
/// foreign-key 500, an unknown tenant the same, and a second add produced a
/// duplicate-key 500. Each one is a state the console cannot render and the
/// operator cannot repair, so every case is pinned here with its wire status.
#[tokio::test]
async fn backend_postgres_tenant_member_commands_classify_conflicts_and_missing_targets() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_tenant_member_commands_classify_conflicts_and_missing_targets: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;
    let router = build_backend_integration_business_router().await;

    let unique = Uuid::now_v7().simple().to_string();
    let username = format!("tenant-member-{unique}");
    let create_body = json!({
        "displayName": "Tenant Member Command",
        "initialPassword": "Passw0rd!Admin",
        "username": username,
    })
    .to_string();
    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&create_body),
    )
    .await;
    assert!(status.is_success(), "create fixture user: {text}");
    let user_id = payload["data"]["item"]["userId"]
        .as_str()
        .or_else(|| payload["data"]["userId"].as_str())
        .expect("created user id")
        .to_owned();

    // The create already made the account a tenant member, so the explicit
    // command is the duplicate case.
    let duplicate_body = json!({ "userId": user_id }).to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        &format!("/backend/v3/api/iam/tenants/{DEFAULT_IAM_TENANT_ID}/members"),
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&duplicate_body),
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        status,
        "adding an existing active member must conflict, not 500: {text}"
    );
    assert!(
        text.contains("iam_tenant_member_exists") || text.contains("already an active member"),
        "the conflict must name the membership state: {text}"
    );

    // An account that does not exist in the tenant is a 404, never a foreign
    // key failure surfaced as 500.
    let missing_user = json!({ "userId": format!("iamu-missing-{unique}") }).to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        &format!("/backend/v3/api/iam/tenants/{DEFAULT_IAM_TENANT_ID}/members"),
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&missing_user),
    )
    .await;
    assert_eq!(
        StatusCode::NOT_FOUND,
        status,
        "an unknown user must be a 404: {text}"
    );

    // Cross-tenant targeting is refused before any tenant lookup: a caller that
    // is not on the platform tenant never learns whether the target exists.
    let foreign_tenant_id = format!("tenant-missing-{unique}");
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        &format!("/backend/v3/api/iam/tenants/{foreign_tenant_id}/members"),
        None,
        Some(&duplicate_body),
    )
    .await;
    assert_eq!(
        StatusCode::FORBIDDEN,
        status,
        "a non-platform caller must be refused cross-tenant member writes: {text}"
    );
    let foreign_membership_created: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM iam_tenant_member WHERE tenant_id = $1 AND user_id = $2)",
    )
    .bind(&foreign_tenant_id)
    .bind(&user_id)
    .fetch_one(&pg)
    .await
    .expect("check refused cross-tenant membership");
    assert!(
        !foreign_membership_created,
        "a refused cross-tenant write must not create a membership"
    );

    // The last active tenant owner cannot be removed: the tenant would lose the
    // only principal able to administer it.
    let owners: Vec<String> = sqlx::query_scalar(
        "SELECT user_id FROM iam_tenant_member \
         WHERE tenant_id = $1 AND member_kind = 'owner' AND status = 'active'",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .fetch_all(&pg)
    .await
    .expect("read active tenant owners");
    assert_eq!(
        1,
        owners.len(),
        "the integration tenant expected exactly one owner fixture: {owners:?}"
    );
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!(
            "/backend/v3/api/iam/tenants/{DEFAULT_IAM_TENANT_ID}/members/{}",
            owners[0]
        ),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        status,
        "removing the last tenant owner must conflict: {text}"
    );
    let owner_still_active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM iam_tenant_member \
         WHERE tenant_id = $1 AND user_id = $2 AND member_kind = 'owner' AND status = 'active')",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&owners[0])
    .fetch_one(&pg)
    .await
    .expect("re-read tenant owner after refused removal");
    assert!(
        owner_still_active,
        "the refused removal must not change state"
    );

    // Removing a regular member is allowed and is what stops their sign-in: the
    // login join requires an ACTIVE membership.
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::DELETE,
        &format!("/backend/v3/api/iam/tenants/{DEFAULT_IAM_TENANT_ID}/members/{user_id}"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(
        StatusCode::NO_CONTENT,
        status,
        "remove the fixture member: {text}"
    );
    let active_membership: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM iam_tenant_member \
         WHERE tenant_id = $1 AND user_id = $2 AND status = 'active')",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&user_id)
    .fetch_one(&pg)
    .await
    .expect("re-read removed membership");
    assert!(
        !active_membership,
        "a removed member must not keep an active membership"
    );

    // Cleanup before asserting so a failing run leaves nothing behind.
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .ok();
    sqlx::query("DELETE FROM iam_credential WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean tenant member command credential");
    sqlx::query("DELETE FROM iam_tenant_member WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean tenant member command membership");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean tenant member command user");

    drop(router);
}

/// Sign-in resolves accounts case-insensitively (`LOWER(username)`), so a
/// case-variant duplicate would make login ambiguous: one human, two rows.
///
/// The unique indexes are case-sensitive, so this is enforced by the handler.
/// Both the username and the email variant must be refused, and the detail must
/// name the field the console should point at.
#[tokio::test]
async fn backend_postgres_case_variant_identity_is_refused() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_case_variant_identity_is_refused: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let router = build_backend_integration_business_router().await;
    let password = "Passw0rd!Admin";

    let base_username = format!("CaseGuard{unique}");
    let base_email = format!("CaseGuard{unique}@example.com");

    let first = json!({
        "displayName": "Case Guard",
        "email": base_email,
        "initialPassword": password,
        "username": base_username,
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&first),
    )
    .await;
    assert!(
        status.is_success(),
        "the first account must be created: {text}"
    );

    // Same username, different case.
    let username_variant = json!({
        "displayName": "Case Guard Twin",
        "email": format!("twin-{unique}@example.com"),
        "initialPassword": password,
        "username": base_username.to_lowercase(),
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&username_variant),
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        status,
        "a case variant of an existing username must be refused: {text}"
    );
    assert!(
        text.contains("a user with this username already exists"),
        "the conflict must name the username: {text}"
    );

    // Same email, different case.
    let email_variant = json!({
        "displayName": "Case Guard Email Twin",
        "email": base_email.to_uppercase(),
        "initialPassword": password,
        "username": format!("caseguardemail{unique}"),
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router,
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&email_variant),
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        status,
        "a case variant of an existing email must be refused: {text}"
    );
    assert!(
        text.contains("a user with this email already exists"),
        "the conflict must name the email: {text}"
    );

    // Cleanup before asserting so a failing run leaves nothing behind.
    sqlx::query(
        "DELETE FROM iam_credential WHERE tenant_id = $1 AND user_id IN \
         (SELECT id FROM iam_user WHERE tenant_id = $1 AND LOWER(username) = LOWER($2))",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&base_username)
    .execute(&pg)
    .await
    .expect("clean case guard credential");
    sqlx::query(
        "DELETE FROM iam_tenant_member WHERE tenant_id = $1 AND user_id IN \
         (SELECT id FROM iam_user WHERE tenant_id = $1 AND LOWER(username) = LOWER($2))",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&base_username)
    .execute(&pg)
    .await
    .expect("clean case guard tenant membership");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND LOWER(username) = LOWER($2)")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&base_username)
        .execute(&pg)
        .await
        .expect("clean case guard user");
}

/// The whole "add a member to a department" journey, through the API only.
///
/// The console performs this as four calls: create the account, join the
/// organization, assign the department, then read the roster back. Each piece was
/// covered separately; this pins the sequence, because a break in the middle is
/// what produces the state the operator reported — "the member exists in the
/// organization but there is no user".
#[tokio::test]
async fn backend_postgres_add_member_journey_creates_login_capable_member_in_department() {
    use backend_postgres_bootstrap::{
        build_backend_integration_business_router, configure_backend_integration_runtime_env,
        seed_backend_integration_bootstrap_owner, INTEGRATION_ORGANIZATION_ID,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_add_member_journey_creates_login_capable_member_in_department: IAM postgres URL not configured"
        );
        return;
    };
    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;

    let unique = Uuid::now_v7().simple().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let router = build_backend_integration_business_router().await;
    let password = "Passw0rd!Journey";
    let username = format!("journey-{unique}");
    let email = format!("journey-{unique}@example.com");
    // Unique per run so the phone probe does not collide with a previous run.
    let phone_digits: String = unique
        .chars()
        .take(10)
        .map(|character| char::from(b'0' + (character.to_digit(16).unwrap_or(0) % 10) as u8))
        .collect();
    let owned_phone = format!("1{phone_digits}");
    let department_id = format!("iamd_journey_{unique}");

    sqlx::query(
        "INSERT INTO iam_department \
            (id, tenant_id, organization_id, code, name, department_kind, path, status, \
             created_at, updated_at) \
         VALUES ($1, $2, $3, $1, 'Journey Department', 'department', $1, 'active', $4, $4)",
    )
    .bind(&department_id)
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(INTEGRATION_ORGANIZATION_ID)
    .bind(&now)
    .execute(&pg)
    .await
    .expect("insert journey department fixture");

    // 1. Create the account.
    let create_body = json!({
        "displayName": "Journey Member",
        "email": email,
        "initialPassword": password,
        "phone": owned_phone,
        "username": username,
    })
    .to_string();
    let (status, text, payload, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/users",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&create_body),
    )
    .await;
    assert!(status.is_success(), "step 1 create account failed: {text}");
    let user_id = payload["data"]["item"]["userId"]
        .as_str()
        .or_else(|| payload["data"]["userId"].as_str())
        .expect("created user id")
        .to_owned();

    // 2. Join the organization.
    let join_body = json!({
        "membershipKind": "employee",
        "organizationId": INTEGRATION_ORGANIZATION_ID,
        "userId": user_id,
    })
    .to_string();
    let (status, text, join_payload, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/organization_memberships",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&join_body),
    )
    .await;
    assert!(
        status.is_success(),
        "step 2 join organization failed: {text}"
    );
    let membership_id = join_payload["data"]["item"]["membershipId"]
        .as_str()
        .or_else(|| join_payload["data"]["membershipId"].as_str())
        .expect("created membership id")
        .to_owned();

    // 3. Assign the department.
    let assign_body = json!({
        "departmentId": department_id,
        "organizationId": INTEGRATION_ORGANIZATION_ID,
        "organizationMembershipId": membership_id,
        "userId": user_id,
    })
    .to_string();
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/department_assignments",
        Some(INTEGRATION_ORGANIZATION_ID),
        Some(&assign_body),
    )
    .await;
    assert!(
        status.is_success(),
        "step 3 assign department failed: {text}"
    );

    // 4. The roster the member table renders must show that person in that
    //    department — this is what the operator sees after the dialog closes.
    let (status, text, roster, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!(
            "/backend/v3/api/iam/organization_memberships/roster?organization_id={INTEGRATION_ORGANIZATION_ID}&department_id={department_id}&page=1&page_size=20"
        ),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert!(status.is_success(), "step 4 roster read failed: {text}");
    let listed = roster["data"]["items"]
        .as_array()
        .map(|items| {
            items.iter().any(|item| {
                item["userId"].as_str() == Some(user_id.as_str())
                    && item["departments"].as_array().is_some_and(|departments| {
                        departments.iter().any(|entry| {
                            entry["departmentId"].as_str() == Some(department_id.as_str())
                        })
                    })
            })
        })
        .unwrap_or(false);
    assert!(
        listed,
        "the assigned member must appear in the department roster: {text}"
    );

    // The roster's free-text search must match the username, email, and phone.
    // The console's "this identity is already a member" check queries the roster
    // by exactly those values, so narrowing this to display name only would make
    // that check silently answer "not a member" and send the operator down a
    // duplicate-account path.
    for probe in [username.clone(), email.clone(), owned_phone.clone()] {
        let (status, text, found_page, _) = backend_request_with_context(
            router.clone(),
            Method::GET,
            &format!(
                "/backend/v3/api/iam/organization_memberships/roster?organization_id={INTEGRATION_ORGANIZATION_ID}&q={probe}&page=1&page_size=20"
            ),
            Some(INTEGRATION_ORGANIZATION_ID),
            None,
        )
        .await;
        assert!(
            status.is_success(),
            "roster search for {probe} failed: {text}"
        );
        let hit = found_page["data"]["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .any(|item| item["userId"].as_str() == Some(user_id.as_str()))
            })
            .unwrap_or(false);
        assert!(
            hit,
            "the roster search must match `{probe}`, or the console cannot tell an existing member from an unknown identity: {text}"
        );
    }

    // A keyword nobody matches must exclude the member. Without this a server that
    // simply ignored `q` would make the probes above pass for the wrong reason.
    let (status, text, miss_page, _) = backend_request_with_context(
        router.clone(),
        Method::GET,
        &format!(
            "/backend/v3/api/iam/organization_memberships/roster?organization_id={INTEGRATION_ORGANIZATION_ID}&q=nobody-{unique}-matches&page=1&page_size=20"
        ),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert!(status.is_success(), "roster search (miss) failed: {text}");
    let leaked = miss_page["data"]["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .any(|item| item["userId"].as_str() == Some(user_id.as_str()))
        })
        .unwrap_or(false);
    assert!(
        !leaked,
        "an unrelated keyword must not return the member — the roster filter has to be applied: {text}"
    );

    // 5. And the account must still be usable: the issued password verifies.
    let password_hash: String = sqlx::query_scalar(
        "SELECT credential_hash FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password' AND status = 'active'",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&user_id)
    .fetch_one(&pg)
    .await
    .expect("read journey password credential");
    {
        use argon2::password_hash::{PasswordHash, PasswordVerifier};
        let parsed = PasswordHash::new(&password_hash).expect("argon2 hash");
        argon2::Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .expect("the member must be able to sign in with the issued password");
    }

    // Login authenticates through the tenant membership, which is a different
    // row from the organization membership the roster shows. The journey is not
    // "login capable" until both exist.
    let tenant_member_status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM iam_tenant_member \
         WHERE tenant_id = $1 AND user_id = $2 AND member_kind = 'member' LIMIT 1",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&user_id)
    .fetch_optional(&pg)
    .await
    .expect("read journey tenant membership");
    assert_eq!(
        Some("active".to_owned()),
        tenant_member_status,
        "the created member must also hold the tenant membership login joins"
    );

    // Cleanup before asserting so a failing run leaves nothing behind.
    sqlx::query(
        "DELETE FROM iam_department_assignment WHERE tenant_id = $1 AND department_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&department_id)
    .execute(&pg)
    .await
    .expect("clean journey assignment");
    sqlx::query("DELETE FROM iam_organization_membership WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&membership_id)
        .execute(&pg)
        .await
        .expect("clean journey membership");
    sqlx::query("DELETE FROM iam_department WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&department_id)
        .execute(&pg)
        .await
        .expect("clean journey department");
    sqlx::query("DELETE FROM iam_credential WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean journey credential");
    sqlx::query("DELETE FROM iam_tenant_member WHERE tenant_id = $1 AND user_id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean journey tenant membership");
    sqlx::query("DELETE FROM iam_user WHERE tenant_id = $1 AND id = $2")
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(&user_id)
        .execute(&pg)
        .await
        .expect("clean journey user");
}

#[tokio::test]
async fn backend_postgres_application_login_policy_delete_clears_override() {
    use backend_postgres_bootstrap::{
        configure_backend_integration_runtime_env, integration_access_credential_request_body,
        seed_backend_integration_bootstrap_owner,
    };

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_application_login_policy_delete_clears_override: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();

    let pg = connect_iam_postgres().await;
    seed_backend_integration_bootstrap_owner(&pg).await;
    let router = build_sdkwork_iam_backend_api_router_from_env().await;
    let credential_body = integration_access_credential_request_body();
    let (credential_status, credential_text, credential_payload) = request_backend_route(
        router.clone(),
        Method::POST,
        "/backend/v3/api/iam/access_credentials",
        Some(&credential_body),
    )
    .await;
    assert_eq!(
        StatusCode::OK,
        credential_status,
        "bootstrap access credential issuance must succeed: {credential_text}"
    );
    let access_token = credential_payload["data"]["accessToken"]
        .as_str()
        .or_else(|| credential_payload["data"]["accessCredential"].as_str())
        .expect("access credential response must include accessToken");
    let auth_token = credential_payload["data"]["authToken"]
        .as_str()
        .expect("access credential response must include authToken");

    let application_id = format!("deploy_login_policy_{}", Uuid::now_v7());
    let policy_path = format!("/backend/v3/api/iam/application_login_policies/{application_id}");
    let put_body = json!({
        "personalLoginEnabled": false,
        "enterpriseLoginEnabled": true,
        "personalRegistrationEnabled": false,
        "enterpriseRegistrationEnabled": true,
        "expectedRevision": 0,
    })
    .to_string();
    let (put_status, put_text, put_payload, _) = authenticated_backend_request(
        router.clone(),
        Method::PUT,
        &policy_path,
        auth_token,
        access_token,
        Some(&put_body),
    )
    .await;
    assert_eq!(
        StatusCode::OK,
        put_status,
        "saving the application override must succeed: {put_text}"
    );
    assert_eq!(put_payload["data"]["item"]["configured"], json!(true));
    let revision = put_payload["data"]["item"]["revision"]
        .as_i64()
        .expect("saved policy must carry its revision");

    let stale_delete_path = format!("{}?expected_revision={}", policy_path, revision + 100);
    let (stale_status, stale_text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::DELETE,
        &stale_delete_path,
        auth_token,
        access_token,
        None,
    )
    .await;
    assert_eq!(
        StatusCode::CONFLICT,
        stale_status,
        "stale delete must not clear a newer override: {stale_text}"
    );

    let delete_path = format!("{}?expected_revision={}", policy_path, revision);
    let (delete_status, delete_text, _, _) = authenticated_backend_request(
        router.clone(),
        Method::DELETE,
        &delete_path,
        auth_token,
        access_token,
        None,
    )
    .await;
    assert_eq!(
        StatusCode::NO_CONTENT,
        delete_status,
        "delete must succeed without a response body: {delete_text}"
    );
    assert!(delete_text.is_empty(), "204 must not carry a JSON body");

    let remaining: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM iam_application_login_policy \
         WHERE tenant_id = $1 AND organization_id = '0' AND application_id = $2",
    )
    .bind(DEFAULT_IAM_TENANT_ID)
    .bind(&application_id)
    .fetch_one(&pg)
    .await
    .expect("count cleared application login policy");
    assert_eq!(remaining, 0, "the override row must be gone");

    let (repeat_status, _, _, _) = authenticated_backend_request(
        router.clone(),
        Method::DELETE,
        &delete_path,
        auth_token,
        access_token,
        None,
    )
    .await;
    assert_eq!(
        StatusCode::NO_CONTENT,
        repeat_status,
        "clearing an already unconfigured application must be idempotent"
    );
}

/// API key revocation must bind the verified login scope: a TENANT session can
/// revoke only tenant-global (`organization_id = '0'`) keys, and an ORGANIZATION
/// session only keys in its own organization.
#[tokio::test]
async fn backend_postgres_api_key_revoke_is_bound_to_the_login_organization() {
    use backend_postgres_bootstrap::{
        configure_backend_integration_runtime_env, seed_backend_integration_bootstrap_owner,
        INTEGRATION_ORGANIZATION_ID,
    };
    use sdkwork_routes_iam_backend_api::build_sdkwork_iam_backend_api_business_router_with_pool;

    const SIBLING_ORGANIZATION_ID: &str = "910002";

    let _guard = lock_local_iam_env();
    let Some(_database_url) = iam_postgres_url() else {
        eprintln!(
            "SKIP backend_postgres_api_key_revoke_is_bound_to_the_login_organization: IAM postgres URL not configured"
        );
        return;
    };

    unified_database_env::apply_workspace_postgres_env();
    configure_backend_integration_runtime_env();
    let pool = sdkwork_database_sqlx::create_pool_from_env("IAM")
        .await
        .expect("connect backend integration PostgreSQL pool")
        .expect("backend integration PostgreSQL pool is configured");
    let pg = pool
        .as_postgres()
        .expect("backend integration PostgreSQL pool")
        .clone();
    let _ = seed_backend_integration_bootstrap_owner(&pg).await;
    let router = build_sdkwork_iam_backend_api_business_router_with_pool(pool)
        .expect("build backend integration business router");

    let unique = Uuid::now_v7().simple().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let org_key = format!("iamak_scope_org_{unique}");
    let sibling_key = format!("iamak_scope_sibling_{unique}");
    let tenant_key = format!("iamak_scope_tenant_{unique}");
    for (key_id, organization_id) in [
        (org_key.as_str(), INTEGRATION_ORGANIZATION_ID),
        (sibling_key.as_str(), SIBLING_ORGANIZATION_ID),
        (tenant_key.as_str(), "0"),
    ] {
        sqlx::query(
            "INSERT INTO iam_api_key \
                (id, tenant_id, organization_id, user_id, app_id, name, key_hash, \
                 permission_scope_json, status, created_at, updated_at) \
             VALUES ($1, $2, $3, '1', $4, $5, $6, '[]', 'active', $7, $7)",
        )
        .bind(key_id)
        .bind(DEFAULT_IAM_TENANT_ID)
        .bind(organization_id)
        .bind(backend_postgres_bootstrap::INTEGRATION_DEPLOY_APPLICATION_ID)
        .bind(key_id)
        .bind(format!("hash-{key_id}"))
        .bind(&now)
        .execute(&pg)
        .await
        .expect("insert api key scope fixture");
    }

    for target in [&sibling_key, &tenant_key] {
        let (status, text, _, _) = backend_request_with_context(
            router.clone(),
            Method::POST,
            &format!("/backend/v3/api/iam/api_keys/{target}/revoke"),
            Some(INTEGRATION_ORGANIZATION_ID),
            None,
        )
        .await;
        assert_eq!(
            StatusCode::NOT_FOUND,
            status,
            "organization must not revoke {target}: {text}"
        );
    }
    for target in [&org_key, &sibling_key] {
        let (status, text, _, _) = backend_request_with_context(
            router.clone(),
            Method::POST,
            &format!("/backend/v3/api/iam/api_keys/{target}/revoke"),
            None,
            None,
        )
        .await;
        assert_eq!(
            StatusCode::NOT_FOUND,
            status,
            "tenant must not revoke {target}: {text}"
        );
    }

    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        &format!("/backend/v3/api/iam/api_keys/{org_key}/revoke"),
        Some(INTEGRATION_ORGANIZATION_ID),
        None,
    )
    .await;
    assert_eq!(
        StatusCode::OK,
        status,
        "organization must revoke its own api key: {text}"
    );
    let (status, text, _, _) = backend_request_with_context(
        router.clone(),
        Method::POST,
        &format!("/backend/v3/api/iam/api_keys/{tenant_key}/revoke"),
        None,
        None,
    )
    .await;
    assert_eq!(
        StatusCode::OK,
        status,
        "tenant must revoke its tenant-global api key: {text}"
    );

    for (key_id, expected_status) in [
        (&org_key, "revoked"),
        (&tenant_key, "revoked"),
        (&sibling_key, "active"),
    ] {
        let stored_status: String =
            sqlx::query_scalar("SELECT status FROM iam_api_key WHERE id = $1")
                .bind(key_id)
                .fetch_one(&pg)
                .await
                .expect("read api key status");
        assert_eq!(stored_status, expected_status, "api key {key_id}");
    }

    let all_keys = vec![org_key.clone(), sibling_key.clone(), tenant_key.clone()];
    let _ = sqlx::query("DELETE FROM iam_api_key WHERE id = ANY($1)")
        .bind(&all_keys)
        .execute(&pg)
        .await;
    let _ = sqlx::query(
        "DELETE FROM iam_audit_event WHERE resource_type = 'iam_api_key' AND resource_id = ANY($1)",
    )
    .bind(&all_keys)
    .execute(&pg)
    .await;
}
