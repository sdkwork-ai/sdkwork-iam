use std::collections::BTreeSet;

use sdkwork_iam_bootstrap::rbac_scope::{
    resolve_effective_permission_codes, BindingPermissionRow, RoleExclusionRule,
};
use sdkwork_iam_context_service::{
    AuthLevel, DeploymentMode, IamAppContext, IamUserSurface, IAM_STANDARD_ROLE_CODES,
};
use sqlx::{Row, SqlitePool};

use crate::{
    authorization::enrich_app_context,
    passwords::verify_password_async,
    state::{LocalIamConfig, LocalIamUser, LocalSession, LoginAccountScope},
    tokens::{
        generate_opaque_token, hash_token, read_access_token, read_bearer_header,
        sign_local_session_token, LocalTenantSigningKey,
    },
    utils::{canonical_identity, current_timestamp_utc, environment_from_config},
};

pub(crate) enum SqlitePasswordSessionOutcome {
    Authenticated(LocalSession),
    AccountLocked,
    /// The credentials are valid but the requested enterprise login has no
    /// organization to enter. Reported as its own outcome, never as a credential
    /// failure: the password was right and the caller has to change something
    /// else.
    EnterpriseMembershipRequired,
    /// More than one eligible organization and no selection surface on the
    /// embedded router: fail closed with the candidates instead of picking one.
    OrganizationSelectionRequired(Vec<String>),
    InvalidCredentials,
    Failed(String),
}

pub(crate) enum SqliteCodeSessionOutcome {
    Authenticated(LocalSession),
    /// See `SqlitePasswordSessionOutcome::EnterpriseMembershipRequired`.
    EnterpriseMembershipRequired,
    /// See `SqlitePasswordSessionOutcome::OrganizationSelectionRequired`.
    OrganizationSelectionRequired(Vec<String>),
    InvalidCredentials,
    NotConfigured,
    Failed(String),
}

/// Code-login mirror of `authenticate_password_and_create_session` for the
/// embedded SQLite router. The dev fixed verification code is compared
/// directly (the ephemeral replay-protection artifact lives in Postgres);
/// the account's verified phone/email contact is required.
pub(crate) async fn authenticate_code_and_create_session(
    sqlite: &SqlitePool,
    config: &LocalIamConfig,
    tenant_id: &str,
    runtime_app_id: &str,
    account: &str,
    code: &str,
    grant_type: &str,
    session_ttl_seconds: u64,
    requested_scope: Option<LoginAccountScope>,
) -> SqliteCodeSessionOutcome {
    if !crate::utils::fixed_verification_code_allowed(config) {
        return SqliteCodeSessionOutcome::NotConfigured;
    }
    let Some(expected_code) = config.dev_fixed_verify_code.as_deref() else {
        return SqliteCodeSessionOutcome::NotConfigured;
    };
    if code != expected_code {
        return SqliteCodeSessionOutcome::InvalidCredentials;
    }

    let account_key = canonical_identity(account);
    let row = match sqlx::query(
        "SELECT u.id, u.tenant_id, u.username, u.display_name, u.email, u.phone, \
                COALESCE(u.email_verified, 0), COALESCE(u.phone_verified, 0), \
                u.last_login_at, u.password_changed_at \
         FROM iam_user u \
         JOIN iam_tenant_member m ON m.tenant_id = u.tenant_id AND m.user_id = u.id \
           AND m.status = 'active' \
         WHERE u.tenant_id = ? AND \
           (LOWER(u.username) = ? OR LOWER(u.email) = ? OR u.phone = ?) \
           AND u.status = 'active' AND u.is_deleted = 0 LIMIT 2",
    )
    .bind(tenant_id)
    .bind(&account_key)
    .bind(&account_key)
    .bind(&account_key)
    .fetch_all(sqlite)
    .await
    {
        Ok(rows) if rows.len() == 1 => rows.into_iter().next().expect("one row"),
        Ok(_) => return SqliteCodeSessionOutcome::InvalidCredentials,
        Err(error) => {
            return SqliteCodeSessionOutcome::Failed(format!(
                "load SQLite IAM code login account failed: {error}"
            ))
        }
    };

    let user = local_user_from_row(&row);
    if !crate::utils::code_login_contact_verified(&user, account, grant_type) {
        return SqliteCodeSessionOutcome::InvalidCredentials;
    }

    let organization_id =
        match resolve_scoped_login_organization(sqlite, tenant_id, &user.id, requested_scope).await
        {
            Ok(ScopedLoginOrganization::Personal) => None,
            Ok(ScopedLoginOrganization::Organization(organization_id)) => Some(organization_id),
            Ok(ScopedLoginOrganization::MembershipRequired) => {
                return SqliteCodeSessionOutcome::EnterpriseMembershipRequired;
            }
            Ok(ScopedLoginOrganization::SelectionRequired(organizations)) => {
                return SqliteCodeSessionOutcome::OrganizationSelectionRequired(organizations);
            }
            Err(error) => return SqliteCodeSessionOutcome::Failed(error),
        };
    match create_session(
        sqlite,
        config,
        &user,
        organization_id,
        runtime_app_id,
        session_ttl_seconds,
    )
    .await
    {
        Ok(session) => SqliteCodeSessionOutcome::Authenticated(session),
        Err(error) => SqliteCodeSessionOutcome::Failed(error),
    }
}

pub(crate) async fn authenticate_password_and_create_session(
    sqlite: &SqlitePool,
    config: &LocalIamConfig,
    tenant_id: &str,
    runtime_app_id: &str,
    account: &str,
    password: &str,
    session_ttl_seconds: u64,
    requested_scope: Option<LoginAccountScope>,
) -> SqlitePasswordSessionOutcome {
    let account_key = canonical_identity(account);
    let row = match sqlx::query(
        "SELECT u.id, u.tenant_id, u.username, u.display_name, u.email, u.phone, \
                COALESCE(u.email_verified, 0), COALESCE(u.phone_verified, 0), \
                u.last_login_at, u.password_changed_at, c.credential_hash, \
                COALESCE(c.failed_attempts, 0), c.locked_until \
         FROM iam_user u \
         JOIN iam_credential c ON c.tenant_id = u.tenant_id AND c.user_id = u.id \
           AND c.credential_type = 'password' AND c.status = 'active' \
         JOIN iam_tenant_member m ON m.tenant_id = u.tenant_id AND m.user_id = u.id \
           AND m.status = 'active' \
         WHERE u.tenant_id = ? AND \
           (LOWER(u.username) = ? OR LOWER(u.email) = ? OR u.phone = ?) \
           AND u.status = 'active' AND u.is_deleted = 0 LIMIT 2",
    )
    .bind(tenant_id)
    .bind(&account_key)
    .bind(&account_key)
    .bind(&account_key)
    .fetch_all(sqlite)
    .await
    {
        Ok(rows) if rows.len() == 1 => rows.into_iter().next().expect("one row"),
        Ok(_) => {
            // Timing parity with the PostgreSQL path: unknown or ambiguous
            // accounts spend one dummy verification before responding.
            crate::passwords::spend_absent_account_verification(password).await;
            return SqlitePasswordSessionOutcome::InvalidCredentials;
        }
        Err(error) => {
            return SqlitePasswordSessionOutcome::Failed(format!(
                "load SQLite IAM password credential failed: {error}"
            ))
        }
    };

    let user = local_user_from_row(&row);
    let password_hash: String = row.get(10);
    let failed_attempts: i32 = row.get(11);
    let locked_until = row
        .try_get::<Option<String>, _>(12)
        .ok()
        .flatten()
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(&value).ok())
        .map(|value| value.with_timezone(&chrono::Utc));
    let password_valid = verify_password_async(password_hash.clone(), password.to_owned()).await;
    if locked_until.is_some_and(|value| value > current_timestamp_utc()) {
        return if password_valid {
            SqlitePasswordSessionOutcome::AccountLocked
        } else {
            SqlitePasswordSessionOutcome::InvalidCredentials
        };
    }
    if !password_valid {
        // An expired lock restarts the run of attempts; see
        // `failed_attempt_baseline` for why the stale counter must not carry.
        let attempt_baseline =
            crate::passwords::failed_attempt_baseline(failed_attempts, locked_until.is_some());
        record_failed_password_attempt(sqlite, config, &user, attempt_baseline).await;
        return SqlitePasswordSessionOutcome::InvalidCredentials;
    }

    finalize_successful_password_login(sqlite, &user, password, &password_hash).await;
    let organization_id =
        match resolve_scoped_login_organization(sqlite, tenant_id, &user.id, requested_scope).await
        {
            Ok(ScopedLoginOrganization::Personal) => None,
            Ok(ScopedLoginOrganization::Organization(organization_id)) => Some(organization_id),
            Ok(ScopedLoginOrganization::MembershipRequired) => {
                return SqlitePasswordSessionOutcome::EnterpriseMembershipRequired;
            }
            Ok(ScopedLoginOrganization::SelectionRequired(organizations)) => {
                return SqlitePasswordSessionOutcome::OrganizationSelectionRequired(organizations);
            }
            Err(error) => return SqlitePasswordSessionOutcome::Failed(error),
        };
    match create_session(
        sqlite,
        config,
        &user,
        organization_id,
        runtime_app_id,
        session_ttl_seconds,
    )
    .await
    {
        Ok(session) => SqlitePasswordSessionOutcome::Authenticated(session),
        Err(error) => SqlitePasswordSessionOutcome::Failed(error),
    }
}

pub(crate) async fn resolve_session_from_headers(
    pool: &sdkwork_database_sqlx::DatabasePool,
    sqlite: &SqlitePool,
    headers: &axum::http::HeaderMap,
) -> Option<LocalSession> {
    let auth_token = read_bearer_header(headers)?;
    let access_token = read_access_token(headers)?;
    let context = sdkwork_iam_web_adapter::resolve_iam_app_context_from_dual_tokens_pool(
        pool,
        &auth_token,
        &access_token,
    )
    .await?;
    let user = load_user(sqlite, &context.tenant_id, &context.user_id).await?;
    Some(LocalSession {
        access_token,
        auth_token,
        refresh_token: String::new(),
        session_id: context.session_id.clone(),
        context,
        user,
        device_id: None,
    })
}

pub(crate) async fn revoke_session(
    sqlite: &SqlitePool,
    session_id: &str,
    tenant_id: &str,
    user_id: &str,
) -> Result<(), String> {
    let now = current_timestamp_utc().to_rfc3339();
    sqlx::query(
        "UPDATE iam_session SET revoked_at = ?, updated_at = ? \
         WHERE id = ? AND tenant_id = ? AND user_id = ? AND revoked_at IS NULL",
    )
    .bind(&now)
    .bind(&now)
    .bind(session_id)
    .bind(tenant_id)
    .bind(user_id)
    .execute(sqlite)
    .await
    .map_err(|error| format!("revoke SQLite IAM session failed: {error}"))?;
    Ok(())
}

async fn create_session(
    sqlite: &SqlitePool,
    config: &LocalIamConfig,
    user: &LocalIamUser,
    organization_id: Option<String>,
    runtime_app_id: &str,
    session_ttl_seconds: u64,
) -> Result<LocalSession, String> {
    let runtime_app_id = runtime_app_id.trim();
    if runtime_app_id.is_empty() {
        return Err("runtime appId is required for session creation".to_owned());
    }
    let now = current_timestamp_utc();
    let now_text = now.to_rfc3339();
    sqlx::query(
        "UPDATE iam_session SET revoked_at = ?, updated_at = ? \
         WHERE tenant_id = ? AND user_id = ? AND revoked_at IS NULL",
    )
    .bind(&now_text)
    .bind(&now_text)
    .bind(&user.tenant_id)
    .bind(&user.id)
    .execute(sqlite)
    .await
    .map_err(|error| format!("revoke active SQLite IAM sessions failed: {error}"))?;

    let (data_scope, permission_scope, user_surface, standard_role_codes, menu_visibility) =
        resolve_session_authorization(
            sqlite,
            &user.tenant_id,
            &user.id,
            organization_id.as_deref(),
        )
        .await?;
    let session_id = generate_opaque_token("session");
    let context = enrich_app_context(
        IamAppContext::new(
            user.tenant_id.clone(),
            organization_id.as_deref(),
            user.id.clone(),
            session_id.clone(),
            runtime_app_id.to_owned(),
            environment_from_config(&config.environment),
            DeploymentMode::Local,
            AuthLevel::Password,
            data_scope,
            permission_scope,
        ),
        user_surface,
        standard_role_codes,
        menu_visibility,
    );
    // The session row stores the resolved scope, never an absent organization:
    // `iam_session.organization_id` is NOT NULL with the platform sentinel
    // (`DATABASE_SPEC.md` §6.10), and the paired `login_scope` derives from it
    // (`API_SPEC.md` §10.4). Binding `None` wrote NULL for tenant-level logins.
    let organization_id = context.organization_scope();
    let login_scope = if sdkwork_iam_context_service::is_platform_organization_id(&organization_id)
    {
        "TENANT"
    } else {
        "ORGANIZATION"
    };
    let signing_key = ensure_signing_key(sqlite, &user.tenant_id).await?;
    // The SQLite adapter is a client-local cache with no installation table, so
    // it keeps the legacy derivation from the login context
    // (`APPLICATION_IDENTITY_SPEC.md` §4.1 rule 6). It never claims `USER`.
    let ownership_scope =
        sdkwork_iam_web_adapter::ApplicationOwnershipScope::derive_from_organization_scope(Some(
            organization_id.as_str(),
        ));
    let access_token = sign_local_session_token(
        &signing_key,
        "access",
        &context,
        ownership_scope,
        session_ttl_seconds,
    );
    let auth_token = sign_local_session_token(
        &signing_key,
        "auth",
        &context,
        ownership_scope,
        session_ttl_seconds,
    );
    let refresh_token = generate_opaque_token("refresh");
    let expires_at = (now + chrono::Duration::seconds(session_ttl_seconds as i64)).to_rfc3339();
    sqlx::query(
        "INSERT INTO iam_session \
         (id, tenant_id, organization_id, login_scope, user_id, app_id, environment, \
          deployment_mode, auth_level, auth_token_hash, auth_token_kid, access_token_hash, \
          access_token_kid, refresh_token_hash, refresh_token_kid, sharding_key, \
          sharding_strategy, data_scope_json, permission_scope_json, expires_at, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, 'local', 'password', ?, ?, ?, ?, ?, ?, ?, 'tenant', ?, ?, ?, ?, ?)",
    )
    .bind(&session_id)
    .bind(&user.tenant_id)
    .bind(&organization_id)
    .bind(login_scope)
    .bind(&user.id)
    .bind(runtime_app_id)
    .bind(&config.environment)
    .bind(hash_token(&auth_token))
    .bind(&signing_key.kid)
    .bind(hash_token(&access_token))
    .bind(&signing_key.kid)
    .bind(hash_token(&refresh_token))
    .bind(&signing_key.kid)
    .bind(&user.tenant_id)
    .bind(serde_json::to_string(&context.data_scope).unwrap_or_else(|_| "[]".to_owned()))
    .bind(serde_json::to_string(&context.permission_scope).unwrap_or_else(|_| "[]".to_owned()))
    .bind(&expires_at)
    .bind(&now_text)
    .bind(&now_text)
    .execute(sqlite)
    .await
    .map_err(|error| format!("insert SQLite IAM session failed: {error}"))?;

    Ok(LocalSession {
        access_token,
        auth_token,
        context,
        // The SQLite local runtime has a single device per database; the
        // Postgres-only device slot stays empty here.
        device_id: None,
        refresh_token,
        session_id,
        user: user.clone(),
    })
}

async fn resolve_session_authorization(
    sqlite: &SqlitePool,
    tenant_id: &str,
    user_id: &str,
    organization_id: Option<&str>,
) -> Result<
    (
        Vec<String>,
        Vec<String>,
        IamUserSurface,
        Vec<String>,
        serde_json::Value,
    ),
    String,
> {
    let organization_id = organization_id.unwrap_or("");
    let rows = sqlx::query(
        "SELECT r.code, b.effect, p.code FROM iam_role_binding b \
         JOIN iam_role r ON r.id = b.role_id AND r.tenant_id = b.tenant_id AND r.status = 'active' \
         JOIN iam_role_permission rp ON rp.role_id = r.id AND rp.tenant_id = b.tenant_id \
         JOIN iam_permission p ON p.id = rp.permission_id \
         WHERE b.tenant_id = ? AND b.status = 'active' AND b.effect IN ('allow', 'deny') \
           AND ((b.principal_kind = 'user' AND b.principal_id = ?) \
             OR (b.principal_kind = 'organization_membership' AND b.principal_id IN ( \
               SELECT id FROM iam_organization_membership \
               WHERE tenant_id = ? AND user_id = ? AND status = 'active'))) \
           AND (b.scope_kind = 'tenant' OR (? <> '' AND b.scope_kind = 'organization' AND b.scope_id = ?)) \
         ORDER BY r.code, b.effect, p.code LIMIT 10001",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(tenant_id)
    .bind(user_id)
    .bind(organization_id)
    .bind(organization_id)
    .fetch_all(sqlite)
    .await
    .map_err(|error| format!("load SQLite IAM permission scope failed: {error}"))?;
    let permission_rows = rows
        .iter()
        .map(|row| BindingPermissionRow {
            role_code: row.get(0),
            effect: row.get(1),
            permission_code: row.get(2),
        })
        .collect::<Vec<_>>();
    let exclusions = load_role_exclusions(sqlite, tenant_id).await?;
    let mut permission_scope = resolve_effective_permission_codes(&permission_rows, &exclusions);
    if permission_scope.is_empty() {
        permission_scope.push("iam:self".to_owned());
    }
    let standard_role_codes = permission_rows
        .iter()
        .filter(|row| row.effect == "allow")
        .map(|row| row.role_code.clone())
        .filter(|code| IAM_STANDARD_ROLE_CODES.contains(&code.as_str()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut data_scope = vec![format!("tenant:{tenant_id}")];
    if organization_id.is_empty() {
        data_scope.push(format!("user:{user_id}"));
    } else {
        data_scope.push(format!("organization:{organization_id}"));
    }
    let app = sqlx::query_scalar::<_, i32>(
        "SELECT EXISTS(SELECT 1 FROM iam_tenant_member WHERE tenant_id = ? AND user_id = ? AND status = 'active')",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_one(sqlite)
    .await
    .map_err(|error| format!("resolve SQLite IAM app surface failed: {error}"))?
        != 0;
    Ok((
        data_scope,
        permission_scope,
        IamUserSurface {
            app,
            organization_member: !organization_id.is_empty(),
        },
        standard_role_codes,
        // Local SQLite sessions carry no role menu policies (the table lives
        // in the Postgres IAM store); the locked-visible default applies.
        sdkwork_iam_context_service::default_session_menu_visibility(),
    ))
}

async fn load_role_exclusions(
    sqlite: &SqlitePool,
    tenant_id: &str,
) -> Result<Vec<RoleExclusionRule>, String> {
    let rows = sqlx::query(
        "SELECT r.code, er.code FROM iam_role_exclusion e \
         JOIN iam_role r ON r.id = e.role_id AND r.tenant_id = e.tenant_id \
         JOIN iam_role er ON er.id = e.excludes_role_id AND er.tenant_id = e.tenant_id \
         WHERE e.tenant_id = ? AND e.status = 'active' AND r.status = 'active' AND er.status = 'active' \
         LIMIT 1001",
    )
    .bind(tenant_id)
    .fetch_all(sqlite)
    .await
    .map_err(|error| format!("load SQLite IAM role exclusions failed: {error}"))?;
    Ok(rows
        .into_iter()
        .map(|row| RoleExclusionRule {
            role_code: row.get(0),
            excludes_role_code: row.get(1),
        })
        .collect())
}

/// Outcome of resolving the account type of one login on the embedded router.
enum ScopedLoginOrganization {
    /// Personal login: an explicit personal request, or an implicit login that
    /// named no account type. It always lands in the personal context, whatever
    /// memberships exist — the same rule the PostgreSQL router applies.
    Personal,
    /// Enterprise login with exactly one eligible organization: sign in to it
    /// directly instead of showing a one-option picker.
    Organization(String),
    /// Enterprise login with no eligible organization: there is nothing to sign
    /// in to, and a personal session would silently ignore the request.
    MembershipRequired,
    /// Enterprise login with more than one eligible organization: only the
    /// caller may choose. The embedded router has no selection surface, so the
    /// login fails closed with the candidates instead of resolving it on their
    /// behalf.
    SelectionRequired(Vec<String>),
}

/// Resolves the account type of a scoped login for the embedded SQLite router.
///
/// This applies the same 0/1/many rule as the PostgreSQL router. The embedded
/// router differs only in that it cannot host the selection challenge, so a
/// multi-enterprise login is refused rather than resolved by the server.
async fn resolve_scoped_login_organization(
    sqlite: &SqlitePool,
    tenant_id: &str,
    user_id: &str,
    requested_scope: Option<LoginAccountScope>,
) -> Result<ScopedLoginOrganization, String> {
    if requested_scope != Some(LoginAccountScope::Enterprise) {
        return Ok(ScopedLoginOrganization::Personal);
    }
    let organizations = eligible_login_organization_ids(sqlite, tenant_id, user_id).await?;
    match organizations.split_first() {
        None => Ok(ScopedLoginOrganization::MembershipRequired),
        Some((only, rest)) if rest.is_empty() => {
            Ok(ScopedLoginOrganization::Organization(only.clone()))
        }
        Some(_) => Ok(ScopedLoginOrganization::SelectionRequired(organizations)),
    }
}

/// Login-eligible organization ids of one user, one id per organization.
///
/// The ordering makes the primary organization lead, but it only decides which
/// row represents an organization: it never authorizes the server to pick a
/// login target on the caller's behalf.
async fn eligible_login_organization_ids(
    sqlite: &SqlitePool,
    tenant_id: &str,
    user_id: &str,
) -> Result<Vec<String>, String> {
    let rows = sqlx::query(
        "SELECT organization_id FROM iam_organization_membership \
         WHERE tenant_id = ? AND user_id = ? AND status = 'active' AND organization_id <> '0' \
         ORDER BY is_primary DESC, organization_id LIMIT 201",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_all(sqlite)
    .await
    .map_err(|error| format!("load SQLite IAM login organizations failed: {error}"))?;
    let mut organizations = Vec::new();
    let mut seen = BTreeSet::new();
    for row in rows {
        let organization_id: String = row.get(0);
        if organization_id.trim().is_empty() {
            continue;
        }
        if seen.insert(organization_id.clone()) {
            organizations.push(organization_id);
        }
    }
    Ok(organizations)
}

async fn ensure_signing_key(
    sqlite: &SqlitePool,
    tenant_id: &str,
) -> Result<LocalTenantSigningKey, String> {
    sdkwork_iam_bootstrap::ensure_sqlite_tenant_signing_key(sqlite, tenant_id)
        .await
        .map_err(|error| format!("provision SQLite IAM signing key failed: {error}"))?;
    let material = sdkwork_iam_bootstrap::load_sqlite_active_tenant_signing_key(sqlite, tenant_id)
        .await
        .map_err(|error| format!("load SQLite IAM signing key failed: {error}"))?
        .ok_or_else(|| format!("tenant signing key not provisioned for tenant {tenant_id}"))?;
    Ok(LocalTenantSigningKey {
        tenant_id: material.tenant_id,
        kid: material.kid,
        secret: material.secret,
    })
}

async fn load_user(sqlite: &SqlitePool, tenant_id: &str, user_id: &str) -> Option<LocalIamUser> {
    let row = sqlx::query(
        "SELECT id, tenant_id, username, display_name, email, phone, \
                COALESCE(email_verified, 0), COALESCE(phone_verified, 0), \
                last_login_at, password_changed_at \
         FROM iam_user WHERE tenant_id = ? AND id = ? AND status = 'active' AND is_deleted = 0",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(sqlite)
    .await
    .ok()??;
    Some(local_user_from_row(&row))
}

fn local_user_from_row(row: &sqlx::sqlite::SqliteRow) -> LocalIamUser {
    LocalIamUser {
        id: row.get(0),
        tenant_id: row.get(1),
        username: row.get(2),
        display_name: row.get(3),
        email: row.get(4),
        phone: row.get(5),
        email_verified: row.get::<i32, _>(6) != 0,
        phone_verified: row.get::<i32, _>(7) != 0,
        last_login_at: row.get(8),
        password_changed_at: row.get(9),
    }
}

async fn finalize_successful_password_login(
    sqlite: &SqlitePool,
    user: &LocalIamUser,
    password: &str,
    current_password_hash: &str,
) {
    // Transparent Argon2 parameter upgrade, mirroring the PostgreSQL path.
    if crate::passwords::password_hash_needs_rehash(current_password_hash) {
        if let Some(upgraded_hash) =
            crate::passwords::hash_password_async(password.to_owned()).await
        {
            let _ = sqlx::query(
                "UPDATE iam_credential SET credential_hash = ?, updated_at = ? \
                 WHERE tenant_id = ? AND user_id = ? AND credential_type = 'password' \
                   AND credential_hash = ?",
            )
            .bind(&upgraded_hash)
            .bind(current_timestamp_utc().to_rfc3339())
            .bind(&user.tenant_id)
            .bind(&user.id)
            .bind(current_password_hash)
            .execute(sqlite)
            .await;
        }
    }
    let now = current_timestamp_utc().to_rfc3339();
    let _ = sqlx::query(
        "UPDATE iam_credential SET failed_attempts = 0, locked_until = NULL, last_used_at = ?, updated_at = ? \
         WHERE tenant_id = ? AND user_id = ? AND credential_type = 'password'",
    )
    .bind(&now)
    .bind(&now)
    .bind(&user.tenant_id)
    .bind(&user.id)
    .execute(sqlite)
    .await;
    let _ = sqlx::query(
        "UPDATE iam_user SET last_login_at = ?, updated_at = ? WHERE tenant_id = ? AND id = ?",
    )
    .bind(&now)
    .bind(&now)
    .bind(&user.tenant_id)
    .bind(&user.id)
    .execute(sqlite)
    .await;
}

async fn record_failed_password_attempt(
    sqlite: &SqlitePool,
    config: &LocalIamConfig,
    user: &LocalIamUser,
    failed_attempts: i32,
) {
    let now = current_timestamp_utc();
    let attempts = failed_attempts + 1;
    let locked_until = (attempts >= config.login_max_attempts as i32)
        .then(|| now + chrono::Duration::minutes(i64::from(config.login_lockout_minutes)))
        .map(|value| value.to_rfc3339());
    let _ = sqlx::query(
        "UPDATE iam_credential SET failed_attempts = ?, locked_until = ?, updated_at = ? \
         WHERE tenant_id = ? AND user_id = ? AND credential_type = 'password'",
    )
    .bind(attempts)
    .bind(locked_until)
    .bind(now.to_rfc3339())
    .bind(&user.tenant_id)
    .bind(&user.id)
    .execute(sqlite)
    .await;
}
