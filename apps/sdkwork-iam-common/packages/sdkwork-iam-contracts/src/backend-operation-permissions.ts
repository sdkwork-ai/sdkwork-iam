import { isBlank, trim } from "@sdkwork/utils";

export function resolveIamBackendOperationPermission(operationId: string): string | undefined {
  const explicit = explicitBootstrapPermission(operationId);
  if (explicit) {
    return explicit;
  }
  if (operationId.startsWith("iam.oauth.")) {
    // Tenant-owned account maintenance — the unified
    // `iam_oauth_resource_account` rows and the login integrations the shared
    // official-account / mini-program panels create — stays reachable for every
    // signed-in tenant member. The tenant boundary and the service layer's
    // ownership checks decide which rows a caller can reach, so these routes
    // declare no seeded permission; enterprise OAuth configuration keeps its
    // `iam.oauth.read` / `iam.oauth.manage` codes.
    if (isOauthAccountMaintenanceOperation(operationId)) {
      return undefined;
    }
    return oauthPermissionForOperation(operationId);
  }
  const parsed = parseCoreOperation(operationId);
  if (!parsed) {
    return undefined;
  }
  return permissionCode(parsed.resource, parsed.action);
}

/**
 * Whether a backend operation maintains tenant-owned OAuth channel accounts.
 *
 * The resource-account prefix covers the nested operations the shared panels
 * call as well (custom menus, follow QR codes, mini-program login checks,
 * verification and authorization-refresh runs). The integration members are
 * exactly the ones the one-click account setup needs; deleting a login
 * integration stays privileged because it is tenant-wide login plumbing.
 * @param operationId - the backend operation id.
 * @returns whether the route needs no seeded permission beyond a principal.
 */
function isOauthAccountMaintenanceOperation(operationId: string): boolean {
  if (operationId.startsWith("iam.oauth.resourceAccounts.")) {
    return true;
  }
  return operationId === "iam.oauth.integrations.list"
    || operationId === "iam.oauth.integrations.retrieve"
    || operationId === "iam.oauth.integrations.create"
    || operationId === "iam.oauth.integrations.update";
}

function explicitBootstrapPermission(operationId: string): string | undefined {
  switch (operationId) {
    case "tenantApplications.create":
      return "iam.installations.provision";
    case "tenantApplications.list":
    case "tenantApplications.summary.retrieve":
      return "iam.installations.update";
    case "tenantApplications.management.create":
      return "iam.installations.provision";
    case "tenantApplications.management.update":
    case "tenantApplications.management.disable":
      return "iam.installations.update";
    case "tenantApplications.management.enable":
      return "iam.installations.enable";
    case "tenantApplications.update":
      return "iam.installations.update";
    case "tenantApplications.retrieve":
      return "iam.installations.update";
    case "tenantApplications.enable":
      return "iam.installations.enable";
    // Canonical installation operations. The permission codes keep their
    // historical spelling until the permission migration renames them; the
    // operation ids already use the installation vocabulary.
    case "installations.create":
      return "iam.installations.provision";
    case "installations.list":
    case "installations.summary.retrieve":
      return "iam.installations.update";
    case "installations.management.create":
      return "iam.installations.provision";
    case "installations.management.update":
    case "installations.management.disable":
      return "iam.installations.update";
    case "installations.management.enable":
      return "iam.installations.enable";
    case "installations.update":
      return "iam.installations.update";
    case "installations.retrieve":
      return "iam.installations.update";
    // Readiness is an installation read, so it rides the same boundary as
    // `installations.retrieve` and seeds no new code.
    case "installations.readiness.retrieve":
      return "iam.installations.update";
    // Reconcile writes, so it gets its own code: a deploy pipeline may repair its
    // installation without holding the general update boundary.
    case "installations.reconcile":
      return "iam.installations.reconcile";
    case "installations.enable":
      return "iam.installations.enable";
    case "accessCredentials.create":
      return "iam.access_credentials.create";
    case "serviceAccounts.credentials.create":
      return "iam.service_account_credentials.create";
    case "serviceAccountCredentials.revoke":
      return "iam.service_account_credentials.revoke";
    default:
      return undefined;
  }
}

function oauthPermissionForOperation(operationId: string): string {
  if (
    operationId.endsWith(".list")
    || operationId.endsWith(".retrieve")
    || operationId.endsWith("callbackEvents.list")
  ) {
    return "iam.oauth.read";
  }
  return "iam.oauth.manage";
}

type IamResource =
  | "tenants"
  | "tenantMembers"
  | "organizations"
  | "memberships"
  | "departments"
  | "assignments"
  | "positions"
  | "roleBindings"
  | "users"
  | "roles"
  | "rolePermissions"
  | "permissions"
  | "policies"
  | "apiKeys"
  | "securityEvents"
  | "auditEvents"
  | "accountBindingPolicy";

type IamAction = "read" | "create" | "update" | "delete" | "revoke" | "rotate" | "deactivate";

function parseCoreOperation(operationId: string): { resource: IamResource; action: IamAction } | undefined {
  const parts = operationId.split(".");
  if (parts.length === 0) {
    return undefined;
  }

  if (parts.length >= 3 && parts[0] === "roles" && parts[1] === "permissions") {
    const action = parseAction(parts.at(-1));
    return action ? { resource: "rolePermissions", action } : undefined;
  }
  if (parts.length >= 3 && parts[0] === "tenants" && parts[1] === "members") {
    const action = parseAction(parts.at(-1));
    return action ? { resource: "tenantMembers", action } : undefined;
  }

  const action = parseAction(parts.at(-1));
  if (!action) {
    return undefined;
  }

  switch (parts[0]) {
    case "tenants":
      return { resource: "tenants", action };
    case "organizations":
      return { resource: "organizations", action };
    case "organizationMemberships":
      return { resource: "memberships", action };
    case "departments":
      return { resource: "departments", action };
    case "departmentAssignments":
    case "positionAssignments":
      return { resource: "assignments", action };
    case "positions":
      return { resource: "positions", action };
    case "roleBindings":
      return { resource: "roleBindings", action };
    case "users":
      return { resource: "users", action };
    case "roles":
      return { resource: "roles", action };
    case "permissions":
      return { resource: "permissions", action };
    case "policies":
      return { resource: "policies", action };
    case "apiKeys":
      return { resource: "apiKeys", action };
    case "securityEvents":
      return { resource: "securityEvents", action };
    case "auditEvents":
      return { resource: "auditEvents", action };
    case "accountBindingPolicy":
      return { resource: "accountBindingPolicy", action };
    default:
      return undefined;
  }
}

function parseAction(action: string | undefined): IamAction | undefined {
  switch (action) {
    case "list":
    case "retrieve":
    case "tree":
      return "read";
    case "create":
      return "create";
    case "update":
      return "update";
    case "delete":
      return "delete";
    case "revoke":
      return "revoke";
    case "rotate":
      return "rotate";
    case "deactivate":
      return "deactivate";
    default:
      return undefined;
  }
}

function permissionCode(resource: IamResource, action: IamAction): string {
  switch (resource) {
    case "tenants":
      return `iam.tenants.${action === "read" ? "read" : action}`;
    case "tenantMembers":
      return `iam.tenant_members.${action === "read" ? "read" : action}`;
    case "organizations":
      return `iam.organizations.${action === "read" ? "read" : action}`;
    case "memberships":
      return action === "delete" || action === "deactivate" ? "iam.memberships.deactivate" : `iam.memberships.${action}`;
    case "departments":
      return `iam.departments.${action === "read" ? "read" : action}`;
    case "assignments":
      return action === "deactivate" ? "iam.assignments.deactivate" : `iam.assignments.${action}`;
    case "positions":
      return `iam.positions.${action === "read" ? "read" : action}`;
    case "roleBindings":
      return `iam.role_bindings.${action === "read" ? "read" : action === "delete" ? "delete" : "create"}`;
    case "users":
      return `iam.users.${action === "read" ? "read" : action}`;
    case "roles":
      return `iam.roles.${action === "read" ? "read" : action}`;
    case "rolePermissions":
      return `iam.role_permissions.${action === "read" ? "read" : action === "delete" ? "delete" : "create"}`;
    case "permissions":
      return `iam.permissions.${action === "read" ? "read" : action}`;
    case "policies":
      return `iam.policies.${action === "read" ? "read" : action}`;
    case "apiKeys":
      if (action === "create") return "iam.api_keys.create";
      if (action === "rotate") return "iam.api_keys.rotate";
      return action === "revoke" || action === "delete" ? "iam.api_keys.revoke" : "iam.api_keys.read";
    case "securityEvents":
      return "iam.security_events.read";
    case "auditEvents":
      return "iam.audit_events.read";
    case "accountBindingPolicy":
      return action === "update" ? "iam.account_binding_policy.update" : "iam.account_binding_policy.read";
    default:
      return "iam.permissions.manage";
  }
}

export function permissionMatches(granted: string, required: string): boolean {
  const normalizedGranted = trim(granted).toLowerCase();
  const normalizedRequired = trim(required).toLowerCase();
  if (isBlank(normalizedGranted) || isBlank(normalizedRequired)) {
    return false;
  }
  if (normalizedGranted === "*" || normalizedGranted === normalizedRequired) {
    return true;
  }
  if (normalizedGranted.endsWith(".*")) {
    const prefix = normalizedGranted.slice(0, -2).replace(/\.$/, "");
    return normalizedRequired === prefix || normalizedRequired.startsWith(`${prefix}.`);
  }
  if (normalizedGranted.startsWith("*.")) {
    const action = normalizedGranted.slice(2).replace(/^\./, "");
    return normalizedRequired.endsWith(action) && normalizedRequired.split(".").at(-1) === action;
  }
  return false;
}

export function hasPermissionInScope(grantedCodes: readonly string[], required: string): boolean {
  return grantedCodes.some((granted) => permissionMatches(granted, required));
}
