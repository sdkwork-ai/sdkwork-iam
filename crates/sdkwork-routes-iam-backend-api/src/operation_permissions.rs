//! Maps backend-api `operation_id` values to stable IAM permission codes.
//!
//! Convention (aligned with Google Cloud IAM / AWS action naming):
//! - `*.list`, `*.retrieve`, `*.tree.retrieve` → `{domain}.read`
//! - `*.create` → `{domain}.create`
//! - `*.update` → `{domain}.update`
//! - `*.delete`, `*.revoke` → `{domain}.delete` or `{domain}.revoke`
//! - OAuth admin namespace → `iam.oauth.read` / `iam.oauth.manage`

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IamResource {
    Tenants,
    TenantMembers,
    Organizations,
    Memberships,
    Departments,
    Assignments,
    Positions,
    Groups,
    GroupMembers,
    ServiceAccounts,
    RoleBindings,
    Users,
    Roles,
    RolePermissions,
    RoleMenuPolicies,
    Permissions,
    Policies,
    ApiKeys,
    SecurityEvents,
    AuditEvents,
    AccountBindingPolicy,
    ProviderAccounts,
    ProviderCredentials,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IamAction {
    Read,
    Create,
    Update,
    Delete,
    Revoke,
    Rotate,
    Deactivate,
    Enable,
    Provision,
    Register,
}

pub fn iam_backend_permission_for_operation(operation_id: &str) -> Option<&'static str> {
    if let Some(code) = explicit_bootstrap_permission(operation_id) {
        return Some(code);
    }
    if operation_id.starts_with("iam.oauth.") {
        // Tenant-owned account maintenance — the unified
        // `iam_oauth_resource_account` rows and the login integrations the shared
        // official-account / mini-program panels create — is available to every
        // signed-in tenant member: the tenant boundary and the service layer's
        // ownership checks decide which rows a caller can reach, so seeding an
        // OAuth permission catalog must not be a precondition for opening the
        // surface. The manifest gate therefore only requires a principal.
        if oauth_account_maintenance_operation(operation_id) {
            return None;
        }
        return Some(oauth_permission_for_operation(operation_id));
    }
    let (resource, action) = parse_core_operation(operation_id)?;
    Some(permission_code(resource, action))
}

/// Routes that maintain tenant-owned OAuth channel accounts.
///
/// The resource-account prefix covers the nested operations the shared panels
/// call as well (custom menus, follow QR codes, mini-program login checks,
/// verification and authorization-refresh runs). The integration members are
/// exactly the ones the one-click account setup needs — listing, creating, and
/// updating the login integration — while deleting a login integration stays a
/// privileged operation: it is login plumbing for the whole tenant, not account
/// maintenance.
fn oauth_account_maintenance_operation(operation_id: &str) -> bool {
    if operation_id.starts_with("iam.oauth.resourceAccounts.") {
        return true;
    }
    matches!(
        operation_id,
        "iam.oauth.integrations.list"
            | "iam.oauth.integrations.retrieve"
            | "iam.oauth.integrations.create"
            | "iam.oauth.integrations.update"
    )
}

fn explicit_bootstrap_permission(operation_id: &str) -> Option<&'static str> {
    match operation_id {
        "organizations.superAdmin.update" => {
            Some("iam.organization_enterprise_console.manage")
        }
        // Organization resource initialization writes the organization's
        // role resources, so it rides the organization update boundary.
        "organizations.initializeResources" => Some("iam.organizations.update"),
        // Industry initialization templates are platform catalog content. The
        // maintenance operations ride the directory/role boundaries they feed,
        // so no new permission code is introduced; the handlers additionally
        // require platform catalog access for every template mutation.
        "departmentTemplates.list" | "departmentTemplates.retrieve" => {
            Some("iam.departments.read")
        }
        "departmentTemplates.create" | "departmentTemplates.apply" => {
            Some("iam.departments.create")
        }
        "departmentTemplates.update" => Some("iam.departments.update"),
        "departmentTemplates.delete" => Some("iam.departments.delete"),
        "roleTemplates.list" | "roleTemplates.retrieve" => Some("iam.roles.read"),
        "roleTemplates.create" | "roleTemplates.apply" => Some("iam.roles.create"),
        "roleTemplates.update" => Some("iam.roles.update"),
        "roleTemplates.delete" => Some("iam.roles.delete"),
        // Enterprise certification review rides the organization read/update
        // boundary (deciding certification gates what an organization may buy).
        "enterpriseCertifications.list" | "enterpriseCertifications.retrieve" => {
            Some("iam.organizations.read")
        }
        "enterpriseCertifications.approval.create" | "enterpriseCertifications.rejection.create" => {
            Some("iam.organizations.update")
        }
        "installations.create" | "installations.management.create" => {
            Some("iam.installations.provision")
        }
        "installations.list"
        | "installations.retrieve"
        | "installations.summary.retrieve"
        | "installations.readiness.retrieve"
        | "installations.update"
        | "installations.management.update"
        | "installations.management.disable" => Some("iam.installations.update"),
        "installations.enable" | "installations.management.enable" => {
            Some("iam.installations.enable")
        }
        // Reconciliation writes exactly what an installation update may write
        // (a missing deploy anchor, an explicit runtime config, the enabled
        // lifecycle), but it is seeded as its own code so a deploy pipeline can
        // repair one installation without holding the general update boundary.
        "installations.reconcile" => Some("iam.installations.reconcile"),
        // Environments and their OAuth credentials are attributes of the
        // installation itself, so they ride on the permission that already owns
        // installation mutation. No new code is seeded and no existing boundary is
        // widened: an actor that may update an installation may manage the
        // environment domain and credential lifecycle of that installation.
        "installations.environments.list"
        | "installations.environments.update"
        | "installations.environments.delete"
        | "installations.credentials.list"
        | "installations.credentials.create"
        | "installations.credentials.rotate"
        | "installations.credentials.revoke"
        // The client policy (redirect URIs, scopes, trusted origins, publication
        // state) is an attribute of the installation credential, so it rides on
        // the same mutation boundary; no new code is seeded and no existing
        // boundary is widened.
        | "installations.credentials.policy.update" => Some("iam.installations.update"),
        "accessCredentials.create" => Some("iam.access_credentials.create"),
        "serviceAccounts.credentials.create" => Some("iam.service_account_credentials.create"),
        "serviceAccountCredentials.revoke" => Some("iam.service_account_credentials.revoke"),
        // Resolution must NOT ride on `iam.provider_accounts.read`: that code is
        // also matched by read-only wildcards (e.g. `org_auditor` holds `*.read`),
        // and resolving a *pinned* account id reports the chosen account even when
        // the caller cannot list it. Tenant/organization scoped accounts must stay
        // invisible to non-admins (cloud-account-centre §scope-visibility), so
        // resolution gets its own code held only by consumer/service identities.
        "providerAccounts.resolve" => Some("iam.provider_accounts.resolve"),
        // Revealing plaintext credential material is the surface's most sensitive
        // read, so it gets its own code too, for the same wildcard reason: `*.read`
        // must buy the listing and the masked labels, never the secret bytes. The
        // handler additionally applies the account-visibility walk and audits the
        // open, but the permission is what keeps an auditor role from reaching it
        // at all.
        "providerAccounts.credentials.reveal" => Some("iam.provider_credentials.reveal"),
        // Enterprise authorization orders are their own boundary: a publisher
        // that may update an installation must not thereby be able to license it
        // to a third-party enterprise, and an enterprise administrator must be
        // able to manage seats without holding any publisher right. Reads and
        // writes are separated for the same reason every other resource family
        // separates them.
        "enterpriseOrders.list"
        | "enterpriseOrders.retrieve"
        | "publisherEnterpriseOrders.list"
        | "publisherEnterpriseOrders.retrieve"
        | "enterpriseOrders.events.list"
        | "enterpriseGrants.list"
        | "enterpriseApplications.list"
        | "enterpriseSeats.list" => Some("iam.enterprise_orders.read"),
        "enterpriseOrders.subscribe"
        | "enterpriseOrders.create"
        | "enterpriseOrders.cancel"
        | "enterpriseOrders.terminate"
        | "enterpriseSeats.create"
        | "enterpriseSeats.delete"
        | "enterpriseSeats.bulkRelease"
        | "enterpriseOrders.update"
        | "enterpriseSeatPolicies.list"
        | "enterpriseSeatPolicies.retrieve"
        | "enterpriseSeatPolicies.create"
        | "enterpriseSeatPolicies.update"
        | "enterpriseSeatPolicies.delete"
        | "enterpriseSeatBlacklist.list"
        | "enterpriseSeatBlacklist.create"
        | "enterpriseSeatBlacklist.delete"
        | "enterpriseOrderAuthorizations.create"
        | "enterpriseOrderTerminations.create" => Some("iam.enterprise_orders.manage"),
        "enterpriseSeats.export" => Some("iam.enterprise_seats.export"),
        // Invite program administration is a security boundary, not ordinary
        // directory maintenance: turning `loginRequired` on blocks every
        // uninvited account at the tenant's front door, and a reward rule moves
        // real incentive value. Reads and writes are therefore separate codes,
        // and both are seeded to platform/tenant administrator roles only.
        "inviteSettings.retrieve"
        | "inviteCodes.list"
        | "inviteCodes.retrieve"
        | "inviteRewardRules.list"
        | "inviteRewardRules.retrieve"
        | "inviteRewardGrants.list" => Some("iam.invite_program.read"),
        "inviteSettings.update"
        | "inviteCodes.create"
        | "inviteCodes.disable"
        | "inviteCodes.enable"
        | "inviteCodes.revoke"
        | "inviteRewardRules.create"
        | "inviteRewardRules.update"
        | "inviteRewardRules.delete"
        | "inviteRewardGrants.hold"
        | "inviteRewardGrants.reverse" => Some("iam.invite_program.manage"),
        // Per-application login verification configuration is a security
        // boundary like the invite program: closing a channel locks that
        // account type out of the application's front door. Reads and writes
        // are therefore separate codes, seeded to administrator roles only
        // (never matched by a `*.read` wildcard on the write side).
        "applicationLoginPolicies.list" | "applicationLoginPolicies.retrieve" => {
            Some("iam.application_login_policies.read")
        }
        "applicationLoginPolicies.update" | "applicationLoginPolicies.delete" => {
            Some("iam.application_login_policies.manage")
        }
        "applicationSsoLoginPolicies.retrieve" => {
            Some("iam.application_login_policies.read")
        }
        "applicationSsoLoginPolicies.update" | "applicationSsoLoginPolicies.reaccept" => {
            Some("iam.application_login_policies.manage")
        }
        _ => None,
    }
}

fn oauth_permission_for_operation(operation_id: &str) -> &'static str {
    if operation_id.ends_with(".list")
        || operation_id.ends_with(".retrieve")
        || operation_id.ends_with("callbackEvents.list")
    {
        "iam.oauth.read"
    } else {
        "iam.oauth.manage"
    }
}

fn parse_core_operation(operation_id: &str) -> Option<(IamResource, IamAction)> {
    let parts: Vec<&str> = operation_id.split('.').collect();
    if parts.is_empty() {
        return None;
    }

    if parts.len() >= 3 && parts[0] == "roles" && parts[1] == "permissions" {
        return Some((IamResource::RolePermissions, parse_action(parts.last()?)?));
    }
    if parts.len() >= 3 && parts[0] == "roles" && parts[1] == "menuPolicy" {
        return Some((IamResource::RoleMenuPolicies, parse_action(parts.last()?)?));
    }
    if parts.len() >= 3 && parts[0] == "groups" && parts[1] == "members" {
        return Some((IamResource::GroupMembers, parse_action(parts.last()?)?));
    }
    if parts.len() >= 3 && parts[0] == "tenants" && parts[1] == "members" {
        return Some((IamResource::TenantMembers, parse_action(parts.last()?)?));
    }
    if parts.len() >= 3 && parts[0] == "providerAccounts" && parts[1] == "credentials" {
        return Some((
            IamResource::ProviderCredentials,
            parse_action(parts.last()?)?,
        ));
    }

    let action = parse_action(parts.last()?)?;
    let resource = match parts[0] {
        "tenants" => IamResource::Tenants,
        "organizations" => IamResource::Organizations,
        "organizationMemberships" => IamResource::Memberships,
        "departments" => IamResource::Departments,
        "departmentAssignments" | "positionAssignments" => IamResource::Assignments,
        "positions" => IamResource::Positions,
        "groups" => IamResource::Groups,
        "serviceAccounts" => IamResource::ServiceAccounts,
        "roleBindings" => IamResource::RoleBindings,
        "users" => IamResource::Users,
        "roles" => IamResource::Roles,
        "permissions" => IamResource::Permissions,
        "policies" => IamResource::Policies,
        "apiKeys" => IamResource::ApiKeys,
        "securityEvents" => IamResource::SecurityEvents,
        "auditEvents" => IamResource::AuditEvents,
        "accountBindingPolicy" => IamResource::AccountBindingPolicy,
        "providerAccounts" => IamResource::ProviderAccounts,
        "providerCredentials" => IamResource::ProviderCredentials,
        _ => return None,
    };

    Some((resource, action))
}

fn parse_action(action: &str) -> Option<IamAction> {
    Some(match action {
        // Generic default for `resolve` is read; `providerAccounts.resolve` is
        // overridden to a dedicated code in `explicit_bootstrap_permission`
        // because pinned resolution can name an account the caller cannot list.
        // `setDefault` mutates the account, so it needs update rights.
        "list" | "retrieve" | "tree" | "resolve" => IamAction::Read,
        "create" => IamAction::Create,
        "update" | "ban" | "unban" | "setDefault" => IamAction::Update,
        "delete" => IamAction::Delete,
        "revoke" => IamAction::Revoke,
        "rotate" => IamAction::Rotate,
        "deactivate" => IamAction::Deactivate,
        "enable" => IamAction::Enable,
        "provision" => IamAction::Provision,
        "register" => IamAction::Register,
        _ => return None,
    })
}

fn permission_code(resource: IamResource, action: IamAction) -> &'static str {
    match (resource, action) {
        (IamResource::Tenants, IamAction::Read) => "iam.tenants.read",
        (IamResource::Tenants, IamAction::Create) => "iam.tenants.create",
        (IamResource::Tenants, IamAction::Update) => "iam.tenants.update",
        (IamResource::Tenants, IamAction::Delete) => "iam.tenants.delete",
        (IamResource::TenantMembers, IamAction::Read) => "iam.tenant_members.read",
        (IamResource::TenantMembers, IamAction::Create) => "iam.tenant_members.create",
        (IamResource::TenantMembers, IamAction::Update) => "iam.tenant_members.update",
        (IamResource::TenantMembers, IamAction::Delete) => "iam.tenant_members.delete",
        (IamResource::Organizations, IamAction::Read) => "iam.organizations.read",
        (IamResource::Organizations, IamAction::Create) => "iam.organizations.create",
        (IamResource::Organizations, IamAction::Update) => "iam.organizations.update",
        (IamResource::Organizations, IamAction::Delete) => "iam.organizations.delete",
        (IamResource::Memberships, IamAction::Read) => "iam.memberships.read",
        (IamResource::Memberships, IamAction::Create) => "iam.memberships.create",
        (IamResource::Memberships, IamAction::Update) => "iam.memberships.update",
        (IamResource::Memberships, IamAction::Delete | IamAction::Deactivate) => {
            "iam.memberships.deactivate"
        }
        (IamResource::Departments, IamAction::Read) => "iam.departments.read",
        (IamResource::Departments, IamAction::Create) => "iam.departments.create",
        (IamResource::Departments, IamAction::Update) => "iam.departments.update",
        (IamResource::Departments, IamAction::Delete) => "iam.departments.delete",
        (IamResource::Assignments, IamAction::Read) => "iam.assignments.read",
        (IamResource::Assignments, IamAction::Create) => "iam.assignments.create",
        (IamResource::Assignments, IamAction::Update) => "iam.assignments.update",
        (IamResource::Assignments, IamAction::Delete | IamAction::Deactivate) => {
            "iam.assignments.deactivate"
        }
        (IamResource::Positions, IamAction::Read) => "iam.positions.read",
        (IamResource::Positions, IamAction::Create) => "iam.positions.create",
        (IamResource::Positions, IamAction::Update) => "iam.positions.update",
        (IamResource::Positions, IamAction::Delete) => "iam.positions.delete",
        (IamResource::Groups, IamAction::Read) => "iam.groups.read",
        (IamResource::Groups, IamAction::Create) => "iam.groups.create",
        (IamResource::Groups, IamAction::Update) => "iam.groups.update",
        (IamResource::Groups, IamAction::Delete) => "iam.groups.delete",
        (IamResource::GroupMembers, IamAction::Read) => "iam.group_members.read",
        (IamResource::GroupMembers, IamAction::Create) => "iam.group_members.create",
        (IamResource::GroupMembers, IamAction::Delete) => "iam.group_members.delete",
        (IamResource::ServiceAccounts, IamAction::Read) => "iam.service_accounts.read",
        (IamResource::ServiceAccounts, IamAction::Create) => "iam.service_accounts.create",
        (IamResource::ServiceAccounts, IamAction::Update) => "iam.service_accounts.update",
        (IamResource::ServiceAccounts, IamAction::Delete) => "iam.service_accounts.delete",
        (IamResource::RoleBindings, IamAction::Read) => "iam.role_bindings.read",
        (IamResource::RoleBindings, IamAction::Create) => "iam.role_bindings.create",
        (IamResource::RoleBindings, IamAction::Update) => "iam.role_bindings.update",
        (IamResource::RoleBindings, IamAction::Delete) => "iam.role_bindings.delete",
        (IamResource::Users, IamAction::Read) => "iam.users.read",
        (IamResource::Users, IamAction::Create) => "iam.users.create",
        (IamResource::Users, IamAction::Update) => "iam.users.update",
        (IamResource::Users, IamAction::Delete) => "iam.users.delete",
        (IamResource::Roles, IamAction::Read) => "iam.roles.read",
        (IamResource::Roles, IamAction::Create) => "iam.roles.create",
        (IamResource::Roles, IamAction::Update) => "iam.roles.update",
        (IamResource::Roles, IamAction::Delete) => "iam.roles.delete",
        (IamResource::RolePermissions, IamAction::Read) => "iam.role_permissions.read",
        (IamResource::RolePermissions, IamAction::Create) => "iam.role_permissions.create",
        (IamResource::RolePermissions, IamAction::Delete) => "iam.role_permissions.delete",
        (IamResource::RoleMenuPolicies, IamAction::Read) => "iam.role_menu_policies.read",
        (IamResource::RoleMenuPolicies, IamAction::Update) => "iam.role_menu_policies.update",
        (IamResource::Permissions, IamAction::Read) => "iam.permissions.read",
        (IamResource::Permissions, IamAction::Create) => "iam.permissions.create",
        (IamResource::Permissions, IamAction::Update) => "iam.permissions.update",
        (IamResource::Permissions, IamAction::Delete) => "iam.permissions.delete",
        (IamResource::Policies, IamAction::Read) => "iam.policies.read",
        (IamResource::Policies, IamAction::Create) => "iam.policies.create",
        (IamResource::Policies, IamAction::Update) => "iam.policies.update",
        (IamResource::Policies, IamAction::Delete) => "iam.policies.delete",
        (IamResource::ApiKeys, IamAction::Read) => "iam.api_keys.read",
        (IamResource::ApiKeys, IamAction::Create) => "iam.api_keys.create",
        (IamResource::ApiKeys, IamAction::Rotate) => "iam.api_keys.rotate",
        (IamResource::ApiKeys, IamAction::Revoke | IamAction::Delete) => "iam.api_keys.revoke",
        (IamResource::SecurityEvents, IamAction::Read) => "iam.security_events.read",
        (IamResource::AuditEvents, IamAction::Read) => "iam.audit_events.read",
        (IamResource::AccountBindingPolicy, IamAction::Read) => "iam.account_binding_policy.read",
        (IamResource::AccountBindingPolicy, IamAction::Update) => {
            "iam.account_binding_policy.update"
        }
        (IamResource::ProviderAccounts, IamAction::Read) => "iam.provider_accounts.read",
        (IamResource::ProviderAccounts, IamAction::Create) => "iam.provider_accounts.create",
        (IamResource::ProviderAccounts, IamAction::Update) => "iam.provider_accounts.update",
        (IamResource::ProviderAccounts, IamAction::Delete | IamAction::Deactivate) => {
            "iam.provider_accounts.delete"
        }
        (IamResource::ProviderCredentials, IamAction::Read) => "iam.provider_credentials.read",
        (IamResource::ProviderCredentials, IamAction::Create) => "iam.provider_credentials.create",
        (IamResource::ProviderCredentials, IamAction::Revoke) => "iam.provider_credentials.revoke",
        (IamResource::ProviderCredentials, IamAction::Delete) => "iam.provider_credentials.delete",
        _ => "iam.permissions.manage",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_directory_reads_to_read_permissions() {
        assert_eq!(
            iam_backend_permission_for_operation("users.list"),
            Some("iam.users.read")
        );
        assert_eq!(
            iam_backend_permission_for_operation("roleBindings.update"),
            Some("iam.role_bindings.update")
        );
        assert_eq!(
            iam_backend_permission_for_operation("roleBindings.list"),
            Some("iam.role_bindings.read")
        );
        assert_eq!(
            iam_backend_permission_for_operation("organizationMemberships.delete"),
            Some("iam.memberships.deactivate")
        );
        assert_eq!(
            iam_backend_permission_for_operation("organizationMemberships.deactivate"),
            Some("iam.memberships.deactivate")
        );
    }

    #[test]
    fn maps_user_ban_actions_to_update_permissions() {
        assert_eq!(
            iam_backend_permission_for_operation("users.ban"),
            Some("iam.users.update")
        );
        assert_eq!(
            iam_backend_permission_for_operation("users.unban"),
            Some("iam.users.update")
        );
    }

    #[test]
    fn maps_api_key_lifecycle_operations_to_dedicated_permissions() {
        assert_eq!(
            iam_backend_permission_for_operation("apiKeys.create"),
            Some("iam.api_keys.create")
        );
        assert_eq!(
            iam_backend_permission_for_operation("apiKeys.rotate"),
            Some("iam.api_keys.rotate")
        );
        assert_eq!(
            iam_backend_permission_for_operation("apiKeys.list"),
            Some("iam.api_keys.read")
        );
        assert_eq!(
            iam_backend_permission_for_operation("apiKeys.revoke"),
            Some("iam.api_keys.revoke")
        );
    }

    #[test]
    fn maps_organization_initialize_resources_to_organization_update() {
        assert_eq!(
            iam_backend_permission_for_operation("organizations.initializeResources"),
            Some("iam.organizations.update")
        );
    }

    #[test]
    fn maps_role_menu_policy_operations_to_menu_policy_permissions() {
        assert_eq!(
            iam_backend_permission_for_operation("roles.menuPolicy.retrieve"),
            Some("iam.role_menu_policies.read")
        );
        assert_eq!(
            iam_backend_permission_for_operation("roles.menuPolicy.update"),
            Some("iam.role_menu_policies.update")
        );
        // Sibling role-permission operations keep their own boundary.
        assert_eq!(
            iam_backend_permission_for_operation("roles.permissions.list"),
            Some("iam.role_permissions.read")
        );
    }

    #[test]
    fn maps_oauth_mutations_to_manage_permission() {
        assert_eq!(
            iam_backend_permission_for_operation("iam.oauth.policies.create"),
            Some("iam.oauth.manage")
        );
        assert_eq!(
            iam_backend_permission_for_operation("iam.oauth.providerCatalog.list"),
            Some("iam.oauth.read")
        );
    }

    #[test]
    fn maps_installation_environment_and_credential_operations_to_the_update_boundary() {
        for operation_id in [
            "installations.environments.list",
            "installations.environments.update",
            "installations.environments.delete",
            "installations.credentials.list",
            "installations.credentials.create",
            "installations.credentials.rotate",
            "installations.credentials.revoke",
        ] {
            assert_eq!(
                iam_backend_permission_for_operation(operation_id),
                Some("iam.installations.update"),
                "{operation_id} must reuse the installation update boundary"
            );
        }
    }

    #[test]
    fn maps_readiness_to_the_update_boundary_and_reconcile_to_its_own_code() {
        // Readiness is an installation read, so it rides the same boundary as
        // `installations.retrieve`: no new code is seeded for it.
        assert_eq!(
            iam_backend_permission_for_operation("installations.readiness.retrieve"),
            Some("iam.installations.update"),
        );
        // Reconcile writes, so it gets its own code: a deploy pipeline may repair
        // its installation without receiving the general update boundary.
        assert_eq!(
            iam_backend_permission_for_operation("installations.reconcile"),
            Some("iam.installations.reconcile"),
        );
    }

    #[test]
    fn tenant_owned_oauth_account_maintenance_needs_no_permission() {
        // The shared official-account and mini-program panels maintain
        // tenant-owned rows; any signed-in member may open them.
        for operation_id in [
            "iam.oauth.resourceAccounts.list",
            "iam.oauth.resourceAccounts.create",
            "iam.oauth.resourceAccounts.update",
            "iam.oauth.resourceAccounts.delete",
            "iam.oauth.resourceAccounts.customMenus.update",
            "iam.oauth.resourceAccounts.followQrCodes.create",
            "iam.oauth.resourceAccounts.miniProgramLoginChecks.create",
            "iam.oauth.integrations.list",
            "iam.oauth.integrations.retrieve",
            "iam.oauth.integrations.create",
            "iam.oauth.integrations.update",
        ] {
            assert_eq!(
                iam_backend_permission_for_operation(operation_id),
                None,
                "{operation_id} must not require a seeded permission"
            );
        }
        // Deleting a login integration changes tenant-wide login plumbing and
        // is not part of account maintenance; it keeps the privileged code.
        assert_eq!(
            iam_backend_permission_for_operation("iam.oauth.integrations.delete"),
            Some("iam.oauth.manage")
        );
    }

    #[test]
    fn retired_application_register_operation_has_no_permission() {
        assert_eq!(
            iam_backend_permission_for_operation("applications.register"),
            None,
            "the retired application-template register operation must not resolve a permission"
        );
    }

    #[test]
    fn maps_enterprise_order_reads_to_the_read_boundary() {
        for operation_id in [
            "enterpriseOrders.list",
            "publisherEnterpriseOrders.list",
            "publisherEnterpriseOrders.retrieve",
            "enterpriseGrants.list",
        ] {
            assert_eq!(
                iam_backend_permission_for_operation(operation_id),
                Some("iam.enterprise_orders.read"),
                "{operation_id} must read the enterprise-order boundary"
            );
        }
        assert_eq!(
            iam_backend_permission_for_operation("enterpriseOrders.cancel"),
            Some("iam.enterprise_orders.manage")
        );
    }

    #[test]
    fn maps_audit_and_security_retrieve_to_read_permissions() {
        assert_eq!(
            iam_backend_permission_for_operation("auditEvents.retrieve"),
            Some("iam.audit_events.read")
        );
        assert_eq!(
            iam_backend_permission_for_operation("securityEvents.retrieve"),
            Some("iam.security_events.read")
        );
    }

    #[test]
    fn maps_provider_account_operations_to_provider_permissions() {
        assert_eq!(
            iam_backend_permission_for_operation("providerAccounts.list"),
            Some("iam.provider_accounts.read")
        );
        assert_eq!(
            iam_backend_permission_for_operation("providerAccounts.create"),
            Some("iam.provider_accounts.create")
        );
        assert_eq!(
            iam_backend_permission_for_operation("providerAccounts.update"),
            Some("iam.provider_accounts.update")
        );
        assert_eq!(
            iam_backend_permission_for_operation("providerAccounts.delete"),
            Some("iam.provider_accounts.delete")
        );
        // Resolution is a *consumer* right, deliberately not a read: a read-only
        // wildcard such as `*.read` (org_auditor) must not be able to name a
        // tenant/organization scoped account it cannot list.
        assert_eq!(
            iam_backend_permission_for_operation("providerAccounts.resolve"),
            Some("iam.provider_accounts.resolve")
        );
        // Promoting a default mutates the account, so it needs update rights.
        assert_eq!(
            iam_backend_permission_for_operation("providerAccounts.setDefault"),
            Some("iam.provider_accounts.update")
        );
    }

    #[test]
    fn nested_provider_credential_operations_map_to_credential_permissions() {
        assert_eq!(
            iam_backend_permission_for_operation("providerAccounts.credentials.list"),
            Some("iam.provider_credentials.read")
        );
        assert_eq!(
            iam_backend_permission_for_operation("providerAccounts.credentials.create"),
            Some("iam.provider_credentials.create")
        );
        // The reveal is a dedicated, wildcard-proof code: the plaintext read-back
        // must not be reachable through any read-only grant.
        assert_eq!(
            iam_backend_permission_for_operation("providerAccounts.credentials.reveal"),
            Some("iam.provider_credentials.reveal")
        );
        assert_eq!(
            iam_backend_permission_for_operation("providerCredentials.revoke"),
            Some("iam.provider_credentials.revoke")
        );
    }

    #[test]
    fn maps_template_catalog_operations_to_their_directory_and_role_boundaries() {
        assert_eq!(
            iam_backend_permission_for_operation("departmentTemplates.list"),
            Some("iam.departments.read")
        );
        assert_eq!(
            iam_backend_permission_for_operation("departmentTemplates.update"),
            Some("iam.departments.update")
        );
        assert_eq!(
            iam_backend_permission_for_operation("roleTemplates.list"),
            Some("iam.roles.read")
        );
        assert_eq!(
            iam_backend_permission_for_operation("roleTemplates.apply"),
            Some("iam.roles.create")
        );
        assert_eq!(
            iam_backend_permission_for_operation("roleTemplates.delete"),
            Some("iam.roles.delete")
        );
    }
}
