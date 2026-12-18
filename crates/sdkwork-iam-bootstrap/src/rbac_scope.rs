//! Canonical RBAC permission-scope resolution for IAM kernel.
//! Implements allow/deny binding precedence and role-exclusion (SoD) per IMF spec.

use std::collections::{BTreeMap, BTreeSet};

use sdkwork_iam_context_service::{
    has_permission_in_scope, permission_matches, IAM_STANDARD_ROLE_CODES,
    ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL,
};
use sqlx::{PgPool, Postgres, Row, Transaction};

#[derive(Debug)]
pub struct RoleAssignmentValidationError {
    message: String,
    source: Option<sqlx::Error>,
}

impl RoleAssignmentValidationError {
    fn validation(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: None,
        }
    }

    fn database(error: sqlx::Error) -> Self {
        Self {
            message: error.to_string(),
            source: Some(error),
        }
    }

    pub fn into_parts(self) -> (String, Option<sqlx::Error>) {
        (self.message, self.source)
    }
}

impl From<String> for RoleAssignmentValidationError {
    fn from(message: String) -> Self {
        Self::validation(message)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingPermissionRow {
    pub role_code: String,
    pub effect: String,
    pub permission_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleExclusionRule {
    pub role_code: String,
    pub excludes_role_code: String,
}

const BINDING_SCOPE_SQL: &str = " \
  AND ( \
    $3::text IS NULL \
    OR ($3::text <> '' AND $3::text <> '0' AND b.scope_kind = 'organization' AND b.scope_id = $3) \
    OR b.scope_kind = 'tenant' \
    OR ($3::text <> '' AND $3::text <> '0' AND b.scope_kind = 'department' AND b.organization_id = $3 AND b.scope_id IN ( \
      SELECT da.department_id FROM iam_department_assignment da \
      JOIN iam_department d ON d.tenant_id = da.tenant_id AND d.organization_id = da.organization_id \
        AND d.id = da.department_id AND d.status = 'active' \
      WHERE da.tenant_id = $1 AND da.organization_id = $3 AND da.user_id = $2 AND da.status = 'active' \
        AND da.organization_membership_id IN ( \
          SELECT m.id FROM iam_organization_membership m \
          JOIN iam_user u ON u.tenant_id = m.tenant_id AND u.id = m.user_id \
            AND u.status = 'active' AND COALESCE(u.is_deleted, 0) = 0 \
          WHERE m.tenant_id = $1 AND m.organization_id = $3 \
            AND m.user_id = $2 AND m.status = 'active'))) \
  ) \
  AND (b.effective_from IS NULL OR b.effective_from = '' \
       OR (b.effective_from ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' \
           AND b.effective_from::timestamptz <= now())) \
  AND (b.effective_to IS NULL OR b.effective_to = '' \
       OR (b.effective_to ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' \
           AND b.effective_to::timestamptz > now()))";

const PRINCIPAL_MATCH_SQL: &str = " \
  ( \
    (b.principal_kind = 'organization_membership' AND b.principal_id IN ( \
      SELECT m.id FROM iam_organization_membership m \
      JOIN iam_user u ON u.tenant_id = m.tenant_id AND u.id = m.user_id \
       AND u.status = 'active' AND COALESCE(u.is_deleted, 0) = 0 \
      WHERE m.tenant_id = $1 AND m.user_id = $2 AND m.status = 'active' \
        AND (b.scope_kind = 'tenant' OR m.organization_id = $3))) \
    OR (b.principal_kind = 'user' AND b.principal_id = $2 \
        AND (b.scope_kind = 'tenant' OR EXISTS ( \
          SELECT 1 FROM iam_organization_membership m \
          WHERE m.tenant_id = $1 AND m.organization_id = $3 \
            AND m.user_id = $2 AND m.status = 'active'))) \
    OR (b.principal_kind = 'group' AND b.principal_id IN ( \
      SELECT gm.group_id FROM iam_group_member gm \
      JOIN iam_group g ON g.id = gm.group_id AND g.tenant_id = gm.tenant_id AND g.status = 'active' \
        AND (b.scope_kind = 'tenant' OR g.organization_id = $3) \
      WHERE gm.tenant_id = $1 AND gm.principal_kind = 'user' AND gm.principal_id = $2 AND gm.status = 'active' \
    )) \
    OR (b.principal_kind = 'service_account' AND b.principal_id = $2) \
  )";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataScope {
    Department,
    DepartmentAndChildren,
    Organization,
    SelfOnly,
    Tenant,
}

const PRINCIPAL_DATA_SCOPE_SQL: &str = "SELECT b.scope_kind, b.data_scope_kind \
           FROM iam_role_binding b \
           JOIN iam_role_permission rp \
             ON rp.tenant_id = b.tenant_id AND rp.role_id = b.role_id \
           JOIN iam_permission p ON p.id = rp.permission_id \
           JOIN iam_user caller ON caller.tenant_id = $1 AND caller.id = $2 \
            AND caller.status = 'active' AND COALESCE(caller.is_deleted, 0) = 0 \
           JOIN iam_organization target ON target.tenant_id = $1 AND target.id = $4 \
            AND target.status = 'active' \
          WHERE b.tenant_id = $1 AND b.status = 'active' AND b.effect = 'allow' \
            AND p.code = $3 \
            AND (b.scope_kind = 'tenant' \
                 OR (b.scope_kind = 'organization' AND b.scope_id = $4) \
                 OR (b.scope_kind = 'department' AND b.organization_id = $4 \
                     AND EXISTS ( \
                       SELECT 1 FROM iam_department_assignment da \
                       JOIN iam_department d ON d.tenant_id = da.tenant_id \
                         AND d.organization_id = da.organization_id \
                         AND d.id = da.department_id AND d.status = 'active' \
                       WHERE da.tenant_id = $1 AND da.organization_id = $4 \
                         AND da.user_id = $2 AND da.department_id = b.scope_id \
                         AND da.status = 'active' \
                         AND EXISTS ( \
                           SELECT 1 FROM iam_organization_membership dm \
                           WHERE dm.tenant_id = da.tenant_id \
                             AND dm.id = da.organization_membership_id \
                             AND dm.organization_id = $4 AND dm.user_id = $2 \
                             AND dm.status = 'active'))))
            AND ((b.principal_kind = 'user' AND b.principal_id = $2 \
                  AND (b.scope_kind = 'tenant' OR EXISTS ( \
                    SELECT 1 FROM iam_organization_membership m \
                    WHERE m.tenant_id = $1 AND m.organization_id = $4 \
                      AND m.user_id = $2 AND m.status = 'active'))) \
                 OR (b.principal_kind = 'organization_membership' \
                     AND b.principal_id IN ( \
                       SELECT m.id FROM iam_organization_membership m \
                       JOIN iam_user u ON u.tenant_id = m.tenant_id AND u.id = m.user_id \
                        AND u.status = 'active' AND COALESCE(u.is_deleted, 0) = 0 \
                       WHERE m.tenant_id = $1 AND m.organization_id = $4 \
                         AND m.user_id = $2 AND m.status = 'active')) \
                 OR (b.principal_kind = 'group' AND b.principal_id IN ( \
                       SELECT gm.group_id FROM iam_group_member gm \
                       JOIN iam_group g ON g.id = gm.group_id AND g.tenant_id = gm.tenant_id \
                        AND g.status = 'active' AND g.organization_id = $4 \
                       WHERE gm.tenant_id = $1 AND gm.principal_kind = 'user' \
                         AND gm.principal_id = $2 AND gm.status = 'active'))) \
            AND (b.effective_from IS NULL OR b.effective_from = '' \
                 OR (b.effective_from ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' \
                     AND b.effective_from::timestamptz <= now())) \
            AND (b.effective_to IS NULL OR b.effective_to = '' \
                 OR (b.effective_to ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' \
                     AND b.effective_to::timestamptz > now()))";

/// Resolves the widest data scope an allow binding grants for a read surface.
///
/// Each binding contributes `(scope_kind, data_scope_kind)`. `data_scope_kind`
/// is either an explicit narrowing or the legacy `scope` value added by
/// migration 0049 as the column default — `scope` means "same as the binding's
/// own scope", so it expands through `scope_kind` instead of collapsing to
/// `self`. The function-level permission check already decided *whether* the
/// caller may read; this decides *how much data* may be returned. Empty or
/// unknown input fails closed; `deny` bindings are handled earlier.
pub fn resolve_data_scope<'a, I>(bindings: I) -> DataScope
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let mut widest = DataScope::SelfOnly;
    let rank = |scope: DataScope| match scope {
        DataScope::SelfOnly => 0,
        DataScope::Department => 1,
        DataScope::DepartmentAndChildren => 2,
        DataScope::Organization => 3,
        DataScope::Tenant => 4,
    };
    for (scope_kind, data_scope_kind) in bindings {
        let binding_scope = match scope_kind {
            "tenant" => DataScope::Tenant,
            "organization" => DataScope::Organization,
            "department" => DataScope::Department,
            _ => DataScope::SelfOnly,
        };
        let requested_scope = match data_scope_kind {
            "tenant" => DataScope::Tenant,
            "organization" => DataScope::Organization,
            "department_and_children" => DataScope::DepartmentAndChildren,
            "department" => DataScope::Department,
            // Legacy default: inherit the binding's own scope.
            "scope" | "" => binding_scope,
            "self" => DataScope::SelfOnly,
            _ => DataScope::SelfOnly,
        };
        let scope = if scope_kind == "department" {
            // A subtree filter narrows within the bound department tree rather than widening it.
            match requested_scope {
                DataScope::SelfOnly | DataScope::Department | DataScope::DepartmentAndChildren => {
                    requested_scope
                }
                _ => DataScope::Department,
            }
        } else if rank(requested_scope) > rank(binding_scope) {
            binding_scope
        } else {
            requested_scope
        };
        if rank(scope) > rank(widest) {
            widest = scope;
        }
    }
    widest
}

/// Loads the caller's active allow bindings for one permission and resolves the
/// widest data scope they grant. Bindings outside their effective window are
/// ignored; a caller with no matching binding gets `SelfOnly` (fail-closed).
pub async fn resolve_principal_data_scope(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    permission_code: &str,
    target_organization_id: &str,
) -> Result<DataScope, sqlx::Error> {
    let rows: Vec<(String, String)> = sqlx::query_as(PRINCIPAL_DATA_SCOPE_SQL)
        .bind(tenant_id)
        .bind(user_id)
        .bind(permission_code)
        .bind(target_organization_id)
        .fetch_all(pg)
        .await?;
    Ok(resolve_data_scope(rows.iter().map(
        |(scope_kind, data_scope_kind)| (scope_kind.as_str(), data_scope_kind.as_str()),
    )))
}

#[cfg(test)]
mod data_scope_tests {
    use super::{
        resolve_data_scope, DataScope, BINDING_SCOPE_SQL, PRINCIPAL_DATA_SCOPE_SQL,
        PRINCIPAL_MATCH_SQL,
    };

    #[test]
    fn department_bindings_require_assignment_in_the_requested_organization() {
        assert!(BINDING_SCOPE_SQL.contains("da.organization_id = $3"));
        assert!(BINDING_SCOPE_SQL.contains("da.user_id = $2"));
        assert!(BINDING_SCOPE_SQL.contains("da.status = 'active'"));
        assert!(BINDING_SCOPE_SQL.contains("d.status = 'active'"));
        assert!(BINDING_SCOPE_SQL.contains("m.organization_id = $3"));
        assert!(BINDING_SCOPE_SQL.contains("m.status = 'active'"));
        assert!(BINDING_SCOPE_SQL.contains("u.status = 'active'"));
        assert!(BINDING_SCOPE_SQL.contains("COALESCE(u.is_deleted, 0) = 0"));
    }

    #[test]
    fn target_organization_scope_never_borrows_another_organizations_bindings() {
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("target.tenant_id = $1 AND target.id = $4"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("target.status = 'active'"));
        assert!(
            PRINCIPAL_DATA_SCOPE_SQL.contains("b.scope_kind = 'organization' AND b.scope_id = $4")
        );
        assert!(PRINCIPAL_DATA_SCOPE_SQL
            .contains("b.scope_kind = 'department' AND b.organization_id = $4"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("da.organization_id = $4"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("da.department_id = b.scope_id"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("da.status = 'active'"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("d.status = 'active'"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("dm.status = 'active'"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("dm.organization_id = $4"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("m.organization_id = $4"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("g.organization_id = $4"));
        assert!(PRINCIPAL_DATA_SCOPE_SQL.contains("caller.status = 'active'"));
        assert!(!PRINCIPAL_DATA_SCOPE_SQL.contains("b.scope_id IN"));
    }

    #[test]
    fn principal_matching_rechecks_live_identity_and_organization() {
        assert!(PRINCIPAL_MATCH_SQL.contains("u.status = 'active'"));
        assert!(PRINCIPAL_MATCH_SQL.contains("COALESCE(u.is_deleted, 0) = 0"));
        assert!(PRINCIPAL_MATCH_SQL.contains("m.organization_id = $3"));
        assert!(PRINCIPAL_MATCH_SQL.contains("g.organization_id = $3"));
    }

    #[test]
    fn empty_bindings_fail_closed_to_self() {
        assert_eq!(
            resolve_data_scope([] as [(&str, &str); 0]),
            DataScope::SelfOnly
        );
    }

    #[test]
    fn widest_allow_wins_regardless_of_order() {
        assert_eq!(
            resolve_data_scope([
                ("department", "department"),
                ("tenant", "tenant"),
                ("organization", "organization"),
            ]),
            DataScope::Tenant,
        );
        assert_eq!(
            resolve_data_scope([
                ("department", "department_and_children"),
                ("department", "department"),
            ]),
            DataScope::DepartmentAndChildren,
        );
    }

    #[test]
    fn malformed_data_scopes_never_widen_the_binding_scope() {
        for (binding_scope, requested_scope, expected) in [
            (
                "department",
                "department_and_children",
                DataScope::DepartmentAndChildren,
            ),
            ("department", "organization", DataScope::Department),
            ("department", "tenant", DataScope::Department),
            ("organization", "tenant", DataScope::Organization),
            (
                "organization",
                "department_and_children",
                DataScope::DepartmentAndChildren,
            ),
            ("tenant", "self", DataScope::SelfOnly),
        ] {
            assert_eq!(
                resolve_data_scope([(binding_scope, requested_scope)]),
                expected,
                "{binding_scope} binding with {requested_scope} data scope"
            );
        }
    }

    #[test]
    fn legacy_scope_value_inherits_the_binding_scope() {
        assert_eq!(resolve_data_scope([("tenant", "scope")]), DataScope::Tenant,);
        assert_eq!(
            resolve_data_scope([("organization", "scope")]),
            DataScope::Organization,
        );
        assert_eq!(
            resolve_data_scope([("organization", "scope"), ("tenant", "scope")]),
            DataScope::Tenant,
        );
    }

    #[test]
    fn unknown_values_degrade_to_self() {
        assert_eq!(
            resolve_data_scope([("tenant", "unexpected"), ("unknown", "scope")]),
            DataScope::SelfOnly,
        );
        assert_eq!(
            resolve_data_scope([("tenant", "self")]),
            DataScope::SelfOnly,
        );
    }
}

pub fn violates_role_exclusion(
    active_role_codes: &BTreeSet<String>,
    new_role_code: &str,
    exclusions: &[RoleExclusionRule],
) -> Option<String> {
    for rule in exclusions {
        let (assigned_role, counterpart) = if new_role_code == rule.role_code {
            (rule.role_code.as_str(), rule.excludes_role_code.as_str())
        } else if new_role_code == rule.excludes_role_code {
            (rule.excludes_role_code.as_str(), rule.role_code.as_str())
        } else {
            continue;
        };

        if active_role_codes.contains(counterpart) {
            return Some(format!(
                "role assignment violates separation of duties between {} and {}",
                assigned_role, counterpart
            ));
        }
    }
    None
}

pub async fn load_active_allow_role_codes_for_principal(
    pg: &PgPool,
    tenant_id: &str,
    principal_kind: &str,
    principal_id: &str,
    scope_kind: &str,
    scope_id: &str,
) -> Result<Vec<String>, String> {
    let sql = format!(
        "SELECT DISTINCT r.code \
         FROM iam_role_binding b \
         JOIN iam_role r ON r.id = b.role_id AND r.tenant_id = b.tenant_id AND r.status = 'active' \
            AND {ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL} \
         WHERE b.tenant_id = $1 AND b.status = 'active' AND b.effect = 'allow' \
           AND b.principal_kind = $2 AND b.principal_id = $3 \
           AND b.scope_kind = $4 AND b.scope_id = $5 \
         ORDER BY r.code \
         LIMIT $6"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(principal_kind)
        .bind(principal_id)
        .bind(scope_kind)
        .bind(scope_id)
        .bind(crate::limits::IAM_RBAC_ROLE_CODE_ROW_LIMIT + 1)
        .fetch_all(pg)
        .await
        .map_err(|error| format!("load active role codes failed: {error}"))?;

    if rows.len() > crate::limits::IAM_RBAC_ROLE_CODE_ROW_LIMIT as usize {
        return Err(format!(
            "active role codes exceed limit of {}",
            crate::limits::IAM_RBAC_ROLE_CODE_ROW_LIMIT
        ));
    }

    Ok(rows
        .into_iter()
        .map(|row| row.get::<String, _>(0))
        .collect())
}

pub async fn ensure_role_assignment_allowed(
    pg: &PgPool,
    tenant_id: &str,
    principal_kind: &str,
    principal_id: &str,
    scope_kind: &str,
    scope_id: &str,
    new_role_code: &str,
) -> Result<(), String> {
    if new_role_code.trim().is_empty() {
        return Err("role code is required for assignment validation".to_string());
    }

    let active_roles = load_active_allow_role_codes_for_principal(
        pg,
        tenant_id,
        principal_kind,
        principal_id,
        scope_kind,
        scope_id,
    )
    .await?;
    let active_set = active_roles.into_iter().collect::<BTreeSet<_>>();
    let exclusions = load_role_exclusion_rules(pg, tenant_id).await?;
    if let Some(message) = violates_role_exclusion(&active_set, new_role_code, &exclusions) {
        return Err(message);
    }
    Ok(())
}

pub async fn ensure_role_assignment_allowed_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    principal_kind: &str,
    principal_id: &str,
    scope_kind: &str,
    scope_id: &str,
    new_role_code: &str,
) -> Result<(), RoleAssignmentValidationError> {
    if new_role_code.trim().is_empty() {
        return Err(RoleAssignmentValidationError::validation(
            "role code is required for assignment validation",
        ));
    }
    let sql = format!(
        "SELECT DISTINCT r.code \
         FROM iam_role_binding b \
         JOIN iam_role r ON r.id = b.role_id AND r.tenant_id = b.tenant_id AND r.status = 'active' \
            AND {ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL} \
         WHERE b.tenant_id = $1 AND b.status = 'active' AND b.effect = 'allow' \
           AND b.principal_kind = $2 AND b.principal_id = $3 \
           AND b.scope_kind = $4 AND b.scope_id = $5 \
         ORDER BY r.code \
         LIMIT $6"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(principal_kind)
        .bind(principal_id)
        .bind(scope_kind)
        .bind(scope_id)
        .bind(crate::limits::IAM_RBAC_ROLE_CODE_ROW_LIMIT + 1)
        .fetch_all(&mut **tx)
        .await
        .map_err(RoleAssignmentValidationError::database)?;
    let active_role_count = rows.len();
    if active_role_count > crate::limits::IAM_RBAC_ROLE_CODE_ROW_LIMIT as usize {
        return Err(RoleAssignmentValidationError::validation(format!(
            "active role codes exceed limit of {}",
            crate::limits::IAM_RBAC_ROLE_CODE_ROW_LIMIT
        )));
    }
    let active_set = rows
        .into_iter()
        .map(|row| row.get::<String, _>(0))
        .collect::<BTreeSet<_>>();
    let exclusions = sqlx::query(
        "SELECT r.code, er.code \
         FROM iam_role_exclusion e \
         JOIN iam_role r ON r.id = e.role_id AND r.tenant_id = e.tenant_id \
         JOIN iam_role er ON er.id = e.excludes_role_id AND er.tenant_id = e.tenant_id \
         WHERE e.tenant_id = $1 AND e.status = 'active' \
           AND r.status = 'active' AND er.status = 'active' \
         LIMIT $2",
    )
    .bind(tenant_id)
    .bind(crate::limits::IAM_RBAC_EXCLUSION_ROW_LIMIT + 1)
    .fetch_all(&mut **tx)
    .await
    .map_err(RoleAssignmentValidationError::database)?;
    if exclusions.len() > crate::limits::IAM_RBAC_EXCLUSION_ROW_LIMIT as usize {
        return Err(RoleAssignmentValidationError::validation(format!(
            "role exclusion rules exceed limit of {}",
            crate::limits::IAM_RBAC_EXCLUSION_ROW_LIMIT
        )));
    }
    let exclusions = exclusions
        .into_iter()
        .map(|row| RoleExclusionRule {
            role_code: row.get(0),
            excludes_role_code: row.get(1),
        })
        .collect::<Vec<_>>();
    if let Some(message) = violates_role_exclusion(&active_set, new_role_code, &exclusions) {
        return Err(RoleAssignmentValidationError::validation(message));
    }
    Ok(())
}

/// Resolve effective permission codes from binding rows, applying deny precedence and SoD exclusions.
pub fn resolve_effective_permission_codes(
    rows: &[BindingPermissionRow],
    exclusions: &[RoleExclusionRule],
) -> Vec<String> {
    let active_roles = rows
        .iter()
        .map(|row| row.role_code.as_str())
        .collect::<BTreeSet<_>>();
    let stripped_roles = roles_suppressed_by_exclusions(&active_roles, exclusions);

    let mut allowed = BTreeSet::new();
    let mut denied = BTreeSet::new();
    for row in rows {
        if stripped_roles.contains(row.role_code.as_str()) {
            continue;
        }
        if row.effect == "deny" {
            denied.insert(row.permission_code.clone());
        } else if row.effect == "allow" {
            allowed.insert(row.permission_code.clone());
        }
    }

    let mut effective: Vec<String> = allowed
        .into_iter()
        .filter(|code| !denied.iter().any(|deny| permission_matches(deny, code)))
        .collect();
    effective.sort();
    effective.dedup();
    effective
}

fn roles_suppressed_by_exclusions<'a>(
    active_roles: &'a BTreeSet<&'a str>,
    exclusions: &[RoleExclusionRule],
) -> BTreeSet<String> {
    let mut suppressed = BTreeSet::new();
    for rule in exclusions {
        if active_roles.contains(rule.role_code.as_str())
            && active_roles.contains(rule.excludes_role_code.as_str())
        {
            suppressed.insert(rule.excludes_role_code.clone());
        }
    }
    suppressed
}

pub async fn load_role_permission_codes(
    pg: &PgPool,
    tenant_id: &str,
    role_id: &str,
) -> Result<Vec<String>, String> {
    let rows = sqlx::query(
        "SELECT DISTINCT p.code \
         FROM iam_role_permission rp \
         JOIN iam_permission p ON p.id = rp.permission_id \
         WHERE rp.tenant_id = $1 AND rp.role_id = $2 \
           AND COALESCE(p.status, 'active') <> 'retired' \
         ORDER BY p.code \
         LIMIT $3",
    )
    .bind(tenant_id)
    .bind(role_id)
    .bind(crate::limits::IAM_RBAC_ROLE_PERMISSION_ROW_LIMIT + 1)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load role permission codes failed: {error}"))?;

    if rows.len() > crate::limits::IAM_RBAC_ROLE_PERMISSION_ROW_LIMIT as usize {
        return Err(format!(
            "role permission codes exceed limit of {}",
            crate::limits::IAM_RBAC_ROLE_PERMISSION_ROW_LIMIT
        ));
    }

    Ok(rows
        .into_iter()
        .map(|row| row.get::<String, _>(0))
        .collect())
}

pub fn ensure_assigner_covers_role_permissions(
    assigner_scope: &[String],
    role_permission_codes: &[String],
) -> Result<(), String> {
    // The organization console role is a catalog-exact grant, not a platform
    // wildcard. Its assigner must hold its dedicated management permission.
    if role_permission_codes.iter().any(|code| code == "*") {
        if !has_permission_in_scope(assigner_scope, "*") {
            return Err(
                "assigner lacks global wildcard permission required to grant this role".to_string(),
            );
        }
        return Ok(());
    }

    for required in role_permission_codes {
        if !has_permission_in_scope(assigner_scope, required) {
            return Err(format!(
                "assigner lacks permission {required} required to grant this role"
            ));
        }
    }
    Ok(())
}

pub async fn ensure_role_grant_within_assigner_scope(
    pg: &PgPool,
    tenant_id: &str,
    role_id: &str,
    assigner_scope: &[String],
) -> Result<(), String> {
    if has_permission_in_scope(assigner_scope, "*") {
        return Ok(());
    }
    let role_permissions = load_role_permission_codes(pg, tenant_id, role_id).await?;
    ensure_assigner_covers_role_permissions(assigner_scope, &role_permissions)
}

pub async fn ensure_role_grant_within_assigner_scope_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    role_id: &str,
    assigner_scope: &[String],
) -> Result<(), RoleAssignmentValidationError> {
    if has_permission_in_scope(assigner_scope, "*") {
        return Ok(());
    }
    let rows = sqlx::query(
        "SELECT DISTINCT p.code \
         FROM iam_role_permission rp \
         JOIN iam_permission p ON p.id = rp.permission_id \
         WHERE rp.tenant_id = $1 AND rp.role_id = $2 \
           AND COALESCE(p.status, 'active') <> 'retired' \
         ORDER BY p.code \
         LIMIT $3",
    )
    .bind(tenant_id)
    .bind(role_id)
    .bind(crate::limits::IAM_RBAC_ROLE_PERMISSION_ROW_LIMIT + 1)
    .fetch_all(&mut **tx)
    .await
    .map_err(RoleAssignmentValidationError::database)?;
    if rows.len() > crate::limits::IAM_RBAC_ROLE_PERMISSION_ROW_LIMIT as usize {
        return Err(RoleAssignmentValidationError::validation(format!(
            "role permission codes exceed limit of {}",
            crate::limits::IAM_RBAC_ROLE_PERMISSION_ROW_LIMIT
        )));
    }
    let role_permissions = rows
        .into_iter()
        .map(|row| row.get::<String, _>(0))
        .collect::<Vec<_>>();
    ensure_assigner_covers_role_permissions(assigner_scope, &role_permissions)
        .map_err(RoleAssignmentValidationError::validation)
}

pub fn ensure_permission_grant_within_assigner_scope(
    assigner_scope: &[String],
    permission_code: &str,
) -> Result<(), String> {
    if has_permission_in_scope(assigner_scope, permission_code) {
        Ok(())
    } else {
        Err(format!(
            "assigner lacks permission {permission_code} required to grant it to a role"
        ))
    }
}

pub async fn load_binding_permission_rows(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    organization_id: Option<&str>,
) -> Result<Vec<BindingPermissionRow>, String> {
    let sql = format!(
        "SELECT r.code, b.effect, p.code \
         FROM iam_role_binding b \
         JOIN iam_role r ON r.id = b.role_id AND r.tenant_id = b.tenant_id AND r.status = 'active' \
            AND {ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL} \
         JOIN iam_role_permission rp ON rp.role_id = r.id AND rp.tenant_id = b.tenant_id \
         JOIN iam_permission p ON p.id = rp.permission_id \
         WHERE b.tenant_id = $1 AND b.status = 'active' \
           AND COALESCE(p.status, 'active') <> 'retired' \
           AND b.effect IN ('allow', 'deny') \
           AND {PRINCIPAL_MATCH_SQL} \
           {BINDING_SCOPE_SQL} \
         ORDER BY r.code, b.effect, p.code \
         LIMIT $4"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(user_id)
        .bind(organization_id.unwrap_or(""))
        .bind(crate::limits::IAM_RBAC_BINDING_ROW_LIMIT + 1)
        .fetch_all(pg)
        .await
        .map_err(|error| format!("load binding permission rows failed: {error}"))?;

    if rows.len() > crate::limits::IAM_RBAC_BINDING_ROW_LIMIT as usize {
        return Err(format!(
            "RBAC binding permission rows exceed limit of {}",
            crate::limits::IAM_RBAC_BINDING_ROW_LIMIT
        ));
    }

    Ok(rows
        .into_iter()
        .map(|row| BindingPermissionRow {
            role_code: row.get(0),
            effect: row.get(1),
            permission_code: row.get(2),
        })
        .collect())
}

pub async fn load_role_exclusion_rules(
    pg: &PgPool,
    tenant_id: &str,
) -> Result<Vec<RoleExclusionRule>, String> {
    let rows = sqlx::query(
        "SELECT r.code, er.code \
         FROM iam_role_exclusion e \
         JOIN iam_role r ON r.id = e.role_id AND r.tenant_id = e.tenant_id \
         JOIN iam_role er ON er.id = e.excludes_role_id AND er.tenant_id = e.tenant_id \
         WHERE e.tenant_id = $1 AND e.status = 'active' \
           AND r.status = 'active' AND er.status = 'active' \
         LIMIT $2",
    )
    .bind(tenant_id)
    .bind(crate::limits::IAM_RBAC_EXCLUSION_ROW_LIMIT + 1)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load role exclusion rules failed: {error}"))?;

    if rows.len() > crate::limits::IAM_RBAC_EXCLUSION_ROW_LIMIT as usize {
        return Err(format!(
            "role exclusion rules exceed limit of {}",
            crate::limits::IAM_RBAC_EXCLUSION_ROW_LIMIT
        ));
    }

    Ok(rows
        .into_iter()
        .map(|row| RoleExclusionRule {
            role_code: row.get(0),
            excludes_role_code: row.get(1),
        })
        .collect())
}

pub async fn resolve_user_permission_scope(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    organization_id: Option<&str>,
) -> Result<Vec<String>, String> {
    let rows = load_binding_permission_rows(pg, tenant_id, user_id, organization_id).await?;
    let exclusions = load_role_exclusion_rules(pg, tenant_id).await?;
    Ok(resolve_effective_permission_codes(&rows, &exclusions))
}

pub async fn user_has_permission_code(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    permission_code: &str,
) -> Result<bool, String> {
    let scope = resolve_user_permission_scope(pg, tenant_id, user_id, None).await?;
    Ok(has_permission_in_scope(&scope, permission_code))
}

pub async fn load_binding_data_scopes(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    organization_id: Option<&str>,
) -> Result<Vec<String>, String> {
    let sql = format!(
        "SELECT DISTINCT b.scope_kind, b.scope_id \
         FROM iam_role_binding b \
         WHERE b.tenant_id = $1 AND b.status = 'active' AND b.effect = 'allow' \
           AND {PRINCIPAL_MATCH_SQL} \
           {BINDING_SCOPE_SQL} \
         LIMIT $4"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(user_id)
        .bind(organization_id.unwrap_or(""))
        .bind(crate::limits::IAM_RBAC_DATA_SCOPE_ROW_LIMIT + 1)
        .fetch_all(pg)
        .await
        .map_err(|error| format!("load binding data scopes failed: {error}"))?;

    if rows.len() > crate::limits::IAM_RBAC_DATA_SCOPE_ROW_LIMIT as usize {
        return Err(format!(
            "binding data scopes exceed limit of {}",
            crate::limits::IAM_RBAC_DATA_SCOPE_ROW_LIMIT
        ));
    }

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let scope_kind: String = row.get(0);
            let scope_id: String = row.get(1);
            if scope_kind.is_empty() || scope_id.is_empty() {
                None
            } else {
                Some(format!("{scope_kind}:{scope_id}"))
            }
        })
        .collect())
}

pub async fn resolve_session_scopes(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    organization_id: Option<&str>,
) -> Result<(Vec<String>, Vec<String>), String> {
    let mut data_scope = BTreeSet::new();
    data_scope.insert(format!("tenant:{tenant_id}"));
    if let Some(organization_id) =
        organization_id.filter(|value| !value.is_empty() && *value != "0")
    {
        data_scope.insert(format!("organization:{organization_id}"));
    } else {
        data_scope.insert(format!("user:{user_id}"));
    }
    data_scope.extend(load_binding_data_scopes(pg, tenant_id, user_id, organization_id).await?);

    let mut permission_scope =
        resolve_user_permission_scope(pg, tenant_id, user_id, organization_id).await?;
    if has_active_tenant_member(pg, tenant_id, user_id).await? {
        permission_scope.push(TENANT_DIRECTORY_READ_PERMISSION.to_string());
    }
    if permission_scope.is_empty() {
        permission_scope.push("iam:self".to_string());
    }

    Ok((
        data_scope.into_iter().collect(),
        dedupe_sorted(permission_scope),
    ))
}

/// Permission scope entry that marks an active tenant member.
///
/// Tenant membership is a directory fact, not a role: every active
/// `iam_tenant_member` row means the person belongs to the tenant and may read
/// its organization/department/membership structure. Writing stays behind the
/// explicit `iam.*` directory permissions, so this grants only the read side.
pub const TENANT_DIRECTORY_READ_PERMISSION: &str = "tenant_directory:read";

async fn has_active_tenant_member(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
) -> Result<bool, String> {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS( \
            SELECT 1 FROM iam_tenant_member \
            WHERE tenant_id = $1 AND user_id = $2 AND status = 'active' \
         )",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_one(pg)
    .await
    .map_err(|error| format!("resolve tenant membership scope failed: {error}"))
}

pub async fn resolve_standard_role_codes(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    organization_id: Option<&str>,
) -> Result<Vec<String>, String> {
    let sql = format!(
        "SELECT DISTINCT r.code \
         FROM iam_role_binding b \
         JOIN iam_role r ON r.id = b.role_id AND r.tenant_id = b.tenant_id AND r.status = 'active' \
            AND {ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL} \
         WHERE b.tenant_id = $1 AND b.status = 'active' AND b.effect = 'allow' \
           AND r.code = ANY($4) \
           AND {PRINCIPAL_MATCH_SQL} \
           {BINDING_SCOPE_SQL} \
         ORDER BY r.code"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(user_id)
        .bind(organization_id.unwrap_or(""))
        .bind(IAM_STANDARD_ROLE_CODES)
        .fetch_all(pg)
        .await
        .map_err(|error| format!("resolve standard role codes failed: {error}"))?;

    Ok(rows
        .into_iter()
        .map(|row| row.get::<String, _>(0))
        .collect())
}

/// One stored `iam_role_menu_policy` row fed into session merging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleMenuPolicyRow {
    pub target_kind: String,
    pub target_id: String,
    pub visibility: String,
}

/// Merges stored role menu-policy rows into the effective session policy.
///
/// Precedence is most-restrictive-wins per target: if any of the member's
/// roles hides a target, the merged entry is `hidden`; otherwise a locked
/// entry stays `locked`. The default becomes `hidden` only when at least
/// one role declares a hidden default. The result always carries
/// `defaultVisibility` and omits empty override maps so the console-side
/// normalizer sees one canonical shape. This policy is presentation-only;
/// it never grants page access.
pub fn merge_role_menu_policies(rows: &[RoleMenuPolicyRow]) -> serde_json::Value {
    fn absorb(map: &mut BTreeMap<String, bool>, target_id: &str, hidden: bool) {
        let entry = map.entry(target_id.to_string()).or_insert(false);
        *entry = *entry || hidden;
    }

    let mut default_hidden = false;
    let mut pages: BTreeMap<String, bool> = BTreeMap::new();
    let mut groups: BTreeMap<String, bool> = BTreeMap::new();
    for row in rows {
        let hidden = row.visibility == "hidden";
        match row.target_kind.as_str() {
            "default" => {
                if hidden {
                    default_hidden = true;
                }
            }
            "group" => absorb(&mut groups, &row.target_id, hidden),
            "page" => absorb(&mut pages, &row.target_id, hidden),
            _ => {}
        }
    }

    let to_object = |map: &BTreeMap<String, bool>| {
        serde_json::Value::Object(
            map.iter()
                .map(|(key, hidden)| {
                    (
                        key.clone(),
                        serde_json::Value::String(
                            if *hidden { "hidden" } else { "locked" }.to_string(),
                        ),
                    )
                })
                .collect(),
        )
    };

    serde_json::json!({
        "defaultVisibility": if default_hidden { "hidden" } else { "locked" },
        "pages": to_object(&pages),
        "groups": to_object(&groups),
    })
}

/// Resolves the effective menu-visibility policy for a session from the
/// allow bindings' roles. Deny bindings do not contribute (they remove
/// permissions; menu presentation follows the surviving roles). Tenant
/// sessions resolve tenant-scoped bindings the same way permission scope
/// does. Absent rows yield the locked-visible default.
pub async fn resolve_session_menu_visibility(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    organization_id: Option<&str>,
) -> Result<serde_json::Value, String> {
    let sql = format!(
        "SELECT mp.target_kind, mp.target_id, mp.visibility \
         FROM iam_role_binding b \
         JOIN iam_role r ON r.id = b.role_id AND r.tenant_id = b.tenant_id AND r.status = 'active' \
            AND {ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL} \
         JOIN iam_role_menu_policy mp ON mp.role_id = r.id AND mp.tenant_id = b.tenant_id \
         WHERE b.tenant_id = $1 AND b.status = 'active' AND b.effect = 'allow' \
           AND {PRINCIPAL_MATCH_SQL} \
           {BINDING_SCOPE_SQL}"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(user_id)
        .bind(organization_id.unwrap_or(""))
        .fetch_all(pg)
        .await
        .map_err(|error| format!("resolve session menu visibility failed: {error}"))?;

    let policy_rows = rows
        .iter()
        .map(|row| RoleMenuPolicyRow {
            target_kind: row.get::<String, _>(0),
            target_id: row.get::<String, _>(1),
            visibility: row.get::<String, _>(2),
        })
        .collect::<Vec<_>>();
    Ok(merge_role_menu_policies(&policy_rows))
}

fn dedupe_sorted(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values.dedup();
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(role: &str, effect: &str, permission: &str) -> BindingPermissionRow {
        BindingPermissionRow {
            role_code: role.to_string(),
            effect: effect.to_string(),
            permission_code: permission.to_string(),
        }
    }

    #[test]
    fn deny_binding_removes_allowed_permission() {
        let rows = vec![
            row("org_admin", "allow", "iam.users.read"),
            row("org_admin", "deny", "iam.users.read"),
        ];
        let effective = resolve_effective_permission_codes(&rows, &[]);
        assert!(!effective.contains(&"iam.users.read".to_string()));
    }

    #[test]
    fn deny_wildcard_suppresses_domain_permissions() {
        let rows = vec![
            row("org_admin", "allow", "iam.users.read"),
            row("org_admin", "allow", "iam.users.create"),
            row("custom", "deny", "iam.*"),
        ];
        let effective = resolve_effective_permission_codes(&rows, &[]);
        assert!(effective.is_empty());
    }

    #[test]
    fn menu_policy_merge_is_most_restrictive_per_target() {
        let row = |target_kind: &str, target_id: &str, visibility: &str| RoleMenuPolicyRow {
            target_kind: target_kind.to_string(),
            target_id: target_id.to_string(),
            visibility: visibility.to_string(),
        };
        // No rows: locked-visible default, empty override maps.
        assert_eq!(
            merge_role_menu_policies(&[]),
            serde_json::json!({"defaultVisibility": "locked", "pages": {}, "groups": {}})
        );
        // Hidden dominates locked for the same target across roles.
        let merged = merge_role_menu_policies(&[
            row("page", "roles", "locked"),
            row("page", "roles", "hidden"),
            row("group", "settings", "locked"),
            row("group", "settings", "locked"),
        ]);
        assert_eq!(
            merged,
            serde_json::json!({
                "defaultVisibility": "locked",
                "pages": {"roles": "hidden"},
                "groups": {"settings": "locked"},
            })
        );
        // A hidden default from any role hides the default; unknown kinds and
        // unknown visibility values are ignored (locked wins by validity).
        let merged = merge_role_menu_policies(&[
            row("default", "*", "hidden"),
            row("bogus", "x", "hidden"),
            row("page", "seats", "visible"),
        ]);
        assert_eq!(
            merged,
            serde_json::json!({
                "defaultVisibility": "hidden",
                "pages": {"seats": "locked"},
                "groups": {},
            })
        );
    }

    #[test]
    fn role_exclusion_strips_conflicting_role_permissions() {
        let rows = vec![
            row("org_finance", "allow", "commerce.payments.read"),
            row("org_auditor", "allow", "iam.audit_events.read"),
        ];
        let exclusions = vec![RoleExclusionRule {
            role_code: "org_finance".to_string(),
            excludes_role_code: "org_auditor".to_string(),
        }];
        let effective = resolve_effective_permission_codes(&rows, &exclusions);
        assert!(effective.contains(&"commerce.payments.read".to_string()));
        assert!(!effective.contains(&"iam.audit_events.read".to_string()));
    }

    #[test]
    fn assignment_validation_blocks_conflicting_roles() {
        let mut active = BTreeSet::from(["org_finance".to_string()]);
        let exclusions = vec![RoleExclusionRule {
            role_code: "org_finance".to_string(),
            excludes_role_code: "org_auditor".to_string(),
        }];
        assert!(violates_role_exclusion(&active, "org_auditor", &exclusions).is_some());
        assert!(violates_role_exclusion(&active, "org_admin", &exclusions).is_none());
        active.insert("org_auditor".to_string());
        assert!(violates_role_exclusion(&active, "org_assistant", &exclusions).is_none());
    }

    #[test]
    fn assigner_must_cover_role_permissions() {
        let assigner = vec!["iam.*".to_string()];
        assert!(ensure_assigner_covers_role_permissions(
            &assigner,
            &["iam.users.read".to_string()]
        )
        .is_ok());
        assert!(ensure_assigner_covers_role_permissions(
            &assigner,
            &["commerce.orders.read".to_string()]
        )
        .is_err());
        let super_admin = vec!["*".to_string()];
        assert!(ensure_assigner_covers_role_permissions(&super_admin, &["*".to_string()]).is_ok());
    }
}
