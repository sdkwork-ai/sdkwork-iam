//! Organization membership of the enterprise console's full-access role.
//!
//! The role is bound only at organization scope to the current super
//! administrator, never at tenant scope. Revocation disables only these bindings.

use chrono::Utc;
use sqlx::{Postgres, Row, Transaction};

const ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE: &str = "org_enterprise_console_admin";
const CONSOLE_GRANTS: &[&str] = &[
    "iam.self",
    "iam:self",
    "iam.organizations.read",
    // Tenant console administration, without turning organization members into
    // tenant administrators. Organization-scoped grants retain the normal scope checks.
    "iam.roles.read",
    "iam.roles.manage",
    "iam.roles.create",
    "iam.roles.update",
    "iam.roles.delete",
    "iam.role_permissions.read",
    "iam.role_permissions.create",
    "iam.role_permissions.delete",
    "iam.role_bindings.read",
    "iam.role_bindings.create",
    "iam.role_bindings.update",
    "iam.role_bindings.delete",
    "iam.role_menu_policies.read",
    "iam.role_menu_policies.update",
    // Reverse the console's onboarding pages and resource managers.
    "iam.users.read",
    "iam.users.create",
    "iam.users.update",
    "iam.users.delete",
    "iam.departments.read",
    "iam.departments.create",
    "iam.departments.update",
    "iam.departments.delete",
    "iam.memberships.create",
    "iam.memberships.read",
    "iam.memberships.update",
    "iam.memberships.deactivate",
    "iam.assignments.create",
    "iam.assignments.read",
    "iam.assignments.update",
    "iam.assignments.deactivate",
    "iam.positions.read",
    "iam.positions.create",
    "iam.positions.update",
    "iam.positions.delete",
    "iam.security_events.read",
    "providerAccounts.list",
    "providerAccounts.retrieve",
    "providerAccounts.create",
    "providerAccounts.update",
    "providerAccounts.delete",
    "providerAccounts.default",
    "providerAccounts.credentials.create",
    "providerAccounts.credentials.list",
    "providerAccounts.credentials.reveal",
    "providerAccounts.credentials.update",
    "providerAccounts.credentials.revoke",
    "providerAccounts.credentials.delete",
    "agent.business.*",
    "agent.business.provider_binding.*",
    "ai.*",
    "intelligence.models.*",
    "skills.marketplace.*",
    "plugins.admin.*",
    "prompts.admin.*",
    "mcp.admin.*",
    "appstore.listings.admin.*",
    "log.tenant.*",
    "memory.backend.*",
    "knowledge.spaces.read",
    "knowledge.platform.manage",
    "enterprise.settings.*",
    "commerce.*",
    "order.*",
    "payment.*",
    "membership.*",
    "promotion.*",
    "iam.enterprise_orders.*",
    "iam.enterprise_seats.*",
    "appstore.listings.*",
    "appstore.publishers.*",
    "appstore.catalog.*",
    "appstore.market_channels.*",
    "appstore.market_releases.*",
    "apps.app_center.*",
    "iam.oauth.read",
    "iam.oauth.manage",
    "iam.api_keys.read",
    "iam.public_api_keys.read",
    "iam.client_credentials.*",
    "system.site.read",
    "system.settings.read",
];

/// Resolve active catalog codes matching the organization console's grants.
///
/// The role never stores the global wildcard. Every stored permission is an
/// actual catalog code, so deny rules and downstream route checks stay intact.
pub(crate) async fn organization_enterprise_console_grants_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
) -> Result<Vec<(String, String)>, String> {
    // The IAM catalog is platform-wide; materialize only concrete grants.
    // A LIKE pattern cannot be used literally here: '_' and '%' are wildcards.
    let rows = sqlx::query(
        "SELECT id, code FROM iam_permission \
         WHERE COALESCE(status, 'active') = 'active' \
           AND strpos(code, '.') > 1 AND code !~ '\\*' \
         ORDER BY code LIMIT 10000",
    )
    .fetch_all(&mut **tx)
    .await
    .map_err(|error| format!("organization enterprise console permissions unavailable: {error}"))?;
    let _tenant_id = tenant_id;
    Ok(rows.into_iter().filter_map(|row| {
        let code: String = row.get("code");
        let allowed = CONSOLE_GRANTS.iter().any(|pattern| {
            pattern.ends_with(".*").then(|| pattern.strip_suffix(".*").unwrap_or_default()).map_or_else(
                || pattern == &code,
                |prefix| code.strip_prefix(&format!("{prefix}.")).is_some_and(|tail| {
                    let mut segments = tail.split('.');
                    let head = segments.next().unwrap_or_default();
                    !head.is_empty() && segments.next().is_none()
                }),
            )
        });
        allowed.then(|| (row.get("id"), code))
    }).collect())
}

pub(crate) async fn sync_organization_enterprise_console_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    organization_id: &str,
    membership_id: &str,
    enabled: bool,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    // The fixed console role is usable only while this membership is the sole
    // caller-authorized owner. A partial index enforces one active owner per
    // organization, so ON CONFLICT supports a changed owner without touching
    // other custom roles or explicit deny bindings.
    sqlx::query("UPDATE iam_role_binding b SET status = 'disabled', updated_at = $4 \
       FROM iam_role r WHERE b.tenant_id = $1 AND b.organization_id = $2 \
         AND b.principal_kind = 'organization_membership' AND b.principal_id <> $3 \
         AND b.scope_kind = 'organization' AND b.scope_id = $2 AND b.status = 'active' \
         AND r.tenant_id = b.tenant_id AND r.id = b.role_id \
         AND r.organization_id IN ('0', $2) AND r.code = $5")
        .bind(tenant_id).bind(organization_id).bind(membership_id).bind(&now)
        .bind(ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE).execute(&mut **tx).await
        .map_err(|error| format!("organization console permissions could not be revoked: {error}"))?;
    if !enabled { return Ok(()); }
    let grants = organization_enterprise_console_grants_tx(tx, tenant_id).await?;
    if !grants.iter().any(|(_, code)| code == "iam.self" || code == "iam:self") {
        return Err("organization enterprise console permission catalog is incomplete".to_owned());
    }
    let role_id = sdkwork_iam_bootstrap::standard_role_id(
        tenant_id,
        ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE,
    );
    sqlx::query("SAVEPOINT org_console").execute(&mut **tx).await
        .map_err(|error| format!("organization console savepoint failed: {error}"))?;
    sqlx::query(
        "INSERT INTO iam_role \
          (id, tenant_id, organization_id, code, name, description, status, standard, source, version, created_at, updated_at) \
         VALUES ($1, $2, '0', $3, 'Enterprise Console Administrator', \
                 'Full entitlement to the organization enterprise console', 'active', 1, 'organization', 1, $4, $4) \
         ON CONFLICT (tenant_id, organization_id, code) DO UPDATE SET \
           status = 'active', updated_at = EXCLUDED.updated_at",
    )
    .bind(&role_id)
    .bind(tenant_id)
    .bind(ORGANIZATION_ENTERPRISE_CONSOLE_ROLE_CODE)
    .bind(&now)
    .execute(&mut **tx)
    .await
    .map_err(|error| format!("organization console role could not be stored: {error}"))?;
    for (permission_id, code) in &grants {
        debug_assert!(!code.contains('*'));
        sqlx::query(
            "INSERT INTO iam_role_permission (id, tenant_id, role_id, permission_id, created_at) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (tenant_id, role_id, permission_id) DO NOTHING",
        )
        .bind(sdkwork_iam_bootstrap::standard_role_permission_id(tenant_id, &role_id, permission_id))
        .bind(tenant_id)
        .bind(&role_id)
        .bind(permission_id)
        .bind(&now)
        .execute(&mut **tx)
        .await
        .map_err(|error| format!("organization console permissions could not be stored: {error}"))?;
    }
    sqlx::query(
        "INSERT INTO iam_role_binding \
          (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
           scope_kind, scope_id, effect, data_scope_kind, effective_from, effective_to, status, created_at, updated_at) \
         SELECT $1, $2, $3, $4, 'organization_membership', $5, 'organization', $3, 'allow', 'scope', '', '', 'active', $6, $6 \
         WHERE NOT EXISTS (SELECT 1 FROM iam_role_binding \
           WHERE tenant_id = $2 AND role_id = $4 AND principal_kind = 'organization_membership' \
             AND principal_id = $5 AND scope_kind = 'organization' AND scope_id = $3 AND effect = 'deny') \
         ON CONFLICT (tenant_id, role_id, principal_kind, principal_id, scope_kind, scope_id) DO UPDATE \
           SET organization_id = EXCLUDED.organization_id, status = 'active', \
               data_scope_kind = 'scope', effect = 'allow', \
               effective_from = '', effective_to = '', updated_at = EXCLUDED.updated_at",
    )
    .bind(sdkwork_iam_bootstrap::new_iam_snowflake_id())
    .bind(tenant_id)
    .bind(organization_id)
    .bind(&role_id)
    .bind(membership_id)
    .bind(&now)
    .execute(&mut **tx)
    .await
    .map_err(|error| format!("organization console role binding could not be stored: {error}"))?;
    let role_is_active: Option<bool> = sqlx::query_scalar(
        "SELECT r.status = 'active' AND r.organization_id = '0' AND EXISTS (\
           SELECT 1 FROM iam_role_binding b WHERE b.tenant_id = r.tenant_id \
             AND b.role_id = r.id AND b.organization_id = $3 AND b.scope_kind = 'organization' \
             AND b.scope_id = $3 AND b.status = 'active' AND b.effect = 'allow' \
             AND b.principal_kind = 'organization_membership' AND b.principal_id = $4) \
         FROM iam_role r WHERE r.tenant_id = $1 AND r.id = $2",
    ).bind(tenant_id).bind(&role_id).bind(organization_id).bind(membership_id)
    .fetch_optional(&mut **tx).await
    .map_err(|error| format!("organization console role verification failed: {error}"))?
    .flatten();
    if role_is_active != Some(true) {
        sqlx::query("ROLLBACK TO SAVEPOINT org_console").execute(&mut **tx).await
            .map_err(|error| format!("organization console rollback failed: {error}"))?;
        sqlx::query("RELEASE SAVEPOINT org_console").execute(&mut **tx).await
            .map_err(|error| format!("organization console rollback failed: {error}"))?;
        return Err("organization console role binding was not activated (a deny binding may conflict)".to_owned());
    }
    sqlx::query("RELEASE SAVEPOINT org_console").execute(&mut **tx).await
        .map_err(|error| format!("organization console transaction could not commit: {error}"))?;
    Ok(())
}
