//! IAM evidence loader for organization management-scope decisions.
//!
//! The authorization rules live in
//! `sdkwork_iam_context_service::management_scope`; this module only loads the
//! IAM-owned identity, role, binding, exclusion and department evidence and
//! projects scoped members for sibling modules. Membership never reads IAM
//! tables.

use sqlx::{PgPool, Row};

use sdkwork_iam_context_service::{
    decide_organization_management_scope, ManagementBindingEffect, ManagementBindingScopeKind,
    ManagementCallerEvidence, ManagementDataScopeKind, ManagementDecisionInput,
    ManagementDepartmentHierarchy, ManagementGrantEvidence, ManagementRoleExclusion,
    ManagementScope, ManagementScopeDecision, ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL,
};

use crate::organization_directory::{organization_capability, IamDirectoryError};

/// One active IAM user projected for a scoped commercial-seat operation.
///
/// The department list contains only active departments inside the caller's
/// resolved scope. A restricted caller must never receive another department
/// merely because the member also belongs to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IamScopedOrganizationMember {
    pub user_id: String,
    pub membership_id: Option<String>,
    pub display_name: Option<String>,
    pub username: Option<String>,
    pub email: Option<String>,
    /// IAM-owned contact phone. Membership masks this before it reaches a
    /// seat-list caller; the port returns the raw value so a scoped search can
    /// match on it without membership ever reading an IAM table.
    pub phone: Option<String>,
    pub one_id: Option<String>,
    pub departments: Vec<IamScopedOrganizationDepartment>,
}

/// One visible department of a scoped IAM member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IamScopedOrganizationDepartment {
    pub department_id: String,
    pub name: String,
}

fn capability_permission(capability: &str) -> Option<&'static str> {
    match capability.trim() {
        organization_capability::TEAM_SEAT_READ => Some("commerce.memberships.seats.read"),
        organization_capability::TEAM_SEAT_MANAGE => Some("commerce.memberships.seats.manage"),
        organization_capability::TEAM_SEAT_EXPORT => Some("commerce.memberships.seats.export"),
        _ => None,
    }
}

/// Resolves the caller's current management grant for one IAM capability.
///
/// The permission mapping is IAM-owned: callers name a semantic capability and
/// never encode a role name or derive a scope from client input.
pub(crate) async fn resolve_organization_management_scope(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    actor_user_id: &str,
    capability: &str,
) -> Result<ManagementScopeDecision, IamDirectoryError> {
    let Some(required_permission) = capability_permission(capability) else {
        return Ok(ManagementScopeDecision::Denied);
    };

    let identity = sqlx::query(
        r#"
        SELECT
            EXISTS (
                SELECT 1 FROM iam_tenant_member tm
                WHERE tm.tenant_id = CAST($1 AS TEXT)
                  AND tm.user_id = CAST($3 AS TEXT)
                  AND tm.status = 'active'
            ) AS tenant_member_active,
            EXISTS (
                SELECT 1 FROM iam_user u
                WHERE u.tenant_id = CAST($1 AS TEXT)
                  AND u.id = CAST($3 AS TEXT)
                  AND u.status = 'active'
                  AND COALESCE(u.is_deleted, 0) = 0
            ) AS identity_active,
            EXISTS (
                SELECT 1 FROM iam_organization_membership m
                WHERE m.tenant_id = CAST($1 AS TEXT)
                  AND m.organization_id = CAST($2 AS TEXT)
                  AND m.user_id = CAST($3 AS TEXT)
                  AND m.status = 'active'
            ) AS organization_member_active,
            EXISTS (
                SELECT 1 FROM iam_organization o
                WHERE o.tenant_id = CAST($1 AS TEXT)
                  AND o.id = CAST($2 AS TEXT)
                  AND o.status = 'active'
            ) AS organization_active
        "#,
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(actor_user_id)
    .fetch_one(pg)
    .await
    .map_err(|error| {
        IamDirectoryError::new(format!(
            "failed to load IAM management-scope identity evidence: {error}"
        ))
    })?;

    let organization_active: bool = identity.get("organization_active");
    if !organization_active {
        return Ok(ManagementScopeDecision::Denied);
    }
    let caller = ManagementCallerEvidence {
        tenant_membership_active: identity.get("tenant_member_active"),
        identity_active: identity.get("identity_active"),
        organization_member_active: identity.get("organization_member_active"),
        active_department_ids: load_active_actor_departments(
            pg,
            tenant_id,
            organization_id,
            actor_user_id,
        )
        .await?,
    };

    let departments = load_active_department_hierarchy(pg, tenant_id, organization_id).await?;
    let grants = load_management_grants(pg, tenant_id, organization_id, actor_user_id).await?;
    let exclusions = load_role_exclusions(pg, tenant_id).await?;
    Ok(decide_organization_management_scope(
        &ManagementDecisionInput {
            target_organization_id: organization_id,
            target_organization_active: organization_active,
            required_permission,
            now: chrono::Utc::now(),
            caller: &caller,
            grants: &grants,
            role_exclusions: &exclusions,
            departments: &departments,
        },
    ))
}

async fn load_active_actor_departments(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    actor_user_id: &str,
) -> Result<Vec<String>, IamDirectoryError> {
    sqlx::query_scalar(
        r#"
        SELECT DISTINCT da.department_id
        FROM iam_department_assignment da
        JOIN iam_organization_membership m
          ON m.tenant_id = da.tenant_id
         AND m.organization_id = da.organization_id
         AND m.id = da.organization_membership_id
         AND m.user_id = da.user_id
         AND m.status = 'active'
        JOIN iam_department d
          ON d.tenant_id = da.tenant_id
         AND d.organization_id = da.organization_id
         AND d.id = da.department_id
         AND d.status = 'active'
        JOIN iam_user u
          ON u.tenant_id = da.tenant_id
         AND u.id = da.user_id
         AND u.status = 'active'
         AND COALESCE(u.is_deleted, 0) = 0
        WHERE da.tenant_id = CAST($1 AS TEXT)
          AND da.organization_id = CAST($2 AS TEXT)
          AND da.user_id = CAST($3 AS TEXT)
          AND da.status = 'active'
          AND (da.effective_from IS NULL OR da.effective_from = ''
               OR da.effective_from::TIMESTAMPTZ <= NOW())
          AND (da.effective_to IS NULL OR da.effective_to = ''
               OR da.effective_to::TIMESTAMPTZ > NOW())
        ORDER BY da.department_id
        "#,
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(actor_user_id)
    .fetch_all(pg)
    .await
    .map_err(|error| {
        IamDirectoryError::new(format!(
            "failed to load the actor's active IAM departments: {error}"
        ))
    })
}

async fn load_active_department_hierarchy(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
) -> Result<ManagementDepartmentHierarchy, IamDirectoryError> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        r#"
        SELECT id, parent_department_id
        FROM iam_department
        WHERE tenant_id = CAST($1 AS TEXT)
          AND organization_id = CAST($2 AS TEXT)
          AND status = 'active'
        "#,
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_all(pg)
    .await
    .map_err(|error| {
        IamDirectoryError::new(format!(
            "failed to load active IAM departments for management scope: {error}"
        ))
    })?;
    Ok(ManagementDepartmentHierarchy::from_active_departments(rows))
}

async fn load_management_grants(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    actor_user_id: &str,
) -> Result<Vec<ManagementGrantEvidence>, IamDirectoryError> {
    let sql = format!(
        r#"
        SELECT
            r.code AS role_code,
            r.organization_id AS role_organization_id,
            p.code AS permission_code,
            b.effect AS binding_effect,
            b.scope_kind AS scope_kind,
            b.organization_id AS binding_organization_id,
            b.scope_id AS scope_id,
            b.data_scope_kind AS data_scope_kind,
            b.effective_from AS effective_from,
            b.effective_to AS effective_to
        FROM iam_role_binding b
        JOIN iam_role r
          ON r.id = b.role_id
         AND r.tenant_id = b.tenant_id
         AND r.status = 'active'
         AND {ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL}
        JOIN iam_role_permission rp
          ON rp.tenant_id = b.tenant_id
         AND rp.role_id = b.role_id
        JOIN iam_permission p
          ON p.id = rp.permission_id
         AND COALESCE(p.status, 'active') <> 'retired'
        WHERE b.tenant_id = CAST($1 AS TEXT)
          AND b.status = 'active'
          AND b.effect IN ('allow', 'deny')
          AND (
              b.scope_kind = 'tenant'
              OR (
                  b.scope_kind IN ('organization', 'department')
                  AND b.organization_id = CAST($2 AS TEXT)
              )
          )
          AND (
              (b.principal_kind = 'user' AND b.principal_id = CAST($3 AS TEXT))
              OR (
                  b.principal_kind = 'organization_membership'
                  AND EXISTS (
                      SELECT 1 FROM iam_organization_membership pm
                      WHERE pm.tenant_id = b.tenant_id
                        AND pm.id = b.principal_id
                        AND pm.user_id = CAST($3 AS TEXT)
                        AND pm.status = 'active'
                        AND (b.scope_kind = 'tenant'
                             OR pm.organization_id = CAST($2 AS TEXT))
                  )
              )
              OR (
                  b.principal_kind = 'group'
                  AND EXISTS (
                      SELECT 1
                      FROM iam_group_member gm
                      JOIN iam_group g
                        ON g.id = gm.group_id
                       AND g.tenant_id = gm.tenant_id
                       AND g.status = 'active'
                      WHERE gm.tenant_id = b.tenant_id
                        AND gm.principal_kind = 'user'
                        AND gm.principal_id = CAST($3 AS TEXT)
                        AND gm.status = 'active'
                        AND (b.scope_kind = 'tenant'
                             OR g.organization_id = CAST($2 AS TEXT))
                  )
              )
          )
        ORDER BY r.code, b.effect, p.code
        "#
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(organization_id)
        .bind(actor_user_id)
        .fetch_all(pg)
        .await
        .map_err(|error| {
            IamDirectoryError::new(format!(
                "failed to load IAM management-scope bindings: {error}"
            ))
        })?;

    let mut grants = Vec::with_capacity(rows.len());
    for row in rows {
        let scope_kind: Option<ManagementBindingScopeKind> =
            ManagementBindingScopeKind::parse(row.get::<String, _>("scope_kind").as_str());
        let data_scope_kind: Option<ManagementDataScopeKind> =
            ManagementDataScopeKind::parse(row.get::<String, _>("data_scope_kind").as_str());
        let effect: Option<ManagementBindingEffect> =
            ManagementBindingEffect::parse(row.get::<String, _>("binding_effect").as_str());
        let (Some(scope_kind), Some(data_scope_kind), Some(effect)) =
            (scope_kind, data_scope_kind, effect)
        else {
            // Unknown vocabulary must not widen or grant a scope.
            continue;
        };
        grants.push(ManagementGrantEvidence {
            role_code: row.get("role_code"),
            role_active: true,
            role_organization_id: row.get("role_organization_id"),
            permission_code: row.get("permission_code"),
            permission_active: true,
            binding_active: true,
            principal_matches: true,
            effect,
            scope_kind,
            binding_organization_id: row.get("binding_organization_id"),
            scope_id: row.get("scope_id"),
            data_scope_kind,
            effective_from: row.get("effective_from"),
            effective_to: row.get("effective_to"),
        });
    }
    Ok(grants)
}

async fn load_role_exclusions(
    pg: &PgPool,
    tenant_id: &str,
) -> Result<Vec<ManagementRoleExclusion>, IamDirectoryError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        r#"
        SELECT role.code, excluded.code
        FROM iam_role_exclusion e
        JOIN iam_role role
          ON role.id = e.role_id
         AND role.tenant_id = e.tenant_id
         AND role.status = 'active'
        JOIN iam_role excluded
          ON excluded.id = e.excludes_role_id
         AND excluded.tenant_id = e.tenant_id
         AND excluded.status = 'active'
        WHERE e.tenant_id = CAST($1 AS TEXT)
          AND e.status = 'active'
        "#,
    )
    .bind(tenant_id)
    .fetch_all(pg)
    .await
    .map_err(|error| {
        IamDirectoryError::new(format!(
            "failed to load active IAM role exclusions for management scope: {error}"
        ))
    })?;
    Ok(rows
        .into_iter()
        .map(|(role_code, excludes_role_code)| ManagementRoleExclusion {
            role_code,
            excludes_role_code,
            active: true,
        })
        .collect())
}

/// Filters candidate users to those currently inside a caller's grant.
///
/// A full-organization grant retains every candidate. Restricted grants require
/// a live active organization membership, active IAM user and at least one
/// active department assignment inside the resolved department set. A member
/// with several departments qualifies when any one matches.
pub(crate) async fn filter_organization_member_ids_in_management_scope(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    scope: &ManagementScope,
    candidate_user_ids: &[String],
) -> Result<Vec<String>, IamDirectoryError> {
    if candidate_user_ids.is_empty() {
        return Ok(Vec::new());
    }
    let department_ids = match scope {
        ManagementScope::AllOrganization => return Ok(candidate_user_ids.to_vec()),
        ManagementScope::SelfOnly => return Ok(Vec::new()),
        ManagementScope::Departments { department_ids } => department_ids,
    };
    if department_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_scalar(
        r#"
        SELECT DISTINCT m.user_id
        FROM iam_organization_membership m
        JOIN iam_user u
          ON u.tenant_id = m.tenant_id
         AND u.id = m.user_id
         AND u.status = 'active'
         AND COALESCE(u.is_deleted, 0) = 0
        WHERE m.tenant_id = CAST($1 AS TEXT)
          AND m.organization_id = CAST($2 AS TEXT)
          AND m.user_id = ANY(CAST($4 AS TEXT[]))
          AND m.status = 'active'
          AND EXISTS (
              SELECT 1
              FROM iam_department_assignment da
              JOIN iam_department d
                ON d.tenant_id = da.tenant_id
               AND d.organization_id = da.organization_id
               AND d.id = da.department_id
               AND d.status = 'active'
              WHERE da.tenant_id = m.tenant_id
                AND da.organization_id = m.organization_id
                AND da.organization_membership_id = m.id
                AND da.user_id = m.user_id
                AND da.status = 'active'
                AND da.department_id = ANY(CAST($3 AS TEXT[]))
                AND (da.effective_from IS NULL OR da.effective_from = ''
                     OR da.effective_from::TIMESTAMPTZ <= NOW())
                AND (da.effective_to IS NULL OR da.effective_to = ''
                     OR da.effective_to::TIMESTAMPTZ > NOW())
          )
        ORDER BY m.user_id
        "#,
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(department_ids)
    .bind(candidate_user_ids)
    .fetch_all(pg)
    .await
    .map_err(|error| {
        IamDirectoryError::new(format!(
            "failed to filter organization members by management scope: {error}"
        ))
    })
}

/// Projects IAM-owned member display facts for only the requested visible users.
///
/// Restricted callers receive only departments intersecting their effective
/// department set. The projection is deliberately not a general organization
/// roster: it requires explicit user IDs and a resolved grant scope.
pub(crate) async fn project_organization_members_in_management_scope(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    scope: &ManagementScope,
    user_ids: &[String],
) -> Result<Vec<IamScopedOrganizationMember>, IamDirectoryError> {
    if user_ids.is_empty() || matches!(scope, ManagementScope::SelfOnly) {
        return Ok(Vec::new());
    }
    let (all_organization, department_ids): (bool, &[String]) = match scope {
        ManagementScope::AllOrganization => (true, &[]),
        ManagementScope::SelfOnly => return Ok(Vec::new()),
        ManagementScope::Departments { department_ids } => (false, department_ids),
    };
    let rows = sqlx::query(
        r#"
        SELECT DISTINCT ON (m.user_id)
            m.user_id,
            m.id AS membership_id,
            COALESCE(
                NULLIF(m.display_name, ''),
                NULLIF(u.display_name, ''),
                u.username
            ) AS display_name,
            u.username,
            u.email,
            u.phone,
            (
                SELECT ui.subject
                FROM iam_user_identity ui
                WHERE ui.tenant_id = m.tenant_id
                  AND ui.user_id = m.user_id
                  AND ui.provider IN ('oneid', 'one_id')
                ORDER BY ui.created_at, ui.id
                LIMIT 1
            ) AS one_id
        FROM iam_organization_membership m
        JOIN iam_user u
          ON u.tenant_id = m.tenant_id
         AND u.id = m.user_id
         AND u.status = 'active'
         AND COALESCE(u.is_deleted, 0) = 0
        WHERE m.tenant_id = CAST($1 AS TEXT)
          AND m.organization_id = CAST($2 AS TEXT)
          AND m.user_id = ANY(CAST($5 AS TEXT[]))
          AND m.status = 'active'
          AND (
              $3::BOOLEAN
              OR EXISTS (
                  SELECT 1
                  FROM iam_department_assignment da
                  JOIN iam_department d
                    ON d.tenant_id = da.tenant_id
                   AND d.organization_id = da.organization_id
                   AND d.id = da.department_id
                   AND d.status = 'active'
                  WHERE da.tenant_id = m.tenant_id
                    AND da.organization_id = m.organization_id
                    AND da.organization_membership_id = m.id
                    AND da.user_id = m.user_id
                    AND da.status = 'active'
                    AND da.department_id = ANY(CAST($4 AS TEXT[]))
                    AND (da.effective_from IS NULL OR da.effective_from = ''
                         OR da.effective_from::TIMESTAMPTZ <= NOW())
                    AND (da.effective_to IS NULL OR da.effective_to = ''
                         OR da.effective_to::TIMESTAMPTZ > NOW())
              )
          )
        ORDER BY m.user_id, m.is_primary DESC, m.id ASC
        "#,
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(all_organization)
    .bind(department_ids)
    .bind(user_ids)
    .fetch_all(pg)
    .await
    .map_err(|error| {
        IamDirectoryError::new(format!(
            "failed to project scoped IAM organization members: {error}"
        ))
    })?;

    let department_rows = sqlx::query(
        r#"
        SELECT DISTINCT da.user_id, d.id AS department_id, d.name AS department_name
        FROM iam_department_assignment da
        JOIN iam_department d
          ON d.tenant_id = da.tenant_id
         AND d.organization_id = da.organization_id
         AND d.id = da.department_id
         AND d.status = 'active'
        JOIN iam_organization_membership m
          ON m.tenant_id = da.tenant_id
         AND m.organization_id = da.organization_id
         AND m.id = da.organization_membership_id
         AND m.user_id = da.user_id
         AND m.status = 'active'
        JOIN iam_user u
          ON u.tenant_id = m.tenant_id
         AND u.id = m.user_id
         AND u.status = 'active'
         AND COALESCE(u.is_deleted, 0) = 0
        WHERE da.tenant_id = CAST($1 AS TEXT)
          AND da.organization_id = CAST($2 AS TEXT)
          AND da.user_id = ANY(CAST($5 AS TEXT[]))
          AND da.status = 'active'
          AND (
              $3::BOOLEAN
              OR da.department_id = ANY(CAST($4 AS TEXT[]))
          )
          AND (da.effective_from IS NULL OR da.effective_from = ''
               OR da.effective_from::TIMESTAMPTZ <= NOW())
          AND (da.effective_to IS NULL OR da.effective_to = ''
               OR da.effective_to::TIMESTAMPTZ > NOW())
        ORDER BY da.user_id, d.id
        "#,
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(all_organization)
    .bind(department_ids)
    .bind(user_ids)
    .fetch_all(pg)
    .await
    .map_err(|error| {
        IamDirectoryError::new(format!(
            "failed to project scoped IAM member departments: {error}"
        ))
    })?;

    let mut departments_by_user: std::collections::HashMap<
        String,
        Vec<IamScopedOrganizationDepartment>,
    > = std::collections::HashMap::new();
    for row in department_rows {
        let user_id: String = row.get("user_id");
        departments_by_user
            .entry(user_id)
            .or_default()
            .push(IamScopedOrganizationDepartment {
                department_id: row.get("department_id"),
                name: row.get("department_name"),
            });
    }

    Ok(rows
        .into_iter()
        .map(|row| {
            let user_id: String = row.get("user_id");
            IamScopedOrganizationMember {
                departments: departments_by_user.remove(&user_id).unwrap_or_default(),
                user_id,
                membership_id: row.get("membership_id"),
                display_name: row.get("display_name"),
                username: row.get("username"),
                email: row.get("email"),
                phone: row.get("phone"),
                one_id: row.get("one_id"),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::capability_permission;
    use crate::organization_directory::organization_capability::{
        TEAM_SEAT_EXPORT, TEAM_SEAT_MANAGE, TEAM_SEAT_READ,
    };

    #[test]
    fn commercial_team_seat_capabilities_map_to_dedicated_permissions() {
        assert_eq!(
            capability_permission(TEAM_SEAT_READ),
            Some("commerce.memberships.seats.read")
        );
        assert_eq!(
            capability_permission(TEAM_SEAT_MANAGE),
            Some("commerce.memberships.seats.manage")
        );
        assert_eq!(
            capability_permission(TEAM_SEAT_EXPORT),
            Some("commerce.memberships.seats.export")
        );
        assert_eq!(capability_permission("membership.team.seat.unknown"), None);
    }
}
