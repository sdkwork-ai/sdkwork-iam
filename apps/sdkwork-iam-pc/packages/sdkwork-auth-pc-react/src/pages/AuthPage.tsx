import {
  startTransition,
  type ComponentType,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactElement,
  type ReactNode,
} from "react";
import * as QRCode from "qrcode";
import {
  KeyRound,
  Mail,
  MonitorSmartphone,
  ShieldCheck,
  Smartphone,
  Sparkles,
  TriangleAlert,
  UserPlus,
} from "lucide-react";
import {
  createSdkworkAuthPageRouting,
  createSdkworkAuthPageRoutingNavigate,
  type SdkworkAuthPageRouting,
} from "../auth-page-routing.ts";
import {
  Navigate,
  useLocation,
  useNavigate,
  useParams,
  useSearchParams,
} from "react-router-dom";
import {
  SdkworkToaster,
  sdkToast,
} from "@sdkwork/ui-pc-react";
import {
  resolveSdkworkAuthAccountTypesForAction,
  resolveSdkworkAuthSurfacePolicy,
  type SdkworkAuthResolvedAccountScopePolicy,
} from "@sdkwork/iam-contracts";
import { defaultIfBlank } from "@sdkwork/utils";
import { getSdkworkMediaDeliveryUrl } from "@sdkwork/runtime-bootstrap";
import {
  createSdkworkAuthDarkCardStyle,
  createSdkworkAuthDarkIconWellStyle,
  mergeSdkworkAuthClassNames,
  mergeSdkworkAuthStyles,
  resolveSdkworkAuthAppearance,
  type SdkworkAuthAppearanceConfig,
  type SdkworkAuthPresentation,
} from "../auth-appearance.ts";
import {
  resolveSdkworkAuthBrandLogoUrl,
  resolveSdkworkAuthBrandName,
  type SdkworkAuthBrand,
} from "../auth-brand.ts";
import { useSdkworkAuthIntl } from "../auth-intl.tsx";
import { SdkworkAuthAccountTypeSwitch } from "../components/auth/AccountTypeSwitch.tsx";
import { readSdkworkAuthAppAuthorizeRequest } from "../auth-app-authorize.ts";
import {
  buildSdkworkAuthOAuthCallbackUri,
  getSdkworkAuthRuntimeConfig,
  isConfiguredSdkworkAuthOAuthProvider,
  isSdkworkAuthOAuthLoginEnabled,
  isSdkworkAuthQrLoginEnabled,
  looksLikeEmailAddress,
  looksLikePhoneNumber,
  normalizeSdkworkAuthThirdPartyLoginErrorMessage,
  readSdkworkIdentityErrorMessage,
  resolveSdkworkAuthAccountScopePolicy,
  resolveSdkworkAuthDevelopmentPrefill,
  resolveSdkworkAuthDevelopmentVerificationCode,
  resolveSdkworkAuthLeftRailMode,
  resolveSdkworkAuthLoginMethods,
  resolveSdkworkAuthPageMode,
  resolveSdkworkAuthOAuthProviders,
  resolveSdkworkAuthRecoveryMethods,
  resolveSdkworkAuthRegisterMethods,
  resolveSdkworkAuthRequiredLoginScope,
  resolveSdkworkAuthVerificationPolicy,
  type SdkworkAuthLoginMethod,
  type SdkworkAuthAccountType,
  type SdkworkAuthQrPanelState,
  type SdkworkAuthResolvedVerificationPolicy,
  type SdkworkAuthRuntimeConfig,
} from "../auth-config.ts";
import {
  createAuthRouteCatalog,
  buildSdkworkAuthDesktopLaunchLocation,
  buildSdkworkAuthDesktopLaunchPath,
  buildSdkworkDesktopAuthErrorRedirect,
  isSdkworkDesktopDeepLinkRedirect,
  resolveAuthRedirectTarget,
} from "../auth.ts";
import { storeSdkworkDesktopLaunchRedirect } from "../desktop-launch-handoff.ts";
import { isSdkworkOAuthHostedPath } from "../oauth-app-paths.ts";
import type { SdkworkAuthDesktopBrowserLoginBinding } from "../desktop-browser-login.ts";
import {
  buildSdkworkAuthRouteWithContext,
  resolveSdkworkAuthQrEntryCallbackEvent,
  resolveSdkworkAuthQrEntryKeyFromRoute,
  resolveSdkworkAuthRoutePath,
} from "../auth-qr-route.ts";
import {
  useSdkworkAuthController,
  useSdkworkAuthControllerState,
  type CreateSdkworkAuthControllerOptions,
  type SdkworkAuthController,
} from "../auth-controller.ts";
import {
  SdkworkAccountPasswordLoginForm,
} from "../components/auth/AccountPasswordLoginForm.tsx";
import { SdkworkAuthMethodTabs } from "../components/auth/AuthMethodTabs.tsx";
import { SdkworkEmailCodeLoginForm } from "../components/auth/EmailCodeLoginForm.tsx";
import { SdkworkForgotPasswordFlow } from "../components/auth/ForgotPasswordFlow.tsx";
import { SdkworkPhoneCodeLoginForm } from "../components/auth/PhoneCodeLoginForm.tsx";
import { SdkworkRegisterFlow } from "../components/auth/RegisterFlow.tsx";
import { SdkworkSessionBridgeLoginForm } from "../components/auth/SessionBridgeLoginForm.tsx";
import {
  SdkworkAuthAccountChoice,
  SdkworkAuthSessionCheck,
} from "../components/auth-account-choice.tsx";
import { SdkworkAuthSurfaceHeader } from "../components/auth-surface-header.tsx";
import { SdkworkAuthPageShell } from "../components/auth-page-shell.tsx";
import { SdkworkOAuthProviderGrid } from "../components/oauth-provider-grid.tsx";
import { SdkworkOrganizationSelectionPanel } from "../components/organization-selection-panel.tsx";
import { SdkworkQrLoginPanel } from "../components/qr-login-panel.tsx";
import { SdkworkAuthLoginBindingPanel } from "../components/auth/LoginBindingPanel.tsx";
import { SdkworkAuthOAuthContactBindingPanel } from "../components/auth/OAuthContactBindingPanel.tsx";
import {
  SdkworkAuthLoginBindingRequiredError,
  SdkworkAuthOAuthContactBindingRequiredError,
  SdkworkAuthOrganizationSelectionRequiredError,
  type SdkworkAuthLoginBindingChallenge,
  type SdkworkAuthLoginQrCode,
  type SdkworkAuthLoginQrCodeConfirmInput,
  type SdkworkAuthLoginQrCodeStatusResult,
  type SdkworkAuthOAuthContactChallenge,
  type SdkworkAuthOrganizationSelectionChallenge,
  type SdkworkAuthScanLoginMode,
} from "../auth-service.ts";
import {
  SdkworkAuthPageRouterContextBoundary,
  type SdkworkAuthPageRouterContextMode,
} from "./routerContextBoundary.tsx";

const QR_ACTIVE_POLL_INTERVAL_MS = 1_500;
const QR_PENDING_POLL_INTERVAL_MS = 5_000;
const QR_RETRY_POLL_INTERVAL_MS = 10_000;
const QR_SESSION_CACHE_FALLBACK_TTL_MS = 5_000;
const QR_SESSION_CACHE_EXPIRY_SAFETY_MS = 5_000;
/**
 * Longest the page withholds the login form while the stored session is
 * revalidated. A session read normally answers in well under a second, so this
 * budget only exists so a stalled endpoint cannot leave the page on the
 * session-check card.
 */
const SESSION_CHECK_BUDGET_MS = 8_000;

const SDKWORK_AUTH_CHANGE_PASSWORD_PATH = "/user/sections/security";

/**
 * Longest failure reason handed back to the desktop app. The value travels in
 * a deep-link query string, so a server message cannot be allowed to grow the
 * URL without bound.
 */
const SDKWORK_DESKTOP_AUTH_ERROR_DESCRIPTION_MAX_CHARS = 300;
const SDKWORK_DESKTOP_AUTH_ERROR_DESCRIPTION_FALLBACK =
  "The desktop authorization could not be completed. Start the login again.";

/**
 * Reads one field of the `ProblemDetail` the IAM client attaches to a failed
 * request as `.problem`. The caught value is `unknown`, so nothing below the
 * field name is trusted until it proves to be a string (or, for `code`, a
 * finite number).
 */
function readSdkworkAuthProblemField(
  error: unknown,
  field: "code" | "detail" | "title" | "traceId",
): string {
  if (!error || typeof error !== "object") {
    return "";
  }
  const problem = (error as { problem?: unknown }).problem;
  if (!problem || typeof problem !== "object") {
    return "";
  }
  const value = (problem as Record<string, unknown>)[field];
  if (typeof value === "string") {
    return value;
  }
  return typeof value === "number" && Number.isFinite(value) ? String(value) : "";
}

/**
 * Collapses a server-provided reason into one physical line for the deep-link
 * query string, and bounds its length so the desktop app always gets a
 * readable, parseable value.
 */
function toSdkworkDesktopAuthErrorDescription(value: string, fallback: string): string {
  const singleLine = value.replace(/\s+/gu, " ").trim();
  if (!singleLine) {
    return fallback;
  }
  if (singleLine.length <= SDKWORK_DESKTOP_AUTH_ERROR_DESCRIPTION_MAX_CHARS) {
    return singleLine;
  }
  return `${singleLine.slice(0, SDKWORK_DESKTOP_AUTH_ERROR_DESCRIPTION_MAX_CHARS - 1).trimEnd()}…`;
}

interface SdkworkAuthAsideHighlight {
  description: string;
  icon: ReactElement;
  key: string;
  title: string;
}

type SdkworkResolvedAuthMode = "forgot" | "login" | "register";

interface SdkworkAuthPageRenderContext {
  appearance?: SdkworkAuthAppearanceConfig;
  basePath: string;
  homePath: string;
  loginMethods: SdkworkAuthLoginMethod[];
  mode: SdkworkResolvedAuthMode;
  redirectTarget: string;
}

type SdkworkAuthQrCodePurpose = "login" | "register";

interface SdkworkAuthQrSessionCacheEntry {
  expiresAt: number;
  promise: Promise<SdkworkAuthLoginQrCode>;
}

const sdkworkAuthQrSessionCache = new WeakMap<
  SdkworkAuthController,
  Map<string, SdkworkAuthQrSessionCacheEntry>
>();

function buildSdkworkAuthQrSessionCacheKey(
  purpose: SdkworkAuthQrCodePurpose,
  reloadNonce: number,
  qrMode?: string,
): string {
  return `${purpose}:${reloadNonce}:${qrMode ?? ""}`;
}

function resolveSdkworkAuthQrSessionCacheExpiresAt(qrCode: SdkworkAuthLoginQrCode): number {
  const now = Date.now();
  const expireTime = typeof qrCode.expireTime === "number" && Number.isFinite(qrCode.expireTime)
    ? qrCode.expireTime
    : undefined;
  if (typeof expireTime === "number") {
    return Math.max(now, expireTime - QR_SESSION_CACHE_EXPIRY_SAFETY_MS);
  }

  return now + QR_SESSION_CACHE_FALLBACK_TTL_MS;
}

function readSdkworkAuthQrSessionCacheMap(
  controller: SdkworkAuthController,
): Map<string, SdkworkAuthQrSessionCacheEntry> {
  let cacheMap = sdkworkAuthQrSessionCache.get(controller);
  if (!cacheMap) {
    cacheMap = new Map<string, SdkworkAuthQrSessionCacheEntry>();
    sdkworkAuthQrSessionCache.set(controller, cacheMap);
  }

  return cacheMap;
}

function pruneSdkworkAuthQrSessionCache(
  cacheMap: Map<string, SdkworkAuthQrSessionCacheEntry>,
): void {
  const now = Date.now();
  for (const [cacheKey, cacheEntry] of cacheMap) {
    if (cacheEntry.expiresAt <= now) {
      cacheMap.delete(cacheKey);
    }
  }
}

function invalidateSdkworkAuthQrSessionCache(
  controller: SdkworkAuthController,
  purpose: SdkworkAuthQrCodePurpose,
  reloadNonce: number,
): void {
  sdkworkAuthQrSessionCache
    .get(controller)
    ?.delete(buildSdkworkAuthQrSessionCacheKey(purpose, reloadNonce));
}

function requestSdkworkAuthQrSession(
  controller: SdkworkAuthController,
  purpose: SdkworkAuthQrCodePurpose,
  reloadNonce: number,
  qrMode?: string,
): Promise<SdkworkAuthLoginQrCode> {
  const cacheMap = readSdkworkAuthQrSessionCacheMap(controller);
  pruneSdkworkAuthQrSessionCache(cacheMap);

  const cacheKey = buildSdkworkAuthQrSessionCacheKey(purpose, reloadNonce, qrMode);
  const existingEntry = cacheMap.get(cacheKey);
  const now = Date.now();
  if (existingEntry && existingEntry.expiresAt > now) {
    return existingEntry.promise;
  }

  let cacheEntry: SdkworkAuthQrSessionCacheEntry;
  const promise = Promise.resolve()
    .then(() => controller.generateLoginQrCode({ purpose, ...(qrMode ? { qrMode } : {}) }))
    .then((qrCode) => {
      cacheEntry.expiresAt = resolveSdkworkAuthQrSessionCacheExpiresAt(qrCode);
      return qrCode;
    })
    .catch((error) => {
      if (cacheMap.get(cacheKey) === cacheEntry) {
        cacheMap.delete(cacheKey);
      }
      throw error;
    });
  cacheEntry = {
    expiresAt: Number.POSITIVE_INFINITY,
    promise,
  };
  cacheMap.set(cacheKey, cacheEntry);

  return promise;
}

function isSdkworkQrPollingVisible(): boolean {
  if (typeof document === "undefined") {
    return true;
  }

  return document.visibilityState !== "hidden" && document.hidden !== true;
}

function isSdkworkQrPollingTerminalState(state: SdkworkAuthQrPanelState): boolean {
  return state === "confirmed" || state === "expired" || state === "failed";
}

function resolveSdkworkQrPollDelayMs(state: SdkworkAuthQrPanelState): number {
  if (state === "error") {
    return QR_RETRY_POLL_INTERVAL_MS;
  }

  return state === "idle" || state === "loading" || state === "pending"
    ? QR_PENDING_POLL_INTERVAL_MS
    : QR_ACTIVE_POLL_INTERVAL_MS;
}

export interface SdkworkAuthHeaderSupplementSlotProps
  extends SdkworkAuthPageRenderContext {
  badge?: string;
  description: string;
  title: string;
}

export interface SdkworkAuthLoginActionsSlotProps
  extends SdkworkAuthPageRenderContext {
  activeLoginMethod: SdkworkAuthLoginMethod;
  forgotPasswordLabel: string;
  needAccountLabel: string;
  showForgotPasswordAction: boolean;
  showRegisterAction: boolean;
  signUpLabel: string;
  navigateToForgot(): void;
  navigateToRegister(): void;
}

export interface SdkworkAuthModeFooterSlotProps
  extends SdkworkAuthPageRenderContext {
  actionLabel: string;
  helperText?: string;
  navigateToLogin(): void;
}

export interface SdkworkAuthPageSlots {
  HeaderSupplement?: ComponentType<SdkworkAuthHeaderSupplementSlotProps>;
  LoginActions?: ComponentType<SdkworkAuthLoginActionsSlotProps>;
  ModeFooter?: ComponentType<SdkworkAuthModeFooterSlotProps>;
}

export interface SdkworkAuthPageEvents {
  onLoginMethodChange?(
    method: SdkworkAuthLoginMethod,
    context: SdkworkAuthPageRenderContext,
  ): void;
  onModeChange?(mode: SdkworkResolvedAuthMode, context: SdkworkAuthPageRenderContext): void;
  onQrStateChange?(
    state: SdkworkAuthQrPanelState,
    context: SdkworkAuthPageRenderContext,
  ): void;
}

function resolveHintedAccount(
  searchParams: URLSearchParams,
  developmentPrefill?: SdkworkAuthRuntimeConfig["developmentPrefill"],
) {
  const account = (
    searchParams.get("account")
    || searchParams.get("email")
    || searchParams.get("phone")
    || ""
  ).trim();
  if (account) {
    return account;
  }

  return (
    developmentPrefill?.account?.trim()
    || developmentPrefill?.email?.trim()
    || developmentPrefill?.phone?.trim()
    || ""
  );
}

function resolveHintedEmail(
  searchParams: URLSearchParams,
  developmentPrefill?: SdkworkAuthRuntimeConfig["developmentPrefill"],
) {
  const email = (searchParams.get("email") || "").trim();
  if (looksLikeEmailAddress(email)) {
    return email;
  }

  const account = (searchParams.get("account") || "").trim();
  if (looksLikeEmailAddress(account)) {
    return account;
  }

  const fallbackEmail = (
    developmentPrefill?.email?.trim()
    || developmentPrefill?.account?.trim()
    || ""
  );
  return looksLikeEmailAddress(fallbackEmail) ? fallbackEmail : "";
}

function resolveHintedPhone(
  searchParams: URLSearchParams,
  developmentPrefill?: SdkworkAuthRuntimeConfig["developmentPrefill"],
) {
  const phone = (searchParams.get("phone") || "").trim();
  if (looksLikePhoneNumber(phone)) {
    return phone;
  }

  const account = (searchParams.get("account") || "").trim();
  if (looksLikePhoneNumber(account)) {
    return account;
  }

  const fallbackPhone = (
    developmentPrefill?.phone?.trim()
    || developmentPrefill?.account?.trim()
    || ""
  );
  return looksLikePhoneNumber(fallbackPhone) ? fallbackPhone : "";
}

function sameVerificationPolicy(
  left: SdkworkAuthResolvedVerificationPolicy,
  right: SdkworkAuthResolvedVerificationPolicy,
): boolean {
  return left.emailCodeLoginEnabled === right.emailCodeLoginEnabled
    && left.emailRegistrationVerificationRequired === right.emailRegistrationVerificationRequired
    && left.phoneCodeLoginEnabled === right.phoneCodeLoginEnabled
    && left.phoneRegistrationVerificationRequired === right.phoneRegistrationVerificationRequired
    && left.oauthLoginEnabled === right.oauthLoginEnabled;
}

/**
 * Short fallback mark for an account row that has no avatar.
 *
 * Two words read as their initials (`Bird Coder` -> `BC`); a single word keeps
 * its first two characters so CJK names still produce a readable mark.
 */
function resolveSdkworkAccountInitials(value: string): string {
  const normalized = value.trim();
  if (!normalized) {
    return "?";
  }

  const words = normalized.split(/\s+/u).filter(Boolean);
  if (words.length >= 2) {
    return words
      .slice(0, 2)
      .map((word) => Array.from(word)[0] ?? "")
      .join("")
      .toUpperCase();
  }

  return Array.from(normalized).slice(0, 2).join("").toUpperCase();
}

function SdkworkAuthAsideContent({
  appearance,
  highlights,
  mode,
}: {
  appearance?: SdkworkAuthAppearanceConfig;
  highlights: SdkworkAuthAsideHighlight[];
  mode: "forgot" | "login" | "register";
}) {
  const resolvedAppearance = resolveSdkworkAuthAppearance(appearance);

  if (highlights.length === 0) {
    return null;
  }

  return (
    <>
      <div
        className={mergeSdkworkAuthClassNames(
          "mb-6 flex h-16 w-16 items-center justify-center rounded-2xl bg-white/[0.08]",
          resolvedAppearance?.asideIconWellClassName,
        )}
        style={mergeSdkworkAuthStyles(
          createSdkworkAuthDarkIconWellStyle(),
          resolvedAppearance?.asideIconWellStyle,
        )}
      >
        {mode === "register" ? (
          <Sparkles className="h-8 w-8 text-primary-200" />
        ) : (
          <ShieldCheck className="h-8 w-8 text-primary-200" />
        )}
      </div>

      <div className="grid gap-4">
        {highlights.map((item) => (
          <div
            className={mergeSdkworkAuthClassNames(
              "rounded-3xl bg-white/[0.06] p-5",
              resolvedAppearance?.asideCardClassName,
            )}
            key={item.key}
            style={mergeSdkworkAuthStyles(
              createSdkworkAuthDarkCardStyle(),
              resolvedAppearance?.asideCardStyle,
            )}
          >
            <div className="flex items-center gap-3">
              {item.icon}
              <div className="text-sm font-semibold">{item.title}</div>
            </div>
            {item.description ? (
              <p className="mt-2 text-sm leading-6 text-zinc-300">
                {item.description}
              </p>
            ) : null}
          </div>
        ))}
      </div>
    </>
  );
}

/**
 * Default auxiliary row under the credential form.
 *
 * Registration deliberately does not live here: it is the primary secondary
 * action of the page, so the page renders one full-width entry point
 * (`SdkworkAuthRegisterCallToAction`) instead of a link tucked into a row of
 * body copy. A host that supplies its own `LoginActions` slot still receives
 * the register-related props and can render whatever it needs.
 */
function DefaultSdkworkAuthLoginActions({
  forgotPasswordLabel,
  navigateToForgot,
  showForgotPasswordAction,
}: SdkworkAuthLoginActionsSlotProps) {
  if (!showForgotPasswordAction) {
    return null;
  }

  return (
    <div className="flex justify-end text-sm">
      <button
        className="font-medium text-[var(--sdkwork-auth-muted-color)] underline-offset-4 transition-colors hover:text-primary-600 hover:underline dark:hover:text-primary-300"
        onClick={navigateToForgot}
        type="button"
      >
        {forgotPasswordLabel}
      </button>
    </div>
  );
}

/**
 * The sign-in page's registration entry point.
 *
 * A visitor who has no account is a first-class audience of the sign-in page,
 * so registration gets a full-width secondary button instead of a small link:
 * the account-type choice (personal or enterprise) is made on the registration
 * page itself, and the hint tells the visitor both channels are open. The
 * accessible name stays the plain action ("Create an account") so assistive
 * technology announces a button, not a sentence.
 */
function SdkworkAuthRegisterCallToAction({
  dividerLabel,
  label,
  navigateToRegister,
}: {
  dividerLabel?: string;
  label: string;
  navigateToRegister(): void;
}) {
  return (
    <div className="space-y-3">
      <div className="flex items-center gap-3">
        <span className="h-px flex-1 bg-[var(--sdkwork-auth-divider-color,rgba(24,24,27,0.08))]" />
        {dividerLabel ? (
          <span className="text-xs text-[var(--sdkwork-auth-muted-color)]">
            {dividerLabel}
          </span>
        ) : null}
        <span className="h-px flex-1 bg-[var(--sdkwork-auth-divider-color,rgba(24,24,27,0.08))]" />
      </div>
      <button
        className="flex h-11 w-full items-center justify-center gap-2 rounded-lg border border-[var(--sdkwork-auth-divider-color,rgba(24,24,27,0.12))] bg-transparent text-sm font-semibold text-[var(--sdkwork-auth-content-text-color)] transition-colors hover:border-primary-400 hover:bg-primary-500/[0.08] hover:text-primary-600"
        onClick={navigateToRegister}
        type="button"
      >
        <UserPlus aria-hidden="true" className="h-4 w-4" />
        {label}
      </button>
    </div>
  );
}

function DefaultSdkworkAuthModeFooter({
  actionLabel,
  helperText,
  navigateToLogin,
}: SdkworkAuthModeFooterSlotProps) {
  return (
    <div className="mt-8 text-center text-sm text-[var(--sdkwork-auth-muted-color)]">
      {helperText ? (
        <>
          {helperText}{" "}
          <button
            className="font-semibold text-primary-600 underline-offset-4 transition-colors hover:underline dark:text-primary-300"
            onClick={navigateToLogin}
            type="button"
          >
            {actionLabel}
          </button>
        </>
      ) : (
        <button
          className="font-semibold text-primary-600 underline-offset-4 transition-colors hover:underline dark:text-primary-300"
          onClick={navigateToLogin}
          type="button"
        >
          {actionLabel}
        </button>
      )}
    </div>
  );
}

export interface SdkworkAuthPageProps {
  appearance?: SdkworkAuthAppearanceConfig;
  basePath?: string;
  /**
   * Host-supplied product brand. The account-choice card names the product the
   * browser session is being signed in to, so a host that brands its auth
   * surfaces shows its own name here instead of the shared IAM identity.
   */
  brand?: SdkworkAuthBrand;
  /**
   * Host-rendered brand lockup for the surface header, so the hosted auth page
   * shows exactly the same logo and wordmark as the product's own navigation.
   * When absent the header renders `brand` with the shared IAM fallback.
   */
  brandHeader?: ReactNode;
  controller?: SdkworkAuthController;
  /**
   * Desktop (Electron/Tauri) browser-login entry. Provided by product
   * composition when the page runs inside a native host; absent on pure web
   * so the entry never renders in the browser.
   */
  desktopBrowserLogin?: SdkworkAuthDesktopBrowserLoginBinding;
  embeddedRouting?: SdkworkAuthPageRouting;
  events?: SdkworkAuthPageEvents;
  homePath?: string;
  onAuthComplete?: () => void;
  onDismiss?: () => void;
  presentation?: SdkworkAuthPresentation;
  routerContextMode?: SdkworkAuthPageRouterContextMode;
  runtimeConfig?: SdkworkAuthRuntimeConfig;
  slots?: SdkworkAuthPageSlots;
}

interface SdkworkAuthPageContentProps extends SdkworkAuthPageProps {
  routing: SdkworkAuthPageRouting;
}

function SdkworkAuthPageRouted(props: SdkworkAuthPageProps) {
  const navigate = useNavigate();
  const location = useLocation();
  const params = useParams();
  const [searchParams] = useSearchParams();
  const routing = useMemo(
    () => createSdkworkAuthPageRouting({
      location,
      navigate,
      params,
      search: location.search,
    }),
    [location, navigate, params, searchParams],
  );

  return <SdkworkAuthPageContent {...props} routing={routing} />;
}

function SdkworkAuthPageContent({
  appearance,
  basePath = "/auth",
  brand,
  brandHeader,
  controller: providedController,
  desktopBrowserLogin,
  events,
  homePath = "/dashboard",
  onAuthComplete,
  onDismiss,
  presentation = "page",
  routing,
  runtimeConfig,
  slots,
}: SdkworkAuthPageContentProps) {
  const {
    copy,
    formatLoginMethodLabel,
    formatOAuthProviderName,
  } = useSdkworkAuthIntl();
  const resolvedAppearance = resolveSdkworkAuthAppearance(appearance);
  const navigate = routing.navigate;
  const location = routing.location;
  const params = routing.params;
  const searchParams = routing.searchParams;
  const controllerOptions = useMemo<CreateSdkworkAuthControllerOptions>(() => ({}), []);
  const controller = useSdkworkAuthController(providedController, controllerOptions);
  const authState = useSdkworkAuthControllerState(controller);
  const pathMode = resolveSdkworkAuthPageMode(location.pathname, searchParams, basePath);
  const qrEntryKey = resolveSdkworkAuthQrEntryKeyFromRoute(
    params.sessionKey,
    searchParams.get("session_key"),
    location.pathname,
    basePath,
  );
  // A pending OAuth authorization is only meaningful on an OAuth hosted path.
  // The account surface (`/auth/*`) ignores both the state parameter and an
  // authorization request, so a stray link cannot turn the website's own login
  // page into an OAuth step.
  const isOAuthHostedPath = isSdkworkOAuthHostedPath(location.pathname);
  const oauthAuthorizationStateId = isOAuthHostedPath
    ? searchParams.get("oauthAuthorizationStateId")?.trim() || ""
    : "";
  // The platform's authorize entry renders this page in place for a desktop
  // request that has no IAM state yet: the state is created when the browser
  // actually signs in, so an anonymous visitor sees the login form and a
  // signed-in browser sees the account choice right away.
  const appAuthorizeRequest = useMemo(
    () => (!isOAuthHostedPath || oauthAuthorizationStateId
      ? undefined
      : readSdkworkAuthAppAuthorizeRequest(searchParams)),
    [isOAuthHostedPath, oauthAuthorizationStateId, searchParams],
  );
  const pendingAppAuthorization = Boolean(oauthAuthorizationStateId) || appAuthorizeRequest !== undefined;
  const qrPurpose = qrEntryKey ? resolveQrEntryPurpose(searchParams) : undefined;
  const mode = qrPurpose === "register"
    ? "register"
    : qrPurpose === "login"
      ? "login"
      : pathMode;
  const redirectTarget = resolveAuthRedirectTarget(searchParams.get("redirect"), homePath, basePath);
  const qrEntryCallbackMetadata = useMemo(
    () => resolveQrEntryCallbackMetadata(searchParams),
    [searchParams],
  );
  const qrEntryCallbackRequestRef = useRef<null | {
    promise: Promise<void>;
    signature: string;
  }>(null);
  const qrEntryRouteMetadata = useMemo(
    () => resolveQrEntryRouteMetadata(searchParams, qrPurpose),
    [qrPurpose, searchParams],
  );
  const loginRoutePath = createAuthRouteCatalog(basePath).find((route) => route.id === "login")?.path
    ?? resolveSdkworkAuthRoutePath(basePath, "login");
  const requiredLoginScope = resolveSdkworkAuthRequiredLoginScope(runtimeConfig?.requiredLoginScope);
  // The deployment's saved authentication settings decide which account types
  // the login and registration surfaces offer. A product that never configured
  // the policy keeps the historical behavior: no selector, and no account-type
  // field on the request (`undefined` here means "not configured", not "all
  // enabled").
  const configuredAccountScopePolicy = useMemo(
    () => (runtimeConfig?.accountScopePolicy
      ? resolveSdkworkAuthAccountScopePolicy(runtimeConfig.accountScopePolicy)
      : null),
    [runtimeConfig?.accountScopePolicy],
  );
  const [remoteAccountScopePolicy, setRemoteAccountScopePolicy] = useState<SdkworkAuthResolvedAccountScopePolicy | null>(null);
  const [accountScopePolicyStatus, setAccountScopePolicyStatus] = useState<
    "loading" | "resolved" | "fallback" | "error"
  >("loading");
  const [accountScopeRetry, setAccountScopeRetry] = useState(0);
  useEffect(() => {
    let disposed = false;
    setAccountScopePolicyStatus("loading");
    const readAccountScopePolicy = controller.getAccountScopePolicy;
    if (typeof readAccountScopePolicy !== "function") {
      setRemoteAccountScopePolicy(null);
      setAccountScopePolicyStatus("fallback");
      return () => {
        disposed = true;
      };
    }
    void (async () => {
      try {
        const nextPolicy = await readAccountScopePolicy.call(controller);
        if (disposed) {
          return;
        }
        setRemoteAccountScopePolicy(nextPolicy ?? null);
        setAccountScopePolicyStatus(nextPolicy ? "resolved" : "fallback");
      } catch {
        if (!disposed) {
          setRemoteAccountScopePolicy(null);
          setAccountScopePolicyStatus("error");
        }
      }
    })();
    return () => {
      disposed = true;
    };
  }, [accountScopeRetry, configuredAccountScopePolicy, controller]);
  const accountScopePolicy = remoteAccountScopePolicy ?? configuredAccountScopePolicy;
  const resolvedSurfacePolicy = useMemo(
    () => (accountScopePolicy ? resolveSdkworkAuthSurfacePolicy(accountScopePolicy) : null),
    [accountScopePolicy],
  );
  const loginAccountTypes = useMemo<SdkworkAuthAccountType[]>(
    () => {
      const types = resolvedSurfacePolicy
        ? resolveSdkworkAuthAccountTypesForAction(resolvedSurfacePolicy, "login")
        : [];
      return requiredLoginScope === "ORGANIZATION"
        ? types.filter((type) => type === "enterprise")
        : types;
    },
    [requiredLoginScope, resolvedSurfacePolicy],
  );
  const registerAccountTypes = useMemo<SdkworkAuthAccountType[]>(
    () => {
      const types = resolvedSurfacePolicy
        ? resolveSdkworkAuthAccountTypesForAction(resolvedSurfacePolicy, "register")
        : [];
      return requiredLoginScope === "ORGANIZATION"
        ? types.filter((type) => type === "enterprise")
        : types;
    },
    [requiredLoginScope, resolvedSurfacePolicy],
  );
  const accountScopeUnavailable = (accountScopePolicyStatus === "error"
      && requiredLoginScope !== "ORGANIZATION")
    || (resolvedSurfacePolicy !== null
      && (!resolvedSurfacePolicy.available
        || (requiredLoginScope === "ORGANIZATION" && loginAccountTypes.length === 0)));
  const [accountType, setAccountType] = useState<SdkworkAuthAccountType>(() => {
    if (requiredLoginScope === "ORGANIZATION") {
      return "enterprise";
    }
    const requestedAccountType = searchParams.get("accountType");
    if (requestedAccountType === "enterprise" || requestedAccountType === "personal") {
      return requestedAccountType;
    }
    return runtimeConfig?.defaultAccountType === "enterprise" ? "enterprise" : "personal";
  });
  const accountTypesForMode = mode === "register" ? registerAccountTypes : loginAccountTypes;
  useEffect(() => {
    const firstAccountType = accountTypesForMode[0];
    if (
      firstAccountType === undefined
      || accountTypesForMode.includes(accountType)
    ) {
      return;
    }
    setAccountType(firstAccountType);
  }, [accountType, accountTypesForMode]);
  // Resolve the value the forms actually submit on the first render too: a
  // deployment that offers only the enterprise channel must not post a personal
  // request just because the state update lands after paint.
  const effectiveAccountType = accountTypesForMode.includes(accountType)
    ? accountType
    : (accountTypesForMode[0] ?? accountType);
  // The wire field is sent only when it can change the outcome:
  // - login: when the deployment offers a choice, or when this surface
  //   requires an organization session, because an implicit login resolves
  //   to a personal session whenever both channels are open server-side;
  // - registration: also when enterprise is the only channel, because the
  //   server's default registration is personal.
  const includeLoginAccountType = requiredLoginScope === "ORGANIZATION"
    || loginAccountTypes.length > 1
    || accountScopePolicy !== null;
  const includeRegisterAccountType = registerAccountTypes.length > 1
    || registerAccountTypes[0] === "enterprise"
    || requiredLoginScope === "ORGANIZATION"
    || accountScopePolicy !== null;
  // An explicit account type exists when the deployment configured the
  // policy, or when this surface requires an organization session. A product
  // with neither keeps the historical behavior, including the login-context
  // picker.
  const explicitAccountType = requiredLoginScope === "ORGANIZATION"
    ? "enterprise"
    : (accountScopePolicy ? effectiveAccountType : undefined);
  const loginAccountType = requiredLoginScope === "ORGANIZATION"
    ? "enterprise"
    : effectiveAccountType;
  // The account type already tells personal and enterprise apart, so the
  // organization step is an enterprise-only step: it must not offer the
  // personal option (or the tenant-administration shortcut) back to the user.
  const enterpriseSelectionOnly = requiredLoginScope === "ORGANIZATION"
    || explicitAccountType === "enterprise";
  const organizationSelectionCopy = enterpriseSelectionOnly
    ? {
        ...copy.organizationSelection,
        administration: undefined,
        description: copy.organizationSelection.organizationDescription,
        title: copy.organizationSelection.organizationTitle,
      }
    : {
        ...copy.organizationSelection,
        administration: {
          description: copy.organizationSelection.administrationDescription,
          label: copy.organizationSelection.administrationLabel,
        },
      };
  const hasExplicitVerificationPolicy = runtimeConfig?.verificationPolicy !== undefined;
  const configuredVerificationPolicy = useMemo(
    () => resolveSdkworkAuthVerificationPolicy(runtimeConfig?.verificationPolicy),
    [runtimeConfig?.verificationPolicy],
  );
  const [remoteVerificationPolicy, setRemoteVerificationPolicy] = useState<SdkworkAuthResolvedVerificationPolicy | null>(null);
  const [remoteOauthProviders, setRemoteOauthProviders] = useState<string[] | null>(null);
  const verificationPolicy = remoteVerificationPolicy ?? configuredVerificationPolicy;
  const sessionBridgeToken = resolveSessionBridgeToken(searchParams);
  const loginMethods = resolveSdkworkAuthLoginMethods(runtimeConfig?.loginMethods, verificationPolicy);
  const activeLoginMethods = qrEntryKey && mode === "login"
    ? (["password"] satisfies SdkworkAuthLoginMethod[])
    : sessionBridgeToken
      ? loginMethods
      : loginMethods.filter((method) => method !== "sessionBridge");
  const activeLoginMethodsKey = activeLoginMethods.join(",");
  const visibleLoginMethods = activeLoginMethods.filter((method) => method !== "sessionBridge");
  const registerMethods = resolveSdkworkAuthRegisterMethods(runtimeConfig?.registerMethods);
  const recoveryMethods = resolveSdkworkAuthRecoveryMethods(runtimeConfig?.recoveryMethods);
  const developmentPrefill = resolveSdkworkAuthDevelopmentPrefill(
    runtimeConfig?.developmentPrefill,
  );
  const developmentVerificationCode = resolveSdkworkAuthDevelopmentVerificationCode(
    runtimeConfig?.developmentPrefill ?? developmentPrefill,
  );
  const hintedAccount = resolveHintedAccount(searchParams, developmentPrefill);
  const hintedEmail = resolveHintedEmail(searchParams, developmentPrefill);
  const hintedPhone = resolveHintedPhone(searchParams, developmentPrefill);
  const hintedPassword = developmentPrefill?.password || "";
  const oauthLoginEnabled = !qrEntryKey && isSdkworkAuthOAuthLoginEnabled(
    runtimeConfig?.oauthLoginEnabled,
    verificationPolicy,
  );
  const configuredOauthProviders = useMemo(
    () => resolveSdkworkAuthOAuthProviders(
      runtimeConfig?.oauthProviders,
      runtimeConfig?.oauthProviderRegion,
    ),
    [runtimeConfig?.oauthProviderRegion, runtimeConfig?.oauthProviders],
  );
  const oauthProviders = useMemo(() => {
    if (!oauthLoginEnabled) {
      return [];
    }

    const apiProviders = remoteOauthProviders ?? [];
    if (apiProviders.length > 0) {
      if (configuredOauthProviders.length > 0) {
        return apiProviders.filter((provider) => configuredOauthProviders.includes(provider));
      }

      return apiProviders;
    }

    return configuredOauthProviders;
  }, [configuredOauthProviders, oauthLoginEnabled, remoteOauthProviders]);
  const oauthProviderSummary = oauthProviders.map((provider) => formatOAuthProviderName(provider)).join(" / ");
  const leftRailMode = resolveSdkworkAuthLeftRailMode(runtimeConfig?.leftRailMode);
  const runtimeAuthConfig = getSdkworkAuthRuntimeConfig();
  const explicitQrRailSetting = typeof runtimeConfig?.qrLoginEnabled === "boolean"
    ? runtimeConfig.qrLoginEnabled
    : typeof runtimeAuthConfig?.qrLoginEnabled === "boolean"
      ? runtimeAuthConfig.qrLoginEnabled
      : undefined;
  const qrPanelEnabled = isSdkworkAuthQrLoginEnabled(runtimeConfig?.qrLoginEnabled);
  const canRenderDesktopQrRail = !qrEntryKey && (mode === "login" || mode === "register");
  const staticQrRailEnabled = !canRenderDesktopQrRail
    ? false
    : typeof explicitQrRailSetting === "boolean"
      ? explicitQrRailSetting
      : leftRailMode === "highlights-only"
        ? false
        : leftRailMode === "qr-only"
          ? true
          : qrPanelEnabled;
  const [loginMethod, setLoginMethod] = useState<SdkworkAuthLoginMethod>("password");
  const [activeOAuthProvider, setActiveOAuthProvider] = useState<string | null>(null);
  const [ssoStartError, setSsoStartError] = useState<string>();
  const ssoStartAttemptedRef = useRef(false);
  const [qrCode, setQrCode] = useState<SdkworkAuthLoginQrCode | null>(null);
  const [qrState, setQrState] = useState<SdkworkAuthQrPanelState>("idle");
  const [qrImageSrc, setQrImageSrc] = useState("");
  const [qrErrorMessage, setQrErrorMessage] = useState("");
  const [qrEntryErrorMessage, setQrEntryErrorMessage] = useState("");
  const [qrEntryErrorIsBlocking, setQrEntryErrorIsBlocking] = useState(false);
  const [qrReloadNonce, setQrReloadNonce] = useState(0);
  const [scanLoginModes, setScanLoginModes] = useState<SdkworkAuthScanLoginMode[]>([]);
  const [activeScanModeIndex, setActiveScanModeIndex] = useState(0);
  // The tenant scan-login configuration decides whether the QR rail may
  // render at all. Until the app API answers, the page keeps the non-QR rail
  // so an administrator's "scan login off" switch never flashes a QR code.
  const [scanLoginConfigStatus, setScanLoginConfigStatus] = useState<
    "loading" | "ready" | "unavailable"
  >("loading");
  const shouldRenderQrRail = staticQrRailEnabled
    && (scanLoginConfigStatus === "unavailable"
      || (scanLoginConfigStatus === "ready" && scanLoginModes.length > 0));
  const qrPollSecretRef = useRef("");
  const [organizationSelectionChallenge, setOrganizationSelectionChallenge] =
    useState<SdkworkAuthOrganizationSelectionChallenge | null>(null);
  const [loginBindingChallenge, setLoginBindingChallenge] =
    useState<SdkworkAuthLoginBindingChallenge | null>(null);
  const [oauthContactChallenge, setOAuthContactChallenge] =
    useState<SdkworkAuthOAuthContactChallenge | null>(null);
  const [organizationSelectionErrorMessage, setOrganizationSelectionErrorMessage] = useState("");
  const [selectingPersonalLogin, setSelectingPersonalLogin] = useState(false);
  const [selectedOrganizationId, setSelectedOrganizationId] = useState("");
  // Synchronous re-entry guard: the single-use continuation token is
  // consumed by the first selection request, so a second submit in the
  // same tick (before React state flushes) would race it and surface a
  // spurious "invalid or expired login continuation" after success.
  const selectionInFlightRef = useRef(false);
  // Bumped whenever the credential form replaces the login-context step, so the
  // inline panel moves focus back into the form the operator was typing in.
  const [loginContextSelectionFocusKey, setLoginContextSelectionFocusKey] = useState(0);

  const isQrEntryBlockingError = (error: unknown) => {
    const message = readSdkworkIdentityErrorMessage(error, "");
    return /invalid or expired (?:qr login code|oauth device authorization)/i.test(message)
      || /iam_oauth_device_authorization_not_found/i.test(message)
      || message === copy.qr.entryUnavailable;
  };

  const readQrEntryErrorMessage = (error: unknown) => {
    const message = readSdkworkIdentityErrorMessage(error, copy.qr.entryUnavailable, {
      organizationLoginRequired: copy.service.organizationLoginRequired,
    });
    return /invalid or expired (?:qr login code|oauth device authorization)/i.test(message)
      || /iam_oauth_device_authorization_not_found/i.test(message)
      ? copy.qr.entryUnavailable
      : message;
  };

  const clearQrEntryError = () => {
    setQrEntryErrorMessage("");
    setQrEntryErrorIsBlocking(false);
  };

  const setQrEntryError = (error: unknown) => {
    setQrEntryErrorMessage(readQrEntryErrorMessage(error));
    setQrEntryErrorIsBlocking(isQrEntryBlockingError(error));
  };

  const sendQrEntryCallback = useCallback((event: "bindRequired" | "passwordRequired" | "scanned") => {
    if (!qrEntryKey) {
      return Promise.resolve();
    }
    const payload = {
      ...qrEntryCallbackMetadata,
      event,
      sessionKey: qrEntryKey,
    };
    const signature = JSON.stringify(payload);
    if (qrEntryCallbackRequestRef.current?.signature === signature) {
      return qrEntryCallbackRequestRef.current.promise;
    }
    const request = {
      promise: Promise.resolve(),
      signature,
    };
    const promise = Promise.resolve()
      .then(() => controller.callbackLoginQrCode(payload))
      .then(() => undefined)
      .catch((error) => {
        if (qrEntryCallbackRequestRef.current === request) {
          qrEntryCallbackRequestRef.current = null;
        }
        throw error;
      });
    request.promise = promise;
    qrEntryCallbackRequestRef.current = request;
    return promise;
  }, [controller, qrEntryCallbackMetadata, qrEntryKey]);

  const ensureQrEntryCanContinue = async () => {
    if (!qrEntryKey) {
      return;
    }

    if (qrEntryErrorMessage && qrEntryErrorIsBlocking) {
      throw new Error(qrEntryErrorMessage);
    }

    try {
      await sendQrEntryCallback(resolveSdkworkAuthQrEntryCallbackEvent(mode));
      clearQrEntryError();
    } catch (error) {
      setQrEntryError(error);
      throw error;
    }
  };

  const completeQrEntryWithPassword = useCallback((
    event: "bindRequired" | "passwordRequired",
    payload: Omit<SdkworkAuthLoginQrCodeConfirmInput, "sessionKey">,
  ) => {
    if (!qrEntryKey) {
      return Promise.resolve(undefined);
    }

    const confirmSessionKey = qrEntryKey;
    return (async () => {
      await sendQrEntryCallback(event);
      return controller.confirmLoginQrCode({
        ...payload,
        ...(includeLoginAccountType ? { accountType: loginAccountType } : {}),
        ...(qrEntryCallbackMetadata.pollSecret ? { pollSecret: qrEntryCallbackMetadata.pollSecret } : {}),
        ...(qrEntryCallbackMetadata.scanToken ? { scanToken: qrEntryCallbackMetadata.scanToken } : {}),
        sessionKey: confirmSessionKey,
      });
    })();
  }, [controller, includeLoginAccountType, loginAccountType, qrEntryCallbackMetadata, qrEntryKey, sendQrEntryCallback]);

  /**
   * The pending state the completion call posts to.
   *
   * The platform's authorize entry shows this page before any state exists, so
   * the state is created here at the moment the browser actually authorizes:
   * right before completion, and before a third-provider round-trip (the
   * callback needs the id on its URL).
   */
  const ensureOAuthAuthorizationState = async (): Promise<string> => {
    if (oauthAuthorizationStateId) {
      return oauthAuthorizationStateId;
    }
    if (!appAuthorizeRequest) {
      throw new Error("No pending app authorization on this page.");
    }
    return controller.createOAuthAuthorizationState(appAuthorizeRequest);
  };

  const completeAuthFlow = async () => {
    if (controller.getState().session?.mustChangePassword) {
      finalizeAuthenticatedRedirect();
      return;
    }

    if (pendingAppAuthorization) {
      let completion: Awaited<ReturnType<typeof controller.completeOAuthAuthorization>>;
      try {
        const authorizationStateId = await ensureOAuthAuthorizationState();
        completion = await controller.completeOAuthAuthorization(authorizationStateId);
      } catch (error) {
        // The desktop app is waiting on its deep link. Report a failed
        // completion through that same callback instead of leaving the app
        // waiting until its flow deadline. Only the SDKWork callback shape
        // derived from the client id is accepted, so the query string cannot
        // turn this into an open redirect.
        // The server reason, problem code, and trace id ride along so the
        // desktop error panel can show the real cause and quote the
        // correlation id; they stay wire values, never localized copy.
        const problemDetail = readSdkworkAuthProblemField(error, "detail");
        const problemTitle = readSdkworkAuthProblemField(error, "title");
        const errorRedirect = buildSdkworkDesktopAuthErrorRedirect({
          clientId: searchParams.get("client_id"),
          error: "server_error",
          errorCode: readSdkworkAuthProblemField(error, "code"),
          errorDescription: toSdkworkDesktopAuthErrorDescription(
            problemDetail.trim() ? problemDetail : problemTitle,
            SDKWORK_DESKTOP_AUTH_ERROR_DESCRIPTION_FALLBACK,
          ),
          redirectUri: searchParams.get("redirect_uri"),
          state: searchParams.get("state"),
          traceId: readSdkworkAuthProblemField(error, "traceId"),
        });
        if (errorRedirect) {
          window.location.assign(errorRedirect);
          return;
        }
        throw error;
      }
      if (isSdkworkDesktopDeepLinkRedirect(completion.redirectUrl)) {
        // The authorization was started by a desktop app: hand the code to
        // the hosted login-success page, which deep-links back into the app.
        // The deep link is stored same-origin instead of being placed in the
        // URL, so the single-use code never enters history or a Referer. A
        // browser without session storage falls back to the query form.
        const transferred = storeSdkworkDesktopLaunchRedirect(completion.redirectUrl);
        startTransition(() => {
          navigate(
            transferred
              ? buildSdkworkAuthDesktopLaunchPath()
              : buildSdkworkAuthDesktopLaunchLocation(completion.redirectUrl),
            { replace: true },
          );
        });
        return;
      }
      window.location.assign(completion.redirectUrl);
      return;
    }

    finalizeAuthenticatedRedirect();
  };

  /**
   * SSO entry replaces the whole local login surface. Starting it through the
   * same OAuth authorization call preserves the target callback, safe return
   * destination, and account-type intent; the IAM server remains the authority
   * for whether the configured SSO integration is valid.
   */
  const beginSsoRedirect = useCallback(async () => {
    setSsoStartError(undefined);
    try {
      setActiveOAuthProvider("sdkwork");
      const providerAuthorizationStateId = pendingAppAuthorization
        ? await ensureOAuthAuthorizationState()
        : "";
      const authUrl = await controller.getOAuthAuthorizationUrl({
        provider: "sdkwork",
        redirectUri: buildSdkworkAuthOAuthCallbackUri("sdkwork", redirectTarget, {
          basePath,
          fallbackRoute: homePath,
          oauthAuthorizationStateId: providerAuthorizationStateId || undefined,
        }),
        state: redirectTarget !== homePath ? redirectTarget : undefined,
      });
      try {
        if (explicitAccountType) {
          window.sessionStorage.setItem(
            "sdkwork.auth.oauthAccountType",
            explicitAccountType,
          );
        }
      } catch {
        // Storage may be unavailable; the exchange then falls back to the
        // deployment's implicit policy.
      }
      window.location.assign(authUrl);
    } catch (error) {
      setActiveOAuthProvider(null);
      setSsoStartError(
        readSdkworkIdentityErrorMessage(error, copy.service.startOAuthFailed),
      );
    }
  }, [
    basePath,
    controller,
    copy.service.startOAuthFailed,
    ensureOAuthAuthorizationState,
    explicitAccountType,
    homePath,
    pendingAppAuthorization,
    redirectTarget,
  ]);

  const loginEntryState = runtimeConfig?.loginEntry?.state;
  useEffect(() => {
    if (loginEntryState !== "SSO") {
      ssoStartAttemptedRef.current = false;
      return;
    }
    if (ssoStartAttemptedRef.current) {
      return;
    }
    ssoStartAttemptedRef.current = true;
    void beginSsoRedirect();
  }, [beginSsoRedirect, loginEntryState]);

  const finalizeAuthenticatedRedirect = () => {
    if (presentation === "modal") {
      onAuthComplete?.();
      return;
    }

    const target = controller.getState().session?.mustChangePassword
      ? SDKWORK_AUTH_CHANGE_PASSWORD_PATH
      : redirectTarget;

    startTransition(() => {
      navigate(target, { replace: true });
    });
  };

  const showOrganizationSelection = (
    challenge: SdkworkAuthOrganizationSelectionChallenge,
  ) => {
    setOAuthContactChallenge(null);
    setLoginBindingChallenge(null);
    setOrganizationSelectionChallenge(challenge);
    setOrganizationSelectionErrorMessage("");
    setSelectedOrganizationId("");
    setSelectingPersonalLogin(false);
  };

  const showLoginBinding = (challenge: SdkworkAuthLoginBindingChallenge) => {
    setOAuthContactChallenge(null);
    setOrganizationSelectionChallenge(null);
    setOrganizationSelectionErrorMessage("");
    setLoginBindingChallenge(challenge);
  };

  const showOAuthContactChallenge = (challenge: SdkworkAuthOAuthContactChallenge) => {
    setLoginBindingChallenge(null);
    setOrganizationSelectionChallenge(null);
    setOrganizationSelectionErrorMessage("");
    setOAuthContactChallenge(challenge);
  };

  const cancelLoginBinding = () => {
    setLoginBindingChallenge(null);
  };

  const cancelOAuthContactBinding = () => {
    setOAuthContactChallenge(null);
  };

  const handleLoginBindingChallenge = (error: unknown): boolean => {
    if (error instanceof SdkworkAuthLoginBindingRequiredError) {
      showLoginBinding(error.challenge);
      return true;
    }
    return false;
  };

  const handleOAuthContactChallenge = (error: unknown): boolean => {
    if (error instanceof SdkworkAuthOAuthContactBindingRequiredError) {
      showOAuthContactChallenge(error.challenge);
      return true;
    }
    return false;
  };

  /**
   * Returns from the inline login-context step to the credential form.
   *
   * The selection replaces the form in place (never a modal), so cancelling
   * restores the same login method, account and password the operator had
   * entered and the inline panel never held the page hostage.
   */
  const cancelOrganizationSelection = () => {
    if (selectedOrganizationId || selectingPersonalLogin) {
      return;
    }
    setOrganizationSelectionChallenge(null);
    setOrganizationSelectionErrorMessage("");
    setLoginContextSelectionFocusKey((current) => current + 1);
  };

  const handleOrganizationSelectionChallenge = (error: unknown): boolean => {
    if (error instanceof SdkworkAuthOrganizationSelectionRequiredError) {
      showOrganizationSelection(error.challenge);
      return true;
    }

    return false;
  };

  const runSessionFlow = async (
    operation: () => Promise<unknown>,
    requestedAccountType?: SdkworkAuthAccountType,
  ): Promise<boolean> => {
    try {
      await operation();
      await completeAuthFlow();
      return true;
    } catch (error) {
      // A login-context challenge is always presented for an explicit
      // choice (IAM_LOGIN_INTEGRATION_SPEC §5.1): even a personal login
      // must not silently auto-complete past the picker. The panel offers
      // the personal option first; completing it is an explicit click.
      if (handleOrganizationSelectionChallenge(error)) {
        return false;
      }
      if (handleLoginBindingChallenge(error)) {
        return false;
      }
      if (handleOAuthContactChallenge(error)) {
        return false;
      }
      throw error;
    }
  };

  const handleQrCompletionResult = (
    result: SdkworkAuthLoginQrCodeStatusResult | undefined,
  ): boolean => {
    if (result?.oauthContactChallenge) {
      showOAuthContactChallenge(result.oauthContactChallenge);
      return true;
    }
    if (result?.loginBindingChallenge) {
      showLoginBinding(result.loginBindingChallenge);
      return true;
    }
    if (result?.organizationSelection) {
      showOrganizationSelection(result.organizationSelection);
      return true;
    }

    return false;
  };

  const handleSelectOrganization = async (organizationId: string) => {
    if (!organizationSelectionChallenge || selectedOrganizationId || selectingPersonalLogin) {
      return;
    }

    // The challenge's organization list is the source of truth for the id. A
    // surface that renders organizations but keeps its own selection state can
    // submit an empty id, which the continuation endpoint rejects.
    const challengeOrganizationIds = organizationSelectionChallenge.organizations
      .map((organization) => organization.organizationId);
    const resolvedOrganizationId = organizationId.trim() && challengeOrganizationIds.includes(organizationId)
      ? organizationId
      : challengeOrganizationIds.length === 1
        ? challengeOrganizationIds[0] ?? ""
        : organizationId;
    if (!resolvedOrganizationId.trim()) {
      setOrganizationSelectionErrorMessage(copy.organizationSelection.errorTitle);
      return;
    }

    if (selectionInFlightRef.current) {
      return;
    }
    selectionInFlightRef.current = true;
    setSelectedOrganizationId(resolvedOrganizationId);
    setOrganizationSelectionErrorMessage("");
    try {
      await controller.selectOrganization({
        continuationToken: organizationSelectionChallenge.continuationToken,
        organizationId: resolvedOrganizationId,
      });
      setOrganizationSelectionChallenge(null);
      await completeAuthFlow();
    } catch (error) {
      setSelectedOrganizationId("");
      setOrganizationSelectionErrorMessage(
        readSdkworkIdentityErrorMessage(error, copy.common.requestFailed, {
          organizationLoginRequired: copy.service.organizationLoginRequired,
        }),
      );
    } finally {
      selectionInFlightRef.current = false;
    }
  };

  const handleSelectPersonalLogin = async () => {
    if (!organizationSelectionChallenge || selectedOrganizationId || selectingPersonalLogin) {
      return;
    }
    if (selectionInFlightRef.current) {
      return;
    }
    selectionInFlightRef.current = true;

    setSelectingPersonalLogin(true);
    setOrganizationSelectionErrorMessage("");
    try {
      await controller.selectPersonalLogin({
        continuationToken: organizationSelectionChallenge.continuationToken,
      });
      setOrganizationSelectionChallenge(null);
      await completeAuthFlow();
    } catch (error) {
      setSelectingPersonalLogin(false);
      setOrganizationSelectionErrorMessage(
        readSdkworkIdentityErrorMessage(error, copy.common.requestFailed, {
          organizationLoginRequired: copy.service.organizationLoginRequired,
        }),
      );
    } finally {
      selectionInFlightRef.current = false;
    }
  };

  // The browser may already hold a session, and the authorize endpoint sends
  // such a visitor back with an oauthAuthorizationStateId. The session is
  // revalidated asynchronously, so the page holds a neutral card while that
  // read is in flight and then renders the account choice below: the visitor
  // confirms which account the waiting authorization belongs to instead of
  // being handed a login form they do not need.
  const [bootstrapSettled, setBootstrapSettled] = useState(false);
  const [accountChoiceBusy, setAccountChoiceBusy] = useState(false);
  const [accountSwitchRequested, setAccountSwitchRequested] = useState(false);
  const [signingOut, setSigningOut] = useState(false);
  const [switcherOrganizations, setSwitcherOrganizations] = useState<
    Array<{ displayName?: string; name?: string; organizationId: string }>
  >([]);
  const [switchingContext, setSwitchingContext] = useState(false);

  useEffect(() => {
    if (!authState.isAuthenticated) {
      setSwitcherOrganizations([]);
      return;
    }
    if (typeof controller.listCurrentUserOrganizations !== "function") {
      return;
    }
    let cancelled = false;
    controller.listCurrentUserOrganizations()
      .then((organizations) => {
        if (!cancelled) {
          setSwitcherOrganizations(organizations);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setSwitcherOrganizations([]);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [authState.isAuthenticated, controller]);

  const currentOrganizationId = authState.session?.context?.organizationId ?? null;
  const switcherContextLabel = currentOrganizationId && currentOrganizationId !== "0"
    ? (switcherOrganizations.find(
        (organization) => organization.organizationId === currentOrganizationId,
      )?.displayName ?? currentOrganizationId)
    : copy.account.personalContextLabel;
  const handleSwitchContext = (target: {
    loginScope: "TENANT" | "ORGANIZATION";
    organizationId?: string;
  }): void => {
    if (switchingContext) {
      return;
    }
    setSwitchingContext(true);
    void controller.updateCurrentSession(
      target.loginScope === "TENANT"
        ? { loginScope: "TENANT" }
        : { loginScope: "ORGANIZATION", organizationId: target.organizationId },
    )
      .catch(() => {
        sdkToast.error(copy.common.requestFailed);
      })
      .finally(() => {
        setSwitchingContext(false);
      });
  };
  const switcherAccountFields = authState.isAuthenticated
    && (
      switcherOrganizations.length > 0
      || (currentOrganizationId !== null && currentOrganizationId !== "0")
    )
    ? {
        contextLabel: switcherContextLabel,
        currentContextLabel: copy.account.currentContextLabel,
        currentOrganizationId,
        organizations: switcherOrganizations,
        onSwitchContext: handleSwitchContext,
        personalContextLabel: copy.account.personalContextLabel,
        switchContextLabel: copy.account.switchContextLabel,
        switchingContext,
      }
    : {};

  const signOutFromHeader = () => {
    if (signingOut) {
      return;
    }
    setSigningOut(true);
    // The page owns the sign-out gesture here because the hosted auth surface
    // is the only thing on screen: ending the session drops the account choice
    // back to the login form, where a different account can sign in and still
    // complete the pending authorization.
    void controller.signOut()
      .catch(() => undefined)
      .finally(() => {
        setSigningOut(false);
        setAccountSwitchRequested(false);
      });
  };

  const continueWithSignedInAccount = () => {
    if (accountChoiceBusy) {
      return;
    }
    setAccountChoiceBusy(true);
    // A successful completion replaces this page; only a failure comes back
    // here, where the card re-enables the choice so a retry stays possible.
    void completeAuthFlow().catch((error: unknown) => {
      setAccountChoiceBusy(false);
      sdkToast.error(readSdkworkIdentityErrorMessage(error, copy.common.requestFailed, {
        organizationLoginRequired: copy.service.organizationLoginRequired,
      }));
    });
  };

  const [desktopBrowserLoginWaiting, setDesktopBrowserLoginWaiting] = useState(
    () => desktopBrowserLogin?.isWaiting?.() ?? false,
  );

  useEffect(() => {
    if (!desktopBrowserLogin?.subscribe) {
      setDesktopBrowserLoginWaiting(desktopBrowserLogin?.isWaiting?.() ?? false);
      return undefined;
    }
    const unsubscribe = desktopBrowserLogin.subscribe(() => {
      setDesktopBrowserLoginWaiting(desktopBrowserLogin.isWaiting?.() ?? false);
    });
    setDesktopBrowserLoginWaiting(desktopBrowserLogin.isWaiting?.() ?? false);
    return unsubscribe;
  }, [desktopBrowserLogin]);

  useEffect(() => {
    if (controller.getState().isBootstrapped) {
      setBootstrapSettled(true);
      return undefined;
    }
    let disposed = false;
    void controller.bootstrap()
      // A failed bootstrap reports through the controller's own `lastError`
      // and leaves the page anonymous; the settle flag below only stops the
      // session check from holding a browser that has nothing left to check.
      .catch(() => undefined)
      .finally(() => {
        if (!disposed) {
          setBootstrapSettled(true);
        }
      });
    return () => {
      disposed = true;
    };
  }, [controller]);

  useEffect(() => {
    if (bootstrapSettled) {
      return undefined;
    }
    // The session check holds the login form back, so it must never be able to
    // hold it forever: a stalled session endpoint releases the page onto the
    // anonymous surface after this budget. A later bootstrap answer still
    // applies, so a slow session that turns out valid moves the page on.
    const timer = setTimeout(() => { setBootstrapSettled(true) }, SESSION_CHECK_BUDGET_MS);
    return () => { clearTimeout(timer) };
  }, [bootstrapSettled]);

  useEffect(() => {
    if (!qrEntryKey) {
      return undefined;
    }

    let disposed = false;
    clearQrEntryError();

    void (async () => {
      try {
        await sendQrEntryCallback(resolveSdkworkAuthQrEntryCallbackEvent(mode));
        if (!disposed) {
          clearQrEntryError();
        }
      } catch (error) {
        if (disposed) {
          return;
        }
        setQrEntryError(error);
      }
    })();

    return () => {
      disposed = true;
    };
  }, [mode, qrEntryKey, sendQrEntryCallback]);

  useEffect(() => {
    setRemoteVerificationPolicy(null);
  }, [configuredVerificationPolicy]);

  useEffect(() => {
    let disposed = false;

    if (hasExplicitVerificationPolicy) {
      return () => {
        disposed = true;
      };
    }

    void (async () => {
      try {
        const nextPolicy = await controller.getVerificationPolicy();
        if (disposed) {
          return;
        }

        setRemoteVerificationPolicy((currentPolicy) => {
          if (currentPolicy && sameVerificationPolicy(currentPolicy, nextPolicy)) {
            return currentPolicy;
          }

          return nextPolicy;
        });
      } catch {
        if (!disposed) {
          setRemoteVerificationPolicy(null);
        }
      }
    })();

    return () => {
      disposed = true;
    };
  }, [controller, hasExplicitVerificationPolicy]);

  useEffect(() => {
    setRemoteOauthProviders(null);
  }, [oauthLoginEnabled]);

  useEffect(() => {
    let disposed = false;

    if (!oauthLoginEnabled) {
      return () => {
        disposed = true;
      };
    }

    void (async () => {
      try {
        const providers = await controller.listOAuthProviders();
        if (!disposed) {
          setRemoteOauthProviders(providers);
        }
      } catch {
        if (!disposed) {
          setRemoteOauthProviders(null);
        }
      }
    })();

    return () => {
      disposed = true;
    };
  }, [controller, oauthLoginEnabled]);

  useEffect(() => {
    if (mode !== "login") {
      return;
    }

    const requestedMethod = (searchParams.get("method") || "").trim();
    if (requestedMethod === "email" || requestedMethod === "emailCode") {
      setLoginMethod(activeLoginMethods.includes("emailCode") ? "emailCode" : activeLoginMethods[0] || "password");
      return;
    }

    if (requestedMethod === "phone" || requestedMethod === "phoneCode") {
      setLoginMethod(activeLoginMethods.includes("phoneCode") ? "phoneCode" : activeLoginMethods[0] || "password");
      return;
    }

    if (requestedMethod === "bridge" || requestedMethod === "sessionBridge") {
      setLoginMethod(activeLoginMethods.includes("sessionBridge") ? "sessionBridge" : activeLoginMethods[0] || "password");
      return;
    }

    setLoginMethod((currentMethod) => activeLoginMethods.includes(currentMethod) ? currentMethod : activeLoginMethods[0] || "password");
  }, [activeLoginMethodsKey, mode, searchParams]);

  useEffect(() => {
    if (!shouldRenderQrRail) {
      setQrCode(null);
      setQrErrorMessage("");
      setQrImageSrc("");
      setQrState("idle");
      qrPollSecretRef.current = "";
      return undefined;
    }

    let disposed = false;
    let pollTimer: ReturnType<typeof setTimeout> | null = null;
    let currentPollSessionKey = "";
    let currentPollState: SdkworkAuthQrPanelState = "idle";
    let pollInFlight = false;

    const clearPollTimer = () => {
      if (!pollTimer) {
        return;
      }

      clearTimeout(pollTimer);
      pollTimer = null;
    };

    const schedulePoll = (
      sessionKey: string,
      delayMs = resolveSdkworkQrPollDelayMs(currentPollState),
    ) => {
      if (disposed || !sessionKey || isSdkworkQrPollingTerminalState(currentPollState)) {
        clearPollTimer();
        return;
      }

      currentPollSessionKey = sessionKey;
      clearPollTimer();
      if (!isSdkworkQrPollingVisible()) {
        return;
      }

      pollTimer = setTimeout(() => {
        void pollStatus(sessionKey);
      }, delayMs);
    };

    const pollStatus = async (sessionKey: string) => {
      if (disposed || !sessionKey || pollInFlight) {
        return;
      }

      if (!isSdkworkQrPollingVisible()) {
        currentPollSessionKey = sessionKey;
        clearPollTimer();
        return;
      }

      pollInFlight = true;
      try {
        const statusResult = await controller.checkLoginQrCodeStatus(sessionKey, {
          pollSecret: qrPollSecretRef.current,
        });
        if (disposed) {
          return;
        }

        currentPollState = statusResult.status;
        setQrState(statusResult.status);

        if (statusResult.oauthContactChallenge) {
          clearPollTimer();
          showOAuthContactChallenge(statusResult.oauthContactChallenge);
          return;
        }

        if (statusResult.loginBindingChallenge) {
          clearPollTimer();
          showLoginBinding(statusResult.loginBindingChallenge);
          return;
        }

        if (statusResult.organizationSelection) {
          clearPollTimer();
          showOrganizationSelection(statusResult.organizationSelection);
          return;
        }

        if (statusResult.status === "confirmed") {
          invalidateSdkworkAuthQrSessionCache(
            controller,
            mode === "register" ? "register" : "login",
            qrReloadNonce,
          );
          if (!statusResult.session) {
            const bootstrappedState = await controller.bootstrap();
            if (disposed) {
              return;
            }
            if (!bootstrappedState.isAuthenticated) {
              setQrState("error");
              setQrErrorMessage(copy.qr.unavailable);
              clearPollTimer();
              return;
            }
          }
          clearPollTimer();
          finalizeAuthenticatedRedirect();
          return;
        }

        if (isSdkworkQrPollingTerminalState(statusResult.status)) {
          invalidateSdkworkAuthQrSessionCache(
            controller,
            mode === "register" ? "register" : "login",
            qrReloadNonce,
          );
          clearPollTimer();
          return;
        }

        schedulePoll(sessionKey, resolveSdkworkQrPollDelayMs(statusResult.status));
      } catch (error) {
        if (disposed) {
          return;
        }

        setQrErrorMessage(
          readSdkworkIdentityErrorMessage(error, copy.qr.unavailable, {
            organizationLoginRequired: copy.service.organizationLoginRequired,
          }),
        );
        schedulePoll(sessionKey, QR_RETRY_POLL_INTERVAL_MS);
      } finally {
        pollInFlight = false;
      }
    };

    const handleVisibilityChange = () => {
      if (disposed || !currentPollSessionKey || isSdkworkQrPollingTerminalState(currentPollState)) {
        return;
      }

      if (!isSdkworkQrPollingVisible()) {
        clearPollTimer();
        return;
      }

      clearPollTimer();
      void pollStatus(currentPollSessionKey);
    };

    const loadQrCode = async () => {
      setQrCode(null);
      setQrErrorMessage("");
      setQrImageSrc("");
      setQrState("loading");
      currentPollState = "loading";

      try {
        const nextQrPurpose: SdkworkAuthQrCodePurpose = mode === "register" ? "register" : "login";
        const activeScanMode = scanLoginModes[activeScanModeIndex];
        const nextQrCode = await requestSdkworkAuthQrSession(
          controller,
          nextQrPurpose,
          qrReloadNonce,
          activeScanMode?.qrMode,
        );
        if (disposed) {
          return;
        }

        const qrImageResourceSrc = getSdkworkMediaDeliveryUrl(nextQrCode.qrCode);
        let nextQrImageSrc = "";
        if (qrImageResourceSrc) {
          nextQrImageSrc = qrImageResourceSrc;
        } else if ((nextQrCode.qrContent || "").trim()) {
          nextQrImageSrc = await QRCode.toDataURL(nextQrCode.qrContent!.trim(), {
            color: {
              dark: "#111827",
              light: "#ffffff",
            },
            errorCorrectionLevel: "M",
            margin: 1,
            width: 320,
          });
        } else {
          throw new Error(copy.qr.missingPayload);
        }

        if (disposed) {
          return;
        }

        setQrCode(nextQrCode);
        qrPollSecretRef.current = defaultIfBlank(nextQrCode.pollSecret, "");
        setQrImageSrc(nextQrImageSrc);
        setQrState("pending");
        currentPollState = "pending";
        schedulePoll(nextQrCode.sessionKey);
      } catch (error) {
        if (disposed) {
          return;
        }

        setQrCode(null);
        setQrState("error");
        currentPollState = "error";
        setQrErrorMessage(
          readSdkworkIdentityErrorMessage(error, copy.qr.generateFailed, {
            organizationLoginRequired: copy.service.organizationLoginRequired,
          }),
        );
      }
    };

    document.addEventListener("visibilitychange", handleVisibilityChange);
    void loadQrCode();

    return () => {
      disposed = true;
      document.removeEventListener("visibilitychange", handleVisibilityChange);
      clearPollTimer();
    };
  }, [activeScanModeIndex, controller, copy.qr.generateFailed, copy.qr.missingPayload, copy.qr.unavailable, mode, navigate, qrReloadNonce, redirectTarget, scanLoginModes, shouldRenderQrRail]);

  // Loads the configured scan-login modes for the QR panel. The response also
  // carries the tenant master switch; an explicit "off" or an empty enabled
  // mode list hides the QR rail. A transport failure keeps the previous
  // static runtime-config behavior instead of removing a working QR surface.
  useEffect(() => {
    let disposed = false;
    void controller.listScanLoginModes()
      .then((modes) => {
        if (!disposed) {
          setScanLoginModes(modes);
          setActiveScanModeIndex(0);
          setScanLoginConfigStatus("ready");
        }
      })
      .catch(() => {
        if (!disposed) {
          setScanLoginConfigStatus("unavailable");
        }
      });
    return () => {
      disposed = true;
    };
  }, [controller]);

  const rotateScanMode = () => {
    if (scanLoginModes.length < 2) {
      return;
    }
    setQrCode(null);
    setActiveScanModeIndex((current) => (current + 1) % scanLoginModes.length);
  };

  useEffect(() => {
    events?.onModeChange?.(mode, {
      appearance,
      basePath,
      homePath,
      loginMethods: activeLoginMethods,
      mode,
      redirectTarget,
    });
  }, [activeLoginMethodsKey, appearance, basePath, events, homePath, mode, redirectTarget]);

  useEffect(() => {
    if (mode !== "login") {
      return;
    }

    events?.onLoginMethodChange?.(loginMethod, {
      appearance,
      basePath,
      homePath,
      loginMethods: activeLoginMethods,
      mode,
      redirectTarget,
    });
  }, [activeLoginMethodsKey, appearance, basePath, events, homePath, loginMethod, mode, redirectTarget]);

  useEffect(() => {
    if (!shouldRenderQrRail) {
      return;
    }

    events?.onQrStateChange?.(qrState, {
      appearance,
      basePath,
      homePath,
      loginMethods: activeLoginMethods,
      mode,
      redirectTarget,
    });
  }, [activeLoginMethodsKey, appearance, basePath, events, homePath, mode, qrState, redirectTarget, shouldRenderQrRail]);

  if (authState.isAuthenticated && !qrEntryKey && !pendingAppAuthorization) {
    const authenticatedTarget = authState.session?.mustChangePassword
      ? SDKWORK_AUTH_CHANGE_PASSWORD_PATH
      : redirectTarget;
    return <Navigate replace to={authenticatedTarget} />;
  }

  // A waiting authorization plus an existing session is a choice, not a
  // redirect: the browser user says which account the app receives. The
  // account method form is one action away for a visitor who wants to sign in
  // as somebody else, and choosing it keeps the page on the form (the
  // authorization then completes through the form's own flow).
  const showAccountChoice =
    pendingAppAuthorization
    && mode === "login"
    && !qrEntryKey
    && authState.isAuthenticated
    && !accountSwitchRequested;

  if (showAccountChoice) {
    const user = authState.user;
    const accountName =
      user?.displayName?.trim()
      || user?.username?.trim()
      || user?.email?.trim()
      || copy.accountChoice.personalAccount;
    return (
      <>
        <SdkworkToaster />
        <SdkworkAuthAccountChoice
          accountName={accountName}
          appearance={appearance}
          avatarUrl={
            getSdkworkMediaDeliveryUrl(user?.avatar)
            ?? resolveSdkworkAuthBrandLogoUrl(brand)
          }
          brandName={resolveSdkworkAuthBrandName(brand)}
          busy={accountChoiceBusy}
          copy={copy.accountChoice}
          header={(
            <SdkworkAuthSurfaceHeader
              account={{
                displayName: accountName,
                email: user?.email ?? "",
                initials: resolveSdkworkAccountInitials(user?.initials || accountName),
                menuLabel: copy.account.menuLabel,
                onSignOut: signOutFromHeader,
                signedInLabel: copy.account.signedInAs,
                signOutLabel: signingOut ? copy.account.signingOut : copy.account.signOut,
                signingOut,
                ...switcherAccountFields,
              }}
              brand={brand}
              brandNode={brandHeader}
            />
          )}
          initials={resolveSdkworkAccountInitials(user?.initials || accountName)}
          onContinue={continueWithSignedInAccount}
          onSwitchAccount={() => { setAccountSwitchRequested(true) }}
          presentation={presentation}
        />
      </>
    );
  }

  // The login form waits for the session read so an already signed-in browser
  // never sees it painted and torn away. The holding card is bounded by
  // SESSION_CHECK_BUDGET_MS, so a stalled session endpoint still releases the
  // form.
  const showSessionCheck =
    !authState.isAuthenticated
    && !authState.isBootstrapped
    && !bootstrapSettled;

  if (showSessionCheck) {
    return (
      <>
        <SdkworkToaster />
        <SdkworkAuthSessionCheck
          appearance={appearance}
          copy={copy.accountChoice}
          header={<SdkworkAuthSurfaceHeader brand={brand} brandNode={brandHeader} />}
          presentation={presentation}
        />
      </>
    );
  }

  const buildAuthRoute = (
    pathname: string,
    extraQuery: Record<string, string | null | undefined> = {},
  ) => buildSdkworkAuthRouteWithContext(pathname, {
    homePath,
    qrEntryKey,
    redirectTarget,
  }, {
    ...qrEntryRouteMetadata,
    ...(oauthAuthorizationStateId ? { oauthAuthorizationStateId } : {}),
    // A state-less app authorization survives the page's own register/forgot
    // navigation: the request has to be on the URL when the new page completes.
    ...(appAuthorizeRequest
      ? {
        client_id: appAuthorizeRequest.clientId,
        code_challenge: appAuthorizeRequest.codeChallenge,
        code_challenge_method: "S256",
        redirect_uri: appAuthorizeRequest.redirectUri,
        response_type: "code",
        scope: appAuthorizeRequest.scope,
        state: appAuthorizeRequest.state,
      }
      : {}),
    ...extraQuery,
  });

  // Registration exists only when the deployment offers at least one method
  // *and* at least one account type may self-register. With no saved policy
  // both account types are open, so the method list alone decides.
  const registrationSupported = registerMethods.length > 0
    && (!accountScopePolicy || registerAccountTypes.length > 0);
  if (mode === "register" && !registrationSupported) {
    return <Navigate replace to={buildAuthRoute(loginRoutePath)} />;
  }

  if (mode === "forgot" && recoveryMethods.length === 0) {
    return <Navigate replace to={buildAuthRoute(loginRoutePath)} />;
  }

  const showForgotPasswordAction =
    !qrEntryKey
    && recoveryMethods.length > 0
    && activeLoginMethods.includes("password")
    && loginMethod === "password";
  const showRegisterAction = !qrEntryKey && registrationSupported;
  const isPasswordOnlyLogin =
    mode === "login"
    && !qrEntryKey
    && !shouldRenderQrRail
    && activeLoginMethods.length === 1
    && activeLoginMethods[0] === "password"
    && oauthProviders.length === 0;
  const loginDescription = isPasswordOnlyLogin
    ? copy.login.passwordOnlyDescription
    : copy.login.description;
  const loginPasswordHighlight = isPasswordOnlyLogin
    ? copy.login.passwordOnlyHighlight
    : copy.login.highlights[0] || "";

  // Registration has two genuinely different outcomes — a personal account or
  // a brand-new organization workspace — so the page heading, the explanation
  // and the side rail all follow the selected account type. Personal keeps the
  // historical wording; enterprise states that a workspace is being created.
  const isEnterpriseRegistration = effectiveAccountType === "enterprise";
  const registerTitle = isEnterpriseRegistration
    ? copy.register.enterpriseTitle
    : copy.register.personalTitle;
  const registerDescription = isEnterpriseRegistration
    ? copy.register.enterpriseDescription
    : copy.register.personalDescription;

  const sideHighlights: SdkworkAuthAsideHighlight[] = mode === "register"
    ? [
        registerMethods.includes("email")
          ? {
              description: copy.register.highlights[0] || "",
              icon: <Mail className="h-5 w-5 text-primary-200" />,
              key: "register-email",
              title: copy.register.emailMethod,
            }
          : null,
        registerMethods.includes("phone")
          ? {
              description: copy.register.highlights[1] || "",
              icon: <Smartphone className="h-5 w-5 text-primary-200" />,
              key: "register-phone",
              title: copy.register.phoneMethod,
            }
          : null,
        {
          description: copy.register.highlights[2] || "",
          icon: <ShieldCheck className="h-5 w-5 text-primary-200" />,
          key: "register-password",
          title: copy.common.passwordLabel,
        },
      ].filter((item): item is SdkworkAuthAsideHighlight => Boolean(item))
    : mode === "forgot"
      ? [
          recoveryMethods.includes("email")
            ? {
                description: copy.forgot.highlights[0] || "",
                icon: <Mail className="h-5 w-5 text-primary-200" />,
                key: "reset-email",
                title: copy.forgot.emailMethod,
              }
            : null,
          recoveryMethods.includes("phone")
            ? {
                description: copy.forgot.highlights[1] || "",
                icon: <Smartphone className="h-5 w-5 text-primary-200" />,
                key: "reset-phone",
                title: copy.forgot.phoneMethod,
              }
            : null,
          {
            description: copy.forgot.highlights[2] || "",
            icon: <KeyRound className="h-5 w-5 text-primary-200" />,
            key: "reset-password",
            title: copy.common.newPasswordLabel,
          },
        ].filter((item): item is SdkworkAuthAsideHighlight => Boolean(item))
      : [
          activeLoginMethods.includes("password")
            ? {
                description: loginPasswordHighlight,
                icon: <ShieldCheck className="h-5 w-5 text-primary-200" />,
                key: "login-password",
                title: formatLoginMethodLabel("password"),
              }
            : null,
          activeLoginMethods.includes("emailCode")
            ? {
                description: copy.login.highlights[0] || "",
                icon: <Sparkles className="h-5 w-5 text-primary-200" />,
                key: "login-email",
                title: formatLoginMethodLabel("emailCode"),
              }
            : null,
          activeLoginMethods.includes("phoneCode")
            ? {
                description: copy.login.highlights[1] || "",
                icon: <KeyRound className="h-5 w-5 text-primary-200" />,
                key: "login-phone",
                title: formatLoginMethodLabel("phoneCode"),
              }
            : null,
          oauthProviders.length
            ? {
                description: oauthProviderSummary || copy.oauth.providerHintFallback,
                icon: <Sparkles className="h-5 w-5 text-primary-200" />,
                key: "login-oauth",
                title: copy.oauth.dividerLabel,
              }
            : null,
        ].filter((item): item is SdkworkAuthAsideHighlight => Boolean(item));

  const showAsideColumn = shouldRenderQrRail
    || (mode !== "login" && sideHighlights.length > 0)
    || (mode === "login" && !isPasswordOnlyLogin && sideHighlights.length > 0);

  const pageTitle = mode === "register"
    ? registerTitle
    : mode === "forgot"
      ? copy.forgot.title
      : shouldRenderQrRail
        ? copy.login.qrRailFormTitle
        : copy.login.title;
  const pageDescription = mode === "register"
    ? registerDescription
    : mode === "forgot"
      ? copy.forgot.description
      : shouldRenderQrRail
        ? copy.login.qrRailFormDescription
        : loginDescription;
  // The rail repeats the page heading for the recovery step, where the QR is
  // the only alternative path back. Registration owns its own rail copy: the
  // form heading already names the selected account type, and printing the
  // same paragraph twice on one screen reads like a layout mistake.
  const qrPanelTitle = mode === "login"
    ? undefined
    : mode === "register"
      ? copy.qr.registerTitle
      : pageTitle;
  const qrPanelDescription = mode === "login"
    ? undefined
    : mode === "register"
      ? copy.qr.registerDescription
      : pageDescription;
  const authPageContext: SdkworkAuthPageRenderContext = {
    appearance,
    basePath,
    homePath,
    loginMethods: activeLoginMethods,
    mode,
    redirectTarget,
  };
  const HeaderSupplementSlot = slots?.HeaderSupplement;
  const LoginActionsSlot = slots?.LoginActions ?? DefaultSdkworkAuthLoginActions;
  const ModeFooterSlot = slots?.ModeFooter ?? DefaultSdkworkAuthModeFooter;

  if (loginEntryState === "SSO" || loginEntryState === "UNAVAILABLE") {
    const message = ssoStartError
      ?? (loginEntryState === "UNAVAILABLE" ? copy.service.startOAuthFailed : "");
    return (
      <div
        aria-busy={message === ""}
        aria-live="polite"
        className="flex min-h-screen items-center justify-center px-6"
        data-sdkwork-auth-sso-entry={loginEntryState}
        role="status"
      >
        {message ? (
          <p className="max-w-md text-center text-sm text-[var(--sdk-color-text-secondary)]">
            {message}
          </p>
        ) : (
          <span
            aria-hidden="true"
            className="h-8 w-8 animate-spin rounded-full border-2 border-[var(--sdk-color-border-default)] border-t-[var(--sdk-color-accent-primary)]"
          />
        )}
      </div>
    );
  }

  if (accountScopeUnavailable) {
    return (
      <div
        aria-live="polite"
        className="flex min-h-screen items-center justify-center px-6"
        data-sdkwork-auth-policy-unavailable="true"
        role="alert"
      >
        <div className="max-w-md space-y-3 text-center">
          <p className="text-sm font-medium text-[var(--sdk-color-text-primary)]">
            {copy.service.loginPolicyUnavailable}
          </p>
          <p className="text-sm text-[var(--sdk-color-text-secondary)]">
            {copy.service.loginPolicyUnavailableHint}
          </p>
          <button
            className="rounded-md border border-[var(--sdk-color-border-default)] px-4 py-2 text-sm text-[var(--sdk-color-text-primary)]"
            onClick={() => setAccountScopeRetry((value) => value + 1)}
            type="button"
          >
            {copy.service.retry}
          </button>
        </div>
      </div>
    );
  }

  return (
    <>
      <SdkworkToaster />
      <SdkworkAuthPageShell
        appearance={resolvedAppearance}
        header={pendingAppAuthorization || brand || brandHeader ? (
          <SdkworkAuthSurfaceHeader
            account={pendingAppAuthorization && authState.isAuthenticated && authState.user ? {
              displayName: authState.user.displayName,
              email: authState.user.email,
              initials: resolveSdkworkAccountInitials(
                authState.user.initials || authState.user.displayName,
              ),
              menuLabel: copy.account.menuLabel,
              onSignOut: signOutFromHeader,
              signedInLabel: copy.account.signedInAs,
              signOutLabel: signingOut ? copy.account.signingOut : copy.account.signOut,
              signingOut,
              ...switcherAccountFields,
            } : undefined}
            brand={brand}
            // The always-on product lockup uses the resolved brand object so
            // its colors come from the surface tokens. The host's own
            // `brandHeader` node is a navigation component with fixed theme
            // classes; it is only reused where the page already renders the
            // host's identity (the pending application authorization step).
            brandNode={pendingAppAuthorization ? brandHeader : undefined}
          />
        ) : undefined}
        aside={shouldRenderQrRail ? (
          <div className="flex flex-col gap-3">
            <SdkworkQrLoginPanel
              appearance={resolvedAppearance}
              onRefresh={() => setQrReloadNonce((value) => value + 1)}
              panelDescription={qrPanelDescription}
              panelTitle={qrPanelTitle}
              qrCode={qrCode}
              qrErrorMessage={qrErrorMessage}
              qrImageSrc={qrImageSrc}
              qrState={qrState}
            />
            {scanLoginModes.length > 1 ? (
              <button
                className="text-center text-xs text-[var(--sdk-color-text-muted)] underline-offset-2 hover:underline"
                onClick={rotateScanMode}
                type="button"
              >
                {copy.qr.switchMode}
              </button>
            ) : null}
          </div>
        ) : (
          <SdkworkAuthAsideContent
            appearance={resolvedAppearance}
            highlights={sideHighlights}
            mode={mode}
          />
        )}
        asidePresentation={shouldRenderQrRail ? "raw" : "panel"}
        asidePosition={shouldRenderQrRail ? "right" : "left"}
        description={pageDescription}
        presentation={presentation}
        showAside={showAsideColumn}
        title={pageTitle}
      >
        {qrEntryErrorMessage ? (
          <div
            className="mb-6 flex items-start gap-3 rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm leading-6 text-rose-700"
            role="alert"
          >
            <TriangleAlert className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
            <span>{qrEntryErrorMessage}</span>
          </div>
        ) : null}

        {HeaderSupplementSlot ? (
          <HeaderSupplementSlot
            {...authPageContext}
            description={pageDescription}
            title={pageTitle}
          />
        ) : null}

        {mode === "login" ? (
          <div className="space-y-6">
            {oauthContactChallenge ? (
              <SdkworkAuthOAuthContactBindingPanel
                challenge={oauthContactChallenge}
                onAuthenticated={async (session) => {
                  setOAuthContactChallenge(null);
                  controller.applySession(session);
                  await completeAuthFlow();
                }}
                onBindingRequired={showLoginBinding}
                onCancel={cancelOAuthContactBinding}
                onOAuthContactChallenge={showOAuthContactChallenge}
                onOrganizationSelection={showOrganizationSelection}
                service={controller.service}
              />
            ) : loginBindingChallenge ? (
              <SdkworkAuthLoginBindingPanel
                challenge={loginBindingChallenge}
                oauthRedirectUri={(provider) => buildSdkworkAuthOAuthCallbackUri(provider, redirectTarget, {
                  basePath,
                  fallbackRoute: homePath,
                })}
                onAuthenticated={async (session) => {
                  setLoginBindingChallenge(null);
                  controller.applySession(session);
                  await completeAuthFlow();
                }}
                onBindingRequired={showLoginBinding}
                onCancel={cancelLoginBinding}
                onOrganizationSelection={showOrganizationSelection}
                service={controller.service}
              />
            ) : organizationSelectionChallenge ? (
              <SdkworkOrganizationSelectionPanel
                challenge={organizationSelectionChallenge}
                copy={organizationSelectionCopy}
                errorMessage={organizationSelectionErrorMessage}
                focusReturnKey={loginContextSelectionFocusKey}
                onCancel={cancelOrganizationSelection}
                onSelectOrganization={handleSelectOrganization}
                onSelectPersonal={
                  !enterpriseSelectionOnly
                    && organizationSelectionChallenge.challengeType === "LOGIN_CONTEXT_SELECTION"
                    ? handleSelectPersonalLogin
                    : undefined
                }
                offerTenantAdministration={!enterpriseSelectionOnly
                  && organizationSelectionChallenge.organizations.some(
                    (organization) => organization.membershipKind === "owner"
                      || organization.membershipKind === "admin",
                  )}
                selectedOrganizationId={selectedOrganizationId}
                selectingPersonal={selectingPersonalLogin}
              />
            ) : (
              <>
            {!qrEntryKey && loginAccountTypes.length > 1 ? (
              <SdkworkAuthAccountTypeSwitch
                accountTypes={loginAccountTypes}
                onChange={setAccountType}
                value={effectiveAccountType}
              />
            ) : null}
            {visibleLoginMethods.length > 1 ? (
              <SdkworkAuthMethodTabs
                items={visibleLoginMethods.map((item) => ({
                  icon: item === "password"
                    ? <ShieldCheck className="h-4 w-4" />
                    : item === "phoneCode"
                      ? <KeyRound className="h-4 w-4" />
                      : <Sparkles className="h-4 w-4" />,
                  label: formatLoginMethodLabel(item),
                  value: item,
                }))}
                onChange={(value) => setLoginMethod(value as SdkworkAuthLoginMethod)}
                value={visibleLoginMethods.some((method) => method === loginMethod) ? loginMethod : ""}
              />
            ) : null}

            {activeLoginMethods.includes("password") && loginMethod === "password" ? (
              <SdkworkAccountPasswordLoginForm
                initialAccount={hintedAccount}
                initialPassword={hintedPassword}
                onSubmit={async (payload) => {
                  if (qrEntryKey) {
                    try {
                      const result = await completeQrEntryWithPassword("passwordRequired", {
                        password: payload.password,
                        username: payload.account,
                      });
                      clearQrEntryError();
                      if (handleQrCompletionResult(result)) {
                        return;
                      }
                    } catch (error) {
                      setQrEntryError(error);
                      throw error;
                    }
                    startTransition(() => {
                      finalizeAuthenticatedRedirect();
                    });
                    return;
                  }

                  await ensureQrEntryCanContinue();
                  await runSessionFlow(() => controller.signIn({
                    ...(includeLoginAccountType ? { accountType: loginAccountType } : {}),
                    password: payload.password,
                    username: payload.account,
                  }), explicitAccountType);
                }}
              />
            ) : null}

            {activeLoginMethods.includes("phoneCode") && loginMethod === "phoneCode" ? (
              <SdkworkPhoneCodeLoginForm
                developmentVerificationCode={developmentVerificationCode}
                initialPhone={hintedPhone}
                onSendCode={(phone) => controller.sendVerifyCode({
                  scene: "LOGIN",
                  target: phone,
                  verifyType: "PHONE",
                })}
                onSubmit={async (payload) => {
                  await ensureQrEntryCanContinue();
                  await runSessionFlow(() => controller.signInWithPhoneCode({
                    ...(includeLoginAccountType ? { accountType: loginAccountType } : {}),
                    code: payload.code,
                    deviceType: "desktop",
                    phone: payload.phone,
                  }), explicitAccountType);
                }}
              />
            ) : null}

            {activeLoginMethods.includes("emailCode") && loginMethod === "emailCode" ? (
              <SdkworkEmailCodeLoginForm
                developmentVerificationCode={developmentVerificationCode}
                initialEmail={hintedEmail}
                onSendCode={(email) => controller.sendVerifyCode({
                  scene: "LOGIN",
                  target: email,
                  verifyType: "EMAIL",
                })}
                onSubmit={async (payload) => {
                  await ensureQrEntryCanContinue();
                  await runSessionFlow(() => controller.signInWithEmailCode({
                    ...(includeLoginAccountType ? { accountType: loginAccountType } : {}),
                    code: payload.code,
                    deviceType: "desktop",
                    email: payload.email,
                  }), explicitAccountType);
                }}
              />
            ) : null}

            {activeLoginMethods.includes("sessionBridge") && loginMethod === "sessionBridge" ? (
              <SdkworkSessionBridgeLoginForm
                bridgeToken={sessionBridgeToken}
                initialEmail={hintedEmail}
                onSubmit={async (payload) => {
                  await ensureQrEntryCanContinue();
                  await runSessionFlow(() => controller.signInWithSessionBridge({
                    ...(includeLoginAccountType ? { accountType: loginAccountType } : {}),
                    bridgeToken: payload.bridgeToken,
                    email: payload.email,
                    name: payload.name,
                  }));
                }}
              />
            ) : null}

            <LoginActionsSlot
              {...authPageContext}
              activeLoginMethod={loginMethod}
              forgotPasswordLabel={copy.login.forgotPassword}
              navigateToForgot={() => navigate(buildAuthRoute(loginRoutePath, { flow: "forgot-password" }), { replace: true })}
              navigateToRegister={() => navigate(buildAuthRoute(loginRoutePath, { flow: "register" }), { replace: true })}
              needAccountLabel={copy.login.needAccount}
              showForgotPasswordAction={showForgotPasswordAction}
              showRegisterAction={showRegisterAction}
              signUpLabel={copy.register.submit}
            />

            {showRegisterAction ? (
              <SdkworkAuthRegisterCallToAction
                dividerLabel={copy.login.needAccount}
                label={copy.login.createAccount}
                navigateToRegister={() => navigate(buildAuthRoute(loginRoutePath, { flow: "register" }), { replace: true })}
              />
            ) : null}

            {desktopBrowserLogin && mode === "login" && !qrEntryKey ? (
              desktopBrowserLoginWaiting ? (
                <div
                  className="rounded-2xl border border-zinc-200 bg-zinc-50 p-4 dark:border-zinc-800 dark:bg-zinc-950/60"
                  data-testid="sdkwork-desktop-browser-login-waiting"
                >
                  <div className="flex items-start gap-3 text-sm leading-6 text-zinc-700 dark:text-zinc-200">
                    <MonitorSmartphone className="mt-0.5 h-4 w-4 shrink-0 text-primary-500" />
                    <span role="status">{copy.desktop.browserLoginWaitingHint}</span>
                  </div>
                  {desktopBrowserLogin?.cancel ? (
                    <button
                      className="mt-3 text-sm font-medium text-[var(--sdkwork-auth-muted-color)] transition-colors hover:text-primary-300"
                      data-testid="sdkwork-desktop-browser-login-cancel"
                      onClick={() => desktopBrowserLogin.cancel?.()}
                      type="button"
                    >
                      {copy.desktop.cancelBrowserLogin}
                    </button>
                  ) : null}
                </div>
              ) : (
                <button
                  className="flex w-full items-center justify-center gap-2 rounded-xl border border-zinc-200 bg-transparent px-4 py-2.5 text-sm font-semibold text-zinc-700 transition-colors hover:border-primary-300 hover:text-primary-600 dark:border-zinc-800 dark:text-zinc-200"
                  data-testid="sdkwork-desktop-browser-login-entry"
                  onClick={() => {
                    void (async () => {
                      try {
                        await desktopBrowserLogin.begin();
                      } catch (error) {
                        sdkToast.error(
                          readSdkworkIdentityErrorMessage(error, copy.common.requestFailed, {
                            organizationLoginRequired: copy.service.organizationLoginRequired,
                          }),
                        );
                      }
                    })();
                  }}
                  type="button"
                >
                  <MonitorSmartphone className="h-4 w-4" />
                  {copy.desktop.browserLoginMethod}
                </button>
              )
            ) : null}

            {oauthLoginEnabled ? (
              <SdkworkOAuthProviderGrid
                activeProvider={activeOAuthProvider}
                appearance={resolvedAppearance}
                onSelect={(provider) => {
                  if (activeOAuthProvider) {
                    return;
                  }

                  void (async () => {
                    try {
                      if (!isConfiguredSdkworkAuthOAuthProvider(provider, oauthProviders)) {
                        throw new Error(copy.validation.oauthProviderNotConfigured);
                      }

                      setActiveOAuthProvider(provider);
                      // A desktop authorization shown before its state exists
                      // must create it first: the provider callback carries
                      // the state id so the round-trip can still complete it.
                      const providerAuthorizationStateId = pendingAppAuthorization
                        ? await ensureOAuthAuthorizationState()
                        : "";
                      const authUrl = await controller.getOAuthAuthorizationUrl({
                        provider,
                        redirectUri: buildSdkworkAuthOAuthCallbackUri(provider, redirectTarget, {
                          basePath,
                          fallbackRoute: homePath,
                          // A third-provider login during a desktop/first-party
                          // authorization must still complete the pending
                          // authorization and hand the code back to the app.
                          oauthAuthorizationStateId: providerAuthorizationStateId || undefined,
                        }),
                        state: redirectTarget !== homePath ? redirectTarget : undefined,
                      });
                      // Carry the chosen account type across the provider
                      // round trip so the callback exchange honours it.
                      try {
                        if (explicitAccountType) {
                          window.sessionStorage.setItem(
                            "sdkwork.auth.oauthAccountType",
                            explicitAccountType,
                          );
                        }
                      } catch {
                        // Storage may be unavailable; the exchange then
                        // falls back to the deployment's implicit policy.
                      }
                      window.location.assign(authUrl);
                    } catch (error) {
                      setActiveOAuthProvider(null);
                      sdkToast.error(
                        normalizeSdkworkAuthThirdPartyLoginErrorMessage(
                          readSdkworkIdentityErrorMessage(error, copy.service.startOAuthFailed, {
                            organizationLoginRequired: copy.service.organizationLoginRequired,
                          }),
                          {
                            genericProviderError: copy.service.startOAuthFailed,
                            invalidProvider: copy.validation.oauthProviderNotConfigured,
                            providerDenied: copy.callback.providerDenied,
                          },
                        ),
                      );
                    }
                  })();
                }}
                providers={oauthProviders}
              />
            ) : null}
              </>
            )}
          </div>
        ) : null}

        {mode === "register" ? (
          <>
            {oauthContactChallenge ? (
              <SdkworkAuthOAuthContactBindingPanel
                challenge={oauthContactChallenge}
                onAuthenticated={async (session) => {
                  setOAuthContactChallenge(null);
                  controller.applySession(session);
                  await completeAuthFlow();
                }}
                onBindingRequired={showLoginBinding}
                onCancel={cancelOAuthContactBinding}
                onOAuthContactChallenge={showOAuthContactChallenge}
                onOrganizationSelection={showOrganizationSelection}
                service={controller.service}
              />
            ) : loginBindingChallenge ? (
              <SdkworkAuthLoginBindingPanel
                challenge={loginBindingChallenge}
                oauthRedirectUri={(provider) => buildSdkworkAuthOAuthCallbackUri(provider, redirectTarget, {
                  basePath,
                  fallbackRoute: homePath,
                })}
                onAuthenticated={async (session) => {
                  setLoginBindingChallenge(null);
                  controller.applySession(session);
                  await completeAuthFlow();
                }}
                onBindingRequired={showLoginBinding}
                onCancel={cancelLoginBinding}
                onOrganizationSelection={showOrganizationSelection}
                service={controller.service}
              />
            ) : organizationSelectionChallenge ? (
              <SdkworkOrganizationSelectionPanel
                challenge={organizationSelectionChallenge}
                copy={organizationSelectionCopy}
                errorMessage={organizationSelectionErrorMessage}
                focusReturnKey={loginContextSelectionFocusKey}
                onCancel={cancelOrganizationSelection}
                onSelectOrganization={handleSelectOrganization}
                onSelectPersonal={
                  !enterpriseSelectionOnly
                    && organizationSelectionChallenge.challengeType === "LOGIN_CONTEXT_SELECTION"
                    ? handleSelectPersonalLogin
                    : undefined
                }
                offerTenantAdministration={!enterpriseSelectionOnly
                  && organizationSelectionChallenge.organizations.some(
                    (organization) => organization.membershipKind === "owner"
                      || organization.membershipKind === "admin",
                  )}
                selectedOrganizationId={selectedOrganizationId}
                selectingPersonal={selectingPersonalLogin}
              />
            ) : (
              <>
            <SdkworkRegisterFlow
              accountType={includeRegisterAccountType ? effectiveAccountType : undefined}
              accountTypes={registerAccountTypes}
              developmentVerificationCode={developmentVerificationCode}
              methods={registerMethods}
              onAccountTypeChange={setAccountType}
              onSendCode={(payload) => controller.sendVerifyCode({
                scene: "REGISTER",
                target: payload.target,
                verifyType: payload.method === "email" ? "EMAIL" : "PHONE",
              })}
              onSubmit={async (payload) => {
                if (qrEntryKey) {
                  try {
                    // The IAM password-completion endpoint dispatches on the
                    // stored QR purpose: a `register` session runs the normal
                    // registration policy and stores the resulting session on
                    // the QR artifact, so the waiting desktop can exchange it.
                    const result = await completeQrEntryWithPassword("bindRequired", payload);
                    clearQrEntryError();
                    if (handleQrCompletionResult(result)) {
                      return undefined;
                    }
                  } catch (error) {
                    setQrEntryError(error);
                    throw error;
                  }
                  startTransition(() => {
                    finalizeAuthenticatedRedirect();
                  });
                  return undefined;
                }

                await ensureQrEntryCanContinue();
                const success = await runSessionFlow(
                  () => controller.register(payload),
                  explicitAccountType,
                );
                if (!success) {
                  return false;
                }
                return undefined;
              }}
              verificationPolicy={verificationPolicy}
            />
            {!qrEntryKey ? (
              <ModeFooterSlot
                {...authPageContext}
                actionLabel={copy.login.signIn}
                helperText={copy.register.backHelper}
                navigateToLogin={() => navigate(buildAuthRoute(loginRoutePath), { replace: true })}
              />
            ) : null}
              </>
            )}
          </>
        ) : null}

        {mode === "forgot" ? (
          <>
            <SdkworkForgotPasswordFlow
              developmentVerificationCode={developmentVerificationCode}
              initialAccount={hintedAccount || hintedEmail || hintedPhone}
              methods={recoveryMethods}
              onRequestReset={(payload) => controller.requestPasswordReset(payload)}
              onSubmit={async (payload) => {
                await controller.resetPassword(payload);
                startTransition(() => {
                  navigate(buildAuthRoute(loginRoutePath, {
                    account: payload.account,
                  }), { replace: true });
                });
              }}
            />
            <ModeFooterSlot
              {...authPageContext}
              actionLabel={copy.common.backToLogin}
              navigateToLogin={() => navigate(buildAuthRoute(loginRoutePath), { replace: true })}
            />
          </>
        ) : null}
      </SdkworkAuthPageShell>
    </>
  );
}

interface SdkworkQrEntryCallbackMetadata {
  accountId?: string;
  entryId?: string;
  externalUserId?: string;
  ipHash?: string;
  pollSecret?: string;
  scanToken?: string;
  scanSource: string;
  userAgent?: string;
}

interface SdkworkQrEntryRouteMetadata {
  account_id?: string;
  entry_id?: string;
  external_user_id?: string;
  ip_hash?: string;
  purpose?: "login" | "register";
  scan_source?: string;
  user_agent?: string;
}

function resolveQrEntryPurpose(searchParams: URLSearchParams): "login" | "register" | undefined {
  const purpose = readQrEntrySearchParam(searchParams, "purpose");
  return purpose === "login" || purpose === "register" ? purpose : undefined;
}

function readQrEntryHashParam(hash: string, ...keys: string[]): string | undefined {
  const normalized = hash.startsWith("#") ? hash.slice(1) : hash;
  if (!normalized.trim()) {
    return undefined;
  }

  return readQrEntrySearchParam(new URLSearchParams(normalized), ...keys);
}

function resolveQrEntryCallbackMetadata(
  searchParams: URLSearchParams,
): SdkworkQrEntryCallbackMetadata {
  const accountId = readQrEntrySearchParam(searchParams, "account_id");
  const entryId = readQrEntrySearchParam(searchParams, "entry_id");
  const externalUserId = readQrEntrySearchParam(searchParams, "external_user_id");
  const ipHash = readQrEntrySearchParam(searchParams, "ip_hash");
  const locationHash = typeof globalThis.location?.hash === "string"
    ? globalThis.location.hash
    : "";
  const pollSecret = readQrEntrySearchParam(searchParams, "poll_secret", "pollSecret")
    ?? readQrEntryHashParam(locationHash, "poll_secret", "pollSecret");
  const scanToken = readQrEntrySearchParam(searchParams, "scan_token", "scanToken")
    ?? readQrEntryHashParam(locationHash, "scan_token", "scanToken");
  const scanSource = readQrEntrySearchParam(searchParams, "scan_source");
  const userAgent = readQrEntrySearchParam(searchParams, "user_agent");
  return {
    ...(accountId ? { accountId } : {}),
    ...(entryId ? { entryId } : {}),
    ...(externalUserId ? { externalUserId } : {}),
    ...(ipHash ? { ipHash } : {}),
    ...(pollSecret ? { pollSecret } : {}),
    ...(scanToken ? { scanToken } : {}),
    scanSource: scanSource ?? "browser",
    ...(userAgent ? { userAgent } : {}),
  };
}

function resolveQrEntryRouteMetadata(
  searchParams: URLSearchParams,
  purpose?: "login" | "register",
): SdkworkQrEntryRouteMetadata {
  const accountId = readQrEntrySearchParam(searchParams, "account_id");
  const entryId = readQrEntrySearchParam(searchParams, "entry_id");
  const externalUserId = readQrEntrySearchParam(searchParams, "external_user_id");
  const ipHash = readQrEntrySearchParam(searchParams, "ip_hash");
  const scanSource = readQrEntrySearchParam(searchParams, "scan_source");
  const userAgent = readQrEntrySearchParam(searchParams, "user_agent");
  return {
    ...(accountId ? { account_id: accountId } : {}),
    ...(entryId ? { entry_id: entryId } : {}),
    ...(externalUserId ? { external_user_id: externalUserId } : {}),
    ...(ipHash ? { ip_hash: ipHash } : {}),
    ...(purpose ? { purpose } : {}),
    ...(scanSource ? { scan_source: scanSource } : {}),
    ...(userAgent ? { user_agent: userAgent } : {}),
  };
}

function readQrEntrySearchParam(
  searchParams: URLSearchParams,
  ...keys: string[]
): string | undefined {
  for (const key of keys) {
    const value = searchParams.get(key)?.trim();
    if (value) {
      return value;
    }
  }
  return undefined;
}

function resolveSessionBridgeToken(searchParams: URLSearchParams): string | undefined {
  return readQrEntrySearchParam(
    searchParams,
    "bridge_token",
    "bridgeToken",
    "session_bridge_token",
    "sessionBridgeToken",
  );
}

export function SdkworkAuthPage({
  embeddedRouting,
  routerContextMode = "auto",
  ...props
}: SdkworkAuthPageProps) {
  if (embeddedRouting) {
    return (
      <SdkworkAuthPageRouterContextBoundary mode="external">
        <SdkworkAuthPageContent {...props} routing={embeddedRouting} />
      </SdkworkAuthPageRouterContextBoundary>
    );
  }

  return (
    <SdkworkAuthPageRouterContextBoundary mode={routerContextMode}>
      <SdkworkAuthPageRouted {...props} />
    </SdkworkAuthPageRouterContextBoundary>
  );
}
