import type {
  IamUserSurface,
  SdkworkStandardRoleCode,
  SdkWorkPageInfo,
} from "@sdkwork/iam-contracts";
import type { SdkworkIamService } from "@sdkwork/iam-service";

export interface SdkworkIamRoleDraft {
  code?: string;
  name: string;
  status?: string;
  tenantId?: string;
}

export interface SdkworkIamPermissionDraft {
  action?: string;
  code: string;
  name: string;
  resource?: string;
}

export interface SdkworkIamPolicyDraft {
  code?: string;
  name: string;
  status?: string;
  tenantId?: string;
}

export interface SdkworkIamRoleBindingDraft {
  principalId: string;
  principalKind: string;
  roleId: string;
  scopeId: string;
  scopeKind: string;
  effect?: string;
  status?: string;
}

export interface SdkworkIamRole {
  code?: string;
  /** Locale map of role descriptions keyed by BCP 47 tag; empty when untranslated. */
  descriptions?: Readonly<Record<string, string>>;
  id: string;
  /**
   * Locale map of role labels keyed by BCP 47 tag
   * (`{"zh-CN": "组织管理员", "en-US": "Organization Admin"}`), served verbatim as
   * machine vocabulary. Render through `localizedLabel(labels, locale, name)`.
   */
  labels?: Readonly<Record<string, string>>;
  /**
   * The stored label. It is the canonical fallback for an uncovered locale and
   * the operator-entered copy of a tenant-authored role, not a translated value.
   */
  name: string;
  roleClass?: string;
  roleId: string;
  /** Whether the row belongs to the seeded standard catalog. */
  standard?: boolean;
  status?: string;
  tenantId?: string;
}

export interface SdkworkIamPermission {
  action?: string;
  code: string;
  /** Locale map of permission descriptions keyed by BCP 47 tag; empty when untranslated. */
  descriptions?: Readonly<Record<string, string>>;
  id: string;
  /**
   * Locale map of permission labels keyed by BCP 47 tag
   * (`{"zh-CN": "IAM · 角色 · 查看"}`), served verbatim as machine vocabulary.
   * Render through `localizedLabel(labels, locale, name)`.
   */
  labels?: Readonly<Record<string, string>>;
  name: string;
  permissionId: string;
  resource?: string;
  /** Locale map of the resource group's descriptions. */
  resourceDescriptions?: Readonly<Record<string, string>>;
  /** Locale map of the resource group's labels; empty when untranslated. */
  resourceLabels?: Readonly<Record<string, string>>;
  /** Canonical English label of the permission's resource group. */
  resourceName?: string;
}

export interface SdkworkIamPolicy {
  code?: string;
  id: string;
  name: string;
  policyId: string;
  status?: string;
  tenantId?: string;
}

export interface SdkworkIamRoleBinding {
  effect?: string;
  id: string;
  principalId: string;
  principalKind: string;
  roleId: string;
  scopeId: string;
  scopeKind: string;
  status?: string;
  tenantId?: string;
}

export interface SdkworkAuthorizationHint {
  action?: string;
  mode?: "all" | "any";
  permissionCode?: string;
  permissionCodes?: readonly string[];
  resource?: string;
  roleIds?: readonly string[];
}

export interface SdkworkIamPermissionListPageInfo {
  permissions?: SdkWorkPageInfo;
  policies?: SdkWorkPageInfo;
  roleBindings?: SdkWorkPageInfo;
  rolePermissions?: Readonly<Record<string, SdkWorkPageInfo | undefined>>;
  roles?: SdkWorkPageInfo;
}

export interface SdkworkIamPermissionState {
  lastPrincipalId?: string;
  listPageInfo?: SdkworkIamPermissionListPageInfo;
  permissionScope: readonly string[];
  permissions: readonly SdkworkIamPermission[];
  policies: readonly SdkworkIamPolicy[];
  roleBindings: readonly SdkworkIamRoleBinding[];
  rolePermissions: Readonly<Record<string, readonly SdkworkIamPermission[]>>;
  roles: readonly SdkworkIamRole[];
  standardRoleCodes: readonly string[];
  status: "idle" | "loading" | "ready" | "error";
  userSurface: IamUserSurface;
}

export interface CreateSdkworkIamPermissionControllerInput {
  permissionScope?: readonly string[];
  service: SdkworkIamService;
  standardRoleCodes?: readonly string[];
  userSurface?: IamUserSurface;
}

export interface SdkworkIamPermissionController {
  assignRoleBinding(body: SdkworkIamRoleBindingDraft | Record<string, unknown>): Promise<SdkworkIamRoleBinding>;
  assignRolePermission(roleId: string, permissionId: string): Promise<unknown>;
  can(hint: string | SdkworkAuthorizationHint): boolean;
  canAccessBackend(): boolean;
  createPermission(body: SdkworkIamPermissionDraft): Promise<SdkworkIamPermission>;
  createPolicy(body: SdkworkIamPolicyDraft): Promise<SdkworkIamPolicy>;
  createRole(body: SdkworkIamRoleDraft): Promise<SdkworkIamRole>;
  deletePermission(permissionId: string): Promise<void>;
  deletePolicy(policyId: string): Promise<void>;
  deleteRole(roleId: string): Promise<void>;
  getState(): SdkworkIamPermissionState;
  hasRole(roleCode: SdkworkStandardRoleCode | string): boolean;
  isOrganizationMember(): boolean;
  listPermissions(params?: Record<string, unknown>): Promise<readonly SdkworkIamPermission[]>;
  listPolicies(params?: Record<string, unknown>): Promise<readonly SdkworkIamPolicy[]>;
  listRoleBindings(params?: Record<string, unknown>): Promise<readonly SdkworkIamRoleBinding[]>;
  listRolePermissions(roleId: string, params?: Record<string, unknown>): Promise<readonly SdkworkIamPermission[]>;
  listRoles(params?: Record<string, unknown>): Promise<readonly SdkworkIamRole[]>;
  loadMorePermissions(): Promise<readonly SdkworkIamPermission[]>;
  loadMorePolicies(): Promise<readonly SdkworkIamPolicy[]>;
  loadMoreRoleBindings(): Promise<readonly SdkworkIamRoleBinding[]>;
  loadMoreRolePermissions(roleId: string): Promise<readonly SdkworkIamPermission[]>;
  loadMoreRoles(): Promise<readonly SdkworkIamRole[]>;
  revokeRoleBinding(roleBindingId: string): Promise<unknown>;
  revokeRolePermission(roleId: string, permissionId: string): Promise<unknown>;
  updatePermission(permissionId: string, body: Partial<SdkworkIamPermissionDraft>): Promise<SdkworkIamPermission>;
  updatePolicy(policyId: string, body: Partial<SdkworkIamPolicyDraft>): Promise<SdkworkIamPolicy>;
  updateRole(roleId: string, body: Partial<SdkworkIamRoleDraft>): Promise<SdkworkIamRole>;
}

/** Capability gates for the roles administration workspace. */
export interface SdkworkIamRoleAdminPermissions {
  roleBindings: {
    create: boolean;
    delete: boolean;
  };
  rolePermissions: {
    create: boolean;
    delete: boolean;
  };
  roles: {
    create: boolean;
    delete: boolean;
    update: boolean;
  };
}

/** Capability gates for the permissions administration workspace. */
export interface SdkworkIamPermissionAdminPermissions {
  permissions: {
    create: boolean;
    delete: boolean;
    update: boolean;
  };
}

/** Capability gates for the policies administration workspace. */
export interface SdkworkIamPolicyAdminPermissions {
  policies: {
    create: boolean;
    delete: boolean;
    update: boolean;
  };
}

/** Capability gates for the authorization administration workspace. */
export interface SdkworkIamAuthorizationAdminPermissions {
  roleBindings: {
    create: boolean;
    delete: boolean;
  };
}

/** Shared copy surface for the role binding creation drawer. */
export interface SdkworkIamRoleBindingDrawerCopy {
  cancel: string;
  createDescription: string;
  createTitle: string;
  effect: string;
  effects: { allow: string; deny: string };
  principalId: string;
  principalKind: string;
  principalKinds: { group: string; organizationMembership: string; serviceAccount: string; user: string };
  role: string;
  save: string;
  scopeId: string;
  scopeKind: string;
  scopeKinds: { organization: string; tenant: string };
}

export interface SdkworkIamRoleAdminWorkspaceProps {
  controller: SdkworkIamPermissionController;
  locale?: string;
  permissions?: SdkworkIamRoleAdminPermissions;
}

export interface SdkworkIamPermissionAdminWorkspaceProps {
  controller: SdkworkIamPermissionController;
  locale?: string;
  permissions?: SdkworkIamPermissionAdminPermissions;
}

export interface SdkworkIamPolicyAdminWorkspaceProps {
  controller: SdkworkIamPermissionController;
  locale?: string;
  permissions?: SdkworkIamPolicyAdminPermissions;
}

export interface SdkworkIamAuthorizationAdminWorkspaceProps {
  controller: SdkworkIamPermissionController;
  locale?: string;
  permissions?: SdkworkIamAuthorizationAdminPermissions;
}
