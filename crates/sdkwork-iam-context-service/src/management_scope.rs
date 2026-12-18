//! Pure IAM role-binding permission and management-scope decisions.
//!
//! The SQL adapters gather the rows; this module owns the authorization
//! semantics. Keeping it pure makes the same allow/deny and scope rules usable
//! by session scope resolution, the IAM directory port, and regression tests
//! without manufacturing a second permission matcher.
//!
//! A management decision is only valid for the tenant, organization, actor and
//! permission passed in. Callers must resolve it again on the next request and
//! must not treat a grant returned for one capability as authority for another.
//! The boolean flags on the evidence types are facts supplied by the IAM SQL
//! adapter; they are not client inputs.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};

use crate::permission_matches;

/// SQL predicate for resolving a role definition against an organization-scoped
/// role binding (`r` is `iam_role`, `b` is `iam_role_binding`).
///
/// A role owned by the binding's own organization is always in scope. An
/// organization-global definition (`organization_id = '0'`) is admitted only
/// when it is a platform-defined system role: the standard discriminator is set
/// and its class is `platform_standard` or `domain_standard`. Tenant-created
/// custom definitions (`tenant_custom`) at the sentinel organization are never
/// inherited by an organization-scoped binding.
pub const ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL: &str = "(\
    r.organization_id = b.organization_id \
    OR (r.organization_id = '0' AND r.standard = 1 \
        AND r.role_class IN ('platform_standard', 'domain_standard')))";

/// One effective role permission row before wildcard and deny evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingPermissionRow {
    pub role_code: String,
    pub effect: String,
    pub permission_code: String,
}

/// One active IAM role-exclusion rule (SoD).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleExclusionRule {
    pub role_code: String,
    pub excludes_role_code: String,
}

/// The allow/deny patterns carried by effective role bindings.
///
/// `allowed_permission_codes` is retained for callers that store a concrete
/// permission list. `allows` is the authoritative boolean decision because a
/// flat list cannot represent a specific deny inside a wildcard allow.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EffectivePermissionSet {
    allowed: BTreeSet<String>,
    denied: BTreeSet<String>,
}

impl EffectivePermissionSet {
    /// Whether `required` is allowed after matching both sides and applying
    /// deny precedence. A matching deny always wins.
    pub fn allows(&self, required: &str) -> bool {
        self.allowed
            .iter()
            .any(|granted| permission_matches(granted, required))
            && !self
                .denied
                .iter()
                .any(|denied| permission_matches(denied, required))
    }

    /// Compatibility projection used by existing concrete permission-list
    /// callers. A flat list cannot express a deny that only removes one action
    /// from a wildcard grant, so wildcard entries are withheld whenever any
    /// effective deny exists. Concrete non-denied permissions remain usable.
    /// New authorization decisions must use [`allows`] instead.
    ///
    /// [`allows`]: EffectivePermissionSet::allows
    pub fn allowed_permission_codes(&self) -> Vec<String> {
        self.allowed
            .iter()
            .filter(|code| {
                if code.contains('*') && !self.denied.is_empty() {
                    return false;
                }
                !self
                    .denied
                    .iter()
                    .any(|deny| permission_matches(deny, code))
            })
            .cloned()
            .collect()
    }
}

/// Resolves effective allow/deny patterns for one set of applicable bindings.
///
/// Role exclusions remove the excluded role's rows, including its deny rows.
/// Deny then takes precedence over every remaining allow when the requested
/// permission is evaluated with [`EffectivePermissionSet::allows`].
pub fn resolve_effective_permission_set(
    rows: &[BindingPermissionRow],
    exclusions: &[RoleExclusionRule],
) -> EffectivePermissionSet {
    let active_roles: BTreeSet<&str> = rows.iter().map(|row| row.role_code.as_str()).collect();
    let suppressed = roles_suppressed_by_exclusions(&active_roles, exclusions);
    let mut set = EffectivePermissionSet::default();
    for row in rows {
        if suppressed.contains(row.role_code.as_str()) {
            continue;
        }
        match row.effect.as_str() {
            "allow" => {
                set.allowed.insert(row.permission_code.clone());
            }
            "deny" => {
                set.denied.insert(row.permission_code.clone());
            }
            _ => {}
        }
    }
    set
}

/// Compatibility concrete permission-list resolver.
///
/// New authorization code should call [`EffectivePermissionSet::allows`]
/// instead so a denied action cannot survive through a wildcard allow.
pub fn resolve_effective_permission_codes(
    rows: &[BindingPermissionRow],
    exclusions: &[RoleExclusionRule],
) -> Vec<String> {
    resolve_effective_permission_set(rows, exclusions).allowed_permission_codes()
}

fn roles_suppressed_by_exclusions<'a>(
    active_roles: &BTreeSet<&'a str>,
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

/// Computes the roles suppressed by active separation-of-duties rules.
pub fn resolve_suppressed_role_codes(
    active_role_codes: &BTreeSet<String>,
    exclusions: &[RoleExclusionRule],
) -> BTreeSet<String> {
    let active: BTreeSet<&str> = active_role_codes.iter().map(String::as_str).collect();
    roles_suppressed_by_exclusions(&active, exclusions)
}

/// Binding scope vocabulary from `iam_role_binding.scope_kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagementBindingScopeKind {
    Tenant,
    Organization,
    Department,
}

impl ManagementBindingScopeKind {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "tenant" => Some(Self::Tenant),
            "organization" => Some(Self::Organization),
            "department" => Some(Self::Department),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tenant => "tenant",
            Self::Organization => "organization",
            Self::Department => "department",
        }
    }
}

/// Data-range vocabulary from `iam_role_binding.data_scope_kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagementDataScopeKind {
    /// Database value `scope` or the legacy empty value: inherit the binding's
    /// own tenant/organization/department scope.
    Inherit,
    SelfOnly,
    Department,
    DepartmentAndChildren,
    Organization,
    Tenant,
}

impl ManagementDataScopeKind {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "scope" | "" => Some(Self::Inherit),
            "self" => Some(Self::SelfOnly),
            "department" => Some(Self::Department),
            "department_and_children" => Some(Self::DepartmentAndChildren),
            "organization" => Some(Self::Organization),
            "tenant" => Some(Self::Tenant),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inherit => "scope",
            Self::SelfOnly => "self",
            Self::Department => "department",
            Self::DepartmentAndChildren => "department_and_children",
            Self::Organization => "organization",
            Self::Tenant => "tenant",
        }
    }
}

/// Binding effect vocabulary from `iam_role_binding.effect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagementBindingEffect {
    Allow,
    Deny,
}

impl ManagementBindingEffect {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "allow" => Some(Self::Allow),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

/// The live IAM identity facts needed for a target-organization decision.
///
/// `identity_active` means the IAM user/principal is active and not deleted.
/// `tenant_membership_active` means its tenant member row is active. A tenant
/// binding does not require organization membership; organization and
/// department bindings do. `active_department_ids` are the actor's active
/// departments in the target organization only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManagementCallerEvidence {
    pub tenant_membership_active: bool,
    pub identity_active: bool,
    pub organization_member_active: bool,
    pub active_department_ids: Vec<String>,
}

/// One applicable role-permission-binding evidence row for the target
/// organization. The directory adapter supplies the live fact flags after its
/// principal, role, membership and effect-window queries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementGrantEvidence {
    pub role_code: String,
    pub role_active: bool,
    /// `iam_role.organization_id`; system roles use `"0"`.
    pub role_organization_id: String,
    pub permission_code: String,
    /// True when the permission is still grantable (not retired).
    pub permission_active: bool,
    pub binding_active: bool,
    /// True only when the binding principal is the actor through a live direct
    /// user, organization-membership or group membership.
    pub principal_matches: bool,
    pub effect: ManagementBindingEffect,
    pub scope_kind: ManagementBindingScopeKind,
    /// `iam_role_binding.organization_id`.
    pub binding_organization_id: String,
    /// `iam_role_binding.scope_id`.
    pub scope_id: String,
    pub data_scope_kind: ManagementDataScopeKind,
    /// Raw `effective_from` text. `None` or blank is unbounded; a malformed
    /// non-blank value makes the binding ineligible.
    pub effective_from: Option<String>,
    /// Raw `effective_to` text. The bound is exclusive, matching IAM SQL.
    pub effective_to: Option<String>,
}

/// One active IAM role exclusion. Inactive rules must not be supplied as
/// `active`; the adapter may omit them or retain them with this flag false.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementRoleExclusion {
    pub role_code: String,
    pub excludes_role_code: String,
    pub active: bool,
}

/// Active department tree for the target organization.
///
/// Only active departments belong in the map. Parent links are used to expand
/// a bound department or the caller's own department into its current active
/// descendants. The expansion happens per decision and is never cached.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManagementDepartmentHierarchy {
    parent_by_department_id: BTreeMap<String, Option<String>>,
}

impl ManagementDepartmentHierarchy {
    pub fn from_active_departments(
        departments: impl IntoIterator<Item = (String, Option<String>)>,
    ) -> Self {
        Self {
            parent_by_department_id: departments.into_iter().collect(),
        }
    }

    pub fn contains(&self, department_id: &str) -> bool {
        self.parent_by_department_id.contains_key(department_id)
    }

    /// The union of the active roots and, when requested, every active
    /// descendant reachable through the current parent links. Unknown or
    /// inactive roots contribute nothing. The result is sorted and deduplicated.
    pub fn expand(&self, roots: &[String], include_descendants: bool) -> Vec<String> {
        let mut included: BTreeSet<String> = roots
            .iter()
            .filter(|root| self.contains(root))
            .cloned()
            .collect();
        if include_descendants {
            loop {
                let newly_reached: Vec<String> = self
                    .parent_by_department_id
                    .iter()
                    .filter_map(|(department_id, parent_id)| {
                        let parent_id = parent_id.as_deref()?;
                        (!included.contains(department_id) && included.contains(parent_id))
                            .then(|| department_id.clone())
                    })
                    .collect();
                if newly_reached.is_empty() {
                    break;
                }
                included.extend(newly_reached);
            }
        }
        included.into_iter().collect()
    }
}

/// The resolved data range for the caller and one required permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagementScope {
    /// All members in the target organization. This is set only from an
    /// explicit tenant/organization grant, never inferred from department
    /// grants that happen to cover the current tree.
    AllOrganization,
    /// Effective current active department IDs, already unioned and expanded.
    Departments { department_ids: Vec<String> },
    /// The grant permits only the caller's own data. A team-management API
    /// must not widen this into a roster-management view.
    SelfOnly,
}

/// Pure authorization outcome for one required management permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagementScopeDecision {
    Denied,
    Allowed(ManagementScope),
}

/// All inputs for one target-organization management-scope decision.
#[derive(Debug, Clone, Copy)]
pub struct ManagementDecisionInput<'a> {
    pub target_organization_id: &'a str,
    pub target_organization_active: bool,
    pub required_permission: &'a str,
    pub now: DateTime<Utc>,
    pub caller: &'a ManagementCallerEvidence,
    pub grants: &'a [ManagementGrantEvidence],
    pub role_exclusions: &'a [ManagementRoleExclusion],
    pub departments: &'a ManagementDepartmentHierarchy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ScopeContribution {
    AllOrganization,
    Departments(Vec<String>),
    SelfOnly,
    NoObject,
}

/// Resolves the effective permission and management scope for one request.
///
/// The caller must ask again for each capability and each request. A tenant
/// binding applies to the target organization without requiring organization
/// membership; an organization or department binding requires a live
/// organization membership, and a department binding also requires the actor
/// to hold that bound department. A deny anywhere in the applicable bindings
/// vetoes the capability for the target organization as a whole.
pub fn decide_organization_management_scope(
    input: &ManagementDecisionInput<'_>,
) -> ManagementScopeDecision {
    let target_organization_id = input.target_organization_id.trim();
    if target_organization_id.is_empty()
        || target_organization_id == "0"
        || !input.target_organization_active
        || !input.caller.tenant_membership_active
        || !input.caller.identity_active
    {
        return ManagementScopeDecision::Denied;
    }

    let applicable: Vec<&ManagementGrantEvidence> = input
        .grants
        .iter()
        .filter(|grant| grant_is_applicable(input, grant, target_organization_id))
        .collect();
    if applicable.is_empty() {
        return ManagementScopeDecision::Denied;
    }

    let permission_rows: Vec<BindingPermissionRow> = applicable
        .iter()
        .map(|grant| BindingPermissionRow {
            role_code: grant.role_code.clone(),
            effect: match grant.effect {
                ManagementBindingEffect::Allow => "allow".to_owned(),
                ManagementBindingEffect::Deny => "deny".to_owned(),
            },
            permission_code: grant.permission_code.clone(),
        })
        .collect();
    let exclusion_rules: Vec<RoleExclusionRule> = input
        .role_exclusions
        .iter()
        .filter(|rule| rule.active)
        .map(|rule| RoleExclusionRule {
            role_code: rule.role_code.clone(),
            excludes_role_code: rule.excludes_role_code.clone(),
        })
        .collect();
    let permissions = resolve_effective_permission_set(&permission_rows, &exclusion_rules);
    if !permissions.allows(input.required_permission) {
        return ManagementScopeDecision::Denied;
    }

    let active_roles: BTreeSet<String> = applicable
        .iter()
        .map(|grant| grant.role_code.clone())
        .collect();
    let suppressed = resolve_suppressed_role_codes(&active_roles, &exclusion_rules);
    let mut all_organization = false;
    let mut department_ids = BTreeSet::new();
    let mut self_only = false;

    for grant in applicable {
        if grant.effect != ManagementBindingEffect::Allow
            || suppressed.contains(grant.role_code.as_str())
            || !permission_matches(&grant.permission_code, input.required_permission)
        {
            continue;
        }
        match grant_scope_contribution(grant, input.caller, input.departments) {
            ScopeContribution::AllOrganization => all_organization = true,
            ScopeContribution::Departments(ids) => department_ids.extend(ids),
            ScopeContribution::SelfOnly => self_only = true,
            ScopeContribution::NoObject => {}
        }
    }

    if all_organization {
        return ManagementScopeDecision::Allowed(ManagementScope::AllOrganization);
    }
    if !department_ids.is_empty() {
        return ManagementScopeDecision::Allowed(ManagementScope::Departments {
            department_ids: department_ids.into_iter().collect(),
        });
    }
    if self_only {
        return ManagementScopeDecision::Allowed(ManagementScope::SelfOnly);
    }
    ManagementScopeDecision::Denied
}

fn grant_is_applicable(
    input: &ManagementDecisionInput<'_>,
    grant: &ManagementGrantEvidence,
    target_organization_id: &str,
) -> bool {
    if !grant.role_active
        || !grant.permission_active
        || !grant.binding_active
        || !grant.principal_matches
        || !management_binding_effective_at(grant, input.now)
    {
        return false;
    }
    let role_organization_id = grant.role_organization_id.trim();
    let binding_organization_id = grant.binding_organization_id.trim();
    if role_organization_id != "0" && role_organization_id != binding_organization_id {
        return false;
    }
    if !valid_scope_combination(grant.scope_kind, grant.data_scope_kind) {
        return false;
    }
    let scope_id = grant.scope_id.trim();
    match grant.scope_kind {
        ManagementBindingScopeKind::Tenant => true,
        ManagementBindingScopeKind::Organization => {
            input.caller.organization_member_active
                && binding_organization_id == target_organization_id
                && scope_id == target_organization_id
        }
        ManagementBindingScopeKind::Department => {
            input.caller.organization_member_active
                && binding_organization_id == target_organization_id
                && input.departments.contains(scope_id)
                && input
                    .caller
                    .active_department_ids
                    .iter()
                    .any(|department_id| department_id == scope_id)
        }
    }
}

fn valid_scope_combination(
    scope_kind: ManagementBindingScopeKind,
    data_scope_kind: ManagementDataScopeKind,
) -> bool {
    match scope_kind {
        ManagementBindingScopeKind::Tenant => true,
        ManagementBindingScopeKind::Organization => {
            data_scope_kind != ManagementDataScopeKind::Tenant
        }
        ManagementBindingScopeKind::Department => matches!(
            data_scope_kind,
            ManagementDataScopeKind::Inherit
                | ManagementDataScopeKind::SelfOnly
                | ManagementDataScopeKind::Department
                | ManagementDataScopeKind::DepartmentAndChildren
        ),
    }
}

fn grant_scope_contribution(
    grant: &ManagementGrantEvidence,
    caller: &ManagementCallerEvidence,
    departments: &ManagementDepartmentHierarchy,
) -> ScopeContribution {
    if grant.data_scope_kind == ManagementDataScopeKind::SelfOnly {
        return ScopeContribution::SelfOnly;
    }

    let include_descendants = |ids: Vec<String>| {
        if ids.is_empty() {
            ScopeContribution::NoObject
        } else {
            ScopeContribution::Departments(ids)
        }
    };

    match grant.scope_kind {
        ManagementBindingScopeKind::Department => match grant.data_scope_kind {
            ManagementDataScopeKind::Inherit | ManagementDataScopeKind::Department => {
                include_descendants(
                    departments.expand(std::slice::from_ref(&grant.scope_id), false),
                )
            }
            ManagementDataScopeKind::DepartmentAndChildren => {
                include_descendants(departments.expand(std::slice::from_ref(&grant.scope_id), true))
            }
            ManagementDataScopeKind::SelfOnly => ScopeContribution::SelfOnly,
            ManagementDataScopeKind::Organization | ManagementDataScopeKind::Tenant => {
                ScopeContribution::NoObject
            }
        },
        ManagementBindingScopeKind::Organization | ManagementBindingScopeKind::Tenant => {
            match grant.data_scope_kind {
                ManagementDataScopeKind::Inherit | ManagementDataScopeKind::Organization => {
                    ScopeContribution::AllOrganization
                }
                ManagementDataScopeKind::Tenant => {
                    if grant.scope_kind == ManagementBindingScopeKind::Tenant {
                        ScopeContribution::AllOrganization
                    } else {
                        ScopeContribution::NoObject
                    }
                }
                ManagementDataScopeKind::Department => {
                    include_descendants(departments.expand(&caller.active_department_ids, false))
                }
                ManagementDataScopeKind::DepartmentAndChildren => {
                    include_descendants(departments.expand(&caller.active_department_ids, true))
                }
                ManagementDataScopeKind::SelfOnly => ScopeContribution::SelfOnly,
            }
        }
    }
}

fn management_binding_effective_at(grant: &ManagementGrantEvidence, now: DateTime<Utc>) -> bool {
    let from = match effective_bound(grant.effective_from.as_deref()) {
        Ok(value) => value,
        Err(()) => return false,
    };
    let to = match effective_bound(grant.effective_to.as_deref()) {
        Ok(value) => value,
        Err(()) => return false,
    };
    from.is_none_or(|start| now >= start) && to.is_none_or(|end| now < end)
}

fn effective_bound(value: Option<&str>) -> Result<Option<DateTime<Utc>>, ()> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if let Ok(value) = DateTime::parse_from_rfc3339(value) {
        return Ok(Some(value.with_timezone(&Utc)));
    }
    if let Ok(value) = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S") {
        return Ok(Some(value.and_utc()));
    }
    if let Ok(value) = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S") {
        return Ok(Some(value.and_utc()));
    }
    if let Ok(value) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Ok(value.and_hms_opt(0, 0, 0).map(|value| value.and_utc()));
    }
    Err(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORG: &str = "org-workbuddy";
    const TEAM_SEAT_MANAGE: &str = "commerce.memberships.seats.manage";
    const TEAM_SEAT_EXPORT: &str = "commerce.memberships.seats.export";

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-18T04:00:00Z")
            .expect("fixed test time")
            .with_timezone(&Utc)
    }

    fn base_caller() -> ManagementCallerEvidence {
        ManagementCallerEvidence {
            tenant_membership_active: true,
            identity_active: true,
            organization_member_active: true,
            active_department_ids: vec!["dept-sales".to_owned()],
        }
    }

    fn grant() -> ManagementGrantEvidence {
        ManagementGrantEvidence {
            role_code: "custom_seat_admin".to_owned(),
            role_active: true,
            role_organization_id: "0".to_owned(),
            permission_code: TEAM_SEAT_MANAGE.to_owned(),
            permission_active: true,
            binding_active: true,
            principal_matches: true,
            effect: ManagementBindingEffect::Allow,
            scope_kind: ManagementBindingScopeKind::Organization,
            binding_organization_id: ORG.to_owned(),
            scope_id: ORG.to_owned(),
            data_scope_kind: ManagementDataScopeKind::Inherit,
            effective_from: None,
            effective_to: None,
        }
    }

    fn hierarchy() -> ManagementDepartmentHierarchy {
        ManagementDepartmentHierarchy::from_active_departments([
            ("dept-root".to_owned(), None),
            ("dept-sales".to_owned(), Some("dept-root".to_owned())),
            ("dept-east".to_owned(), Some("dept-sales".to_owned())),
            ("dept-west".to_owned(), Some("dept-sales".to_owned())),
            ("dept-support".to_owned(), Some("dept-root".to_owned())),
        ])
    }

    fn decide(
        grants: &[ManagementGrantEvidence],
        exclusions: &[ManagementRoleExclusion],
        caller: &ManagementCallerEvidence,
    ) -> ManagementScopeDecision {
        let departments = hierarchy();
        decide_organization_management_scope(&ManagementDecisionInput {
            target_organization_id: ORG,
            target_organization_active: true,
            required_permission: TEAM_SEAT_MANAGE,
            now: now(),
            caller,
            grants,
            role_exclusions: exclusions,
            departments: &departments,
        })
    }

    #[test]
    fn organization_binding_grants_full_organization_access() {
        assert_eq!(
            decide(&[grant()], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::AllOrganization)
        );
    }

    #[test]
    fn tenant_binding_applies_without_organization_membership() {
        let mut grant = grant();
        grant.scope_kind = ManagementBindingScopeKind::Tenant;
        grant.binding_organization_id = "0".to_owned();
        grant.scope_id = "tenant-100".to_owned();
        let mut caller = base_caller();
        caller.organization_member_active = false;
        caller.active_department_ids.clear();
        assert_eq!(
            decide(&[grant], &[], &caller),
            ManagementScopeDecision::Allowed(ManagementScope::AllOrganization)
        );
    }

    #[test]
    fn organization_binding_requires_live_membership_and_target_scope() {
        let mut caller = base_caller();
        caller.organization_member_active = false;
        assert_eq!(
            decide(&[grant()], &[], &caller),
            ManagementScopeDecision::Denied
        );

        let mut wrong_target = grant();
        wrong_target.scope_id = "org-other".to_owned();
        assert_eq!(
            decide(&[wrong_target], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );

        let mut wrong_role_org = grant();
        wrong_role_org.role_organization_id = "org-other".to_owned();
        assert_eq!(
            decide(&[wrong_role_org], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );
    }

    #[test]
    fn inactive_identity_role_binding_permission_or_principal_denies() {
        let mut grants = [grant()];
        let mut caller = base_caller();
        caller.tenant_membership_active = false;
        assert_eq!(
            decide(&grants, &[], &caller),
            ManagementScopeDecision::Denied
        );
        caller = super::tests::base_caller();
        caller.identity_active = false;
        assert_eq!(
            decide(&grants, &[], &caller),
            ManagementScopeDecision::Denied
        );

        let mutations: [fn(&mut ManagementGrantEvidence); 4] = [
            |grant| grant.role_active = false,
            |grant| grant.permission_active = false,
            |grant| grant.binding_active = false,
            |grant| grant.principal_matches = false,
        ];
        for mutate in mutations {
            let mut grant = grant();
            mutate(&mut grant);
            grants[0] = grant;
            assert_eq!(
                decide(&grants, &[], &super::tests::base_caller()),
                ManagementScopeDecision::Denied
            );
        }
    }

    #[test]
    fn effective_window_is_inclusive_at_start_and_exclusive_at_end() {
        let mut grant = grant();
        grant.effective_from = Some("2026-12-18T04:00:00Z".to_owned());
        grant.effective_to = Some("2026-12-18T05:00:00Z".to_owned());
        assert_eq!(
            decide(&[grant.clone()], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::AllOrganization)
        );
        grant.effective_from = Some("2026-12-18T04:00:01Z".to_owned());
        assert_eq!(
            decide(&[grant.clone()], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );
        grant.effective_from = Some("2026-12-18".to_owned());
        grant.effective_to = Some("2026-12-18T04:00:00Z".to_owned());
        assert_eq!(
            decide(&[grant], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );

        let mut invalid = super::tests::grant();
        invalid.effective_from = Some("not-a-timestamp".to_owned());
        assert_eq!(
            decide(&[invalid], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );
    }

    #[test]
    fn department_binding_is_exact_and_requires_the_bound_department() {
        let mut grant = grant();
        grant.scope_kind = ManagementBindingScopeKind::Department;
        grant.scope_id = "dept-sales".to_owned();
        grant.data_scope_kind = ManagementDataScopeKind::Department;
        assert_eq!(
            decide(&[grant.clone()], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::Departments {
                department_ids: vec!["dept-sales".to_owned()]
            })
        );

        let mut not_assigned = base_caller();
        not_assigned.active_department_ids = vec!["dept-east".to_owned()];
        assert_eq!(
            decide(&[grant], &[], &not_assigned),
            ManagementScopeDecision::Denied
        );
    }

    #[test]
    fn department_and_children_expands_the_current_active_tree() {
        let mut grant = grant();
        grant.scope_kind = ManagementBindingScopeKind::Department;
        grant.scope_id = "dept-sales".to_owned();
        grant.data_scope_kind = ManagementDataScopeKind::DepartmentAndChildren;
        assert_eq!(
            decide(&[grant], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::Departments {
                department_ids: vec![
                    "dept-east".to_owned(),
                    "dept-sales".to_owned(),
                    "dept-west".to_owned()
                ]
            })
        );
    }

    #[test]
    fn department_binding_with_an_inactive_or_missing_tree_node_denies() {
        let mut grant = grant();
        grant.scope_kind = ManagementBindingScopeKind::Department;
        grant.scope_id = "dept-inactive".to_owned();
        let mut caller = base_caller();
        caller.active_department_ids = vec!["dept-inactive".to_owned()];
        assert_eq!(
            decide(&[grant], &[], &caller),
            ManagementScopeDecision::Denied
        );
    }

    #[test]
    fn organization_data_scope_department_uses_the_callers_own_departments() {
        let mut grant = grant();
        grant.data_scope_kind = ManagementDataScopeKind::Department;
        assert_eq!(
            decide(&[grant.clone()], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::Departments {
                department_ids: vec!["dept-sales".to_owned()]
            })
        );

        grant.data_scope_kind = ManagementDataScopeKind::DepartmentAndChildren;
        assert_eq!(
            decide(&[grant], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::Departments {
                department_ids: vec![
                    "dept-east".to_owned(),
                    "dept-sales".to_owned(),
                    "dept-west".to_owned()
                ]
            })
        );
    }

    #[test]
    fn department_union_never_becomes_full_organization_from_coverage() {
        let mut sales = grant();
        sales.scope_kind = ManagementBindingScopeKind::Department;
        sales.scope_id = "dept-sales".to_owned();
        sales.data_scope_kind = ManagementDataScopeKind::DepartmentAndChildren;

        let mut support = grant();
        support.role_code = "support_admin".to_owned();
        support.scope_kind = ManagementBindingScopeKind::Department;
        support.scope_id = "dept-support".to_owned();
        support.data_scope_kind = ManagementDataScopeKind::Department;

        let mut caller = base_caller();
        caller.active_department_ids = vec!["dept-sales".to_owned(), "dept-support".to_owned()];
        assert_eq!(
            decide(&[sales, support], &[], &caller),
            ManagementScopeDecision::Allowed(ManagementScope::Departments {
                department_ids: vec![
                    "dept-east".to_owned(),
                    "dept-sales".to_owned(),
                    "dept-support".to_owned(),
                    "dept-west".to_owned()
                ]
            })
        );
    }

    #[test]
    fn narrower_scopes_win_and_all_organization_is_union_widest() {
        let mut self_only = grant();
        self_only.data_scope_kind = ManagementDataScopeKind::SelfOnly;
        assert_eq!(
            decide(&[self_only.clone()], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::SelfOnly)
        );

        let mut department = grant();
        department.scope_kind = ManagementBindingScopeKind::Department;
        department.scope_id = "dept-sales".to_owned();
        department.data_scope_kind = ManagementDataScopeKind::Department;
        assert_eq!(
            decide(&[self_only.clone(), department], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::Departments {
                department_ids: vec!["dept-sales".to_owned()]
            })
        );

        assert_eq!(
            decide(&[self_only, grant()], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::AllOrganization)
        );
    }

    #[test]
    fn deny_wins_over_allow_and_wildcard_deny_matches_required_action() {
        let mut deny = grant();
        deny.role_code = "deny_role".to_owned();
        deny.effect = ManagementBindingEffect::Deny;
        assert_eq!(
            decide(&[grant(), deny], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );

        let mut wildcard_deny = self::grant();
        wildcard_deny.role_code = "wildcard_deny".to_owned();
        wildcard_deny.effect = ManagementBindingEffect::Deny;
        wildcard_deny.permission_code = "commerce.memberships.seats.*".to_owned();
        assert_eq!(
            decide(&[grant(), wildcard_deny], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );
    }

    #[test]
    fn literal_star_allow_does_not_override_a_specific_deny() {
        let mut wildcard = grant();
        wildcard.role_code = "super_admin".to_owned();
        wildcard.permission_code = "*".to_owned();

        let mut deny = grant();
        deny.role_code = "deny_manage".to_owned();
        deny.effect = ManagementBindingEffect::Deny;
        assert_eq!(
            decide(&[wildcard.clone(), deny], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );

        let mut deny_other = grant();
        deny_other.role_code = "deny_export".to_owned();
        deny_other.effect = ManagementBindingEffect::Deny;
        deny_other.permission_code = TEAM_SEAT_EXPORT.to_owned();
        assert_eq!(
            decide(&[wildcard, deny_other], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::AllOrganization)
        );
    }

    #[test]
    fn permission_star_matches_nested_permission() {
        let mut wildcard = grant();
        wildcard.permission_code = "commerce.memberships.*".to_owned();
        assert_eq!(
            decide(&[wildcard], &[], &base_caller()),
            ManagementScopeDecision::Allowed(ManagementScope::AllOrganization)
        );
    }

    #[test]
    fn generic_membership_and_iam_application_seat_permissions_do_not_grant_team_seats() {
        for unrelated in [
            "commerce.memberships.read",
            "commerce.memberships.manage",
            "commerce.memberships.write",
            "iam.enterprise_orders.read",
            "iam.enterprise_orders.manage",
            "iam.enterprise_seats.export",
        ] {
            let mut grant = grant();
            grant.permission_code = unrelated.to_owned();
            assert_eq!(
                decide(&[grant], &[], &base_caller()),
                ManagementScopeDecision::Denied,
                "{unrelated} must not authorize a commercial team-seat capability"
            );
        }
    }

    #[test]
    fn role_exclusion_removes_the_excluded_roles_allow_and_deny() {
        let allow_role = grant();
        let mut deny_role = grant();
        deny_role.role_code = "excluded_deny".to_owned();
        deny_role.effect = ManagementBindingEffect::Deny;
        let exclusions = [ManagementRoleExclusion {
            role_code: "custom_seat_admin".to_owned(),
            excludes_role_code: "excluded_deny".to_owned(),
            active: true,
        }];
        assert_eq!(
            decide(
                &[allow_role.clone(), deny_role.clone()],
                &exclusions,
                &base_caller()
            ),
            ManagementScopeDecision::Allowed(ManagementScope::AllOrganization)
        );

        let inactive = [ManagementRoleExclusion {
            active: false,
            ..exclusions[0].clone()
        }];
        assert_eq!(
            decide(&[allow_role.clone(), deny_role], &inactive, &base_caller()),
            ManagementScopeDecision::Denied
        );

        let excluded_allow = [ManagementRoleExclusion {
            role_code: "other_role".to_owned(),
            excludes_role_code: "custom_seat_admin".to_owned(),
            active: true,
        }];
        let mut other_role = grant();
        other_role.role_code = "other_role".to_owned();
        other_role.permission_code = "iam.audit_events.read".to_owned();
        assert_eq!(
            decide(&[allow_role, other_role], &excluded_allow, &base_caller()),
            ManagementScopeDecision::Denied
        );
    }

    #[test]
    fn invalid_data_scope_combinations_fail_closed() {
        let mut department_widened_to_organization = grant();
        department_widened_to_organization.scope_kind = ManagementBindingScopeKind::Department;
        department_widened_to_organization.scope_id = "dept-sales".to_owned();
        department_widened_to_organization.data_scope_kind = ManagementDataScopeKind::Organization;
        assert_eq!(
            decide(&[department_widened_to_organization], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );

        let mut organization_widened_to_tenant = grant();
        organization_widened_to_tenant.data_scope_kind = ManagementDataScopeKind::Tenant;
        assert_eq!(
            decide(&[organization_widened_to_tenant], &[], &base_caller()),
            ManagementScopeDecision::Denied
        );
    }

    #[test]
    fn compatibility_permission_list_keeps_concrete_allow_filtering() {
        let rows = [
            BindingPermissionRow {
                role_code: "admin".to_owned(),
                effect: "allow".to_owned(),
                permission_code: "iam.users.read".to_owned(),
            },
            BindingPermissionRow {
                role_code: "admin".to_owned(),
                effect: "deny".to_owned(),
                permission_code: "iam.*".to_owned(),
            },
        ];
        assert!(resolve_effective_permission_codes(&rows, &[]).is_empty());
        assert!(!resolve_effective_permission_set(&rows, &[]).allows("iam.users.read"));
    }

    #[test]
    fn compatibility_permission_list_withholds_wildcards_when_a_deny_exists() {
        let rows = [
            BindingPermissionRow {
                role_code: "super_admin".to_owned(),
                effect: "allow".to_owned(),
                permission_code: "*".to_owned(),
            },
            BindingPermissionRow {
                role_code: "super_admin".to_owned(),
                effect: "allow".to_owned(),
                permission_code: "iam.users.read".to_owned(),
            },
            BindingPermissionRow {
                role_code: "deny_export".to_owned(),
                effect: "deny".to_owned(),
                permission_code: TEAM_SEAT_EXPORT.to_owned(),
            },
        ];
        let effective = resolve_effective_permission_set(&rows, &[]);
        assert!(effective.allows("iam.users.read"));
        assert!(!effective.allows(TEAM_SEAT_EXPORT));
        let concrete = effective.allowed_permission_codes();
        assert!(!concrete.iter().any(|code| code == "*"));
        assert!(concrete.iter().any(|code| code == "iam.users.read"));
    }

    #[test]
    fn organization_role_fallback_is_limited_to_standard_system_definitions() {
        let predicate = ORGANIZATION_ROLE_DEFINITION_IN_SCOPE_SQL;
        assert!(predicate.contains("r.organization_id = b.organization_id"));
        assert!(predicate.contains("r.organization_id = '0' AND r.standard = 1"));
        assert!(predicate.contains("r.role_class IN ('platform_standard', 'domain_standard')"));
        assert!(!predicate.contains("tenant_custom"));
    }
}
