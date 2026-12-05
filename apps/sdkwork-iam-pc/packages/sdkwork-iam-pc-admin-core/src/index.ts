export function listSdkworkIamPcAdminSdkInventory() {
  return [
    "@sdkwork/iam-backend-sdk",
  ] as const;
}

export const IAM_PC_ADMIN_CAPABILITY_PACKAGES = [
  "@sdkwork/iam-pc-admin-oauth",
  "@sdkwork/iam-pc-admin-tenant",
  "@sdkwork/iam-pc-admin-organization",
  "@sdkwork/iam-pc-admin-permission",
  "@sdkwork/iam-pc-admin-account-binding",
  "@sdkwork/iam-pc-admin-user",
  "@sdkwork/iam-pc-admin-audit",
] as const;

export type IamPcAdminCapabilityPackage = (typeof IAM_PC_ADMIN_CAPABILITY_PACKAGES)[number];

export interface IamPcAdminModuleRecord {
  additionalPermissionPrefixes?: readonly string[];
  capability: string;
  id: string;
  packageName: IamPcAdminCapabilityPackage;
  permissionPrefix: string;
  routeBasePath: string;
}

export function createSdkworkIamPcAdminModuleRegistry(): readonly IamPcAdminModuleRecord[] {
  return [
    {
      capability: "oauth",
      id: "iam-oauth",
      packageName: "@sdkwork/iam-pc-admin-oauth",
      permissionPrefix: "iam.oauth",
      routeBasePath: "/admin/iam/oauth",
    },
    {
      capability: "tenant",
      id: "iam-tenant",
      packageName: "@sdkwork/iam-pc-admin-tenant",
      permissionPrefix: "iam.tenants",
      routeBasePath: "/admin/iam/tenants",
    },
    {
      capability: "organization",
      id: "iam-organization",
      packageName: "@sdkwork/iam-pc-admin-organization",
      permissionPrefix: "iam.organizations",
      routeBasePath: "/admin/iam/organizations",
    },
    {
      capability: "permission",
      id: "iam-permission",
      packageName: "@sdkwork/iam-pc-admin-permission",
      permissionPrefix: "iam.permissions",
      routeBasePath: "/admin/iam/permissions",
    },
    {
      capability: "account-binding",
      id: "iam-account-binding",
      packageName: "@sdkwork/iam-pc-admin-account-binding",
      permissionPrefix: "iam.account_binding",
      routeBasePath: "/admin/iam/account-binding",
    },
    {
      capability: "user",
      id: "iam-user",
      packageName: "@sdkwork/iam-pc-admin-user",
      permissionPrefix: "iam.users",
      routeBasePath: "/admin/iam/users",
    },
    {
      additionalPermissionPrefixes: ["iam.security_events"],
      capability: "audit",
      id: "iam-audit",
      packageName: "@sdkwork/iam-pc-admin-audit",
      permissionPrefix: "iam.audit_events",
      routeBasePath: "/admin/iam/audit",
    },
  ] as const;
}

export {
  SdkworkIamListPaginationControls,
  type SdkworkIamListPaginationControlsCopy,
  type SdkworkIamListPaginationControlsProps,
} from "./components/SdkworkIamListPaginationControls.js";
export {
  CatalogPagination,
  CATALOG_PAGE_SIZE_OPTIONS,
  type CatalogPaginationCopy,
} from "./components/CatalogPagination.js";
export {
  SdkworkIamUserPickerDialog,
  type SdkworkIamUserPickerDialogProps,
} from "./components/user-picker/SdkworkIamUserPickerDialog.js";
export {
  formatUserPickerTemplate,
  type SdkworkIamUserPickerCopy,
  type SdkworkIamUserPickerCreateDraft,
  type SdkworkIamUserPickerOutcome,
  type SdkworkIamUserPickerPage,
  type SdkworkIamUserPickerQuery,
  type SdkworkIamUserPickerSelectionMode,
  type SdkworkIamUserPickerUnavailableReason,
  type SdkworkIamUserPickerUser,
} from "./components/user-picker/types.js";
