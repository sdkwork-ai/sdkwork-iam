use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use std::collections::BTreeMap;

use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde_json::Value;
use sqlx::{PgConnection, PgPool, Row};

use crate::alipay_signature::{build_signed_request, parse_oauth_token_response};
use crate::apple_client_secret::{
    generate_apple_client_secret, is_apple_private_key, AppleClientSecretConfig,
};
use crate::oauth_login_local::LocalOAuthProviderProfile;
use crate::oauth_provider_catalog::normalize_oauth_provider_code;
use crate::signing_secrets::decode_signing_secret_ref;

const SECRET_KIND_CLIENT_SECRET: &str = "client_secret";

#[derive(Clone, Debug)]
pub struct OAuthIntegrationExchangeContext {
    /// Tenant that owns the OAuth client/integration. A platform-owned official
    /// account may serve a customer session, so this is not always the session
    /// tenant.
    pub tenant_id: String,
    pub integration_id: String,
    pub oauth_client_row_id: String,
    pub provider_code: String,
    pub provider_client_id: String,
    /// Provider-side application reference the connection carries.
    ///
    /// Apple stores its signing-key reference here as `teamId:keyId`; other
    /// providers leave it unused.
    pub provider_app_id: Option<String>,
    /// The connection's provider tenant identifier (column
    /// `iam_oauth_client.provider_tenant_id`).
    ///
    /// Apple may also carry its `teamId:keyId` reference here through the
    /// existing provider-tenant field, so an operator can configure Apple
    /// without a dedicated credential field.
    pub provider_tenant_id: Option<String>,
    pub provider_union_scope_id: Option<String>,
    pub client_auth_method: String,
    pub client_secret: String,
    /// Opaque identity of the credential used to build this context. This is
    /// safe to compare across an external provider call and must never contain
    /// the plaintext secret.
    pub client_secret_revision: String,
    pub token_endpoint: String,
    pub userinfo_endpoint: Option<String>,
    pub protocol_family: String,
    pub supports_userinfo: bool,
}

#[derive(Clone, Debug)]
struct ResolvedOAuthClientSecret {
    value: String,
    revision: String,
}

#[derive(Clone, Debug)]
struct OAuthTokenResponse {
    access_token: String,
    open_id: Option<String>,
    /// Weibo's token response carries the account id that its userinfo
    /// endpoint needs as a query parameter.
    uid: Option<String>,
    union_id: Option<String>,
    /// The scope the provider actually granted for this token (WeChat echoes
    /// `snsapi_base` or `snsapi_userinfo`). Missing for providers that do not
    /// echo a scope; the requested scope is used then.
    granted_scope: Option<String>,
    id_token: Option<String>,
    #[allow(dead_code)]
    token_type: Option<String>,
}

/// Decides whether provider userinfo must be fetched after the token
/// exchange.
///
/// WeChat official-account web authorization grants either `snsapi_base`
/// (silent: openid only — `/sns/userinfo` rejects a `snsapi_base` access
/// token with `48001 api unauthorized`) or `snsapi_userinfo` (explicit
/// consent: nickname/avatar available). The granted scope in the token
/// response is authoritative; when WeChat does not echo it, the scope
/// requested at authorization time decides; providers without a scope
/// concept keep fetching userinfo.
/// Decodes and validates the claims of an OIDC id_token payload.
///
/// @param id_token - compact JWT returned by the provider's token endpoint.
/// @param provider_code - the normalized provider, used for issuer rules.
/// @param client_id - the OAuth client the token must be issued to.
/// @returns the claims, or `Ok(None)` when the token carries no payload.
fn decode_oidc_id_token_claims(
    id_token: &str,
    provider_code: &str,
    client_id: &str,
) -> Result<Option<Value>, String> {
    let mut segments = id_token.trim().split('.');
    let Some(_header) = segments.next() else {
        return Ok(None);
    };
    let Some(payload) = segments.next() else {
        return Err("OIDC id_token is malformed: missing payload".to_string());
    };
    if payload.is_empty() {
        return Err("OIDC id_token is malformed: empty payload".to_string());
    }
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| "OIDC id_token payload is not valid base64url".to_string())?;
    let claims: Value = serde_json::from_slice(&decoded)
        .map_err(|_| "OIDC id_token payload is not valid JSON".to_string())?;
    if !claims.is_object() {
        return Err("OIDC id_token payload is not a JSON object".to_string());
    }
    if provider_code == "apple"
        && claims.get("iss").and_then(Value::as_str) != Some("https://appleid.apple.com")
    {
        return Err("Apple id_token issuer is invalid".to_string());
    }
    let audience_matches = match claims.get("aud") {
        Some(Value::String(value)) => value == client_id,
        Some(Value::Array(values)) => values.iter().any(|value| value.as_str() == Some(client_id)),
        _ => false,
    };
    if !client_id.trim().is_empty() && !audience_matches {
        return Err("OIDC id_token audience does not match the OAuth client".to_string());
    }
    let now = chrono::Utc::now().timestamp().max(0) as u64;
    match claims.get("exp").and_then(Value::as_u64) {
        Some(exp) if exp > now => {}
        Some(_) => return Err("OIDC id_token has expired".to_string()),
        None => return Err("OIDC id_token is missing its expiry".to_string()),
    }
    Ok(Some(claims))
}

fn should_fetch_userinfo(
    provider_code: &str,
    requested_scope: Option<&str>,
    granted_scope: Option<&str>,
) -> bool {
    if !matches!(provider_code, "wechat" | "wechat_open") {
        return true;
    }
    let scope = granted_scope
        .or(requested_scope)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match scope {
        Some(scope) => scope
            .split_whitespace()
            .any(|part| part == "snsapi_userinfo"),
        None => true,
    }
}

pub async fn load_oauth_integration_exchange_context(
    pg: &PgPool,
    tenant_id: &str,
    provider_code: &str,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    load_oauth_integration_exchange_context_for_app(pg, tenant_id, provider_code, None, None).await
}

pub async fn load_oauth_integration_exchange_context_for_app(
    pg: &PgPool,
    tenant_id: &str,
    provider_code: &str,
    runtime_app_id: Option<&str>,
    surface_code: Option<&str>,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    let normalized = normalize_oauth_provider_code(provider_code)
        .ok_or_else(|| "OAuth provider is invalid".to_string())?;

    let row = sqlx::query(
        "SELECT i.id, c.id, c.provider_client_id, c.provider_tenant_id, c.client_auth_method, \
                COALESCE(c.token_endpoint_override, cat.token_endpoint) AS token_endpoint, \
                COALESCE(c.userinfo_endpoint_override, cat.userinfo_endpoint) AS userinfo_endpoint, \
                COALESCE(i.protocol_family, cat.protocol_family) AS protocol_family, \
                COALESCE(cat.supports_userinfo, 0) AS supports_userinfo, \
                c.provider_app_id \
         FROM iam_oauth_integration i \
         JOIN iam_oauth_client c ON c.integration_id = i.id AND c.enabled = 1 AND c.status = 'active' \
         LEFT JOIN iam_oauth_provider_catalog cat \
           ON cat.provider_code = i.provider_code AND cat.status = 'active' \
         WHERE i.tenant_id = $1 AND i.provider_code = $2 AND i.enabled = 1 AND i.status = 'active' \
           AND ($3::text IS NULL OR i.app_id = $3 OR i.app_id = '0') \
           AND ($4::text IS NULL OR EXISTS (\
             SELECT 1 FROM iam_oauth_surface s \
             WHERE s.tenant_id = i.tenant_id AND s.integration_id = i.id \
               AND s.oauth_client_id = c.id AND s.surface_code = $4 \
               AND s.surface_kind = 'mini_program' AND s.enabled = 1 AND s.status = 'active'\
           )) \
         ORDER BY CASE WHEN i.app_id = $3 THEN 0 ELSE 1 END, c.id \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&normalized)
    .bind(runtime_app_id)
    .bind(surface_code)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth integration exchange context failed: {error}"))?;

    let Some(row) = row else {
        return Ok(None);
    };

    finish_exchange_context(pg, tenant_id, &normalized, row).await
}

/// Loads the provider connection the **application's bound channel account**
/// names, falling back to the IAM-owned integration.
///
/// `deploy_application_resource_link` is the authority for "which official
/// account does this application environment represent"
/// (`TECH-application-resource-bindings.md`). The app center writes that binding
/// together with the IAM resource-account id in `metadata.accountId`, but until
/// this resolver existed the runtime never read it: payment OAuth and H5 login
/// resolved the tenant's first active WeChat integration, so a tenant with more
/// than one official account could issue the payer an `openid` belonging to a
/// different AppID than the bound account. WeChat Pay JSAPI then rejects the
/// prepay request because the payer openid and the merchant AppID disagree.
///
/// Selection rules:
///
/// * only an `official_account` binding of the runtime application's deploy
///   anchor is considered (`runtime_app_id` is the deploy application id the
///   access-token `app_id`/`aud` carries);
/// * the binding of the session environment wins, then `production`, then the
///   remaining lifecycle environments;
/// * the bound resource account's own OAuth client is used, so two official
///   accounts sharing one integration can never be mixed up;
/// * when the Deploy schema is absent (a deployment that keeps IAM and Deploy in
///   separate databases), or the app has no binding, the caller's IAM-owned
///   integration resolution remains in force. A binding that exists but cannot
///   be used fails closed instead: silently exchanging the code against another
///   account would bind the payer to the wrong application.
pub async fn load_oauth_integration_exchange_context_for_runtime_app(
    pg: &PgPool,
    tenant_id: &str,
    provider_code: &str,
    runtime_app_id: Option<&str>,
    environment: Option<&str>,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    let normalized = normalize_oauth_provider_code(provider_code)
        .ok_or_else(|| "OAuth provider is invalid".to_string())?;
    if normalized == "wechat" {
        if let Some(runtime_app_id) = runtime_app_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            if let Some(context) = load_deploy_bound_official_account_context(
                pg,
                tenant_id,
                runtime_app_id,
                environment,
            )
            .await?
            {
                return Ok(Some(context));
            }
        }
    }
    load_oauth_integration_exchange_context_for_app(
        pg,
        tenant_id,
        &normalized,
        runtime_app_id,
        None,
    )
    .await
}

/// Resolves the WeChat connection of the official account bound to one deploy
/// application environment.
///
/// Returns `Ok(None)` when the application has no binding (or the Deploy schema
/// is not reachable from this database), which is the documented fallback. A
/// binding that names a resource account without usable credentials is an error:
/// the caller must not exchange the payer's code against a different account.
async fn load_deploy_bound_official_account_context(
    pg: &PgPool,
    tenant_id: &str,
    runtime_app_id: &str,
    environment: Option<&str>,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    // Deploy application ids are numeric anchors; any other runtime app id
    // cannot own a resource link, so there is nothing to look up.
    let Ok(deploy_app_id) = runtime_app_id.parse::<i64>() else {
        return Ok(None);
    };
    if deploy_app_id <= 0 {
        return Ok(None);
    }
    // The Deploy table stores the tenant as BIGINT while IAM keeps TEXT; a
    // non-numeric tenant (the platform sentinel `0` is numeric, but a
    // deployment may use a slug) simply has no resource links.
    let Ok(tenant_anchor) = tenant_id.trim().parse::<i64>() else {
        return Ok(None);
    };
    // A platform-owned application (`tenant_id = 0`) serves every tenant's
    // session; the app id is globally unique, so the ownership row only adds
    // defence in depth for tenant-owned applications.
    let preferred_environment = canonical_deploy_environment(environment).unwrap_or("");

    let row = match sqlx::query(
        "SELECT env_key, resource_ref, metadata::text AS metadata \
         FROM deploy_application_resource_link \
         WHERE app_id = $1 AND (tenant_id = $2 OR tenant_id = 0) \
           AND resource_kind = 'official_account' \
           AND binding_status = 'ACTIVE' AND deleted_at IS NULL \
         ORDER BY CASE env_key \
                      WHEN $3 THEN 0 \
                      WHEN 'production' THEN 1 \
                      WHEN 'staging' THEN 2 \
                      WHEN 'demo' THEN 3 \
                      WHEN 'test' THEN 4 \
                      WHEN 'development' THEN 5 \
                      ELSE 6 \
                  END, \
                  updated_at DESC, id \
         LIMIT 1",
    )
    .bind(deploy_app_id)
    .bind(tenant_anchor)
    .bind(preferred_environment)
    .fetch_optional(pg)
    .await
    {
        Ok(row) => row,
        Err(error) => {
            // A deployment that keeps Deploy in another database has no such
            // table; that is "no binding", not a failed OAuth lookup.
            tracing::debug!(
                error = %error,
                deploy_app_id,
                "deploy resource link lookup unavailable; using the IAM-owned WeChat integration"
            );
            return Ok(None);
        }
    };
    let Some(row) = row else {
        return Ok(None);
    };

    let env_key: String = row.get(0);
    let resource_ref: String = row.get(1);
    let metadata = row.try_get::<String, _>(2).unwrap_or_default();
    let account_id = bound_account_id(&metadata);
    tracing::debug!(
        deploy_app_id,
        env_key,
        provider_account_id = %resource_ref,
        "resolving the WeChat official account bound to the application"
    );

    let account = sqlx::query(
        // The stored catalog id is globally unique, so it also finds an account
        // owned by the platform tenant when the payer's session belongs to a
        // customer tenant. The AppID still has to match the binding snapshot:
        // an account whose provider identity changed after the operator
        // approved it is a stale binding and must not be used silently.
        "SELECT ra.tenant_id, ra.integration_id, ra.oauth_client_id, ra.provider_account_id \
         FROM iam_oauth_resource_account ra \
         JOIN iam_oauth_integration i \
           ON i.tenant_id = ra.tenant_id AND i.id = ra.integration_id \
          AND i.provider_code = 'wechat' \
          AND i.enabled = 1 AND i.status = 'active' \
         WHERE ra.provider_code = 'wechat' \
           AND ra.resource_account_kind = 'official_account' \
           AND ra.enabled = 1 AND ra.status = 'active' \
           AND ra.provider_account_id = $2 \
           AND (ra.tenant_id = $1 OR ra.id = $3) \
         ORDER BY CASE WHEN ra.id = $3 THEN 0 WHEN ra.tenant_id = $1 THEN 1 ELSE 2 END, \
                  ra.updated_at DESC, ra.id \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&resource_ref)
    .bind(account_id.as_deref().unwrap_or(""))
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load bound official account failed: {error}"))?;
    let Some(account) = account else {
        return Err(format!(
            "the application's bound official account {} has no active WeChat resource account",
            resource_ref
        ));
    };
    // The integration/client live in the catalog account's tenant, which may be
    // the platform tenant while the payer's session belongs to a customer.
    let account_tenant_id: String = account.get(0);
    let integration_id: String = account.get(1);
    let stored_client_id: Option<String> = account.get(2);
    let provider_account_id: String = account.get(3);

    let client = sqlx::query(
        "SELECT id FROM iam_oauth_client \
         WHERE tenant_id = $1 AND integration_id = $2 AND provider_code = 'wechat' \
           AND provider_client_id = $3 AND enabled = 1 AND status = 'active' \
         ORDER BY CASE WHEN id = $4 THEN 0 ELSE 1 END, id \
         LIMIT 1",
    )
    .bind(&account_tenant_id)
    .bind(&integration_id)
    .bind(&provider_account_id)
    .bind(stored_client_id.as_deref().unwrap_or(""))
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load bound official account client failed: {error}"))?;
    let Some(client) = client else {
        return Err(format!(
            "the application's bound official account {provider_account_id} has no active OAuth client"
        ));
    };
    let oauth_client_id: String = client.get(0);

    load_oauth_integration_exchange_context_for_client_any_state(
        pg,
        &account_tenant_id,
        &integration_id,
        &oauth_client_id,
        "wechat",
        &provider_account_id,
    )
    .await
}

/// The catalog resource-account id stored next to a binding.
///
/// New console writes use `accountId`; backfilled rows use `sourceAccountId`.
fn bound_account_id(metadata: &str) -> Option<String> {
    let value = serde_json::from_str::<Value>(metadata).ok()?;
    ["accountId", "sourceAccountId"]
        .into_iter()
        .find_map(|key| value.get(key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Maps an IAM runtime environment onto the Deploy lifecycle key.
fn canonical_deploy_environment(environment: Option<&str>) -> Option<&'static str> {
    match environment?.trim().to_ascii_lowercase().as_str() {
        "prod" | "production" => Some("production"),
        "staging" | "stage" => Some("staging"),
        "demo" => Some("demo"),
        "test" | "testing" => Some("test"),
        "dev" | "development" | "local" => Some("development"),
        _ => None,
    }
}

/// Loads the exchange context for one integration regardless of the enabled
/// switch and lifecycle status.
///
/// Used by the follow-QR generator: creating a parameterized QR only needs
/// valid provider credentials, so a deliberately disabled or non-active
/// account (whose integration is disabled in sync) must still be able to
/// produce its QR. Only the active `client_secret` row (a rotated or revoked
/// secret must never be used) and the provider catalog entry are filtered.
pub async fn load_oauth_integration_exchange_context_for_integration_any_state(
    pg: &PgPool,
    tenant_id: &str,
    integration_id: &str,
    provider_code: &str,
    provider_client_id: &str,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    let normalized = normalize_oauth_provider_code(provider_code)
        .ok_or_else(|| "OAuth provider is invalid".to_string())?;
    let row = sqlx::query(
        "SELECT i.id, c.id, c.provider_client_id, c.provider_tenant_id, c.client_auth_method, \
                COALESCE(c.token_endpoint_override, cat.token_endpoint) AS token_endpoint, \
                COALESCE(c.userinfo_endpoint_override, cat.userinfo_endpoint) AS userinfo_endpoint, \
                COALESCE(i.protocol_family, cat.protocol_family) AS protocol_family, \
                COALESCE(cat.supports_userinfo, 0) AS supports_userinfo, \
                c.provider_app_id \
         FROM iam_oauth_integration i \
         JOIN iam_oauth_client c ON c.integration_id = i.id AND c.provider_client_id = $3 \
         LEFT JOIN iam_oauth_provider_catalog cat \
           ON cat.provider_code = i.provider_code AND cat.status = 'active' \
         WHERE i.tenant_id = $1 AND i.id = $2 AND i.provider_code = $4 \
         ORDER BY CASE WHEN c.enabled = 1 THEN 0 ELSE 1 END, c.id \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(integration_id)
    .bind(provider_client_id)
    .bind(&normalized)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth integration exchange context failed: {error}"))?;

    let Some(row) = row else {
        return Ok(None);
    };

    finish_exchange_context_if_secret_configured(pg, tenant_id, &normalized, row).await
}

/// Loads provider credentials for the exact OAuth client bound to a resource
/// account. Resource-account operations must not select an arbitrary client
/// when one integration owns multiple provider applications.
pub async fn load_oauth_integration_exchange_context_for_client_any_state(
    pg: &PgPool,
    tenant_id: &str,
    integration_id: &str,
    oauth_client_id: &str,
    provider_code: &str,
    provider_client_id: &str,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    let normalized = normalize_oauth_provider_code(provider_code)
        .ok_or_else(|| "OAuth provider is invalid".to_string())?;
    let row = sqlx::query(
        "SELECT i.id, c.id, c.provider_client_id, c.provider_tenant_id, c.client_auth_method, \
                COALESCE(c.token_endpoint_override, cat.token_endpoint) AS token_endpoint, \
                COALESCE(c.userinfo_endpoint_override, cat.userinfo_endpoint) AS userinfo_endpoint, \
                COALESCE(i.protocol_family, cat.protocol_family) AS protocol_family, \
                COALESCE(cat.supports_userinfo, 0) AS supports_userinfo, \
                c.provider_app_id \
         FROM iam_oauth_integration i \
         JOIN iam_oauth_client c \
           ON c.tenant_id = i.tenant_id AND c.integration_id = i.id \
          AND c.id = $3 AND c.provider_client_id = $4 AND c.provider_code = i.provider_code \
         LEFT JOIN iam_oauth_provider_catalog cat \
           ON cat.provider_code = i.provider_code AND cat.status = 'active' \
         WHERE i.tenant_id = $1 AND i.id = $2 AND i.provider_code = $5",
    )
    .bind(tenant_id)
    .bind(integration_id)
    .bind(oauth_client_id)
    .bind(provider_client_id)
    .bind(&normalized)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth client exchange context failed: {error}"))?;

    let Some(row) = row else {
        return Err("OAuth resource account client binding is invalid".to_string());
    };

    finish_exchange_context_if_secret_configured(pg, tenant_id, &normalized, row).await
}

/// Loads the exchange context for one specific integration row.
///
/// Used by WeChat official-account scan login where the account (and therefore
/// its appId/appSecret) is chosen explicitly instead of the first active
/// integration for the provider.
pub async fn load_oauth_integration_exchange_context_for_integration(
    pg: &PgPool,
    tenant_id: &str,
    integration_id: &str,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    load_oauth_integration_exchange_context_for_integration_with_state(
        pg,
        tenant_id,
        integration_id,
        true,
    )
    .await
}

/// Loads provider credentials for one explicitly selected resource account.
///
/// Scan-login modes let an operator pin a specific official account or mini
/// program. Authorization and code exchange must then use that account's exact
/// OAuth client, not whichever integration happens to be bound to the runtime
/// application.
pub async fn load_oauth_resource_account_exchange_context(
    pg: &PgPool,
    tenant_id: &str,
    resource_account_id: &str,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    let row = sqlx::query(
        "SELECT ra.integration_id, ra.oauth_client_id, ra.provider_code, ra.provider_account_id \
         FROM iam_oauth_resource_account ra \
         WHERE ra.tenant_id = $1 AND ra.id = $2 \
           AND ra.enabled = 1 AND ra.status = 'active' \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(resource_account_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth resource account exchange context failed: {error}"))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let integration_id: String = row.get(0);
    let oauth_client_id: Option<String> = row.get(1);
    let provider_code: String = row.get(2);
    let provider_account_id: Option<String> = row.get(3);
    if let (Some(oauth_client_id), Some(provider_account_id)) = (
        oauth_client_id
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
        provider_account_id
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
    ) {
        return load_oauth_integration_exchange_context_for_client_any_state(
            pg,
            tenant_id,
            &integration_id,
            &oauth_client_id,
            &provider_code,
            &provider_account_id,
        )
        .await;
    }
    load_oauth_integration_exchange_context_for_integration(pg, tenant_id, &integration_id).await
}

async fn load_oauth_integration_exchange_context_for_integration_with_state(
    pg: &PgPool,
    tenant_id: &str,
    integration_id: &str,
    require_enabled: bool,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    // `enabled` is an operator switch (login entry on/off); the follow-QR
    // path loads credentials even for deliberately disabled accounts.
    let enabled_clause = if require_enabled {
        " AND c.enabled = 1 AND i.enabled = 1 "
    } else {
        " "
    };
    let sql = format!(
        "SELECT i.id, c.id, c.provider_client_id, c.provider_tenant_id, c.client_auth_method, \
                COALESCE(c.token_endpoint_override, cat.token_endpoint) AS token_endpoint, \
                COALESCE(c.userinfo_endpoint_override, cat.userinfo_endpoint) AS userinfo_endpoint, \
                COALESCE(i.protocol_family, cat.protocol_family) AS protocol_family, \
                COALESCE(cat.supports_userinfo, 0) AS supports_userinfo, \
                c.provider_app_id \
         FROM iam_oauth_integration i \
         JOIN iam_oauth_client c ON c.integration_id = i.id AND c.status = 'active' \
         LEFT JOIN iam_oauth_provider_catalog cat \
           ON cat.provider_code = i.provider_code AND cat.status = 'active' \
         WHERE i.tenant_id = $1 AND i.id = $2 AND i.status = 'active'{enabled_clause}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(integration_id)
        .fetch_optional(pg)
        .await
        .map_err(|error| format!("load oauth integration exchange context failed: {error}"))?;

    let Some(row) = row else {
        return Ok(None);
    };

    finish_exchange_context(pg, tenant_id, integration_id, row).await
}

async fn finish_exchange_context(
    pg: &PgPool,
    tenant_id: &str,
    normalized: &str,
    row: sqlx::postgres::PgRow,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    finish_exchange_context_with_secret_policy(pg, tenant_id, normalized, row, false).await
}

async fn finish_exchange_context_if_secret_configured(
    pg: &PgPool,
    tenant_id: &str,
    normalized: &str,
    row: sqlx::postgres::PgRow,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    finish_exchange_context_with_secret_policy(pg, tenant_id, normalized, row, true).await
}

async fn finish_exchange_context_with_secret_policy(
    pg: &PgPool,
    tenant_id: &str,
    normalized: &str,
    row: sqlx::postgres::PgRow,
    missing_secret_is_unconfigured: bool,
) -> Result<Option<OAuthIntegrationExchangeContext>, String> {
    let integration_id: String = row.get(0);
    let oauth_client_row_id: String = row.get(1);
    let provider_client_id: String = row.get(2);
    let provider_app_id: Option<String> = row.try_get(9).unwrap_or(None);
    let provider_union_scope_id: Option<String> = row.get(3);
    let client_auth_method: String = row.get(4);
    let token_endpoint: Option<String> = row.get(5);
    let userinfo_endpoint: Option<String> = row.get(6);
    let protocol_family: String = row.get(7);
    let supports_userinfo: i32 = row.get(8);

    let token_endpoint = token_endpoint
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| builtin_token_endpoint(&normalized).map(str::to_string))
        .ok_or_else(|| format!("OAuth provider {normalized} is missing token endpoint"))?;

    let userinfo_endpoint = userinfo_endpoint
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| builtin_userinfo_endpoint(&normalized).map(str::to_string));

    let client_secret = resolve_oauth_client_secret_if_configured(
        pg,
        tenant_id,
        &oauth_client_row_id,
        &normalized,
        &provider_client_id,
    )
    .await?;
    let Some(client_secret) = client_secret else {
        if missing_secret_is_unconfigured {
            return Ok(None);
        }
        return Err(format!(
            "OAuth provider {normalized} is missing client secret configuration"
        ));
    };

    Ok(Some(OAuthIntegrationExchangeContext {
        tenant_id: tenant_id.to_string(),
        integration_id,
        oauth_client_row_id,
        provider_code: normalized.to_string(),
        provider_client_id,
        provider_app_id,
        provider_tenant_id: provider_union_scope_id.clone(),
        provider_union_scope_id,
        client_auth_method,
        client_secret: client_secret.value,
        client_secret_revision: client_secret.revision,
        token_endpoint,
        userinfo_endpoint,
        protocol_family,
        supports_userinfo: supports_userinfo != 0,
    }))
}

pub async fn exchange_oauth_authorization_code(
    ctx: &OAuthIntegrationExchangeContext,
    code: &str,
    redirect_uri: &str,
    pkce_verifier: Option<&str>,
    requested_scope: Option<&str>,
) -> Result<LocalOAuthProviderProfile, String> {
    let code = code.trim();
    if code.is_empty() {
        return Err("OAuth authorization code is required".to_string());
    }
    let redirect_uri = redirect_uri.trim();
    if redirect_uri.is_empty() {
        return Err("OAuth redirectUri is required".to_string());
    }

    let token = request_oauth_token(ctx, code, redirect_uri, pkce_verifier).await?;
    let claims = resolve_identity_claims(ctx, &token, requested_scope).await?;
    map_claims_to_profile(
        &ctx.provider_code,
        ctx.provider_union_scope_id.as_deref(),
        claims,
    )
}

pub async fn exchange_wechat_mini_program_code(
    pg: &PgPool,
    tenant_id: &str,
    runtime_app_id: &str,
    surface_code: Option<&str>,
    code: &str,
) -> Result<(LocalOAuthProviderProfile, String), String> {
    let code = code.trim();
    if code.is_empty() {
        return Err("WeChat mini program jsCode is required".to_string());
    }
    let Some(ctx) = load_oauth_integration_exchange_context_for_app(
        pg,
        tenant_id,
        "wechat_mini_program",
        Some(runtime_app_id),
        surface_code,
    )
    .await?
    else {
        return Err("WeChat mini program integration is not configured".to_string());
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|error| format!("create WeChat mini program client failed: {error}"))?;
    let response = client
        .get(&ctx.token_endpoint)
        .query(&[
            ("appid", ctx.provider_client_id.as_str()),
            ("secret", ctx.client_secret.as_str()),
            ("js_code", code),
            ("grant_type", "authorization_code"),
        ])
        .header(ACCEPT, "application/json")
        .send()
        .await
        .map_err(|error| format!("WeChat mini program code exchange failed: {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("read WeChat mini program response failed: {error}"))?;
    if !status.is_success() {
        return Err(format!(
            "WeChat mini program code exchange failed with status {}",
            status.as_u16()
        ));
    }
    let profile =
        parse_wechat_mini_program_response(&body, ctx.provider_union_scope_id.as_deref())?;
    Ok((profile, ctx.integration_id))
}

pub async fn probe_wechat_mini_program_configuration(
    pg: &PgPool,
    tenant_id: &str,
    runtime_app_id: &str,
    surface_code: Option<&str>,
) -> Result<(), String> {
    match exchange_wechat_mini_program_code(
        pg,
        tenant_id,
        runtime_app_id,
        surface_code,
        "sdkwork-iam-diagnostic-invalid-code",
    )
    .await
    {
        Err(error) if error.contains("(40029)") => Ok(()),
        Err(error) => Err(error),
        Ok(_) => Err("WeChat mini program diagnostic received an unexpected identity".to_string()),
    }
}

fn parse_wechat_mini_program_response(
    body: &str,
    union_scope_id: Option<&str>,
) -> Result<LocalOAuthProviderProfile, String> {
    let value: Value = serde_json::from_str(body)
        .map_err(|error| format!("parse WeChat mini program response failed: {error}"))?;
    if let Some(error_code) = value.get("errcode").and_then(Value::as_i64) {
        if error_code != 0 {
            let message = value
                .get("errmsg")
                .and_then(Value::as_str)
                .unwrap_or("unknown WeChat error");
            return Err(format!(
                "WeChat mini program exchange failed ({error_code}): {message}"
            ));
        }
    }
    let open_id = value
        .get("openid")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "WeChat mini program response is missing openid".to_string())?
        .to_string();
    let union_id = value
        .get("unionid")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Ok(LocalOAuthProviderProfile {
        provider: "wechat_mini_program".to_string(),
        subject: open_id.clone(),
        open_id: Some(open_id),
        union_id,
        union_scope_id: union_scope_id.map(str::to_string),
        email: None,
        phone: None,
        phone_verified: false,
        name: None,
        avatar: None,
    })
}

/// Exchanges a WeChat mini program `getPhoneNumber` code for the subscriber's
/// phone number.
///
/// The code is minted by the mini program client from the user's confirmed
/// "get phone number" action and is single-use. WeChat returns the number only
/// after it verified the SIM, so the result is authoritative and may feed the
/// phone-association decision.
pub async fn exchange_wechat_mini_program_phone_number(
    pg: &PgPool,
    tenant_id: &str,
    runtime_app_id: &str,
    surface_code: Option<&str>,
    phone_code: &str,
) -> Result<String, String> {
    let phone_code = phone_code.trim();
    if phone_code.is_empty() {
        return Err("WeChat mini program phoneCode is required".to_string());
    }
    let Some(ctx) = load_oauth_integration_exchange_context_for_app(
        pg,
        tenant_id,
        "wechat_mini_program",
        Some(runtime_app_id),
        surface_code,
    )
    .await?
    else {
        return Err("WeChat mini program integration is not configured".to_string());
    };
    let access_token = crate::wechat_mp::fetch_wechat_mp_access_token(
        pg,
        &ctx.provider_client_id,
        &ctx.client_secret,
    )
    .await?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|error| format!("create WeChat mini program client failed: {error}"))?;
    let response = client
        .post(format!(
            "{}/wxa/business/getuserphonenumber",
            crate::wechat_mp::wechat_mp_api_base()
        ))
        .query(&[("access_token", access_token.as_str())])
        .json(&serde_json::json!({ "code": phone_code }))
        .header(ACCEPT, "application/json")
        .send()
        .await
        .map_err(|error| format!("WeChat mini program phone exchange failed: {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("read WeChat mini program phone response failed: {error}"))?;
    if !status.is_success() {
        return Err(format!(
            "WeChat mini program phone exchange failed with status {}",
            status.as_u16()
        ));
    }
    parse_wechat_mini_program_phone_response(&body)
}

fn parse_wechat_mini_program_phone_response(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body)
        .map_err(|error| format!("parse WeChat mini program phone response failed: {error}"))?;
    if let Some(error_code) = value.get("errcode").and_then(Value::as_i64) {
        if error_code != 0 {
            let message = value
                .get("errmsg")
                .and_then(Value::as_str)
                .unwrap_or("unknown WeChat error");
            return Err(format!(
                "WeChat mini program phone exchange failed ({error_code}): {message}"
            ));
        }
    }
    let phone_info = value
        .get("phone_info")
        .or_else(|| value.get("phoneInfo"))
        .ok_or_else(|| "WeChat mini program phone response is missing phone_info".to_string())?;
    let phone = phone_info
        .get("purePhoneNumber")
        .or_else(|| phone_info.get("pure_phone_number"))
        .or_else(|| phone_info.get("phoneNumber"))
        .or_else(|| phone_info.get("phone_number"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "WeChat mini program phone response is missing the phone number".to_string()
        })?;
    Ok(phone.to_string())
}

async fn resolve_oauth_client_secret_if_configured(
    pg: &PgPool,
    tenant_id: &str,
    oauth_client_row_id: &str,
    provider_code: &str,
    provider_client_id: &str,
) -> Result<Option<ResolvedOAuthClientSecret>, String> {
    if let Some(secret) = read_env_oauth_client_secret(provider_code) {
        return Ok(Some(resolved_environment_secret(secret)));
    }

    let row = sqlx::query(
        "SELECT id, secret_ref, secret_hash, version FROM iam_oauth_secret \
         WHERE tenant_id = $1 AND oauth_client_id = $2 AND secret_kind = $3 AND status = 'active' \
         ORDER BY active_from DESC, updated_at DESC, id DESC \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(oauth_client_row_id)
    .bind(SECRET_KIND_CLIENT_SECRET)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth client secret failed: {error}"))?;

    if let Some(row) = row {
        let secret_id: String = row.get(0);
        let secret_ref: String = row.get(1);
        let secret_hash: String = row.get(2);
        let version: i32 = row.get(3);
        let decoded = decode_signing_secret_ref(&secret_ref)?;
        let secret = String::from_utf8(decoded)
            .map_err(|error| format!("oauth client secret is not valid utf-8: {error}"))?;
        if !crate::is_blank(Some(secret.as_str())) {
            return Ok(Some(ResolvedOAuthClientSecret {
                value: secret,
                revision: database_secret_revision(&secret_id, &secret_hash, version),
            }));
        }
    }

    if crate::allows_oauth_client_secret_env_override() {
        if let Some(secret) = std::env::var("SDKWORK_IAM_OAUTH_CLIENT_SECRET")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            return Ok(Some(resolved_environment_secret(secret)));
        }
    }

    let _ = provider_client_id;
    Ok(None)
}

fn resolved_environment_secret(secret: String) -> ResolvedOAuthClientSecret {
    let fingerprint = sdkwork_iam_bootstrap::hash_secret_ref(&secret);
    ResolvedOAuthClientSecret {
        value: secret,
        revision: format!("env:{fingerprint}"),
    }
}

fn database_secret_revision(secret_id: &str, secret_hash: &str, version: i32) -> String {
    format!("db:{secret_id}:{version}:{secret_hash}")
}

/// Verifies, under the caller's short database transaction, that the OAuth
/// client and active secret still match an exchange context captured before an
/// external provider call. Locking the integration and selected client rows
/// gives credential writers a deterministic serialization point without
/// holding a database lock while calling the provider.
pub async fn oauth_integration_exchange_credentials_match(
    connection: &mut PgConnection,
    tenant_id: &str,
    integration_id: &str,
    provider_code: &str,
    provider_client_id: &str,
    expected_oauth_client_row_id: &str,
    expected_client_secret_revision: &str,
) -> Result<bool, String> {
    let normalized = normalize_oauth_provider_code(provider_code)
        .ok_or_else(|| "OAuth provider is invalid".to_string())?;

    let integration_exists = sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_oauth_integration \
         WHERE tenant_id = $1 AND id = $2 AND provider_code = $3 \
         FOR SHARE",
    )
    .bind(tenant_id)
    .bind(integration_id)
    .bind(&normalized)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| format!("lock oauth integration credentials failed: {error}"))?
    .is_some();
    if !integration_exists {
        return Ok(false);
    }

    let client_matches = sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_oauth_client \
         WHERE tenant_id = $1 AND integration_id = $2 AND provider_client_id = $3 \
           AND id = $4 AND provider_code = $5 \
         FOR SHARE",
    )
    .bind(tenant_id)
    .bind(integration_id)
    .bind(provider_client_id)
    .bind(expected_oauth_client_row_id)
    .bind(&normalized)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| format!("lock oauth client credentials failed: {error}"))?;
    if client_matches.is_none() {
        return Ok(false);
    }

    if let Some(secret) = read_env_oauth_client_secret(&normalized) {
        return Ok(resolved_environment_secret(secret).revision == expected_client_secret_revision);
    }

    let secret = sqlx::query(
        "SELECT id, secret_hash, version FROM iam_oauth_secret \
         WHERE tenant_id = $1 AND oauth_client_id = $2 AND secret_kind = $3 AND status = 'active' \
         ORDER BY active_from DESC, updated_at DESC, id DESC \
         LIMIT 1 FOR SHARE",
    )
    .bind(tenant_id)
    .bind(expected_oauth_client_row_id)
    .bind(SECRET_KIND_CLIENT_SECRET)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| format!("lock oauth client secret failed: {error}"))?;
    if let Some(row) = secret {
        let secret_id: String = row.get(0);
        let secret_hash: String = row.get(1);
        let version: i32 = row.get(2);
        return Ok(database_secret_revision(&secret_id, &secret_hash, version)
            == expected_client_secret_revision);
    }

    if crate::allows_oauth_client_secret_env_override() {
        if let Some(secret) = std::env::var("SDKWORK_IAM_OAUTH_CLIENT_SECRET")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            return Ok(
                resolved_environment_secret(secret).revision == expected_client_secret_revision
            );
        }
    }

    Ok(false)
}

/// Splits the Apple signing-key reference stored on the provider connection.
fn parse_apple_key_reference(value: Option<&str>) -> Result<(&str, &str), String> {
    let reference = value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "Apple connection requires providerAppId to carry `teamId:keyId`".to_string()
        })?;
    let (team_id, key_id) = reference
        .split_once(':')
        .ok_or_else(|| "Apple providerAppId must be `teamId:keyId`".to_string())?;
    let team_id = team_id.trim();
    let key_id = key_id.trim();
    if team_id.is_empty() || key_id.is_empty() {
        return Err("Apple providerAppId must be `teamId:keyId`".to_string());
    }
    Ok((team_id, key_id))
}

/// Alipay request timestamp (`yyyy-MM-dd HH:mm:ss` in GMT+8).
fn alipay_request_timestamp() -> String {
    use chrono::{FixedOffset, Utc};
    let now = Utc::now();
    match FixedOffset::east_opt(8 * 3600) {
        Some(offset) => now
            .with_timezone(&offset)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
        None => now.format("%Y-%m-%d %H:%M:%S").to_string(),
    }
}

async fn request_oauth_token(
    ctx: &OAuthIntegrationExchangeContext,
    code: &str,
    redirect_uri: &str,
    pkce_verifier: Option<&str>,
) -> Result<OAuthTokenResponse, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|error| format!("create oauth http client failed: {error}"))?;

    let mut request = client.post(&ctx.token_endpoint);
    let auth_method = ctx.client_auth_method.trim().to_ascii_lowercase();

    // Apple's client secret is a short-lived ES256 JWT signed with the `.p8`
    // key the connection stores as its secret; `providerAppId` carries the
    // `teamId:keyId` reference. A pre-signed JWT is passed through unchanged.
    let effective_client_secret =
        if ctx.provider_code == "apple" && is_apple_private_key(&ctx.client_secret) {
            let (team_id, key_id) = parse_apple_key_reference(
                ctx.provider_app_id
                    .as_deref()
                    .or(ctx.provider_tenant_id.as_deref()),
            )?;
            generate_apple_client_secret(
                &AppleClientSecretConfig {
                    client_id: &ctx.provider_client_id,
                    team_id,
                    key_id,
                    private_key_pem: &ctx.client_secret,
                },
                chrono::Utc::now().timestamp().max(0) as u64,
            )?
        } else {
            ctx.client_secret.clone()
        };

    // Alipay's OAuth methods are RSA2-signed gateway calls, not a plain token
    // endpoint; the connection's secret is the application private key.
    if ctx.provider_code == "alipay" {
        let mut params = BTreeMap::new();
        params.insert("grant_type".to_string(), "authorization_code".to_string());
        params.insert("code".to_string(), code.to_string());
        let signed = build_signed_request(
            "alipay.system.oauth.token",
            &ctx.provider_client_id,
            params,
            &ctx.client_secret,
            &alipay_request_timestamp(),
        )?;
        let response = client
            .post(&ctx.token_endpoint)
            .header(ACCEPT, "application/json")
            .form(&signed)
            .send()
            .await
            .map_err(|error| format!("Alipay OAuth token exchange request failed: {error}"))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| format!("read Alipay OAuth token response failed: {error}"))?;
        if !status.is_success() {
            return Err(format!(
                "Alipay OAuth token exchange failed with status {}: {}",
                status.as_u16(),
                summarize_oauth_error_body(&body)
            ));
        }
        let token = parse_oauth_token_response(&body)?;
        return Ok(OAuthTokenResponse {
            access_token: token.access_token,
            open_id: None,
            uid: Some(token.user_id),
            union_id: None,
            granted_scope: None,
            id_token: None,
            token_type: Some("bearer".to_string()),
        });
    }

    if matches!(ctx.provider_code.as_str(), "wechat" | "wechat_open") {
        let response = client
            .get(&ctx.token_endpoint)
            .query(&[
                ("appid", ctx.provider_client_id.as_str()),
                ("secret", ctx.client_secret.as_str()),
                ("code", code),
                ("grant_type", "authorization_code"),
            ])
            .header(ACCEPT, "application/json")
            .send()
            .await
            .map_err(|error| format!("WeChat OAuth token exchange request failed: {error}"))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| format!("read WeChat OAuth token response failed: {error}"))?;
        if !status.is_success() {
            return Err(format!(
                "WeChat OAuth token exchange failed with status {}",
                status.as_u16()
            ));
        }
        return parse_token_response(&body, &ctx.provider_code);
    }

    // Douyin's OAuth 2.0 token endpoint takes a JSON body (`client_key` /
    // `client_secret`); the shared form encoding is rejected with a parameter
    // error, so this provider gets its own request shape.
    if ctx.provider_code == "douyin" {
        let body = serde_json::json!({
            "client_key": ctx.provider_client_id.clone(),
            "client_secret": effective_client_secret.clone(),
            "code": code,
            "grant_type": "authorization_code",
        });
        let response = client
            .post(&ctx.token_endpoint)
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|error| format!("Douyin OAuth token exchange request failed: {error}"))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| format!("read Douyin OAuth token response failed: {error}"))?;
        if !status.is_success() {
            return Err(format!(
                "Douyin OAuth token exchange failed with status {}: {}",
                status.as_u16(),
                summarize_oauth_error_body(&body)
            ));
        }
        return parse_token_response(&body, &ctx.provider_code);
    }

    if auth_method == "client_secret_basic" {
        let credentials = BASE64_STANDARD.encode(format!(
            "{}:{}",
            ctx.provider_client_id, effective_client_secret
        ));
        request = request.header(AUTHORIZATION, format!("Basic {credentials}"));
    }

    let client_id_parameter = match ctx.provider_code.as_str() {
        "douyin" | "tiktok" => "client_key",
        _ => "client_id",
    };
    let mut form = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("code".to_string(), code.to_string()),
        ("redirect_uri".to_string(), redirect_uri.to_string()),
        (
            client_id_parameter.to_string(),
            ctx.provider_client_id.clone(),
        ),
    ];
    if auth_method != "client_secret_basic" && auth_method != "none" {
        form.push(("client_secret".to_string(), effective_client_secret.clone()));
    }
    if let Some(verifier) = pkce_verifier
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        form.push(("code_verifier".to_string(), verifier.to_string()));
    }

    let response = request
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(ACCEPT, "application/json")
        .form(&form)
        .send()
        .await
        .map_err(|error| format!("oauth token exchange request failed: {error}"))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("read oauth token response failed: {error}"))?;

    if !status.is_success() {
        return Err(format!(
            "oauth token exchange failed with status {}: {}",
            status.as_u16(),
            summarize_oauth_error_body(&body)
        ));
    }

    parse_token_response(&body, &ctx.provider_code)
}

async fn resolve_identity_claims(
    ctx: &OAuthIntegrationExchangeContext,
    token: &OAuthTokenResponse,
    requested_scope: Option<&str>,
) -> Result<Value, String> {
    if ctx.provider_code == "qq" {
        return fetch_qq_userinfo_claims(ctx, token).await;
    }
    if ctx.provider_code == "alipay" {
        return fetch_alipay_userinfo_claims(ctx, token).await;
    }
    if should_fetch_userinfo(
        &ctx.provider_code,
        requested_scope,
        token.granted_scope.as_deref(),
    ) {
        if ctx.supports_userinfo {
            if let Some(endpoint) = ctx.userinfo_endpoint.as_deref() {
                let mut claims = fetch_userinfo_claims(
                    endpoint,
                    &token.access_token,
                    &ctx.provider_code,
                    token.open_id.as_deref(),
                    token.uid.as_deref(),
                )
                .await?;
                if let Some(object) = claims.as_object_mut() {
                    if let Some(open_id) = token.open_id.as_deref() {
                        object
                            .entry("openid".to_string())
                            .or_insert_with(|| Value::String(open_id.to_string()));
                    }
                    if let Some(union_id) = token.union_id.as_deref() {
                        object
                            .entry("unionid".to_string())
                            .or_insert_with(|| Value::String(union_id.to_string()));
                    }
                }
                return Ok(claims);
            }
        }

        // Providers that return an OIDC id_token instead of hosting a userinfo
        // endpoint (Apple) are resolved from that token's payload. For the
        // OIDC protocol family the RS256 signature must prove the provider
        // issued this token (OIDC Core §3.1.3.7): known providers verify
        // against their published JWKS, unknown OIDC providers fail closed
        // instead of trusting unverified claims from a TLS response alone.
        if let Some(id_token) = token.id_token.as_deref() {
            if ctx.protocol_family.eq_ignore_ascii_case("oidc") {
                let keys = crate::oidc_jwks::provider_signing_keys(&ctx.provider_code).await?;
                crate::oidc_jwks::verify_rs256_id_token(id_token, &keys)?;
            }
            if let Some(claims) =
                decode_oidc_id_token_claims(id_token, &ctx.provider_code, &ctx.provider_client_id)?
            {
                return Ok(claims);
            }
        }

        if ctx.protocol_family.eq_ignore_ascii_case("oidc") {
            return Err(
                "OAuth provider userinfo is required for OIDC identity resolution".to_string(),
            );
        }

        return Err("OAuth provider identity claims are unavailable".to_string());
    }

    // Silent WeChat authorization (`snsapi_base`): no userinfo was granted;
    // the identity is the openid (plus unionid when the official account is
    // bound to an open platform account).
    let mut claims = serde_json::Map::new();
    if let Some(open_id) = token.open_id.as_deref() {
        claims.insert("openid".to_string(), Value::String(open_id.to_string()));
    }
    if let Some(union_id) = token.union_id.as_deref() {
        claims.insert("unionid".to_string(), Value::String(union_id.to_string()));
    }
    if claims.is_empty() {
        return Err("OAuth provider identity claims are unavailable".to_string());
    }
    Ok(Value::Object(claims))
}

async fn fetch_userinfo_claims(
    endpoint: &str,
    access_token: &str,
    provider_code: &str,
    open_id: Option<&str>,
    uid: Option<&str>,
) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|error| format!("create oauth http client failed: {error}"))?;

    // Alipay's user info is a signed gateway method, not a bearer call.
    if provider_code == "alipay" {
        return Err("Alipay user info requires the signed gateway request path".to_string());
    }

    // Douyin's userinfo endpoint takes the token in a JSON body.
    if provider_code == "douyin" {
        let response = client
            .post(endpoint)
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json")
            .json(&serde_json::json!({
                "access_token": access_token,
                "open_id": open_id.unwrap_or_default(),
            }))
            .send()
            .await
            .map_err(|error| format!("oauth userinfo request failed: {error}"))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| format!("read oauth userinfo response failed: {error}"))?;
        return parse_userinfo_body(&body, status);
    }

    // Huawei's account service rejects a bearer header; the token travels in a
    // form body.
    if provider_code == "huawei" {
        let response = client
            .post(endpoint)
            .header(ACCEPT, "application/json")
            .form(&[("access_token", access_token)])
            .send()
            .await
            .map_err(|error| format!("oauth userinfo request failed: {error}"))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| format!("read oauth userinfo response failed: {error}"))?;
        return parse_userinfo_body(&body, status);
    }

    let mut request = client.get(endpoint).header(ACCEPT, "application/json");
    if matches!(provider_code, "wechat" | "wechat_open") {
        request = request.query(&[
            ("access_token", access_token),
            ("openid", open_id.unwrap_or_default()),
            ("lang", "zh_CN"),
        ]);
    } else if provider_code == "weibo" {
        let Some(uid) = uid.filter(|value| !value.trim().is_empty()) else {
            return Err("Weibo user info requires the token uid".to_string());
        };
        request = request.query(&[("access_token", access_token), ("uid", uid)]);
    } else if provider_code == "baidu" {
        // Baidu expects the access token as a query parameter.
        request = request.query(&[("access_token", access_token)]);
    } else {
        request = request.header(AUTHORIZATION, format!("Bearer {access_token}"));
    }

    if provider_code == "github" {
        request = request.header("User-Agent", "sdkwork-iam-oauth");
    }
    if provider_code == "tiktok" {
        request = request.query(&[("fields", "open_id,union_id,avatar_url,display_name")]);
    }

    let response = request
        .send()
        .await
        .map_err(|error| format!("oauth userinfo request failed: {error}"))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("read oauth userinfo response failed: {error}"))?;

    if !status.is_success() {
        return Err(format!(
            "oauth userinfo failed with status {}: {}",
            status.as_u16(),
            summarize_oauth_error_body(&body)
        ));
    }

    serde_json::from_str(&body)
        .map_err(|error| format!("parse oauth userinfo response failed: {error}"))
}

async fn fetch_alipay_userinfo_claims(
    ctx: &OAuthIntegrationExchangeContext,
    token: &OAuthTokenResponse,
) -> Result<Value, String> {
    let mut params = BTreeMap::new();
    params.insert("auth_token".to_string(), token.access_token.clone());
    let signed = build_signed_request(
        "alipay.user.info.share",
        &ctx.provider_client_id,
        params,
        &ctx.client_secret,
        &alipay_request_timestamp(),
    )?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|error| format!("create Alipay OAuth client failed: {error}"))?;
    let response = client
        .post(&ctx.token_endpoint)
        .header(ACCEPT, "application/json")
        .form(&signed)
        .send()
        .await
        .map_err(|error| format!("Alipay user info request failed: {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("read Alipay user info response failed: {error}"))?;
    if !status.is_success() {
        return Err(format!(
            "Alipay user info failed with status {}: {}",
            status.as_u16(),
            summarize_oauth_error_body(&body)
        ));
    }
    let value: Value = serde_json::from_str(&body)
        .map_err(|_| "Alipay user info response is not valid JSON".to_string())?;
    if let Some(error) = value.get("error_response") {
        let code = error
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let message = error
            .get("sub_msg")
            .or_else(|| error.get("msg"))
            .and_then(Value::as_str)
            .unwrap_or("unknown error");
        return Err(format!("Alipay user info failed ({code}: {message})"));
    }
    value
        .get("alipay_user_info_share_response")
        .cloned()
        .ok_or_else(|| "Alipay user info response is missing its payload".to_string())
}

fn parse_userinfo_body(body: &str, status: reqwest::StatusCode) -> Result<Value, String> {
    if !status.is_success() {
        return Err(format!(
            "oauth userinfo failed with status {}: {}",
            status.as_u16(),
            summarize_oauth_error_body(body)
        ));
    }
    serde_json::from_str(body)
        .map_err(|error| format!("parse oauth userinfo response failed: {error}"))
}

async fn fetch_qq_userinfo_claims(
    ctx: &OAuthIntegrationExchangeContext,
    token: &OAuthTokenResponse,
) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|error| format!("create QQ OAuth client failed: {error}"))?;
    let openid_response = client
        .get("https://graph.qq.com/oauth2.0/me")
        .query(&[
            ("access_token", token.access_token.as_str()),
            ("fmt", "json"),
        ])
        .header(ACCEPT, "application/json")
        .send()
        .await
        .map_err(|error| format!("QQ OAuth openid request failed: {error}"))?;
    let status = openid_response.status();
    let body = openid_response
        .text()
        .await
        .map_err(|error| format!("read QQ OAuth openid response failed: {error}"))?;
    if !status.is_success() {
        return Err(format!(
            "QQ OAuth openid request failed with status {}: {}",
            status.as_u16(),
            summarize_oauth_error_body(&body)
        ));
    }
    let openid_payload = parse_json_or_jsonp(&body)
        .map_err(|error| format!("parse QQ OAuth openid response failed: {error}"))?;
    let openid = pick_string_claim(&openid_payload, &["openid", "open_id"])
        .ok_or_else(|| "QQ OAuth openid response is missing openid".to_string())?;
    let userinfo_endpoint = ctx
        .userinfo_endpoint
        .as_deref()
        .unwrap_or("https://graph.qq.com/user/get_user_info");
    let response = client
        .get(userinfo_endpoint)
        .query(&[
            ("access_token", token.access_token.as_str()),
            ("oauth_consumer_key", ctx.provider_client_id.as_str()),
            ("openid", openid.as_str()),
        ])
        .header(ACCEPT, "application/json")
        .send()
        .await
        .map_err(|error| format!("QQ OAuth userinfo request failed: {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("read QQ OAuth userinfo response failed: {error}"))?;
    if !status.is_success() {
        return Err(format!(
            "QQ OAuth userinfo failed with status {}: {}",
            status.as_u16(),
            summarize_oauth_error_body(&body)
        ));
    }
    let mut claims: Value = serde_json::from_str(&body)
        .map_err(|error| format!("parse QQ OAuth userinfo response failed: {error}"))?;
    if claims.get("ret").and_then(Value::as_i64).unwrap_or(0) != 0 {
        return Err(format!(
            "QQ OAuth userinfo rejected the request: {}",
            summarize_oauth_error_body(&body)
        ));
    }
    if let Some(object) = claims.as_object_mut() {
        object.insert("openid".to_string(), Value::String(openid));
    }
    Ok(claims)
}

fn parse_json_or_jsonp(body: &str) -> Result<Value, String> {
    if let Ok(value) = serde_json::from_str(body.trim()) {
        return Ok(value);
    }
    let start = body
        .find('{')
        .ok_or_else(|| "response does not contain a JSON object".to_string())?;
    let end = body
        .rfind('}')
        .ok_or_else(|| "response does not contain a complete JSON object".to_string())?;
    serde_json::from_str(&body[start..=end]).map_err(|error| error.to_string())
}

fn parse_token_response(body: &str, provider_code: &str) -> Result<OAuthTokenResponse, String> {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        return extract_token_response(value);
    }

    if provider_code == "github" || body.contains("access_token=") {
        let mut access_token = None;
        let mut granted_scope = None;
        for segment in body.split('&') {
            let Some((key, value)) = segment.split_once('=') else {
                continue;
            };
            if key == "access_token" {
                access_token = Some(value.to_string());
            } else if key == "scope" {
                granted_scope = Some(value.to_string());
            }
        }
        if let Some(access_token) = access_token {
            return Ok(OAuthTokenResponse {
                access_token,
                granted_scope,
                open_id: None,
                uid: None,
                union_id: None,
                id_token: None,
                token_type: Some("bearer".to_string()),
            });
        }
    }

    Err(format!(
        "parse oauth token response failed: {}",
        summarize_oauth_error_body(body)
    ))
}

fn extract_token_response(value: Value) -> Result<OAuthTokenResponse, String> {
    if value.get("access_token").is_none() {
        if let Some(data) = value.get("data") {
            return extract_token_response(data.clone());
        }
    }
    let access_token = value
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .ok_or_else(|| "oauth token response is missing access_token".to_string())?;

    Ok(OAuthTokenResponse {
        access_token: access_token.to_string(),
        granted_scope: value
            .get("scope")
            .and_then(Value::as_str)
            .map(str::to_string),
        open_id: value
            .get("openid")
            .or_else(|| value.get("open_id"))
            .and_then(Value::as_str)
            .map(str::to_string),
        uid: value.get("uid").and_then(Value::as_str).map(str::to_string),
        union_id: value
            .get("unionid")
            .or_else(|| value.get("union_id"))
            .and_then(Value::as_str)
            .map(str::to_string),
        id_token: value
            .get("id_token")
            .and_then(Value::as_str)
            .map(str::to_string),
        token_type: value
            .get("token_type")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn map_claims_to_profile(
    provider_code: &str,
    union_scope_id: Option<&str>,
    claims: Value,
) -> Result<LocalOAuthProviderProfile, String> {
    if let Some(user) = claims
        .get("data")
        .and_then(|data| data.get("user").or(Some(data)))
    {
        if user.is_object() {
            return map_claims_to_profile(provider_code, union_scope_id, user.clone());
        }
    }
    let subject = extract_subject(&claims)
        .ok_or_else(|| "OAuth provider identity is missing subject".to_string())?;

    let email = pick_string_claim(
        &claims,
        &["email", "mail", "preferred_username", "username"],
    )
    .filter(|value| value.contains('@'));

    let phone = pick_string_claim(
        &claims,
        &["phone", "phone_number", "mobile", "mobile_phone"],
    );

    let name = pick_string_claim(
        &claims,
        &[
            "name",
            "display_name",
            "displayName",
            "nickname",
            "nick_name",
            "login",
            "username",
        ],
    );

    let avatar = pick_string_claim(
        &claims,
        &[
            "picture",
            "avatar",
            "avatar_url",
            "avatarUrl",
            "headimgurl",
            "profile_image_url",
            "profile_image_url_https",
        ],
    )
    .or_else(|| {
        claims
            .get("picture")
            .and_then(|picture| picture.get("data"))
            .and_then(|data| data.get("url"))
            .and_then(Value::as_str)
            .map(str::to_string)
    });

    if provider_code == "twitter" {
        if let Some(data) = claims.get("data") {
            return map_claims_to_profile(provider_code, union_scope_id, data.clone());
        }
    }

    Ok(LocalOAuthProviderProfile {
        provider: provider_code.to_string(),
        subject,
        open_id: pick_string_claim(&claims, &["open_id", "openid"]),
        union_id: pick_string_claim(&claims, &["unionid", "union_id"]),
        union_scope_id: union_scope_id.map(str::to_string),
        email,
        phone,
        phone_verified: claim_asserts_verified_phone(&claims),
        name,
        avatar,
    })
}

/// Reads the provider's own phone-verification statement.
///
/// Only an explicit `true` marks the phone as verified: a provider that does
/// not publish the flag, or publishes `false`, leaves the number unverified and
/// the account-association policy then requires an ownership proof.
fn claim_asserts_verified_phone(claims: &Value) -> bool {
    for key in [
        "phone_number_verified",
        "phoneNumberVerified",
        "phone_verified",
        "phoneVerified",
        "verified_phone",
    ] {
        if let Some(flag) = claims.get(key) {
            if flag.as_bool() == Some(true) {
                return true;
            }
            if let Some(text) = flag.as_str() {
                let normalized = text.trim().to_ascii_lowercase();
                if matches!(normalized.as_str(), "true" | "1" | "yes") {
                    return true;
                }
            }
            if flag.as_i64() == Some(1) {
                return true;
            }
        }
    }
    // WeChat returns a mobile number only from a successful `getPhoneNumber`
    // exchange, so a `purePhoneNumber` payload is authoritative.
    claims
        .get("purePhoneNumber")
        .and_then(Value::as_str)
        .is_some_and(|value| !value.trim().is_empty())
}

fn extract_subject(claims: &Value) -> Option<String> {
    for key in [
        "sub", "id", "open_id", "openid", "unionid", "union_id", "user_id",
    ] {
        if let Some(value) = claims.get(key) {
            if let Some(subject) = value.as_str().map(str::trim).filter(|v| !v.is_empty()) {
                return Some(subject.to_string());
            }
            if value.is_i64() || value.is_u64() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn pick_string_claim(claims: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = claims.get(*key).and_then(Value::as_str) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn summarize_oauth_error_body(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return "empty response".to_string();
    }
    if trimmed.len() > 240 {
        format!("{}...", &trimmed[..240])
    } else {
        trimmed.to_string()
    }
}

fn read_env_oauth_client_secret(provider_code: &str) -> Option<String> {
    if !crate::allows_oauth_client_secret_env_override() {
        return None;
    }
    let normalized = normalize_oauth_provider_code(provider_code)?;
    let provider_segment = normalized.to_ascii_uppercase();
    for key in [
        format!("SDKWORK_IAM_OAUTH_{provider_segment}_CLIENT_SECRET"),
        format!(
            "SDKWORK_IAM_OAUTH_{}_CLIENT_SECRET",
            provider_segment.replace('_', "")
        ),
    ] {
        if let Ok(value) = std::env::var(&key) {
            let trimmed = value.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

pub fn builtin_token_endpoint(provider_code: &str) -> Option<&'static str> {
    match provider_code {
        "google" => Some("https://oauth2.googleapis.com/token"),
        "github" => Some("https://github.com/login/oauth/access_token"),
        "twitter" => Some("https://api.twitter.com/2/oauth2/token"),
        "facebook" => Some("https://graph.facebook.com/oauth/access_token"),
        "microsoft" => Some("https://login.microsoftonline.com/common/oauth2/v2.0/token"),
        "apple" => Some("https://appleid.apple.com/auth/token"),
        "linkedin" => Some("https://www.linkedin.com/oauth/v2/accessToken"),
        "line" => Some("https://api.line.me/oauth2/v2.1/token"),
        "discord" => Some("https://discord.com/api/oauth2/token"),
        "slack" => Some("https://slack.com/api/oauth.v2.access"),
        "tiktok" => Some("https://open.tiktokapis.com/v2/oauth/token/"),
        "amazon" => Some("https://api.amazon.com/auth/o2/token"),
        "yahoo" => Some("https://api.login.yahoo.com/oauth2/get_token"),
        "reddit" => Some("https://www.reddit.com/api/v1/access_token"),
        "paypal" => Some("https://api-m.paypal.com/v1/oauth2/token"),
        "wechat" | "wechat_open" => Some("https://api.weixin.qq.com/sns/oauth2/access_token"),
        "wechat_mini_program" => Some("https://api.weixin.qq.com/sns/jscode2session"),
        "qq" => Some("https://graph.qq.com/oauth2.0/token"),
        "weibo" => Some("https://api.weibo.com/oauth2/access_token"),
        "baidu" => Some("https://openapi.baidu.com/oauth/2.0/token"),
        "huawei" => Some("https://oauth-login.cloud.huawei.com/oauth2/v3/token"),
        "douyin" => Some("https://open.douyin.com/oauth/access_token/"),
        "alipay" => Some("https://openapi.alipay.com/gateway.do"),
        _ => None,
    }
}

pub fn builtin_userinfo_endpoint(provider_code: &str) -> Option<&'static str> {
    match provider_code {
        "google" => Some("https://openidconnect.googleapis.com/v1/userinfo"),
        "github" => Some("https://api.github.com/user"),
        "twitter" => Some("https://api.twitter.com/2/users/me?user.fields=profile_image_url"),
        "facebook" => Some("https://graph.facebook.com/me?fields=id,name,email,picture"),
        "microsoft" => Some("https://graph.microsoft.com/oidc/userinfo"),
        "linkedin" => Some("https://api.linkedin.com/v2/userinfo"),
        "line" => Some("https://api.line.me/v2/profile"),
        "discord" => Some("https://discord.com/api/users/@me"),
        "slack" => Some("https://slack.com/api/openid.connect.userInfo"),
        "tiktok" => Some("https://open.tiktokapis.com/v2/user/info/"),
        "amazon" => Some("https://api.amazon.com/user/profile"),
        "yahoo" => Some("https://api.login.yahoo.com/openid/v1/userinfo"),
        "reddit" => Some("https://oauth.reddit.com/api/v1/me"),
        "paypal" => Some("https://api-m.paypal.com/v1/identity/oauth2/userinfo"),
        "wechat" | "wechat_open" => Some("https://api.weixin.qq.com/sns/userinfo"),
        "qq" => Some("https://graph.qq.com/user/get_user_info"),
        "weibo" => Some("https://api.weibo.com/2/users/show.json"),
        "baidu" => Some("https://openapi.baidu.com/rest/2.0/passport/users/getInfo"),
        "huawei" => Some("https://account.cloud.huawei.com/rest.php?nsp_svc=GOpen.User.getInfo"),
        "douyin" => Some("https://open.douyin.com/oauth/userinfo/"),
        _ => None,
    }
}

pub fn builtin_authorization_endpoint(provider_code: &str) -> Option<&'static str> {
    match provider_code {
        "google" => Some("https://accounts.google.com/o/oauth2/v2/auth"),
        "github" => Some("https://github.com/login/oauth/authorize"),
        "twitter" => Some("https://twitter.com/i/oauth2/authorize"),
        "facebook" => Some("https://www.facebook.com/dialog/oauth"),
        "microsoft" => Some("https://login.microsoftonline.com/common/oauth2/v2.0/authorize"),
        "apple" => Some("https://appleid.apple.com/auth/authorize"),
        "linkedin" => Some("https://www.linkedin.com/oauth/v2/authorization"),
        "line" => Some("https://access.line.me/oauth2/v2.1/authorize"),
        "discord" => Some("https://discord.com/api/oauth2/authorize"),
        "slack" => Some("https://slack.com/openid/connect/authorize"),
        "tiktok" => Some("https://www.tiktok.com/v2/auth/authorize/"),
        "amazon" => Some("https://www.amazon.com/ap/oa"),
        "yahoo" => Some("https://api.login.yahoo.com/oauth2/request_auth"),
        "reddit" => Some("https://www.reddit.com/api/v1/authorize"),
        "paypal" => Some("https://www.paypal.com/signin/authorize"),
        "wechat" => Some("https://open.weixin.qq.com/connect/oauth2/authorize"),
        "wechat_open" => Some("https://open.weixin.qq.com/connect/qrconnect"),
        "qq" => Some("https://graph.qq.com/oauth2.0/authorize"),
        "weibo" => Some("https://api.weibo.com/oauth2/authorize"),
        "baidu" => Some("https://openapi.baidu.com/oauth/2.0/authorize"),
        "huawei" => Some("https://oauth-login.cloud.huawei.com/oauth2/v3/authorize"),
        "douyin" => Some("https://open.douyin.com/platform/oauth/connect/"),
        "alipay" => Some("https://openauth.alipay.com/oauth2/publicAppAuthorize.htm"),
        _ => None,
    }
}

pub fn builtin_default_scopes(provider_code: &str) -> Vec<String> {
    match provider_code {
        "google" | "microsoft" | "yahoo" | "paypal" => {
            vec![
                "openid".to_string(),
                "email".to_string(),
                "profile".to_string(),
            ]
        }
        "github" => vec!["read:user".to_string(), "user:email".to_string()],
        "twitter" => vec![
            "tweet.read".to_string(),
            "users.read".to_string(),
            "offline.access".to_string(),
        ],
        "facebook" => vec!["email".to_string(), "public_profile".to_string()],
        "linkedin" => vec![
            "openid".to_string(),
            "profile".to_string(),
            "email".to_string(),
        ],
        "line" => vec![
            "profile".to_string(),
            "openid".to_string(),
            "email".to_string(),
        ],
        "discord" => vec!["identify".to_string(), "email".to_string()],
        "slack" => vec![
            "openid".to_string(),
            "profile".to_string(),
            "email".to_string(),
        ],
        "tiktok" => vec!["user.info.basic".to_string()],
        "reddit" => vec!["identity".to_string()],
        "wechat" => vec!["snsapi_userinfo".to_string()],
        "wechat_open" => vec!["snsapi_login".to_string()],
        "qq" => vec!["get_user_info".to_string()],
        "weibo" => vec!["email".to_string()],
        "douyin" => vec!["user_info".to_string()],
        "amazon" => vec!["profile".to_string()],
        "alipay" => vec!["auth_user".to_string()],
        "huawei" => vec!["openid".to_string(), "profile".to_string()],
        "baidu" => vec!["basic".to_string()],
        "sdkwork" => vec![
            "openid".to_string(),
            "profile".to_string(),
            "email".to_string(),
        ],
        _ => Vec::new(),
    }
}

pub async fn seed_builtin_oauth_provider_catalog(pg: &PgPool) -> Result<(), String> {
    use crate::oauth_provider_catalog::builtin_oauth_provider_catalog;

    let now = chrono::Utc::now().to_rfc3339();
    for entry in builtin_oauth_provider_catalog() {
        let provider_code = entry.provider_code.as_str();
        let catalog_id = format!("catalog:0:{provider_code}");
        let (authorization_endpoint, token_endpoint, userinfo_endpoint) =
            if provider_code == "sdkwork" {
                let issuer = crate::oauth_authorization_server::oauth_issuer_base_url();
                (
                    format!("{issuer}/iam/v3/oauth/authorize"),
                    format!("{issuer}/iam/v3/oauth/token"),
                    format!("{issuer}/iam/v3/oauth/userinfo"),
                )
            } else {
                (
                    builtin_authorization_endpoint(provider_code)
                        .unwrap_or("")
                        .to_string(),
                    builtin_token_endpoint(provider_code)
                        .unwrap_or("")
                        .to_string(),
                    builtin_userinfo_endpoint(provider_code)
                        .unwrap_or("")
                        .to_string(),
                )
            };
        let default_scopes = serde_json::to_string(&builtin_default_scopes(provider_code))
            .unwrap_or_else(|_| "[]".to_string());
        let supports_userinfo = if userinfo_endpoint.is_empty() { 0 } else { 1 };
        let supports_id_token = if entry.protocol_family == "oidc" {
            1
        } else {
            0
        };
        let capabilities = serde_json::to_string(
            &crate::oauth_provider_catalog::builtin_provider_capabilities(provider_code),
        )
        .unwrap_or_else(|_| "[\"login\"]".to_string());
        let resource_account_kinds = serde_json::to_string(
            &crate::oauth_provider_catalog::builtin_resource_account_kinds(provider_code),
        )
        .unwrap_or_else(|_| "[]".to_string());

        sqlx::query(
            "INSERT INTO iam_oauth_provider_catalog (\
                id, uuid, owner_tenant_id, provider_code, provider_family, provider_name, \
                provider_display_name, region_group, protocol_family, authorization_endpoint, \
                token_endpoint, userinfo_endpoint, default_scopes_json, supports_userinfo, \
                supports_id_token, supported_capabilities_json, supported_resource_account_kinds_json, \
                status, sort_order, created_at, updated_at\
             ) VALUES ($1, $2, '0', $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, 'active', $17, $18, $18) \
             ON CONFLICT (owner_tenant_id, provider_code) DO UPDATE SET \
               provider_name = EXCLUDED.provider_name, \
               provider_display_name = EXCLUDED.provider_display_name, \
               region_group = EXCLUDED.region_group, \
               protocol_family = EXCLUDED.protocol_family, \
               authorization_endpoint = CASE WHEN EXCLUDED.authorization_endpoint <> '' \
                 THEN EXCLUDED.authorization_endpoint ELSE iam_oauth_provider_catalog.authorization_endpoint END, \
               token_endpoint = CASE WHEN EXCLUDED.token_endpoint <> '' \
                 THEN EXCLUDED.token_endpoint ELSE iam_oauth_provider_catalog.token_endpoint END, \
               userinfo_endpoint = CASE WHEN EXCLUDED.userinfo_endpoint <> '' \
                 THEN EXCLUDED.userinfo_endpoint ELSE iam_oauth_provider_catalog.userinfo_endpoint END, \
               default_scopes_json = EXCLUDED.default_scopes_json, \
               supports_userinfo = EXCLUDED.supports_userinfo, \
               supports_id_token = EXCLUDED.supports_id_token, \
               supported_capabilities_json = EXCLUDED.supported_capabilities_json, \
               supported_resource_account_kinds_json = EXCLUDED.supported_resource_account_kinds_json, \
               status = 'active', \
               sort_order = EXCLUDED.sort_order, \
               updated_at = EXCLUDED.updated_at",
        )
        .bind(&catalog_id)
        .bind(uuid::Uuid::now_v7().to_string())
        .bind(provider_code)
        .bind(provider_code)
        .bind(&entry.provider_name)
        .bind(&entry.display_name)
        .bind(region_group_to_db(entry.region_group))
        .bind(&entry.protocol_family)
        .bind(authorization_endpoint)
        .bind(token_endpoint)
        .bind(userinfo_endpoint)
        .bind(&default_scopes)
        .bind(supports_userinfo)
        .bind(supports_id_token)
        .bind(&capabilities)
        .bind(&resource_account_kinds)
        .bind(entry.sort_order)
        .bind(&now)
        .execute(pg)
        .await
        .map_err(|error| format!("seed oauth provider catalog failed for {provider_code}: {error}"))?;
    }

    Ok(())
}

fn region_group_to_db(
    region: crate::oauth_provider_catalog::OauthProviderRegionGroup,
) -> &'static str {
    use crate::oauth_provider_catalog::OauthProviderRegionGroup;
    match region {
        OauthProviderRegionGroup::Mainland => "mainland",
        OauthProviderRegionGroup::Overseas => "overseas",
        OauthProviderRegionGroup::Global => "global",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    fn oidc_id_token(payload: serde_json::Value) -> String {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        format!(
            "{}.{}.{}",
            URL_SAFE_NO_PAD.encode(br#"{"alg":"ES256"}"#),
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&payload).expect("payload")),
            URL_SAFE_NO_PAD.encode(b"signature")
        )
    }

    #[test]
    fn decodes_and_validates_oidc_id_token_claims() {
        let exp = chrono::Utc::now().timestamp().max(0) as u64 + 300;
        let token = oidc_id_token(json!({
            "iss": "https://appleid.apple.com",
            "aud": "com.example.web",
            "sub": "apple-sub-1",
            "email": "user@example.com",
            "exp": exp
        }));
        let claims = decode_oidc_id_token_claims(&token, "apple", "com.example.web")
            .expect("decodes")
            .expect("claims");
        assert_eq!(claims["sub"], "apple-sub-1");
        assert_eq!(claims["email"], "user@example.com");
    }

    #[test]
    fn rejects_apple_id_tokens_with_wrong_claims() {
        let exp = chrono::Utc::now().timestamp().max(0) as u64 + 300;
        let wrong_issuer = oidc_id_token(json!({
            "iss": "https://evil.example", "aud": "com.example.web", "sub": "s", "exp": exp
        }));
        assert!(
            decode_oidc_id_token_claims(&wrong_issuer, "apple", "com.example.web")
                .expect_err("issuer")
                .contains("issuer")
        );

        let wrong_audience = oidc_id_token(json!({
            "iss": "https://appleid.apple.com", "aud": "com.other.app", "sub": "s", "exp": exp
        }));
        assert!(
            decode_oidc_id_token_claims(&wrong_audience, "apple", "com.example.web")
                .expect_err("audience")
                .contains("audience")
        );

        let expired = oidc_id_token(json!({
            "iss": "https://appleid.apple.com", "aud": "com.example.web", "sub": "s", "exp": 1
        }));
        assert!(
            decode_oidc_id_token_claims(&expired, "apple", "com.example.web")
                .expect_err("expiry")
                .contains("expired")
        );

        assert!(decode_oidc_id_token_claims("not-a-jwt", "apple", "com.example.web").is_err());
    }

    /// Pins the provider matrix: every browser-based provider IAM advertises
    /// must resolve an authorization page and a token endpoint, and every
    /// profile-carrying provider must resolve a userinfo endpoint. Apple is the
    /// documented exception: it returns the profile through the verified
    /// `id_token` and exposes no userinfo endpoint.
    #[test]
    fn every_oauth_provider_resolves_its_endpoints() {
        for provider in [
            "google",
            "github",
            "twitter",
            "facebook",
            "microsoft",
            "linkedin",
            "line",
            "discord",
            "slack",
            "tiktok",
            "amazon",
            "yahoo",
            "reddit",
            "paypal",
            "wechat",
            "wechat_open",
            "qq",
            "weibo",
            "baidu",
            "huawei",
            "douyin",
        ] {
            assert!(
                builtin_authorization_endpoint(provider).is_some(),
                "{provider} authorization endpoint"
            );
            assert!(
                builtin_token_endpoint(provider).is_some(),
                "{provider} token endpoint"
            );
            assert!(
                builtin_userinfo_endpoint(provider).is_some(),
                "{provider} userinfo endpoint"
            );
        }

        // Apple: authorization + token, profile from the id_token only.
        assert!(builtin_authorization_endpoint("apple").is_some());
        assert!(builtin_token_endpoint("apple").is_some());
        assert!(builtin_userinfo_endpoint("apple").is_none());

        // Alipay: authorization page and gateway token method are declared, but
        // the RSA2-signed gateway request path (token call and
        // `alipay.user.info.share`) is not implemented yet. Pinning the gap
        // makes the missing capability visible and forces this test to change
        // when the signing path lands.
        assert!(builtin_authorization_endpoint("alipay").is_some());
        assert!(builtin_token_endpoint("alipay").is_some());
        assert!(builtin_userinfo_endpoint("alipay").is_none());

        // Mini programs sign in through jscode2session, not a browser redirect.
        assert!(builtin_token_endpoint("wechat_mini_program").is_some());
        assert!(builtin_authorization_endpoint("wechat_mini_program").is_none());
        assert!(builtin_userinfo_endpoint("wechat_mini_program").is_none());
    }

    #[test]
    fn bound_account_metadata_reads_console_and_backfill_ids() {
        assert_eq!(
            bound_account_id(r#"{"accountId":"ra-console","sourceAccountId":"ra-legacy"}"#)
                .as_deref(),
            Some("ra-console")
        );
        assert_eq!(
            bound_account_id(r#"{"sourceAccountId":"ra-legacy"}"#).as_deref(),
            Some("ra-legacy")
        );
        assert_eq!(bound_account_id(r#"{"accountId":"   "}"#), None);
        assert_eq!(bound_account_id("not-json"), None);
        assert_eq!(bound_account_id("{}"), None);
    }

    #[test]
    fn deploy_environment_mapping_covers_the_lifecycle_keys() {
        assert_eq!(
            canonical_deploy_environment(Some("prod")),
            Some("production")
        );
        assert_eq!(
            canonical_deploy_environment(Some(" PRODUCTION ")),
            Some("production")
        );
        assert_eq!(
            canonical_deploy_environment(Some("dev")),
            Some("development")
        );
        assert_eq!(canonical_deploy_environment(Some("test")), Some("test"));
        assert_eq!(
            canonical_deploy_environment(Some("staging")),
            Some("staging")
        );
        assert_eq!(canonical_deploy_environment(Some("demo")), Some("demo"));
        assert_eq!(canonical_deploy_environment(Some("unknown")), None);
        assert_eq!(canonical_deploy_environment(None), None);
    }

    #[test]
    fn credential_revisions_change_without_exposing_plaintext_secrets() {
        let first = database_secret_revision("secret-row", "hash-one", 1);
        let rotated_hash = database_secret_revision("secret-row", "hash-two", 1);
        let rotated_version = database_secret_revision("secret-row", "hash-one", 2);
        let environment = resolved_environment_secret("plain-secret".to_string());

        assert_ne!(first, rotated_hash);
        assert_ne!(first, rotated_version);
        assert!(!environment.revision.contains("plain-secret"));
        assert_eq!(environment.value, "plain-secret");
    }

    #[test]
    fn maps_standard_oidc_claims_to_profile() {
        let profile = map_claims_to_profile(
            "google",
            None,
            json!({
                "sub": "google-user-1",
                "email": "user@example.com",
                "name": "Example User",
                "picture": "https://cdn.example.com/a.png"
            }),
        )
        .expect("profile");

        assert_eq!(profile.provider, "google");
        assert_eq!(profile.subject, "google-user-1");
        assert_eq!(profile.email.as_deref(), Some("user@example.com"));
        // A provider that does not assert verification leaves the phone
        // untrusted, so the association policy requires an ownership proof.
        assert!(!profile.phone_verified);
    }

    #[test]
    fn reads_the_provider_phone_verification_assertion() {
        assert!(!claim_asserts_verified_phone(&json!({})));
        assert!(!claim_asserts_verified_phone(
            &json!({"phone_number_verified": false})
        ));
        assert!(claim_asserts_verified_phone(
            &json!({"phone_number_verified": true})
        ));
        assert!(claim_asserts_verified_phone(
            &json!({"phoneNumberVerified": "true"})
        ));
        assert!(claim_asserts_verified_phone(&json!({"phone_verified": 1})));
        assert!(claim_asserts_verified_phone(
            &json!({"purePhoneNumber": "13800008000"})
        ));

        let verified = map_claims_to_profile(
            "google",
            None,
            json!({
                "sub": "google-user-1",
                "phone_number": "+8613800008000",
                "phone_number_verified": true
            }),
        )
        .expect("profile");
        assert_eq!(verified.phone.as_deref(), Some("+8613800008000"));
        assert!(verified.phone_verified);
    }

    #[test]
    fn parses_the_wechat_mini_program_phone_response() {
        let phone = parse_wechat_mini_program_phone_response(
            r#"{"errcode":0,"errmsg":"ok","phone_info":{"phoneNumber":"+8613800008000","purePhoneNumber":"13800008000","countryCode":"86"}}"#,
        )
        .expect("phone");
        assert_eq!(phone, "13800008000");

        let error = parse_wechat_mini_program_phone_response(
            r#"{"errcode":40029,"errmsg":"invalid code"}"#,
        )
        .expect_err("provider error");
        assert!(error.contains("40029"));

        let missing = parse_wechat_mini_program_phone_response(r#"{"errcode":0}"#)
            .expect_err("missing phone_info");
        assert!(missing.contains("phone_info"));
    }

    #[test]
    fn parses_github_form_encoded_token_response() {
        let token = parse_token_response(
            "access_token=ghs_123&scope=read:user&token_type=bearer",
            "github",
        )
        .expect("token");
        assert_eq!(token.access_token, "ghs_123");
        assert_eq!(token.granted_scope.as_deref(), Some("read:user"));
    }

    #[test]
    fn keeps_the_weibo_uid_needed_for_userinfo() {
        let token = parse_token_response(
            r#"{"access_token":"token-1","uid":"2088000000000000"}"#,
            "weibo",
        )
        .expect("token");
        assert_eq!(token.uid.as_deref(), Some("2088000000000000"));
    }

    #[test]
    fn parses_the_apple_signing_key_reference() {
        assert_eq!(
            parse_apple_key_reference(Some("TEAM123456:KEY1234567")).expect("reference"),
            ("TEAM123456", "KEY1234567")
        );
        assert!(parse_apple_key_reference(None).is_err());
        assert!(parse_apple_key_reference(Some("TEAM123456")).is_err());
        assert!(parse_apple_key_reference(Some(":KEY1234567")).is_err());
    }

    #[test]
    fn parses_wechat_granted_scope_from_token_response() {
        let silent = parse_token_response(
            r#"{"access_token":"token-1","openid":"openid-1","scope":"snsapi_base"}"#,
            "wechat",
        )
        .expect("silent token");
        assert_eq!(silent.granted_scope.as_deref(), Some("snsapi_base"));

        let consent = parse_token_response(
            r#"{"access_token":"token-2","openid":"openid-1","scope":"snsapi_userinfo"}"#,
            "wechat",
        )
        .expect("consent token");
        assert_eq!(consent.granted_scope.as_deref(), Some("snsapi_userinfo"));

        let plain = parse_token_response(
            r#"{"access_token":"token-3","openid":"openid-1"}"#,
            "wechat",
        )
        .expect("scope-less token");
        assert_eq!(plain.granted_scope, None);
    }

    #[test]
    fn wechat_base_scope_skips_userinfo_fetch() {
        assert!(!should_fetch_userinfo("wechat", Some("snsapi_base"), None));
        assert!(!should_fetch_userinfo("wechat", None, Some("snsapi_base")));
        assert!(!should_fetch_userinfo(
            "wechat",
            Some("snsapi_base"),
            Some("snsapi_base")
        ));
        // The granted scope is authoritative over the requested one.
        assert!(should_fetch_userinfo(
            "wechat",
            Some("snsapi_base"),
            Some("snsapi_userinfo")
        ));
        assert!(should_fetch_userinfo(
            "wechat",
            Some("snsapi_userinfo"),
            None
        ));
        assert!(should_fetch_userinfo(
            "wechat_open",
            Some("snsapi_login"),
            Some("snsapi_userinfo")
        ));
        // Providers without the WeChat scope split keep fetching userinfo.
        assert!(should_fetch_userinfo("google", None, None));
        assert!(should_fetch_userinfo("qq", None, Some("get_user_info")));
        // No scope information at all falls back to the historical behavior.
        assert!(should_fetch_userinfo("wechat", None, None));
    }

    #[test]
    fn wechat_token_response_without_scope_uses_requested_scope() {
        let body = r#"{"access_token":"token-4","openid":"openid-1"}"#;
        let token = parse_token_response(body, "wechat").expect("token");
        assert_eq!(token.granted_scope, None);
        assert!(!should_fetch_userinfo("wechat", Some("snsapi_base"), None));
    }

    #[test]
    fn parses_douyin_and_tiktok_nested_payloads() {
        let token = parse_token_response(
            r#"{"data":{"access_token":"token-1","open_id":"open-1"}}"#,
            "douyin",
        )
        .expect("nested token");
        assert_eq!(token.access_token, "token-1");
        assert_eq!(token.open_id.as_deref(), Some("open-1"));

        let profile = map_claims_to_profile(
            "tiktok",
            None,
            json!({"data":{"user":{"open_id":"tt-1","display_name":"TikTok User","avatar_url":"https://cdn.example.com/t.png"}}}),
        )
        .expect("nested profile");
        assert_eq!(profile.subject, "tt-1");
        assert_eq!(profile.name.as_deref(), Some("TikTok User"));
    }

    #[test]
    fn parses_qq_jsonp_and_facebook_nested_avatar() {
        let qq = parse_json_or_jsonp(r#"callback( {"client_id":"qq-app","openid":"qq-user"} );"#)
            .expect("QQ JSONP");
        assert_eq!(qq.get("openid").and_then(Value::as_str), Some("qq-user"));

        let facebook = map_claims_to_profile(
            "facebook",
            None,
            json!({"id":"fb-1","name":"Facebook User","picture":{"data":{"url":"https://cdn.example.com/f.png"}}}),
        )
        .expect("Facebook profile");
        assert_eq!(
            facebook.avatar.as_deref(),
            Some("https://cdn.example.com/f.png")
        );
    }

    #[test]
    fn parses_wechat_mini_program_identity_without_retaining_session_key() {
        let profile = parse_wechat_mini_program_response(
            r#"{"openid":"openid-1","unionid":"unionid-1","session_key":"secret"}"#,
            Some("wx-open-platform-1"),
        )
        .expect("mini program profile");

        assert_eq!(profile.subject, "openid-1");
        assert_eq!(profile.open_id.as_deref(), Some("openid-1"));
        assert_eq!(profile.union_id.as_deref(), Some("unionid-1"));
        assert_eq!(
            profile.union_scope_id.as_deref(),
            Some("wx-open-platform-1")
        );
        assert!(!serde_json::to_string(&profile)
            .expect("profile json")
            .contains("session_key"));
    }

    #[test]
    fn rejects_wechat_mini_program_provider_errors() {
        let error = parse_wechat_mini_program_response(
            r#"{"errcode":40029,"errmsg":"invalid code"}"#,
            Some("wx-open-platform-1"),
        )
        .expect_err("provider error must fail");

        assert!(error.contains("40029"));
        assert!(error.contains("invalid code"));
    }
}
