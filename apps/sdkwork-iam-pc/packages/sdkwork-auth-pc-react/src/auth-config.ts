import { resolveAuthRedirectTarget } from "./auth.ts";
import { SDKWORK_OAUTH_PROVIDER_CALLBACK_ROUTE_PATTERN } from "./oauth-app-paths.ts";
import {
  DEFAULT_BASE_PATH,
  normalizeBasePath,
  type SdkworkAuthMode,
} from "./auth-runtime-config.ts";

export {
  clearSdkworkAuthRuntimeConfig,
  DEFAULT_BASE_PATH,
  DEFAULT_SDKWORK_AUTH_DEVELOPMENT_VERIFICATION_CODE,
  DEFAULT_SDKWORK_AUTH_ACCOUNT_SCOPE_POLICY,
  DEFAULT_SDKWORK_AUTH_LEFT_RAIL_MODE,
  DEFAULT_SDKWORK_AUTH_LOGIN_METHODS,
  DEFAULT_SDKWORK_AUTH_OAUTH_PROVIDERS,
  DEFAULT_SDKWORK_AUTH_RECOVERY_METHODS,
  DEFAULT_SDKWORK_AUTH_REGISTER_METHODS,
  DEFAULT_SDKWORK_AUTH_VERIFICATION_POLICY,
  OVERSEAS_SDKWORK_AUTH_OAUTH_PROVIDERS,
  getSdkworkAuthRuntimeConfig,
  humanizeSdkworkAuthProvider,
  isConfiguredSdkworkAuthOAuthProvider,
  isSdkworkAuthLoginMethod,
  isSdkworkAuthLeftRailMode,
  isSdkworkAuthDevelopmentVerificationCodeEnabled,
  isSdkworkAuthOAuthLoginEnabled,
  isSdkworkAuthOAuthProviderRegion,
  isSdkworkAuthQrLoginEnabled,
  looksLikeEmailAddress,
  looksLikePhoneNumber,
  normalizeBasePath,
  normalizeSdkworkAuthOAuthProvider,
  normalizeSdkworkAuthThirdPartyLoginErrorMessage,
  readSdkworkIdentityErrorMessage,
  resolveSdkworkAuthDevelopmentPrefill,
  resolveSdkworkAuthAccountScopePolicy,
  resolveSdkworkAuthDevelopmentVerificationCode,
  resolveSdkworkAuthLeftRailMode,
  resolveSdkworkAuthLoginMethods,
  resolveSdkworkAuthOAuthProviderRegion,
  resolveSdkworkAuthOAuthProviders,
  resolveSdkworkAuthRecoveryMethods,
  resolveSdkworkAuthRegisterMethods,
  resolveSdkworkAuthRequiredLoginScope,
  resolveSdkworkAuthVerificationPolicy,
  resolveSdkworkRecoveryChannel,
  setSdkworkAuthRuntimeConfig,
  type SdkworkAuthDevelopmentPrefillConfig,
  type SdkworkAuthAccountScopePolicyConfig,
  type SdkworkAuthAccountType,
  type SdkworkAuthLoginMethod,
  type SdkworkAuthLeftRailMode,
  type SdkworkAuthMode,
  type SdkworkAuthOAuthProviderRegion,
  type SdkworkAuthQrPanelState,
  type SdkworkAuthRecoveryMethod,
  type SdkworkAuthRegisterMethod,
  type SdkworkAuthResolvedVerificationPolicy,
  type SdkworkAuthResolvedAccountScopePolicy,
  type SdkworkAuthRuntimeConfig,
  type SdkworkAuthVerificationPolicyConfig,
} from "./auth-runtime-config.ts";

export const SDKWORK_AUTH_FLOW_QUERY_KEY = "flow";

export function resolveSdkworkAuthMode(
  pathname: string,
  basePath = DEFAULT_BASE_PATH,
): SdkworkAuthMode {
  const normalizedBasePath = normalizeBasePath(basePath);
  const registerPath = `${normalizedBasePath}/register`;
  const forgotPath = `${normalizedBasePath}/forgot-password`;

  if (pathname.startsWith(registerPath)) {
    return "register";
  }

  if (pathname.startsWith(forgotPath)) {
    return "forgot";
  }

  return "login";
}

export function resolveSdkworkAuthFlowMode(
  searchParams: URLSearchParams,
): SdkworkAuthMode | undefined {
  const flow = searchParams.get(SDKWORK_AUTH_FLOW_QUERY_KEY)?.trim().toLowerCase();

  if (flow === "register") {
    return "register";
  }

  if (flow === "forgot" || flow === "forgot-password") {
    return "forgot";
  }

  if (flow === "login") {
    return "login";
  }

  return undefined;
}

export function resolveSdkworkAuthPageMode(
  pathname: string,
  searchParams: URLSearchParams,
  basePath = DEFAULT_BASE_PATH,
): SdkworkAuthMode {
  const pathMode = resolveSdkworkAuthMode(pathname, basePath);

  if (pathMode !== "login") {
    return pathMode;
  }

  return resolveSdkworkAuthFlowMode(searchParams) ?? "login";
}

export function buildSdkworkAuthOAuthCallbackUri(
  provider: string,
  redirectTarget: string,
  options: {
    basePath?: string;
    fallbackRoute?: string;
    /**
     * Pending desktop/first-party authorization to complete after the
     * provider round-trip. Carried through the callback URL so a login that
     * started from a desktop app (Electron/Tauri) still hands the
     * authorization code back to the app.
     */
    oauthAuthorizationStateId?: string;
  } = {},
): string {
  if (typeof window === "undefined" || !window.location?.origin) {
    throw new Error("Third-party login callback URL is unavailable in the current runtime.");
  }

  const callbackPath = SDKWORK_OAUTH_PROVIDER_CALLBACK_ROUTE_PATTERN
    .replace(":provider", provider.trim());

  const resolvedRedirectTarget = resolveAuthRedirectTarget(
    redirectTarget,
    options.fallbackRoute ?? "/dashboard",
    options.basePath ?? DEFAULT_BASE_PATH,
  );
  const callbackUrl = new URL(callbackPath, window.location.origin);

  if (resolvedRedirectTarget !== (options.fallbackRoute ?? "/dashboard")) {
    callbackUrl.searchParams.set("redirect", resolvedRedirectTarget);
  }
  const oauthAuthorizationStateId = options.oauthAuthorizationStateId?.trim();
  if (oauthAuthorizationStateId) {
    callbackUrl.searchParams.set("oauthAuthorizationStateId", oauthAuthorizationStateId);
  }

  return callbackUrl.toString();
}
