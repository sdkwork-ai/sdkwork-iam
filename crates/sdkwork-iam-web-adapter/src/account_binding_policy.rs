use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

pub const IAM_ACCOUNT_BINDING_POLICY_CODE: &str = "iam.account_binding";

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContactBindingPolicy {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub email_enabled: bool,
    #[serde(default = "default_true")]
    pub phone_enabled: bool,
    #[serde(default = "default_true")]
    pub email_change_enabled: bool,
    #[serde(default = "default_true")]
    pub phone_change_enabled: bool,
    #[serde(default)]
    pub email_unbind_enabled: bool,
    #[serde(default)]
    pub phone_unbind_enabled: bool,
    #[serde(default = "default_true")]
    pub require_verification: bool,
}

/// Phone-based account association policy for inbound OAuth login.
///
/// Multi-surface products let a person sign in from a PC browser, a WeChat
/// mini program, an official account, or any other OAuth provider. The phone
/// number is the one stable identifier those surfaces share, so this policy
/// decides whether a provider-verified phone may be used to associate the
/// external identity with an existing IAM account instead of fabricating a
/// duplicate account on every new surface.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OauthLoginPhoneAssociationPolicy {
    /// Master switch. When disabled, the provider phone never associates an
    /// external identity with an existing account, and a phone that already
    /// belongs to another account downgrades to the ownership-proof step
    /// instead of creating a second account on the same phone.
    #[serde(default)]
    pub enabled: bool,
    /// When the provider asserts a verified phone that matches an existing
    /// account, link and sign in directly. When disabled the person must
    /// prove control of the phone with a verification code before the link is
    /// created, which is the defence against provider-side phone spoofing.
    #[serde(default = "default_true")]
    pub auto_link_verified_phone: bool,
    /// Force the phone-binding step for OAuth identities that carry no
    /// trusted phone number, so every account ends up with a verified phone.
    #[serde(default)]
    pub require_phone_binding: bool,
}

impl Default for OauthLoginPhoneAssociationPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_link_verified_phone: true,
            require_phone_binding: false,
        }
    }
}

/// The contact channel a provider-asserted identity proves ownership through.
///
/// Multi-surface products associate an inbound OAuth identity with an existing
/// account by matching a contact the person can prove they own. Phone and email
/// are the two channels IAM supports; the channel is tenant/application
/// configuration, never client input, so a login cannot downgrade from a
/// verified-phone association to an unverified email one.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OauthAssociationChannel {
    #[default]
    Phone,
    Email,
}

impl OauthAssociationChannel {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Email => "email",
        }
    }

    #[must_use]
    pub const fn verification_scene(self) -> &'static str {
        match self {
            Self::Phone => "OAUTH_PHONE_BINDING",
            Self::Email => "OAUTH_EMAIL_BINDING",
        }
    }
}

/// Generalizes the phone-only association policy to the channel IAM is
/// configured to verify.
///
/// `phone_association` remains on [`OauthLoginPolicy`] as the compatibility
/// input for documents persisted before this field existed. New writes always
/// persist `account_association`; readers project the legacy field into it when
/// the new field is absent, so an existing deployment keeps its behavior.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OauthLoginAccountAssociationPolicy {
    /// Master switch for associating an inbound OAuth identity with an existing
    /// IAM account instead of creating a duplicate.
    #[serde(default)]
    pub enabled: bool,
    /// Channel whose ownership the person must prove before the association.
    #[serde(default)]
    pub channel: OauthAssociationChannel,
    /// When the provider asserts a verified contact on the configured channel,
    /// link and sign in directly. Off means the person proves ownership first.
    #[serde(default = "default_true")]
    pub auto_link_verified_contact: bool,
    /// Force the ownership-proof step even when the provider supplies no
    /// trusted contact. An email association always needs the step because
    /// OAuth providers do not assert a verified IAM email.
    #[serde(default)]
    pub require_contact_binding: bool,
}

impl Default for OauthLoginAccountAssociationPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: OauthAssociationChannel::Phone,
            auto_link_verified_contact: true,
            require_contact_binding: false,
        }
    }
}

impl From<&OauthLoginPhoneAssociationPolicy> for OauthLoginAccountAssociationPolicy {
    fn from(legacy: &OauthLoginPhoneAssociationPolicy) -> Self {
        Self {
            enabled: legacy.enabled,
            channel: OauthAssociationChannel::Phone,
            auto_link_verified_contact: legacy.auto_link_verified_phone,
            require_contact_binding: legacy.require_phone_binding,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OauthLoginPolicy {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub allowed_providers: Vec<String>,
    #[serde(default = "default_true")]
    pub auto_registration_enabled: bool,
    /// Tenant-level switch for WeChat official-account web authorization.
    ///
    /// The App Center may narrow this per application, but it can never enable
    /// the entry when the tenant turned it off. Defaults to `true` so a policy
    /// document persisted before this field existed keeps its behavior.
    #[serde(default = "default_true")]
    pub wechat_official_account_enabled: bool,
    /// Deprecated compatibility input (`phoneAssociation`). New writes use
    /// [`Self::account_association`]; readers mirror this value into it when the
    /// new field is absent.
    #[serde(default)]
    pub phone_association: OauthLoginPhoneAssociationPolicy,
    #[serde(default)]
    pub account_association: OauthLoginAccountAssociationPolicy,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OauthBindingPolicy {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub self_service_link_enabled: bool,
    #[serde(default)]
    pub self_service_unlink_enabled: bool,
    #[serde(default)]
    pub allowed_providers: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountBindingPolicyDocument {
    #[serde(default)]
    pub contact_binding: ContactBindingPolicy,
    #[serde(default)]
    pub oauth_login: OauthLoginPolicy,
    #[serde(default)]
    pub oauth_binding: OauthBindingPolicy,
    /// Login/registration-time required bindings.
    ///
    /// This section is owned by the normalized
    /// `iam_login_binding_requirement` table when it is available; the JSON
    /// copy inside `iam_policy.policy_json` stays as an audit-friendly mirror
    /// and as the compatibility input for older deployments. The rules use
    /// open channel identifiers (`phone`, `email`, `wechat`, `oauth:<provider>`)
    /// so adding a new binding channel never needs a schema migration.
    #[serde(default)]
    pub login_binding: LoginBindingPolicy,
}

/// One required binding for a login/registration phase.
///
/// `phase` is `login` or `register` today; the database and parser accept any
/// bounded lowercase identifier so a future phase can reuse the same table.
/// `channel` is a catalog channel: `phone`, `email`, `wechat`, or
/// `oauth:<provider>` for any OAuth provider code the IAM catalog supports.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoginBindingRule {
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub channel: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoginBindingPolicy {
    #[serde(default)]
    pub rules: Vec<LoginBindingRule>,
}

#[derive(Clone, Debug, Default)]
pub struct AccountBindingPolicyOverrides {
    pub contact_binding_enabled: Option<bool>,
    pub oauth_binding_enabled: Option<bool>,
    pub oauth_login_enabled: Option<bool>,
}

impl Default for OauthLoginPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            allowed_providers: Vec::new(),
            auto_registration_enabled: true,
            wechat_official_account_enabled: true,
            phone_association: OauthLoginPhoneAssociationPolicy::default(),
            account_association: OauthLoginAccountAssociationPolicy::default(),
        }
    }
}

fn default_true() -> bool {
    true
}

pub fn default_account_binding_policy() -> AccountBindingPolicyDocument {
    AccountBindingPolicyDocument {
        contact_binding: ContactBindingPolicy {
            enabled: true,
            email_enabled: true,
            phone_enabled: true,
            email_change_enabled: true,
            phone_change_enabled: true,
            email_unbind_enabled: false,
            phone_unbind_enabled: false,
            require_verification: true,
        },
        oauth_login: OauthLoginPolicy {
            enabled: false,
            allowed_providers: Vec::new(),
            auto_registration_enabled: true,
            wechat_official_account_enabled: true,
            phone_association: OauthLoginPhoneAssociationPolicy {
                enabled: false,
                auto_link_verified_phone: true,
                require_phone_binding: false,
            },
            account_association: OauthLoginAccountAssociationPolicy::default(),
        },
        oauth_binding: OauthBindingPolicy {
            enabled: false,
            self_service_link_enabled: false,
            self_service_unlink_enabled: false,
            allowed_providers: Vec::new(),
        },
        login_binding: LoginBindingPolicy::default(),
    }
}

pub fn account_binding_policy_to_json(policy: &AccountBindingPolicyDocument) -> Value {
    serde_json::to_value(policy).unwrap_or_else(|_| json!({}))
}

pub fn parse_account_binding_policy(value: &Value) -> AccountBindingPolicyDocument {
    let mut policy = serde_json::from_value::<AccountBindingPolicyDocument>(value.clone())
        .unwrap_or_else(|_| default_account_binding_policy());
    // Older documents only carry `phoneAssociation`. Projecting it into the
    // channel-general field keeps an existing deployment's silent-link and
    // required-binding behavior instead of silently disabling association when
    // the new field is absent.
    let has_account_association = value
        .get("oauthLogin")
        .and_then(Value::as_object)
        .is_some_and(|oauth_login| oauth_login.contains_key("accountAssociation"));
    if !has_account_association {
        policy.oauth_login.account_association =
            OauthLoginAccountAssociationPolicy::from(&policy.oauth_login.phone_association);
    }
    policy.login_binding = normalize_login_binding_policy(policy.login_binding);
    policy
}

/// Normalizes one login-binding rule.
///
/// Returns `None` for an unknown phase or an unusable channel so a legacy or
/// hand-edited policy document cannot inject an unsatisfiable requirement
/// (which would lock the user out) or arbitrary text into the policy table.
pub fn normalize_login_binding_rule(rule: &LoginBindingRule) -> Option<LoginBindingRule> {
    let phase = normalize_login_binding_phase(&rule.phase)?;
    let channel = normalize_login_binding_channel(&rule.channel)?;
    Some(LoginBindingRule { phase, channel })
}

pub fn normalize_login_binding_phase(raw: &str) -> Option<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.is_empty() || normalized.len() > 32 {
        return None;
    }
    if !normalized
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return None;
    }
    if !normalized.as_bytes()[0].is_ascii_lowercase() {
        return None;
    }
    Some(normalized)
}

/// Normalizes a binding channel identifier.
///
/// * `phone` — a verified phone number on the account
/// * `email` — a verified email address on the account
/// * `wechat` — any active WeChat OAuth link (official account, mini program or
///   open platform), i.e. the "scan WeChat QR to bind" channel
/// * `oauth:<provider>` — one specific OAuth provider code
pub fn normalize_login_binding_channel(raw: &str) -> Option<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "phone" => return Some("phone".to_owned()),
        "email" => return Some("email".to_owned()),
        "wechat" => return Some("wechat".to_owned()),
        _ => {}
    }
    let provider = normalized.strip_prefix("oauth:")?;
    let provider = crate::oauth_provider_catalog::normalize_oauth_provider_code(provider)?;
    Some(format!("oauth:{provider}"))
}

/// Canonicalizes a rule list: valid rules only, trimmed, de-duplicated and
/// deterministically ordered by `(phase, channel)`.
pub fn normalize_login_binding_policy(policy: LoginBindingPolicy) -> LoginBindingPolicy {
    let mut rules = policy
        .rules
        .iter()
        .filter_map(normalize_login_binding_rule)
        .collect::<Vec<_>>();
    rules.sort_by(|left, right| {
        left.phase
            .cmp(&right.phase)
            .then_with(|| left.channel.cmp(&right.channel))
    });
    rules.dedup_by(|left, right| left.phase == right.phase && left.channel == right.channel);
    LoginBindingPolicy { rules }
}

/// Parses the admin `loginBinding` patch section strictly.
///
/// Unlike the tolerant reader for persisted documents, an admin write must not
/// silently drop an invalid channel: a typo would otherwise save a policy that
/// looks enabled but never enforces the intended binding. The accepted shape is
/// `{ "rules": [{ "phase": "login", "channel": "phone" }] }`.
pub fn parse_login_binding_policy(value: &Value) -> Result<LoginBindingPolicy, String> {
    let Some(object) = value.as_object() else {
        return Err("loginBinding must be an object with a rules array".to_owned());
    };
    let rules_value = object
        .get("rules")
        .cloned()
        .unwrap_or_else(|| json!([]));
    if !rules_value.is_array() {
        return Err("loginBinding.rules must be an array".to_owned());
    }
    let rules: Vec<LoginBindingRule> = serde_json::from_value(rules_value)
        .map_err(|error| format!("loginBinding.rules is invalid: {error}"))?;
    if rules.len() > 64 {
        return Err("loginBinding.rules must include at most 64 items".to_owned());
    }
    let mut normalized = Vec::with_capacity(rules.len());
    for rule in &rules {
        let normalized_rule = normalize_login_binding_rule(rule).ok_or_else(|| {
            format!(
                "loginBinding rule has an unsupported phase or channel: phase={:?}, channel={:?}",
                rule.phase, rule.channel
            )
        })?;
        normalized.push(normalized_rule);
    }
    Ok(normalize_login_binding_policy(LoginBindingPolicy {
        rules: normalized,
    }))
}

/// Returns the required channels for one phase, already normalized.
pub fn required_login_binding_channels(policy: &AccountBindingPolicyDocument, phase: &str) -> Vec<String> {
    let Some(phase) = normalize_login_binding_phase(phase) else {
        return Vec::new();
    };
    let mut channels = policy
        .login_binding
        .rules
        .iter()
        .filter(|rule| rule.phase == phase)
        .filter_map(|rule| normalize_login_binding_channel(&rule.channel))
        .collect::<Vec<_>>();
    channels.sort();
    channels.dedup();
    channels
}

/// True when a user with the given verified contacts and active OAuth provider
/// codes satisfies one required binding channel.
pub fn login_binding_channel_satisfied(
    channel: &str,
    phone_verified: bool,
    email_verified: bool,
    oauth_providers: &[String],
) -> bool {
    match channel {
        "phone" => phone_verified,
        "email" => email_verified,
        "wechat" => oauth_providers.iter().any(|provider| {
            matches!(
                provider.to_ascii_lowercase().as_str(),
                "wechat" | "wechat_mini_program" | "wechat_open"
            )
        }),
        other => other.strip_prefix("oauth:").is_some_and(|required_provider| {
            oauth_providers.iter().any(|provider| {
                crate::oauth_provider_catalog::normalize_oauth_provider_code(provider).as_deref()
                    == Some(required_provider)
            })
        }),
    }
}

pub fn merge_account_binding_policy(
    stored: AccountBindingPolicyDocument,
    overrides: &AccountBindingPolicyOverrides,
) -> AccountBindingPolicyDocument {
    let mut policy = stored;
    if let Some(enabled) = overrides.contact_binding_enabled {
        policy.contact_binding.enabled = enabled;
    }
    if let Some(enabled) = overrides.oauth_binding_enabled {
        policy.oauth_binding.enabled = enabled;
    }
    if let Some(enabled) = overrides.oauth_login_enabled {
        policy.oauth_login.enabled = enabled;
    }
    policy
}

pub async fn load_account_binding_policy(
    pg: &PgPool,
    tenant_id: &str,
) -> Result<AccountBindingPolicyDocument, String> {
    let row = sqlx::query_scalar::<_, String>(
        "SELECT policy_json FROM iam_policy \
         WHERE tenant_id = $1 AND code = $2 AND status = 'active' \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(IAM_ACCOUNT_BINDING_POLICY_CODE)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load account binding policy failed: {error}"))?;

    let Some(raw) = row else {
        // A tenant without a policy row uses the platform default. Orphan
        // requirement rows left behind by a partial cleanup must not enable a
        // policy the tenant does not have.
        return Ok(default_account_binding_policy());
    };
    let mut policy = serde_json::from_str::<AccountBindingPolicyDocument>(&raw)
        .map_err(|error| format!("decode account binding policy failed: {error}"))?;
    policy.login_binding = normalize_login_binding_policy(policy.login_binding);
    // The normalized requirement rows are the runtime authority. The JSON
    // mirror inside `policy_json` is written in the same transaction; when the
    // table is unavailable (a deployment that has not applied the migration
    // yet) the mirror still keeps the saved requirement usable.
    if let Ok(rules) = load_login_binding_rules(pg, tenant_id).await {
        policy.login_binding = normalize_login_binding_policy(LoginBindingPolicy { rules });
    }
    Ok(policy)
}

pub async fn save_account_binding_policy(
    pg: &PgPool,
    tenant_id: &str,
    policy: &AccountBindingPolicyDocument,
) -> Result<(), String> {
    let now = chrono::Utc::now();
    let mut normalized = policy.clone();
    normalized.login_binding = normalize_login_binding_policy(normalized.login_binding);
    let policy_json = serde_json::to_string(&normalized)
        .map_err(|error| format!("serialize account binding policy failed: {error}"))?;
    let policy_id = format!("{tenant_id}:account_binding");

    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin account binding policy transaction failed: {error}"))?;
    sqlx::query(
        "INSERT INTO iam_policy (id, tenant_id, code, name, policy_json, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'active', $6, $6) \
         ON CONFLICT (tenant_id, code) DO UPDATE SET \
           policy_json = EXCLUDED.policy_json, \
           name = EXCLUDED.name, \
           status = 'active', \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&policy_id)
    .bind(tenant_id)
    .bind(IAM_ACCOUNT_BINDING_POLICY_CODE)
    .bind("Account binding policy")
    .bind(policy_json)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("save account binding policy failed: {error}"))?;

    // Replace the tenant's normalized requirements atomically with the policy
    // document. Future channels/phases are plain rows, so no migration is
    // needed to add a requirement.
    sqlx::query("DELETE FROM iam_login_binding_requirement WHERE tenant_id = $1")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("replace login binding requirements failed: {error}"))?;
    for rule in &normalized.login_binding.rules {
        sqlx::query(
            "INSERT INTO iam_login_binding_requirement \
             (tenant_id, phase, channel, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $4) \
             ON CONFLICT (tenant_id, phase, channel) DO UPDATE SET updated_at = EXCLUDED.updated_at",
        )
        .bind(tenant_id)
        .bind(&rule.phase)
        .bind(&rule.channel)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("save login binding requirement failed: {error}"))?;
    }
    tx.commit()
        .await
        .map_err(|error| format!("commit account binding policy transaction failed: {error}"))?;

    Ok(())
}

async fn load_login_binding_rules(
    pg: &PgPool,
    tenant_id: &str,
) -> Result<Vec<LoginBindingRule>, String> {
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT phase, channel FROM iam_login_binding_requirement \
         WHERE tenant_id = $1 ORDER BY phase, channel",
    )
    .bind(tenant_id)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load login binding requirements failed: {error}"))?;
    Ok(rows
        .into_iter()
        .map(|(phase, channel)| LoginBindingRule { phase, channel })
        .collect())
}

pub fn contact_binding_allowed(
    policy: &AccountBindingPolicyDocument,
    kind: ContactBindingActionKind,
) -> bool {
    if !policy.contact_binding.enabled {
        return false;
    }

    match kind {
        ContactBindingActionKind::BindEmail | ContactBindingActionKind::ChangeEmail => {
            policy.contact_binding.email_enabled
                && (kind != ContactBindingActionKind::ChangeEmail
                    || policy.contact_binding.email_change_enabled)
        }
        ContactBindingActionKind::UnbindEmail => {
            policy.contact_binding.email_enabled && policy.contact_binding.email_unbind_enabled
        }
        ContactBindingActionKind::BindPhone | ContactBindingActionKind::ChangePhone => {
            policy.contact_binding.phone_enabled
                && (kind != ContactBindingActionKind::ChangePhone
                    || policy.contact_binding.phone_change_enabled)
        }
        ContactBindingActionKind::UnbindPhone => {
            policy.contact_binding.phone_enabled && policy.contact_binding.phone_unbind_enabled
        }
    }
}

pub fn oauth_binding_allowed(
    policy: &AccountBindingPolicyDocument,
    action: OauthBindingActionKind,
    provider_code: Option<&str>,
) -> bool {
    if !policy.oauth_binding.enabled {
        return false;
    }

    let provider_allowed = provider_code
        .map(|provider| {
            policy.oauth_binding.allowed_providers.is_empty()
                || policy
                    .oauth_binding
                    .allowed_providers
                    .iter()
                    .any(|allowed| allowed.eq_ignore_ascii_case(provider))
        })
        .unwrap_or(true);

    if !provider_allowed {
        return false;
    }

    match action {
        OauthBindingActionKind::List => true,
        OauthBindingActionKind::Link => policy.oauth_binding.self_service_link_enabled,
        OauthBindingActionKind::Unlink => policy.oauth_binding.self_service_unlink_enabled,
    }
}

pub fn oauth_login_allowed(
    policy: &AccountBindingPolicyDocument,
    provider_code: Option<&str>,
) -> bool {
    if !policy.oauth_login.enabled {
        return false;
    }

    if provider_code.is_some_and(|provider| provider.eq_ignore_ascii_case("wechat"))
        && !policy.oauth_login.wechat_official_account_enabled
    {
        return false;
    }

    provider_code
        .map(|provider| {
            crate::oauth_provider_catalog::oauth_provider_allowed(
                &policy.oauth_login.allowed_providers,
                provider,
            )
        })
        .unwrap_or(true)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContactBindingActionKind {
    BindEmail,
    ChangeEmail,
    UnbindEmail,
    BindPhone,
    ChangePhone,
    UnbindPhone,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OauthBindingActionKind {
    List,
    Link,
    Unlink,
}

/// The account-association decision for one inbound OAuth sign-in.
///
/// This is the complete outcome space of the association matrix; the caller maps
/// it onto "issue a session", "link an existing account", or "return a
/// contact-ownership challenge on the configured channel".
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OauthAccountAssociationOutcome {
    /// A provider-verified contact matched an existing account and the policy
    /// allows silent linking. The external identity is attached and the
    /// person signs in as that account.
    LinkExistingAccount,
    /// The contact belongs to an existing account but silent linking is not
    /// allowed (or the association switch is off). The person must prove
    /// control of the contact before the link is created.
    RequireOwnershipProof,
    /// The configured ownership-proof step must run before an account can be
    /// issued (an email association always needs it; a phone association needs
    /// it when the policy requires a bound phone).
    RequireContactBinding,
    /// No account matched and registration is allowed.
    RegisterNewAccount,
    /// No account matched and OAuth auto-registration is disabled.
    RejectRegistrationDisabled,
}

/// Backward-compatible name for the generalization above.
pub type OauthPhoneAssociationOutcome = OauthAccountAssociationOutcome;

/// True when the tenant allows contact-based account association at all.
#[must_use]
pub fn oauth_account_association_enabled(policy: &AccountBindingPolicyDocument) -> bool {
    policy.oauth_login.enabled && policy.oauth_login.account_association.enabled
}

/// True when the tenant allows the legacy phone-association policy.
#[must_use]
pub fn oauth_phone_association_enabled(policy: &AccountBindingPolicyDocument) -> bool {
    oauth_account_association_enabled(policy)
        && policy.oauth_login.account_association.channel == OauthAssociationChannel::Phone
}

/// The channel the tenant configured for an OAuth account association.
#[must_use]
pub fn oauth_account_association_channel(
    policy: &AccountBindingPolicyDocument,
) -> OauthAssociationChannel {
    policy.oauth_login.account_association.channel
}

/// True when a contact-binding challenge must be raised instead of silently
/// creating an account.
#[must_use]
pub fn oauth_contact_binding_required(policy: &AccountBindingPolicyDocument) -> bool {
    let association = &policy.oauth_login.account_association;
    oauth_account_association_enabled(policy)
        && (association.channel == OauthAssociationChannel::Email
            || association.require_contact_binding)
}

/// Backward-compatible alias for [`oauth_contact_binding_required`].
#[must_use]
pub fn oauth_phone_binding_required(policy: &AccountBindingPolicyDocument) -> bool {
    oauth_account_association_enabled(policy)
        && policy.oauth_login.account_association.channel == OauthAssociationChannel::Phone
        && policy
            .oauth_login
            .account_association
            .require_contact_binding
}

/// Decides how one inbound OAuth identity should be turned into a session.
///
/// `trusted_contact_present` must only be `true` when the provider asserted a
/// contact on the configured channel and its verification state is trusted.
/// `existing_account_found` is the result of the caller's tenant-scoped lookup
/// on that same channel.
///
/// Rules, in order:
///
/// 1. A verified contact on the configured channel may link the account the
///    contact already owns; silent linking requires
///    `auto_link_verified_contact`, otherwise the person proves ownership.
/// 2. A collision that is already known always needs ownership proof: the
///    contact-unique index is the identity invariant, so the login must never
///    clone a contact onto a second account.
/// 3. When association is enabled, an email channel always requires the
///    ownership proof (providers do not assert a verified IAM email), and a
///    phone channel requires it when `require_contact_binding` is set.
/// 4. Otherwise the registration switch decides between a new account and a
///    clean refusal.
#[must_use]
pub fn decide_oauth_account_association(
    policy: &AccountBindingPolicyDocument,
    trusted_contact_present: bool,
    existing_account_found: bool,
) -> OauthAccountAssociationOutcome {
    let oauth_login = &policy.oauth_login;
    let association = &oauth_login.account_association;
    let registration_enabled = oauth_login.auto_registration_enabled;

    if trusted_contact_present && association.enabled {
        if existing_account_found {
            return if association.auto_link_verified_contact {
                OauthAccountAssociationOutcome::LinkExistingAccount
            } else {
                OauthAccountAssociationOutcome::RequireOwnershipProof
            };
        }
        return if registration_enabled {
            OauthAccountAssociationOutcome::RegisterNewAccount
        } else {
            OauthAccountAssociationOutcome::RejectRegistrationDisabled
        };
    }

    if existing_account_found {
        return OauthAccountAssociationOutcome::RequireOwnershipProof;
    }

    if association.enabled
        && (association.channel == OauthAssociationChannel::Email
            || association.require_contact_binding)
    {
        return OauthAccountAssociationOutcome::RequireContactBinding;
    }

    if registration_enabled {
        OauthAccountAssociationOutcome::RegisterNewAccount
    } else {
        OauthAccountAssociationOutcome::RejectRegistrationDisabled
    }
}

/// Phone-only compatibility wrapper over
/// [`decide_oauth_account_association`].
#[must_use]
pub fn decide_oauth_phone_association(
    policy: &AccountBindingPolicyDocument,
    provider_phone_present: bool,
    existing_account_found: bool,
) -> OauthAccountAssociationOutcome {
    decide_oauth_account_association(policy, provider_phone_present, existing_account_found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_binding_respects_master_and_channel_switches() {
        let policy = AccountBindingPolicyDocument {
            contact_binding: ContactBindingPolicy {
                enabled: true,
                email_enabled: true,
                phone_enabled: false,
                email_change_enabled: true,
                phone_change_enabled: true,
                email_unbind_enabled: true,
                phone_unbind_enabled: false,
                require_verification: true,
            },
            ..Default::default()
        };

        assert!(contact_binding_allowed(
            &policy,
            ContactBindingActionKind::BindEmail
        ));
        assert!(!contact_binding_allowed(
            &policy,
            ContactBindingActionKind::BindPhone
        ));
        assert!(contact_binding_allowed(
            &policy,
            ContactBindingActionKind::UnbindEmail
        ));
        assert!(!contact_binding_allowed(
            &policy,
            ContactBindingActionKind::UnbindPhone
        ));
    }

    #[test]
    fn oauth_list_is_available_when_feature_enabled() {
        let policy = AccountBindingPolicyDocument {
            oauth_binding: OauthBindingPolicy {
                enabled: true,
                self_service_link_enabled: false,
                self_service_unlink_enabled: false,
                allowed_providers: vec!["github".to_owned()],
            },
            ..Default::default()
        };

        assert!(oauth_binding_allowed(
            &policy,
            OauthBindingActionKind::List,
            None
        ));
        assert!(!oauth_binding_allowed(
            &policy,
            OauthBindingActionKind::Link,
            Some("github")
        ));
        assert!(!oauth_binding_allowed(
            &policy,
            OauthBindingActionKind::Link,
            Some("google")
        ));
    }

    fn oauth_login_policy(
        enabled: bool,
        registration: bool,
        phone_enabled: bool,
        auto_link: bool,
        require_binding: bool,
    ) -> AccountBindingPolicyDocument {
        AccountBindingPolicyDocument {
            oauth_login: OauthLoginPolicy {
                enabled,
                allowed_providers: Vec::new(),
                auto_registration_enabled: registration,
                wechat_official_account_enabled: true,
                phone_association: OauthLoginPhoneAssociationPolicy {
                    enabled: phone_enabled,
                    auto_link_verified_phone: auto_link,
                    require_phone_binding: require_binding,
                },
                account_association: OauthLoginAccountAssociationPolicy {
                    enabled: phone_enabled,
                    channel: OauthAssociationChannel::Phone,
                    auto_link_verified_contact: auto_link,
                    require_contact_binding: require_binding,
                },
            },
            ..Default::default()
        }
    }

    #[test]
    fn verified_phone_links_existing_account_when_policy_allows_it() {
        let policy = oauth_login_policy(true, true, true, true, false);
        assert_eq!(
            decide_oauth_phone_association(&policy, true, true),
            OauthPhoneAssociationOutcome::LinkExistingAccount
        );
    }

    #[test]
    fn verified_phone_requires_ownership_proof_when_auto_link_is_off() {
        let policy = oauth_login_policy(true, true, true, false, false);
        assert_eq!(
            decide_oauth_phone_association(&policy, true, true),
            OauthPhoneAssociationOutcome::RequireOwnershipProof
        );
    }

    #[test]
    fn disabled_association_never_clones_a_phone_onto_a_second_account() {
        let policy = oauth_login_policy(true, true, false, true, false);
        assert_eq!(
            decide_oauth_phone_association(&policy, true, true),
            OauthPhoneAssociationOutcome::RequireOwnershipProof
        );
    }

    #[test]
    fn phone_less_oauth_requires_binding_when_policy_demands_it() {
        let policy = oauth_login_policy(true, true, true, true, true);
        assert_eq!(
            decide_oauth_phone_association(&policy, false, false),
            OauthAccountAssociationOutcome::RequireContactBinding
        );

        let policy = oauth_login_policy(true, true, true, true, false);
        assert_eq!(
            decide_oauth_phone_association(&policy, false, false),
            OauthPhoneAssociationOutcome::RegisterNewAccount
        );
    }

    #[test]
    fn registration_disabled_rejects_unknown_identities() {
        let policy = oauth_login_policy(true, false, true, true, false);
        assert_eq!(
            decide_oauth_phone_association(&policy, true, false),
            OauthPhoneAssociationOutcome::RejectRegistrationDisabled
        );
        assert_eq!(
            decide_oauth_phone_association(&policy, false, false),
            OauthPhoneAssociationOutcome::RejectRegistrationDisabled
        );
    }

    #[test]
    fn unverified_phone_of_an_existing_account_still_needs_proof() {
        // No provider phone at all, but the caller resolved a collision.
        let policy = oauth_login_policy(true, true, true, true, false);
        assert_eq!(
            decide_oauth_phone_association(&policy, false, true),
            OauthPhoneAssociationOutcome::RequireOwnershipProof
        );
    }

    #[test]
    fn phone_association_round_trips_through_the_policy_document() {
        let policy = oauth_login_policy(true, true, true, false, true);
        let json = account_binding_policy_to_json(&policy);
        assert_eq!(
            json["oauthLogin"]["phoneAssociation"]["enabled"],
            json!(true)
        );
        assert_eq!(
            json["oauthLogin"]["phoneAssociation"]["autoLinkVerifiedPhone"],
            json!(false)
        );
        assert_eq!(
            json["oauthLogin"]["phoneAssociation"]["requirePhoneBinding"],
            json!(true)
        );
        assert_eq!(parse_account_binding_policy(&json), policy);
    }

    #[test]
    fn legacy_policy_documents_default_to_safe_phone_association() {
        // A document persisted before this policy existed must keep the old
        // behavior: phone association off, silent linking allowed but unused.
        let legacy = json!({
            "oauthLogin": {
                "enabled": true,
                "allowedProviders": ["wechat_mini_program"],
                "autoRegistrationEnabled": true
            }
        });
        let policy = parse_account_binding_policy(&legacy);
        assert!(policy.oauth_login.enabled);
        assert!(!policy.oauth_login.phone_association.enabled);
        assert!(
            policy
                .oauth_login
                .phone_association
                .auto_link_verified_phone
        );
        assert!(!policy.oauth_login.phone_association.require_phone_binding);
        assert!(!policy.oauth_login.account_association.enabled);
        assert_eq!(
            policy.oauth_login.account_association.channel,
            OauthAssociationChannel::Phone
        );
    }

    #[test]
    fn a_legacy_phone_document_projects_into_the_general_association_policy() {
        let legacy = json!({
            "oauthLogin": {
                "enabled": true,
                "allowedProviders": ["wechat"],
                "autoRegistrationEnabled": false,
                "phoneAssociation": {
                    "enabled": true,
                    "autoLinkVerifiedPhone": false,
                    "requirePhoneBinding": true
                }
            }
        });
        let policy = parse_account_binding_policy(&legacy);
        let association = &policy.oauth_login.account_association;
        assert!(association.enabled);
        assert_eq!(association.channel, OauthAssociationChannel::Phone);
        assert!(!association.auto_link_verified_contact);
        assert!(association.require_contact_binding);
        assert_eq!(
            decide_oauth_account_association(&policy, true, true),
            OauthAccountAssociationOutcome::RequireOwnershipProof
        );
    }

    #[test]
    fn the_tenant_can_turn_off_wechat_official_account_login_alone() {
        let mut policy = AccountBindingPolicyDocument {
            oauth_login: OauthLoginPolicy {
                enabled: true,
                allowed_providers: Vec::new(),
                ..OauthLoginPolicy::default()
            },
            ..AccountBindingPolicyDocument::default()
        };
        assert!(oauth_login_allowed(&policy, Some("wechat")));
        assert!(oauth_login_allowed(&policy, Some("google")));
        policy.oauth_login.wechat_official_account_enabled = false;
        assert!(!oauth_login_allowed(&policy, Some("wechat")));
        assert!(oauth_login_allowed(&policy, Some("google")));
    }

    #[test]
    fn a_legacy_policy_keeps_wechat_enabled_by_default() {
        let legacy = json!({
            "oauthLogin": {
                "enabled": true,
                "allowedProviders": ["wechat"],
                "autoRegistrationEnabled": true
            }
        });
        let policy = parse_account_binding_policy(&legacy);
        assert!(policy.oauth_login.wechat_official_account_enabled);
        assert!(oauth_login_allowed(&policy, Some("wechat")));
    }

    #[test]
    fn an_email_association_always_requires_contact_ownership_proof() {
        let policy = AccountBindingPolicyDocument {
            oauth_login: OauthLoginPolicy {
                enabled: true,
                auto_registration_enabled: true,
                account_association: OauthLoginAccountAssociationPolicy {
                    enabled: true,
                    channel: OauthAssociationChannel::Email,
                    auto_link_verified_contact: true,
                    require_contact_binding: false,
                },
                ..OauthLoginPolicy::default()
            },
            ..AccountBindingPolicyDocument::default()
        };
        assert_eq!(
            decide_oauth_account_association(&policy, false, false),
            OauthAccountAssociationOutcome::RequireContactBinding
        );
        assert_eq!(
            oauth_account_association_channel(&policy),
            OauthAssociationChannel::Email
        );
        assert!(oauth_contact_binding_required(&policy));
        assert_eq!(
            OauthAssociationChannel::Email.verification_scene(),
            "OAUTH_EMAIL_BINDING"
        );
    }

    #[test]
    fn a_verified_email_from_a_provider_is_not_trusted_without_a_flag() {
        // The decision API has no "provider asserted a verified email" input:
        // email always goes through the ownership challenge, so a provider
        // claim can never silently take over an existing account.
        let policy = AccountBindingPolicyDocument {
            oauth_login: OauthLoginPolicy {
                enabled: true,
                auto_registration_enabled: false,
                account_association: OauthLoginAccountAssociationPolicy {
                    enabled: true,
                    channel: OauthAssociationChannel::Email,
                    auto_link_verified_contact: true,
                    require_contact_binding: false,
                },
                ..OauthLoginPolicy::default()
            },
            ..AccountBindingPolicyDocument::default()
        };
        assert_eq!(
            decide_oauth_account_association(&policy, false, false),
            OauthAccountAssociationOutcome::RequireContactBinding
        );
    }

    #[test]
    fn login_binding_rules_normalize_supported_channels() {
        let policy = normalize_login_binding_policy(LoginBindingPolicy {
            rules: vec![
                LoginBindingRule {
                    phase: "LOGIN".to_owned(),
                    channel: " phone ".to_owned(),
                },
                LoginBindingRule {
                    phase: "login".to_owned(),
                    channel: "PHONE".to_owned(),
                },
                LoginBindingRule {
                    phase: "register".to_owned(),
                    channel: "wechat".to_owned(),
                },
                LoginBindingRule {
                    phase: "login".to_owned(),
                    channel: "oauth:WeChat-Mini_Program".to_owned(),
                },
                LoginBindingRule {
                    phase: "login".to_owned(),
                    channel: "oauth:google".to_owned(),
                },
                LoginBindingRule {
                    phase: "login".to_owned(),
                    channel: "oauth:".to_owned(),
                },
                LoginBindingRule {
                    phase: "login".to_owned(),
                    channel: "not a channel".to_owned(),
                },
                LoginBindingRule {
                    phase: "".to_owned(),
                    channel: "email".to_owned(),
                },
            ],
        });

        assert_eq!(
            policy.rules,
            vec![
                LoginBindingRule {
                    phase: "login".to_owned(),
                    channel: "oauth:google".to_owned(),
                },
                LoginBindingRule {
                    phase: "login".to_owned(),
                    channel: "oauth:wechat_mini_program".to_owned(),
                },
                LoginBindingRule {
                    phase: "login".to_owned(),
                    channel: "phone".to_owned(),
                },
                LoginBindingRule {
                    phase: "register".to_owned(),
                    channel: "wechat".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn login_binding_phases_are_independent() {
        let policy = AccountBindingPolicyDocument {
            login_binding: LoginBindingPolicy {
                rules: vec![
                    LoginBindingRule {
                        phase: "login".to_owned(),
                        channel: "phone".to_owned(),
                    },
                    LoginBindingRule {
                        phase: "register".to_owned(),
                        channel: "email".to_owned(),
                    },
                ],
            },
            ..AccountBindingPolicyDocument::default()
        };
        assert_eq!(
            required_login_binding_channels(&policy, "login"),
            vec!["phone".to_owned()]
        );
        assert_eq!(
            required_login_binding_channels(&policy, "register"),
            vec!["email".to_owned()]
        );
        assert!(required_login_binding_channels(&policy, "future").is_empty());
    }

    #[test]
    fn login_binding_channel_satisfaction_checks_verified_contacts_and_oauth_links() {
        assert!(login_binding_channel_satisfied(
            "phone",
            true,
            false,
            &[]
        ));
        assert!(!login_binding_channel_satisfied(
            "phone",
            false,
            true,
            &["wechat".to_owned()]
        ));
        assert!(login_binding_channel_satisfied("email", false, true, &[]));
        assert!(login_binding_channel_satisfied(
            "wechat",
            false,
            false,
            &["wechat_mini_program".to_owned()]
        ));
        assert!(login_binding_channel_satisfied(
            "wechat",
            false,
            false,
            &["wechat_open".to_owned()]
        ));
        assert!(!login_binding_channel_satisfied(
            "wechat",
            false,
            false,
            &["google".to_owned()]
        ));
        assert!(login_binding_channel_satisfied(
            "oauth:google",
            false,
            false,
            &["google".to_owned()]
        ));
        assert!(!login_binding_channel_satisfied(
            "oauth:google",
            true,
            true,
            &[]
        ));
    }

    #[test]
    fn login_binding_policy_round_trips_through_the_document() {
        let mut policy = AccountBindingPolicyDocument::default();
        policy.login_binding = LoginBindingPolicy {
            rules: vec![LoginBindingRule {
                phase: "login".to_owned(),
                channel: "wechat".to_owned(),
            }],
        };
        let json = account_binding_policy_to_json(&policy);
        assert_eq!(json["loginBinding"]["rules"][0]["phase"], json!("login"));
        assert_eq!(
            json["loginBinding"]["rules"][0]["channel"],
            json!("wechat")
        );
        assert_eq!(parse_account_binding_policy(&json), policy);
    }

    #[test]
    fn login_binding_policy_keeps_json_mirror_in_sync() {
        let legacy = json!({
            "loginBinding": {
                "rules": [
                    { "phase": "register", "channel": "WECHAT" },
                    { "phase": "register", "channel": "oauth:github" }
                ]
            }
        });
        let policy = parse_account_binding_policy(&legacy);
        assert_eq!(policy.login_binding.rules.len(), 2);
        assert_eq!(
            required_login_binding_channels(&policy, "register"),
            vec!["oauth:github".to_owned(), "wechat".to_owned()]
        );
    }

    #[test]
    fn admin_login_binding_patch_rejects_unknown_channels() {
        let value = json!({
            "rules": [
                { "phase": "login", "channel": "phone" },
                { "phase": "login", "channel": "not a channel" }
            ]
        });
        let error = parse_login_binding_policy(&value).expect_err("invalid channel must fail");
        assert!(error.contains("unsupported phase or channel"), "{error}");

        let empty = parse_login_binding_policy(&json!({ "rules": [] })).unwrap();
        assert!(empty.rules.is_empty());
    }

    #[test]
    fn admin_login_binding_patch_normalizes_rules() {
        let value = json!({
            "rules": [
                { "phase": "LOGIN", "channel": "Phone" },
                { "phase": "login", "channel": "phone" },
                { "phase": "register", "channel": "oauth:wechat-mini_program" }
            ]
        });
        let policy = parse_login_binding_policy(&value).unwrap();
        assert_eq!(
            policy.rules,
            vec![
                LoginBindingRule {
                    phase: "login".to_owned(),
                    channel: "phone".to_owned(),
                },
                LoginBindingRule {
                    phase: "register".to_owned(),
                    channel: "oauth:wechat_mini_program".to_owned(),
                },
            ]
        );
    }
}
