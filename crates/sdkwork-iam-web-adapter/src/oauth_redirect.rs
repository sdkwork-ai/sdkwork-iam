//! OAuth redirect URI validation for login and token exchange flows.

use sqlx::{PgPool, Row};
use std::collections::BTreeSet;

const REDIRECT_URI_ALLOWLIST_ENV: &str = "SDKWORK_IAM_OAUTH_REDIRECT_URI_ALLOWLIST";

pub fn validate_oauth_redirect_uri(
    redirect_uri: &str,
    registered_redirect_uris: &[String],
    allowed_hosts: &[String],
) -> Result<(), String> {
    let redirect_uri = redirect_uri.trim();
    if redirect_uri.is_empty() {
        return Err("OAuth redirectUri is required".to_string());
    }

    let host = parse_redirect_uri_host(redirect_uri)?;

    if registered_redirect_uris
        .iter()
        .any(|candidate| redirect_uris_match(candidate, redirect_uri))
    {
        return Ok(());
    }

    if allowed_hosts
        .iter()
        .any(|allowed| hosts_match(allowed, &host))
    {
        return Ok(());
    }

    if let Some(allowlist) = read_env_allowlist() {
        if allowlist
            .iter()
            .any(|candidate| redirect_uris_match(candidate, redirect_uri))
        {
            return Ok(());
        }
    }

    if registered_redirect_uris.is_empty()
        && allowed_hosts.is_empty()
        && crate::dev_runtime::allows_dev_authentication_fallback()
    {
        return Ok(());
    }

    Err("OAuth redirectUri is not registered for this provider".to_string())
}

pub async fn load_oauth_redirect_policy(
    pg: &PgPool,
    tenant_id: &str,
    provider_code: &str,
) -> Result<(Vec<String>, Vec<String>), String> {
    let rows = sqlx::query(
        "SELECT s.redirect_uri, s.allowed_redirect_hosts_json \
         FROM iam_oauth_surface s \
         JOIN iam_oauth_integration i ON i.id = s.integration_id \
         WHERE i.tenant_id = $1 AND i.provider_code = $2 \
           AND i.enabled = 1 AND i.status = 'active' \
           AND s.status = 'active'",
    )
    .bind(tenant_id)
    .bind(provider_code)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load oauth redirect policy failed: {error}"))?;

    let mut redirect_uris = BTreeSet::new();
    let mut allowed_hosts = BTreeSet::new();
    for row in rows {
        let redirect_uri: Option<String> = row
            .try_get::<Option<String>, _>("redirect_uri")
            .ok()
            .flatten();
        let hosts_json: String = row
            .try_get::<String, _>("allowed_redirect_hosts_json")
            .or_else(|_| row.try_get::<String, _>(1))
            .unwrap_or_default();
        if let Some(redirect_uri) = redirect_uri
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            redirect_uris.insert(redirect_uri);
        }
        if let Ok(hosts) = serde_json::from_str::<Vec<String>>(&hosts_json) {
            for host in hosts {
                let normalized = host.trim().to_ascii_lowercase();
                if !normalized.is_empty() {
                    allowed_hosts.insert(normalized);
                }
            }
        }
    }

    Ok((
        redirect_uris.into_iter().collect(),
        allowed_hosts.into_iter().collect(),
    ))
}

pub async fn validate_oauth_redirect_uri_for_provider(
    pg: Option<&PgPool>,
    tenant_id: Option<&str>,
    provider_code: &str,
    redirect_uri: &str,
) -> Result<(), String> {
    let mut registered_redirect_uris = Vec::new();
    let mut allowed_hosts = Vec::new();
    if let (Some(pg), Some(tenant_id)) = (pg, tenant_id.filter(|value| !value.is_empty())) {
        let (uris, hosts) = load_oauth_redirect_policy(pg, tenant_id, provider_code).await?;
        registered_redirect_uris = uris;
        allowed_hosts = hosts;
    }

    validate_oauth_redirect_uri(redirect_uri, &registered_redirect_uris, &allowed_hosts)
}

fn read_env_allowlist() -> Option<Vec<String>> {
    let raw = std::env::var(REDIRECT_URI_ALLOWLIST_ENV).ok()?;
    let entries = raw
        .split([',', ';', '\n'])
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    if entries.is_empty() {
        None
    } else {
        Some(entries)
    }
}

fn redirect_uris_match(expected: &str, actual: &str) -> bool {
    expected.trim() == actual.trim()
}

fn hosts_match(allowed: &str, host: &str) -> bool {
    let allowed = allowed.trim().to_ascii_lowercase();
    let host = host.trim().to_ascii_lowercase();
    host == allowed || host.ends_with(&format!(".{allowed}"))
}

fn parse_redirect_uri_host(redirect_uri: &str) -> Result<String, String> {
    let redirect_uri = redirect_uri.trim();
    let (scheme, rest) = redirect_uri
        .split_once("://")
        .ok_or_else(|| "OAuth redirectUri must be an absolute http or https URL".to_string())?;
    if scheme != "http" && scheme != "https" {
        return Err("OAuth redirectUri must use http or https".to_string());
    }
    if rest.starts_with("//") {
        return Err("OAuth redirectUri must not use protocol-relative URLs".to_string());
    }
    let authority = rest.split(&['/', '?', '#'][..]).next().unwrap_or_default();
    if authority.is_empty() {
        return Err("OAuth redirectUri must include a host".to_string());
    }
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or(authority)
        .trim()
        .to_ascii_lowercase();
    if host.is_empty() || host.contains('\\') {
        return Err("OAuth redirectUri host is invalid".to_string());
    }
    Ok(host)
}

/// The only page the platform serves as a provider callback.
const OAUTH_CALLBACK_PATH: &str = "/oauth/callback";

/// Environment variables that name the IAM login entry, highest priority first.
///
/// `SDKWORK_IAM_LOGIN_BASE_URL` may carry the login route path (`/auth`); only
/// its origin participates in the callback URL.
const LOGIN_ENTRY_ORIGIN_ENVS: [&str; 6] = [
    "SDKWORK_IAM_H5_LOGIN_ORIGIN",
    "SDKWORK_IAM_LOGIN_BASE_URL",
    "SDKWORK_IAM_QR_ENTRY_ORIGIN",
    "SDKWORK_AUTH_QR_ENTRY_ORIGIN",
    "SDKWORK_PUBLIC_BASE_URL",
    "SDKWORK_PUBLIC_APP_ORIGIN",
];

/// Environment variables that carry the platform's registered base domains.
const REGISTERED_BASE_DOMAIN_ENVS: [&str; 2] = [
    "SDKWORK_REGISTERED_SERVICE_BASE_DOMAINS",
    "SDKWORK_CORS_SUBDOMAIN_BASE_DOMAINS",
];

/// Resolves the default provider callback: `<login entry origin>/oauth/callback`.
///
/// An operator no longer has to know the deployment's login entry when
/// provisioning a provider connection: an omitted callback is filed under this
/// default, and every platform-hosted application's own `/oauth/callback` page
/// is accepted by [`validate_oauth_redirect_uri_for_runtime_app`].
pub fn default_oauth_callback_uri() -> Option<String> {
    login_entry_origin().map(|origin| format!("{origin}{OAUTH_CALLBACK_PATH}"))
}

fn login_entry_origin() -> Option<String> {
    for key in LOGIN_ENTRY_ORIGIN_ENVS {
        let Ok(raw) = std::env::var(key) else {
            continue;
        };
        if let Some(origin) = absolute_origin(&raw) {
            return Some(origin);
        }
    }
    None
}

fn absolute_origin(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    if authority.is_empty() || authority.contains('\\') || authority.contains('@') {
        return None;
    }
    Some(format!("{scheme}://{}", authority.to_ascii_lowercase()))
}

/// Platform-owned base domains allowed to carry a provider callback.
pub fn platform_redirect_base_domains() -> Vec<String> {
    let mut domains = Vec::new();
    for key in REGISTERED_BASE_DOMAIN_ENVS {
        let Ok(raw) = std::env::var(key) else {
            continue;
        };
        for domain in parse_base_domains(&raw) {
            if !domains.contains(&domain) {
                domains.push(domain);
            }
        }
    }
    domains
}

fn parse_base_domains(raw: &str) -> Vec<String> {
    let mut domains = Vec::new();
    for value in raw.split([',', ';', '\n']) {
        let domain = value
            .trim()
            .trim_start_matches('.')
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if !domain.is_empty() && !domains.contains(&domain) {
            domains.push(domain);
        }
    }
    domains
}

/// Domains registered for the runtime application an IAM credential names.
///
/// The runtime app anchor is `iam_application_installation.deploy_application_id`;
/// both the installation and its environment rows carry the app's own domain, so
/// several applications (or environments) can share one official account while
/// each keeps its own callback origin.
pub async fn load_runtime_application_redirect_hosts(
    pg: &PgPool,
    tenant_id: &str,
    runtime_app_id: &str,
) -> Result<Vec<String>, String> {
    let anchor = runtime_app_id.trim();
    if anchor.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query(
        "SELECT primary_domain FROM iam_application_installation \
         WHERE tenant_id = $1 AND deploy_application_id = $2 AND status = 'enabled' \
           AND primary_domain IS NOT NULL AND primary_domain <> '' \
         UNION \
         SELECT e.primary_domain FROM iam_application_installation_environment e \
         JOIN iam_application_installation i ON i.id = e.installation_id \
         WHERE i.tenant_id = $1 AND i.deploy_application_id = $2 AND i.status = 'enabled' \
           AND e.env_status = 'active' \
           AND e.primary_domain IS NOT NULL AND e.primary_domain <> ''",
    )
    .bind(tenant_id)
    .bind(anchor)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load runtime application redirect hosts failed: {error}"))?;
    Ok(rows
        .into_iter()
        .filter_map(|row| row.try_get::<String, _>(0).ok())
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .collect())
}

/// Validates a provider callback for the runtime application that started the
/// login.
///
/// Surface-registered values keep their historical semantics (exact URI or
/// allowed host). The runtime application's own domains and the platform's
/// registered base domains are accepted only for the `/oauth/callback` page, so
/// a platform-hosted application can use its own origin without the operator
/// registering every application separately.
pub async fn validate_oauth_redirect_uri_for_runtime_app(
    pg: Option<&PgPool>,
    tenant_id: Option<&str>,
    provider_code: &str,
    redirect_uri: &str,
    runtime_app_id: Option<&str>,
) -> Result<(), String> {
    let redirect_uri = redirect_uri.trim();
    if redirect_uri.is_empty() {
        return Err("OAuth redirectUri is required".to_string());
    }
    let host = parse_redirect_uri_host(redirect_uri)?;
    let tenant_id = tenant_id.filter(|value| !value.is_empty());

    let mut registered_redirect_uris = Vec::new();
    let mut allowed_hosts = Vec::new();
    if let (Some(pg), Some(tenant_id)) = (pg, tenant_id) {
        let (uris, hosts) = load_oauth_redirect_policy(pg, tenant_id, provider_code).await?;
        registered_redirect_uris = uris;
        allowed_hosts = hosts;
    }

    if registered_redirect_uris
        .iter()
        .any(|candidate| redirect_uris_match(candidate, redirect_uri))
    {
        return Ok(());
    }
    if allowed_hosts
        .iter()
        .any(|allowed| hosts_match(allowed, &host))
    {
        return Ok(());
    }

    if let (Some(pg), Some(tenant_id)) = (pg, tenant_id) {
        let mut runtime_hosts = Vec::new();
        if let Some(runtime_app_id) = runtime_app_id.filter(|value| !value.is_empty()) {
            runtime_hosts =
                load_runtime_application_redirect_hosts(pg, tenant_id, runtime_app_id).await?;
        }
        runtime_hosts.extend(platform_redirect_base_domains());
        if runtime_hosts
            .iter()
            .any(|allowed| hosts_match(allowed, &host))
        {
            return if oauth_callback_path_matches(redirect_uri) {
                Ok(())
            } else {
                Err("OAuth redirectUri must point at the platform /oauth/callback page".to_string())
            };
        }
    }

    if let Some(allowlist) = read_env_allowlist() {
        if allowlist
            .iter()
            .any(|candidate| redirect_uris_match(candidate, redirect_uri))
        {
            return Ok(());
        }
    }

    if registered_redirect_uris.is_empty()
        && allowed_hosts.is_empty()
        && crate::dev_runtime::allows_dev_authentication_fallback()
    {
        return Ok(());
    }

    Err("OAuth redirectUri is not registered for this provider".to_string())
}

fn oauth_callback_path_matches(redirect_uri: &str) -> bool {
    let trimmed = redirect_uri.trim();
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return false;
    };
    if scheme != "http" && scheme != "https" {
        return false;
    }
    let path_and_query = match rest.split_once('/') {
        Some((_, tail)) => format!("/{tail}"),
        None => "/".to_string(),
    };
    let path = path_and_query
        .split(['?', '#'])
        .next()
        .unwrap_or("/");
    path == OAUTH_CALLBACK_PATH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_origin_strips_route_and_trailing_slash() {
        assert_eq!(
            absolute_origin("https://platform.birdcoder.com/auth"),
            Some("https://platform.birdcoder.com".to_string())
        );
        assert_eq!(
            absolute_origin("https://platform.birdcoder.com/"),
            Some("https://platform.birdcoder.com".to_string())
        );
        assert_eq!(
            absolute_origin("http://127.0.0.1:8080/auth/"),
            Some("http://127.0.0.1:8080".to_string())
        );
        assert_eq!(absolute_origin("ftp://platform.birdcoder.com"), None);
        assert_eq!(absolute_origin(""), None);
    }

    #[test]
    fn callback_path_accepts_only_the_platform_page() {
        assert!(oauth_callback_path_matches(
            "https://app.example.com/oauth/callback"
        ));
        assert!(oauth_callback_path_matches(
            "https://app.example.com/oauth/callback?code=1"
        ));
        assert!(!oauth_callback_path_matches(
            "https://app.example.com/auth/oauth/callback"
        ));
        assert!(!oauth_callback_path_matches(
            "https://app.example.com/callback"
        ));
        assert!(!oauth_callback_path_matches(
            "https://app.example.com/oauth/callback/extra"
        ));
    }

    #[test]
    fn base_domains_split_and_normalize() {
        assert_eq!(
            parse_base_domains("sdkwork.com,birdcoder.com;.SDKWork.CN\n"),
            vec![
                "sdkwork.com".to_string(),
                "birdcoder.com".to_string(),
                "sdkwork.cn".to_string()
            ]
        );
        assert!(parse_base_domains(" , ; ").is_empty());
    }
}
