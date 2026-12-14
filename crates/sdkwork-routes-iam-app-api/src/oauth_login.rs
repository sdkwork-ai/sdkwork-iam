use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};

use crate::{
    contacts::load_user_by_id,
    state::{LocalIamConfig, LocalIamUser},
    utils::{canonical_identity, current_timestamp_utc, new_iam_user_id, LOCAL_EPHEMERAL_SCOPE},
};
use sdkwork_iam_web_adapter::{
    builtin_oauth_provider_catalog, decide_oauth_account_association,
    exchange_oauth_authorization_code, exchange_wechat_mini_program_code,
    load_oauth_integration_exchange_context_for_app,
    load_oauth_integration_exchange_context_for_runtime_app, normalize_oauth_provider_code,
    oauth_login_allowed, provider_catalog_entry_to_json, AccountBindingPolicyDocument,
    LocalOAuthAuthority, LocalOAuthProviderProfile, OauthAccountAssociationOutcome,
    OauthAssociationChannel, OauthProviderCatalogEntry, OauthProviderRegionGroup,
};

#[derive(Clone)]
pub(crate) struct OAuthLoginContext {
    pub local_authority: LocalOAuthAuthority,
}

/// Why the inbound OAuth identity cannot be turned into a session yet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OAuthPhoneBindingReason {
    /// The provider returned no trusted phone number and the tenant requires
    /// every OAuth account to own a verified phone.
    MissingPhone,
    /// The provider phone already belongs to another IAM account, and the
    /// tenant does not allow silent linking on a provider-asserted phone.
    ExistingAccount,
}

impl OAuthPhoneBindingReason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::MissingPhone => "missing_phone",
            Self::ExistingAccount => "existing_account",
        }
    }
}

/// The pending association that a contact-ownership step must finish.
#[derive(Clone)]
pub(crate) struct OAuthPhoneBindingChallenge {
    pub profile: LocalOAuthProviderProfile,
    pub integration_id: String,
    pub reason: OAuthPhoneBindingReason,
    /// Channel whose ownership the person must prove before the association.
    pub channel: OauthAssociationChannel,
    pub masked_phone: Option<String>,
    pub masked_email: Option<String>,
}

/// Outcome of resolving one inbound OAuth identity.
#[derive(Clone)]
pub(crate) enum OAuthLoginResolution {
    User(Box<LocalIamUser>),
    PhoneBindingRequired(Box<OAuthPhoneBindingChallenge>),
    /// The provider subject is linked to another IAM account while the browser
    /// is signed in as a different user.
    AccountConflict,
}

impl OAuthLoginResolution {
    pub(crate) fn into_user(self, flow: &str) -> Result<LocalIamUser, String> {
        match self {
            Self::User(user) => Ok(*user),
            Self::PhoneBindingRequired(_) => Err(format!(
                "{flow} requires a phone-binding step before a session can be issued"
            )),
            Self::AccountConflict => Err("iam_oauth_account_link_conflict".to_string()),
        }
    }
}

impl OAuthLoginContext {
    pub fn new() -> Self {
        Self {
            local_authority: LocalOAuthAuthority::from_env(""),
        }
    }
}

pub(crate) async fn list_login_enabled_providers(
    pg: Option<&PgPool>,
    tenant_id: &str,
    runtime_app_id: Option<&str>,
    policy: &AccountBindingPolicyDocument,
    login_ctx: &OAuthLoginContext,
    official_account_login: Option<&sdkwork_iam_web_adapter::OfficialAccountLoginConfig>,
) -> Result<Vec<Value>, String> {
    if !policy.oauth_login.enabled {
        return Ok(Vec::new());
    }

    let mut enabled_codes = std::collections::BTreeSet::new();
    for provider in login_ctx.local_authority.enabled_provider_codes() {
        enabled_codes.insert(provider);
    }

    if let Some(pg) = pg {
        let rows = if tenant_id.is_empty() || tenant_id == LOCAL_EPHEMERAL_SCOPE {
            sqlx::query(
                "SELECT DISTINCT provider_code \
                 FROM iam_oauth_integration \
                 WHERE enabled = 1 AND status = 'active' \
                   AND ($1::text IS NULL OR app_id = $1 OR app_id = '0') \
                 LIMIT 200",
            )
            .bind(runtime_app_id)
            .fetch_all(pg)
            .await
        } else {
            sqlx::query(
                "SELECT DISTINCT provider_code \
                 FROM iam_oauth_integration \
                 WHERE tenant_id = $1 AND enabled = 1 AND status = 'active' \
                   AND ($2::text IS NULL OR app_id = $2 OR app_id = '0') \
                 LIMIT 200",
            )
            .bind(tenant_id)
            .bind(runtime_app_id)
            .fetch_all(pg)
            .await
        }
        .map_err(|error| format!("load oauth integrations failed: {error}"))?;
        for row in rows {
            if let Ok(provider_code) = row.try_get::<String, _>(0) {
                if let Some(normalized) = normalize_oauth_provider_code(&provider_code) {
                    enabled_codes.insert(normalized);
                }
            }
        }
    }

    let enabled_codes = enabled_codes.into_iter().collect::<Vec<_>>();
    let catalog_entries = match pg {
        Some(pg) => load_oauth_catalog_entries(pg, tenant_id, &enabled_codes).await?,
        None => std::collections::HashMap::new(),
    };
    let builtin_entries = builtin_oauth_provider_catalog()
        .into_iter()
        .map(|entry| (entry.provider_code.clone(), entry))
        .collect::<std::collections::HashMap<_, _>>();

    let mut items = Vec::new();
    for provider_code in enabled_codes {
        if !oauth_login_allowed(policy, Some(&provider_code)) {
            continue;
        }
        // A tenant-owned catalog row can add a provider the built-in catalog
        // does not know; for a built-in provider, the database row wins so an
        // operator can customize its name, region, or capabilities.
        let entry = catalog_entries
            .get(&provider_code)
            .or_else(|| builtin_entries.get(&provider_code));
        if let Some(entry) = entry.filter(|entry| entry.supports_login) {
            let mut item = provider_catalog_entry_to_json(entry, true);
            if entry.provider_code == "wechat" {
                if let Some(config) = official_account_login {
                    item["loginScope"] = Value::String(config.scope.as_str().to_string());
                    item["loginScopeSnsapi"] =
                        Value::String(config.scope.as_snsapi_scope().to_string());
                    if let Ok(association) = serde_json::to_value(&config.account_association) {
                        item["accountAssociation"] = association;
                    }
                    item["autoRegistrationEnabled"] = Value::Bool(config.auto_registration_enabled);
                    item["applicationLoginEnabled"] = Value::Bool(config.enabled);
                }
            }
            items.push(item);
        }
    }

    items.sort_by_key(|item| {
        item.get("sortOrder")
            .and_then(|v| v.as_i64())
            .unwrap_or(999)
    });
    Ok(items)
}

/// Load the tenant-visible provider catalog rows for the enabled provider codes.
///
/// The catalog table is the admin-editable source of provider metadata; the
/// built-in catalog remains the fallback for rows an operator never touched.
async fn load_oauth_catalog_entries(
    pg: &PgPool,
    tenant_id: &str,
    provider_codes: &[String],
) -> Result<std::collections::HashMap<String, OauthProviderCatalogEntry>, String> {
    if provider_codes.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    let owner_tenant_id = if tenant_id.trim().is_empty() || tenant_id == LOCAL_EPHEMERAL_SCOPE {
        "0"
    } else {
        tenant_id
    };
    let rows = sqlx::query(
        "SELECT provider_code, provider_name, provider_display_name, region_group, \
                protocol_family, supported_capabilities_json, sort_order \
         FROM iam_oauth_provider_catalog \
         WHERE status = 'active' \
           AND (owner_tenant_id = $1 OR owner_tenant_id = '0') \
           AND provider_code = ANY($2) \
         ORDER BY (owner_tenant_id = $1) DESC, sort_order, provider_code",
    )
    .bind(owner_tenant_id)
    .bind(provider_codes)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load oauth provider catalog failed: {error}"))?;

    let mut entries = std::collections::HashMap::new();
    for row in rows {
        let provider_code: String = row.get(0);
        if entries.contains_key(&provider_code) {
            continue;
        }
        let capabilities: Vec<String> =
            serde_json::from_str::<Vec<String>>(&row.get::<String, _>(5)).unwrap_or_default();
        let supports_login =
            capabilities.is_empty() || capabilities.iter().any(|capability| capability == "login");
        entries.insert(
            provider_code.clone(),
            OauthProviderCatalogEntry {
                provider_code,
                provider_name: row.get(1),
                display_name: row.get(2),
                region_group: oauth_provider_region_group_from_str(&row.get::<String, _>(3)),
                protocol_family: row.get(4),
                supports_login,
                supports_account_linking: capabilities
                    .iter()
                    .any(|capability| capability == "account_linking"),
                supports_mini_program: capabilities
                    .iter()
                    .any(|capability| capability == "mini_program"),
                sort_order: row.get(6),
            },
        );
    }
    Ok(entries)
}

fn oauth_provider_region_group_from_str(value: &str) -> OauthProviderRegionGroup {
    match value.trim().to_ascii_lowercase().as_str() {
        "mainland" => OauthProviderRegionGroup::Mainland,
        "overseas" => OauthProviderRegionGroup::Overseas,
        _ => OauthProviderRegionGroup::Global,
    }
}

pub(crate) async fn create_oauth_authorization_url(
    pg: Option<&PgPool>,
    _config: &LocalIamConfig,
    policy: &AccountBindingPolicyDocument,
    login_ctx: &OAuthLoginContext,
    tenant_id: &str,
    runtime_app_id: &str,
    environment: Option<&str>,
    provider: &str,
    redirect_uri: &str,
    state: Option<&str>,
    pkce_challenge: Option<&str>,
    scope: Option<&str>,
    resource_account_id: Option<&str>,
) -> Result<String, String> {
    let normalized = normalize_oauth_provider_code(provider)
        .ok_or_else(|| "OAuth provider is invalid".to_string())?;
    if !oauth_login_allowed(policy, Some(normalized.as_str())) {
        return Err("OAuth login is disabled for this provider".to_string());
    }

    if login_ctx
        .local_authority
        .provider_profile(&normalized)
        .is_some()
    {
        return login_ctx
            .local_authority
            .build_authorization_url(&normalized, redirect_uri, state);
    }

    if let Some(account_id) = resource_account_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let Some(pg) = pg else {
            return Err("OAuth resource account authorization requires a database".to_string());
        };
        let Some(context) = sdkwork_iam_web_adapter::load_oauth_resource_account_exchange_context(
            pg, tenant_id, account_id,
        )
        .await?
        else {
            return Err(format!(
                "OAuth resource account {account_id} is not available for login"
            ));
        };
        if context.provider_code != normalized {
            return Err(format!(
                "OAuth resource account {account_id} belongs to provider {}",
                context.provider_code
            ));
        }
        let url = build_client_authorization_url(
            pg,
            &context.tenant_id,
            &context.oauth_client_row_id,
            &context.provider_client_id,
            &normalized,
            redirect_uri,
            state,
            pkce_challenge,
            scope,
        )
        .await?
        .ok_or_else(|| {
            format!("OAuth resource account {account_id} is missing a provider authorization URL")
        })?;
        return Ok(url);
    }

    if let Some(pg) = pg {
        // A WeChat application may bind one of several official accounts that
        // share an integration. The authorization URL must name the client of
        // the account the application environment actually publishes through,
        // otherwise the callback exchanges the code against another AppID.
        if normalized == "wechat" {
            if let Some(context) = load_oauth_integration_exchange_context_for_runtime_app(
                pg,
                tenant_id,
                &normalized,
                Some(runtime_app_id),
                environment,
            )
            .await?
            {
                if let Some(url) = build_client_authorization_url(
                    pg,
                    &context.tenant_id,
                    &context.oauth_client_row_id,
                    &context.provider_client_id,
                    &normalized,
                    redirect_uri,
                    state,
                    pkce_challenge,
                    scope,
                )
                .await?
                {
                    return Ok(url);
                }
            }
        }
        if let Some(tenant_id) = find_active_integration_tenant_for_tenant(
            pg,
            tenant_id,
            &normalized,
            Some(runtime_app_id),
        )
        .await?
        {
            if let Some(url) = build_integration_authorization_url(
                pg,
                &tenant_id,
                &normalized,
                Some(runtime_app_id),
                redirect_uri,
                state,
                pkce_challenge,
                scope,
            )
            .await?
            {
                return Ok(url);
            }
        }
    }

    Err(format!("OAuth provider {normalized} is not configured"))
}

pub(crate) async fn resolve_oauth_login_user(
    pg: &PgPool,
    _config: &LocalIamConfig,
    policy: &AccountBindingPolicyDocument,
    login_ctx: &OAuthLoginContext,
    tenant_id: &str,
    runtime_app_id: &str,
    environment: Option<&str>,
    provider: &str,
    code: &str,
    redirect_uri: Option<&str>,
    pkce_verifier: Option<&str>,
    scope: Option<&str>,
    current_user_id: Option<&str>,
    resource_account_id: Option<&str>,
) -> Result<OAuthLoginResolution, String> {
    let normalized = normalize_oauth_provider_code(provider)
        .ok_or_else(|| "OAuth provider is invalid".to_string())?;
    if !oauth_login_allowed(policy, Some(normalized.as_str())) {
        return Err("OAuth login is disabled for this provider".to_string());
    }

    let (profile, integration_id) = if let Ok(profile) = login_ctx
        .local_authority
        .resolve_authorization_code(&normalized, code)
    {
        (profile, format!("local:{}", normalized))
    } else {
        // WeChat must use the official account the runtime application
        // environment is bound to; other providers keep the integration-app
        // resolution. `..._for_runtime_app` also falls back to the IAM-owned
        // integration when no Deploy binding exists.
        let exchange_context = if let Some(account_id) = resource_account_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            sdkwork_iam_web_adapter::load_oauth_resource_account_exchange_context(
                pg, tenant_id, account_id,
            )
            .await?
        } else if normalized == "wechat" {
            load_oauth_integration_exchange_context_for_runtime_app(
                pg,
                tenant_id,
                &normalized,
                Some(runtime_app_id),
                environment,
            )
            .await?
        } else {
            match find_active_integration_tenant_for_tenant(
                pg,
                tenant_id,
                &normalized,
                Some(runtime_app_id),
            )
            .await?
            {
                Some(integration_tenant_id) => {
                    load_oauth_integration_exchange_context_for_app(
                        pg,
                        &integration_tenant_id,
                        &normalized,
                        Some(runtime_app_id),
                        None,
                    )
                    .await?
                }
                None => None,
            }
        };
        let Some(ctx) = exchange_context else {
            return Err(
                "OAuth code exchange requires a configured local OAuth profile or provider integration"
                    .to_string(),
            );
        };
        if ctx.provider_code != normalized {
            return Err(format!(
                "OAuth provider {normalized} does not match the selected resource account provider {}",
                ctx.provider_code
            ));
        }
        let redirect_uri = redirect_uri
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                "OAuth redirectUri is required for configured provider integrations".to_string()
            })?;
        let profile =
            exchange_oauth_authorization_code(&ctx, code, redirect_uri, pkce_verifier, scope)
                .await?;
        (profile, ctx.integration_id.clone())
    };

    resolve_oauth_login_identity(
        pg,
        policy,
        tenant_id,
        &profile,
        &integration_id,
        current_user_id,
    )
    .await
}

pub(crate) async fn resolve_wechat_mini_program_login_user(
    pg: &PgPool,
    policy: &AccountBindingPolicyDocument,
    tenant_id: &str,
    runtime_app_id: &str,
    surface_code: Option<&str>,
    code: &str,
    phone_code: Option<&str>,
) -> Result<OAuthLoginResolution, String> {
    const PROVIDER: &str = "wechat_mini_program";
    if !oauth_login_allowed(policy, Some(PROVIDER)) {
        return Err("WeChat mini program login is disabled for this tenant".to_string());
    }
    let (mut profile, integration_id) =
        exchange_wechat_mini_program_code(pg, tenant_id, runtime_app_id, surface_code, code)
            .await?;
    // `getPhoneNumber` is an explicit, user-confirmed grant: WeChat has already
    // verified the SIM, so the number may anchor the account association.
    if let Some(phone_code) = phone_code.map(str::trim).filter(|value| !value.is_empty()) {
        let phone = sdkwork_iam_web_adapter::exchange_wechat_mini_program_phone_number(
            pg,
            tenant_id,
            runtime_app_id,
            surface_code,
            phone_code,
        )
        .await?;
        profile.phone = Some(phone);
        profile.phone_verified = true;
    }
    resolve_oauth_login_identity(pg, policy, tenant_id, &profile, &integration_id, None).await
}

/// Resolves an inbound OAuth identity to a session-bearing IAM user, or to the
/// phone-binding challenge that must run before a session may be issued.
///
/// Resolution order follows industry practice for multi-surface identity:
///
/// 1. an existing external-subject (or union-id) link always wins;
/// 2. a provider-verified phone may associate the external identity with the
///    account that already owns that phone, so a person who registered on the
///    PC keeps one account across every login surface;
/// 3. otherwise the OAuth registration policy decides between creating an
///    account and raising a phone-binding challenge.
pub(crate) async fn resolve_oauth_login_identity(
    pg: &PgPool,
    policy: &AccountBindingPolicyDocument,
    tenant_id: &str,
    profile: &LocalOAuthProviderProfile,
    integration_id: &str,
    current_user_id: Option<&str>,
) -> Result<OAuthLoginResolution, String> {
    if let Some(user_id) =
        find_user_id_by_oauth_subject(pg, tenant_id, integration_id, profile).await?
    {
        if let Some(user) = load_user_by_id(pg, tenant_id, &user_id).await? {
            // A signed-in browser authorizing a provider account that belongs
            // to another IAM user must not silently replace its session.
            if oauth_link_conflicts_with_current_user(current_user_id, &user.id) {
                return Ok(OAuthLoginResolution::AccountConflict);
            }
            let user = reload_user_after_profile_sync(pg, tenant_id, user, profile, integration_id)
                .await?;
            upsert_oauth_account_link(pg, &user, profile, integration_id, "oauth_login").await?;
            return Ok(OAuthLoginResolution::User(Box::new(user)));
        }
    }

    // The account link is per integration; the `iam_user_identity` row is the
    // tenant-wide openid mapping. A second official account (or a link row that
    // went inactive) must resolve to the same person, and a signed-in user must
    // not re-point an identity owned by someone else.
    if let Some(identity_user_id) =
        find_user_id_by_oauth_identity(pg, tenant_id, &profile.provider, &profile.subject).await?
    {
        if oauth_link_conflicts_with_current_user(current_user_id, &identity_user_id) {
            return Ok(OAuthLoginResolution::AccountConflict);
        }
        if let Some(user) = load_user_by_id(pg, tenant_id, &identity_user_id).await? {
            link_oauth_identity(pg, &user, profile).await?;
            let user = reload_user_after_profile_sync(pg, tenant_id, user, profile, integration_id)
                .await?;
            upsert_oauth_account_link(pg, &user, profile, integration_id, "identity_link").await?;
            return Ok(OAuthLoginResolution::User(Box::new(user)));
        }
    }

    // A signed-in user authorizing an unlinked provider account binds that
    // provider subject to the account they are already using, instead of
    // creating (or switching to) another account.
    if let Some(current_user_id) = current_user_id {
        if let Some(user) = load_user_by_id(pg, tenant_id, current_user_id).await? {
            link_oauth_identity(pg, &user, profile).await?;
            let user = reload_user_after_profile_sync(pg, tenant_id, user, profile, integration_id)
                .await?;
            upsert_oauth_account_link(pg, &user, profile, integration_id, "signed_in_link").await?;
            return Ok(OAuthLoginResolution::User(Box::new(user)));
        }
    }

    let channel = policy.oauth_login.account_association.channel;
    // A provider asserted phone and its verification state is trusted; an email
    // claim is never trusted on its own, because no provider in the supported
    // catalog proves mailbox ownership to IAM. The email channel therefore
    // always runs the ownership-proof challenge.
    let trusted_phone = if channel == OauthAssociationChannel::Phone {
        trusted_provider_phone(profile)
    } else {
        None
    };
    let matched_user_id = match trusted_phone {
        Some(phone) => {
            reject_phone_owned_by_unavailable_account(pg, tenant_id, phone).await?;
            find_user_id_by_phone(pg, tenant_id, phone).await?
        }
        None => None,
    };
    let existing_account_found = matched_user_id.is_some();

    match decide_oauth_account_association(policy, trusted_phone.is_some(), existing_account_found)
    {
        OauthAccountAssociationOutcome::LinkExistingAccount => {
            let user_id = matched_user_id
                .ok_or_else(|| "OAuth account association lost the matched account".to_string())?;
            let user = load_user_by_id(pg, tenant_id, &user_id)
                .await?
                .ok_or_else(|| {
                    "OAuth account association target account is unavailable".to_string()
                })?;
            link_oauth_identity(pg, &user, profile).await?;
            let user = reload_user_after_profile_sync(pg, tenant_id, user, profile, integration_id)
                .await?;
            upsert_oauth_account_link(pg, &user, profile, integration_id, "phone_association")
                .await?;
            Ok(OAuthLoginResolution::User(Box::new(user)))
        }
        OauthAccountAssociationOutcome::RegisterNewAccount => {
            let user = create_oauth_user(pg, tenant_id, integration_id, profile).await?;
            link_oauth_identity(pg, &user, profile).await?;
            upsert_oauth_account_link(pg, &user, profile, integration_id, "oauth_login").await?;
            Ok(OAuthLoginResolution::User(Box::new(user)))
        }
        OauthAccountAssociationOutcome::RequireOwnershipProof => Ok(
            OAuthLoginResolution::PhoneBindingRequired(Box::new(OAuthPhoneBindingChallenge {
                profile: profile.clone(),
                integration_id: integration_id.to_string(),
                reason: OAuthPhoneBindingReason::ExistingAccount,
                channel,
                masked_phone: trusted_phone.map(mask_phone),
                masked_email: profile.email.as_deref().map(mask_email),
            })),
        ),
        OauthAccountAssociationOutcome::RequireContactBinding => Ok(
            OAuthLoginResolution::PhoneBindingRequired(Box::new(OAuthPhoneBindingChallenge {
                profile: profile.clone(),
                integration_id: integration_id.to_string(),
                reason: OAuthPhoneBindingReason::MissingPhone,
                channel,
                masked_phone: None,
                masked_email: None,
            })),
        ),
        OauthAccountAssociationOutcome::RejectRegistrationDisabled => {
            Err("OAuth auto registration is disabled for this tenant".to_string())
        }
    }
}

/// Session-issuing variant for flows that cannot interrupt the user with a
/// phone-binding screen (for example the official-account follow-login
/// webhook). It fails when a binding step would be required.
pub(crate) async fn resolve_or_create_oauth_user(
    pg: &PgPool,
    policy: &AccountBindingPolicyDocument,
    tenant_id: &str,
    profile: &LocalOAuthProviderProfile,
    integration_id: &str,
) -> Result<LocalIamUser, String> {
    resolve_oauth_login_identity(pg, policy, tenant_id, profile, integration_id, None)
        .await?
        .into_user("OAuth login on a non-interactive surface")
}

/// Whether an existing provider link belongs to a different signed-in user.
fn oauth_link_conflicts_with_current_user(
    current_user_id: Option<&str>,
    linked_user_id: &str,
) -> bool {
    current_user_id.is_some_and(|current| current != linked_user_id)
}

/// The phone a provider asserted as verified, if any.
pub(crate) fn trusted_provider_phone(profile: &LocalOAuthProviderProfile) -> Option<&str> {
    if !profile.phone_verified {
        return None;
    }
    profile
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Tenant-scoped lookup of the account that owns a phone number.
pub(crate) async fn find_user_id_by_phone(
    pg: &PgPool,
    tenant_id: &str,
    phone: &str,
) -> Result<Option<String>, String> {
    sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_user \
         WHERE tenant_id = $1 AND phone = $2 \
           AND status = 'active' AND is_deleted = 0 \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(phone)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("lookup oauth phone association target failed: {error}"))
}

/// Tenant-scoped lookup of the account that owns an email address.
///
/// Emails are normalized to lower-case before they reach this lookup, and the
/// underlying column is unique per tenant, so an email owned by a disabled
/// account is still a collision rather than a registration opportunity.
pub(crate) async fn find_user_id_by_email(
    pg: &PgPool,
    tenant_id: &str,
    email: &str,
) -> Result<Option<String>, String> {
    sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_user \
         WHERE tenant_id = $1 AND LOWER(email) = LOWER($2) \
           AND status = 'active' AND is_deleted = 0 \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(email)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("lookup oauth email association target failed: {error}"))
}

/// Returns the status of the account that owns an email, whatever its state.
pub(crate) async fn email_owner_status(
    pg: &PgPool,
    tenant_id: &str,
    email: &str,
) -> Result<Option<String>, String> {
    sqlx::query_scalar::<_, String>(
        "SELECT status FROM iam_user \
         WHERE tenant_id = $1 AND LOWER(email) = LOWER($2) AND is_deleted = 0 \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(email)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("lookup oauth email owner failed: {error}"))
}

/// Returns the status of the account that owns a phone, whatever its state.
///
/// The phone column is unique per tenant, so a phone owned by a suspended or
/// disabled account still blocks registration: creating a second account would
/// violate the index and, worse, resurrect a disabled identity through a
/// different login surface. Callers use this to reject the sign-in cleanly.
pub(crate) async fn phone_owner_status(
    pg: &PgPool,
    tenant_id: &str,
    phone: &str,
) -> Result<Option<String>, String> {
    sqlx::query_scalar::<_, String>(
        "SELECT status FROM iam_user \
         WHERE tenant_id = $1 AND phone = $2 AND is_deleted = 0 \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(phone)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("lookup oauth phone owner failed: {error}"))
}

/// Rejects an OAuth identity whose verified phone belongs to an account that
/// cannot sign in.
async fn reject_phone_owned_by_unavailable_account(
    pg: &PgPool,
    tenant_id: &str,
    phone: &str,
) -> Result<(), String> {
    match phone_owner_status(pg, tenant_id, phone).await? {
        Some(status) if status == "active" => Ok(()),
        Some(_) => Err(
            "the phone number belongs to an account that is not available for sign-in".to_string(),
        ),
        None => Ok(()),
    }
}

fn mask_email(email: &str) -> String {
    let trimmed = email.trim();
    let Some((local, domain)) = trimmed.split_once('@') else {
        return "***".to_string();
    };
    let visible = local.chars().take(2).collect::<String>();
    format!("{visible}***@{domain}")
}

fn mask_phone(phone: &str) -> String {
    let digits = phone.chars().collect::<Vec<_>>();
    if digits.len() < 7 {
        return "*".repeat(digits.len());
    }
    let head = digits.iter().take(3).collect::<String>();
    let tail = digits.iter().skip(digits.len() - 4).collect::<String>();
    format!("{head}****{tail}")
}

async fn build_integration_authorization_url(
    pg: &PgPool,
    tenant_id: &str,
    provider_code: &str,
    runtime_app_id: Option<&str>,
    redirect_uri: &str,
    state: Option<&str>,
    pkce_challenge: Option<&str>,
    scope: Option<&str>,
) -> Result<Option<String>, String> {
    let row = sqlx::query(
        "SELECT c.provider_client_id, \
                COALESCE(c.authorization_endpoint_override, cat.authorization_endpoint) AS authorization_endpoint, \
                cat.default_scopes_json \
         FROM iam_oauth_integration i \
         JOIN iam_oauth_client c ON c.integration_id = i.id AND c.enabled = 1 AND c.status = 'active' \
         LEFT JOIN iam_oauth_provider_catalog cat ON cat.provider_code = i.provider_code AND cat.status = 'active' \
         WHERE i.tenant_id = $1 AND i.provider_code = $2 AND i.enabled = 1 AND i.status = 'active' \
           AND ($3::text IS NULL OR i.app_id = $3 OR i.app_id = '0') \
         ORDER BY CASE WHEN i.app_id = $3 THEN 0 ELSE 1 END, c.id LIMIT 1",
    )
    .bind(tenant_id)
    .bind(provider_code)
    .bind(runtime_app_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth integration failed: {error}"))?;

    let Some(row) = row else {
        return Ok(None);
    };

    let client_id: String = row.get(0);
    let authorization_endpoint: Option<String> = row.get(1);
    let default_scopes_json: String = row.get(2);
    build_provider_authorization_url(
        provider_code,
        &client_id,
        authorization_endpoint.as_deref(),
        &default_scopes_json,
        redirect_uri,
        state,
        pkce_challenge,
        scope,
    )
    .map(Some)
}

/// Builds an authorization URL for the exact OAuth client bound to an
/// application's official account.
async fn build_client_authorization_url(
    pg: &PgPool,
    tenant_id: &str,
    oauth_client_row_id: &str,
    provider_client_id: &str,
    provider_code: &str,
    redirect_uri: &str,
    state: Option<&str>,
    pkce_challenge: Option<&str>,
    scope: Option<&str>,
) -> Result<Option<String>, String> {
    let row = sqlx::query(
        "SELECT COALESCE(c.authorization_endpoint_override, cat.authorization_endpoint), \
                cat.default_scopes_json \
         FROM iam_oauth_client c \
         JOIN iam_oauth_integration i \
           ON i.tenant_id = c.tenant_id AND i.id = c.integration_id \
         LEFT JOIN iam_oauth_provider_catalog cat \
           ON cat.provider_code = i.provider_code AND cat.status = 'active' \
         WHERE c.tenant_id = $1 AND c.id = $2 AND c.provider_client_id = $3 \
           AND c.provider_code = $4 AND c.enabled = 1 AND c.status = 'active' \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(oauth_client_row_id)
    .bind(provider_client_id)
    .bind(provider_code)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load bound oauth client authorization endpoint failed: {error}"))?;
    let Some(row) = row else {
        return Err(format!(
            "the application's bound official account client is no longer usable for {provider_code}"
        ));
    };
    let authorization_endpoint: Option<String> = row.get(0);
    let default_scopes_json: String = row.try_get(1).unwrap_or_default();
    build_provider_authorization_url(
        provider_code,
        provider_client_id,
        authorization_endpoint.as_deref(),
        &default_scopes_json,
        redirect_uri,
        state,
        pkce_challenge,
        scope,
    )
    .map(Some)
}

fn build_provider_authorization_url(
    provider_code: &str,
    client_id: &str,
    authorization_endpoint: Option<&str>,
    default_scopes_json: &str,
    redirect_uri: &str,
    state: Option<&str>,
    pkce_challenge: Option<&str>,
    scope: Option<&str>,
) -> Result<String, String> {
    let authorization_endpoint = authorization_endpoint
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            sdkwork_iam_web_adapter::builtin_authorization_endpoint(provider_code)
                .map(str::to_string)
        })
        .ok_or_else(|| {
            format!("OAuth provider {provider_code} is missing authorization endpoint")
        })?;

    let requested_scope = resolve_wechat_mp_scope(provider_code, scope)?;
    let scope = requested_scope.unwrap_or_else(|| {
        let catalog_scopes =
            serde_json::from_str::<Vec<String>>(default_scopes_json).unwrap_or_default();
        // A catalog row may exist with an empty scope list (it was seeded
        // before the provider's scopes were known); fall back to the builtin
        // defaults instead of sending an empty scope the provider rejects.
        let scopes = if catalog_scopes.is_empty() {
            sdkwork_iam_web_adapter::builtin_default_scopes(provider_code)
        } else {
            catalog_scopes
        };
        scopes.join(" ")
    });
    let client_id_parameter = match provider_code {
        "wechat" | "wechat_open" => "appid",
        "douyin" | "tiktok" => "client_key",
        // Alipay's public-app authorization page names the application `app_id`.
        "alipay" => "app_id",
        _ => "client_id",
    };
    let mut params = vec![
        ("response_type".to_string(), "code".to_string()),
        (client_id_parameter.to_string(), client_id.to_string()),
        ("redirect_uri".to_string(), redirect_uri.to_string()),
    ];
    if let Some(state) = state.map(str::trim).filter(|value| !value.is_empty()) {
        params.push(("state".to_string(), state.to_string()));
    }
    if !scope.is_empty() {
        params.push(("scope".to_string(), scope));
    }
    if let Some(challenge) = pkce_challenge
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        params.push(("code_challenge".to_string(), challenge.to_string()));
        params.push(("code_challenge_method".to_string(), "S256".to_string()));
    }

    let mut authorization_url = append_query_parameters(&authorization_endpoint, &params);
    if provider_code == "wechat" {
        authorization_url.push_str("#wechat_redirect");
    }
    Ok(authorization_url)
}

/// Providers whose authorization endpoints accept PKCE (`code_challenge`
/// S256) and whose token endpoint accepts `code_verifier`. Providers not
/// listed (WeChat, QQ, Douyin, providers with undocumented PKCE support)
/// keep the standard flow: the exchange sends `code_verifier` only when
/// one was stored, so listing is additive and safe.
const OAUTH_PKCE_PROVIDERS: [&str; 7] = [
    "twitter",
    "google",
    "github",
    "microsoft",
    "apple",
    "linkedin",
    "discord",
];

pub(crate) fn create_oauth_pkce(provider: &str) -> Option<(String, String)> {
    let provider = normalize_oauth_provider_code(provider)?;
    if !OAUTH_PKCE_PROVIDERS.contains(&provider.as_str()) {
        return None;
    }
    let verifier = crate::tokens::generate_opaque_token("oauthpkce");
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    Some((verifier, challenge))
}

/// Resolves the authorization scope for WeChat official-account web
/// authorization.
///
/// Only `snsapi_base` (silent authorization: openid only) and
/// `snsapi_userinfo` (explicit consent page: nickname/avatar) are accepted;
/// anything else is rejected instead of silently sending an invalid scope to
/// WeChat. Other providers return `Ok(None)` and keep their catalog default.
fn resolve_wechat_mp_scope(
    provider_code: &str,
    scope: Option<&str>,
) -> Result<Option<String>, String> {
    if provider_code != "wechat" {
        return Ok(None);
    }
    let Some(scope) = scope.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    match scope {
        "snsapi_base" | "snsapi_userinfo" => Ok(Some(scope.to_string())),
        _ => Err(format!(
            "WeChat OAuth scope `{scope}` is invalid; use snsapi_base or snsapi_userinfo"
        )),
    }
}

pub(crate) async fn find_active_integration_tenant_for_tenant(
    pg: &PgPool,
    tenant_id: &str,
    provider_code: &str,
    runtime_app_id: Option<&str>,
) -> Result<Option<String>, String> {
    sqlx::query_scalar::<_, String>(
        "SELECT tenant_id FROM iam_oauth_integration \
         WHERE tenant_id = $1 AND provider_code = $2 AND enabled = 1 AND status = 'active' \
           AND ($3::text IS NULL OR app_id = $3 OR app_id = '0') \
         ORDER BY CASE WHEN app_id = $3 THEN 0 ELSE 1 END, tenant_id LIMIT 1",
    )
    .bind(tenant_id)
    .bind(provider_code)
    .bind(runtime_app_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("lookup tenant oauth integration failed: {error}"))
}

/// Finds the tenant-wide IAM user a provider subject already maps to.
///
/// `iam_user_identity` is unique per `(tenant, provider, subject)` while the
/// OAuth account link is per integration. Checking the identity first keeps a
/// second official account from creating a second IAM account for one person,
/// and keeps `link_oauth_identity` from silently re-pointing the row.
pub(crate) async fn find_user_id_by_oauth_identity(
    pg: &PgPool,
    tenant_id: &str,
    provider: &str,
    subject: &str,
) -> Result<Option<String>, String> {
    sqlx::query_scalar::<_, String>(
        "SELECT user_id FROM iam_user_identity \
         WHERE tenant_id = $1 AND provider = $2 AND subject = $3 \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(provider)
    .bind(subject)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("lookup oauth user identity failed: {error}"))
}

pub(crate) async fn find_user_id_by_oauth_subject(
    pg: &PgPool,
    tenant_id: &str,
    integration_id: &str,
    profile: &LocalOAuthProviderProfile,
) -> Result<Option<String>, String> {
    let subject_hash = hash_subject(&profile.subject);
    let row = sqlx::query(
        "SELECT user_id FROM iam_oauth_account_link \
         WHERE tenant_id = $1 AND integration_id = $2 AND provider_code = $3 \
           AND external_subject_hash = $4 \
           AND status = 'active' AND unlinked_at IS NULL \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(integration_id)
    .bind(&profile.provider)
    .bind(subject_hash)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("lookup oauth account link failed: {error}"))?;
    if let Some(row) = row {
        return Ok(Some(row.get(0)));
    }

    if let (Some(union_id), Some(union_scope_id)) = (
        profile.union_id.as_deref(),
        profile.union_scope_id.as_deref(),
    ) {
        let row = sqlx::query(
            "SELECT user_id FROM iam_oauth_account_link \
             WHERE tenant_id = $1 AND provider_union_scope_id = $2 \
               AND external_union_id_hash = $3 \
               AND status = 'active' AND unlinked_at IS NULL \
             LIMIT 1",
        )
        .bind(tenant_id)
        .bind(union_scope_id)
        .bind(hash_subject(union_id))
        .fetch_optional(pg)
        .await
        .map_err(|error| format!("lookup oauth union identity failed: {error}"))?;
        if let Some(row) = row {
            return Ok(Some(row.get(0)));
        }
    }

    Ok(None)
}

pub(crate) async fn create_oauth_user(
    pg: &PgPool,
    tenant_id: &str,
    integration_id: &str,
    profile: &LocalOAuthProviderProfile,
) -> Result<LocalIamUser, String> {
    let user_id = new_iam_user_id();
    let username = format!(
        "{}:{}:{}",
        profile.provider, integration_id, profile.subject
    );
    let display_name = profile
        .name
        .clone()
        .or_else(|| profile.email.clone())
        .unwrap_or_else(|| username.clone());
    let now = current_timestamp_utc();
    let email_verified = profile.email.is_some() as i32;
    // Only a provider-verified phone becomes the account's identity anchor.
    // An unverified claim is dropped instead of being stored as if the number
    // had been proven, because `iam_user.phone` is unique per tenant and is
    // what phone-based account association matches on.
    let phone = trusted_provider_phone(profile);
    let phone_verified = phone.is_some() as i32;

    sqlx::query(
        "INSERT INTO iam_user (id, tenant_id, username, display_name, email, phone, \
                email_verified, phone_verified, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'active', $9, $10)",
    )
    .bind(&user_id)
    .bind(tenant_id)
    .bind(&username)
    .bind(&display_name)
    .bind(&profile.email)
    .bind(phone)
    .bind(email_verified)
    .bind(phone_verified)
    .bind(&now)
    .bind(&now)
    .execute(pg)
    .await
    .map_err(|error| format!("create oauth user failed: {error}"))?;

    // An auto-registered OAuth account is a tenant member like any other
    // registered account: without the tenant_member row and the app_user
    // binding its sessions degrade to the iam:self fallback and password
    // login later rejects it for lack of tenant membership.
    sdkwork_iam_bootstrap::upsert_postgres_standard_roles(pg, tenant_id)
        .await
        .map_err(|error| format!("upsert standard roles failed: {error}"))?;
    let user = LocalIamUser {
        id: user_id.clone(),
        tenant_id: tenant_id.to_string(),
        username: username.clone(),
        display_name: display_name.clone(),
        email: profile.email.clone(),
        phone: phone.map(str::to_string),
        email_verified: email_verified != 0,
        phone_verified: phone_verified != 0,
        last_login_at: None,
        password_changed_at: None,
    };
    crate::directory::ensure_tenant_member_db(
        pg,
        tenant_id,
        &user.id,
        crate::directory::UserDirectoryGrant::RegisteredMember,
        &now,
    )
    .await?;
    crate::directory::ensure_tenant_user_role_binding_db(
        pg,
        tenant_id,
        &user.id,
        sdkwork_iam_context_service::APP_USER_ROLE_CODE,
        &now,
    )
    .await?;

    Ok(user)
}

pub(crate) async fn link_oauth_identity(
    pg: &PgPool,
    user: &LocalIamUser,
    profile: &LocalOAuthProviderProfile,
) -> Result<(), String> {
    let now = current_timestamp_utc();
    sqlx::query(
        "INSERT INTO iam_user_identity (id, tenant_id, user_id, provider, subject, email, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (tenant_id, provider, subject) DO UPDATE SET \
           user_id = EXCLUDED.user_id, \
           email = COALESCE(EXCLUDED.email, iam_user_identity.email)",
    )
    .bind(uuid::Uuid::now_v7().to_string())
    .bind(&user.tenant_id)
    .bind(&user.id)
    .bind(&profile.provider)
    .bind(&profile.subject)
    .bind(&profile.email)
    .bind(&now)
    .execute(pg)
    .await
    .map_err(|error| format!("upsert oauth user identity failed: {error}"))?;
    Ok(())
}

/// Stable account-link id for one (tenant, integration, provider, subject).
fn oauth_account_link_id(
    tenant_id: &str,
    integration_id: &str,
    provider: &str,
    subject: &str,
) -> String {
    format!("{tenant_id}:{integration_id}:{provider}:{subject}")
}

/// Whether a provider name may replace the user's current display name.
///
/// Only a name the previous synchronization itself put there is updated, so a
/// user or operator rename is never clobbered by a later provider value.
fn should_apply_synced_name(
    previously_synced: Option<&str>,
    current: &str,
    provider_name: &str,
) -> bool {
    let provider_name = provider_name.trim();
    !provider_name.is_empty() && provider_name != current && previously_synced == Some(current)
}

/// Synchronizes the provider profile's display name onto the linked account.
///
/// Runs before the link snapshot is rewritten: the snapshot holds the provider
/// name applied last time, which is the baseline this policy compares against.
async fn sync_oauth_display_name(
    pg: &PgPool,
    user: &LocalIamUser,
    profile: &LocalOAuthProviderProfile,
    integration_id: &str,
) -> Result<bool, String> {
    let Some(provider_name) = profile
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(false);
    };
    if provider_name == user.display_name {
        return Ok(false);
    }
    let link_id = oauth_account_link_id(
        &user.tenant_id,
        integration_id,
        &profile.provider,
        &profile.subject,
    );
    let previous = sqlx::query_scalar::<_, String>(
        "SELECT claim_snapshot_json FROM iam_oauth_account_link \
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&user.tenant_id)
    .bind(&link_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth link snapshot failed: {error}"))?;
    let previously_synced = previous
        .as_deref()
        .and_then(|snapshot| serde_json::from_str::<serde_json::Value>(snapshot).ok())
        .and_then(|snapshot| {
            snapshot
                .get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        });
    if !should_apply_synced_name(
        previously_synced.as_deref(),
        &user.display_name,
        provider_name,
    ) {
        return Ok(false);
    }
    sqlx::query(
        "UPDATE iam_user SET display_name = $1, updated_at = $2 \
         WHERE tenant_id = $3 AND id = $4",
    )
    .bind(provider_name)
    .bind(current_timestamp_utc())
    .bind(&user.tenant_id)
    .bind(&user.id)
    .execute(pg)
    .await
    .map_err(|error| format!("sync oauth display name failed: {error}"))?;
    Ok(true)
}

/// Applies the provider name and returns the refreshed user row when it changed.
///
/// The session is issued from the returned struct, so a stale display name
/// would otherwise reach the access-token profile until the next user load.
async fn reload_user_after_profile_sync(
    pg: &PgPool,
    tenant_id: &str,
    user: LocalIamUser,
    profile: &LocalOAuthProviderProfile,
    integration_id: &str,
) -> Result<LocalIamUser, String> {
    if !sync_oauth_display_name(pg, &user, profile, integration_id).await? {
        return Ok(user);
    }
    match load_user_by_id(pg, tenant_id, &user.id).await? {
        Some(updated) => Ok(updated),
        None => Ok(user),
    }
}

pub(crate) async fn upsert_oauth_account_link(
    pg: &PgPool,
    user: &LocalIamUser,
    profile: &LocalOAuthProviderProfile,
    integration_id: &str,
    link_source: &str,
) -> Result<(), String> {
    let now = current_timestamp_utc();
    let organization_id = primary_organization_id(pg, &user.tenant_id)
        .await
        .unwrap_or_else(|| format!("org_{}", user.tenant_id));
    let link_id = oauth_account_link_id(
        &user.tenant_id,
        integration_id,
        &profile.provider,
        &profile.subject,
    );
    let subject_hash = hash_subject(&profile.subject);
    let open_id_hash = profile.open_id.as_deref().map(hash_subject);
    let union_id_hash = profile.union_id.as_deref().map(hash_subject);
    let phone = trusted_provider_phone(profile);
    let phone_hash = phone.map(hash_subject);
    // `link_source` records which rule produced the link so operators can tell
    // a first-time OAuth registration from a phone-based association of an
    // account that already existed.
    sqlx::query(
        "INSERT INTO iam_oauth_account_link (\
            id, uuid, tenant_id, organization_id, user_id, provider_code, integration_id, \
            external_subject, external_subject_hash, external_open_id, external_open_id_hash, \
            external_union_id, external_union_id_hash, provider_union_scope_id, \
            external_account_display_snapshot, phone_hash, phone_verified, \
            link_source, linked_at, status, claim_snapshot_json, \
            created_at, updated_at\
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
                   $16, $17, $18, $19, 'active', $20, $19, $19) \
         ON CONFLICT (id) DO UPDATE SET \
           user_id = EXCLUDED.user_id, \
           integration_id = EXCLUDED.integration_id, \
           external_open_id = EXCLUDED.external_open_id, \
           external_open_id_hash = EXCLUDED.external_open_id_hash, \
           external_union_id = COALESCE(EXCLUDED.external_union_id, iam_oauth_account_link.external_union_id), \
           external_union_id_hash = COALESCE(EXCLUDED.external_union_id_hash, iam_oauth_account_link.external_union_id_hash), \
           provider_union_scope_id = COALESCE(EXCLUDED.provider_union_scope_id, iam_oauth_account_link.provider_union_scope_id), \
           external_account_display_snapshot = EXCLUDED.external_account_display_snapshot, \
           phone_hash = COALESCE(EXCLUDED.phone_hash, iam_oauth_account_link.phone_hash), \
           phone_verified = GREATEST(EXCLUDED.phone_verified, iam_oauth_account_link.phone_verified), \
           link_source = CASE \
             WHEN iam_oauth_account_link.link_source = 'oauth_login' THEN EXCLUDED.link_source \
             ELSE iam_oauth_account_link.link_source END, \
           status = 'active', \
           unlinked_at = NULL, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&link_id)
    .bind(uuid::Uuid::now_v7().to_string())
    .bind(&user.tenant_id)
    .bind(&organization_id)
    .bind(&user.id)
    .bind(&profile.provider)
    .bind(integration_id)
    .bind(&profile.subject)
    .bind(subject_hash)
    .bind(&profile.open_id)
    .bind(open_id_hash)
    .bind(&profile.union_id)
    .bind(union_id_hash)
    .bind(&profile.union_scope_id)
    .bind(profile.name.clone().or_else(|| profile.email.clone()))
    .bind(phone_hash)
    .bind(if phone.is_some() { 1 } else { 0 })
    .bind(link_source)
    .bind(&now)
    .bind(
        serde_json::to_string(profile)
            .unwrap_or_else(|_| "{}".to_string()),
    )
    .execute(pg)
    .await
    .map_err(|error| format!("upsert oauth account link failed: {error}"))?;
    Ok(())
}

async fn primary_organization_id(pg: &PgPool, tenant_id: &str) -> Option<String> {
    sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_organization \
         WHERE tenant_id = $1 AND status = 'active' \
         ORDER BY organization_kind, id LIMIT 1",
    )
    .bind(tenant_id)
    .fetch_optional(pg)
    .await
    .ok()
    .flatten()
}

fn hash_subject(subject: &str) -> String {
    let digest = Sha256::digest(subject.as_bytes());
    format!("{:x}", digest)
}

fn append_query_parameters(url: &str, params: &[(String, String)]) -> String {
    if params.is_empty() {
        return url.to_string();
    }
    let separator = if url.contains('?') { '&' } else { '?' };
    let query = params
        .iter()
        .map(|(key, value)| format!("{}={}", percent_encode(key), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{url}{separator}{query}")
}

fn percent_encode(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => ch.to_string(),
            _ => format!("%{:02X}", ch as u8),
        })
        .collect()
}

#[allow(dead_code)]
fn canonical_oauth_account(provider: &str, subject: &str) -> String {
    canonical_identity(&format!("{provider}:{subject}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_name_replaces_only_a_previously_synced_name() {
        // The name still equals the value the provider wrote last time.
        assert!(should_apply_synced_name(Some("小明"), "小明", "小明明"));
        // First link: the current name may be an operator choice.
        assert!(!should_apply_synced_name(None, "小明", "小明明"));
        // The person renamed the account after the last synchronization.
        assert!(!should_apply_synced_name(
            Some("小明"),
            "我的昵称",
            "小明明"
        ));
        // A blank provider name is never applied.
        assert!(!should_apply_synced_name(Some("小明"), "小明", "  "));
        // Identical names need no write.
        assert!(!should_apply_synced_name(Some("小明"), "小明", "小明"));
    }

    #[test]
    fn account_link_id_is_stable_per_tenant_integration_subject() {
        assert_eq!(
            oauth_account_link_id("100001", "iamoi-1", "wechat", "openid-1"),
            "100001:iamoi-1:wechat:openid-1"
        );
    }

    #[test]
    fn provider_authorization_urls_use_each_platforms_client_parameter() {
        let url = build_provider_authorization_url(
            "alipay",
            "2021000000000000",
            None,
            "[]",
            "https://app.example.com/oauth/callback",
            Some("state-1"),
            None,
            Some("auth_user"),
        )
        .expect("alipay url");
        assert!(url.contains("app_id=2021000000000000"), "{url}");
        assert!(!url.contains("client_id="), "{url}");

        let wechat = build_provider_authorization_url(
            "wechat",
            "wx1234567890",
            None,
            "[]",
            "https://app.example.com/oauth/callback",
            None,
            None,
            Some("snsapi_base"),
        )
        .expect("wechat url");
        assert!(wechat.contains("appid=wx1234567890"), "{wechat}");
        assert!(wechat.ends_with("#wechat_redirect"), "{wechat}");

        let douyin = build_provider_authorization_url(
            "douyin",
            "aw1234567890",
            None,
            "[]",
            "https://app.example.com/oauth/callback",
            None,
            None,
            None,
        )
        .expect("douyin url");
        assert!(douyin.contains("client_key=aw1234567890"), "{douyin}");
    }

    #[test]
    fn empty_catalog_scopes_fall_back_to_builtin_defaults() {
        let url = build_provider_authorization_url(
            "amazon",
            "amzn1.application-oa2-client",
            None,
            "[]",
            "https://app.example.com/oauth/callback",
            None,
            None,
            None,
        )
        .expect("amazon url");
        assert!(url.contains("scope=profile"), "{url}");
    }

    #[test]
    fn known_pkce_providers_get_pkce_and_others_keep_standard_flow() {
        for provider in OAUTH_PKCE_PROVIDERS {
            let (verifier, challenge) =
                create_oauth_pkce(provider).expect("PKCE provider must issue a pair");
            assert!(verifier.len() >= 43, "{provider} verifier too short");
            assert!(
                !challenge.contains('='),
                "{provider} challenge must be base64url"
            );
            assert_eq!(challenge.len(), 43, "{provider} S256 challenge length");
        }

        for provider in ["wechat", "facebook", "qq", "tiktok", "douyin", "alipay"] {
            assert!(
                create_oauth_pkce(provider).is_none(),
                "unexpected PKCE for {provider}"
            );
        }
    }

    #[test]
    fn a_signed_in_user_conflicts_with_a_link_owned_by_another_account() {
        assert!(oauth_link_conflicts_with_current_user(
            Some("current-user"),
            "other-user"
        ));
        assert!(!oauth_link_conflicts_with_current_user(
            Some("current-user"),
            "current-user"
        ));
        // No signed-in user: an existing link may sign that owner in.
        assert!(!oauth_link_conflicts_with_current_user(None, "other-user"));
    }

    #[test]
    fn wechat_scope_resolver_accepts_only_base_and_userinfo() {
        assert_eq!(
            resolve_wechat_mp_scope("wechat", Some("snsapi_base")),
            Ok(Some("snsapi_base".to_string()))
        );
        assert_eq!(
            resolve_wechat_mp_scope("wechat", Some("snsapi_userinfo")),
            Ok(Some("snsapi_userinfo".to_string()))
        );
        assert_eq!(
            resolve_wechat_mp_scope("wechat", Some("  snsapi_base  ")),
            Ok(Some("snsapi_base".to_string()))
        );
        assert_eq!(resolve_wechat_mp_scope("wechat", None), Ok(None));
        assert_eq!(resolve_wechat_mp_scope("wechat", Some("  ")), Ok(None));

        let error = resolve_wechat_mp_scope("wechat", Some("snsapi_login"))
            .expect_err("invalid scope must fail");
        assert!(error.contains("snsapi_base"));
        assert!(error.contains("snsapi_userinfo"));

        // Other providers keep their catalog default scope.
        assert_eq!(
            resolve_wechat_mp_scope("wechat_open", Some("snsapi_base")),
            Ok(None)
        );
        assert_eq!(resolve_wechat_mp_scope("google", Some("email")), Ok(None));
    }
}
