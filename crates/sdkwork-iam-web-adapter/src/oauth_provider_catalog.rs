use sdkwork_open::google::scopes::GOOGLE_YOUTUBE_UPLOAD_SCOPE;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OauthProviderRegionGroup {
    Mainland,
    Overseas,
    Global,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OauthProviderCatalogEntry {
    pub provider_code: String,
    pub provider_name: String,
    pub display_name: String,
    pub region_group: OauthProviderRegionGroup,
    pub protocol_family: String,
    pub supports_login: bool,
    pub supports_account_linking: bool,
    pub supports_mini_program: bool,
    pub sort_order: i32,
}

pub fn normalize_oauth_provider_code(provider: &str) -> Option<String> {
    let normalized = provider
        .trim()
        .to_ascii_lowercase()
        .replace(['.', '-'], "_");
    if normalized.is_empty() {
        return None;
    }

    let compact = normalized.replace('_', "");
    let canonical = match compact.as_str() {
        "wechat" | "weixin" | "wx" => "wechat",
        "wechatminiprogram" | "wechatmini" | "wxmini" => "wechat_mini_program",
        "wechatopen" | "wechatopenplatform" | "wxopen" => "wechat_open",
        "alipay" | "zhifubao" => "alipay",
        "douyin" | "dy" => "douyin",
        "tiktok" | "tiktokglobal" => "tiktok",
        "qq" | "tencentqq" => "qq",
        "weibo" | "sina" => "weibo",
        "baidu" => "baidu",
        "huawei" => "huawei",
        "xiaomi" => "xiaomi",
        "google" => "google",
        "github" => "github",
        "twitter" | "x" => "twitter",
        "facebook" | "fb" | "meta" => "facebook",
        "microsoft" | "ms" | "azuread" | "azure" => "microsoft",
        "apple" => "apple",
        "linkedin" => "linkedin",
        "line" => "line",
        "amazon" => "amazon",
        "discord" => "discord",
        "slack" => "slack",
        "yahoo" => "yahoo",
        "reddit" => "reddit",
        "instagram" => "instagram",
        "snapchat" => "snapchat",
        "paypal" => "paypal",
        "stripe" => "stripe",
        "sdkwork" | "sdkworkiam" | "sdkworkoauth" => "sdkwork",
        _ => normalized.as_str(),
    };

    if canonical
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        Some(canonical.to_string())
    } else {
        None
    }
}

pub fn builtin_oauth_provider_catalog() -> Vec<OauthProviderCatalogEntry> {
    // Only providers whose authorization, token, and userinfo endpoints are
    // implemented are advertised. Instagram, Snapchat, and Xiaomi were removed
    // after the OAuth walkthrough: the seeded rows carried no endpoints, so
    // selecting them could only fail (Snapchat's userinfo is a GraphQL POST the
    // generic transport does not support). Migration 0066 deactivates the rows
    // that older deployments already seeded.
    vec![
        entry(
            "sdkwork",
            "SDKWork",
            "SDKWork",
            OauthProviderRegionGroup::Global,
            "sdkwork_oidc",
            true,
            true,
            false,
            5,
        ),
        entry(
            "wechat",
            "WeChat",
            "微信",
            OauthProviderRegionGroup::Mainland,
            "oauth2",
            true,
            true,
            false,
            10,
        ),
        entry(
            "wechat_mini_program",
            "WeChat Mini Program",
            "微信小程序",
            OauthProviderRegionGroup::Mainland,
            "mini_program",
            true,
            true,
            true,
            11,
        ),
        entry(
            "wechat_open",
            "WeChat Open Platform",
            "微信开放平台",
            OauthProviderRegionGroup::Mainland,
            "oauth2",
            true,
            true,
            false,
            12,
        ),
        entry(
            "alipay",
            "Alipay",
            "支付宝",
            OauthProviderRegionGroup::Mainland,
            "oauth2",
            true,
            true,
            true,
            20,
        ),
        entry(
            "douyin",
            "Douyin",
            "抖音",
            OauthProviderRegionGroup::Mainland,
            "oauth2",
            true,
            true,
            true,
            30,
        ),
        entry(
            "qq",
            "QQ",
            "QQ",
            OauthProviderRegionGroup::Mainland,
            "oauth2",
            true,
            true,
            false,
            40,
        ),
        entry(
            "weibo",
            "Weibo",
            "微博",
            OauthProviderRegionGroup::Mainland,
            "oauth2",
            true,
            true,
            false,
            50,
        ),
        entry(
            "baidu",
            "Baidu",
            "百度",
            OauthProviderRegionGroup::Mainland,
            "oauth2",
            true,
            true,
            false,
            60,
        ),
        entry(
            "huawei",
            "Huawei",
            "华为",
            OauthProviderRegionGroup::Mainland,
            "oauth2",
            true,
            true,
            false,
            70,
        ),
        entry(
            "google",
            "Google",
            "Google",
            OauthProviderRegionGroup::Overseas,
            "oidc",
            true,
            true,
            false,
            110,
        ),
        entry(
            "github",
            "GitHub",
            "GitHub",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            false,
            120,
        ),
        entry(
            "twitter",
            "X (Twitter)",
            "X (Twitter)",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            false,
            130,
        ),
        entry(
            "facebook",
            "Facebook",
            "Facebook",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            false,
            140,
        ),
        entry(
            "microsoft",
            "Microsoft",
            "Microsoft",
            OauthProviderRegionGroup::Overseas,
            "oidc",
            true,
            true,
            false,
            150,
        ),
        entry(
            "apple",
            "Apple",
            "Apple",
            OauthProviderRegionGroup::Global,
            "oidc",
            true,
            true,
            false,
            160,
        ),
        entry(
            "linkedin",
            "LinkedIn",
            "LinkedIn",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            false,
            170,
        ),
        entry(
            "line",
            "LINE",
            "LINE",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            true,
            180,
        ),
        entry(
            "tiktok",
            "TikTok",
            "TikTok",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            true,
            190,
        ),
        entry(
            "amazon",
            "Amazon",
            "Amazon",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            false,
            200,
        ),
        entry(
            "discord",
            "Discord",
            "Discord",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            false,
            210,
        ),
        entry(
            "slack",
            "Slack",
            "Slack",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            false,
            220,
        ),
        entry(
            "yahoo",
            "Yahoo",
            "Yahoo",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            false,
            230,
        ),
        entry(
            "reddit",
            "Reddit",
            "Reddit",
            OauthProviderRegionGroup::Overseas,
            "oauth2",
            true,
            true,
            false,
            240,
        ),
        entry(
            "paypal",
            "PayPal",
            "PayPal",
            OauthProviderRegionGroup::Global,
            "oauth2",
            true,
            true,
            false,
            270,
        ),
    ]
}

pub fn catalog_entry_for_provider(provider_code: &str) -> Option<OauthProviderCatalogEntry> {
    let normalized = normalize_oauth_provider_code(provider_code)?;
    builtin_oauth_provider_catalog()
        .into_iter()
        .find(|entry| entry.provider_code == normalized)
}

/// Provider capabilities beyond login that the platform can advertise.
///
/// `content.publish` marks providers whose OAuth app can authorize a
/// resource account (a page/profile/channel) for publishing. The scopes are
/// requested only by the resource-authorization flow; they are never added to
/// the login surface.
pub fn builtin_content_publish_scopes(provider_code: &str) -> Vec<String> {
    let Some(normalized) = normalize_oauth_provider_code(provider_code) else {
        return Vec::new();
    };
    match normalized.as_str() {
        "linkedin" => vec![
            "w_member_social".to_string(),
            "openid".to_string(),
            "profile".to_string(),
            "email".to_string(),
        ],
        "facebook" => vec![
            "pages_show_list".to_string(),
            "pages_manage_posts".to_string(),
            "pages_read_engagement".to_string(),
            "instagram_basic".to_string(),
            "instagram_content_publish".to_string(),
        ],
        "twitter" => vec![
            "tweet.read".to_string(),
            "tweet.write".to_string(),
            "users.read".to_string(),
            "offline.access".to_string(),
        ],
        // Google is the OAuth app for YouTube uploads; the YouTube scope is
        // requested only by the resource-authorization flow.
        "google" => vec![GOOGLE_YOUTUBE_UPLOAD_SCOPE.to_string()],
        _ => Vec::new(),
    }
}

pub fn builtin_provider_capabilities(provider_code: &str) -> Vec<String> {
    let mut capabilities = vec!["login".to_string()];
    if !builtin_content_publish_scopes(provider_code).is_empty() {
        capabilities.push("content.publish".to_string());
    }
    capabilities
}

pub fn builtin_resource_account_kinds(provider_code: &str) -> Vec<String> {
    if builtin_content_publish_scopes(provider_code).is_empty() {
        Vec::new()
    } else {
        vec!["social_account".to_string()]
    }
}

pub fn provider_catalog_entry_to_json(
    entry: &OauthProviderCatalogEntry,
    login_enabled: bool,
) -> Value {
    json!({
        "providerCode": entry.provider_code,
        "providerName": entry.provider_name,
        "displayName": entry.display_name,
        "regionGroup": region_group_to_str(entry.region_group),
        "protocolFamily": entry.protocol_family,
        "supportsLogin": entry.supports_login,
        "supportsAccountLinking": entry.supports_account_linking,
        "supportsMiniProgram": entry.supports_mini_program,
        "loginEnabled": login_enabled,
        "supportedCapabilities": builtin_provider_capabilities(&entry.provider_code),
        "contentPublishScopes": builtin_content_publish_scopes(&entry.provider_code),
        "resourceAccountKinds": builtin_resource_account_kinds(&entry.provider_code),
        "sortOrder": entry.sort_order,
    })
}

pub fn oauth_provider_allowed(allowed_providers: &[String], provider_code: &str) -> bool {
    let Some(normalized) = normalize_oauth_provider_code(provider_code) else {
        return false;
    };

    if allowed_providers.is_empty() {
        return true;
    }

    allowed_providers.iter().any(|allowed| {
        normalize_oauth_provider_code(allowed).as_deref() == Some(normalized.as_str())
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "declarative constructor for fixed built-in provider catalog rows"
)]
fn entry(
    provider_code: &str,
    provider_name: &str,
    display_name: &str,
    region_group: OauthProviderRegionGroup,
    protocol_family: &str,
    supports_login: bool,
    supports_account_linking: bool,
    supports_mini_program: bool,
    sort_order: i32,
) -> OauthProviderCatalogEntry {
    OauthProviderCatalogEntry {
        provider_code: provider_code.to_string(),
        provider_name: provider_name.to_string(),
        display_name: display_name.to_string(),
        region_group,
        protocol_family: protocol_family.to_string(),
        supports_login,
        supports_account_linking,
        supports_mini_program,
        sort_order,
    }
}

fn region_group_to_str(region_group: OauthProviderRegionGroup) -> &'static str {
    match region_group {
        OauthProviderRegionGroup::Mainland => "mainland",
        OauthProviderRegionGroup::Overseas => "overseas",
        OauthProviderRegionGroup::Global => "global",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[test]
    fn unsupported_placeholder_providers_are_not_advertised() {
        let catalog = builtin_oauth_provider_catalog();
        let codes: Vec<&str> = catalog
            .iter()
            .map(|entry| entry.provider_code.as_str())
            .collect();
        for removed in ["instagram", "snapchat", "xiaomi"] {
            assert!(
                !codes.contains(&removed),
                "{removed} has no endpoints and must not be advertised"
            );
        }
        for required in ["apple", "alipay", "douyin", "wechat", "wechat_mini_program"] {
            assert!(
                codes.contains(&required),
                "{required} must stay in the catalog"
            );
        }
    }

    #[test]
    fn normalizes_common_provider_aliases() {
        assert_eq!(
            normalize_oauth_provider_code("Weixin"),
            Some("wechat".to_string())
        );
        assert_eq!(
            normalize_oauth_provider_code("X"),
            Some("twitter".to_string())
        );
        assert_eq!(
            normalize_oauth_provider_code("azure-ad"),
            Some("microsoft".to_string())
        );
        assert_eq!(
            normalize_oauth_provider_code("sdkwork-oauth"),
            Some("sdkwork".to_string())
        );
        assert!(
            builtin_oauth_provider_catalog()
                .iter()
                .any(|entry| entry.provider_code == "sdkwork"),
            "sdkwork provider must be present in built-in catalog",
        );
    }

    #[test]
    fn builtin_provider_codes_are_unique_and_sdkwork_uses_its_protocol_family() {
        let catalog = builtin_oauth_provider_catalog();
        let unique_codes = catalog
            .iter()
            .map(|entry| entry.provider_code.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(unique_codes.len(), catalog.len());

        let sdkwork = catalog_entry_for_provider("sdkwork").expect("sdkwork provider");
        assert_eq!(sdkwork.protocol_family, "sdkwork_oidc");

        for provider in [
            "google", "github", "wechat", "twitter", "facebook", "qq", "tiktok", "douyin",
        ] {
            let entry = catalog_entry_for_provider(provider)
                .unwrap_or_else(|| panic!("missing built-in provider {provider}"));
            assert!(entry.supports_login, "{provider} must support login");
            assert!(
                super::super::oauth_integration_exchange::builtin_authorization_endpoint(provider)
                    .is_some(),
                "{provider} must have an authorization endpoint",
            );
            assert!(
                super::super::oauth_integration_exchange::builtin_token_endpoint(provider)
                    .is_some(),
                "{provider} must have a token endpoint",
            );
        }
    }

    #[test]
    fn media_publish_capabilities_are_advertised_without_changing_login() {
        for provider in ["linkedin", "facebook", "twitter", "google"] {
            let capabilities = builtin_provider_capabilities(provider);
            assert!(
                capabilities.iter().any(|capability| capability == "login"),
                "{provider} must keep login"
            );
            assert!(
                capabilities
                    .iter()
                    .any(|capability| capability == "content.publish"),
                "{provider} must advertise content.publish"
            );
            assert!(
                !builtin_content_publish_scopes(provider).is_empty(),
                "{provider} must declare publish scopes"
            );
            assert_eq!(
                builtin_resource_account_kinds(provider),
                vec!["social_account".to_string()]
            );
        }

        // Providers without a public publishing API stay login-only.
        assert_eq!(builtin_provider_capabilities("github"), vec!["login"]);
        assert!(builtin_content_publish_scopes("github").is_empty());
        assert!(builtin_resource_account_kinds("github").is_empty());
    }
}
