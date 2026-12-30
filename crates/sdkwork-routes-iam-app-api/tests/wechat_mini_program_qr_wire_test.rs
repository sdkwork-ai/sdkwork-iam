//! Wire-level tests for the WeChat mini program QR helpers used by scan login.
//!
//! The production handler passes a 32-char `scene` to `getwxacodeunlimit`
//! (the `page` cannot carry a query string) and a separate `query` to
//! `generate_urllink` (the `path` cannot carry one either). These tests point
//! the adapter at a local mock endpoint so the actual outbound request bodies
//! and binary/JSON response handling are exercised.

use axum::body::Bytes;
use axum::extract::Json;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[path = "unified_database_env.rs"]
mod unified_database_env;

const WECHAT_API_BASE_ENV: &str = "SDKWORK_IAM_WECHAT_API_BASE";

fn record_post_body(recorded: &Arc<Mutex<Vec<Value>>>, payload: Value) -> Response {
    recorded
        .lock()
        .expect("recorded request lock")
        .push(payload);
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "image/jpeg")],
        Bytes::from_static(b"\xff\xd8\xff\xd9"),
    )
        .into_response()
}

#[tokio::test]
async fn mini_program_code_and_url_link_send_wechat_compliant_parameters() {
    unified_database_env::apply_workspace_postgres_env();
    let pool = unified_database_env::integration_database_pool_for_router().await;
    let pg = pool
        .as_postgres()
        .expect("IAM integration database must be PostgreSQL")
        .clone();

    let recorded: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let code_recorded = recorded.clone();
    let link_recorded = recorded.clone();
    let official_account_qr_recorded = recorded.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind WeChat mock listener");
    let address = listener.local_addr().expect("mock listener address");
    let app = Router::new()
        .route(
            "/cgi-bin/token",
            get(|| async {
                Json(json!({
                    "access_token": "mock-access-token",
                    "expires_in": 7200,
                }))
            }),
        )
        .route(
            "/wxa/getwxacodeunlimit",
            post(move |Json(payload): Json<Value>| {
                let recorded = code_recorded.clone();
                async move {
                    if payload["page"] == "pages/error/index" {
                        return (
                            StatusCode::OK,
                            [(header::CONTENT_TYPE, "application/json")],
                            Json(json!({
                                "errcode": 40001,
                                "errmsg": "invalid credential",
                            })),
                        )
                            .into_response();
                    }
                    record_post_body(&recorded, payload)
                }
            }),
        )
        .route(
            "/wxa/generate_urllink",
            post(move |Json(payload): Json<Value>| {
                let recorded = link_recorded.clone();
                async move {
                    record_post_body(&recorded, payload);
                    Json(json!({
                        "errcode": 0,
                        "errmsg": "ok",
                        "url_link": "https://wxaurl.cn/mock",
                    }))
                    .into_response()
                }
            }),
        )
        .route(
            "/cgi-bin/qrcode/create",
            post(move |Json(payload): Json<Value>| {
                let recorded = official_account_qr_recorded.clone();
                async move {
                    recorded
                        .lock()
                        .expect("recorded request lock")
                        .push(payload);
                    Json(json!({
                        "ticket": "mock-official-account-ticket",
                        "expire_seconds": 300,
                        "url": "http://weixin.qq.com/q/mock",
                    }))
                    .into_response()
                }
            }),
        );
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve WeChat mock");
    });
    // SAFETY: this is the only test in this binary and it sets the variable
    // before starting any request.
    unsafe {
        std::env::set_var(WECHAT_API_BASE_ENV, format!("http://{}", address));
    }

    let suffix = format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos()
    );
    let app_id = format!("wx-mock-{suffix}");
    let app_secret = format!("secret-{suffix}");
    let session_key = "sdkwork-qr-wirecase-12345678901";
    let scene = format!("L{session_key}");
    assert_eq!(scene.len(), 32, "mock session key must hit the scene limit");

    let code = sdkwork_iam_web_adapter::create_wechat_mini_program_code(
        &pg,
        &app_id,
        &app_secret,
        &scene,
        "pages/login/index",
        Some("trial"),
    )
    .await
    .expect("mini program code creation should succeed");
    assert!(code.image_data_url.starts_with("data:image/jpeg;base64,"));
    assert_eq!(code.scene, scene);
    assert_eq!(code.page, "pages/login/index");

    let link_query = format!(
        "session_key={}&scan_token=qrs-wire-token&purpose=login",
        session_key
    );
    let link = sdkwork_iam_web_adapter::create_wechat_mini_program_url_link(
        &pg,
        &app_id,
        &app_secret,
        "pages/login/index",
        &link_query,
        Some("trial"),
    )
    .await
    .expect("mini program URL Link creation should succeed");
    assert_eq!(link.url_link, "https://wxaurl.cn/mock");

    let qr_scene = "sdkwork-qr-officialaccount1234";
    let official_account_qr = sdkwork_iam_web_adapter::create_wechat_mp_temp_qr_code(
        &pg,
        &app_id,
        &app_secret,
        qr_scene,
        300,
    )
    .await
    .expect("official account QR creation should succeed");
    assert_eq!(official_account_qr.ticket, "mock-official-account-ticket");
    assert_eq!(official_account_qr.scene, qr_scene);
    assert_eq!(official_account_qr.expire_seconds, 300);
    assert_eq!(
        official_account_qr.image_url,
        "https://mp.weixin.qq.com/cgi-bin/showqrcode?ticket=mock-official-account-ticket"
    );

    let bodies = recorded.lock().expect("recorded request lock");
    assert_eq!(
        bodies.len(),
        3,
        "expected one code, one URL Link, and one official-account QR request"
    );
    let code_body = &bodies[0];
    assert_eq!(code_body["scene"], json!(scene));
    assert_eq!(code_body["page"], json!("pages/login/index"));
    assert_eq!(code_body["env_version"], json!("trial"));
    assert_eq!(code_body["check_path"], json!(false));
    assert!(
        !code_body["page"].as_str().unwrap_or_default().contains('?'),
        "getwxacodeunlimit.page must not carry a query string"
    );

    let link_body = &bodies[1];
    assert_eq!(link_body["path"], json!("pages/login/index"));
    assert_eq!(link_body["query"], json!(link_query));
    assert_eq!(link_body["expire_type"], json!(1));
    assert_eq!(link_body["expire_interval"], json!(1));
    assert_eq!(link_body["env_version"], json!("trial"));
    assert!(
        !link_body["path"].as_str().unwrap_or_default().contains('?'),
        "generate_urllink.path must not carry a query string"
    );
    let official_account_qr_body = &bodies[2];
    assert_eq!(official_account_qr_body["action_name"], json!("QR_SCENE"));
    assert_eq!(official_account_qr_body["expire_seconds"], json!(300));
    assert_eq!(
        official_account_qr_body["action_info"]["scene"]["scene_str"],
        json!(qr_scene)
    );

    // A 200 JSON error body from getwxacodeunlimit is a provider failure, not
    // image data that should be shown as a QR code.
    let error = sdkwork_iam_web_adapter::create_wechat_mini_program_code(
        &pg,
        &app_id,
        &app_secret,
        &scene,
        "pages/error/index",
        None,
    )
    .await
    .expect_err("WeChat JSON error must fail the QR creation");
    assert!(
        error.contains("40001"),
        "unexpected provider error: {error}"
    );
    assert!(
        error.contains("invalid credential"),
        "unexpected provider error: {error}"
    );

    server.abort();
}
