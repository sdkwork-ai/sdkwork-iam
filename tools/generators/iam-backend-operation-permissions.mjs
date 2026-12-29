export function resolveIamBackendOperationPermission(operationId) {
  const templatePermission = templatePermissionForOperation(operationId);
  if (templatePermission) {
    return templatePermission;
  }
  const explicit = explicitBootstrapPermission(operationId);
  if (explicit) {
    return explicit;
  }
  if (operationId.startsWith('iam.oauth.')) {
    // Tenant-owned account maintenance (the shared official-account /
    // mini-program panels) needs no seeded permission; enterprise OAuth
    // configuration keeps `iam.oauth.read` / `iam.oauth.manage`.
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

// Industry initialization template maintenance rides the directory/role
// boundaries it feeds, so no new permission code is seeded.
function templatePermissionForOperation(operationId) {
  switch (operationId) {
    case 'departmentTemplates.list':
    case 'departmentTemplates.retrieve':
      return 'iam.departments.read';
    case 'departmentTemplates.create':
    case 'departmentTemplates.apply':
      return 'iam.departments.create';
    case 'departmentTemplates.update':
      return 'iam.departments.update';
    case 'departmentTemplates.delete':
      return 'iam.departments.delete';
    case 'roleTemplates.list':
    case 'roleTemplates.retrieve':
      return 'iam.roles.read';
    case 'roleTemplates.create':
    case 'roleTemplates.apply':
      return 'iam.roles.create';
    case 'roleTemplates.update':
      return 'iam.roles.update';
    case 'roleTemplates.delete':
      return 'iam.roles.delete';
    default:
      return undefined;
  }
}

function isOauthAccountMaintenanceOperation(operationId) {
  if (operationId.startsWith('iam.oauth.resourceAccounts.')) {
    return true;
  }
  return operationId === 'iam.oauth.integrations.list'
    || operationId === 'iam.oauth.integrations.retrieve'
    || operationId === 'iam.oauth.integrations.create'
    || operationId === 'iam.oauth.integrations.update';
}

function explicitBootstrapPermission(operationId) {
  switch (operationId) {
    case 'appAccessTokens.create':
      return 'iam.app_tokens.create';
    case 'users.current.retrieve':
      return 'iam:self';
    // The persona is the signed-in account's own profile data. It is a
    // self-service read/write surface, so it never rides on the administrative
    // `iam.users.*` catalog: a normal member holds `iam:self` and the profile
    // write scope, not user-management rights.
    case 'users.current.persona.retrieve':
    case 'personaCatalog.retrieve':
      return 'iam:self';
    case 'users.current.persona.update':
    case 'users.current.persona.delete':
      return 'iam.profile.update';
    case 'users.current.update':
    case 'users.current.password.update':
    case 'users.current.emailBindings.create':
    case 'users.current.emailBindings.delete':
    case 'users.current.phoneBindings.create':
    case 'users.current.phoneBindings.delete':
      return 'iam.profile.update';
    // The organization roster is organization-membership data, not
    // organization metadata: it is gated by the membership read code users
    // already hold for `organizationMemberships.list`, and the handler adds
    // the organization-scoped active-membership check on top.
    case 'organizations.members.list':
      return 'iam.memberships.read';
    case 'organizations.superAdmin.update':
      return 'iam.organization_enterprise_console.manage';
    case 'installations.create':
    case 'installations.management.create':
      return 'iam.installations.provision';
    case 'installations.list':
    case 'installations.summary.retrieve':
    case 'installations.retrieve':
    // Readiness is an installation read: same boundary, no new code.
    case 'installations.readiness.retrieve':
    case 'installations.update':
    case 'installations.management.update':
    case 'installations.management.disable':
      return 'iam.installations.update';
    // Reconcile writes, so it gets its own code: a deploy pipeline may repair its
    // installation without holding the general update boundary.
    case 'installations.reconcile':
      return 'iam.installations.reconcile';
    case 'installations.management.enable':
    case 'installations.enable':
      return 'iam.installations.enable';
    // Environments and their OAuth credentials are installation attributes; they
    // keep the existing installation-update boundary instead of seeding a new
    // permission code (and therefore never widen who can reach them).
    case 'installations.environments.list':
    case 'installations.environments.update':
    case 'installations.environments.delete':
    case 'installations.credentials.list':
    case 'installations.credentials.create':
    case 'installations.credentials.rotate':
    case 'installations.credentials.revoke':
    // The client policy (redirect URIs, scopes, trusted origins, publication
    // state) is an attribute of the installation credential, so it rides on the
    // same mutation boundary rather than seeding a new code.
    case 'installations.credentials.policy.update':
      return 'iam.installations.update';
    // Enterprise authorization orders and their seat pool are their own
    // boundary: a publisher that may update an installation must not thereby be
    // able to license it to a third-party enterprise. Reads and writes are
    // separated like every other resource family.
    case 'enterpriseOrders.list':
    case 'enterpriseOrders.retrieve':
    case 'publisherEnterpriseOrders.list':
    case 'publisherEnterpriseOrders.retrieve':
    case 'enterpriseOrders.events.list':
    case 'enterpriseGrants.list':
    case 'enterpriseApplications.list':
    case 'enterpriseSeats.list':
      return 'iam.enterprise_orders.read';
    case 'enterpriseOrders.subscribe':
    case 'enterpriseOrders.create':
    case 'enterpriseOrders.cancel':
    case 'enterpriseOrders.terminate':
    case 'enterpriseOrderAuthorizations.create':
    case 'enterpriseOrderTerminations.create':
    case 'enterpriseSeats.create':
    case 'enterpriseSeats.delete':
    case 'enterpriseSeats.bulkRelease':
    case 'enterpriseOrders.update':
    case 'enterpriseGrants.update':
    case 'enterpriseSeatPolicies.list':
    case 'enterpriseSeatPolicies.retrieve':
    case 'enterpriseSeatPolicies.create':
    case 'enterpriseSeatPolicies.update':
    case 'enterpriseSeatPolicies.delete':
    case 'enterpriseSeatBlacklist.list':
    case 'enterpriseSeatBlacklist.create':
    case 'enterpriseSeatBlacklist.delete':
      return 'iam.enterprise_orders.manage';
    case 'enterpriseSeats.export':
      return 'iam.enterprise_seats.export';
    case 'accessCredentials.create':
      return 'iam.access_credentials.create';
    case 'serviceAccounts.credentials.create':
      return 'iam.service_account_credentials.create';
    case 'serviceAccountCredentials.revoke':
      return 'iam.service_account_credentials.revoke';
    // Resolution must NOT ride on `iam.provider_accounts.read`: that code is
    // also matched by read-only wildcards (`org_auditor` holds `*.read`), and
    // resolving a *pinned* account id reports the chosen account even when the
    // caller cannot list it. Shared tenant/organization accounts must stay
    // invisible to non-admins, so resolution gets its own code.
    case 'providerAccounts.resolve':
      return 'iam.provider_accounts.resolve';
    // Revealing plaintext credential material is the surface's most sensitive
    // read and gets its own code for the same wildcard reason: `*.read` buys the
    // listing and the masked labels, never the secret bytes.
    case 'providerAccounts.credentials.reveal':
      return 'iam.provider_credentials.reveal';
    default:
      return undefined;
  }
}

function oauthPermissionForOperation(operationId) {
  if (
    operationId.endsWith('.list')
    || operationId.endsWith('.retrieve')
    || operationId.endsWith('callbackEvents.list')
  ) {
    return 'iam.oauth.read';
  }
  return 'iam.oauth.manage';
}

function parseCoreOperation(operationId) {
  const parts = operationId.split('.');
  if (parts.length === 0) {
    return undefined;
  }

  if (parts.length >= 3 && parts[0] === 'roles' && parts[1] === 'permissions') {
    const action = parseAction(parts.at(-1));
    return action ? { resource: 'rolePermissions', action } : undefined;
  }
  if (parts.length >= 3 && parts[0] === 'tenants' && parts[1] === 'members') {
    const action = parseAction(parts.at(-1));
    return action ? { resource: 'tenantMembers', action } : undefined;
  }
  if (parts.length >= 3 && parts[0] === 'providerAccounts' && parts[1] === 'credentials') {
    const action = parseAction(parts.at(-1));
    return action ? { resource: 'providerCredentials', action } : undefined;
  }

  const action = parseAction(parts.at(-1));
  if (!action) {
    return undefined;
  }

  switch (parts[0]) {
    case 'tenants':
      return { resource: 'tenants', action };
    case 'organizations':
      return { resource: 'organizations', action };
    case 'organizationMemberships':
      return { resource: 'memberships', action };
    case 'departments':
      return { resource: 'departments', action };
    case 'departmentAssignments':
    case 'positionAssignments':
      return { resource: 'assignments', action };
    case 'positions':
      return { resource: 'positions', action };
    case 'roleBindings':
      return { resource: 'roleBindings', action };
    case 'users':
      return { resource: 'users', action };
    case 'roles':
      return { resource: 'roles', action };
    case 'permissions':
      return { resource: 'permissions', action };
    case 'policies':
      return { resource: 'policies', action };
    case 'apiKeys':
      return { resource: 'apiKeys', action };
    case 'securityEvents':
      return { resource: 'securityEvents', action };
    case 'auditEvents':
      return { resource: 'auditEvents', action };
    case 'accountBindingPolicy':
      return { resource: 'accountBindingPolicy', action };
    case 'providerAccounts':
      return { resource: 'providerAccounts', action };
    case 'providerCredentials':
      return { resource: 'providerCredentials', action };
    default:
      return undefined;
  }
}

function parseAction(action) {
  switch (action) {
    case 'list':
    case 'retrieve':
    case 'tree':
    // `resolve` only reports which account would be chosen.
    case 'resolve':
      return 'read';
    case 'create':
      return 'create';
    case 'update':
    case 'ban':
    case 'unban':
    // Promoting a default mutates the account.
    case 'setDefault':
      return 'update';
    case 'delete':
      return 'delete';
    case 'revoke':
      return 'revoke';
    case 'rotate':
      return 'rotate';
    case 'deactivate':
      return 'deactivate';
    default:
      return undefined;
  }
}

function permissionCode(resource, action) {
  switch (resource) {
    case 'tenants':
      return `iam.tenants.${action === 'read' ? 'read' : action}`;
    case 'tenantMembers':
      return `iam.tenant_members.${action === 'read' ? 'read' : action}`;
    case 'organizations':
      return `iam.organizations.${action === 'read' ? 'read' : action}`;
    case 'memberships':
      return action === 'delete' || action === 'deactivate' ? 'iam.memberships.deactivate' : `iam.memberships.${action}`;
    case 'departments':
      return `iam.departments.${action === 'read' ? 'read' : action}`;
    case 'assignments':
      return action === 'deactivate' ? 'iam.assignments.deactivate' : `iam.assignments.${action}`;
    case 'positions':
      return `iam.positions.${action === 'read' ? 'read' : action}`;
    case 'roleBindings':
      return `iam.role_bindings.${action}`;
    case 'users':
      return `iam.users.${action === 'read' ? 'read' : action}`;
    case 'roles':
      return `iam.roles.${action === 'read' ? 'read' : action}`;
    case 'rolePermissions':
      return `iam.role_permissions.${action === 'read' ? 'read' : action === 'delete' ? 'delete' : 'create'}`;
    case 'permissions':
      return `iam.permissions.${action === 'read' ? 'read' : action}`;
    case 'policies':
      return `iam.policies.${action === 'read' ? 'read' : action}`;
    case 'apiKeys':
      if (action === 'create') return 'iam.api_keys.create';
      if (action === 'rotate') return 'iam.api_keys.rotate';
      return action === 'revoke' || action === 'delete' ? 'iam.api_keys.revoke' : 'iam.api_keys.read';
    case 'securityEvents':
      return 'iam.security_events.read';
    case 'auditEvents':
      return 'iam.audit_events.read';
    case 'accountBindingPolicy':
      return action === 'update' ? 'iam.account_binding_policy.update' : 'iam.account_binding_policy.read';
    case 'providerAccounts':
      if (action === 'read') return 'iam.provider_accounts.read';
      if (action === 'create') return 'iam.provider_accounts.create';
      if (action === 'update') return 'iam.provider_accounts.update';
      if (action === 'delete' || action === 'deactivate') return 'iam.provider_accounts.delete';
      return 'iam.permissions.manage';
    case 'providerCredentials':
      if (action === 'read') return 'iam.provider_credentials.read';
      if (action === 'create') return 'iam.provider_credentials.create';
      if (action === 'revoke') return 'iam.provider_credentials.revoke';
      if (action === 'delete') return 'iam.provider_credentials.delete';
      return 'iam.permissions.manage';
    default:
      return 'iam.permissions.manage';
  }
}
