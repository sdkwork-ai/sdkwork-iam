//! WeChat payment-scoped lightweight OAuth flow.
//!
//! The H5 cashier needs the payer's WeChat `openid` to run JSAPI payment
//! inside the WeChat app. This flow performs a silent `snsapi_base`
//! authorization (`code` 鈫?`openid`) without creating an IAM session or
//! linking an OAuth identity 鈥?unlike the full login OAuth flow.
//!
//! Flow:
//!   1. `GET /app/v3/api/oauth/wechat/payment/start?redirect=...`
//!      (authenticated) returns the WeChat authorize URL and stores
//!      state/redirect/tenant in short-lived HttpOnly cookies.
//!   2. WeChat redirects the payer to
//!      `GET /app/v3/api/oauth/wechat/payment/callback?code=...&state=...`;
//!      after CSRF state verification the code is exchanged for the
//!      payer's openid and the payer is redirected back to the cashier
//!      URL with `openid` appended (the cashier runs on a hash router, so
//!      the parameter lands in the hash-internal query).

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::collections::HashMap;

use sdkwork_iam_context_service::Environment;
use sdkwork_iam_web_adapter::{
    build_wechat_oauth_authorize_url, exchange_oauth_authorization_code,
    load_oauth_integration_exchange_context_for_client_any_state,
    load_oauth_integration_exchange_context_for_runtime_app,
};
use sdkwork_web_core::WebRequestContext;

use crate::{
    handlers::postgres_pool_or_error,
    responses::{appbase_error, appbase_ok, iam_session_required_error},
    state::LocalIamState,
    tokens::{generate_opaque_token, resolve_session_from_context},
};

/// Cookie path is scoped to the payment OAuth endpoints only.
const PAYMENT_OAUTH_COOKIE_PATH: &str = "/app/v3/api/oauth/wechat/payment";
const STATE_COOKIE: &str = "sdkwork_wpoauth_state";
const REDIRECT_COOKIE: &str = "sdkwork_wpoauth_redirect";
const TENANT_COOKIE: &str = "sdkwork_wpoauth_tenant";
/// Runtime application id the authorize URL was resolved for.
///
/// The callback is unauthenticated, so without this cookie it re-resolved the
/// tenant's first active WeChat integration. A tenant with more than one
/// official account would then exchange the code against the wrong AppID and
/// secret, which WeChat rejects and which would bind the payer's openid to the
/// wrong application.
const APP_COOKIE: &str = "sdkwork_wpoauth_app";
/// Runtime environment the authorize URL was resolved for.
///
/// The callback is unauthenticated, so it cannot derive the session's
/// environment. It restores this cookie to pick the same Deploy environment's
/// official-account binding the start resolved, instead of guessing one.
const ENVIRONMENT_COOKIE: &str = "sdkwork_wpoauth_env";
/// Capability-token id of the anonymous cashier flow that started this OAuth.
///
/// Present only when the payer paid through a scanned cashier link: it is what
/// lets the callback return a signature bound to that token instead of a bare
/// openid that any client could claim.
const CASHIER_COOKIE: &str = "sdkwork_wpoauth_cashier";
/// WeChat AppID of the payment account the anonymous cashier will settle with.
///
/// The callback is unauthenticated and the payment account can change while the
/// payer is at WeChat, so the resolved AppID is pinned in the cookie; the code
/// is then exchanged against the same official account that will receive the
/// JSAPI prepay.
const WECHAT_APP_COOKIE: &str = "sdkwork_wpoauth_wechat_app";
const STATE_TTL_SECONDS: i64 = 10 * 60;
/// Silent authorization scope: only the openid is returned, no consent page.
const WECHAT_PAYMENT_SCOPE: &str = "snsapi_base";
const MAX_REDIRECT_LENGTH: usize = 512;

/// Starts the WeChat payment OAuth flow for the signed-in user.
///
/// The `redirect` parameter must be a relative path (the cashier route);
/// it is stored in an HttpOnly cookie together with the CSRF state and the
/// tenant id so the unauthenticated callback can restore them.
pub(crate) async fn start_wechat_payment_oauth(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let session = match resolve_session_from_context(pg, &ctx).await {
        Some(session) => session,
        None => return iam_session_required_error(),
    };
    let redirect = match query
        .get("redirect")
        .map(String::as_str)
        .and_then(|value| normalize_payment_oauth_redirect(value).ok())
    {
        Some(redirect) => redirect,
        None => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_wechat_payment_oauth_redirect_invalid",
                "wechat payment oauth redirect must be a non-empty relative path",
            );
        }
    };
    let app_scope = session.context.app_id.trim();
    let deploy_environment = deploy_environment_for(&session.context.environment);
    let provider_ctx = match load_oauth_integration_exchange_context_for_runtime_app(
        pg,
        &session.user.tenant_id,
        "wechat",
        Some(app_scope),
        Some(deploy_environment),
    )
    .await
    {
        Ok(Some(ctx)) => ctx,
        Ok(None) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_wechat_payment_oauth_not_configured",
                "WeChat OAuth is not configured for this tenant",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "iam_wechat_payment_oauth_lookup_failed",
                &error,
            );
        }
    };
    let state = generate_opaque_token("wpoauth");
    let callback_url = payment_oauth_callback_url(&headers);
    let authorize_url =
        match build_wechat_authorize_url(&provider_ctx.provider_client_id, &callback_url, &state) {
            Ok(url) => url,
            Err(error) => {
                return appbase_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "iam_wechat_payment_oauth_authorize_url_failed",
                    &error,
                );
            }
        };

    let mut response = appbase_ok(json!({
        "authorizeUrl": authorize_url,
        "state": state,
        "redirectUri": callback_url,
    }));
    append_payment_oauth_cookie(&mut response, STATE_COOKIE, &state, STATE_TTL_SECONDS);
    append_payment_oauth_cookie(&mut response, REDIRECT_COOKIE, &redirect, STATE_TTL_SECONDS);
    append_payment_oauth_cookie(
        &mut response,
        TENANT_COOKIE,
        &session.user.tenant_id,
        STATE_TTL_SECONDS,
    );
    // Pin the callback to the same integration scope this start resolved. An
    // empty scope clears a stale cookie left by a previous application.
    if app_scope.is_empty() {
        append_payment_oauth_cookie(&mut response, APP_COOKIE, "", 0);
    } else {
        append_payment_oauth_cookie(&mut response, APP_COOKIE, app_scope, STATE_TTL_SECONDS);
    }
    // Pin the environment too: the callback resolves the same official-account
    // binding for the same Deploy environment the start selected.
    append_payment_oauth_cookie(
        &mut response,
        ENVIRONMENT_COOKIE,
        deploy_environment,
        STATE_TTL_SECONDS,
    );
    // A signed-in start resolves the Deploy binding, not a payment-account
    // AppID; clear any stale anonymous hint.
    append_payment_oauth_cookie(&mut response, WECHAT_APP_COOKIE, "", 0);
    // Also clear a cashier cookie left by an abandoned anonymous flow: the
    // callback would otherwise sign this signed-in authorization against the
    // old token id instead of returning the plain payer openid.
    append_payment_oauth_cookie(&mut response, CASHIER_COOKIE, "", 0);
    response
}

/// Starts the WeChat payment OAuth for an anonymous cashier link.
///
/// The scanned QR carries a capability token, not a session, so the payer cannot
/// authorize through the session-bound `/payment/start`. This entry verifies the
/// token itself, restores the tenant from its claims, and records the token id in
/// an HttpOnly cookie so the callback can return an openid **bound to that token**
/// rather than a bare value the cashier would have to trust.
///
/// It creates no IAM session: `snsapi_base` only yields the payer openid.
pub(crate) async fn start_wechat_payment_oauth_for_cashier(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let Some(cashier_token) = query
        .get("cashierToken")
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_wechat_payment_oauth_cashier_token_required",
            "cashier token is required",
        );
    };
    let Some(claims) = verify_cashier_token_for_cashier(&pg, cashier_token).await else {
        // Same observable result for unknown/tampered/expired links.
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_wechat_payment_oauth_cashier_not_found",
            "cashier link is not payable",
        );
    };
    let redirect = match query
        .get("redirect")
        .map(String::as_str)
        .and_then(|value| normalize_payment_oauth_redirect(value).ok())
    {
        Some(redirect) => redirect,
        None => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_wechat_payment_oauth_redirect_invalid",
                "wechat payment oauth redirect must be a non-empty relative path",
            );
        }
    };
    // The payment account that will settle the JSAPI prepay names the AppID.
    // When that AppID is known but has no usable IAM official account, fail
    // closed instead of falling back to a different account (which would make
    // the openid and merchant AppID disagree).
    let cashier_app_id =
        tenant_wechat_pay_app_id(pg, &claims.tenant_id, Some(&state.config.environment)).await;
    let (provider_ctx, cashier_wechat_app_id) = match cashier_app_id {
        Some(app_id) => {
            match load_cashier_wechat_context_for_app_id(pg, &claims.tenant_id, &app_id).await {
                Some(context) => (context, Some(app_id)),
                None => {
                    return appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_wechat_payment_oauth_not_configured",
                        "the WeChat payment account has no usable official account configuration",
                    );
                }
            }
        }
        None => {
            let context = match load_oauth_integration_exchange_context_for_runtime_app(
                pg,
                &claims.tenant_id,
                "wechat",
                None,
                None,
            )
            .await
            {
                Ok(Some(ctx)) => ctx,
                Ok(None) => {
                    return appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_wechat_payment_oauth_not_configured",
                        "WeChat OAuth is not configured for this tenant",
                    );
                }
                Err(error) => {
                    return appbase_error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "iam_wechat_payment_oauth_lookup_failed",
                        &error,
                    );
                }
            };
            (context, None)
        }
    };
    let state_token = generate_opaque_token("wpoauth");
    let callback_url = payment_oauth_callback_url(&headers);
    let authorize_url = match build_wechat_authorize_url(
        &provider_ctx.provider_client_id,
        &callback_url,
        &state_token,
    ) {
        Ok(url) => url,
        Err(error) => {
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_wechat_payment_oauth_authorize_url_failed",
                &error,
            );
        }
    };

    let mut response = appbase_ok(json!({
        "authorizeUrl": authorize_url,
        "state": state_token,
        "redirectUri": callback_url,
    }));
    append_payment_oauth_cookie(&mut response, STATE_COOKIE, &state_token, STATE_TTL_SECONDS);
    append_payment_oauth_cookie(&mut response, REDIRECT_COOKIE, &redirect, STATE_TTL_SECONDS);
    append_payment_oauth_cookie(
        &mut response,
        TENANT_COOKIE,
        &claims.tenant_id,
        STATE_TTL_SECONDS,
    );
    append_payment_oauth_cookie(
        &mut response,
        CASHIER_COOKIE,
        &format!("{}|{}", claims.token_id, claims.epoch),
        STATE_TTL_SECONDS,
    );
    // An anonymous cashier has no application scope; clear any stale scope left
    // by a previous signed-in start in the same browser.
    append_payment_oauth_cookie(&mut response, APP_COOKIE, "", 0);
    append_payment_oauth_cookie(&mut response, ENVIRONMENT_COOKIE, "", 0);
    match cashier_wechat_app_id.as_deref() {
        Some(app_id) => {
            append_payment_oauth_cookie(&mut response, WECHAT_APP_COOKIE, app_id, STATE_TTL_SECONDS)
        }
        None => append_payment_oauth_cookie(&mut response, WECHAT_APP_COOKIE, "", 0),
    }
    response
}

/// Resolves the IAM official-account OAuth client for one WeChat AppID.
async fn load_cashier_wechat_context_for_app_id(
    pg: &sqlx::PgPool,
    tenant_id: &str,
    app_id: &str,
) -> Option<sdkwork_iam_web_adapter::OAuthIntegrationExchangeContext> {
    use sqlx::Row;

    let account = sqlx::query(
        "SELECT ra.tenant_id, ra.integration_id, ra.oauth_client_id \
         FROM iam_oauth_resource_account ra \
         WHERE ra.provider_code = 'wechat' \
           AND ra.resource_account_kind = 'official_account' \
           AND ra.enabled = 1 AND ra.status = 'active' \
           AND ra.provider_account_id = $2 \
           AND (ra.tenant_id = $1 OR ra.tenant_id = '0') \
         ORDER BY CASE WHEN ra.tenant_id = $1 THEN 0 ELSE 1 END, ra.updated_at DESC, ra.id \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(app_id)
    .fetch_optional(pg)
    .await
    .ok()??;
    let account_tenant_id: String = account.get(0);
    let integration_id: String = account.get(1);
    let stored_client_id: Option<String> = account.get(2);

    let client = sqlx::query(
        "SELECT id FROM iam_oauth_client \
         WHERE tenant_id = $1 AND integration_id = $2 AND provider_code = 'wechat' \
           AND provider_client_id = $3 AND enabled = 1 AND status = 'active' \
         ORDER BY CASE WHEN id = $4 THEN 0 ELSE 1 END, id \
         LIMIT 1",
    )
    .bind(&account_tenant_id)
    .bind(&integration_id)
    .bind(app_id)
    .bind(stored_client_id.as_deref().unwrap_or(""))
    .fetch_optional(pg)
    .await
    .ok()??;
    let oauth_client_id: String = client.get(0);

    load_oauth_integration_exchange_context_for_client_any_state(
        pg,
        &account_tenant_id,
        &integration_id,
        &oauth_client_id,
        "wechat",
        app_id,
    )
    .await
    .ok()
    .flatten()
}

/// Reads the scan-code AppID of the tenant's single active WeChat Pay account.
async fn tenant_wechat_pay_app_id(
    pg: &sqlx::PgPool,
    tenant_id: &str,
    runtime_environment: Option<&str>,
) -> Option<String> {
    use sqlx::Row;

    let rows = sqlx::query(
        "SELECT environment, metadata::text AS metadata \
         FROM commerce_payment_provider_account \
         WHERE tenant_id = CAST($1 AS TEXT) \
           AND LOWER(provider_code) = 'wechat_pay' \
           AND status = 'active' AND deleted_at IS NULL \
         ORDER BY updated_at DESC, id DESC \
         LIMIT 3",
    )
    .bind(tenant_id)
    .fetch_all(pg)
    .await
    .ok()?;
    let accounts: Vec<(String, String)> = rows
        .iter()
        .filter_map(|row| {
            let environment: String = row.try_get("environment").ok()?;
            let metadata: String = row.try_get("metadata").ok()?;
            Some((environment, metadata))
        })
        .collect();
    if let Some(app_id) = select_wechat_pay_app_id(&accounts, runtime_environment) {
        return Some(app_id);
    }
    // Same-environment duplicates (or an account whose environment is not
    // recorded) can still be resolved when the payment channels point at
    // exactly one of them: that is the account checkout itself will use.
    let channel_accounts = sqlx::query_scalar::<_, String>(
        "SELECT DISTINCT c.provider_account_id \
         FROM commerce_payment_channel c \
         WHERE c.tenant_id = CAST($1 AS TEXT) \
           AND LOWER(c.provider_code) = 'wechat_pay' \
           AND c.status = 'active' AND c.deleted_at IS NULL \
           AND c.provider_account_id IS NOT NULL \
         LIMIT 2",
    )
    .bind(tenant_id)
    .fetch_all(pg)
    .await
    .ok()?;
    if channel_accounts.len() != 1 {
        return None;
    }
    let metadata = sqlx::query_scalar::<_, String>(
        "SELECT metadata::text FROM commerce_payment_provider_account \
         WHERE tenant_id = CAST($1 AS TEXT) AND id = CAST($2 AS TEXT) \
           AND status = 'active' AND deleted_at IS NULL \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&channel_accounts[0])
    .fetch_optional(pg)
    .await
    .ok()??;
    wechat_app_id_from_metadata(&metadata)
}

/// Selects the WeChat Pay account AppID for the deployment environment.
///
/// A tenant commonly keeps a development/sandbox and a production merchant
/// account active at the same time. Prefer the row whose environment matches
/// the running deployment; if that still leaves several candidates, keep the
/// tenant-wide fallback instead of guessing.
fn select_wechat_pay_app_id(
    accounts: &[(String, String)],
    runtime_environment: Option<&str>,
) -> Option<String> {
    let candidates: &[&str] = match runtime_environment
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("prod" | "production") => &["production"],
        Some("test" | "testing") => &["test", "sandbox"],
        Some("dev" | "development" | "local") => &["development", "sandbox"],
        _ => &[],
    };
    // The first environment with a usable account wins (test before sandbox,
    // development before sandbox); more than one account in that environment
    // is ambiguous and falls back.
    for candidate in candidates {
        let mut matched: Vec<String> = accounts
            .iter()
            .filter(|(environment, _)| environment.trim().eq_ignore_ascii_case(candidate))
            .filter_map(|(_, metadata)| wechat_app_id_from_metadata(metadata))
            .collect();
        match matched.len() {
            0 => continue,
            1 => return matched.pop(),
            _ => return None,
        }
    }
    if accounts.len() == 1 {
        return wechat_app_id_from_metadata(&accounts[0].1);
    }
    None
}

/// Extracts `metadata.appId` from a payment account metadata document.
fn wechat_app_id_from_metadata(metadata: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(metadata)
        .ok()?
        .get("appId")?
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Verifies a cashier capability token with its tenant key.
async fn verify_cashier_token_for_cashier(
    pg: &sqlx::PgPool,
    token: &str,
) -> Option<sdkwork_utils_rust::CashierTokenClaims> {
    let token = resolve_cashier_short_link_token(pg, token).await?;
    // The tenant and epoch are read from the (still unverified) payload only to
    // select the derivation key; the signature must then validate under that
    // tenant's epoch key, so a foreign tenant or epoch cannot pass.
    let tenant_id = sdkwork_utils_rust::peek_cashier_token_tenant(&token)?;
    let epoch = sdkwork_utils_rust::peek_cashier_token_epoch(&token);
    let now = sdkwork_utils_rust::now().timestamp();
    let Some(secrets) = load_cashier_signing_secrets(pg, &tenant_id).await else {
        return None;
    };
    for secret in secrets.all() {
        let Ok(key) =
            sdkwork_utils_rust::derive_cashier_token_key_with_epoch(secret, &tenant_id, epoch)
        else {
            continue;
        };
        if let Ok(claims) = sdkwork_utils_rust::verify_cashier_token(
            &token,
            &key,
            now,
            sdkwork_utils_rust::CASHIER_TOKEN_AUDIENCE,
        ) {
            return Some(claims);
        }
    }
    None
}

/// Resolves a short cashier link (`s1.<22>`) to the real signed token stored in
/// the payment-side mapping. Non-short tokens pass through unchanged.
async fn resolve_cashier_short_link_token(pg: &sqlx::PgPool, token: &str) -> Option<String> {
    if !sdkwork_utils_rust::is_cashier_short_link_segment(token) {
        return Some(token.to_owned());
    }
    let short_id = token
        .trim()
        .strip_prefix(sdkwork_utils_rust::CASHIER_SHORT_LINK_PREFIX)?;
    let row = sqlx::query(
        r#"
        SELECT tenant_id, key_epoch, token_ciphertext
        FROM commerce_payment_cashier_link
        WHERE short_id = CAST($1 AS TEXT)
          AND status = 'active'
          AND expires_at > NOW()
        LIMIT 1
        "#,
    )
    .bind(short_id)
    .fetch_optional(pg)
    .await
    .ok()?;
    let Some(row) = row else {
        return None;
    };
    use sqlx::Row;
    let tenant_id = row.try_get::<String, _>("tenant_id").ok()?;
    let key_epoch = row.try_get::<i64, _>("key_epoch").ok()?;
    let ciphertext = row.try_get::<String, _>("token_ciphertext").ok()?;
    let secrets = load_cashier_signing_secrets(pg, &tenant_id).await?;
    for secret in secrets.all() {
        if let Ok(signed) = sdkwork_utils_rust::decrypt_cashier_short_link_token(
            secret,
            &tenant_id,
            key_epoch,
            &ciphertext,
        ) {
            return Some(signed);
        }
    }
    None
}

/// Tenant cashier signing material with the epoch its current secret belongs to.
///
/// The previous secret is the one a rotation replaced; because every rotation
/// advances the epoch by exactly one, the previous secret belongs to
/// `key_epoch - 1`. Keeping both the secret and the epoch together is what lets
/// the openid binding be signed with the same key the capability token was
/// minted under during the rotation grace window.
struct CashierSigningSecrets {
    key_epoch: i64,
    current: Vec<u8>,
    previous: Option<Vec<u8>>,
}

impl CashierSigningSecrets {
    fn all(&self) -> Vec<&[u8]> {
        let mut secrets = vec![self.current.as_slice()];
        if let Some(previous) = self.previous.as_deref() {
            secrets.push(previous);
        }
        secrets
    }

    /// The secret that derived the tenant key for `key_epoch`.
    fn for_epoch(&self, key_epoch: i64) -> Option<&[u8]> {
        if key_epoch == self.key_epoch {
            return Some(self.current.as_slice());
        }
        if key_epoch.checked_add(1) == Some(self.key_epoch) {
            return self.previous.as_deref();
        }
        None
    }
}

/// Loads the signing secrets valid for a tenant from the payment settings table.
///
/// Returns the payment-center managed secret (active plus its rotation grace
/// secret) opened by the host-installed cipher. An empty result disables the
/// anonymous cashier (no stored secret, disabled, or provider unavailable).
async fn load_cashier_signing_secrets(
    pg: &sqlx::PgPool,
    tenant_id: &str,
) -> Option<CashierSigningSecrets> {
    load_stored_cashier_signing_secrets(pg, tenant_id)
        .await
        .ok()
        .flatten()
}

async fn load_stored_cashier_signing_secrets(
    pg: &sqlx::PgPool,
    tenant_id: &str,
) -> Result<Option<CashierSigningSecrets>, ()> {
    let cipher = sdkwork_utils_rust::cashier_signing_key_cipher().map_err(|_| ())?;
    let tenant = tenant_id.trim();
    let scopes: &[&str] = if tenant.is_empty() || tenant == "0" {
        &["0"]
    } else {
        &[tenant, "0"]
    };
    for scope in scopes {
        let row = sqlx::query(
            r#"
            SELECT enabled, key_epoch, secret_ciphertext, secret_encryption_key_id,
                   secret_encryption_algorithm,
                   previous_secret_ciphertext, previous_secret_encryption_key_id,
                   previous_secret_encryption_algorithm,
                   EXTRACT(EPOCH FROM previous_secret_expires_at)::BIGINT
                       AS previous_secret_expires_at_unix
            FROM commerce_payment_cashier_token_setting
            WHERE tenant_id = CAST($1 AS TEXT)
            LIMIT 1
            "#,
        )
        .bind(scope)
        .fetch_optional(pg)
        .await
        .map_err(|_| ())?;
        let Some(row) = row else {
            continue;
        };
        use sqlx::Row;
        // An existing tenant row is authoritative: a disabled row or a row
        // without a stored secret stops resolution instead of inheriting the
        // platform row's key.
        if !row.try_get::<bool, _>("enabled").unwrap_or(true) {
            return Ok(None);
        }
        let ciphertext: String = row.try_get("secret_ciphertext").unwrap_or_default();
        if ciphertext.trim().is_empty() {
            return Ok(None);
        }
        let current = cipher
            .open(
                scope,
                &ciphertext,
                &row.try_get::<String, _>("secret_encryption_key_id")
                    .unwrap_or_default(),
                &row.try_get::<String, _>("secret_encryption_algorithm")
                    .unwrap_or_default(),
            )
            .map_err(|_| ())?;
        let previous_ciphertext: String = row
            .try_get("previous_secret_ciphertext")
            .unwrap_or_default();
        let previous_expires_at: Option<i64> = row
            .try_get("previous_secret_expires_at_unix")
            .ok()
            .flatten();
        let now = sdkwork_utils_rust::now().timestamp();
        let previous = if !previous_ciphertext.trim().is_empty()
            && previous_expires_at.is_some_and(|expires_at| expires_at > now)
        {
            Some(
                cipher
                    .open(
                        scope,
                        &previous_ciphertext,
                        &row.try_get::<String, _>("previous_secret_encryption_key_id")
                            .unwrap_or_default(),
                        &row.try_get::<String, _>("previous_secret_encryption_algorithm")
                            .unwrap_or_default(),
                    )
                    .map_err(|_| ())?,
            )
        } else {
            None
        };
        return Ok(Some(CashierSigningSecrets {
            key_epoch: row.try_get::<i64, _>("key_epoch").unwrap_or(1).max(1),
            current,
            previous,
        }));
    }
    Ok(None)
}

/// Handles the WeChat authorize redirect: verifies the CSRF state,
pub(crate) async fn handle_wechat_payment_oauth_callback(
    State(state): State<LocalIamState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let code = match query
        .get("code")
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(code) => code.to_owned(),
        None => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_wechat_payment_oauth_code_required",
                "WeChat payment authorization code is required",
            );
        }
    };
    let state_param = match query
        .get("state")
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(state) => state.to_owned(),
        None => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_wechat_payment_oauth_state_required",
                "WeChat payment authorization state is required",
            );
        }
    };
    let Some(redirect) = read_payment_oauth_cookie(&headers, REDIRECT_COOKIE) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_wechat_payment_oauth_context_missing",
            "WeChat payment oauth context cookie is missing or expired",
        );
    };
    let cookie_state = read_payment_oauth_cookie(&headers, STATE_COOKIE);
    if cookie_state.as_deref() != Some(state_param.as_str()) {
        return payment_oauth_redirect_response(&redirect, "error", "invalid_state");
    }
    let tenant_id = match read_payment_oauth_cookie(&headers, TENANT_COOKIE) {
        Some(tenant_id) if !tenant_id.is_empty() => tenant_id,
        _ => return payment_oauth_redirect_response(&redirect, "error", "context_missing"),
    };
    let callback_url = payment_oauth_callback_url(&headers);
    // Restore the scope the start request used; an anonymous cashier link has
    // no application scope and keeps the tenant-wide resolution.
    let app_scope = read_payment_oauth_cookie(&headers, APP_COOKIE)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    // The environment cookie is what makes the callback resolve the same Deploy
    // environment's official-account binding the start selected.
    let deploy_environment = read_payment_oauth_cookie(&headers, ENVIRONMENT_COOKIE)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    // The anonymous cashier pins the payment account's AppID; the signed-in
    // flow resolves the Deploy binding from the app/environment cookies.
    let pinned_wechat_app_id = read_payment_oauth_cookie(&headers, WECHAT_APP_COOKIE)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let provider_ctx = match pinned_wechat_app_id.as_deref() {
        Some(app_id) => {
            match load_cashier_wechat_context_for_app_id(pg, &tenant_id, app_id).await {
                Some(ctx) => ctx,
                None => {
                    return payment_oauth_redirect_response(&redirect, "error", "not_configured");
                }
            }
        }
        None => match load_oauth_integration_exchange_context_for_runtime_app(
            pg,
            &tenant_id,
            "wechat",
            app_scope.as_deref(),
            deploy_environment.as_deref(),
        )
        .await
        {
            Ok(Some(ctx)) => ctx,
            Ok(None) => {
                return payment_oauth_redirect_response(&redirect, "error", "not_configured");
            }
            Err(_) => {
                return payment_oauth_redirect_response(&redirect, "error", "lookup_failed");
            }
        },
    };
    let profile =
        match exchange_oauth_authorization_code(&provider_ctx, &code, &callback_url, None, None)
            .await
        {
            Ok(profile) => profile,
            Err(_) => {
                return payment_oauth_redirect_response(&redirect, "error", "exchange_failed");
            }
        };
    // Anonymous cashier: the payer has no session, so the openid must be returned
    // in a form the order service can verify against the capability token instead
    // of trusting a client-supplied value.
    if let Some(cashier_cookie) = read_payment_oauth_cookie(&headers, CASHIER_COOKIE)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        // The cookie carries `tokenId|keyEpoch` so the binding is signed with the
        // same tenant key epoch the order service derives from the token claims.
        // Cookies issued before epoch rotation (plain token id) default to epoch 1.
        let (cashier_token_id, key_epoch) = cashier_cookie
            .split_once('|')
            .map(|(token_id, epoch)| {
                (
                    token_id.trim().to_owned(),
                    epoch.trim().parse::<i64>().unwrap_or(1),
                )
            })
            .unwrap_or((cashier_cookie.clone(), 1));
        if cashier_token_id.is_empty() {
            return payment_oauth_redirect_response(&redirect, "error", "context_missing");
        }
        let Some(binding) = sign_openid_binding(
            &pg,
            &tenant_id,
            &cashier_token_id,
            key_epoch,
            &profile.subject,
        )
        .await
        else {
            return payment_oauth_redirect_response(&redirect, "error", "context_missing");
        };
        let target = append_query_component(&redirect, "openid", &profile.subject);
        let target = append_query_component(&target, "openidBinding", &binding);
        return payment_oauth_redirect_to(&target);
    }
    payment_oauth_redirect_response(&redirect, "openid", &profile.subject)
}

/// Signs the payer openid against the cashier token id and key epoch.
///
/// The order service recomputes the same HMAC from the tenant signing secret for
/// the epoch carried in the capability token, so an openid cannot be replayed
/// onto another cashier link and cannot be invented.
async fn sign_openid_binding(
    pg: &sqlx::PgPool,
    tenant_id: &str,
    token_id: &str,
    key_epoch: i64,
    openid: &str,
) -> Option<String> {
    let secrets = load_cashier_signing_secrets(pg, tenant_id).await?;
    // Sign with the secret that belongs to the token's epoch. Using the current
    // secret for a token minted one epoch earlier produces a binding the order
    // service can never verify, which breaks anonymous OAuth for the whole
    // rotation grace window.
    let secret = secrets.for_epoch(key_epoch)?;
    let key = sdkwork_utils_rust::derive_cashier_token_key_with_epoch(secret, tenant_id, key_epoch)
        .ok()?;
    Some(sdkwork_utils_rust::hmac_sha256_base64url(
        sdkwork_utils_rust::cashier_openid_binding_message(token_id, openid).as_bytes(),
        &key,
    ))
}

/// Maps the IAM runtime environment to the Deploy lifecycle key.
///
/// The two planes spell the same deployment tier differently (`prod` vs
/// `production`, `dev` vs `development`); the Deploy binding is keyed by the
/// latter, so the payment OAuth must translate instead of passing the IAM value
/// through and silently failing to match the environment's binding.
fn deploy_environment_for(environment: &Environment) -> &'static str {
    match environment {
        Environment::Prod => "production",
        Environment::Test => "test",
        Environment::Dev => "development",
    }
}

/// Builds the WeChat web authorization URL with silent `snsapi_base` scope.
fn build_wechat_authorize_url(
    app_id: &str,
    redirect_uri: &str,
    state: &str,
) -> Result<String, String> {
    build_wechat_oauth_authorize_url(app_id, redirect_uri, WECHAT_PAYMENT_SCOPE, state)
}

/// Derives the payment OAuth callback URL from the request host. The host
/// must match the WeChat official-account authorized web domain
/// (domain-level configuration; the path is free-form).
fn payment_oauth_callback_url(headers: &HeaderMap) -> String {
    let host = headers
        .get("x-forwarded-host")
        .and_then(|value| value.to_str().ok())
        .filter(|value| is_safe_host(value))
        .or_else(|| {
            headers
                .get(header::HOST)
                .and_then(|value| value.to_str().ok())
                .filter(|value| is_safe_host(value))
        })
        .unwrap_or("localhost");
    format!("https://{host}{PAYMENT_OAUTH_COOKIE_PATH}/callback")
}

/// Host values must be a plain `host[:port]` pair 鈥?no path, credentials
/// or whitespace 鈥?so they cannot smuggle an external target into the
/// authorize redirect_uri.
fn is_safe_host(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 253
        && !value.contains('/')
        && !value.contains('@')
        && !value.contains(char::is_whitespace)
}

/// Redirect paths must be relative so the OAuth callback cannot be used as
/// an open redirector.
fn normalize_payment_oauth_redirect(value: &str) -> Result<String, &'static str> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_REDIRECT_LENGTH {
        return Err("redirect must be a non-empty relative path");
    }
    if !trimmed.starts_with('/') || trimmed.starts_with("//") || trimmed.contains("://") {
        return Err("redirect must be a relative path");
    }
    if trimmed.contains(['\r', '\n', '\t']) {
        return Err("redirect must not contain control characters");
    }
    Ok(trimmed.to_owned())
}

/// Appends a query component to a location string, honoring an existing
/// query (hash-router locations keep their `#` intact).
fn append_query_component(location: &str, key: &str, value: &str) -> String {
    let separator = if location.contains('?') { '&' } else { '?' };
    format!(
        "{location}{separator}{key}={}",
        percent_encode_component(value)
    )
}

/// Percent-encodes a value for use as a single query component (RFC 3986
/// unreserved characters stay literal).
fn percent_encode_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

fn payment_oauth_cookie(name: &str, value: &str, max_age: i64) -> String {
    format!(
        "{name}={value}; Path={PAYMENT_OAUTH_COOKIE_PATH}; Max-Age={max_age}; HttpOnly; SameSite=Lax"
    )
}

fn append_payment_oauth_cookie(response: &mut Response, name: &str, value: &str, max_age: i64) {
    response.headers_mut().append(
        header::SET_COOKIE,
        HeaderValue::from_str(&payment_oauth_cookie(name, value, max_age))
            .expect("payment oauth cookie header"),
    );
}

fn read_payment_oauth_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookie_header = headers.get(header::COOKIE)?.to_str().ok()?;
    for pair in cookie_header.split(';') {
        let pair = pair.trim();
        if let Some((key, value)) = pair.split_once('=') {
            if key.trim() == name {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

/// 302 back to the cashier with the openid (or an `error` code) appended,
/// clearing the state cookies.
fn payment_oauth_redirect_response(location: &str, key: &str, value: &str) -> Response {
    payment_oauth_redirect_to(&append_query_component(location, key, value))
}

/// 302 to an already-assembled cashier URL, clearing every state cookie.
///
/// Used by the anonymous cashier flow, which appends both the openid and its
/// token binding before redirecting.
fn payment_oauth_redirect_to(target: &str) -> Response {
    let mut response = (
        StatusCode::FOUND,
        [
            (header::LOCATION, target.to_owned()),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
    )
        .into_response();
    for name in [
        STATE_COOKIE,
        REDIRECT_COOKIE,
        TENANT_COOKIE,
        CASHIER_COOKIE,
        APP_COOKIE,
        ENVIRONMENT_COOKIE,
        WECHAT_APP_COOKIE,
    ] {
        append_payment_oauth_cookie(&mut response, name, "", 0);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::{
        append_query_component, build_wechat_authorize_url, deploy_environment_for, is_safe_host,
        normalize_payment_oauth_redirect, percent_encode_component, select_wechat_pay_app_id,
        wechat_app_id_from_metadata, CashierSigningSecrets, WECHAT_PAYMENT_SCOPE,
    };
    use sdkwork_iam_context_service::Environment;

    fn signing_secrets(key_epoch: i64) -> CashierSigningSecrets {
        CashierSigningSecrets {
            key_epoch,
            current: b"current-secret".to_vec(),
            previous: Some(b"previous-secret".to_vec()),
        }
    }

    #[test]
    fn openid_binding_uses_the_secret_that_matches_the_token_epoch() {
        let secrets = signing_secrets(3);
        assert_eq!(
            secrets.for_epoch(3),
            Some(b"current-secret".as_slice()),
            "the current epoch must use the current secret"
        );
        assert_eq!(
            secrets.for_epoch(2),
            Some(b"previous-secret".as_slice()),
            "a token minted one epoch earlier must use the rotation grace secret"
        );
        assert_eq!(
            secrets.for_epoch(1),
            None,
            "an epoch outside the retained window must fail closed"
        );
    }

    fn account(environment: &str, app_id: &str) -> (String, String) {
        (environment.to_owned(), format!(r#"{{"appId":"{app_id}"}}"#))
    }

    #[test]
    fn cashier_payment_account_is_selected_by_the_deployment_environment() {
        let accounts = vec![
            account("development", "wx-dev"),
            account("production", "wx-prod"),
        ];
        assert_eq!(
            select_wechat_pay_app_id(&accounts, Some("production")).as_deref(),
            Some("wx-prod")
        );
        assert_eq!(
            select_wechat_pay_app_id(&accounts, Some("dev")).as_deref(),
            Some("wx-dev")
        );
        // Test prefers the test account over the sandbox fallback.
        let test_accounts = vec![account("sandbox", "wx-sandbox"), account("test", "wx-test")];
        assert_eq!(
            select_wechat_pay_app_id(&test_accounts, Some("test")).as_deref(),
            Some("wx-test")
        );
        // Two accounts in the same environment are ambiguous.
        let ambiguous = vec![
            account("production", "wx-prod-1"),
            account("production", "wx-prod-2"),
        ];
        assert_eq!(select_wechat_pay_app_id(&ambiguous, Some("prod")), None);
    }

    #[test]
    fn cashier_wechat_app_id_comes_from_payment_account_metadata() {
        assert_eq!(
            wechat_app_id_from_metadata(r#"{"appId":"wx-cashier-app"}"#).as_deref(),
            Some("wx-cashier-app")
        );
        assert_eq!(
            wechat_app_id_from_metadata(r#"{"appId":"  wx-cashier-app  "}"#).as_deref(),
            Some("wx-cashier-app")
        );
        assert_eq!(wechat_app_id_from_metadata(r#"{"appId":"   "}"#), None);
        assert_eq!(wechat_app_id_from_metadata("{}"), None);
        assert_eq!(wechat_app_id_from_metadata("not-json"), None);
    }

    #[test]
    fn deploy_environment_matches_the_binding_lifecycle_keys() {
        assert_eq!(deploy_environment_for(&Environment::Prod), "production");
        assert_eq!(deploy_environment_for(&Environment::Test), "test");
        assert_eq!(deploy_environment_for(&Environment::Dev), "development");
    }

    #[test]
    fn normalize_redirect_accepts_relative_paths() {
        assert_eq!(
            normalize_payment_oauth_redirect("/#/orders/123/cashier"),
            Ok("/#/orders/123/cashier".to_owned())
        );
        assert_eq!(
            normalize_payment_oauth_redirect("/orders/123/cashier?scene=recharge"),
            Ok("/orders/123/cashier?scene=recharge".to_owned())
        );
    }

    #[test]
    fn normalize_redirect_rejects_open_redirectors() {
        assert!(normalize_payment_oauth_redirect("https://evil.example").is_err());
        assert!(normalize_payment_oauth_redirect("//evil.example/path").is_err());
        assert!(normalize_payment_oauth_redirect("javascript:alert(1)").is_err());
        assert!(normalize_payment_oauth_redirect("").is_err());
        assert!(normalize_payment_oauth_redirect("   ").is_err());
        assert!(normalize_payment_oauth_redirect(&"a".repeat(600)).is_err());
    }

    #[test]
    fn append_query_honors_existing_query() {
        assert_eq!(
            append_query_component("/#/orders/1/cashier", "openid", "o_abc"),
            "/#/orders/1/cashier?openid=o_abc"
        );
        assert_eq!(
            append_query_component("/#/orders/1/cashier?scene=recharge", "openid", "o_abc"),
            "/#/orders/1/cashier?scene=recharge&openid=o_abc"
        );
    }

    #[test]
    fn percent_encoding_keeps_unreserved_characters() {
        assert_eq!(percent_encode_component("abc-._~123"), "abc-._~123");
        assert_eq!(
            percent_encode_component("https://im.sdkwork.com/cb"),
            "https%3A%2F%2Fim.sdkwork.com%2Fcb"
        );
        // Restores the UTF-8 original of this literal (it had been transcoded
        // through GBK); the expected percent-encoding below is unchanged.
        assert_eq!(percent_encode_component("o_中文"), "o_%E4%B8%AD%E6%96%87");
    }

    #[test]
    fn authorize_url_uses_snsapi_base_scope_and_wechat_redirect_fragment() {
        let url = build_wechat_authorize_url("wxappid", "https://im.sdkwork.com/cb", "state1");
        assert!(url.is_ok());
        if let Ok(url) = url {
            assert!(url.starts_with("https://open.weixin.qq.com/connect/oauth2/authorize?"));
            assert!(url.contains("appid=wxappid"));
            assert!(url.contains("redirect_uri=https%3A%2F%2Fim.sdkwork.com%2Fcb"));
            assert!(url.contains("response_type=code"));
            assert!(url.contains(&format!("scope={}", WECHAT_PAYMENT_SCOPE)));
            assert!(url.contains("state=state1"));
            assert!(url.ends_with("#wechat_redirect"));
        }
    }

    #[test]
    fn authorize_url_rejects_empty_state_or_redirect() {
        assert!(build_wechat_authorize_url("wxappid", "", "state1").is_err());
        assert!(build_wechat_authorize_url("wxappid", "https://im.sdkwork.com/cb", "").is_err());
    }

    #[test]
    fn safe_host_rejects_paths_and_credentials() {
        assert!(is_safe_host("im.sdkwork.com"));
        assert!(is_safe_host("im.sdkwork.com:8443"));
        assert!(!is_safe_host("im.sdkwork.com/evil"));
        assert!(!is_safe_host("user@im.sdkwork.com"));
        assert!(!is_safe_host("im.sdkwork.com/path"));
        assert!(!is_safe_host(""));
    }
}
