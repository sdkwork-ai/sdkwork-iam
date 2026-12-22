import "./styles/iam-h5-auth-surface.css";

export {
  IAM_H5_AUTH_ROUTES,
} from "./types/auth-h5-types";
export * from "./types/auth-h5-types";
export {
  blockWechatAutoAuthorization,
  buildScanLoginOAuthState,
  clearOAuthFlowContext,
  clearScanLoginUrlContext,
  clearWechatAutoAuthorizationBlock,
  createSdkworkIamH5AuthController,
  isWechatAutoAuthorizationBlocked,
  readOAuthFlowContext,
  readScanLoginPollSecretFromOAuthState,
  readScanLoginProviderFromOAuthState,
  readScanLoginScanTokenFromOAuthState,
  readScanLoginSessionKeyFromOAuthState,
  resolveScanLoginContext,
  resolveSdkworkIamH5VerifyType,
  storeOAuthFlowContext,
} from "./services/auth-h5-controller";
export {
  SDKWORK_IAM_H5_AUTH_I18N_CATALOG,
  SDKWORK_IAM_H5_AUTH_I18N_NAMESPACE,
  assertSdkworkIamH5AuthI18nCatalogParity,
  createSdkworkIamH5AuthMessages,
  normalizeSdkworkIamH5AuthLocale,
  useSdkworkIamH5AuthMessages,
} from "./i18n";
export type {
  SdkworkIamH5AuthLocale,
  SdkworkIamH5AuthMessages,
} from "./i18n";
export { SdkworkIamH5AuthFooter } from "./components/AuthFooter";
export { SdkworkIamH5AuthFormFields } from "./components/AuthFormFields";
export { SdkworkIamH5AuthHeader } from "./components/AuthHeader";
export { SdkworkIamH5AuthModeLinks } from "./components/AuthModeLinks";
export { SdkworkIamH5AuthPrimaryButton } from "./components/AuthPrimaryButton";
export { SdkworkIamH5AuthTermsModal } from "./components/TermsModal";
export { SdkworkIamH5AuthThirdPartyLogin } from "./components/ThirdPartyLogin";
export { SdkworkIamH5AuthLoginContextSelectionScreen } from "./pages/AuthLoginContextSelectionScreen";
export { SdkworkIamH5AuthLoginBindingScreen } from "./pages/AuthLoginBindingScreen";
export { SdkworkIamH5AuthLoginScreen } from "./pages/AuthLoginScreen";
export type { SdkworkIamH5AuthLoginScreenProps } from "./pages/AuthLoginScreen";
export {
  SdkworkIamH5AuthPersonalLoginScreen,
  SdkworkIamH5AuthPersonalRegisterScreen,
  SdkworkIamH5AuthRecoveryScreen,
  type SdkworkIamH5AuthPersonalLoginScreenProps,
  type SdkworkIamH5AuthPersonalRegisterScreenProps,
  type SdkworkIamH5AuthRecoveryScreenProps,
} from "./channels/personal";
export {
  SdkworkIamH5AuthEnterpriseLoginScreen,
  SdkworkIamH5AuthEnterpriseRegisterScreen,
  type SdkworkIamH5AuthEnterpriseLoginScreenProps,
  type SdkworkIamH5AuthEnterpriseRegisterScreenProps,
} from "./channels/enterprise";
export { SdkworkIamH5AuthLoginSurface } from "./pages/AuthLoginSurface";
export type { SdkworkIamH5AuthLoginSurfaceProps } from "./pages/AuthLoginSurface";
export {
  SdkworkIamH5AuthContextSelectionSurface,
  type SdkworkIamH5AuthContextSelectionSurfaceProps,
} from "./pages/AuthLoginSurface";
export { SdkworkIamH5AuthCallbackSurface } from "./pages/AuthCallbackSurface";
export type { SdkworkIamH5AuthCallbackSurfaceProps } from "./pages/AuthCallbackSurface";
export { SdkworkIamH5AuthOAuthCallbackScreen } from "./pages/AuthOAuthCallbackScreen";
export { SdkworkIamH5AuthOAuthContactBindingScreen } from "./pages/AuthOAuthContactBindingScreen";
export { SdkworkIamH5AuthRoutes } from "./pages/AuthH5Routes";
export type { SdkworkIamH5AuthRoutesProps } from "./pages/AuthH5Routes";
export { isSdkworkMobileAuthViewport } from "./utils/viewport";
export type { SdkworkMobileAuthViewportEnvironment } from "./utils/viewport";
export * from './routes/route-contribution.js';
export * from './services/auth-service.js';
