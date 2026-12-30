import type {
  IamLoginContextSelectionChallenge,
  SdkworkAuthResolvedAccountScopePolicy,
  SdkworkAuthLoginEntry,
} from "@sdkwork/iam-contracts";
import type { SdkworkIamService } from "@sdkwork/iam-service";

/** Verification-code delivery channel supported by the mobile auth surface. */
export type SdkworkIamH5VerifyType = "PHONE" | "EMAIL";

/** Verification-code business scene used by IAM verification clients. */
export type SdkworkIamH5VerificationScene =
  | "LOGIN"
  | "OAUTH_EMAIL_BINDING"
  | "OAUTH_PHONE_BINDING"
  | "REGISTER"
  | "RESET_PASSWORD";

/**
 * Verification-code delivery/verification port. The host injects the
 * generated messaging app SDK surface or an approved appbase wrapper that
 * delegates to an injected messaging client (APP_MOBILE_REACT_UI_SPEC §4).
 * When the host has no verification surface yet, code flows fail closed.
 */
export interface SdkworkIamH5VerificationCodeClient {
  send(input: {
    scene: SdkworkIamH5VerificationScene;
    target: string;
    verifyType: SdkworkIamH5VerifyType;
  }): Promise<void>;
  verify?(input: {
    code: string;
    scene: SdkworkIamH5VerificationScene;
    target: string;
    verifyType: SdkworkIamH5VerifyType;
  }): Promise<boolean>;
}

/** Authentication modes of the mobile login/register surface. */
export type SdkworkIamH5AuthMode = "login-pwd" | "login-code" | "register" | "forgot";

/**
 * Host-provided auth policy.
 *
 * Every list is optional so an IAM host that has not adopted the policy model
 * keeps the historical screen. When a list is present, an empty list is the
 * explicit "flow disabled" state, and its presence also means the flows are
 * gated (an empty register list hides registration instead of falling back).
 */
export interface SdkworkIamH5AuthRuntimeConfig {
  accountScopePolicy?: {
    personalLoginEnabled?: boolean;
    enterpriseLoginEnabled?: boolean;
    enterpriseRegistrationEnabled?: boolean;
    personalRegistrationEnabled?: boolean;
  };
  loginMethods?: Array<"password" | "emailCode" | "phoneCode" | "sessionBridge">;
  registerMethods?: Array<"email" | "phone" | "username">;
  recoveryMethods?: Array<"email" | "phone">;
  oauthLoginEnabled?: boolean;
  loginEntry?: SdkworkAuthLoginEntry;
  verificationPolicy?: {
    emailCodeLoginEnabled?: boolean;
    emailRegistrationVerificationRequired?: boolean;
    phoneCodeLoginEnabled?: boolean;
    phoneRegistrationVerificationRequired?: boolean;
  };
}

export interface SdkworkIamH5AuthSession {
  accessToken?: string;
  authToken?: string;
  refreshToken?: string;
  sessionId?: string;
  userId?: string;
}

export interface SdkworkIamH5AuthState {
  challenge?: IamLoginContextSelectionChallenge;
  lastError?: string;
  loginBindingChallenge?: SdkworkIamH5LoginBindingChallenge;
  oauthChallenge?: SdkworkIamH5OAuthContactChallenge;
  session?: SdkworkIamH5AuthSession;
  status:
    | "idle"
    | "loading"
    | "loginContextSelectionRequired"
    | "loginBindingRequired"
    | "oauthContactBindingRequired"
    | "ready"
    | "error";
}

export interface SdkworkIamH5LoginCredentials {
  accountType?: "personal" | "enterprise";
  password: string;
  username: string;
}

export interface SdkworkIamH5OAuthLoginInput {
  accountType?: "personal" | "enterprise";
  code: string;
  provider: string;
  redirectUri?: string;
  state: string;
}

/**
 * WeChat official-account web authorization scope:
 * - `snsapi_base` — silent authorization: the follower is redirected back
 *   without a consent page and only the openid (plus unionid when the account
 *   is bound to the open platform) is granted;
 * - `snsapi_userinfo` — explicit consent page granting nickname/avatar.
 */
export type SdkworkIamH5OAuthScope = "snsapi_base" | "snsapi_userinfo";

/** OAuth flow mode carried across the provider authorization redirect. */
export type SdkworkIamH5OAuthFlowMode = "silent" | "explicit";

/**
 * OAuth flow context kept in `sessionStorage` across the provider
 * authorization redirect so the callback screen can recover the flow mode:
 * a failed silent attempt escalates to the explicit consent flow instead of
 * dropping the user on a dead error page.
 */
export interface SdkworkIamH5OAuthFlowContext {
  mode: SdkworkIamH5OAuthFlowMode;
  provider: string;
  redirectUri: string;
}

export interface SdkworkIamH5BeginOAuthAuthorizationInput {
  /** Explicit official-account / mini-program resource account selected by QR config. */
  accountId?: string;
  /** `silent` maps to `snsapi_base`, `explicit` maps to `snsapi_userinfo`. */
  mode: SdkworkIamH5OAuthFlowMode;
  /** Provider code; defaults to `wechat`. */
  provider?: string;
  redirectUri: string;
  /** OAuth `state` (e.g. a scan-login QR session key); server-generated when omitted. */
  state?: string;
}

export interface SdkworkIamH5MiniProgramLoginInput {
  accountType?: "personal" | "enterprise";
  jsCode: string;
  surfaceCode?: string;
}

/**
 * Scan-login context carried by a URL scan-login QR code
 * (`{h5Origin}/auth/login?session_key=...&purpose=login&scan_source=qr&scan_token=...`).
 * The desktop `pollSecret` never enters the QR content; older links that
 * still carry it in the fragment remain accepted.
 * The H5 page completes the QR session with `completeScanLogin` after a
 * successful password or WeChat authorization login.
 */
export interface SdkworkIamH5ScanLoginContext {
  /** Selected official-account resource for a web-authorization scan mode. */
  oauthAccountId?: string;
  /** OAuth provider to start for the scan-login mode (for example `wechat`). */
  oauthProvider?: string;
  oauthScope?: string;
  pollSecret?: string;
  purpose?: string;
  scanToken?: string;
  sessionKey: string;
}

export interface SdkworkIamH5OAuthProvider {
  displayName?: string;
  providerCode: string;
  supportsLogin?: boolean;
  /**
   * Scope the application's official-account binding configured.
   *
   * `base` is silent (`snsapi_base`), `userinfo` asks for consent
   * (`snsapi_userinfo`). Absent for legacy providers that have no app binding.
   */
  loginScope?: "base" | "userinfo";
  /** Contact channel the application configured for existing-account linking. */
  accountAssociationChannel?: "email" | "phone";
}

/**
 * Ownership-proof challenge raised when an OAuth identity must be associated
 * with an existing IAM account on the application's configured channel.
 *
 * The challenge never carries a session. The client proves control of the
 * phone/email with a verification code, and only then does the backend issue a
 * session or attach the external identity.
 */
export interface SdkworkIamH5OAuthContactChallenge {
  challengeType: "OAUTH_EMAIL_BINDING_REQUIRED" | "OAUTH_PHONE_BINDING_REQUIRED";
  channel: "email" | "phone";
  continuationToken: string;
  expiresAt?: number;
  maskedEmail?: string;
  maskedPhone?: string;
  reason?: string;
  verificationCodeScene?: string;
}

/** Targets and code collected by the OAuth contact-binding screen. */
export interface SdkworkIamH5OAuthContactBindingInput {
  channel: "email" | "phone";
  code: string;
  continuationToken: string;
  target: string;
}

export interface SdkworkIamH5LoginBindingChallenge {
  challengeType: "LOGIN_BINDING_REQUIRED";
  continuationToken: string;
  expiresAt?: number;
  phase?: string;
  requiredChannels: string[];
  boundChannels: string[];
  missingChannels: string[];
}

export interface SdkworkIamH5LoginBindingCodeInput {
  channel: "email" | "phone";
  continuationToken: string;
  target: string;
}

export interface SdkworkIamH5LoginBindingCompleteInput
  extends SdkworkIamH5LoginBindingCodeInput {
  verificationCode: string;
}

export type SdkworkIamH5LoginResult =
  | { challenge: IamLoginContextSelectionChallenge; kind: "loginContextSelectionRequired" }
  | { challenge: SdkworkIamH5OAuthContactChallenge; kind: "oauthContactBindingRequired" }
  | { challenge: SdkworkIamH5LoginBindingChallenge; kind: "loginBindingRequired" }
  | { kind: "session"; session: SdkworkIamH5AuthSession };

/** Phone- or email-code login credentials (验证码登录). */
export interface SdkworkIamH5CodeLoginInput {
  accountType?: "personal" | "enterprise";
  code: string;
  target: string;
}

/** Registration credentials collected by the register mode (手机号注册). */
export interface SdkworkIamH5RegisterInput {
  account: string;
  /**
   * Account type chosen on the register surface. Enterprise registration
   * additionally requires `organizationName` and creates the organization
   * the new account owns.
   */
  accountType?: "personal" | "enterprise";
  organizationName?: string;
  /**
   * Verification code for a contact-channel registration.
   *
   * Omitted for username-only registration and for a channel whose
   * registration verification is disabled by the host configuration.
   */
  code?: string;
  password: string;
  /**
   * Repetition of `password`.
   *
   * `POST /app/v3/api/auth/registrations` rejects a request without it with
   * `iam_password_confirmation_required` (400), so a form that collected only one
   * password could never complete. It stays in the input type rather than being
   * derived in the controller because only the user can confirm the value.
   */
  confirmPassword: string;
}

/** Password-recovery credentials collected by the forgot mode (找回密码). */
export interface SdkworkIamH5ResetPasswordInput {
  account: string;
  code: string;
  newPassword: string;
}

export interface SdkworkIamH5SendVerificationCodeInput {
  scene: SdkworkIamH5VerificationScene;
  target: string;
  verifyType: SdkworkIamH5VerifyType;
}

/** App surfaces accepted by the first-party SDKWork OAuth redirect flow. */
export type SdkworkIamH5SdkworkOAuthSurface = "web" | "h5" | "desktop" | "ios" | "android";

/** Inputs for starting the first-party SDKWork OAuth authorization redirect. */
export interface SdkworkIamH5SdkworkOAuthBeginInput {
  authorizeBaseUrl: string;
  clientId: string;
  redirectUri: string;
  scopes?: readonly string[];
  surface?: SdkworkIamH5SdkworkOAuthSurface;
  flowTtlMs?: number;
}

/** Inputs for redeeming a first-party SDKWork OAuth callback. */
export interface SdkworkIamH5SdkworkOAuthCompleteInput {
  href?: string;
  deviceId?: string;
}

export interface CreateSdkworkIamH5AuthControllerInput {
  service: SdkworkIamService;
  /** Optional verification-code client injected by the host (fail-closed when absent). */
  verificationCodeClient?: SdkworkIamH5VerificationCodeClient;
}

export interface SdkworkIamH5AuthController {
  beginOAuthAuthorization(input: SdkworkIamH5BeginOAuthAuthorizationInput): Promise<void>;
  beginSdkworkOAuthAuthorization(input: SdkworkIamH5SdkworkOAuthBeginInput): Promise<{ authorizeUrl: string }>;
  completeSdkworkOAuthCallback(input?: SdkworkIamH5SdkworkOAuthCompleteInput): Promise<SdkworkIamH5LoginResult>;
  completeScanLogin(input: {
    pollSecret?: string;
    scanToken?: string;
    sessionKey: string;
  }): Promise<void>;
  createOAuthAuthorizationUrl(input: {
    accountId?: string;
    provider: string;
    redirectUri: string;
    scope?: SdkworkIamH5OAuthScope;
    state?: string;
  }): Promise<string>;
  getState(): SdkworkIamH5AuthState;
  getAccountScopePolicy?(): Promise<SdkworkAuthResolvedAccountScopePolicy | undefined>;
  listOAuthProviders(): Promise<SdkworkIamH5OAuthProvider[]>;
  login(credentials: SdkworkIamH5LoginCredentials): Promise<SdkworkIamH5LoginResult>;
  loginWithCode(input: SdkworkIamH5CodeLoginInput): Promise<SdkworkIamH5LoginResult>;
  loginWithOAuth(input: SdkworkIamH5OAuthLoginInput): Promise<SdkworkIamH5LoginResult>;
  loginWithMiniProgram(input: SdkworkIamH5MiniProgramLoginInput): Promise<SdkworkIamH5LoginResult>;
  completeOAuthContactBinding(
    input: SdkworkIamH5OAuthContactBindingInput,
  ): Promise<SdkworkIamH5LoginResult>;
  completeLoginBinding(
    input: SdkworkIamH5LoginBindingCompleteInput,
  ): Promise<SdkworkIamH5LoginResult>;
  requestLoginBindingCode(
    input: SdkworkIamH5LoginBindingCodeInput,
  ): Promise<{ devCode?: string }>;
  startLoginBindingOAuth(input: {
    continuationToken: string;
    provider: string;
    redirectUri: string;
  }): Promise<string>;
  requestOAuthContactBindingCode(input: {
    channel: "email" | "phone";
    continuationToken: string;
    target: string;
  }): Promise<{ devCode?: string }>;
  logout(): Promise<void>;
  register(input: SdkworkIamH5RegisterInput): Promise<SdkworkIamH5LoginResult>;
  resetPassword(input: SdkworkIamH5ResetPasswordInput): Promise<void>;
  resolveScanLoginContext(): SdkworkIamH5ScanLoginContext | undefined;
  selectOrganization(input: {
    continuationToken: string;
    organizationId: string;
  }): Promise<SdkworkIamH5AuthSession>;
  selectPersonalLogin(input: {
    continuationToken: string;
  }): Promise<SdkworkIamH5AuthSession>;
  sendVerificationCode(input: SdkworkIamH5SendVerificationCodeInput): Promise<void>;
}

export interface SdkworkIamH5AuthOAuthCallbackScreenProps {
  controller: SdkworkIamH5AuthController;
  onAuthenticated?: (session: SdkworkIamH5AuthSession) => void;
  /** Invoked when a scan-login QR session was completed after OAuth login. */
  onScanLoginCompleted?: () => void;
  /**
   * Provider callback path the authorization code is redeemed against.
   *
   * Must be the same path the login screen registered as the provider redirect
   * URI. Defaults to `IAM_H5_AUTH_ROUTES.callbackPath`; the SDKWork website
   * passes `/oauth/callback` so the OAuth hop stays out of `/auth/*`.
   */
  oauthCallbackPath?: string;
  title?: string;
}

export const IAM_H5_AUTH_ROUTES = {
  /** Mobile H5 login screen; also the URL scan-login QR target. */
  loginPath: "/auth/login",
  /** Explicit personal/organization continuation after primary authentication. */
  contextPath: "/auth/login/context",
  /**
   * WeChat web-authorization callback screen (`code`/`state` exchange).
   *
   * The provider round trip is an OAuth hop, so it lives in the `/oauth`
   * namespace rather than under the account base path. A host that registered
   * a different path with the provider passes `oauthCallbackPath`.
   */
  callbackPath: "/oauth/callback",
  moduleId: "iam-h5-auth",
} as const;
