import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChevronLeft } from "lucide-react";
import {
  resolveSdkworkAuthAccountTypesForAction,
  resolveSdkworkAuthSurfacePolicy,
  type SdkworkAuthResolvedAccountScopePolicy,
} from "@sdkwork/iam-contracts";

import { useSdkworkIamH5AuthMessages } from "../i18n";
import type {
  SdkworkIamH5AuthController,
  SdkworkIamH5AuthMode,
  SdkworkIamH5AuthRuntimeConfig,
  SdkworkIamH5AuthSession,
  SdkworkIamH5OAuthFlowMode,
  SdkworkIamH5ScanLoginContext,
} from "../types/auth-h5-types";
import { IAM_H5_AUTH_ROUTES } from "../types/auth-h5-types";
import {
  buildScanLoginOAuthState,
  clearScanLoginUrlContext,
  isWechatAutoAuthorizationBlocked,
  resolveSdkworkIamH5VerifyType,
  SDKWORK_IAM_H5_AUTH_VERIFICATION_UNAVAILABLE_MESSAGE,
} from "../services/auth-h5-controller";
import { SdkworkIamH5AuthFooter } from "../components/AuthFooter";
import { SdkworkIamH5AuthFormFields } from "../components/AuthFormFields";
import { SdkworkIamH5AuthHeader } from "../components/AuthHeader";
import { SdkworkIamH5AuthModeLinks } from "../components/AuthModeLinks";
import { SdkworkIamH5AuthPrimaryButton } from "../components/AuthPrimaryButton";
import { SdkworkIamH5AuthTermsModal } from "../components/TermsModal";
import { SdkworkIamH5AuthThirdPartyLogin } from "../components/ThirdPartyLogin";
import { SdkworkIamH5AuthLoginContextSelectionScreen } from "./AuthLoginContextSelectionScreen";
import { SdkworkIamH5AuthLoginBindingScreen } from "./AuthLoginBindingScreen";

const WECHAT_PROVIDER = "wechat";
const CODE_COUNTDOWN_SECONDS = 60;

/**
 * Mobile H5 login/register screen following the SDKWork mobile auth design:
 * password login, code login, phone registration and password recovery are
 * available through the mode switcher; the footer requires reading and
 * agreeing to the terms before submitting.
 *
 * When opened from a URL scan-login QR code (`session_key` query +
 * `poll_secret` fragment), a successful login completes the QR session so the
 * desktop login page can finish:
 * - WeChat in-app browser with the `wechat` provider available → redirects to
 *   the WeChat web-authorization page automatically;
 * - otherwise the password form (and a manual WeChat login button) is shown.
 */
export function SdkworkIamH5AuthLoginScreen({
  controller,
  initialMode,
  onAuthenticated,
  onContextSelectionRequired,
  onScanLoginCompleted,
  onThirdPartyLogin,
  onBack,
  oauthCallbackPath,
  runtimeConfig,
  fixedAccountType,
}: SdkworkIamH5AuthLoginScreenProps) {
  const messages = useSdkworkIamH5AuthMessages();
  const resolvedOAuthCallbackPath = oauthCallbackPath?.trim() || IAM_H5_AUTH_ROUTES.callbackPath;
  // A mode is both a UI state and a route: `/auth/register` and
  // `/auth/forgot-password` mount this screen with the matching `initialMode`, so
  // the three flows stay one implementation while each stays addressable and
  // deep-linkable. The mode switcher then continues from that entry point.
  const loginMethods = runtimeConfig?.loginMethods;
  const passwordLoginEnabled = loginMethods === undefined || loginMethods.includes("password");
  const codeLoginEnabled = loginMethods === undefined
    || loginMethods.includes("emailCode")
    || loginMethods.includes("phoneCode");
  const registerMethods = runtimeConfig?.registerMethods;
  const registerEnabled = registerMethods === undefined || registerMethods.length > 0;
  const recoveryMethods = runtimeConfig?.recoveryMethods;
  const recoveryEnabled = recoveryMethods === undefined || recoveryMethods.length > 0;
  const oauthLoginEnabled = runtimeConfig?.oauthLoginEnabled ?? true;
  const verificationPolicy = runtimeConfig?.verificationPolicy;
  const isModeEnabled = (candidate: SdkworkIamH5AuthMode): boolean => {
    switch (candidate) {
      case "login-pwd":
        return passwordLoginEnabled;
      case "login-code":
        return codeLoginEnabled;
      case "register":
        return registerEnabled;
      case "forgot":
        return recoveryEnabled;
    }
  };
  const defaultLoginMode: SdkworkIamH5AuthMode = passwordLoginEnabled
    ? "login-pwd"
    : codeLoginEnabled
      ? "login-code"
      : "login-pwd";
  const scanContext = useMemo(() => controller.resolveScanLoginContext(), [controller]);
  const resolvedInitialMode: SdkworkIamH5AuthMode = (() => {
    const requested = scanContext?.purpose === "register"
      ? "register"
      : initialMode ?? defaultLoginMode;
    if (isModeEnabled(requested)) {
      return requested;
    }
    for (const candidate of [defaultLoginMode, "login-code", "register", "forgot"] as const) {
      if (isModeEnabled(candidate)) {
        return candidate;
      }
    }
    return "login-pwd";
  })();
  const [mode, setMode] = useState<SdkworkIamH5AuthMode>(resolvedInitialMode);

  const [account, setAccount] = useState("");
  const [organizationName, setOrganizationName] = useState("");
  const [accountType, setAccountType] = useState<"personal" | "enterprise">("personal");
  const [password, setPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [code, setCode] = useState("");
  const [agreed, setAgreed] = useState(true);
  const [showPwd, setShowPwd] = useState(false);
  const [showTerms, setShowTerms] = useState<string | null>(null);

  const [countdown, setCountdown] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | undefined>();
  const [challenge, setChallenge] = useState<NonNullable<ReturnType<SdkworkIamH5AuthController["getState"]>["challenge"]> | undefined>();
  const [loginBindingChallenge, setLoginBindingChallenge] = useState<
    NonNullable<ReturnType<SdkworkIamH5AuthController["getState"]>["loginBindingChallenge"]> | undefined
  >();
  const [completed, setCompleted] = useState(false);

  const [wechatRedirecting, setWechatRedirecting] = useState(false);
  const [ssoError, setSsoError] = useState<string>();
  const ssoStartAttemptedRef = useRef(false);
  // The application binding owns the official-account scope. `base` logs a
  // follower in silently; `userinfo` shows WeChat's consent page. The default
  // stays the historical silent flow when no binding exists.
  // A manual WeChat entry click starts the explicit consent flow unless the
  // provider discovery explicitly reports a silent (`base`) binding.
  const [wechatLoginScope, setWechatLoginScope] = useState<"base" | "userinfo">("userinfo");

  const registerChannel = resolveH5RegisterChannel(account, registerMethods);
  const configuredAccountScopePolicy = runtimeConfig?.accountScopePolicy;
  const [remoteAccountScopePolicy, setRemoteAccountScopePolicy] = useState<SdkworkAuthResolvedAccountScopePolicy | null>(null);
  const [accountScopePolicyStatus, setAccountScopePolicyStatus] = useState<
    "loading" | "resolved" | "fallback" | "error"
  >("loading");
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
  }, [configuredAccountScopePolicy, controller]);
  const accountScopePolicy = remoteAccountScopePolicy ?? configuredAccountScopePolicy;
  const surfacePolicy = useMemo(
    () => (accountScopePolicy ? resolveSdkworkAuthSurfacePolicy(accountScopePolicy) : null),
    [accountScopePolicy],
  );
  const loginAccountTypes = useMemo<Array<"personal" | "enterprise">>(
    () => {
      const allowed: Array<"personal" | "enterprise"> = surfacePolicy
        ? resolveSdkworkAuthAccountTypesForAction(surfacePolicy, "login")
        : fixedAccountType === undefined ? [] : [fixedAccountType];
      return allowed.filter(
        (accountType) => fixedAccountType === undefined || accountType === fixedAccountType,
      );
    },
    [fixedAccountType, surfacePolicy],
  );
  const registerAccountTypes = useMemo<Array<"personal" | "enterprise">>(
    () => {
      const allowed: Array<"personal" | "enterprise"> = surfacePolicy
        ? resolveSdkworkAuthAccountTypesForAction(surfacePolicy, "register")
        : ["personal", "enterprise"];
      return allowed.filter(
        (accountType) => fixedAccountType === undefined || accountType === fixedAccountType,
      );
    },
    [fixedAccountType, surfacePolicy],
  );
  const lockedAccountUnavailable = fixedAccountType !== undefined
    && surfacePolicy !== null
    && loginAccountTypes.length === 0;
  const effectiveLoginAccountType = loginAccountTypes.includes(accountType)
    ? accountType
    : (loginAccountTypes[0] ?? "personal");
  const includeLoginAccountType = (surfacePolicy !== null && loginAccountTypes.length > 0)
    || fixedAccountType !== undefined;
  const effectiveRegisterAccountType = registerAccountTypes.includes(accountType)
    ? accountType
    : (registerAccountTypes[0] ?? "personal");
  const accountScopeUnavailable = accountScopePolicyStatus === "error"
    || lockedAccountUnavailable
    || (surfacePolicy !== null && !surfacePolicy.available);
  const registerVerificationRequired = mode === "register"
    && registerChannel !== undefined
    && registerChannel !== "username"
    && (verificationPolicy === undefined || (
      registerChannel === "email"
        ? verificationPolicy.emailRegistrationVerificationRequired
        : verificationPolicy.phoneRegistrationVerificationRequired
    ));
  const codeLoginChannelEnabled = loginMethods === undefined
    || loginMethods.includes(account.includes("@") ? "emailCode" : "phoneCode");
  const recoveryChannelEnabled = recoveryMethods === undefined
    || recoveryMethods.includes(account.includes("@") ? "email" : "phone");

  useEffect(() => {
    let timer: ReturnType<typeof setInterval> | null = null;
    if (countdown > 0) {
      timer = setInterval(() => setCountdown((value) => value - 1), 1000);
    }
    return () => {
      if (timer) {
        clearInterval(timer);
      }
    };
  }, [countdown]);

  const showError = useCallback((message: string) => {
    setError(message);
  }, []);

  const requireContextSelection = useCallback((
    nextChallenge: NonNullable<ReturnType<SdkworkIamH5AuthController["getState"]>["challenge"]>,
  ) => {
    setChallenge(nextChallenge);
    onContextSelectionRequired?.();
  }, [onContextSelectionRequired]);

  const redirectToWechatAuthorization = useCallback(async (
    mode: SdkworkIamH5OAuthFlowMode = "silent",
  ) => {
    if (typeof window === "undefined") {
      return;
    }
    setWechatRedirecting(true);
    setError(undefined);
    const redirectUri = `${window.location.origin}${resolvedOAuthCallbackPath}`;
    const state = scanContext
      ? buildScanLoginOAuthState(scanContext.sessionKey, undefined, scanContext.scanToken)
      : undefined;
    try {
      await controller.beginOAuthAuthorization({
        ...(scanContext?.oauthAccountId ? { accountId: scanContext.oauthAccountId } : {}),
        mode,
        provider: WECHAT_PROVIDER,
        redirectUri,
        state,
      });
    } catch (redirectError) {
      setWechatRedirecting(false);
      showError(resolveAuthErrorMessage(redirectError, messages.toasts.operationFailed));
    }
  }, [controller, resolvedOAuthCallbackPath, scanContext, showError]);

  // Auto-redirect when the page is opened inside the WeChat in-app browser
  // and the WeChat provider is enabled for this tenant. The attempt is
  // silent (`snsapi_base`): followers are logged in without any consent
  // page; non-followers still see WeChat's simple authorize page and, on
  // failure, the callback screen offers the explicit consent flow. The
  // attempt is tracked in a ref so a failed redirect (provider disabled /
  // network error) does not re-trigger the effect and cause an infinite
  // redirect loop — and a previous failure block (see
  // `blockWechatAutoAuthorization`) keeps a user who denied the page from
  // being re-sent to WeChat on every page load.
  const autoRedirectAttemptedRef = useRef(false);
  useEffect(() => {
    let cancelled = false;
    if (
      !isWechatBrowser() ||
      wechatRedirecting ||
      autoRedirectAttemptedRef.current ||
      isWechatAutoAuthorizationBlocked()
    ) {
      return undefined;
    }
    autoRedirectAttemptedRef.current = true;
    void controller.listOAuthProviders()
      .then((providers) => {
        if (cancelled) {
          return;
        }
        const wechat = providers.find((provider) => provider.providerCode === WECHAT_PROVIDER);
        if (wechat) {
          const preferredScope = scanContext?.oauthScope
            || (wechat.loginScope === "userinfo" ? "userinfo" : "base");
          setWechatLoginScope(preferredScope === "userinfo" ? "userinfo" : "base");
          if (preferredScope === "userinfo") {
            void redirectToWechatAuthorization("explicit");
          } else {
            void redirectToWechatAuthorization("silent");
          }
        }
      })
      .catch(() => {
        // Provider discovery is best-effort; fall back to the manual form.
      });
    return () => {
      cancelled = true;
    };
  }, [controller, redirectToWechatAuthorization, wechatRedirecting]);

  const loginEntryState = runtimeConfig?.loginEntry?.state;
  useEffect(() => {
    if (loginEntryState !== "SSO") {
      ssoStartAttemptedRef.current = false;
      return;
    }
    if (ssoStartAttemptedRef.current || typeof window === "undefined") {
      return;
    }
    ssoStartAttemptedRef.current = true;
    setSsoError(undefined);
    void controller.beginOAuthAuthorization({
      mode: "silent",
      provider: "sdkwork",
      redirectUri: `${window.location.origin}${resolvedOAuthCallbackPath}`,
    }).catch((error: unknown) => {
      setSsoError(resolveAuthErrorMessage(error, messages.toasts.operationFailed));
    });
  }, [
    controller,
    loginEntryState,
    messages.toasts.operationFailed,
    resolvedOAuthCallbackPath,
  ]);

  const handleSendCode = useCallback(async () => {
    if (!account) {
      showError(messages.toasts.enterAccount);
      return;
    }
    setError(undefined);
    const scene = mode === "login-code" ? "LOGIN" : mode === "register" ? "REGISTER" : "RESET_PASSWORD";
    try {
      await controller.sendVerificationCode({
        scene,
        target: account,
        verifyType: resolveSdkworkIamH5VerifyType(account),
      });
      setCountdown(CODE_COUNTDOWN_SECONDS);
      showError(messages.toasts.codeSent);
    } catch (sendError) {
      const message = resolveAuthErrorMessage(sendError, messages.toasts.operationFailed);
      showError(
        message === SDKWORK_IAM_H5_AUTH_VERIFICATION_UNAVAILABLE_MESSAGE
          ? messages.toasts.verificationUnavailable
          : message,
      );
    }
  }, [account, controller, messages, mode, showError]);

  const finishScanLogin = useCallback(async (
    sessionKey: string,
    pollSecret?: string,
    scanToken?: string,
  ) => {
    if (!pollSecret && !scanToken) {
      showError("Scan login credential is missing; please re-scan from the desktop login page");
      return;
    }
    setLoading(true);
    setError(undefined);
    try {
      await controller.completeScanLogin({ pollSecret, scanToken, sessionKey });
      clearScanLoginUrlContext();
      setCompleted(true);
      onScanLoginCompleted?.();
    } catch (completionError) {
      showError(resolveAuthErrorMessage(completionError, messages.toasts.operationFailed));
    } finally {
      setLoading(false);
    }
  }, [controller, messages, onScanLoginCompleted, showError]);

  const handleAuthenticated = useCallback(async (session: SdkworkIamH5AuthSession) => {
    if (scanContext) {
      await finishScanLogin(
        scanContext.sessionKey,
        scanContext.pollSecret,
        scanContext.scanToken,
      );
      return;
    }
    onAuthenticated?.(session);
  }, [finishScanLogin, onAuthenticated, scanContext]);

  const handleSubmit = useCallback(async () => {
    if (!agreed) {
      showError(messages.toasts.agreeTermsFirst);
      return;
    }
    if (!account) {
      showError(messages.toasts.enterValidAccount);
      return;
    }

    setLoading(true);
    setError(undefined);
    try {
      if (mode === "login-pwd") {
        if (!password) {
          showError(messages.toasts.enterPassword);
          return;
        }
        const result = await controller.login({
          ...(includeLoginAccountType ? { accountType: effectiveLoginAccountType } : {}),
          password,
          username: account,
        });
        if (result.kind === "loginContextSelectionRequired") {
          requireContextSelection(result.challenge);
          return;
        }
        if (result.kind === "loginBindingRequired") {
          setLoginBindingChallenge(result.challenge);
          return;
        }
        if (result.kind !== "session") {
          showError(messages.toasts.operationFailed);
          return;
        }
        await handleAuthenticated(result.session);
      } else if (mode === "login-code") {
        if (!codeLoginChannelEnabled) {
          showError(messages.toasts.enterValidAccount);
          return;
        }
        if (!code) {
          showError(messages.toasts.enterCode);
          return;
        }
        const result = await controller.loginWithCode({
          ...(includeLoginAccountType ? { accountType: effectiveLoginAccountType } : {}),
          code,
          target: account,
        });
        if (result.kind === "loginContextSelectionRequired") {
          requireContextSelection(result.challenge);
          return;
        }
        if (result.kind === "loginBindingRequired") {
          setLoginBindingChallenge(result.challenge);
          return;
        }
        if (result.kind !== "session") {
          showError(messages.toasts.operationFailed);
          return;
        }
        await handleAuthenticated(result.session);
      } else if (mode === "register") {
        if (registerChannel === undefined) {
          showError(messages.toasts.enterValidAccount);
          return;
        }
        if (registerVerificationRequired && !code) {
          showError(messages.toasts.enterCode);
          return;
        }
        if (effectiveRegisterAccountType === "enterprise" && !organizationName.trim()) {
          showError(messages.toasts.enterOrganizationName);
          return;
        }
        if (!password) {
          showError(messages.toasts.enterPassword);
          return;
        }
        if (!confirmPassword) {
          showError(messages.toasts.enterPassword);
          return;
        }
        if (confirmPassword !== password) {
          showError(messages.toasts.passwordMismatch);
          return;
        }
        const result = await controller.register({
          account,
          accountType: effectiveRegisterAccountType,
          ...(effectiveRegisterAccountType === "enterprise"
            ? { organizationName: organizationName.trim() }
            : {}),
          ...(registerVerificationRequired ? { code } : {}),
          password,
          confirmPassword,
        });
        if (result.kind === "loginContextSelectionRequired") {
          requireContextSelection(result.challenge);
          return;
        }
        if (result.kind === "loginBindingRequired") {
          setLoginBindingChallenge(result.challenge);
          return;
        }
        if (result.kind !== "session") {
          showError(messages.toasts.operationFailed);
          return;
        }
        await handleAuthenticated(result.session);
      } else if (mode === "forgot") {
        if (!recoveryChannelEnabled) {
          showError(messages.toasts.enterValidAccount);
          return;
        }
        if (!code) {
          showError(messages.toasts.enterCode);
          return;
        }
        if (!password) {
          showError(messages.toasts.enterNewPassword);
          return;
        }
        await controller.resetPassword({ account, code, newPassword: password });
        showError(messages.toasts.passwordResetSuccess);
        setMode("login-pwd");
      }
    } catch (submitError) {
      showError(resolveAuthErrorMessage(submitError, messages.toasts.operationFailed));
    } finally {
      setLoading(false);
    }
  }, [
    account,
    agreed,
    code,
    codeLoginChannelEnabled,
    confirmPassword,
    controller,
    handleAuthenticated,
    messages,
    mode,
    password,
    recoveryChannelEnabled,
    registerChannel,
    registerVerificationRequired,
    requireContextSelection,
    showError,
  ]);

  const handleThirdPartyLogin = useCallback((platform: string) => {
    if (!agreed) {
      showError(messages.toasts.agreeTermsFirst);
      return;
    }
    if (onThirdPartyLogin) {
      onThirdPartyLogin(platform);
      return;
    }
    if (platform === WECHAT_PROVIDER || platform === messages.thirdParty.wechat) {
      if (!isWechatBrowser()) {
        // WeChat official-account web authorization only runs inside the
        // WeChat in-app browser; sending the user to open.weixin.qq.com from
        // Safari/Chrome would dead-end on "请在微信客户端打开".
        showError(messages.oauth.wechatBrowserRequired);
        return;
      }
      // Host did not take over the entry. Respect the application's configured
      // scope: `userinfo` opens WeChat's consent page, `base` stays silent.
      void redirectToWechatAuthorization(wechatLoginScope === "userinfo" ? "explicit" : "silent");
      return;
    }
    showError(`${platform}${messages.thirdParty.unavailableHint}`);
  }, [agreed, messages, onThirdPartyLogin, redirectToWechatAuthorization, showError, wechatLoginScope]);

  const changeMode = useCallback((nextMode: SdkworkIamH5AuthMode) => {
    setMode(nextMode);
    setAccount("");
    setPassword("");
    setCode("");
    setError(undefined);
  }, []);

  const isFormValid =
    account.length > 0 &&
    (mode === "login-pwd"
      ? password.length > 0
      : mode === "login-code"
        ? code.length > 0
        : mode === "register"
          ? password.length > 0
            && confirmPassword.length > 0
            && (effectiveRegisterAccountType !== "enterprise" || organizationName.trim().length > 0)
            && (!registerVerificationRequired || code.length > 0)
          : code.length > 0 && password.length > 0) &&
    agreed;

  if (loginEntryState === "SSO" || loginEntryState === "UNAVAILABLE") {
    const message = ssoError
      ?? (loginEntryState === "UNAVAILABLE" ? messages.toasts.operationFailed : "");
    return (
      <div
        aria-busy={message === ""}
        aria-live="polite"
        className="flex min-h-[60vh] items-center justify-center px-6"
        data-sdkwork-h5-auth-sso-entry={loginEntryState}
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
        className="flex min-h-[60vh] items-center justify-center px-6"
        data-sdkwork-h5-auth-policy-unavailable="true"
        role="alert"
      >
        <p className="max-w-md text-center text-sm text-[var(--sdk-color-text-secondary)]">
          {messages.toasts.operationFailed}
        </p>
      </div>
    );
  }

  if (loginBindingChallenge) {
    return (
      <SdkworkIamH5AuthLoginBindingScreen
        challenge={loginBindingChallenge}
        controller={controller}
        oauthCallbackPath={resolvedOAuthCallbackPath}
        onBack={() => {
          setLoginBindingChallenge(undefined);
          setError(undefined);
        }}
        onResolved={(result) => {
          if (result.kind === "session") {
            setLoginBindingChallenge(undefined);
            void handleAuthenticated(result.session);
            return;
          }
          if (result.kind === "loginContextSelectionRequired") {
            setLoginBindingChallenge(undefined);
            requireContextSelection(result.challenge);
            return;
          }
          if (result.kind === "loginBindingRequired") {
            setLoginBindingChallenge(result.challenge);
            return;
          }
          showError(messages.toasts.operationFailed);
        }}
      />
    );
  }

  if (challenge) {
    return (
      <SdkworkIamH5AuthLoginContextSelectionScreen
        challenge={challenge}
        controller={controller}
        errorMessage={error}
        onAuthenticated={(session) => {
          setChallenge(undefined);
          void handleAuthenticated(session);
        }}
        onCancel={() => {
          setChallenge(undefined);
          setError(undefined);
        }}
      />
    );
  }

  if (completed) {
    return (
      <ScanLoginCompletedNotice
        description={messages.scanLogin.completedDescription}
        onBackToForm={() => setCompleted(false)}
        title={messages.scanLogin.completedTitle}
      />
    );
  }

  return (
    <div className="sdkwork-iam-h5-auth-surface relative flex min-h-[100dvh] flex-col overflow-y-auto pb-[env(safe-area-inset-bottom,0px)]">
      {onBack ? (
        <button
          type="button"
          onClick={onBack}
          aria-label={messages.links.backToPrevious}
          className="absolute left-4 top-[calc(env(safe-area-inset-top,0px)+0.9rem)] z-20 flex h-11 w-11 items-center justify-center rounded-full border border-white/15 bg-white/10 text-white transition-opacity active:opacity-70"
        >
          <ChevronLeft className="h-5 w-5" aria-hidden />
        </button>
      ) : null}
      <div className="flex min-h-[500px] flex-1 flex-col justify-center px-8 pb-8 pt-[calc(2rem+env(safe-area-inset-top,0px))]">
        <SdkworkIamH5AuthHeader mode={mode} />

        <div aria-busy={loading} className="flex w-full flex-col">
          <div aria-live="polite" className="sr-only" role="status">
            {loading ? messages.actions.pleaseWait : ""}
          </div>
          <SdkworkIamH5AuthFormFields
            mode={mode}
            account={account}
            accountType={mode === "register" ? effectiveRegisterAccountType : effectiveLoginAccountType}
            accountTypes={mode === "register" ? registerAccountTypes : mode === "forgot" ? [] : loginAccountTypes}
            onAccountTypeChange={setAccountType}
            onOrganizationNameChange={setOrganizationName}
            organizationName={organizationName}
            registerAccountTypes={registerAccountTypes}
            setAccount={setAccount}
            password={password}
            setPassword={setPassword}
            code={code}
            setCode={setCode}
            confirmPassword={confirmPassword}
            setConfirmPassword={setConfirmPassword}
            showPwd={showPwd}
            setShowPwd={setShowPwd}
            countdown={countdown}
            handleSendCode={() => void handleSendCode()}
            registerCodeRequired={registerVerificationRequired}
          />

          {error ? (
            <p className="mt-5 text-center text-[14px] text-[#EF4444]" role="alert">
              {error}
            </p>
          ) : null}

          <div className="mt-8 flex flex-col gap-5">
            <SdkworkIamH5AuthPrimaryButton
              disabled={!isFormValid}
              loading={loading}
              mode={mode}
              onClick={() => void handleSubmit()}
            />

            <SdkworkIamH5AuthModeLinks
              defaultLoginMode={defaultLoginMode}
              mode={mode}
              onChangeMode={changeMode}
              showForgotPassword={recoveryEnabled}
              showLoginWithCode={codeLoginEnabled}
              showLoginWithPassword={passwordLoginEnabled}
              showRegister={registerEnabled}
            />

            {oauthLoginEnabled ? (
              <SdkworkIamH5AuthThirdPartyLogin
                controller={controller}
                mode={mode}
                onLogin={handleThirdPartyLogin}
              />
            ) : null}
          </div>
        </div>
      </div>

      <SdkworkIamH5AuthFooter
        agreed={agreed}
        setAgreed={setAgreed}
        setShowTerms={setShowTerms}
      />

      <SdkworkIamH5AuthTermsModal showTerms={showTerms} onClose={() => setShowTerms(null)} />
    </div>
  );
}

function ScanLoginCompletedNotice({
  description,
  onBackToForm,
  title,
}: {
  description: string;
  onBackToForm: () => void;
  title: string;
}) {
  const messages = useSdkworkIamH5AuthMessages();
  return (
    <div className="sdkwork-iam-h5-auth-surface flex h-full flex-col items-center justify-center gap-4 px-8 text-center">
      <h1 className="text-lg font-semibold">{title}</h1>
      <p className="text-sm text-[var(--iam-h5-auth-text-sub)]">{description}</p>
      <button
        type="button"
        className="mt-4 h-12 w-full max-w-[240px] rounded-lg bg-[var(--iam-h5-auth-green)] text-[17px] font-medium text-white transition-all active:scale-[0.98]"
        onClick={onBackToForm}
      >
        {messages.scanLogin.backToForm}
      </button>
    </div>
  );
}

function isWechatBrowser(): boolean {
  if (typeof navigator === "undefined") {
    return false;
  }
  return /MicroMessenger/i.test(navigator.userAgent);
}

/**
 * Keep server-authored business messages, replace transport noise.
 *
 * The SDK surfaces an unreachable edge as `HTTP 404: Not Found` / `Failed to
 * fetch`; those are diagnostics, not copy, so the screen swaps them for the
 * localized generic failure while preserving localized problem details such as
 * a wrong-password message.
 */
function resolveAuthErrorMessage(error: unknown, fallback: string): string {
  if (!(error instanceof Error)) {
    return fallback;
  }
  const message = error.message.trim();
  if (!message) {
    return fallback;
  }
  if (/^HTTP\s+\d{3}\b/i.test(message) || /^(Failed to fetch|NetworkError|Load failed)/i.test(message)) {
    return fallback;
  }
  return message;
}

function resolveH5RegisterChannel(
  account: string,
  methods: SdkworkIamH5AuthRuntimeConfig["registerMethods"],
): "username" | "email" | "phone" | undefined {
  const value = account.trim();
  if (!value) {
    if (methods === undefined || methods.includes("phone")) {
      return "phone";
    }
    return methods.includes("email") ? "email" : undefined;
  }
  if (methods === undefined) {
    return value.includes("@") ? "email" : "phone";
  }
  if (value.includes("@")) {
    return methods.includes("email") ? "email" : undefined;
  }
  if (looksLikeH5Phone(value)) {
    return methods.includes("phone") ? "phone" : undefined;
  }
  return methods.includes("username") ? "username" : undefined;
}

function looksLikeH5Phone(value: string): boolean {
  return /^\+?[0-9][0-9\s-]{5,19}$/.test(value.trim());
}

export interface SdkworkIamH5AuthLoginScreenProps {
  controller: SdkworkIamH5AuthController;
  /**
   * Channel entrypoint lock used by the personal/enterprise channel wrappers.
   * The screen still intersects it with the server-resolved policy; a channel
   * the server disables renders the unavailable state instead of being forced.
   */
  fixedAccountType?: "personal" | "enterprise";
  /**
   * Mode the screen opens in.
   *
   * This is how `/auth/login`, `/auth/register` and `/auth/forgot-password` stay
   * separate addressable routes while sharing one implementation. Defaults to
   * password sign-in.
   */
  initialMode?: SdkworkIamH5AuthMode;
  onAuthenticated?: (session: SdkworkIamH5AuthSession) => void;
  /** Invoked when login requires the explicit personal/organization continuation route. */
  onContextSelectionRequired?: () => void;
  /** Invoked when a scan-login QR session was completed on this device. */
  onScanLoginCompleted?: () => void;
  /**
   * Invoked when a third-party provider entry is activated; the host decides
   * the provider flow (the IM product currently fails closed).
   */
  onThirdPartyLogin?: (platform: string) => void;
  /**
   * Provider callback path the third-party round trip returns to.
   *
   * The path belongs to the site's OAuth client registration, not to the
   * account surface, so a host that keeps OAuth under its own namespace passes
   * it here (the SDKWork website uses `/oauth/callback`). Defaults to
   * `IAM_H5_AUTH_ROUTES.callbackPath` for hosts that have not moved yet.
   */
  oauthCallbackPath?: string;
  /**
   * Back affordance for a host that navigated here from another page.
   *
   * Omitted when the login screen is the entry surface (a direct/deep link), so
   * a first-load login never shows a dead back button.
   */
  onBack?: () => void;
  /**
   * Host-provided auth policy (login/register/recovery methods, verification
   * requirements, third-party login).
   *
   * Omitting it keeps the historical screen. When present, disabled flows are
   * hidden and registration collects a verification code only for a contact
   * channel whose registration verification is required.
   */
  runtimeConfig?: SdkworkIamH5AuthRuntimeConfig;
}
