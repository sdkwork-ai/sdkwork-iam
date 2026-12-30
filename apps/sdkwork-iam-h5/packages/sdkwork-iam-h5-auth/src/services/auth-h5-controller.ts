import {
  buildOrganizationLoginContextSelectionBody,
  buildPersonalLoginContextSelectionBody,
  normalizeIamLoginContextSelectionChallenge,
  resolveSdkworkAuthAccountScopePolicyFromRuntimeMetadata,
} from "@sdkwork/iam-contracts";
import type { SdkworkIamService } from "@sdkwork/iam-service";
import { isBlank, trim } from "@sdkwork/utils";
import {
  clearSdkworkIamH5OAuthCallbackUrl,
  completeSdkworkIamH5OAuthRedirect,
  createSdkworkIamH5OAuthRedirect,
} from "./sdkwork-oauth-redirect";

import type {
  CreateSdkworkIamH5AuthControllerInput,
  SdkworkIamH5AuthController,
  SdkworkIamH5AuthSession,
  SdkworkIamH5AuthState,
  SdkworkIamH5BeginOAuthAuthorizationInput,
  SdkworkIamH5CodeLoginInput,
  SdkworkIamH5LoginCredentials,
  SdkworkIamH5LoginBindingChallenge,
  SdkworkIamH5LoginBindingCodeInput,
  SdkworkIamH5LoginBindingCompleteInput,
  SdkworkIamH5LoginResult,
  SdkworkIamH5OAuthContactChallenge,
  SdkworkIamH5OAuthFlowContext,
  SdkworkIamH5OAuthLoginInput,
  SdkworkIamH5OAuthScope,
  SdkworkIamH5MiniProgramLoginInput,
  SdkworkIamH5OAuthProvider,
  SdkworkIamH5SdkworkOAuthBeginInput,
  SdkworkIamH5SdkworkOAuthCompleteInput,
  SdkworkIamH5RegisterInput,
  SdkworkIamH5ResetPasswordInput,
  SdkworkIamH5ScanLoginContext,
  SdkworkIamH5SendVerificationCodeInput,
  SdkworkIamH5VerificationCodeClient,
  SdkworkIamH5VerifyType,
} from "../types/auth-h5-types";

/** Storage key for the scan-login context kept across the WeChat authorization redirect. */
const SCAN_LOGIN_STORAGE_KEY = "sdkwork.iam.h5.scanLogin";

/** Storage key for the OAuth flow mode kept across the provider authorization redirect. */
const OAUTH_FLOW_STORAGE_KEY = "sdkwork.iam.h5.oauthFlow";

/**
 * Storage key for the WeChat auto-authorization block.
 *
 * Set when an OAuth attempt ends in error (user denied the page, the code
 * exchange failed, the scan session could not be completed). It stops the
 * login screen from re-triggering the automatic silent redirect on the next
 * full page load — otherwise "deny → back to sign in → auto redirect" would
 * loop forever. A manual WeChat entry click clears the block (explicit user
 * intent), as does a successful authentication.
 */
const WECHAT_AUTO_BLOCKED_STORAGE_KEY = "sdkwork.iam.h5.wechatAutoBlocked";

/** OAuth `state` prefix used to carry the QR session key through authorization. */
const SCAN_LOGIN_STATE_PREFIX = "scan:";

/**
 * OAuth `state` prefix for provider scan login:
 * `p:<providerCode>:<sessionKey>[:<pollSecret>]` (the code is exchanged with
 * the provider; the poll secret is embedded so the callback screen — which
 * never visits the H5 login URL — can complete the QR session).
 */
const SCAN_LOGIN_PROVIDER_STATE_PREFIX = "p:";

const WECHAT_PROVIDER = "wechat";

/**
 * Message shown when the host did not inject a verification-code client.
 *
 * This repository has no canonical generated messaging client yet. The intended
 * dependency is `@sdkwork/messaging-app-sdk`; until it exists, auth must fail
 * closed rather than call an invented transport.
 */
export const SDKWORK_IAM_H5_AUTH_VERIFICATION_UNAVAILABLE_MESSAGE =
  "Verification code service is unavailable in this app; try password login.";

/**
 * Resolves the IAM verification channel from the account value
 * (手机号或邮箱): values containing `@` are emails, everything else is a phone.
 */
export function resolveSdkworkIamH5VerifyType(account: string): SdkworkIamH5VerifyType {
  return /@/.test(trim(account)) ? "EMAIL" : "PHONE";
}

export function createSdkworkIamH5AuthController(
  input: SdkworkIamService | CreateSdkworkIamH5AuthControllerInput,
): SdkworkIamH5AuthController {
  const service = "service" in input ? input.service : input;
  const verificationCodeClient: SdkworkIamH5VerificationCodeClient | undefined =
    "service" in input ? input.verificationCodeClient : undefined;
  let state: SdkworkIamH5AuthState = { status: "idle" };
  let selectionInFlight = false;

  const setState = (patch: Partial<SdkworkIamH5AuthState>) => {
    state = { ...state, ...patch };
  };

  const completeSession = (response: unknown): SdkworkIamH5AuthSession => {
    const session = toSession(response);
    setState({
      challenge: undefined,
      loginBindingChallenge: undefined,
      oauthChallenge: undefined,
      session,
      status: "ready",
    });
    return session;
  };

  /**
   * Resolves an OAuth response that may be a session, a login-context
   * selection, or an ownership-proof challenge. The challenge path never
   * carries a session: the person must prove control of the configured contact
   * before the account is linked or created.
   */
  const resolveOAuthResult = (response: unknown): SdkworkIamH5LoginResult => {
    const loginBindingChallenge = readLoginBindingChallenge(response);
    if (loginBindingChallenge) {
      setState({
        challenge: undefined,
        loginBindingChallenge,
        oauthChallenge: undefined,
        session: undefined,
        status: "loginBindingRequired",
      });
      return {
        challenge: loginBindingChallenge,
        kind: "loginBindingRequired",
      };
    }
    const contactChallenge = readOAuthContactChallenge(response);
    if (contactChallenge) {
      setState({
        challenge: undefined,
        oauthChallenge: contactChallenge,
        session: undefined,
        status: "oauthContactBindingRequired",
      });
      return {
        challenge: contactChallenge,
        kind: "oauthContactBindingRequired",
      };
    }
    const contextChallenge = normalizeIamLoginContextSelectionChallenge(response);
    if (contextChallenge) {
      setState({
        challenge: contextChallenge,
        oauthChallenge: undefined,
        session: undefined,
        status: "loginContextSelectionRequired",
      });
      return {
        challenge: contextChallenge,
        kind: "loginContextSelectionRequired",
      };
    }
    const session = completeSession(response);
    return { kind: "session", session };
  };

  /** Normalizes a session/context-selection response like {@link login}. */
  const resolveLoginResult = (response: unknown): SdkworkIamH5LoginResult => {
    const loginBindingChallenge = readLoginBindingChallenge(response);
    if (loginBindingChallenge) {
      setState({
        challenge: undefined,
        loginBindingChallenge,
        oauthChallenge: undefined,
        session: undefined,
        status: "loginBindingRequired",
      });
      return {
        challenge: loginBindingChallenge,
        kind: "loginBindingRequired",
      };
    }
    const challenge = normalizeIamLoginContextSelectionChallenge(response);
    if (challenge) {
      setState({
        challenge,
        session: undefined,
        status: "loginContextSelectionRequired",
      });
      return {
        challenge,
        kind: "loginContextSelectionRequired",
      };
    }
    const session = completeSession(response);
    return { kind: "session", session };
  };

  return {
    getState: () => ({
      ...state,
      challenge: state.challenge ? { ...state.challenge } : undefined,
      loginBindingChallenge: state.loginBindingChallenge
        ? { ...state.loginBindingChallenge }
        : undefined,
      oauthChallenge: state.oauthChallenge ? { ...state.oauthChallenge } : undefined,
      session: state.session ? { ...state.session } : undefined,
    }),
    getAccountScopePolicy: async () => {
      const retrieveRuntime = service.system?.iam?.runtime?.retrieve;
      if (typeof retrieveRuntime !== "function") {
        return undefined;
      }
      return resolveSdkworkAuthAccountScopePolicyFromRuntimeMetadata(await retrieveRuntime());
    },
    login: async (credentials) => {
      setState({ challenge: undefined, lastError: undefined, status: "loading" });
      try {
        // The IAM app-api backend only accepts the password grant
        // (`is_password_grant`); omitting `grantType` fails with 40001
        // "unsupported authentication grant type".
        const response = await service.auth.sessions.create({
          ...(credentials.accountType ? { accountType: credentials.accountType } : {}),
          grantType: "password",
          password: credentials.password,
          username: credentials.username.trim(),
        });
        return resolveLoginResult(response);
      } catch (error) {
        const message = error instanceof Error ? error.message : "Login failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    loginWithCode: async (input: SdkworkIamH5CodeLoginInput) => {
      setState({ challenge: undefined, lastError: undefined, status: "loading" });
      try {
        const verifyType = resolveSdkworkIamH5VerifyType(input.target);
        const response = await service.auth.sessions.create({
          ...(input.accountType ? { accountType: input.accountType } : {}),
          code: input.code.trim(),
          grantType: verifyType === "PHONE" ? "phone_code" : "email_code",
          ...(verifyType === "PHONE"
            ? { phone: input.target.trim() }
            : { email: input.target.trim() }),
        });
        return resolveLoginResult(response);
      } catch (error) {
        const message = error instanceof Error ? error.message : "Code login failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    register: async (input: SdkworkIamH5RegisterInput) => {
      setState({ challenge: undefined, lastError: undefined, status: "loading" });
      try {
        const account = input.account.trim();
        const code = input.code?.trim() ?? "";
        const response = await service.auth.registrations.create({
          ...(input.accountType ? { accountType: input.accountType } : {}),
          ...(input.accountType === "enterprise" && input.organizationName?.trim()
            ? { organizationName: input.organizationName.trim() }
            : {}),
          ...(code
            ? {
                channel: resolveSdkworkIamH5VerifyType(account),
                verificationCode: code,
              }
            : {}),
          // The server compares this with `password` and refuses the request when
          // the two differ or when the field is absent.
          confirmPassword: input.confirmPassword,
          password: input.password,
          username: account,
        });
        return resolveLoginResult(response);
      } catch (error) {
        const message = error instanceof Error ? error.message : "Registration failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    sendVerificationCode: async (input: SdkworkIamH5SendVerificationCodeInput) => {
      const target = input.target.trim();
      const createMessagingCode = service.messaging?.verificationCodes?.create;
      if (createMessagingCode) {
        await createMessagingCode({
          scene: input.scene,
          target,
          verifyType: input.verifyType,
        });
        return;
      }
      const createIamCode = service.auth.verificationCodeRequests?.create;
      if (createIamCode) {
        await createIamCode({
          channel: input.verifyType === "PHONE" ? "sms" : "email",
          scene: input.scene,
          target,
        });
        return;
      }
      if (!verificationCodeClient?.send) {
        throw new Error(SDKWORK_IAM_H5_AUTH_VERIFICATION_UNAVAILABLE_MESSAGE);
      }
      await verificationCodeClient.send({
        scene: input.scene,
        target,
        verifyType: input.verifyType,
      });
    },
    resetPassword: async (input: SdkworkIamH5ResetPasswordInput) => {
      setState({ lastError: undefined, status: "loading" });
      try {
        const verifyType = resolveSdkworkIamH5VerifyType(input.account);
        await service.auth.passwordResetRequests.create({
          account: input.account.trim(),
          channel: verifyType === "PHONE" ? "SMS" : "EMAIL",
        });
        await service.auth.passwordResets.create({
          account: input.account.trim(),
          code: input.code.trim(),
          confirmPassword: input.newPassword,
          newPassword: input.newPassword,
        });
        setState({ challenge: undefined, session: undefined, status: "ready" });
      } catch (error) {
        const message = error instanceof Error ? error.message : "Password reset failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    loginWithOAuth: async (input: SdkworkIamH5OAuthLoginInput) => {
      setState({
        challenge: undefined,
        lastError: undefined,
        oauthChallenge: undefined,
        status: "loading",
      });
      try {
        const response = await service.oauth.sessions.create({
          ...(input.accountType ? { accountType: input.accountType } : {}),
          code: input.code,
          provider: input.provider,
          redirectUri: input.redirectUri,
          state: input.state,
        });
        return resolveOAuthResult(response);
      } catch (error) {
        const message = error instanceof Error ? error.message : "OAuth login failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    loginWithMiniProgram: async (input: SdkworkIamH5MiniProgramLoginInput) => {
      setState({
        challenge: undefined,
        lastError: undefined,
        oauthChallenge: undefined,
        status: "loading",
      });
      try {
        const response = await service.oauth.miniProgramSessions.create(input);
        return resolveOAuthResult(response);
      } catch (error) {
        const message = error instanceof Error ? error.message : "Mini program login failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    requestOAuthContactBindingCode: async ({ channel, continuationToken, target }) => {
      const trimmedTarget = target.trim();
      if (!trimmedTarget) {
        throw new Error(channel === "email" ? "Email is required" : "Phone number is required");
      }
      // The IAM endpoint records the pending target on the ticket and issues
      // the SMS/email verification challenge itself (record-first delivery),
      // so the client must not send a second code through a separate channel.
      const response = await service.oauth.phoneBindingSessions.verificationCodeRequests.create({
        channel,
        continuationToken,
        ...(channel === "email" ? { email: trimmedTarget } : { phone: trimmedTarget }),
      });
      const record = asRecord(response);
      return {
        ...(optionalString(record.devCode)
          ? { devCode: optionalString(record.devCode) }
          : {}),
      };
    },
    completeOAuthContactBinding: async ({
      channel,
      code,
      continuationToken,
      target,
    }) => {
      setState({ lastError: undefined, status: "loading" });
      const trimmedTarget = target.trim();
      if (!trimmedTarget || !code.trim()) {
        throw new Error("Contact and verification code are required");
      }
      try {
        const response = await service.oauth.phoneBindingSessions.create({
          channel,
          continuationToken,
          verificationCode: code.trim(),
          ...(channel === "email" ? { email: trimmedTarget } : { phone: trimmedTarget }),
        });
        return resolveOAuthResult(response);
      } catch (error) {
        const message = error instanceof Error
          ? error.message
          : "OAuth account association failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    requestLoginBindingCode: async ({
      channel,
      continuationToken,
      target,
    }: SdkworkIamH5LoginBindingCodeInput) => {
      const trimmedTarget = target.trim();
      if (!trimmedTarget) {
        throw new Error(channel === "email" ? "Email is required" : "Phone number is required");
      }
      const response = await service.auth.bindingSessions
        ?.verificationCodeRequests.create({
          channel,
          continuationToken,
          target: trimmedTarget,
        });
      const record = asRecord(response);
      return {
        ...(optionalString(record.devCode)
          ? { devCode: optionalString(record.devCode) }
          : {}),
      };
    },
    completeLoginBinding: async ({
      channel,
      continuationToken,
      target,
      verificationCode,
    }: SdkworkIamH5LoginBindingCompleteInput) => {
      setState({ lastError: undefined, status: "loading" });
      const trimmedTarget = target.trim();
      const trimmedCode = verificationCode.trim();
      if (!trimmedTarget || !trimmedCode) {
        throw new Error("Contact and verification code are required");
      }
      try {
        const response = await service.auth.bindingSessions?.create({
          channel,
          continuationToken,
          target: trimmedTarget,
          verificationCode: trimmedCode,
        });
        return resolveLoginResult(response);
      } catch (error) {
        const message = error instanceof Error ? error.message : "Login binding failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    startLoginBindingOAuth: async ({ continuationToken, provider, redirectUri }) =>
      requestOAuthAuthorizationUrl(service, {
        bindingContinuationToken: continuationToken,
        provider,
        redirectUri,
      }),
    listOAuthProviders: async () => {
      const response = await service.oauth.providers.list();
      const records = readProviderRecords(response);
      return records
        .map((record) => {
          const rawScope =
            optionalString(record.loginScope)
            || optionalString(record.login_scope)
            || optionalString(record.loginScopeSnsapi)
            || optionalString(record.login_scope_snsapi);
          const loginScope = rawScope === "userinfo" || rawScope === "snsapi_userinfo"
            ? "userinfo" as const
            : rawScope === "base" || rawScope === "snsapi_base"
              ? "base" as const
              : undefined;
          const association = firstRecord(
            record.accountAssociation,
            record.account_association,
          );
          const rawChannel = optionalString(association.channel)?.toLowerCase();
          const accountAssociationChannel: "email" | "phone" | undefined =
            rawChannel === "email" || rawChannel === "phone" ? rawChannel : undefined;
          return {
            displayName: optionalString(record.displayName) || optionalString(record.display_name),
            providerCode: optionalString(record.providerCode)
              || optionalString(record.provider_code)
              || "",
            supportsLogin: readBoolean(record.supportsLogin, record.supports_login),
            ...(loginScope === undefined ? {} : { loginScope }),
            ...(accountAssociationChannel === undefined ? {} : { accountAssociationChannel }),
          };
        })
        .filter((provider) => !isBlank(provider.providerCode));
    },
    createOAuthAuthorizationUrl: async ({ accountId, provider, redirectUri, scope, state: oauthState }) => {
      const authUrl = await requestOAuthAuthorizationUrl(service, {
        accountId,
        provider,
        redirectUri,
        scope,
        state: oauthState,
      });
      return authUrl;
    },
    beginSdkworkOAuthAuthorization: async (input: SdkworkIamH5SdkworkOAuthBeginInput) => {
      setState({ challenge: undefined, lastError: undefined, oauthChallenge: undefined, status: "loading" });
      try {
        const { authorizeUrl } = await createSdkworkIamH5OAuthRedirect({
          authorizeBaseUrl: input.authorizeBaseUrl,
          clientId: input.clientId,
          ...(input.flowTtlMs === undefined ? {} : { flowTtlMs: input.flowTtlMs }),
          redirectUri: input.redirectUri,
          ...(input.scopes === undefined ? {} : { scopes: input.scopes }),
          ...(input.surface === undefined ? {} : { surface: input.surface }),
        });
        setState({ lastError: undefined, status: "idle" });
        return { authorizeUrl };
      } catch (error) {
        const message = error instanceof Error ? error.message : "SDKWork OAuth authorization failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    completeSdkworkOAuthCallback: async (input: SdkworkIamH5SdkworkOAuthCompleteInput = {}) => {
      setState({ challenge: undefined, lastError: undefined, oauthChallenge: undefined, status: "loading" });
      const href = input.href ?? (typeof window === "undefined" ? "" : window.location.href);
      try {
        const session = await completeSdkworkIamH5OAuthRedirect({
          ...(input.deviceId === undefined ? {} : { deviceId: input.deviceId }),
          href,
          service,
        });
        return { kind: "session", session: completeSession(session) };
      } catch (error) {
        const message = error instanceof Error ? error.message : "SDKWork OAuth login failed";
        setState({ lastError: message, status: "error" });
        throw error;
      } finally {
        clearSdkworkIamH5OAuthCallbackUrl();
      }
    },
    beginOAuthAuthorization: async (input: SdkworkIamH5BeginOAuthAuthorizationInput) => {
      if (typeof window === "undefined") {
        return;
      }
      setState({ challenge: undefined, lastError: undefined, status: "loading" });
      const provider = input.provider?.trim() || WECHAT_PROVIDER;
      // Silent authorization (`snsapi_base`) never shows a consent page to
      // followers; the explicit flow (`snsapi_userinfo`) asks for nickname
      // and avatar on the WeChat consent page.
      // WeChat uses its own snsapi scopes. Other providers (including the
      // SDKWork SSO authority) must use their registered default scopes,
      // otherwise the authorization request is invalid for that provider.
      const scope: SdkworkIamH5OAuthScope | undefined = provider === WECHAT_PROVIDER
        ? (input.mode === "silent" ? "snsapi_base" : "snsapi_userinfo")
        : undefined;
      // Beginning an authorization is explicit user intent (automatic
      // redirect or a manual entry click), so the previous failure block no
      // longer applies.
      clearWechatAutoAuthorizationBlock();
      storeOAuthFlowContext({
        mode: input.mode,
        provider,
        redirectUri: input.redirectUri,
      });
      try {
        const authUrl = await requestOAuthAuthorizationUrl(service, {
          accountId: input.accountId,
          provider,
          redirectUri: input.redirectUri,
          scope,
          state: input.state,
        });
        window.location.assign(authUrl);
      } catch (error) {
        clearOAuthFlowContext();
        const message = error instanceof Error ? error.message : "OAuth authorization failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    completeScanLogin: async ({ pollSecret, scanToken, sessionKey }) => {
      setState({ lastError: undefined, status: "loading" });
      try {
        await service.oauth.deviceAuthorizations.sessionCompletions.create(sessionKey, {
          ...(pollSecret ? { pollSecret } : {}),
          ...(scanToken ? { scanToken } : {}),
        });
        clearStoredScanLoginContext();
        setState({ status: "ready" });
      } catch (error) {
        const message = error instanceof Error ? error.message : "Scan login completion failed";
        setState({ lastError: message, status: "error" });
        throw error;
      }
    },
    resolveScanLoginContext: () => resolveScanLoginContext(),
    logout: async () => {
      setState({ lastError: undefined, status: "loading" });
      try {
        // Prefer refresh-token revocation: it still revokes the server
        // session after the access token expired. Fall back to the
        // dual-token delete when no refresh token is held.
        const refreshToken = state.session?.refreshToken?.trim();
        if (refreshToken && typeof service.auth.sessions.current.logout === "function") {
          await service.auth.sessions.current.logout({ refreshToken });
        } else {
          await service.auth.sessions.current.delete();
        }
      } catch (error) {
        const message = error instanceof Error ? error.message : "Logout failed";
        setState({ lastError: message, status: "error" });
        throw error;
      } finally {
        // Remote revocation is best-effort from the client's perspective. The
        // local identity must never survive a failed DELETE.
        setState({ challenge: undefined, session: undefined, status: "ready" });
      }
    },
    selectOrganization: async (input) => {
      // Synchronous re-entry guard: the single-use continuation token is
      // consumed by the first request, so a same-tick double tap would
      // surface a spurious "invalid or expired login continuation".
      if (selectionInFlight) {
        throw new Error("Organization selection is already in progress");
      }
      selectionInFlight = true;
      setState({ lastError: undefined, status: "loading" });
      try {
        const response = await service.auth.sessions.loginContextSelection.create(
          buildOrganizationLoginContextSelectionBody(
            input.continuationToken,
            input.organizationId,
          ),
        );
        return completeSession(response);
      } catch (error) {
        const message = error instanceof Error ? error.message : "Organization selection failed";
        setState({ lastError: message, status: "loginContextSelectionRequired" });
        throw error;
      } finally {
        selectionInFlight = false;
      }
    },
    selectPersonalLogin: async (input) => {
      if (selectionInFlight) {
        throw new Error("Organization selection is already in progress");
      }
      selectionInFlight = true;
      setState({ lastError: undefined, status: "loading" });
      try {
        const response = await service.auth.sessions.loginContextSelection.create(
          buildPersonalLoginContextSelectionBody(input.continuationToken),
        );
        return completeSession(response);
      } catch (error) {
        const message = error instanceof Error ? error.message : "Personal login failed";
        setState({ lastError: message, status: "loginContextSelectionRequired" });
        throw error;
      } finally {
        selectionInFlight = false;
      }
    },
  };
}

/**
 * Resolves the scan-login context from the current H5 URL
 * (`session_key` in the query, `poll_secret` in the fragment) and stores it
 * in `sessionStorage` so the WeChat authorization redirect (which drops the
 * fragment) can still complete the QR session on the callback screen.
 */
export function resolveScanLoginContext(): SdkworkIamH5ScanLoginContext | undefined {
  if (typeof window === "undefined") {
    return undefined;
  }
  const search = new URLSearchParams(window.location.search);
  const sessionKey = trim(search.get("session_key") || search.get("sessionKey") || "");
  if (isBlank(sessionKey)) {
    return readStoredScanLoginContext();
  }
  const fragment = new URLSearchParams((window.location.hash || "").replace(/^#/, ""));
  const pollSecret = trim(fragment.get("poll_secret") || fragment.get("pollSecret") || "");
  const scanToken = trim(
    search.get("scan_token") || search.get("scanToken")
      || fragment.get("scan_token") || fragment.get("scanToken")
      || "",
  );
  const context: SdkworkIamH5ScanLoginContext = {
    oauthAccountId: trim(search.get("oauth_account_id") || search.get("oauthAccountId") || "") || undefined,
    oauthProvider: trim(search.get("oauth_provider") || search.get("oauthProvider") || "") || undefined,
    oauthScope: trim(search.get("oauth_scope") || search.get("oauthScope") || "") || undefined,
    pollSecret: isBlank(pollSecret) ? undefined : pollSecret,
    purpose: trim(search.get("purpose") || "") || undefined,
    scanToken: isBlank(scanToken) ? undefined : scanToken,
    sessionKey,
  };
  storeScanLoginContext(context);
  return context;
}

/** Builds the OAuth `state` value that carries the QR session key. */
export function buildScanLoginOAuthState(
  sessionKey: string,
  providerCode?: string,
  scanToken?: string,
): string {
  const provider = providerCode?.trim();
  if (provider && provider !== WECHAT_PROVIDER) {
    return `${SCAN_LOGIN_PROVIDER_STATE_PREFIX}${provider}:${sessionKey}`;
  }
  const token = scanToken?.trim();
  return token
    ? `${SCAN_LOGIN_STATE_PREFIX}${sessionKey}:${token}`
    : `${SCAN_LOGIN_STATE_PREFIX}${sessionKey}`;
}

/**
 * Extracts the provider code from an OAuth `state` value, if present.
 * Legacy `scan:` states default to `wechat`.
 */
export function readScanLoginProviderFromOAuthState(
  state: string | undefined,
): string | undefined {
  if (!state) {
    return undefined;
  }
  if (state.startsWith(SCAN_LOGIN_PROVIDER_STATE_PREFIX)) {
    const rest = state.slice(SCAN_LOGIN_PROVIDER_STATE_PREFIX.length);
    const provider = rest.split(":").shift()?.trim();
    return isBlank(provider) ? undefined : provider;
  }
  return state.startsWith(SCAN_LOGIN_STATE_PREFIX) ? WECHAT_PROVIDER : undefined;
}

/** Extracts the QR session key from an OAuth `state` value, if present. */
export function readScanLoginSessionKeyFromOAuthState(state: string | undefined): string | undefined {
  if (!state) {
    return undefined;
  }
  let sessionKey: string | undefined;
  if (state.startsWith(SCAN_LOGIN_PROVIDER_STATE_PREFIX)) {
    sessionKey = state
      .slice(SCAN_LOGIN_PROVIDER_STATE_PREFIX.length)
      .split(":")
      [1]?.trim();
  } else if (state.startsWith(SCAN_LOGIN_STATE_PREFIX)) {
    sessionKey = state
      .slice(SCAN_LOGIN_STATE_PREFIX.length)
      .split(":")[0]
      ?.trim();
  }
  return isBlank(sessionKey) ? undefined : sessionKey;
}

/**
 * Extracts the short QR scanner token from a WeChat OAuth state.
 *
 * The H5 login URL-mode flow stores the scan context in sessionStorage, which
 * can be unavailable (private browsing). Carrying the short-lived scanner
 * token in the echoed `state` lets the callback still complete the QR session
 * without the desktop `pollSecret`. Legacy `scan:<sessionKey>` states have no
 * token and still fall back to sessionStorage.
 */
export function readScanLoginScanTokenFromOAuthState(
  state: string | undefined,
): string | undefined {
  if (!state || !state.startsWith(SCAN_LOGIN_STATE_PREFIX)) {
    return undefined;
  }
  const rest = state.slice(SCAN_LOGIN_STATE_PREFIX.length);
  const separator = rest.indexOf(":");
  if (separator < 0) {
    return undefined;
  }
  const scanToken = rest.slice(separator + 1).trim();
  return isBlank(scanToken) ? undefined : scanToken;
}

/**
 * Extracts the QR poll secret from an OAuth `state` value, if present
 * (provider scan login embeds it after the session key).
 */
export function readScanLoginPollSecretFromOAuthState(state: string | undefined): string | undefined {
  if (!state || !state.startsWith(SCAN_LOGIN_PROVIDER_STATE_PREFIX)) {
    return undefined;
  }
  const pollSecret = state
    .slice(SCAN_LOGIN_PROVIDER_STATE_PREFIX.length)
    .split(":")
    .slice(2)
    .join(":")
    .trim();
  return isBlank(pollSecret) ? undefined : pollSecret;
}

function storeScanLoginContext(context: SdkworkIamH5ScanLoginContext): void {
  try {
    window.sessionStorage.setItem(SCAN_LOGIN_STORAGE_KEY, JSON.stringify(context));
  } catch {
    // Storage may be unavailable (private mode); the URL context still works.
  }
}

function readStoredScanLoginContext(): SdkworkIamH5ScanLoginContext | undefined {
  try {
    const raw = window.sessionStorage.getItem(SCAN_LOGIN_STORAGE_KEY);
    if (!raw) {
      return undefined;
    }
    const record = JSON.parse(raw) as Record<string, unknown>;
    const sessionKey = optionalString(record.sessionKey);
    if (!sessionKey) {
      return undefined;
    }
    return {
      oauthAccountId: optionalString(record.oauthAccountId),
      oauthProvider: optionalString(record.oauthProvider),
      oauthScope: optionalString(record.oauthScope),
      pollSecret: optionalString(record.pollSecret),
      purpose: optionalString(record.purpose),
      scanToken: optionalString(record.scanToken),
      sessionKey,
    };
  } catch {
    return undefined;
  }
}

function clearStoredScanLoginContext(): void {
  try {
    window.sessionStorage.removeItem(SCAN_LOGIN_STORAGE_KEY);
  } catch {
    // Ignore storage failures on logout/completion.
  }
}

/**
 * Stores the OAuth flow context before the provider authorization redirect
 * (sessionStorage survives the full redirect round trip). The callback screen
 * reads it to recover the flow mode and escalate silent failures.
 */
export function storeOAuthFlowContext(context: SdkworkIamH5OAuthFlowContext): void {
  try {
    window.sessionStorage.setItem(OAUTH_FLOW_STORAGE_KEY, JSON.stringify(context));
  } catch {
    // Storage may be unavailable (private mode); the callback screen falls
    // back to the explicit consent flow.
  }
}

/** Reads the OAuth flow context stored before the provider redirect. */
export function readOAuthFlowContext(): SdkworkIamH5OAuthFlowContext | undefined {
  try {
    const raw = window.sessionStorage.getItem(OAUTH_FLOW_STORAGE_KEY);
    if (!raw) {
      return undefined;
    }
    const record = JSON.parse(raw) as Record<string, unknown>;
    const mode = record.mode;
    if (mode !== "silent" && mode !== "explicit") {
      return undefined;
    }
    const provider = optionalString(record.provider);
    const redirectUri = optionalString(record.redirectUri);
    if (!provider || !redirectUri) {
      return undefined;
    }
    return { mode, provider, redirectUri };
  } catch {
    return undefined;
  }
}

/** Removes the stored OAuth flow context (single-use; the exchange is one-shot). */
export function clearOAuthFlowContext(): void {
  try {
    window.sessionStorage.removeItem(OAUTH_FLOW_STORAGE_KEY);
  } catch {
    // Ignore storage failures on completion.
  }
}

/**
 * Marks the automatic WeChat authorization as blocked. Called when an OAuth
 * attempt ended in error so the login screen does not re-trigger the silent
 * redirect on the next page load (deny → back to sign in → auto redirect
 * would otherwise loop forever).
 */
export function blockWechatAutoAuthorization(): void {
  try {
    window.sessionStorage.setItem(WECHAT_AUTO_BLOCKED_STORAGE_KEY, "1");
  } catch {
    // Storage may be unavailable; the automatic redirect stays enabled.
  }
}

/** Clears the WeChat auto-authorization block (manual entry or success). */
export function clearWechatAutoAuthorizationBlock(): void {
  try {
    window.sessionStorage.removeItem(WECHAT_AUTO_BLOCKED_STORAGE_KEY);
  } catch {
    // Ignore storage failures.
  }
}

/** Returns whether the automatic WeChat authorization is currently blocked. */
export function isWechatAutoAuthorizationBlocked(): boolean {
  try {
    return window.sessionStorage.getItem(WECHAT_AUTO_BLOCKED_STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

/**
 * Requests an OAuth authorization URL through the IAM app-api
 * `oauth.authorizationUrls.create` surface (no raw HTTP).
 */
async function requestOAuthAuthorizationUrl(
  service: SdkworkIamService,
  input: {
    accountId?: string;
    bindingContinuationToken?: string;
    provider: string;
    redirectUri: string;
    scope?: SdkworkIamH5OAuthScope;
    state?: string;
  },
): Promise<string> {
  const response = await service.oauth.authorizationUrls.create({
    ...(input.accountId ? { accountId: input.accountId } : {}),
    ...(isBlank(input.bindingContinuationToken)
      ? {}
      : { bindingContinuationToken: input.bindingContinuationToken }),
    provider: input.provider,
    redirectUri: input.redirectUri,
    ...(isBlank(input.scope) ? {} : { scope: input.scope }),
    ...(isBlank(input.state) ? {} : { state: input.state }),
  });
  const record = response && typeof response === "object" ? response as Record<string, unknown> : {};
  const authUrl = optionalString(record.authUrl) || optionalString(record.url);
  if (!authUrl) {
    throw new Error("IAM OAuth authorization URL is missing");
  }
  return authUrl;
}

/**
 * Removes the scan-login parameters from the current H5 URL after the QR
 * session was completed, so a reload or back-navigation cannot re-submit
 * the completion (which would otherwise rotate the issued session).
 */
export function clearScanLoginUrlContext(): void {
  if (typeof window === "undefined") {
    return;
  }
  try {
    const search = new URLSearchParams(window.location.search);
    search.delete("session_key");
    search.delete("sessionKey");
    search.delete("scan_source");
    search.delete("purpose");
    const nextSearch = search.toString();
    const nextUrl = `${window.location.pathname}${nextSearch ? `?${nextSearch}` : ""}${window.location.hash}`;
    window.history.replaceState(null, "", nextUrl);
  } catch {
    // Best-effort; the backend completion is idempotent as a fallback.
  }
}

function readProviderRecords(value: unknown): Array<Record<string, unknown>> {
  if (Array.isArray(value)) {
    return value.filter((item) => item && typeof item === "object") as Array<Record<string, unknown>>;
  }
  const record = value && typeof value === "object" ? value as Record<string, unknown> : {};
  const candidates = [record.data, record.items, record.records, record.providers];
  for (const candidate of candidates) {
    if (Array.isArray(candidate)) {
      return candidate.filter((item) => item && typeof item === "object") as Array<Record<string, unknown>>;
    }
  }
  return [];
}

function readBoolean(...values: unknown[]): boolean | undefined {
  for (const value of values) {
    if (typeof value === "boolean") {
      return value;
    }
  }
  return undefined;
}

/**
 * Reads the ownership-proof challenge the IAM backend returns instead of a
 * session. Handles both the unwrapped generated-SDK item and a raw envelope so
 * the controller does not depend on one transport hop.
 */
function readLoginBindingChallenge(
  value: unknown,
): SdkworkIamH5LoginBindingChallenge | undefined {
  const outer = asRecord(value);
  const data = asRecord(outer.data);
  const item = asRecord(data.item);
  const record = Object.keys(item).length > 0 ? item : Object.keys(data).length > 0 ? data : outer;
  const challengeType = optionalString(record.challengeType) || optionalString(record.challenge_type);
  if (challengeType !== "LOGIN_BINDING_REQUIRED") {
    return undefined;
  }
  const continuationToken =
    optionalString(record.continuationToken)
    || optionalString(record.continuation_token);
  if (!continuationToken) {
    return undefined;
  }
  const binding = firstRecord(record.binding);
  const stringList = (entry: unknown): string[] =>
    Array.isArray(entry)
      ? entry.map((value) => optionalString(value)).filter((value): value is string => Boolean(value))
      : [];
  const expiresAt = typeof record.expiresAt === "number"
    ? record.expiresAt
    : typeof record.expires_at === "number"
      ? record.expires_at
      : undefined;
  return {
    challengeType,
    continuationToken,
    ...(expiresAt === undefined ? {} : { expiresAt }),
    ...(optionalString(binding.phase) ? { phase: optionalString(binding.phase) } : {}),
    requiredChannels: stringList(
      binding.requiredChannels ?? binding.required_channels,
    ),
    boundChannels: stringList(binding.boundChannels ?? binding.bound_channels),
    missingChannels: stringList(
      binding.missingChannels ?? binding.missing_channels,
    ),
  };
}

function readOAuthContactChallenge(
  value: unknown,
): SdkworkIamH5OAuthContactChallenge | undefined {
  const outer = asRecord(value);
  const data = asRecord(outer.data);
  const item = asRecord(data.item);
  const record = Object.keys(item).length > 0 ? item : Object.keys(data).length > 0 ? data : outer;
  const challengeType = optionalString(record.challengeType) || optionalString(record.challenge_type);
  if (
    challengeType !== "OAUTH_PHONE_BINDING_REQUIRED"
    && challengeType !== "OAUTH_EMAIL_BINDING_REQUIRED"
  ) {
    return undefined;
  }
  const continuationToken =
    optionalString(record.continuationToken)
    || optionalString(record.continuation_token);
  if (!continuationToken) {
    return undefined;
  }
  const association = firstRecord(
    record.contactAssociation,
    record.contact_association,
    record.phoneAssociation,
    record.phone_association,
  );
  const rawChannel = optionalString(record.channel) || optionalString(association.channel);
  const channel = challengeType === "OAUTH_EMAIL_BINDING_REQUIRED" || rawChannel === "email"
    ? "email"
    : "phone";
  const expiresAt = typeof record.expiresAt === "number"
    ? record.expiresAt
    : typeof record.expires_at === "number"
      ? record.expires_at
      : undefined;
  return {
    challengeType,
    channel,
    continuationToken,
    ...(expiresAt === undefined ? {} : { expiresAt }),
    ...(optionalString(record.maskedEmail) || optionalString(association.maskedEmail)
      ? { maskedEmail: optionalString(record.maskedEmail) || optionalString(association.maskedEmail) }
      : {}),
    ...(optionalString(record.maskedPhone) || optionalString(association.maskedPhone)
      ? { maskedPhone: optionalString(record.maskedPhone) || optionalString(association.maskedPhone) }
      : {}),
    ...(optionalString(record.reason) || optionalString(association.reason)
      ? { reason: optionalString(record.reason) || optionalString(association.reason) }
      : {}),
    ...(optionalString(association.verificationCodeScene)
      ? { verificationCodeScene: optionalString(association.verificationCodeScene) }
      : challengeType === "OAUTH_EMAIL_BINDING_REQUIRED"
        ? { verificationCodeScene: "OAUTH_EMAIL_BINDING" }
        : { verificationCodeScene: "OAUTH_PHONE_BINDING" }),
  };
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {};
}

function firstRecord(...values: unknown[]): Record<string, unknown> {
  for (const value of values) {
    const record = asRecord(value);
    if (Object.keys(record).length > 0) {
      return record;
    }
  }
  return {};
}

function toSession(value: unknown): SdkworkIamH5AuthSession {
  const record = value && typeof value === "object" ? value as Record<string, unknown> : {};
  return {
    accessToken: optionalString(record.accessToken) || optionalString(record.access_token),
    authToken: optionalString(record.authToken) || optionalString(record.auth_token),
    refreshToken: optionalString(record.refreshToken) || optionalString(record.refresh_token),
    sessionId: optionalString(record.sessionId) || optionalString(record.session_id),
    userId: optionalString(record.userId) || optionalString(record.user_id),
  };
}

function optionalString(value: unknown): string | undefined {
  if (value === undefined || value === null) {
    return undefined;
  }
  const normalized = trim(String(value));
  return isBlank(normalized) ? undefined : normalized;
}
