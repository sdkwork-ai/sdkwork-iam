export {
  canAccessBackendApi,
  hasPermissionInScope,
  permissionMatches,
  resolveIamBackendOperationPermission,
  SDKWORK_STANDARD_ROLE_CODES,
  type IamUserSurface,
  type SdkworkStandardRoleCode,
} from "@sdkwork/iam-contracts";
export * from "./types/permission-admin-types";
export { createSdkworkIamPermissionController } from "./services/permission-admin-controller";
export { SdkworkIamAuthorizationAdminWorkspace } from "./pages/AuthorizationAdminWorkspace";
export { SdkworkIamPermissionAdminWorkspace } from "./pages/PermissionAdminWorkspace";
export { SdkworkIamPolicyAdminWorkspace } from "./pages/PolicyAdminWorkspace";
export { SdkworkIamRoleAdminWorkspace } from "./pages/RoleAdminWorkspace";
export {
  SdkworkIamTemplateCatalogWorkspace,
  type IamDepartmentTemplate,
  type IamDepartmentTemplateNode,
  type IamRoleTemplate,
  type IamRoleTemplateItem,
  type SdkworkIamTemplateCatalogWorkspaceProps,
} from "./pages/TemplateCatalogWorkspace";
export { IAM_PC_ADMIN_PERMISSION_ROUTES } from "./routes/permission-admin-routes";
export {
  RequireBackendAccess,
  RequireOrganizationMember,
  RequirePermission,
  SdkworkIamPermissionProvider,
  useSdkworkIamPermissionController,
  type RequireBackendAccessProps,
  type RequireOrganizationMemberProps,
  type RequirePermissionProps,
  type SdkworkIamPermissionProviderProps,
} from "./components/guards";
