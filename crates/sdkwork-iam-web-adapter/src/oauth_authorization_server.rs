use argon2::{
    password_hash::{PasswordHash, PasswordVerifier},
    Argon2,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};
use rand_core::{OsRng, RngCore};
use sdkwork_iam_context_service::{AuthLevel, DeploymentMode, Environment, IamAppContext};

use crate::iam_session::{user_profile_from_session_row, IAM_SESSION_CONTEXT_SELECT};
use sdkwork_web_core::stamp_token_version;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Row};

type HmacSha256 = Hmac<Sha256>;

const SDKWORK_OAUTH_PROVIDER_CODE: &str = "sdkwork";
pub const AUTHORIZATION_CODE_TTL_SECONDS: i64 = 300;
const OAUTH_ACCESS_TOKEN_TTL_SECONDS: i64 = 3600;
const OAUTH_REFRESH_TOKEN_TTL_SECONDS: i64 = 60 * 60 * 24 * 30;

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RelyingPartyConfig {
    #[serde(default)]
    pub enabled: bool,
    /// Explicit OAuth client id. Defaults to the tenant application `app_id`
    /// when absent, which is what every registration written before the
    /// override existed already means (`IAM_OAUTH_SPEC.md` section 4.2).
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub redirect_uris: Vec<String>,
    #[serde(default)]
    pub allowed_scopes: Vec<String>,
    #[serde(default)]
    pub confidential: bool,
    #[serde(default)]
    pub client_secret_hash: Option<String>,
    /// Trusted browser origins for this client.
    ///
    /// Empty means "no per-client origin restriction", which is the behaviour
    /// every registration written before this field existed must keep. When
    /// non-empty, `/iam/v3/oauth/authorize` refuses a redirect URI whose origin
    /// is not listed, so a leaked client id cannot be pointed at an origin the
    /// application never registered.
    #[serde(default)]
    pub allowed_origins: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedRelyingParty {
    pub tenant_id: String,
    pub app_id: String,
    /// Installations' deploy application anchor (`APPLICATION_IDENTITY_SPEC.md`
    /// §2). A session issued from this client is bound to it; `None` means the
    /// registration's installation is not linked and no session may be issued.
    pub deploy_application_id: Option<String>,
    /// OAuth client id this registration answers to: the declared
    /// `clientId`, or `app_id` when none is declared.
    pub client_id: String,
    pub config: RelyingPartyConfig,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorizeRequest {
    pub client_id: String,
    pub redirect_uri: String,
    pub response_type: String,
    pub scope: String,
    pub state: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub tenant_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorizationCompletion {
    pub redirect_url: String,
    pub authorization_code: String,
}

pub fn oauth_issuer_base_url() -> String {
    std::env::var("SDKWORK_IAM_OAUTH_ISSUER")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "https://iam.sdkwork.local".to_string())
}

/// Web base URL that hosts the OAuth browser-login step.
///
/// The authorization server sends the browser to `<base>/login` with the
/// pending state, so the default keeps the OAuth flow under `/oauth` instead of
/// the website's `/auth` account surface. A deployment that overrides the base
/// owns the corresponding route on its web host.
///
/// A base that still ends in `/auth` (the pre-split deployment shape) is
/// migrated to its `/oauth` sibling with a warning: the account surface no
/// longer completes an OAuth authorization, so sending the browser there would
/// leave the desktop application waiting for a code that never arrives.
pub fn oauth_login_base_url() -> String {
    let configured = std::env::var("SDKWORK_IAM_LOGIN_BASE_URL")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty());

    match configured {
        Some(base) if base.ends_with("/auth") => {
            let migrated = format!("{}/oauth", &base[..base.len() - "/auth".len()]);
            tracing::warn!(
                base = %base,
                migrated = %migrated,
                "SDKWORK_IAM_LOGIN_BASE_URL points at the account surface; the OAuth login step is served from the /oauth namespace instead"
            );
            migrated
        }
        Some(base) => base,
        None => "/oauth".to_string(),
    }
}

pub fn build_openid_configuration_document() -> Value {
    let issuer = oauth_issuer_base_url();
    json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/iam/v3/oauth/authorize"),
        "token_endpoint": format!("{issuer}/iam/v3/oauth/token"),
        "userinfo_endpoint": format!("{issuer}/iam/v3/oauth/userinfo"),
        "revocation_endpoint": format!("{issuer}/iam/v3/oauth/revoke"),
        "introspection_endpoint": format!("{issuer}/iam/v3/oauth/introspect"),
        "jwks_uri": format!("{issuer}/iam/v3/oauth/jwks"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "token_endpoint_auth_methods_supported": ["client_secret_post", "client_secret_basic", "none"],
        "code_challenge_methods_supported": ["S256"],
        "scopes_supported": [
            "openid",
            "profile",
            "email",
            "phone",
            "tenant",
            "organization",
            "offline_access"
        ],
        "subject_types_supported": ["public"]
    })
}

pub fn parse_relying_party_config(runtime_config: &Value) -> RelyingPartyConfig {
    runtime_config
        .pointer("/oauth/relyingParty")
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default()
}

/// OAuth client id a registration answers to: its declared
/// `runtimeConfig.oauth.relyingParty.clientId`, or the tenant application
/// `app_id` when the registration declares none (`IAM_OAUTH_SPEC.md` §4.2).
///
/// This value is the token's authorized party (`azp`) *and* the client the
/// authorization code / refresh grant is issued to, so the fallback lives in one
/// place instead of being re-derived per call site.
fn resolve_relying_party_client_id(config: &RelyingPartyConfig, app_id: &str) -> String {
    config
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(app_id)
        .to_owned()
}

pub async fn resolve_relying_party_client(
    pg: &PgPool,
    client_id: &str,
    tenant_hint: Option<&str>,
) -> Result<ResolvedRelyingParty, String> {
    // A registration may declare a brand-level `clientId` that differs from the
    // tenant application `app_id` (`birdcoder` for `sdkwork-birdcoder`). When
    // it does, `app_id` is no longer a valid OAuth client id for that row, so
    // both arms are evaluated against the same row set here instead of
    // accepting either spelling for one registration.
    let rows = if let Some(tenant_id) = tenant_hint.filter(|value| !value.is_empty()) {
        sqlx::query(
            "SELECT id, tenant_id, app_id, runtime_config_json, deploy_application_id \
             FROM iam_application_installation \
             WHERE tenant_id = $2 AND status = 'enabled' \
               AND ( \
                 (runtime_config_json #>> '{oauth,relyingParty,clientId}') = $1 \
                 OR ( \
                   COALESCE(runtime_config_json #>> '{oauth,relyingParty,clientId}', '') = '' \
                   AND app_id = $1 \
                 ) \
               ) \
             LIMIT 1",
        )
        .bind(client_id)
        .bind(tenant_id)
        .fetch_all(pg)
        .await
    } else {
        sqlx::query(
            "SELECT id, tenant_id, app_id, runtime_config_json, deploy_application_id \
             FROM iam_application_installation \
             WHERE status = 'enabled' \
               AND ( \
                 (runtime_config_json #>> '{oauth,relyingParty,clientId}') = $1 \
                 OR ( \
                   COALESCE(runtime_config_json #>> '{oauth,relyingParty,clientId}', '') = '' \
                   AND app_id = $1 \
                 ) \
               ) \
             LIMIT $2",
        )
        .bind(client_id)
        .bind(sdkwork_iam_bootstrap::limits::IAM_OAUTH_RELYING_PARTY_PROBE_LIMIT)
        .fetch_all(pg)
        .await
    }
    .map_err(|error| format!("load relying party client failed: {error}"))?;

    if rows.is_empty() {
        // Fallback: a client registered only on the installation credential table.
        // The credential row was historically write-only — the management surface
        // created it and nothing read it — so a client created there could never
        // complete an authorization. The credential is now a real registration:
        // redirect URIs, granted scopes, secret hash and trusted origins all live
        // on it. The runtime-config document stays the first authority so every
        // pre-existing installation keeps its exact behaviour.
        if let Some(resolved) = resolve_client_from_credential(pg, client_id, tenant_hint).await? {
            return Ok(resolved);
        }
        return Err("OAuth client_id is not registered or enabled".to_string());
    }
    if rows.len() > 1 && tenant_hint.is_none() {
        return Err(
            "OAuth tenant_id is required because client_id is not globally unique".to_string(),
        );
    }

    let row = &rows[0];
    let installation_id: String = row.get(0);
    let tenant_id: String = row.get(1);
    let app_id: String = row.get(2);
    let runtime_config = runtime_config_json_from_row(row, 3);
    let deploy_application_id: Option<String> = row.get(4);
    let deploy_application_id = deploy_application_id
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let config = parse_relying_party_config(&runtime_config);
    if !config.enabled {
        return Err("OAuth relying party is disabled for this application".to_string());
    }
    // A client on an unanchored installation cannot complete the session
    // exchange: the exchange reads the anchor to mint the session, and the
    // token would name no deployment. Refuse at resolution so the hosted
    // authorization page never issues a code for a login that must fail.
    ensure_relying_party_installation_anchored(
        &installation_id,
        client_id,
        deploy_application_id.as_deref(),
    )?;

    let resolved_client_id = resolve_relying_party_client_id(&config, &app_id);

    Ok(ResolvedRelyingParty {
        tenant_id,
        app_id,
        deploy_application_id,
        client_id: resolved_client_id,
        config,
    })
}

/// Splits an absolute URL into `(scheme, host, port)` with the host lowercased.
///
/// Returns `None` for anything that is not `scheme://authority...`, which keeps a
/// malformed redirect URI from being treated as an origin that matches nothing by
/// accident.
fn split_origin(url: &str) -> Option<(String, String, Option<u16>)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme.is_empty() {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    if authority.is_empty() {
        return None;
    }
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        // Bracketed IPv6 literal: `[::1]` or `[::1]:8080`.
        let (host, after) = rest.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(port) if !port.is_empty() => Some(port.parse::<u16>().ok()?),
            Some(_) => return None,
            None if after.is_empty() => None,
            None => return None,
        };
        (format!("[{host}]"), port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') => {
                let port = if port.is_empty() {
                    None
                } else {
                    Some(port.parse::<u16>().ok()?)
                };
                (host.to_owned(), port)
            }
            _ => (authority.to_owned(), None),
        }
    };
    if host.is_empty() {
        return None;
    }
    Some((scheme, host.to_ascii_lowercase(), port))
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "[::1]" | "localhost")
}

/// Whether a registered redirect URI's origin is on the client's trusted list.
///
/// An empty list means "not restricted" (the behaviour of every registration
/// written before the allow-list existed). Loopback origins match without their
/// port, mirroring the RFC 8252 rule already applied to the redirect URI itself:
/// a desktop client picks a fresh port on every launch.
fn origin_allowed(allowed: &[String], redirect_uri: &str) -> bool {
    if allowed.is_empty() {
        return true;
    }
    let Some((scheme, host, port)) = split_origin(redirect_uri) else {
        return false;
    };
    allowed.iter().any(|entry| {
        let Some((entry_scheme, entry_host, entry_port)) = split_origin(entry) else {
            return false;
        };
        if entry_scheme != scheme || entry_host != host {
            return false;
        }
        if entry_port == port {
            return true;
        }
        scheme == "http" && is_loopback_host(&host) && is_loopback_host(&entry_host)
    })
}

/// Resolves a client that exists only on the installation credential table.
///
/// The credential row carries everything the authorization server needs, so no
/// second document has to be synthesized: client id, Argon2id secret hash,
/// redirect URIs, granted scopes and trusted origins. Only `active` credentials
/// whose `client_status` is `enabled` resolve, and the owning installation must
/// itself be `enabled` and anchored to a deploy application.
async fn resolve_client_from_credential(
    pg: &PgPool,
    client_id: &str,
    tenant_hint: Option<&str>,
) -> Result<Option<ResolvedRelyingParty>, String> {
    let tenant_filter = tenant_hint
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("");
    let row = sqlx::query(
        "SELECT i.id, i.tenant_id, i.app_id, i.deploy_application_id, \
                c.secret_hash, c.redirect_uris_json, c.granted_scopes_json, c.allowed_origins_json \
         FROM iam_application_installation_credential c \
         JOIN iam_application_installation_environment e \
           ON e.id = c.installation_environment_id \
         JOIN iam_application_installation i ON i.id = e.installation_id \
         WHERE c.client_id = $1 AND c.credential_status = 'active' \
           AND c.client_status = 'enabled' AND e.deleted_at IS NULL \
           AND i.status = 'enabled' AND i.tenant_id = COALESCE(NULLIF($2, ''), i.tenant_id) \
         LIMIT 1",
    )
    .bind(client_id)
    .bind(tenant_filter)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load OAuth client from installation credential failed: {error}"))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let installation_id: String = row.get(0);
    let tenant_id: String = row.get(1);
    let app_id: String = row.get(2);
    let deploy_application_id: Option<String> = row.get(3);
    let deploy_application_id = deploy_application_id
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    ensure_relying_party_installation_anchored(
        &installation_id,
        client_id,
        deploy_application_id.as_deref(),
    )?;
    let secret_hash: String = row.get(4);
    let redirect_uris: Vec<String> = row
        .try_get::<sqlx::types::Json<Vec<String>>, _>(5)
        .map(|value| value.0)
        .unwrap_or_default();
    let allowed_scopes: Vec<String> = row
        .try_get::<sqlx::types::Json<Vec<String>>, _>(6)
        .map(|value| value.0)
        .unwrap_or_default();
    let allowed_origins: Vec<String> = row
        .try_get::<sqlx::types::Json<Vec<String>>, _>(7)
        .map(|value| value.0)
        .unwrap_or_default();
    let client_id = client_id.trim().to_owned();
    Ok(Some(ResolvedRelyingParty {
        tenant_id,
        app_id,
        deploy_application_id,
        client_id: client_id.clone(),
        config: RelyingPartyConfig {
            enabled: true,
            client_id: Some(client_id),
            redirect_uris,
            allowed_scopes,
            confidential: true,
            client_secret_hash: Some(secret_hash),
            allowed_origins,
        },
    }))
}

/// Refuses to resolve a relying party whose installation has no deploy anchor.
///
/// The session exchange mints a credential whose `app_id` is the installation's
/// deploy application (`APPLICATION_IDENTITY_SPEC.md` §4); a client on an
/// unanchored row can only produce a login that fails after the user has
/// approved it. Failing at resolution keeps the authorization page honest.
/// @param installation_id - installation that owns the client
/// @param client_id - OAuth client id the caller asked for
/// @param deploy_application_id - the installation's deploy anchor, when linked
/// @returns `Ok(())` when the installation is anchored
/// @throws when the installation has no deploy application link
fn ensure_relying_party_installation_anchored(
    installation_id: &str,
    client_id: &str,
    deploy_application_id: Option<&str>,
) -> Result<(), String> {
    if deploy_application_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_some()
    {
        return Ok(());
    }
    Err(format!(
        "OAuth client {client_id} is registered on installation {installation_id}, which is not \
         bound to a deploy application (安装未绑定部署应用); provision the installation with \
         deployApplicationId before starting the login"
    ))
}

pub fn validate_authorize_request(
    request: &AuthorizeRequest,
    client: &ResolvedRelyingParty,
) -> Result<Vec<String>, String> {
    if request.response_type != "code" {
        return Err("OAuth response_type must be code".to_string());
    }
    if !redirect_uri_allowed(&client.config.redirect_uris, &request.redirect_uri) {
        return Err("OAuth redirect_uri is not registered for this client".to_string());
    }
    // Trusted-origin allow-list. Empty means "no per-client restriction", so every
    // registration that predates the field keeps working; a non-empty list narrows
    // where a registered redirect URI may point.
    if !origin_allowed(&client.config.allowed_origins, &request.redirect_uri) {
        return Err(
            "OAuth redirect_uri origin is not trusted for this client (可信 Origin 不在白名单)"
                .to_string(),
        );
    }

    let scopes = normalize_scopes(&request.scope);
    if scopes.is_empty() || !scopes.iter().any(|scope| scope == "openid") {
        return Err("OAuth scope must include openid".to_string());
    }
    for scope in &scopes {
        if !scope_allowed(&client.config.allowed_scopes, scope) {
            return Err(format!(
                "OAuth scope {scope} is not allowed for this client"
            ));
        }
    }

    // PKCE (S256) is required for every client, public or confidential
    // (RFC 9700 §2.1.1): a confidential secret authenticates the client but
    // does not protect an intercepted authorization code.
    let challenge = request
        .code_challenge
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "OAuth code_challenge is required".to_string())?;
    let method = request.code_challenge_method.as_deref().unwrap_or("plain");
    if method != "S256" {
        return Err("OAuth code_challenge_method must be S256".to_string());
    }
    if challenge.len() < 43 {
        return Err("OAuth code_challenge is invalid".to_string());
    }

    let state = request
        .state
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "OAuth state is required".to_string())?;
    if state.len() > 512 {
        return Err("OAuth state is too long".to_string());
    }

    Ok(scopes)
}

pub async fn create_pending_authorization_state(
    pg: &PgPool,
    client: &ResolvedRelyingParty,
    request: &AuthorizeRequest,
    scopes: &[String],
) -> Result<(String, String), String> {
    let state_id = generate_opaque_token("oauth_state");
    let now = chrono::Utc::now();
    let expires_at = now + chrono::Duration::seconds(AUTHORIZATION_CODE_TTL_SECONDS);
    let requested_scopes_json = serde_json::to_string(scopes)
        .map_err(|error| format!("serialize scopes failed: {error}"))?;

    sqlx::query(
        "INSERT INTO iam_oauth_authorization_state (\
            id, uuid, tenant_id, organization_id, app_id, environment, provider_code, \
            integration_id, oauth_client_id, surface_id, surface_kind, flow_kind, state_hash, \
            nonce_hash, pkce_challenge, pkce_challenge_method, redirect_uri, redirect_uri_hash, \
            requested_scopes_json, return_path, status, expires_at, created_at\
         ) VALUES ($1, $2, $3, '0', $4, 'prod', $5, $6, $7, NULL, $8, 'authorization_code', \
                   $9, NULL, $10, $11, $12, $13, $14, $15, 'pending', $16, $17)",
    )
    .bind(&state_id)
    .bind(uuid::Uuid::now_v7().to_string())
    .bind(&client.tenant_id)
    .bind(&client.client_id)
    .bind(SDKWORK_OAUTH_PROVIDER_CODE)
    .bind(format!(
        "integration:{}:{}",
        client.tenant_id, SDKWORK_OAUTH_PROVIDER_CODE
    ))
    .bind(&client.client_id)
    .bind(classify_redirect_channel(&request.redirect_uri))
    .bind(request.state.as_deref().map(hash_value).unwrap_or_default())
    .bind(request.code_challenge.as_deref().unwrap_or(""))
    .bind(request.code_challenge_method.as_deref().unwrap_or("S256"))
    .bind(&request.redirect_uri)
    .bind(hash_value(&request.redirect_uri))
    .bind(&requested_scopes_json)
    .bind(build_return_path(request.state.as_deref()))
    .bind(expires_at.to_rfc3339())
    .bind(now.to_rfc3339())
    .execute(pg)
    .await
    .map_err(|error| format!("create oauth authorization state failed: {error}"))?;

    let login_url = format!(
        "{}/login?oauthAuthorizationStateId={}&client_id={}",
        oauth_login_base_url(),
        urlencoding::encode(&state_id),
        urlencoding::encode(&client.client_id)
    );
    Ok((state_id, login_url))
}

pub async fn complete_authorization_state(
    pg: &PgPool,
    authorization_state_id: &str,
    session: &IamAppContext,
) -> Result<AuthorizationCompletion, String> {
    // Resolve before taking locks. This rechecks that the client registration,
    // installation, and deploy anchor are still enabled at completion time.
    let client = sqlx::query_scalar::<_, String>(
        "SELECT app_id FROM iam_oauth_authorization_state WHERE id = $1 AND tenant_id = $2",
    )
    .bind(authorization_state_id)
    .bind(&session.tenant_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth authorization client failed: {error}"))?
    .ok_or_else(|| "OAuth authorization state was not found".to_string())?;
    let client = resolve_relying_party_client(pg, &client, Some(&session.tenant_id)).await?;

    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin oauth authorization completion failed: {error}"))?;
    // The row lock serializes concurrent completions before grant insertion, so
    // the losing request rolls back instead of creating an orphan grant.
    let row = sqlx::query(
        "SELECT tenant_id, app_id, redirect_uri, requested_scopes_json, pkce_challenge, \
                pkce_challenge_method, status, return_path, expires_at::timestamptz \
         FROM iam_oauth_authorization_state \
         WHERE id = $1 \
         FOR UPDATE",
    )
    .bind(authorization_state_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load oauth authorization state failed: {error}"))?
    .ok_or_else(|| "OAuth authorization state was not found".to_string())?;

    let tenant_id: String = row.get(0);
    let client_app_id: String = row.get(1);
    let redirect_uri: String = row.get(2);
    let status: String = row.get(6);
    let return_path: String = row.get(7);
    let expires_at: chrono::DateTime<chrono::Utc> = row.get(8);

    if status != "pending" {
        return Err("OAuth authorization state is no longer pending".to_string());
    }
    if expires_at <= chrono::Utc::now() {
        return Err("OAuth authorization state has expired".to_string());
    }
    if tenant_id != session.tenant_id || client_app_id != client.client_id {
        return Err(
            "OAuth authorization tenant or client does not match the authenticated session"
                .to_string(),
        );
    }
    let scopes_json: String = row.get(3);
    let scopes = parse_scope_json(&scopes_json);
    if scopes.is_empty()
        || !scopes.iter().any(|scope| scope == "openid")
        || scopes
            .iter()
            .any(|scope| !scope_allowed(&client.config.allowed_scopes, scope))
    {
        return Err("OAuth authorization scopes are no longer allowed for this client".to_string());
    }
    let organization_id = session
        .organization_id
        .clone()
        .unwrap_or_else(|| "0".to_string());
    let session_row = load_authorizing_session(
        &mut *tx,
        &client,
        &tenant_id,
        &organization_id,
        &session.user_id,
        &session.session_id,
        None,
        None,
    )
    .await?
    .ok_or_else(|| "OAuth authorization requires the same active IAM session".to_string())?;
    refresh_authorizing_session_authorization(pg, &mut tx, &session_row).await?;
    let context = iam_context_from_session_row(&session_row)?;
    let authorization_authz_epoch = session_row
        .try_get::<i64, _>("current_authz_epoch")
        .map_err(|error| format!("read oauth session authorization epoch failed: {error}"))?;
    let authorization_app_id = context.app_id.clone();
    let authorization_environment = environment_to_string(&context.environment).to_string();

    let authorization_code = generate_opaque_token("oauth_code");
    let code_hash = hash_value(&authorization_code);
    let now = chrono::Utc::now();
    let grant_id = generate_opaque_token("oauth_grant");
    sqlx::query(
        "INSERT INTO iam_oauth_grant (\
            id, uuid, tenant_id, organization_id, grant_owner_kind, user_id, provider_code, \
            integration_id, oauth_client_id, surface_id, flow_kind, authorized_scopes_json, \
            authorization_session_id, authorization_app_id, authorization_environment, \
            authorization_authz_epoch, \
            access_token_hash, refresh_token_hash, token_expires_at, refresh_token_expires_at, \
            issued_at, status, created_at, updated_at\
         ) VALUES ($1, $2, $3, $4, 'user', $5, $6, $7, $8, NULL, 'authorization_code', $9, \
                   $10, $11, $12, $13, NULL, NULL, NULL, NULL, $14, 'pending', $14, $14)",
    )
    .bind(&grant_id)
    .bind(uuid::Uuid::now_v7().to_string())
    .bind(&tenant_id)
    .bind(&organization_id)
    .bind(&session.user_id)
    .bind(SDKWORK_OAUTH_PROVIDER_CODE)
    .bind(format!(
        "integration:{}:{}",
        tenant_id, SDKWORK_OAUTH_PROVIDER_CODE
    ))
    .bind(&client_app_id)
    .bind(&scopes_json)
    .bind(&session.session_id)
    .bind(&authorization_app_id)
    .bind(&authorization_environment)
    .bind(authorization_authz_epoch)
    .bind(now.to_rfc3339())
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("create oauth grant failed: {error}"))?;

    let approved = sqlx::query(
        "UPDATE iam_oauth_authorization_state \
         SET status = 'approved', nonce_hash = $2, return_path = $3, consumed_at = NULL \
         WHERE id = $1 AND status = 'pending'",
    )
    .bind(authorization_state_id)
    .bind(&code_hash)
    .bind(compose_grant_return_path(&return_path, &grant_id))
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("approve oauth authorization state failed: {error}"))?;
    if approved.rows_affected() != 1 {
        return Err("OAuth authorization state is no longer pending".to_string());
    }
    tx.commit()
        .await
        .map_err(|error| format!("commit oauth authorization completion failed: {error}"))?;

    let code_separator = if redirect_uri.contains('?') { '&' } else { '?' };
    let mut redirect_url = format!(
        "{redirect_uri}{code_separator}code={}",
        urlencoding::encode(&authorization_code)
    );
    if let Some(state) = parse_oauth_state_from_return_path(&return_path) {
        redirect_url.push_str("&state=");
        redirect_url.push_str(&urlencoding::encode(&state));
    }

    Ok(AuthorizationCompletion {
        redirect_url,
        authorization_code,
    })
}

/// An authorization code that passed client, redirect, PKCE, expiry, and
/// grant validation. The code is still unconsumed at this point; callers
/// finish their token (or session) side effects and then consume the state.
pub struct ApprovedAuthorizationCode {
    pub state_id: String,
    pub grant_id: String,
    pub tenant_id: String,
    pub organization_id: String,
    pub user_id: String,
    pub session_id: String,
    pub app_id: String,
    pub environment: String,
    pub authz_epoch: i64,
    pub scopes_json: String,
}

async fn load_approved_authorization_code<'e, E>(
    executor: E,
    client: &ResolvedRelyingParty,
    code: &str,
    redirect_uri: &str,
    code_verifier: Option<&str>,
    client_secret: Option<&str>,
) -> Result<ApprovedAuthorizationCode, String>
where
    E: sqlx::Executor<'e, Database = Postgres>,
{
    if client.config.confidential {
        verify_client_secret(client, client_secret)?;
    }

    let code_hash = hash_value(code);
    let row = sqlx::query(
        "SELECT a.id, a.tenant_id, a.redirect_uri, a.pkce_challenge, a.pkce_challenge_method, \
                a.requested_scopes_json, a.return_path, g.id, g.user_id, g.organization_id, \
                g.authorization_session_id, g.authorization_app_id, g.authorization_environment, \
                g.authorization_authz_epoch \
         FROM iam_oauth_authorization_state a \
         JOIN iam_oauth_grant g ON g.id = split_part(a.return_path, 'grant:', 2) \
           AND g.tenant_id = a.tenant_id AND g.oauth_client_id = a.app_id \
           AND g.provider_code = a.provider_code \
         WHERE a.nonce_hash = $1 AND a.provider_code = $2 AND a.status = 'approved' \
           AND g.status = 'pending' AND a.expires_at::timestamptz > $3::timestamptz \
         FOR UPDATE OF a, g",
    )
    .bind(&code_hash)
    .bind(SDKWORK_OAUTH_PROVIDER_CODE)
    .bind(chrono::Utc::now())
    .fetch_optional(executor)
    .await
    .map_err(|error| format!("load oauth authorization code failed: {error}"))?
    .ok_or_else(|| "OAuth authorization code is invalid or expired".to_string())?;

    let state_id: String = row.get(0);
    let tenant_id: String = row.get(1);
    let stored_redirect_uri: String = row.get(2);
    let pkce_challenge: String = row.get(3);
    let pkce_method: String = row.get(4);
    let scopes_json: String = row.get(5);
    let scopes = normalized_grant_scopes(&scopes_json);
    if scopes.is_empty()
        || !scopes.iter().any(|scope| scope == "openid")
        || scopes
            .iter()
            .any(|scope| !scope_allowed(&client.config.allowed_scopes, scope))
    {
        return Err("OAuth authorization scopes are no longer allowed for this client".to_string());
    }
    let return_path: String = row.get(6);
    let grant_id: String = row.get(7);
    let user_id: String = row.get(8);
    let organization_id: String = row.get(9);
    let session_id: String = row.get(10);
    let app_id: String = row.get(11);
    let environment: String = row.get(12);
    let authz_epoch: i64 = row.get(13);
    let expected_grant_id = parse_grant_id_from_return_path(&return_path)
        .ok_or_else(|| "OAuth authorization grant reference is missing".to_string())?;

    if stored_redirect_uri != redirect_uri || expected_grant_id != grant_id {
        return Err("OAuth redirect_uri does not match the authorization request".to_string());
    }
    validate_pkce(code_verifier, &pkce_challenge, &pkce_method)?;
    if tenant_id != client.tenant_id {
        return Err("OAuth authorization code tenant does not match the client".to_string());
    }

    Ok(ApprovedAuthorizationCode {
        state_id,
        grant_id,
        tenant_id,
        organization_id,
        user_id,
        session_id,
        app_id,
        environment,
        authz_epoch,
        scopes_json,
    })
}

/// Loads only the IAM session that approved the grant. Application, environment,
/// organization and authorization epoch must still match that snapshot, and all
/// tenant/user/session liveness checks run again on every exchange and refresh.
async fn load_authorizing_session<'e, E>(
    executor: E,
    client: &ResolvedRelyingParty,
    tenant_id: &str,
    organization_id: &str,
    user_id: &str,
    session_id: &str,
    app_id: Option<&str>,
    environment: Option<&str>,
) -> Result<Option<sqlx::postgres::PgRow>, String>
where
    E: sqlx::Executor<'e, Database = Postgres>,
{
    client.deploy_application_id.as_deref().ok_or_else(|| {
        "OAuth client installation is not bound to a deploy application".to_string()
    })?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {IAM_SESSION_CONTEXT_SELECT} \
         FROM iam_session s \
         JOIN iam_user u ON u.id = s.user_id AND u.tenant_id = s.tenant_id \
         JOIN iam_tenant t ON t.id = s.tenant_id AND t.status = 'active' \
         JOIN iam_authz_epoch e ON e.id = 1 \
         WHERE s.id = $1 AND s.tenant_id = $2 AND s.user_id = $3 \
           AND s.organization_id = $4 AND s.principal_kind = 'user' \
           AND s.revoked_at IS NULL \
           AND (s.expires_at::timestamptz <= 'epoch'::timestamptz \
                OR s.expires_at::timestamptz > $5::timestamptz) \
           AND u.status = 'active' AND u.is_deleted = 0 \
           AND s.app_id = COALESCE($6, s.app_id) AND s.environment = COALESCE($7, s.environment) \
           AND (NULLIF($4, '0') IS NULL OR EXISTS ( \
             SELECT 1 FROM iam_organization o \
             JOIN iam_organization_membership m \
               ON m.tenant_id = o.tenant_id AND m.organization_id = o.id \
             WHERE o.tenant_id = s.tenant_id AND o.id = s.organization_id \
               AND o.status = 'active' AND o.is_deleted = 0 \
               AND m.user_id = s.user_id AND m.status = 'active' AND m.is_deleted = 0)) \
         FOR UPDATE OF s, e"
    )))
    .bind(session_id)
    .bind(tenant_id)
    .bind(user_id)
    .bind(organization_id)
    .bind(chrono::Utc::now().to_rfc3339())
    .bind(app_id)
    .bind(environment)
    .fetch_optional(executor)
    .await
    .map_err(|error| format!("load oauth authorizing session failed: {error}"))
}

/// Completion may observe a legacy/null or stale user-session snapshot (new
/// sessions historically inserted no epoch). Resolve authoritative scopes and
/// advance that exact session under its existing row lock before anchoring the
/// grant. Exchange/refresh never widen authority this way; they fail closed.
async fn refresh_authorizing_session_authorization(
    pg: &PgPool,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: &sqlx::postgres::PgRow,
) -> Result<(), String> {
    let session_epoch = row
        .try_get::<Option<i64>, _>("session_authz_epoch")
        .map_err(|error| format!("read oauth session authorization epoch failed: {error}"))?;
    let current_epoch = row
        .try_get::<i64, _>("current_authz_epoch")
        .map_err(|error| format!("read current authorization epoch failed: {error}"))?;
    if session_epoch == Some(current_epoch) {
        return Ok(());
    }
    let tenant_id: String = row.get(1);
    let organization_id: Option<String> = row.get(2);
    let user_id: String = row.get(4);
    let session_id: String = row.get(0);
    let (data_scope, permission_scope) = sdkwork_iam_bootstrap::resolve_session_scopes(
        pg,
        &tenant_id,
        &user_id,
        organization_id.as_deref(),
    )
    .await
    .map_err(|error| format!("resolve oauth session authorization failed: {error}"))?;
    let refreshed = sqlx::query(
        "UPDATE iam_session \
         SET data_scope_json = $2, permission_scope_json = $3, authz_epoch = $4, \
             updated_at = CURRENT_TIMESTAMP \
         WHERE id = $1 AND authz_epoch IS NOT DISTINCT FROM $5",
    )
    .bind(&session_id)
    .bind(sqlx::types::Json(&data_scope))
    .bind(sqlx::types::Json(&permission_scope))
    .bind(current_epoch)
    .bind(session_epoch)
    .execute(&mut **tx)
    .await
    .map_err(|error| format!("refresh oauth session authorization failed: {error}"))?;
    if refreshed.rows_affected() != 1 {
        return Err("OAuth session authorization changed during completion".to_string());
    }
    Ok(())
}

fn ensure_authorizing_session_authorization_current(
    row: &sqlx::postgres::PgRow,
    granted_epoch: i64,
) -> Result<(), String> {
    let session_epoch = row
        .try_get::<Option<i64>, _>("session_authz_epoch")
        .map_err(|error| format!("read oauth session authorization epoch failed: {error}"))?;
    let current_epoch = row
        .try_get::<i64, _>("current_authz_epoch")
        .map_err(|error| format!("read current authorization epoch failed: {error}"))?;
    if session_epoch != Some(granted_epoch) || session_epoch != Some(current_epoch) {
        return Err("OAuth session authorization is no longer current".to_string());
    }
    Ok(())
}

async fn consume_authorization_code_state<'e, E>(executor: E, state_id: &str) -> Result<(), String>
where
    E: sqlx::Executor<'e, Database = Postgres>,
{
    let consumed = sqlx::query(
        "UPDATE iam_oauth_authorization_state \
         SET status = 'consumed', consumed_at = $2 \
         WHERE id = $1 AND status = 'approved'",
    )
    .bind(state_id)
    .bind(chrono::Utc::now().to_rfc3339())
    .execute(executor)
    .await
    .map_err(|error| format!("finalize oauth authorization code failed: {error}"))?;
    if consumed.rows_affected() != 1 {
        return Err("OAuth authorization code was already used".to_string());
    }
    Ok(())
}

/// User context carried out of a redeemed desktop authorization code so the
/// app-api plane can bootstrap a standard dual-token IAM session.
pub struct RedeemedAuthorizationContext {
    pub tenant_id: String,
    pub organization_id: String,
    pub user_id: String,
    /// Deploy application anchor the issued session is bound to.
    pub app_id: String,
    pub scopes: Vec<String>,
}

/// Redeems an approved authorization code for a first-party application
/// session instead of OAuth bearer tokens. Browser, desktop, and native mobile
/// clients share this single exchange; the code proves possession with the PKCE
/// code_verifier (public clients) or the client secret (confidential clients)
/// and is consumed exactly once. The code remains bound to its exact client and
/// redirect URI, so a surface that presents another redirect cannot redeem it.
pub async fn redeem_authorization_code_session_context(
    pg: &PgPool,
    client: &ResolvedRelyingParty,
    code: &str,
    redirect_uri: &str,
    code_verifier: Option<&str>,
    client_secret: Option<&str>,
) -> Result<RedeemedAuthorizationContext, String> {
    // The session this code becomes is bound to the installation's deploy
    // application anchor; a registration whose installation is not linked cannot
    // name one, so the redemption fails closed instead of issuing an IAM app id.
    let deploy_application_id = client.deploy_application_id.clone().ok_or_else(|| {
        "installation is not bound to a deploy application (安装未绑定部署应用): the OAuth client's \
         installation has no deployApplicationId; provision it with deployApplicationId before \
         issuing a session"
            .to_string()
    })?;
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin oauth code redemption failed: {error}"))?;
    let approved = load_approved_authorization_code(
        &mut *tx,
        client,
        code,
        redirect_uri,
        code_verifier,
        client_secret,
    )
    .await?;
    let session_row = load_authorizing_session(
        &mut *tx,
        client,
        &approved.tenant_id,
        &approved.organization_id,
        &approved.user_id,
        &approved.session_id,
        Some(&approved.app_id),
        Some(&approved.environment),
    )
    .await?
    .ok_or_else(|| "OAuth authorization session is no longer active or current".to_string())?;
    ensure_authorizing_session_authorization_current(&session_row, approved.authz_epoch)?;
    iam_context_from_session_row(&session_row)?;

    // Code consumption and grant activation commit together. The subsequent
    // IAM session mint is outside this adapter; a crash there can still consume
    // a desktop code, but cannot burn a code without persisting its grant state.
    consume_authorization_code_state(&mut *tx, &approved.state_id).await?;
    let issued_at = chrono::Utc::now().to_rfc3339();
    let activated = sqlx::query(
        "UPDATE iam_oauth_grant \
         SET status = 'active', issued_at = $2, updated_at = $2 \
         WHERE id = $1 AND status = 'pending'",
    )
    .bind(&approved.grant_id)
    .bind(issued_at)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("activate oauth grant failed: {error}"))?;
    if activated.rows_affected() != 1 {
        return Err("OAuth authorization grant is no longer pending".to_string());
    }
    tx.commit()
        .await
        .map_err(|error| format!("commit oauth code redemption failed: {error}"))?;

    Ok(RedeemedAuthorizationContext {
        tenant_id: approved.tenant_id,
        organization_id: approved.organization_id,
        user_id: approved.user_id,
        app_id: deploy_application_id,
        scopes: parse_scope_json(&approved.scopes_json),
    })
}

pub async fn exchange_authorization_code(
    pg: &PgPool,
    client: &ResolvedRelyingParty,
    code: &str,
    redirect_uri: &str,
    code_verifier: Option<&str>,
    client_secret: Option<&str>,
) -> Result<Value, String> {
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin oauth code exchange failed: {error}"))?;
    // RFC 6749 §4.4.1 / RFC 9700: if an authorization code is used more
    // than once, deny the request and revoke every token previously issued
    // based on that code. Confidential clients prove their secret first so
    // an unauthenticated caller cannot trigger revocation with a leaked code.
    if client.config.confidential {
        verify_client_secret(client, client_secret)?;
    }
    let reused_grant = sqlx::query(
        "SELECT a.return_path, g.tenant_id, g.user_id, g.oauth_client_id \
         FROM iam_oauth_authorization_state a \
         JOIN iam_oauth_grant g ON g.id = split_part(a.return_path, 'grant:', 2) \
           AND g.tenant_id = a.tenant_id AND g.oauth_client_id = a.app_id \
           AND g.provider_code = a.provider_code \
         WHERE a.nonce_hash = $1 AND a.provider_code = $2 AND a.status = 'consumed' \
         FOR UPDATE OF a, g",
    )
    .bind(hash_value(code))
    .bind(SDKWORK_OAUTH_PROVIDER_CODE)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("check oauth authorization code reuse failed: {error}"))?;
    if let Some(reused) = reused_grant {
        let return_path: String = reused.get(0);
        if let Some(grant_id) = parse_grant_id_from_return_path(&return_path) {
            let tenant_id: String = reused.get(1);
            let user_id: String = reused.get(2);
            let oauth_client_id: String = reused.get(3);
            revoke_refresh_reuse_grant(tx, &grant_id, &tenant_id, &user_id, &oauth_client_id)
                .await?;
            return Err("OAuth authorization code was already used".to_string());
        }
        tx.rollback()
            .await
            .map_err(|error| format!("rollback reused oauth code check failed: {error}"))?;
        return Err("OAuth authorization code was already used".to_string());
    }
    let approved = load_approved_authorization_code(
        &mut *tx,
        client,
        code,
        redirect_uri,
        code_verifier,
        client_secret,
    )
    .await?;
    let grant_id = approved.grant_id.clone();
    let scopes_json = approved.scopes_json.clone();
    let session_row = load_authorizing_session(
        &mut *tx,
        client,
        &approved.tenant_id,
        &approved.organization_id,
        &approved.user_id,
        &approved.session_id,
        Some(&approved.app_id),
        Some(&approved.environment),
    )
    .await?
    .ok_or_else(|| {
        "OAuth authorization code cannot be exchanged without its active IAM session".to_string()
    })?;
    ensure_authorizing_session_authorization_current(&session_row, approved.authz_epoch)?;
    let context = iam_context_from_session_row(&session_row)?;

    let access_token =
        sign_oauth_access_token(pg, &context, &client.client_id, &scopes_json).await?;
    let refresh_token = generate_opaque_token("oauth_refresh");
    let refresh_hash = hash_value(&refresh_token);
    let access_hash = hash_value(&access_token);
    let now = chrono::Utc::now();
    let access_expires = now + chrono::Duration::seconds(OAUTH_ACCESS_TOKEN_TTL_SECONDS);
    let refresh_expires = now + chrono::Duration::seconds(OAUTH_REFRESH_TOKEN_TTL_SECONDS);

    // Consumption and token persistence are one transaction. A signing or
    // persistence failure rolls the code back to approved for a safe retry.
    consume_authorization_code_state(&mut *tx, &approved.state_id).await?;
    let updated = sqlx::query(
        "UPDATE iam_oauth_grant \
         SET access_token_hash = $2, refresh_token_hash = $3, token_expires_at = $4, \
             refresh_token_expires_at = $5, issued_at = $6, status = 'active', updated_at = $6 \
         WHERE id = $1 AND status = 'pending'",
    )
    .bind(&grant_id)
    .bind(&access_hash)
    .bind(&refresh_hash)
    .bind(access_expires.to_rfc3339())
    .bind(refresh_expires.to_rfc3339())
    .bind(now.to_rfc3339())
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("update oauth grant tokens failed: {error}"))?;
    if updated.rows_affected() != 1 {
        return Err("OAuth authorization grant is no longer pending".to_string());
    }
    tx.commit()
        .await
        .map_err(|error| format!("commit oauth code exchange failed: {error}"))?;

    Ok(json!({
        "access_token": access_token,
        "token_type": "Bearer",
        "expires_in": OAUTH_ACCESS_TOKEN_TTL_SECONDS,
        "refresh_token": refresh_token,
        "scope": parse_scope_json(&scopes_json).join(" "),
    }))
}

pub async fn exchange_refresh_token(
    pg: &PgPool,
    client: &ResolvedRelyingParty,
    refresh_token: &str,
    client_secret: Option<&str>,
) -> Result<Value, String> {
    if client.config.confidential {
        verify_client_secret(client, client_secret)?;
    }

    let refresh_hash = hash_value(refresh_token);
    let now = chrono::Utc::now();
    let now_rfc3339 = now.to_rfc3339();

    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin oauth refresh transaction failed: {error}"))?;

    let row = sqlx::query(
        "SELECT id, tenant_id, organization_id, user_id, oauth_client_id, authorized_scopes_json, \
                refresh_token_expires_at, status, authorization_session_id, authorization_app_id, \
                authorization_environment, authorization_authz_epoch \
         FROM iam_oauth_grant \
         WHERE refresh_token_hash = $1 AND provider_code = $2 \
         FOR UPDATE \
         LIMIT 1",
    )
    .bind(&refresh_hash)
    .bind(SDKWORK_OAUTH_PROVIDER_CODE)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load oauth refresh grant failed: {error}"))?;

    let Some(row) = row else {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback missing oauth refresh grant failed: {error}"))?;
        return Err("OAuth refresh token is invalid".to_string());
    };

    let grant_id: String = row.get(0);
    let tenant_id: String = row.get(1);
    let organization_id: String = row.get(2);
    let user_id: String = row.get(3);
    let oauth_client_id: String = row.get(4);
    let scopes_json: String = row.get(5);
    let refresh_expires_at: Option<String> = row.get(6);
    let status: String = row.get(7);
    let session_id: String = row.get(8);
    let app_id: String = row.get(9);
    let environment: String = row.get(10);
    let authz_epoch: Option<i64> = row.get(11);

    if status != "active" {
        revoke_refresh_reuse_grant(tx, &grant_id, &tenant_id, &user_id, &oauth_client_id).await?;
        return Err("OAuth refresh token reuse detected".to_string());
    }
    if oauth_client_id != client.client_id {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback oauth refresh client mismatch failed: {error}"))?;
        return Err("OAuth refresh token client mismatch".to_string());
    }
    let scopes = normalized_grant_scopes(&scopes_json);
    if scopes.is_empty()
        || !scopes.iter().any(|scope| scope == "openid")
        || scopes
            .iter()
            .any(|scope| !scope_allowed(&client.config.allowed_scopes, scope))
    {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback oauth refresh scope mismatch failed: {error}"))?;
        return Err("OAuth refresh scopes are no longer allowed for this client".to_string());
    }
    if refresh_expires_at
        .as_ref()
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
        .is_some_and(|value| value <= now)
    {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback expired oauth refresh grant failed: {error}"))?;
        return Err("OAuth refresh token has expired".to_string());
    }

    let session_row = load_authorizing_session(
        &mut *tx,
        client,
        &tenant_id,
        &organization_id,
        &user_id,
        &session_id,
        Some(&app_id),
        Some(&environment),
    )
    .await?
    .ok_or_else(|| {
        "OAuth refresh token cannot be exchanged without its active IAM session".to_string()
    })?;
    ensure_authorizing_session_authorization_current(
        &session_row,
        authz_epoch.ok_or_else(|| "OAuth grant has no authorization epoch".to_string())?,
    )?;

    let context = iam_context_from_session_row(&session_row)?;
    let access_token =
        sign_oauth_access_token(pg, &context, &client.client_id, &scopes_json).await?;
    let next_refresh_token = generate_opaque_token("oauth_refresh");
    let access_hash = hash_value(&access_token);
    let next_refresh_hash = hash_value(&next_refresh_token);
    let access_expires = now + chrono::Duration::seconds(OAUTH_ACCESS_TOKEN_TTL_SECONDS);
    let refresh_expires = now + chrono::Duration::seconds(OAUTH_REFRESH_TOKEN_TTL_SECONDS);

    let rotated = sqlx::query(
        "UPDATE iam_oauth_grant \
         SET access_token_hash = $2, refresh_token_hash = $3, token_expires_at = $4, \
             refresh_token_expires_at = $5, last_refreshed_at = $6, updated_at = $6 \
         WHERE id = $1 AND status = 'active' AND refresh_token_hash = $7",
    )
    .bind(&grant_id)
    .bind(&access_hash)
    .bind(&next_refresh_hash)
    .bind(access_expires.to_rfc3339())
    .bind(refresh_expires.to_rfc3339())
    .bind(now_rfc3339.clone())
    .bind(&refresh_hash)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("rotate oauth refresh token failed: {error}"))?;
    if rotated.rows_affected() != 1 {
        revoke_refresh_reuse_grant(tx, &grant_id, &tenant_id, &user_id, &oauth_client_id).await?;
        return Err("OAuth refresh token reuse detected".to_string());
    }

    tx.commit()
        .await
        .map_err(|error| format!("commit oauth refresh transaction failed: {error}"))?;

    Ok(json!({
        "access_token": access_token,
        "token_type": "Bearer",
        "expires_in": OAUTH_ACCESS_TOKEN_TTL_SECONDS,
        "refresh_token": next_refresh_token,
        "scope": parse_scope_json(&scopes_json).join(" "),
    }))
}

pub async fn load_oauth_bearer_scopes(pg: &PgPool, bearer_token: &str) -> Vec<String> {
    let token = strip_optional_bearer_prefix(bearer_token);
    if token.is_empty() {
        return Vec::new();
    }
    load_active_access_token_grant(pg, &hash_value(token))
        .await
        .ok()
        .flatten()
        .map(|(_, scopes)| parse_scope_json(&scopes))
        .unwrap_or_default()
}

pub async fn build_userinfo_claims(
    pg: &PgPool,
    context: &IamAppContext,
    scopes: &[String],
) -> Result<Value, String> {
    let user_row = sqlx::query(
        "SELECT id, email, phone, display_name, avatar_resource_snapshot \
         FROM iam_user \
         WHERE id = $1 AND tenant_id = $2 AND status = 'active' AND is_deleted = 0 \
         LIMIT 1",
    )
    .bind(&context.user_id)
    .bind(&context.tenant_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth userinfo user failed: {error}"))?
    .ok_or_else(|| "OAuth userinfo subject was not found".to_string())?;

    let mut claims = json!({
        "sub": context.user_id,
    });
    if scopes.iter().any(|scope| scope == "profile") {
        claims["name"] = json!(user_row.get::<Option<String>, _>(3));
        claims["picture"] = json!(user_row.get::<Option<String>, _>(4));
    }
    if scopes.iter().any(|scope| scope == "email") {
        claims["email"] = json!(user_row.get::<Option<String>, _>(1));
    }
    if scopes.iter().any(|scope| scope == "phone") {
        claims["phone_number"] = json!(user_row.get::<Option<String>, _>(2));
    }
    if scopes.iter().any(|scope| scope == "tenant") {
        claims["tenant_id"] = json!(context.tenant_id);
    }
    if scopes.iter().any(|scope| scope == "organization") {
        claims["organization_id"] = json!(context.organization_id);
    }
    Ok(claims)
}

pub async fn build_oauth_jwks_document(pg: &PgPool) -> Value {
    sdkwork_iam_bootstrap::list_postgres_oauth_jwks_document(pg)
        .await
        .unwrap_or_else(|_| build_oauth_jwks_document_empty())
}

pub fn build_oauth_jwks_document_empty() -> Value {
    json!({ "keys": [] })
}

/// Revokes only the grant whose refresh token was reused. Other clients' and
/// other sessions' grants remain valid; reuse is not proof of user-wide theft.
async fn revoke_refresh_reuse_grant(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    grant_id: &str,
    tenant_id: &str,
    user_id: &str,
    oauth_client_id: &str,
) -> Result<(), String> {
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "UPDATE iam_oauth_grant \
         SET status = 'revoked', revoked_at = $2, updated_at = $2 \
         WHERE id = $1 AND tenant_id = $3 AND user_id = $4 AND oauth_client_id = $5 \
           AND provider_code = $6 AND status <> 'revoked'",
    )
    .bind(grant_id)
    .bind(&now)
    .bind(tenant_id)
    .bind(user_id)
    .bind(oauth_client_id)
    .bind(SDKWORK_OAUTH_PROVIDER_CODE)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("revoke reused oauth refresh grant failed: {error}"))?;
    tx.commit()
        .await
        .map_err(|error| format!("commit reused oauth refresh grant revocation failed: {error}"))
}

pub async fn revoke_oauth_token(
    pg: &PgPool,
    token: &str,
    client_id: Option<&str>,
    tenant_hint: Option<&str>,
    client_secret: Option<&str>,
) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("token is required".to_string());
    }

    let client_app_id = if let Some(client_id) = client_id.filter(|value| !value.is_empty()) {
        let client = resolve_relying_party_client(pg, client_id, tenant_hint).await?;
        if client.config.confidential {
            verify_client_secret(&client, client_secret)?;
        }
        Some(client.client_id)
    } else {
        None
    };

    let token_hash = hash_value(token);
    sqlx::query(
        "UPDATE iam_oauth_grant \
         SET status = 'revoked', updated_at = $2 \
         WHERE (access_token_hash = $1 OR refresh_token_hash = $1) AND status = 'active' \
           AND ($3::text IS NULL OR oauth_client_id = $3)",
    )
    .bind(&token_hash)
    .bind(chrono::Utc::now().to_rfc3339())
    .bind(&client_app_id)
    .execute(pg)
    .await
    .map_err(|error| format!("revoke oauth token failed: {error}"))?;

    Ok(())
}

pub async fn introspect_oauth_token(
    pg: &PgPool,
    token: &str,
    client_id: Option<&str>,
    tenant_hint: Option<&str>,
    client_secret: Option<&str>,
) -> Result<Value, String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("token is required".to_string());
    }

    if let Some(client_id) = client_id.filter(|value| !value.is_empty()) {
        let client = resolve_relying_party_client(pg, client_id, tenant_hint).await?;
        if client.config.confidential {
            verify_client_secret(&client, client_secret)?;
        }
    }

    if let Some(context) =
        crate::iam_session::resolve_iam_app_context_from_oauth_bearer(pg, token).await
    {
        let Some((token_client_id, granted_scopes)) =
            load_active_access_token_grant(pg, &hash_value(token))
                .await
                .ok()
                .flatten()
        else {
            return Ok(json!({ "active": false }));
        };
        return Ok(json!({
            "active": true,
            "sub": context.user_id,
            "client_id": token_client_id,
            "token_type": "Bearer",
            "scope": parse_scope_json(&granted_scopes).join(" "),
            "tenant_id": context.tenant_id,
        }));
    }

    let token_hash = hash_value(token);
    let row = sqlx::query(
        "SELECT user_id, oauth_client_id, authorized_scopes_json, refresh_token_expires_at, status \
         FROM iam_oauth_grant \
         WHERE refresh_token_hash = $1 \
         LIMIT 1",
    )
    .bind(&token_hash)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("introspect oauth token failed: {error}"))?;

    if let Some(row) = row {
        let status: String = row.get(4);
        let refresh_expires_at: Option<String> = row.get(3);
        let active = status == "active"
            && refresh_expires_at
                .as_ref()
                .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
                .is_some_and(|value| value > chrono::Utc::now());
        if active {
            return Ok(json!({
                "active": true,
                "sub": row.get::<String, _>(0),
                "client_id": row.get::<String, _>(1),
                "token_type": "refresh_token",
                "scope": row.get::<String, _>(2),
            }));
        }
    }

    Ok(json!({ "active": false }))
}

fn redirect_uri_allowed(registered: &[String], candidate: &str) -> bool {
    registered
        .iter()
        .any(|value| redirect_uris_match(value, candidate))
}

/// Registered redirect URI an authorization error must be returned through.
///
/// RFC 6749 section 4.1.2.1: once the client and its redirect URI are
/// trusted, an authorization error is delivered to that URI with `error` and
/// the request `state` instead of as a local document. An unregistered or
/// missing redirect URI has no trusted destination, so the caller keeps the
/// local error response.
pub fn authorize_error_redirect_target(
    request: &AuthorizeRequest,
    client: &ResolvedRelyingParty,
) -> Option<String> {
    let candidate = request.redirect_uri.trim();
    if candidate.is_empty() || !redirect_uri_allowed(&client.config.redirect_uris, candidate) {
        return None;
    }
    Some(candidate.to_owned())
}

fn redirect_uris_match(expected: &str, actual: &str) -> bool {
    let expected = expected.trim();
    let actual = actual.trim();
    if expected == actual {
        return true;
    }
    // RFC 8252 section 7.3: the loopback interface redirect URI may vary its
    // port on every launch, so registered loopback redirects match on
    // scheme + host + path + query while the port is ignored.
    match (
        parse_loopback_redirect_uri(expected),
        parse_loopback_redirect_uri(actual),
    ) {
        (Some(expected_loopback), Some(actual_loopback)) => expected_loopback == actual_loopback,
        _ => false,
    }
}

/// Normalized descriptor of an RFC 8252 loopback redirect URI
/// (`http://127.0.0.1:<port>/path` or `http://[::1]:<port>/path`) with the
/// ephemeral port erased. Returns `None` for every other shape.
fn parse_loopback_redirect_uri(uri: &str) -> Option<(String, String, String)> {
    let (scheme, rest) = uri.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let (authority, path_and_query) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let host_part = authority.rsplit('@').next().unwrap_or(authority);
    let host = match host_part.rsplit_once(':') {
        // Bare IPv6 without brackets never carries a port, so treat the whole
        // segment as the host.
        Some((host, _port)) if host.starts_with('[') => host.to_string(),
        Some((host, _port)) if host.contains(':') => host_part.to_string(),
        Some((host, _port)) => host.to_string(),
        None => host_part.to_string(),
    };
    let normalized_host = host.trim().to_ascii_lowercase();
    let is_loopback = normalized_host == "127.0.0.1" || normalized_host == "[::1]";
    if !is_loopback {
        return None;
    }
    let path = path_and_query
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .trim_end_matches('/')
        .to_string();
    let query = path_and_query
        .split_once('?')
        .map(|(_, query)| query.split('#').next().unwrap_or_default().to_string())
        .unwrap_or_default();
    Some((normalized_host, path, query))
}

/// Redirect channel the redirect URI hands the flow back to: `native` for
/// custom private-use scheme deeplinks and RFC 8252 loopback redirects, `web`
/// for ordinary browser redirects.
pub fn classify_redirect_channel(redirect_uri: &str) -> &'static str {
    let uri = redirect_uri.trim();
    if uri.is_empty() {
        return "web";
    }
    let Some((scheme, _)) = uri.split_once("://") else {
        return "web";
    };
    if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
        if parse_loopback_redirect_uri(uri).is_some() {
            return "native";
        }
        return "web";
    }
    "native"
}

/// Validates that the app surface declared on a session exchange may use the
/// supplied redirect URI.
///
/// The surface is a client hint checked against the server-authoritative
/// redirect URI; it never weakens the authorization code's binding to its
/// exact registered redirect URI, client, user, and PKCE verifier. Browser
/// surfaces (`web`, `h5`) accept HTTP(S) redirect URIs; native surfaces
/// (`desktop`, `ios`, `android`) accept custom-scheme, RFC 8252 loopback, and
/// HTTPS universal/app-link redirect URIs. Omitting `surface` infers the
/// channel for older clients.
pub fn validate_session_exchange_surface(
    surface: Option<&str>,
    redirect_uri: &str,
) -> Result<(), String> {
    let uri = redirect_uri.trim();
    if uri.is_empty() {
        return Err("OAuth redirectUri is required".to_string());
    }
    let Some((scheme, _)) = uri.split_once("://") else {
        return Err("OAuth redirectUri must be an absolute URI".to_string());
    };
    let is_http = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    let is_https = scheme.eq_ignore_ascii_case("https");
    let is_loopback = parse_loopback_redirect_uri(uri).is_some();
    let Some(requested) = surface.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    match requested.to_ascii_lowercase().as_str() {
        "web" | "h5" => {
            if is_http {
                Ok(())
            } else {
                Err("OAuth web surfaces require an HTTP(S) redirectUri".to_string())
            }
        }
        "desktop" | "ios" | "android" => {
            if !is_http || is_loopback || is_https {
                Ok(())
            } else {
                Err(
                    "OAuth native surfaces require a custom-scheme, loopback, or HTTPS redirectUri"
                        .to_string(),
                )
            }
        }
        _ => Err(format!(
            "OAuth surface is not supported for session exchange: {requested}"
        )),
    }
}

fn scope_allowed(allowed: &[String], scope: &str) -> bool {
    // An empty allow-list is a misregistration (the write path already
    // requires a non-empty list containing openid), never an allow-all.
    allowed.iter().any(|candidate| candidate == scope)
}

fn normalize_scopes(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect()
}

fn verify_client_secret(
    client: &ResolvedRelyingParty,
    provided: Option<&str>,
) -> Result<(), String> {
    let Some(expected_hash) = client
        .config
        .client_secret_hash
        .as_deref()
        .filter(|value| !value.is_empty())
    else {
        return Err("OAuth client_secret is required for confidential clients".to_string());
    };
    let provided = provided
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "OAuth client_secret is required".to_string())?;
    let parsed = PasswordHash::new(expected_hash)
        .map_err(|_| "OAuth client_secret hash is invalid".to_string())?;
    Argon2::default()
        .verify_password(provided.as_bytes(), &parsed)
        .map_err(|_| "OAuth client_secret is invalid".to_string())
}

fn runtime_config_json_from_row(row: &sqlx::postgres::PgRow, index: usize) -> Value {
    if let Ok(sqlx::types::Json(value)) = row.try_get::<sqlx::types::Json<Value>, _>(index) {
        return value;
    }
    if let Ok(text) = row.try_get::<String, _>(index) {
        return serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    }
    json!({})
}

fn validate_pkce(code_verifier: Option<&str>, challenge: &str, method: &str) -> Result<(), String> {
    let verifier = code_verifier
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "OAuth code_verifier is required".to_string())?;
    // RFC 7636 section 4.1: a code verifier is 43-128 characters from the
    // unreserved set. Rejecting malformed verifiers keeps clients honest and
    // bounds the work done on this unauthenticated endpoint.
    if !is_valid_pkce_verifier(verifier) {
        return Err("OAuth code_verifier is invalid".to_string());
    }
    let expected = if method == "S256" {
        let digest = Sha256::digest(verifier.as_bytes());
        URL_SAFE_NO_PAD.encode(digest)
    } else {
        verifier.to_string()
    };
    if expected != challenge {
        return Err("OAuth PKCE verification failed".to_string());
    }
    Ok(())
}

/// RFC 7636 section 4.1 code_verifier syntax.
fn is_valid_pkce_verifier(verifier: &str) -> bool {
    (43..=128).contains(&verifier.len())
        && verifier
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~'))
}

fn parse_grant_id_from_return_path(return_path: &str) -> Option<String> {
    return_path
        .split('|')
        .find_map(|segment| segment.strip_prefix("grant:").map(str::to_string))
        .filter(|value| !value.is_empty())
}

fn build_return_path(oauth_state: Option<&str>) -> String {
    match oauth_state.filter(|value| !value.is_empty()) {
        Some(state) => format!("state:{state}"),
        None => String::new(),
    }
}

fn compose_grant_return_path(existing: &str, grant_id: &str) -> String {
    if existing.is_empty() {
        format!("grant:{grant_id}")
    } else {
        format!("{existing}|grant:{grant_id}")
    }
}

fn parse_oauth_state_from_return_path(return_path: &str) -> Option<String> {
    return_path
        .split('|')
        .find_map(|segment| segment.strip_prefix("state:").map(str::to_string))
        .filter(|value| !value.is_empty())
}

async fn sign_oauth_access_token(
    pg: &PgPool,
    context: &IamAppContext,
    client_id: &str,
    scopes_json: &str,
) -> Result<String, String> {
    let token = sign_oauth_access_token_payload(pg, context, client_id, scopes_json).await?;
    // IAM_SPEC §5.2 issuer-side assertion: an OAuth access token is also a
    // bearer credential rendered into the entrypoint header block.
    crate::access_token_issue::ensure_entrypoint_token_budget(&token)?;
    Ok(token)
}

/// Claims of one OAuth access token.
///
/// `client_id` is the OAuth client id of the installation credential the token is
/// issued to (`ResolvedRelyingParty::client_id`: the registration's declared
/// `runtimeConfig.oauth.relyingParty.clientId`, or its tenant application
/// `app_id` when none is declared). `APPLICATION_IDENTITY_SPEC.md` §4 requires it
/// as `azp` — the authorized party — so the client credential stays a claim of
/// its own instead of being inferred from the deployment identity. `app_id` is
/// still the installation's deploy application anchor (§2), never the client id.
fn build_oauth_access_token_payload(
    context: &IamAppContext,
    client_id: &str,
    scopes_json: &str,
    issued_at: i64,
    expires_at: i64,
) -> Value {
    let scopes = normalized_grant_scopes(scopes_json);
    json!({
        "app_id": context.app_id,
        "aud": client_id,
        "auth_level": auth_level_to_string(&context.auth_level),
        "azp": client_id,
        "deployment_mode": deployment_mode_to_string(&context.deployment_mode),
        "environment": environment_to_string(&context.environment),
        "exp": expires_at,
        "iat": issued_at,
        "iss": oauth_issuer_base_url(),
        "login_scope": login_scope_to_string(&context.login_scope),
        "organization_id": context.organization_id.clone().unwrap_or_else(|| "0".to_string()),
        "scope": scopes.join(" "),
        "session_id": context.session_id,
        "sub": context.user_id,
        "tenant_id": context.tenant_id,
        "token_type": "oauth",
        "token_version": stamp_token_version(),
        "user_id": context.user_id,
    })
}

async fn sign_oauth_access_token_payload(
    pg: &PgPool,
    context: &IamAppContext,
    client_id: &str,
    scopes_json: &str,
) -> Result<String, String> {
    let issued_at = current_unix_seconds();
    let expires_at = issued_at + OAUTH_ACCESS_TOKEN_TTL_SECONDS;
    let payload =
        build_oauth_access_token_payload(context, client_id, scopes_json, issued_at, expires_at);

    if let Ok(Some(rs256)) =
        sdkwork_iam_bootstrap::load_postgres_oauth_rs256_signing_key(pg, &context.tenant_id).await
    {
        return sdkwork_iam_bootstrap::sign_rs256_jwt(&rs256, &json!({"typ":"JWT"}), &payload);
    }

    if !crate::production_runtime::is_explicit_development_iam_deployment() {
        return Err(
            "tenant OAuth RS256 signing key is required outside explicit development deployments"
                .to_string(),
        );
    }

    let signing_key = load_active_signing_key(pg, &context.tenant_id).await?;
    let header = json!({"alg":"HS256","kid":signing_key.kid,"typ":"JWT"});
    sign_jwt(&signing_key.secret, &header, &payload)
}

struct TenantSigningKey {
    kid: String,
    secret: Vec<u8>,
}

async fn load_active_signing_key(pg: &PgPool, tenant_id: &str) -> Result<TenantSigningKey, String> {
    let material = sdkwork_iam_bootstrap::load_postgres_active_tenant_signing_key(pg, tenant_id)
        .await
        .map_err(|error| format!("load tenant signing key failed: {error}"))?
        .ok_or_else(|| "tenant signing key is not configured".to_string())?;
    Ok(TenantSigningKey {
        kid: material.kid,
        secret: material.secret,
    })
}

fn iam_context_from_session_row(row: &sqlx::postgres::PgRow) -> Result<IamAppContext, String> {
    let session_id: String = row.get(0);
    let tenant_id: String = row.get(1);
    let organization_id: Option<String> = row.get(2);
    let user_id: String = row.get(4);
    let app_id: String = row.get(5);
    let environment_raw: String = row.get(6);
    let deployment_mode_raw: String = row.get(7);
    let auth_level_raw: String = row.get(8);
    let data_scope: Vec<String> = row
        .try_get::<sqlx::types::Json<Vec<String>>, _>(9)
        .map(|value| value.0)
        .unwrap_or_default();
    let permission_scope: Vec<String> = row
        .try_get::<sqlx::types::Json<Vec<String>>, _>(10)
        .map(|value| value.0)
        .unwrap_or_default();

    Ok({
        let mut context = IamAppContext::new(
            tenant_id,
            organization_id.as_deref(),
            user_id,
            session_id,
            app_id,
            parse_environment(&environment_raw),
            parse_deployment_mode(&deployment_mode_raw),
            parse_auth_level(&auth_level_raw),
            data_scope,
            permission_scope,
        );
        let (display_name, email, email_verified) = user_profile_from_session_row(row);
        context.apply_user_profile(display_name, email, email_verified);
        context
    })
}

fn sign_jwt(secret: &[u8], header: &Value, payload: &Value) -> Result<String, String> {
    let signing_input = format!("{}.{}", encode_jwt_json(header), encode_jwt_json(payload));
    let mut mac = HmacSha256::new_from_slice(secret)
        .map_err(|error| format!("jwt signing key is invalid: {error}"))?;
    mac.update(signing_input.as_bytes());
    let signature = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("{signing_input}.{signature}"))
}

fn encode_jwt_json(value: &Value) -> String {
    URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).expect("jwt json should serialize"))
}

fn hash_value(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    format!("{:x}", digest)
}

fn generate_opaque_token(kind: &str) -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    format!("sdkwork-{kind}-{}", URL_SAFE_NO_PAD.encode(bytes))
}

fn current_unix_seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

fn auth_level_to_string(level: &AuthLevel) -> &'static str {
    match level {
        AuthLevel::Anonymous => "anonymous",
        AuthLevel::Password => "password",
        AuthLevel::Mfa => "mfa",
        AuthLevel::System => "system",
    }
}

fn environment_to_string(environment: &Environment) -> &'static str {
    match environment {
        Environment::Dev => "dev",
        Environment::Test => "test",
        Environment::Prod => "prod",
    }
}

fn deployment_mode_to_string(mode: &DeploymentMode) -> &'static str {
    match mode {
        DeploymentMode::Saas => "saas",
        DeploymentMode::Local => "local",
        DeploymentMode::Private => "private",
    }
}

fn login_scope_to_string(scope: &sdkwork_iam_context_service::LoginScope) -> &'static str {
    use sdkwork_iam_context_service::LoginScope;
    match scope {
        LoginScope::Tenant => "TENANT",
        LoginScope::Organization => "ORGANIZATION",
    }
}

fn parse_environment(raw: &str) -> Environment {
    match raw.trim().to_ascii_lowercase().as_str() {
        "prod" | "production" => Environment::Prod,
        "test" | "testing" => Environment::Test,
        _ => Environment::Dev,
    }
}

fn parse_deployment_mode(raw: &str) -> DeploymentMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "local" => DeploymentMode::Local,
        "private" => DeploymentMode::Private,
        _ => DeploymentMode::Saas,
    }
}

fn parse_scope_json(raw: &str) -> Vec<String> {
    normalized_grant_scopes(raw)
}

fn normalized_grant_scopes(raw: &str) -> Vec<String> {
    let mut scopes = Vec::new();
    for scope in serde_json::from_str::<Vec<String>>(raw).unwrap_or_else(|_| normalize_scopes(raw))
    {
        if !scopes.contains(&scope) {
            scopes.push(scope);
        }
    }
    scopes
}

async fn load_active_access_token_grant(
    pg: &PgPool,
    access_token_hash: &str,
) -> Result<Option<(String, String)>, String> {
    sqlx::query_as(
        "SELECT oauth_client_id, authorized_scopes_json FROM iam_oauth_grant \
         WHERE access_token_hash = $1 AND status = 'active' \
           AND token_expires_at::timestamptz > CURRENT_TIMESTAMP \
         LIMIT 1",
    )
    .bind(access_token_hash)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth grant scopes failed: {error}"))
}

fn strip_optional_bearer_prefix(raw_token: &str) -> &str {
    raw_token
        .trim()
        .strip_prefix("Bearer ")
        .or_else(|| raw_token.trim().strip_prefix("bearer "))
        .unwrap_or_else(|| raw_token.trim())
}

fn parse_auth_level(raw: &str) -> AuthLevel {
    match raw.trim().to_ascii_lowercase().as_str() {
        "password" => AuthLevel::Password,
        "mfa" => AuthLevel::Mfa,
        "system" => AuthLevel::System,
        _ => AuthLevel::Anonymous,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_scopes_are_loaded_only_from_live_grants() {
        let source = include_str!("oauth_authorization_server.rs");
        let loader = source
            .split_once("pub async fn load_oauth_bearer_scopes")
            .expect("scope loader")
            .1
            .split_once("pub async fn build_userinfo_claims")
            .expect("userinfo")
            .0;
        assert!(loader.contains("load_active_access_token_grant"));
        assert!(!loader.contains("jwt_scope_claim"));
        assert!(!loader.contains("\"openid\""));

        let grant = source
            .split_once("async fn load_active_access_token_grant")
            .expect("grant loader")
            .1
            .split_once("fn strip_optional_bearer_prefix")
            .expect("next helper")
            .0;
        assert!(grant.contains("status = 'active'"));
        assert!(grant.contains("token_expires_at::timestamptz > CURRENT_TIMESTAMP"));
    }

    #[test]
    fn access_token_introspection_reports_grant_scopes_without_defaults() {
        let source = include_str!("oauth_authorization_server.rs");
        let introspection = source
            .split_once("pub async fn introspect_oauth_token")
            .expect("introspection")
            .1
            .split_once("let token_hash = hash_value(token);")
            .expect("refresh branch")
            .0;
        assert!(introspection.contains("load_active_access_token_grant"));
        assert!(introspection.contains("parse_scope_json(&granted_scopes)"));
        assert!(!introspection.contains("openid profile email"));
    }

    #[test]
    fn authorize_request_requires_openid_scope() {
        let client = ResolvedRelyingParty {
            tenant_id: "100001".to_string(),
            app_id: "app_forum".to_string(),
            deploy_application_id: Some("deploy_forum".to_string()),
            client_id: "app_forum".to_string(),
            config: RelyingPartyConfig {
                enabled: true,
                client_id: None,
                redirect_uris: vec!["https://forum.example.com/callback".to_string()],
                allowed_scopes: vec!["openid".to_string(), "profile".to_string()],
                confidential: false,
                client_secret_hash: None,
                allowed_origins: Vec::new(),
            },
        };
        let err = validate_authorize_request(
            &AuthorizeRequest {
                client_id: "app_forum".to_string(),
                redirect_uri: "https://forum.example.com/callback".to_string(),
                response_type: "code".to_string(),
                scope: "profile".to_string(),
                state: Some("xyz".to_string()),
                code_challenge: Some("eVpBbm5ub3QtZXQtc2VjcmV0".to_string()),
                code_challenge_method: Some("S256".to_string()),
                tenant_id: None,
            },
            &client,
        )
        .expect_err("missing openid");
        assert!(err.contains("openid"));
    }

    #[test]
    fn discovery_document_declares_core_endpoints() {
        let doc = build_openid_configuration_document();
        assert!(doc.get("authorization_endpoint").is_some());
        assert!(doc.get("token_endpoint").is_some());
        assert!(doc.get("userinfo_endpoint").is_some());
    }

    #[test]
    fn pkce_validation_requires_matching_verifier() {
        let verifier = "pkce-verifier-with-sufficient-length-for-s256-check";
        let challenge = {
            let digest = Sha256::digest(verifier.as_bytes());
            URL_SAFE_NO_PAD.encode(digest)
        };
        validate_pkce(Some(verifier), &challenge, "S256").expect("pkce");
        let wrong = "wrong-verifier-with-sufficient-length-for-s256-check";
        assert!(validate_pkce(Some(wrong), &challenge, "S256").is_err());
    }

    #[test]
    fn pkce_validation_rejects_malformed_verifiers() {
        let verifier = "pkce-verifier-with-sufficient-length-for-s256-check";
        let challenge = {
            let digest = Sha256::digest(verifier.as_bytes());
            URL_SAFE_NO_PAD.encode(digest)
        };
        for malformed in [
            "short",
            "challenge",
            "with space-abcdefghijklmnopqrstuvwxyz0123456789",
        ] {
            let err = validate_pkce(Some(malformed), &challenge, "S256")
                .expect_err("malformed verifier must be rejected");
            assert!(
                err.contains("code_verifier"),
                "unexpected error for {malformed}: {err}"
            );
        }
    }

    #[test]
    fn public_client_authorize_request_requires_pkce() {
        let client = sample_public_relying_party();
        let err = validate_authorize_request(&sample_authorize_request(None, None), &client)
            .expect_err("missing pkce");
        assert!(err.contains("code_challenge"));
    }

    #[test]
    fn public_client_authorize_request_accepts_s256_pkce() {
        let client = sample_public_relying_party();
        let verifier = "pkce-verifier-with-sufficient-length";
        let challenge = {
            let digest = Sha256::digest(verifier.as_bytes());
            URL_SAFE_NO_PAD.encode(digest)
        };
        validate_authorize_request(
            &sample_authorize_request(Some(challenge), Some("S256".to_string())),
            &client,
        )
        .expect("valid public client authorize request");
    }

    #[test]
    fn confidential_client_authorize_request_requires_pkce() {
        let client = ResolvedRelyingParty {
            tenant_id: "100001".to_string(),
            app_id: "app_forum".to_string(),
            deploy_application_id: Some("deploy_forum".to_string()),
            client_id: "app_forum".to_string(),
            config: RelyingPartyConfig {
                enabled: true,
                client_id: None,
                redirect_uris: vec!["https://forum.example.com/callback".to_string()],
                allowed_scopes: vec!["openid".to_string(), "profile".to_string()],
                confidential: true,
                client_secret_hash: Some("hash".to_string()),
                allowed_origins: Vec::new(),
            },
        };
        let err = validate_authorize_request(&sample_authorize_request(None, None), &client)
            .expect_err("confidential clients must also use pkce");
        assert!(err.contains("code_challenge"));
    }

    fn sample_public_relying_party() -> ResolvedRelyingParty {
        ResolvedRelyingParty {
            tenant_id: "100001".to_string(),
            app_id: "app_forum".to_string(),
            deploy_application_id: Some("deploy_forum".to_string()),
            client_id: "app_forum".to_string(),
            config: RelyingPartyConfig {
                enabled: true,
                client_id: None,
                redirect_uris: vec!["https://forum.example.com/callback".to_string()],
                allowed_scopes: vec!["openid".to_string(), "profile".to_string()],
                confidential: false,
                client_secret_hash: None,
                allowed_origins: Vec::new(),
            },
        }
    }

    fn sample_authorize_request(
        code_challenge: Option<String>,
        code_challenge_method: Option<String>,
    ) -> AuthorizeRequest {
        AuthorizeRequest {
            client_id: "app_forum".to_string(),
            redirect_uri: "https://forum.example.com/callback".to_string(),
            response_type: "code".to_string(),
            scope: "openid profile".to_string(),
            state: Some("xyz".to_string()),
            code_challenge,
            code_challenge_method,
            tenant_id: None,
        }
    }

    fn sample_desktop_relying_party() -> ResolvedRelyingParty {
        ResolvedRelyingParty {
            tenant_id: "100001".to_string(),
            app_id: "sdkwork-iam".to_string(),
            deploy_application_id: Some("deploy_desktop".to_string()),
            client_id: "sdkwork-iam".to_string(),
            config: RelyingPartyConfig {
                enabled: true,
                client_id: None,
                redirect_uris: vec![
                    "sdkwork-iam://auth/callback".to_string(),
                    "http://127.0.0.1:41017/auth/desktop/callback".to_string(),
                ],
                allowed_scopes: vec!["openid".to_string(), "profile".to_string()],
                confidential: false,
                client_secret_hash: None,
                allowed_origins: Vec::new(),
            },
        }
    }

    #[test]
    fn desktop_deeplink_redirect_uri_is_accepted_when_registered() {
        let client = sample_desktop_relying_party();
        let verifier = "pkce-verifier-with-sufficient-length";
        let challenge = {
            let digest = Sha256::digest(verifier.as_bytes());
            URL_SAFE_NO_PAD.encode(digest)
        };
        validate_authorize_request(
            &AuthorizeRequest {
                client_id: "sdkwork-iam".to_string(),
                redirect_uri: "sdkwork-iam://auth/callback".to_string(),
                response_type: "code".to_string(),
                scope: "openid profile".to_string(),
                state: Some("desktop-state".to_string()),
                code_challenge: Some(challenge),
                code_challenge_method: Some("S256".to_string()),
                tenant_id: None,
            },
            &client,
        )
        .expect("registered deeplink redirect uri must validate");
    }

    #[test]
    fn desktop_deeplink_redirect_uri_is_rejected_when_unregistered() {
        let client = sample_desktop_relying_party();
        let err = validate_authorize_request(
            &AuthorizeRequest {
                client_id: "sdkwork-iam".to_string(),
                redirect_uri: "evil-app://auth/callback".to_string(),
                response_type: "code".to_string(),
                scope: "openid profile".to_string(),
                state: Some("desktop-state".to_string()),
                code_challenge: Some("eVpBbm5ub3QtZXQtc2VjcmV0".to_string()),
                code_challenge_method: Some("S256".to_string()),
                tenant_id: None,
            },
            &client,
        )
        .expect_err("unregistered deeplink redirect uri must fail");
        assert!(err.contains("redirect_uri"));
    }

    #[test]
    fn loopback_redirect_uri_matches_across_ephemeral_ports() {
        let registered = ["http://127.0.0.1:41017/auth/desktop/callback".to_string()];
        assert!(redirect_uri_allowed(
            &registered,
            "http://127.0.0.1:49999/auth/desktop/callback",
        ));
        assert!(redirect_uri_allowed(
            &registered,
            "http://127.0.0.1/auth/desktop/callback",
        ));
        assert!(!redirect_uri_allowed(
            &registered,
            "http://127.0.0.1:49999/other/path",
        ));
        assert!(!redirect_uri_allowed(
            &registered,
            "http://10.0.0.8:41017/auth/desktop/callback",
        ));
    }

    #[test]
    fn loopback_ipv6_redirect_uri_matches_across_ephemeral_ports() {
        let registered = ["http://[::1]:41017/auth/desktop/callback".to_string()];
        assert!(redirect_uri_allowed(
            &registered,
            "http://[::1]:51111/auth/desktop/callback",
        ));
        assert!(!redirect_uri_allowed(
            &registered,
            "http://[::1]:51111/other",
        ));
    }

    #[test]
    fn classify_redirect_channel_separates_web_and_native() {
        assert_eq!(
            classify_redirect_channel("https://app.example.com/auth/callback"),
            "web"
        );
        assert_eq!(
            classify_redirect_channel("http://app.example.com/callback"),
            "web"
        );
        assert_eq!(
            classify_redirect_channel("sdkwork-iam://auth/callback"),
            "native"
        );
        assert_eq!(
            classify_redirect_channel("http://127.0.0.1:41017/auth/desktop/callback"),
            "native",
        );
        assert_eq!(classify_redirect_channel("http://[::1]:41017/cb"), "native");
        assert_eq!(classify_redirect_channel(""), "web");
    }

    #[test]
    fn session_exchange_surface_matches_redirect_uri_capabilities() {
        assert!(validate_session_exchange_surface(
            Some("web"),
            "https://app.example.com/auth/callback"
        )
        .is_ok());
        assert!(validate_session_exchange_surface(Some("web"), "http://localhost:5173/").is_ok());
        assert!(
            validate_session_exchange_surface(Some("desktop"), "sdkwork-iam://auth/callback")
                .is_ok()
        );
        assert!(validate_session_exchange_surface(
            Some("ios"),
            "https://app.example.com/auth/callback"
        )
        .is_ok());
        assert!(validate_session_exchange_surface(
            Some("android"),
            "http://127.0.0.1:41017/callback"
        )
        .is_ok());
        assert!(validate_session_exchange_surface(None, "sdkwork-iam://auth/callback").is_ok());
        assert!(
            validate_session_exchange_surface(Some("web"), "sdkwork-iam://auth/callback").is_err()
        );
        assert!(
            validate_session_exchange_surface(Some("desktop"), "http://app.example.com/cb")
                .is_err()
        );
        assert!(validate_session_exchange_surface(
            Some("mini_program"),
            "sdkwork-iam://auth/callback"
        )
        .is_err());
    }

    #[test]
    fn desktop_authorize_request_with_loopback_redirect_validates() {
        let client = sample_desktop_relying_party();
        let verifier = "pkce-verifier-with-sufficient-length";
        let challenge = {
            let digest = Sha256::digest(verifier.as_bytes());
            URL_SAFE_NO_PAD.encode(digest)
        };
        validate_authorize_request(
            &AuthorizeRequest {
                client_id: "sdkwork-iam".to_string(),
                redirect_uri: "http://127.0.0.1:52222/auth/desktop/callback".to_string(),
                response_type: "code".to_string(),
                scope: "openid profile".to_string(),
                state: Some("desktop-state".to_string()),
                code_challenge: Some(challenge),
                code_challenge_method: Some("S256".to_string()),
                tenant_id: None,
            },
            &client,
        )
        .expect("loopback redirect uri with ephemeral port must validate");
    }

    fn sample_oauth_token_context() -> IamAppContext {
        IamAppContext::new(
            "100001".to_owned(),
            Some("0"),
            "42".to_owned(),
            "sdkwork-session-oauth".to_owned(),
            // The installation's deploy application anchor is deliberately
            // different from the relying party's OAuth client id: the two
            // identities must never be conflated in the claims.
            "deploy-cloudrouter".to_owned(),
            Environment::Prod,
            DeploymentMode::Saas,
            AuthLevel::Password,
            vec!["tenant:100001".to_owned()],
            vec!["openid".to_owned(), "profile".to_owned()],
        )
    }

    fn token_claims(token: &str) -> Value {
        let payload = token
            .split('.')
            .nth(1)
            .expect("a compact JWT carries a payload segment");
        serde_json::from_slice(
            &URL_SAFE_NO_PAD
                .decode(payload)
                .expect("payload should decode"),
        )
        .expect("payload should parse")
    }

    /// Renders the payload the same way the issuer does and decodes the resulting
    /// compact JWT, so the assertion covers the signed wire form rather than the
    /// in-memory JSON value.
    fn rendered_oauth_token_claims(client_id: &str) -> Value {
        let issued_at = 1_700_000_000_i64;
        let payload = build_oauth_access_token_payload(
            &sample_oauth_token_context(),
            client_id,
            r#"["openid","profile"]"#,
            issued_at,
            issued_at + OAUTH_ACCESS_TOKEN_TTL_SECONDS,
        );
        let token = sign_jwt(
            b"oauth-access-token-test-signing-secret",
            &json!({"alg": "HS256", "kid": "100001:oauth-hs256:test", "typ": "JWT"}),
            &payload,
        )
        .expect("the test token should sign");
        token_claims(&token)
    }

    /// `APPLICATION_IDENTITY_SPEC.md` §4: an access token issued for an
    /// application instance carries `azp` = the OAuth client id of the
    /// installation credential. Before this claim existed the SDKWork web
    /// framework could not resolve `OAuthPrincipalRecord.client_id` from an IAM
    /// OAuth token at all (`optional_claim(metadata, "client_id").or_else(azp)`).
    #[test]
    fn oauth_access_token_carries_azp_equal_to_the_oauth_client_id() {
        let claims = rendered_oauth_token_claims("cloudrouter-desktop");

        assert_eq!(
            claims["azp"], "cloudrouter-desktop",
            "azp must be signed as the OAuth client id of the installation credential"
        );
        assert_eq!(
            claims["app_id"], "deploy-cloudrouter",
            "app_id must stay the installation's deploy application anchor"
        );
        assert_ne!(
            claims["azp"], claims["app_id"],
            "the OAuth client id must not be conflated with the deploy application anchor"
        );
        assert_eq!(
            claims["aud"], "cloudrouter-desktop",
            "aud names the client the authorization code was issued to"
        );
        assert_eq!(claims["sub"], "42");
        assert_eq!(claims["session_id"], "sdkwork-session-oauth");
        assert_eq!(claims["token_type"], "oauth");
        assert_eq!(claims["iss"], oauth_issuer_base_url());
        assert_eq!(claims["tenant_id"], "100001");
    }

    #[test]
    fn oauth_access_token_signed_scope_is_narrow_and_normalized() {
        let claims = rendered_oauth_token_claims("cloudrouter-desktop");
        assert_eq!(claims["scope"], "openid profile");
        assert!(claims["scope"]
            .as_str()
            .is_some_and(|scope| !scope.contains("email")));

        let issued_at = 1_700_000_000_i64;
        let payload = build_oauth_access_token_payload(
            &sample_oauth_token_context(),
            "cloudrouter-desktop",
            r#"["openid", "openid", "profile"]"#,
            issued_at,
            issued_at + OAUTH_ACCESS_TOKEN_TTL_SECONDS,
        );
        let token = sign_jwt(b"test-secret", &json!({"alg":"HS256"}), &payload)
            .expect("sign narrow OAuth token");
        assert_eq!(token_claims(&token)["scope"], "openid profile");
    }

    #[test]
    fn oauth_grant_reuse_revocation_is_scoped_to_one_grant_and_client() {
        let source = include_str!("oauth_authorization_server.rs");
        let production_source = source.split_once("#[cfg(test)]").expect("tests").0;
        let revoke = production_source
            .split_once("async fn revoke_refresh_reuse_grant")
            .expect("reuse revoker")
            .1
            .split_once("pub async fn revoke_oauth_token")
            .expect("token revoker")
            .0;
        assert!(revoke.contains("WHERE id = $1 AND tenant_id = $3 AND user_id = $4"));
        assert!(revoke.contains("AND oauth_client_id = $5"));
        assert!(!production_source.contains("revoke_oauth_grants_for_user"));
    }

    #[test]
    fn oauth_exchange_uses_exact_session_and_atomic_consumption() {
        let source = include_str!("oauth_authorization_server.rs");
        let exchange = source
            .split_once("pub async fn exchange_authorization_code")
            .expect("exchange")
            .1
            .split_once("pub async fn exchange_refresh_token")
            .expect("refresh")
            .0;
        assert!(exchange.contains("load_authorizing_session"));
        assert!(exchange.contains("ensure_authorizing_session_authorization_current"));
        assert!(exchange.contains("consume_authorization_code_state(&mut *tx"));
        assert!(exchange.contains(".execute(&mut *tx)"));
        assert!(exchange.contains("tx.commit()"));
        assert!(!exchange.contains("ORDER BY s.updated_at"));

        let refresh = source
            .split_once("pub async fn exchange_refresh_token")
            .expect("refresh")
            .1
            .split_once("pub async fn load_oauth_bearer_scopes")
            .expect("bearer scopes")
            .0;
        assert!(refresh.contains("load_authorizing_session"));
        assert!(refresh.contains("ensure_authorizing_session_authorization_current"));
        assert!(refresh
            .contains("sign_oauth_access_token(pg, &context, &client.client_id, &scopes_json)"));

        let session_loader = source
            .split_once("async fn load_authorizing_session")
            .expect("session loader")
            .1
            .split_once("async fn refresh_authorizing_session_authorization")
            .expect("authorization refresh")
            .0;
        for predicate in [
            "s.id = $1",
            "s.tenant_id = $2",
            "s.user_id = $3",
            "s.organization_id = $4",
            "s.app_id = COALESCE($6, s.app_id)",
            "s.environment = COALESCE($7, s.environment)",
            "JOIN iam_authz_epoch e ON e.id = 1",
            "FOR UPDATE OF s, e",
            "t.status = 'active'",
            "u.status = 'active'",
            "s.revoked_at IS NULL",
            "iam_organization_membership",
        ] {
            assert!(session_loader.contains(predicate), "missing {predicate}");
        }

        let completion = source
            .split_once("pub async fn complete_authorization_state")
            .expect("completion")
            .1
            .split_once("pub struct ApprovedAuthorizationCode")
            .expect("approved code")
            .0;
        assert!(completion.contains("refresh_authorizing_session_authorization"));
        assert!(completion.contains("authorization_session_id"));
        assert!(completion.contains("authorization_authz_epoch"));
        assert!(completion.contains("FOR UPDATE"));
        assert!(completion.contains("tx.commit()"));

        let current_check = source
            .split_once("fn ensure_authorizing_session_authorization_current")
            .expect("current check")
            .1
            .split_once("async fn consume_authorization_code_state")
            .expect("consumer")
            .0;
        assert!(current_check.contains("session_epoch != Some(granted_epoch)"));
        assert!(current_check.contains("session_epoch != Some(current_epoch)"));
    }

    /// The `azp` value comes from the registration's declared
    /// `oauth.relyingParty.clientId`, falling back to the tenant application
    /// `app_id` only when the registration declares none — a blank override must
    /// not sign an empty authorized party.
    #[test]
    fn relying_party_client_id_resolution_prefers_the_declared_client_id() {
        let declared = parse_relying_party_config(&json!({
            "oauth": { "relyingParty": { "clientId": "birdcoder", "enabled": true } }
        }));
        assert_eq!(
            resolve_relying_party_client_id(&declared, "sdkwork-birdcoder"),
            "birdcoder"
        );

        let undeclared = parse_relying_party_config(&json!({
            "oauth": { "relyingParty": { "enabled": true } }
        }));
        assert_eq!(
            resolve_relying_party_client_id(&undeclared, "sdkwork-birdcoder"),
            "sdkwork-birdcoder",
            "a registration without a clientId answers to its tenant application app_id"
        );

        let blank = parse_relying_party_config(&json!({
            "oauth": { "relyingParty": { "clientId": "   ", "enabled": true } }
        }));
        assert_eq!(
            resolve_relying_party_client_id(&blank, "sdkwork-birdcoder"),
            "sdkwork-birdcoder",
            "a blank clientId must not sign an empty azp"
        );

        let resolved = resolve_relying_party_client_id(&declared, "sdkwork-birdcoder");
        let claims = rendered_oauth_token_claims(&resolved);
        assert_eq!(claims["azp"], "birdcoder");
        assert_ne!(claims["azp"], claims["app_id"]);
    }
}

#[cfg(test)]
mod anchoring_tests {
    use super::ensure_relying_party_installation_anchored;

    #[test]
    fn anchored_installations_resolve() {
        for anchor in ["381158401561858048", " 381158401561858048 "] {
            assert!(ensure_relying_party_installation_anchored(
                "tapp_1",
                "birdcoder",
                Some(anchor)
            )
            .is_ok());
        }
    }

    #[test]
    fn missing_or_blank_anchor_fails_closed() {
        for anchor in [None, Some(""), Some("   ")] {
            let error = ensure_relying_party_installation_anchored("tapp_1", "birdcoder", anchor)
                .expect_err("an unanchored installation must not resolve a client");
            assert!(error.contains("tapp_1"), "{error}");
            assert!(error.contains("birdcoder"), "{error}");
            assert!(error.contains("deployApplicationId"), "{error}");
        }
    }
}

#[cfg(test)]
mod trusted_origin_tests {
    use super::*;

    #[test]
    fn an_empty_allow_list_restricts_nothing() {
        assert!(origin_allowed(&[], "https://app.example.com/callback"));
    }

    #[test]
    fn only_a_listed_origin_is_allowed() {
        let allowed = vec!["https://app.example.com".to_owned()];
        assert!(origin_allowed(&allowed, "https://app.example.com/callback"));
        assert!(!origin_allowed(
            &allowed,
            "https://evil.example.com/callback"
        ));
        assert!(!origin_allowed(&allowed, "http://app.example.com/callback"));
    }

    #[test]
    fn a_loopback_origin_ignores_its_ephemeral_port() {
        let allowed = vec!["http://127.0.0.1".to_owned()];
        assert!(origin_allowed(
            &allowed,
            "http://127.0.0.1:51820/auth/callback"
        ));
        assert!(!origin_allowed(
            &allowed,
            "http://10.0.0.9:51820/auth/callback"
        ));
    }

    #[test]
    fn a_non_http_redirect_uri_never_matches_a_listed_origin() {
        let allowed = vec!["https://app.example.com".to_owned()];
        assert!(!origin_allowed(&allowed, "not-a-url"));
    }
}
