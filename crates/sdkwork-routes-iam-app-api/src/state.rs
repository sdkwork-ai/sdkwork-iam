use std::sync::Arc;

use sdkwork_database_sqlx::DatabasePool;
use sdkwork_iam_bootstrap::limits::IAM_ACTIVE_TENANT_LIST_LIMIT;
use serde_json::Value;

use crate::password_session_bridge::PasswordSessionBridge;
use crate::utils::*;

/// Default login-credential (`auth token`) lifetime: 30 days.
pub const DEFAULT_SESSION_TTL_SECONDS: u64 = 30 * 24 * 60 * 60;
/// Longest login-credential lifetime the issuer will sign.
///
/// The embedded verifier (`sdkwork_cloudrouter_http::AppSessionConfig`) accepts
/// at most 30 days, so a longer configured lifetime would mint credentials that
/// cannot be verified.
pub const MAX_SESSION_TTL_SECONDS: u64 = DEFAULT_SESSION_TTL_SECONDS;
/// Shortest login-credential lifetime an operator may configure.
pub const MIN_SESSION_TTL_SECONDS: u64 = 60 * 60;

/// Per-tenant login-credential lifetime resolver.
///
/// Product runtimes embed the IAM App API but own their own auth policy. A
/// product supplies this policy to make the lifetime it stored in its admin
/// surface the lifetime of every newly issued login credential, instead of the
/// hard-coded platform default. Implementations return `None` when they have no
/// policy for the tenant; the issuer then keeps the platform default.
#[async_trait::async_trait]
pub trait SessionTtlPolicy: Send + Sync {
    async fn session_ttl_seconds(&self, tenant_id: &str) -> Option<u64>;
}

/// Which account types a deployment's login and registration surfaces offer.
///
/// A product runtime embeds the IAM App API but owns its own auth policy. The
/// product supplies this snapshot so "personal login / enterprise login" and
/// "personal registration / enterprise registration" are decided by the
/// operator's saved authentication settings instead of being hard-coded here.
///
/// The platform default enables every channel: a deployment that never saved a
/// policy keeps the historical behavior, and a policy lookup failure must never
/// lock users out of their own login page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthAccountScopePolicy {
    pub personal_login_enabled: bool,
    pub enterprise_login_enabled: bool,
    pub personal_registration_enabled: bool,
    pub enterprise_registration_enabled: bool,
}

impl Default for AuthAccountScopePolicy {
    fn default() -> Self {
        Self {
            personal_login_enabled: true,
            enterprise_login_enabled: true,
            personal_registration_enabled: true,
            enterprise_registration_enabled: true,
        }
    }
}

impl AuthAccountScopePolicy {
    pub fn login_enabled(self, scope: LoginAccountScope) -> bool {
        match scope {
            LoginAccountScope::Personal => self.personal_login_enabled,
            LoginAccountScope::Enterprise => self.enterprise_login_enabled,
        }
    }

    pub fn registration_enabled(self, scope: LoginAccountScope) -> bool {
        match scope {
            LoginAccountScope::Personal => self.personal_registration_enabled,
            LoginAccountScope::Enterprise => self.enterprise_registration_enabled,
        }
    }
}

/// The account type a credential-entry request targets.
///
/// `Personal` is the platform (tenant-level) context. `Enterprise` is an
/// organization-scoped context: the signed-in person acts as a member of a
/// verified organization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginAccountScope {
    Personal,
    Enterprise,
}

impl LoginAccountScope {
    /// Parses the wire vocabulary clients send on login/registration bodies.
    ///
    /// Both the operator-facing `personal`/`enterprise` words and the session
    /// `TENANT`/`ORGANIZATION` scope names are accepted, so a client that
    /// already holds a session scope does not have to translate it.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_uppercase().as_str() {
            "PERSONAL" | "TENANT" => Some(Self::Personal),
            "ENTERPRISE" | "ORGANIZATION" | "ORGANISATION" => Some(Self::Enterprise),
            _ => None,
        }
    }
}

/// Per-tenant account-type policy resolver.
#[async_trait::async_trait]
pub trait AccountScopePolicy: Send + Sync {
    async fn account_scope_policy(&self, tenant_id: &str) -> AuthAccountScopePolicy;
}

/// Environment-driven account-scope policy for standalone deployments that
/// have no product admin surface to own the switches.
///
/// Variables (all default `true` when unset):\n/// `SDKWORK_IAM_PERSONAL_LOGIN_ENABLED`,\n/// `SDKWORK_IAM_ENTERPRISE_LOGIN_ENABLED`,\n/// `SDKWORK_IAM_PERSONAL_REGISTRATION_ENABLED`,\n/// `SDKWORK_IAM_ENTERPRISE_REGISTRATION_ENABLED`.\n/// Set a variable to `false`/`0` to close that channel; the standalone\n/// gateway wires this policy so channel switches actually take effect\n/// instead of the library fail-open default.
pub struct EnvAccountScopePolicy;

#[async_trait::async_trait]
impl AccountScopePolicy for EnvAccountScopePolicy {
    async fn account_scope_policy(&self, _tenant_id: &str) -> AuthAccountScopePolicy {
        AuthAccountScopePolicy {
            personal_login_enabled: env_parse("SDKWORK_IAM_PERSONAL_LOGIN_ENABLED", true),
            enterprise_login_enabled: env_parse("SDKWORK_IAM_ENTERPRISE_LOGIN_ENABLED", true),
            personal_registration_enabled: env_parse(
                "SDKWORK_IAM_PERSONAL_REGISTRATION_ENABLED",
                true,
            ),
            enterprise_registration_enabled: env_parse(
                "SDKWORK_IAM_ENTERPRISE_REGISTRATION_ENABLED",
                true,
            ),
        }
    }
}

/// Deployment configuration for the embedded local IAM router.
#[derive(Clone)]
pub(crate) struct LocalIamConfig {
    pub(crate) environment: String,
    pub(crate) dev_fixed_verify_code: Option<String>,
    // Security policies (configurable via env vars)
    pub(crate) password_min_length: usize,
    pub(crate) password_max_length: usize,
    pub(crate) password_require_complexity: bool,
    pub(crate) password_history_count: usize,
    pub(crate) login_max_attempts: u32,
    pub(crate) login_lockout_minutes: u32,
    pub(crate) rate_limit_window_seconds: u32,
    pub(crate) rate_limit_max_requests: u32,
    pub(crate) email_verification_required: bool,
    pub(crate) phone_verification_required: bool,
    #[allow(dead_code)]
    pub(crate) email_verification_code_ttl_minutes: u32,
    pub(crate) contact_binding_enabled: Option<bool>,
    pub(crate) oauth_binding_enabled: Option<bool>,
    pub(crate) oauth_login_enabled: Option<bool>,
}

#[derive(Clone)]
pub(crate) struct LocalConfiguredOrganization {
    pub(crate) id: String,
    pub(crate) name: String,
}

// ── Data types ────────────────────────────────────────────────────

#[derive(Clone)]
pub(crate) struct LocalIamUser {
    pub(crate) display_name: String,
    pub(crate) email: Option<String>,
    pub(crate) email_verified: bool,
    pub(crate) id: String,
    #[allow(dead_code)]
    pub(crate) last_login_at: Option<String>,
    #[allow(dead_code)]
    pub(crate) password_changed_at: Option<String>,
    pub(crate) phone: Option<String>,
    pub(crate) phone_verified: bool,
    pub(crate) tenant_id: String,
    pub(crate) username: String,
}

#[derive(Clone)]
pub(crate) struct LocalSession {
    pub(crate) access_token: String,
    pub(crate) auth_token: String,
    pub(crate) context: sdkwork_iam_context_service::IamAppContext,
    /// Opaque client device identity the session is bound to.
    ///
    /// A refresh must carry this forward: the "one session per application per
    /// device" invariant is enforced by revoking sessions that match the same
    /// device id, so a rotated session that forgets it would silently escape
    /// that revocation.
    pub(crate) device_id: Option<String>,
    pub(crate) refresh_token: String,
    pub(crate) session_id: String,
    pub(crate) user: LocalIamUser,
}

#[derive(Clone)]
#[allow(dead_code)]
pub(crate) struct LocalCredential {
    pub(crate) password_hash: String,
    pub(crate) user: LocalIamUser,
}

#[derive(Clone)]
pub(crate) struct LocalOrganization {
    pub(crate) address: Option<String>,
    pub(crate) app_boundary_enabled: bool,
    pub(crate) contact_email: Option<String>,
    pub(crate) contact_phone: Option<String>,
    pub(crate) data_boundary_kind: String,
    pub(crate) description: Option<String>,
    pub(crate) id: String,
    pub(crate) industry_category: Option<String>,
    pub(crate) logo_resource_snapshot: Option<String>,
    pub(crate) name: String,
    pub(crate) order: i64,
    pub(crate) organization_category: Option<String>,
    pub(crate) organization_kind: String,
    pub(crate) parent_organization_id: Option<String>,
    pub(crate) status: String,
    pub(crate) tenant_boundary_kind: String,
    pub(crate) tenant_id: String,
    pub(crate) verification_status: String,
}

#[derive(Clone)]
pub(crate) struct LocalOrganizationMembership {
    pub(crate) id: String,
    pub(crate) membership_type: String,
    pub(crate) order: i64,
    pub(crate) organization_id: String,
    pub(crate) primary: bool,
    pub(crate) status: String,
    pub(crate) tenant_id: String,
    pub(crate) user: LocalIamUser,
    pub(crate) user_id: String,
}

/// One organization roster row composed from `iam_organization_membership`
/// joined with `iam_user`.
///
/// The roster is organization-scoped rather than caller-scoped, so `email` is
/// kept as a separate optional projection: the handler drops it unless the
/// caller's own membership in the same organization is `owner` or `admin`.
#[derive(Clone)]
pub(crate) struct LocalOrganizationMember {
    pub(crate) display_name: String,
    pub(crate) email: Option<String>,
    pub(crate) membership_id: String,
    pub(crate) membership_kind: String,
    pub(crate) primary: bool,
    pub(crate) status: String,
    pub(crate) user_id: String,
    pub(crate) username: String,
}

#[derive(Clone)]
pub(crate) struct LocalDepartment {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) order: i64,
    pub(crate) organization_id: String,
    pub(crate) parent_department_id: Option<String>,
    pub(crate) status: String,
    pub(crate) tenant_id: String,
    pub(crate) version: i32,
}

#[derive(Clone)]
pub(crate) struct LocalDepartmentAssignment {
    pub(crate) assignment_type: String,
    pub(crate) department_id: String,
    pub(crate) id: String,
    pub(crate) order: i64,
    pub(crate) organization_id: String,
    pub(crate) organization_membership_id: String,
    pub(crate) status: String,
    pub(crate) tenant_id: String,
    pub(crate) user: LocalIamUser,
    pub(crate) user_id: String,
}

#[derive(Clone)]
pub(crate) struct LocalPosition {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) order: i64,
    pub(crate) organization_id: String,
    pub(crate) status: String,
    pub(crate) tenant_id: String,
}

#[derive(Clone)]
pub(crate) struct LocalPositionAssignment {
    pub(crate) department_assignment_id: String,
    pub(crate) department_id: String,
    pub(crate) id: String,
    pub(crate) order: i64,
    pub(crate) organization_id: String,
    pub(crate) position_id: String,
    pub(crate) position_name: String,
    pub(crate) status: String,
    pub(crate) tenant_id: String,
    pub(crate) user_id: String,
}

#[derive(Clone)]
pub(crate) struct LocalRoleBinding {
    pub(crate) id: String,
    pub(crate) order: i64,
    pub(crate) principal_id: String,
    pub(crate) role_code: String,
    pub(crate) scope_id: String,
    pub(crate) scope_kind: String,
    pub(crate) status: String,
    pub(crate) tenant_id: String,
}

#[derive(Clone)]
pub(crate) struct LocalPasswordResetRequest {
    pub(crate) code: String,
    pub(crate) expire_time: u128,
    pub(crate) username: String,
}

#[derive(Clone)]
pub(crate) struct LocalLoginContinuation {
    pub(crate) continuation_kind: String,
    /// Client device identity captured at login time and re-applied when the
    /// pending login finally issues its session, so the organization-selection
    /// branch keeps the same per-device session replacement as a direct login.
    pub(crate) device_id: Option<String>,
    pub(crate) expire_time: u128,
    pub(crate) organization_ids: Vec<String>,
    pub(crate) qr_session_key: Option<String>,
    /// Application anchor whose account-scope policy governs this pending
    /// login. Hosted OAuth logins may target a different application than the
    /// one that owns the browser session.
    pub(crate) policy_app_id: String,
    pub(crate) runtime_app_id: String,
    pub(crate) tenant_id: String,
    pub(crate) user: LocalIamUser,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SessionContextSwitch {
    Personal,
    Organization(String),
}

#[derive(Clone)]
pub(crate) struct LocalQrSession {
    pub(crate) completed_session: Option<LocalSession>,
    pub(crate) expire_time: u128,
    pub(crate) fallback_url: String,
    /// Follow/SCAN confirmation captured by the WeChat account webhook
    /// (`status` flips to `follow_confirmed`). Resolved lazily by the
    /// polling handler into `completed_session`.
    pub(crate) follow_login: Option<Value>,
    pub(crate) organization_selection: Option<Value>,
    /// Tenant that created this QR login; a follow/SCAN webhook from another
    /// tenant must never be able to overwrite this session.
    pub(crate) owner_tenant_id: Option<String>,
    /// Application anchor whose account-scope policy governs this QR login.
    pub(crate) policy_app_id: Option<String>,
    pub(crate) poll_secret: String,
    pub(crate) purpose: String,
    pub(crate) qr_content: String,
    pub(crate) qr_content_mode: String,
    /// Server-rendered QR image URL (WeChat official-account temp QR).
    pub(crate) qr_image_url: Option<String>,
    /// Short bearer token embedded in the QR content. Scanners present it on
    /// completion; the long-lived desktop `poll_secret` never leaves the
    /// desktop response and is not required to scan.
    pub(crate) scan_token: String,
    pub(crate) session_exchanged: bool,
    pub(crate) session_key: String,
    pub(crate) status: String,
}

// ── State ──────────────────────────────────────────────────────────

/// Fully database-driven IAM state.
///
/// Persistent data and short-lived ephemeral artifacts (login continuations,
/// password reset challenges, QR sessions, rate limits) are stored in PostgreSQL.
#[derive(Clone)]
pub(crate) struct LocalIamState {
    pub(crate) pool: DatabasePool,
    pub(crate) config: LocalIamConfig,
    pub(crate) oauth_login: crate::oauth_login::OAuthLoginContext,
    pub(crate) password_session_bridge: Option<Arc<dyn PasswordSessionBridge>>,
    pub(crate) session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
    pub(crate) account_scope_policy: Option<Arc<dyn AccountScopePolicy>>,
}

impl LocalIamState {
    fn new(
        pool: DatabasePool,
        config: LocalIamConfig,
        password_session_bridge: Option<Arc<dyn PasswordSessionBridge>>,
        session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
        account_scope_policy: Option<Arc<dyn AccountScopePolicy>>,
    ) -> Self {
        let oauth_login = crate::oauth_login::OAuthLoginContext::new();
        Self {
            pool,
            config,
            oauth_login,
            password_session_bridge,
            session_ttl_policy,
            account_scope_policy,
        }
    }

    pub async fn from_env() -> Result<Self, String> {
        let host = sdkwork_iam_database_host::bootstrap_iam_database_from_env().await?;
        Self::from_initialized_pool(host.pool().clone()).await
    }

    pub async fn from_pool(pool: DatabasePool) -> Result<Self, String> {
        let host = sdkwork_iam_database_host::bootstrap_iam_database(pool).await?;
        Self::from_initialized_pool(host.pool().clone()).await
    }

    pub async fn from_initialized_pool(pool: DatabasePool) -> Result<Self, String> {
        Self::from_initialized_pool_with_session_ttl_policy(pool, None).await
    }

    pub async fn from_initialized_pool_with_session_ttl_policy(
        pool: DatabasePool,
        session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
    ) -> Result<Self, String> {
        Self::from_initialized_pool_with_auth_policies(pool, session_ttl_policy, None).await
    }

    /// Same as [`Self::from_initialized_pool_with_session_ttl_policy`] plus the
    /// account-type policy the product's admin settings own.
    pub async fn from_initialized_pool_with_auth_policies(
        pool: DatabasePool,
        session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
        account_scope_policy: Option<Arc<dyn AccountScopePolicy>>,
    ) -> Result<Self, String> {
        // Fail closed at assembly: a production posture must not boot the
        // login authority with dev shortcuts or without a signing master
        // secret, regardless of which composition entrypoint built the state.
        sdkwork_iam_web_adapter::assert_production_hardening()?;
        sdkwork_iam_database_host::ensure_iam_id_generator_initialized(&pool).await?;
        backfill_tenant_members(&pool).await?;
        repair_legacy_opaque_user_ids(&pool).await?;
        Ok(Self::new(
            pool,
            LocalIamConfig::from_env(),
            None,
            session_ttl_policy,
            account_scope_policy,
        ))
    }

    pub async fn from_env_with_session_ttl_policy(
        session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
    ) -> Result<Self, String> {
        let host = sdkwork_iam_database_host::bootstrap_iam_database_from_env().await?;
        Self::from_initialized_pool_with_session_ttl_policy(host.pool().clone(), session_ttl_policy)
            .await
    }

    pub async fn from_env_with_auth_policies(
        session_ttl_policy: Option<Arc<dyn SessionTtlPolicy>>,
        account_scope_policy: Option<Arc<dyn AccountScopePolicy>>,
    ) -> Result<Self, String> {
        let host = sdkwork_iam_database_host::bootstrap_iam_database_from_env().await?;
        Self::from_initialized_pool_with_auth_policies(
            host.pool().clone(),
            session_ttl_policy,
            account_scope_policy,
        )
        .await
    }

    /// Lightweight IAM state for product runtimes that already installed IAM schema
    /// (for example Cloud Router SQLite) and only need ephemeral/device-authorization routes.
    pub async fn from_pool_for_oauth_device_routes(pool: DatabasePool) -> Result<Self, String> {
        Self::from_pool_for_oauth_device_routes_with_password_session_bridge(pool, None).await
    }

    pub async fn from_pool_for_oauth_device_routes_with_password_session_bridge(
        pool: DatabasePool,
        password_session_bridge: Option<Arc<dyn PasswordSessionBridge>>,
    ) -> Result<Self, String> {
        sdkwork_iam_web_adapter::assert_production_hardening()?;
        ensure_ephemeral_artifact_table(&pool).await?;
        Ok(Self::new(
            pool,
            LocalIamConfig::from_env(),
            password_session_bridge,
            None,
            None,
        ))
    }

    /// Resolves the login-credential lifetime to sign for `tenant_id`.
    ///
    /// A missing policy keeps the platform default. A configured value is
    /// clamped to the nearest supported bound so a short policy can never be
    /// silently lengthened by invalid or excessive configuration.
    pub(crate) async fn session_ttl_seconds(&self, tenant_id: &str) -> u64 {
        let requested = match self.session_ttl_policy.as_ref() {
            Some(policy) => policy.session_ttl_seconds(tenant_id).await,
            None => None,
        };
        clamp_session_ttl_seconds(requested)
    }

    /// Resolves the account-type policy to enforce for `tenant_id`.
    ///
    /// A missing resolver (or a resolver that cannot read the product's
    /// snapshot) yields the platform default, which keeps every channel open.
    pub(crate) async fn account_scope_policy(&self, tenant_id: &str) -> AuthAccountScopePolicy {
        match self.account_scope_policy.as_ref() {
            Some(policy) => policy.account_scope_policy(tenant_id).await,
            None => AuthAccountScopePolicy::default(),
        }
    }

    /// Resolves the account-type policy for one deployed application.
    ///
    /// Precedence: the application's own saved row in
    /// `iam_application_login_policy` (written by the App Center configuration
    /// page through the IAM backend API), then the deployment-level resolver
    /// ([`Self::account_scope_policy`]). A missing row, a missing application
    /// anchor, a SQLite pool, or a read failure all fall through to the
    /// deployment default: a configuration lookup must never lock users out
    /// of their own login page, matching the fail-open contract of the
    /// tenant-level resolver.
    pub(crate) async fn account_scope_policy_for_app(
        &self,
        tenant_id: &str,
        application_id: Option<&str>,
    ) -> AuthAccountScopePolicy {
        let application_id = application_id
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let (Some(application_id), Some(pg)) = (application_id, self.pool.as_postgres()) {
            match load_application_login_policy(pg, tenant_id, application_id).await {
                Ok(Some(policy)) => return policy,
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(
                        tenant_id,
                        application_id,
                        error = error.as_str(),
                        "application login policy lookup failed; falling back to the deployment policy"
                    );
                }
            }
        }
        self.account_scope_policy(tenant_id).await
    }
}

/// Loads the saved per-application channel switches, if the operator saved a
/// row for this application in this tenant.
async fn load_application_login_policy(
    pg: &sqlx::PgPool,
    tenant_id: &str,
    application_id: &str,
) -> Result<Option<AuthAccountScopePolicy>, String> {
    let row = sqlx::query(
        "SELECT personal_login_enabled, enterprise_login_enabled, \
                personal_registration_enabled, enterprise_registration_enabled \
         FROM iam_application_login_policy \
         WHERE tenant_id = $1 AND organization_id = '0' AND application_id = $2 \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(application_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load application login policy failed: {error}"))?;
    Ok(row.map(|row| {
        use sqlx::Row;
        AuthAccountScopePolicy {
            personal_login_enabled: row.get("personal_login_enabled"),
            enterprise_login_enabled: row.get("enterprise_login_enabled"),
            personal_registration_enabled: row.get("personal_registration_enabled"),
            enterprise_registration_enabled: row.get("enterprise_registration_enabled"),
        }
    }))
}

/// Bounds a policy value to the supported login-credential lifetime window.
///
/// A missing value keeps the platform default. Configured values clamp toward
/// the nearest bound: short values never become longer, and oversized values
/// never mint credentials the verifier cannot accept.
pub(crate) fn clamp_session_ttl_seconds(requested: Option<u64>) -> u64 {
    match requested {
        Some(seconds) if seconds < MIN_SESSION_TTL_SECONDS => {
            tracing::warn!(
                seconds,
                minimum = MIN_SESSION_TTL_SECONDS,
                "configured session TTL is below the supported window; clamping to the minimum"
            );
            MIN_SESSION_TTL_SECONDS
        }
        Some(seconds) if seconds > MAX_SESSION_TTL_SECONDS => {
            tracing::warn!(
                seconds,
                maximum = MAX_SESSION_TTL_SECONDS,
                "configured session TTL is above the supported window; clamping to the maximum"
            );
            MAX_SESSION_TTL_SECONDS
        }
        Some(seconds) => seconds,
        None => DEFAULT_SESSION_TTL_SECONDS,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        clamp_session_ttl_seconds, DEFAULT_SESSION_TTL_SECONDS, MAX_SESSION_TTL_SECONDS,
        MIN_SESSION_TTL_SECONDS,
    };

    #[test]
    fn missing_policy_lifetime_uses_thirty_day_default() {
        assert_eq!(30 * 24 * 60 * 60, DEFAULT_SESSION_TTL_SECONDS);
        assert_eq!(DEFAULT_SESSION_TTL_SECONDS, clamp_session_ttl_seconds(None));
    }

    #[test]
    fn configured_policy_lifetime_within_window_is_kept() {
        for seconds in [
            MIN_SESSION_TTL_SECONDS,
            7 * 24 * 60 * 60,
            MAX_SESSION_TTL_SECONDS,
        ] {
            assert_eq!(seconds, clamp_session_ttl_seconds(Some(seconds)));
        }
    }

    #[test]
    fn out_of_range_policy_lifetime_clamps_in_the_safe_direction() {
        for seconds in [0, 1, MIN_SESSION_TTL_SECONDS - 1] {
            let clamped = clamp_session_ttl_seconds(Some(seconds));
            assert_eq!(MIN_SESSION_TTL_SECONDS, clamped);
            assert!(clamped < DEFAULT_SESSION_TTL_SECONDS);
        }
        for seconds in [MAX_SESSION_TTL_SECONDS + 1, u64::MAX] {
            assert_eq!(
                MAX_SESSION_TTL_SECONDS,
                clamp_session_ttl_seconds(Some(seconds))
            );
        }
    }

    #[test]
    fn default_account_scope_policy_opens_every_channel() {
        let policy = super::AuthAccountScopePolicy::default();
        assert!(policy.login_enabled(super::LoginAccountScope::Personal));
        assert!(policy.login_enabled(super::LoginAccountScope::Enterprise));
        assert!(policy.registration_enabled(super::LoginAccountScope::Personal));
        assert!(policy.registration_enabled(super::LoginAccountScope::Enterprise));
    }

    #[test]
    fn account_scope_policy_reports_closed_channels() {
        let policy = super::AuthAccountScopePolicy {
            personal_login_enabled: false,
            enterprise_login_enabled: true,
            personal_registration_enabled: false,
            enterprise_registration_enabled: true,
        };

        assert!(!policy.login_enabled(super::LoginAccountScope::Personal));
        assert!(policy.login_enabled(super::LoginAccountScope::Enterprise));
        assert!(!policy.registration_enabled(super::LoginAccountScope::Personal));
        assert!(policy.registration_enabled(super::LoginAccountScope::Enterprise));
    }

    #[test]
    fn account_scope_wire_vocabulary_accepts_both_naming_systems() {
        use super::LoginAccountScope;

        for value in ["personal", "PERSONAL", "tenant", "TENANT", " personal "] {
            assert_eq!(
                Some(LoginAccountScope::Personal),
                LoginAccountScope::parse(value)
            );
        }
        for value in ["enterprise", "Enterprise", "organization", "ORGANISATION"] {
            assert_eq!(
                Some(LoginAccountScope::Enterprise),
                LoginAccountScope::parse(value)
            );
        }
        assert_eq!(None, LoginAccountScope::parse("partner"));
    }
}

async fn ensure_ephemeral_artifact_table(pool: &DatabasePool) -> Result<(), String> {
    match pool {
        DatabasePool::Postgres(pg, _) => {
            sqlx::query("SELECT 1 FROM iam_ephemeral_artifact WHERE artifact_key = $1 LIMIT 1")
                .bind("__schema_probe__")
                .fetch_optional(pg)
                .await
                .map_err(|error| {
                    format!("iam_ephemeral_artifact table is unavailable on postgres: {error}")
                })?;
        }
        #[cfg(feature = "sqlite")]
        DatabasePool::Sqlite(sqlite, _) => {
            sqlx::query("SELECT 1 FROM iam_ephemeral_artifact WHERE artifact_key = ? LIMIT 1")
                .bind("__schema_probe__")
                .fetch_optional(sqlite)
                .await
                .map_err(|error| {
                    format!("iam_ephemeral_artifact table is unavailable on sqlite: {error}")
                })?;
        }
        #[cfg(not(feature = "sqlite"))]
        #[allow(unreachable_patterns)]
        _ => {
            return Err("IAM app-api was given an unsupported database pool engine".to_owned());
        }
    }
    Ok(())
}

// ── Tenant backfill ───────────────────────────────────────────────

async fn repair_legacy_opaque_user_ids(pool: &DatabasePool) -> Result<(), String> {
    match pool {
        DatabasePool::Postgres(pg, _) => {
            sdkwork_iam_bootstrap::repair_postgres_legacy_opaque_iam_user_ids(pg)
                .await
                .map_err(|error| format!("repair legacy IAM user ids failed: {error}"))?;
        }
        #[cfg(feature = "sqlite")]
        DatabasePool::Sqlite(sqlite, _) => {
            sdkwork_iam_bootstrap::repair_sqlite_legacy_opaque_iam_user_ids(sqlite)
                .await
                .map_err(|error| format!("repair legacy IAM user ids failed: {error}"))?;
        }
        #[cfg(not(feature = "sqlite"))]
        #[allow(unreachable_patterns)]
        _ => {
            return Err("IAM app-api was given an unsupported database pool engine".to_owned());
        }
    }
    Ok(())
}

async fn backfill_tenant_members(pool: &DatabasePool) -> Result<(), String> {
    let Some(pg) = pool.as_postgres() else {
        return Ok(());
    };
    let tenant_ids = sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_tenant WHERE status = 'active' ORDER BY id LIMIT $1",
    )
    .bind(IAM_ACTIVE_TENANT_LIST_LIMIT)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("list active tenants failed: {error}"))?;
    for tenant_id in tenant_ids {
        crate::directory::backfill_tenant_members(pg, &tenant_id).await?;
        crate::tokens::maintain_tenant_signing_keys(pg, &tenant_id).await?;
    }
    Ok(())
}

// ── Config ─────────────────────────────────────────────────────────

impl LocalIamConfig {
    fn from_env() -> Self {
        // Canonical environment authority shared with the web adapter and
        // bootstrap crates; unset/unknown values fail closed to "prod".
        let environment = sdkwork_iam_web_adapter::canonical_iam_environment()
            .as_str()
            .to_string();
        let dev_fixed_verify_code = first_env_value(&["SDKWORK_IAM_DEV_FIXED_VERIFY_CODE"]);

        Self {
            environment,
            dev_fixed_verify_code,
            // Security policies
            password_min_length: env_parse::<usize>("SDKWORK_IAM_PASSWORD_MIN_LENGTH", 8),
            password_max_length: env_parse::<usize>("SDKWORK_IAM_PASSWORD_MAX_LENGTH", 256),
            password_require_complexity: env_parse("SDKWORK_IAM_PASSWORD_REQUIRE_COMPLEXITY", true),
            password_history_count: env_parse::<usize>("SDKWORK_IAM_PASSWORD_HISTORY_COUNT", 3),
            login_max_attempts: env_parse::<u32>("SDKWORK_IAM_LOGIN_MAX_ATTEMPTS", 5),
            login_lockout_minutes: env_parse::<u32>("SDKWORK_IAM_LOGIN_LOCKOUT_MINUTES", 15),
            rate_limit_window_seconds: env_parse::<u32>(
                "SDKWORK_IAM_RATE_LIMIT_WINDOW_SECONDS",
                60,
            ),
            // One credential is minted per token-bearing surface; a workspace
            // initialization legitimately issues hundreds in a short burst.
            // Keep a threshold (not "unlimited") but high enough that a normal
            // sync does not starve on the bucket. Deployments can still lower
            // it through the same environment variable.
            rate_limit_max_requests: env_parse::<u32>("SDKWORK_IAM_RATE_LIMIT_MAX_REQUESTS", 1000),
            email_verification_required: env_parse(
                "SDKWORK_IAM_EMAIL_VERIFICATION_REQUIRED",
                false,
            ),
            phone_verification_required: env_parse(
                "SDKWORK_IAM_PHONE_VERIFICATION_REQUIRED",
                false,
            ),
            email_verification_code_ttl_minutes: env_parse::<u32>(
                "SDKWORK_IAM_EMAIL_VERIFICATION_CODE_TTL_MINUTES",
                10,
            ),
            contact_binding_enabled: parse_optional_env_bool("SDKWORK_IAM_CONTACT_BINDING_ENABLED"),
            oauth_binding_enabled: parse_optional_env_bool("SDKWORK_IAM_OAUTH_BINDING_ENABLED"),
            oauth_login_enabled: parse_optional_env_bool("SDKWORK_IAM_OAUTH_LOGIN_ENABLED"),
        }
    }

    pub(crate) fn account_binding_policy_overrides(
        &self,
    ) -> sdkwork_iam_web_adapter::AccountBindingPolicyOverrides {
        sdkwork_iam_web_adapter::AccountBindingPolicyOverrides {
            contact_binding_enabled: self.contact_binding_enabled,
            oauth_binding_enabled: self.oauth_binding_enabled,
            oauth_login_enabled: self.oauth_login_enabled,
        }
    }
}
