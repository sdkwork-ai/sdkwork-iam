export * from "./types/oauth-admin-types";
export type {
  OfficialAccountsAgentDirectory,
  OfficialAccountsMessageAutomation,
} from "@sdkwork/iam-pc-official-accounts";
export { createSdkworkIamOauthAdminController } from "./services/oauth-admin-controller";
export { SdkworkIamOauthAdminSettings } from "./pages/OauthAdminSettings";
export { SdkworkIamOauthAdminWorkspace } from "./pages/OauthAdminWorkspace";
export { SdkworkIamOauthProviderConnectionsPage } from "./pages/OauthProviderConnectionsPage";
export { SdkworkIamOauthRelyingPartyPage } from "./pages/OauthRelyingPartyPage";
export { SdkworkIamOauthMiniProgramAccountsPage } from "./pages/OauthMiniProgramAccountsPage";
export { OauthOperatorPlatformsPage as SdkworkIamOauthOperatorPlatformsPage } from "./pages/oauth-extended-pages";
export { OauthAuthorizedAccountsPage as SdkworkIamOauthAuthorizedAccountsPage } from "./pages/oauth-extended-pages";
export { SdkworkIamOauthOfficialAccountsPage } from "./pages/OauthOfficialAccountsPage";
export { SdkworkIamOauthOfficialAccountCustomMenuPage } from "./pages/OauthOfficialAccountCustomMenuPage";
export { SdkworkIamOauthScanLoginSettingsPage } from "./pages/OauthScanLoginSettingsPage";
export { SdkworkIamOauthLoginFollowQrPage } from "./pages/OauthLoginFollowQrPage";
export * from "./i18n";
export { IAM_PC_ADMIN_OAUTH_ROUTES } from "./routes/oauth-admin-routes";
