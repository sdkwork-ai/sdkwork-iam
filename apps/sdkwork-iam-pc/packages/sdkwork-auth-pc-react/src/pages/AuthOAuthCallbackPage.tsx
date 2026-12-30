import {
  startTransition,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  AlertCircle,
  ArrowRight,
  LoaderCircle,
  ShieldCheck,
} from "lucide-react";
import {
  Navigate,
  useLocation,
  useNavigate,
  useParams,
  useSearchParams,
} from "react-router-dom";
import {
  Button,
  SdkworkToaster,
  sdkToast,
} from "@sdkwork/ui-pc-react";
import {
  createSdkworkAuthDarkHeaderStyle,
  createSdkworkAuthLightShellStyle,
  SDKWORK_AUTH_SURFACE_THEME_STYLE,
  mergeSdkworkAuthClassNames,
  mergeSdkworkAuthStyles,
  resolveSdkworkAuthAppearance,
  type SdkworkAuthAppearanceConfig,
} from "../auth-appearance.ts";
import { coalesce } from "@sdkwork/utils";
import { useSdkworkAuthIntl } from "../auth-intl.tsx";
import {
  createAuthRouteCatalog,
  buildSdkworkAuthDesktopLaunchLocation,
  buildSdkworkAuthDesktopLaunchPath,
  isSdkworkDesktopDeepLinkRedirect,
  resolveAuthRedirectTarget,
} from "../auth.ts";
import { storeSdkworkDesktopLaunchRedirect } from "../desktop-launch-handoff.ts";

/**
 * Reads (and clears) the account type stashed on the login page before the
 * provider redirect, so the exchange honors the user's channel choice.
 */
function readStashedOAuthAccountType():
  | "personal"
  | "enterprise"
  | undefined {
  try {
    const stored = window.sessionStorage.getItem("sdkwork.auth.oauthAccountType");
    window.sessionStorage.removeItem("sdkwork.auth.oauthAccountType");
    return stored === "personal" || stored === "enterprise" ? stored : undefined;
  } catch {
    return undefined;
  }
}
import { isSdkworkOAuthHostedPath } from "../oauth-app-paths.ts";
import { buildSdkworkLoginRedirectPath } from "@sdkwork/auth-runtime-pc-react/sessionAuthRedirect";
import {
  buildSdkworkAuthOAuthCallbackUri,
  isConfiguredSdkworkAuthOAuthProvider,
  isSdkworkAuthOAuthLoginEnabled,
  normalizeSdkworkAuthOAuthProvider,
  normalizeSdkworkAuthThirdPartyLoginErrorMessage,
  readSdkworkIdentityErrorMessage,
  resolveSdkworkAuthOAuthProviders,
  resolveSdkworkAuthRequiredLoginScope,
  type SdkworkAuthRuntimeConfig,
} from "../auth-config.ts";
import {
  useSdkworkAuthController,
  useSdkworkAuthControllerState,
  type CreateSdkworkAuthControllerOptions,
  type SdkworkAuthController,
} from "../auth-controller.ts";
import {
  SdkworkAuthLoginBindingRequiredError,
  SdkworkAuthOAuthContactBindingRequiredError,
  SdkworkAuthOrganizationSelectionRequiredError,
  type SdkworkAuthLoginBindingChallenge,
  type SdkworkAuthOAuthContactChallenge,
  type SdkworkAuthOrganizationSelectionChallenge,
} from "../auth-service.ts";
import { SdkworkAuthLoginBindingPanel } from "../components/auth/LoginBindingPanel.tsx";
import { SdkworkAuthOAuthContactBindingPanel } from "../components/auth/OAuthContactBindingPanel.tsx";
import { SdkworkOrganizationSelectionPanel } from "../components/organization-selection-panel.tsx";
import {
  SdkworkAuthPageRouterContextBoundary,
  type SdkworkAuthPageRouterContextMode,
} from "./routerContextBoundary.tsx";

export interface SdkworkAuthOAuthCallbackPageProps {
  appearance?: SdkworkAuthAppearanceConfig;
  basePath?: string;
  controller?: SdkworkAuthController;
  homePath?: string;
  routerContextMode?: SdkworkAuthPageRouterContextMode;
  runtimeConfig?: SdkworkAuthRuntimeConfig;
}

function resolveLoginRoutePath(basePath: string): string {
  return createAuthRouteCatalog(basePath).find((route) => route.id === "login")?.path
    ?? "/auth/login";
}

function buildLoginRoute(
  basePath: string,
  redirectTarget: string,
  homePath: string,
): string {
  const loginRoutePath = resolveLoginRoutePath(basePath);
  if (redirectTarget === homePath) {
    return loginRoutePath;
  }

  return buildSdkworkLoginRedirectPath(loginRoutePath, redirectTarget);
}

interface SdkworkAuthOAuthCallbackPageContentProps extends SdkworkAuthOAuthCallbackPageProps {}

function SdkworkAuthOAuthCallbackPageContent({
  appearance,
  basePath = "/auth",
  controller: providedController,
  homePath = "/dashboard",
  runtimeConfig,
}: SdkworkAuthOAuthCallbackPageContentProps) {
  const { copy } = useSdkworkAuthIntl();
  const resolvedAppearance = resolveSdkworkAuthAppearance(appearance);
  const requiredLoginScope = resolveSdkworkAuthRequiredLoginScope(runtimeConfig?.requiredLoginScope);
  const organizationSelectionCopy = requiredLoginScope === "ORGANIZATION"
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
  const controllerOptions = useMemo<CreateSdkworkAuthControllerOptions>(() => ({}), []);
  const controller = useSdkworkAuthController(providedController, controllerOptions);
  const authState = useSdkworkAuthControllerState(controller);
  const navigate = useNavigate();
  const location = useLocation();
  const { provider } = useParams<{ provider: string }>();
  const [searchParams] = useSearchParams();
  const redirectTarget = resolveAuthRedirectTarget(searchParams.get("redirect"), homePath, basePath);
  const [errorMessage, setErrorMessage] = useState("");
  const [isProcessing, setIsProcessing] = useState(true);
  const [organizationSelectionChallenge, setOrganizationSelectionChallenge] =
    useState<SdkworkAuthOrganizationSelectionChallenge | null>(null);
  const [loginBindingChallenge, setLoginBindingChallenge] =
    useState<SdkworkAuthLoginBindingChallenge | null>(null);
  const [oauthContactChallenge, setOAuthContactChallenge] =
    useState<SdkworkAuthOAuthContactChallenge | null>(null);
  const [organizationSelectionErrorMessage, setOrganizationSelectionErrorMessage] = useState("");
  const [selectingPersonalLogin, setSelectingPersonalLogin] = useState(false);
  const [selectedOrganizationId, setSelectedOrganizationId] = useState("");
  // Synchronous re-entry guard against double-submit racing the single-use
  // continuation token (state updates alone flush too late for same-tick
  // double clicks).
  const selectionInFlightRef = useRef(false);
  const loginRoute = buildLoginRoute(basePath, redirectTarget, homePath);
  const finishCallbackSession = async () => {
    if (pendingDesktopAuthorizationStateId) {
      const completion = await controller.completeOAuthAuthorization(
        pendingDesktopAuthorizationStateId,
      );
      if (isSdkworkDesktopDeepLinkRedirect(completion.redirectUrl)) {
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
    startTransition(() => {
      navigate(redirectTarget, { replace: true });
    });
  };
  // Pending desktop/first-party authorization threaded through the provider
  // round-trip (see buildSdkworkAuthOAuthCallbackUri): the component must
  // stay mounted after the provider session commits until this
  // authorization is completed and the deep-link hand-off (if any) runs.
  const pendingDesktopAuthorizationStateId = isSdkworkOAuthHostedPath(location.pathname)
    ? searchParams.get("oauthAuthorizationStateId")?.trim() || ""
    : "";
  const runtimeOAuthProvidersKey = (runtimeConfig?.oauthProviders ?? []).join("|");
  const configuredProviders = useMemo(
    () => isSdkworkAuthOAuthLoginEnabled(runtimeConfig?.oauthLoginEnabled)
      ? resolveSdkworkAuthOAuthProviders(runtimeConfig?.oauthProviders, runtimeConfig?.oauthProviderRegion)
      : [],
    [runtimeConfig?.oauthLoginEnabled, runtimeConfig?.oauthProviderRegion, runtimeOAuthProvidersKey],
  );
  const configuredProvidersKey = configuredProviders.join("|");

  const handleSelectOrganization = async (organizationId: string) => {
    if (!organizationSelectionChallenge || selectedOrganizationId || selectingPersonalLogin) {
      return;
    }

    // The challenge's organization list is the source of truth for the id; an
    // empty selection is resolved from it rather than submitted as "".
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
      const session = await controller.selectOrganization({
        continuationToken: organizationSelectionChallenge.continuationToken,
        organizationId: resolvedOrganizationId,
      });
      controller.applySession(session);
      setOrganizationSelectionChallenge(null);
      startTransition(() => {
        navigate(redirectTarget, { replace: true });
      });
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
      const session = await controller.selectPersonalLogin({
        continuationToken: organizationSelectionChallenge.continuationToken,
      });
      controller.applySession(session);
      setOrganizationSelectionChallenge(null);
      startTransition(() => {
        navigate(redirectTarget, { replace: true });
      });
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

  useEffect(() => {
    const normalizedProvider = normalizeSdkworkAuthOAuthProvider(provider);
    const providerError = (searchParams.get("error_description") || searchParams.get("error") || "").trim();
    const code = (searchParams.get("code") || "").trim();

    if (!normalizedProvider || !isConfiguredSdkworkAuthOAuthProvider(normalizedProvider, configuredProviders)) {
      setErrorMessage(copy.callback.invalidProvider);
      setIsProcessing(false);
      return undefined;
    }

    if (providerError) {
      setErrorMessage(normalizeSdkworkAuthThirdPartyLoginErrorMessage(providerError, {
        genericProviderError: copy.callback.genericProviderError,
        invalidProvider: copy.callback.invalidProvider,
        providerDenied: copy.callback.providerDenied,
      }));
      setIsProcessing(false);
      return undefined;
    }

    if (!code) {
      setErrorMessage(copy.callback.missingCode);
      setIsProcessing(false);
      return undefined;
    }

    let disposed = false;

    void (async () => {
      try {
        await controller.signInWithOAuth({
          accountType: readStashedOAuthAccountType(),
          code,
          deviceType: "desktop",
          provider: normalizedProvider,
          redirectUri: buildSdkworkAuthOAuthCallbackUri(normalizedProvider, redirectTarget, {
            basePath,
            fallbackRoute: homePath,
          }),
          state: coalesce(searchParams.get("state") ?? undefined),
        });
        if (disposed) {
          return;
        }
        // A provider login that started inside a desktop/first-party
        // authorization must complete that pending authorization and hand
        // the code back to the desktop app — not just navigate in the
        // browser.
        if (pendingDesktopAuthorizationStateId) {
          const completion = await controller.completeOAuthAuthorization(pendingDesktopAuthorizationStateId);
          if (disposed) {
            return;
          }
          if (isSdkworkDesktopDeepLinkRedirect(completion.redirectUrl)) {
            // Keep the one-time code out of the URL/history: the launch page
            // reads it from same-origin session storage; a browser without
            // storage falls back to the query form.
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
        startTransition(() => {
          navigate(redirectTarget, { replace: true });
        });
      } catch (error) {
        if (disposed) {
          return;
        }

        if (error instanceof SdkworkAuthOrganizationSelectionRequiredError) {
          setOrganizationSelectionChallenge(error.challenge);
          setOAuthContactChallenge(null);
          setLoginBindingChallenge(null);
          setOrganizationSelectionErrorMessage("");
          setSelectedOrganizationId("");
          setIsProcessing(false);
          return;
        }
        if (error instanceof SdkworkAuthOAuthContactBindingRequiredError) {
          setOAuthContactChallenge(error.challenge);
          setLoginBindingChallenge(null);
          setOrganizationSelectionChallenge(null);
          setIsProcessing(false);
          return;
        }
        if (error instanceof SdkworkAuthLoginBindingRequiredError) {
          setLoginBindingChallenge(error.challenge);
          setOAuthContactChallenge(null);
          setOrganizationSelectionChallenge(null);
          setIsProcessing(false);
          return;
        }

        const message = readSdkworkIdentityErrorMessage(
          error,
          copy.common.requestFailed,
          {
            organizationLoginRequired: copy.service.organizationLoginRequired,
          },
        );
        const normalizedMessage = normalizeSdkworkAuthThirdPartyLoginErrorMessage(message, {
          genericProviderError: copy.callback.genericProviderError,
          invalidProvider: copy.callback.invalidProvider,
          providerDenied: copy.callback.providerDenied,
        });
        sdkToast.error(normalizedMessage);
        setErrorMessage(normalizedMessage);
        setIsProcessing(false);
      }
    })();

    return () => {
      disposed = true;
    };
  }, [configuredProvidersKey, controller, copy.callback.genericProviderError, copy.callback.invalidProvider, copy.callback.missingCode, copy.callback.providerDenied, copy.common.requestFailed, navigate, provider, redirectTarget, searchParams]);

  if (authState.isAuthenticated && !pendingDesktopAuthorizationStateId) {
    return <Navigate replace to={redirectTarget} />;
  }

  return (
    <>
      <div
        className={mergeSdkworkAuthClassNames(
          "sdkwork-auth-surface relative flex h-[100dvh] min-h-[100dvh] w-full items-center justify-center overflow-hidden bg-zinc-100 p-4 dark:bg-zinc-950 sm:p-8",
          resolvedAppearance?.pageClassName,
        )}
        style={resolvedAppearance?.pageStyle}
      >
      <style>{SDKWORK_AUTH_SURFACE_THEME_STYLE}</style>
      <SdkworkToaster />
      <div
        className={mergeSdkworkAuthClassNames(
          "sdkwork-auth-callback-shell relative z-10 w-full max-w-lg overflow-hidden rounded-3xl bg-white/92 shadow-2xl dark:bg-zinc-900/92",
          resolvedAppearance?.callbackShellClassName,
        )}
        style={mergeSdkworkAuthStyles(
          createSdkworkAuthLightShellStyle(),
          resolvedAppearance?.callbackShellStyle,
        )}
      >
        <div
          className={mergeSdkworkAuthClassNames(
            "border-b border-zinc-200/80 bg-zinc-950 px-8 py-6 text-white dark:border-zinc-800",
            resolvedAppearance?.callbackHeaderClassName,
          )}
          style={mergeSdkworkAuthStyles(
            createSdkworkAuthDarkHeaderStyle(),
            resolvedAppearance?.callbackHeaderStyle,
          )}
        >
          <div className="flex items-center gap-3">
            <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-primary-600/90">
              {isProcessing ? (
                <LoaderCircle className="h-6 w-6 animate-spin" />
              ) : (
                <AlertCircle className="h-6 w-6" />
              )}
            </div>
            <div>
              <div className="text-xs font-semibold uppercase tracking-[0.24em] text-primary-200">
                {copy.callback.badge}
              </div>
              <h1 className="mt-1 text-2xl font-black tracking-tight">
                {isProcessing ? copy.callback.processingTitle : copy.callback.failedTitle}
              </h1>
            </div>
          </div>
        </div>

        <div className="space-y-6 px-8 py-8">
          {oauthContactChallenge ? (
            <SdkworkAuthOAuthContactBindingPanel
              challenge={oauthContactChallenge}
              onAuthenticated={async (session) => {
                setOAuthContactChallenge(null);
                controller.applySession(session);
                await finishCallbackSession();
              }}
              onBindingRequired={(challenge) => {
                setOAuthContactChallenge(null);
                setOrganizationSelectionChallenge(null);
                setLoginBindingChallenge(challenge);
              }}
              onCancel={() => navigate(loginRoute, { replace: true })}
              onOAuthContactChallenge={(challenge) => {
                setLoginBindingChallenge(null);
                setOrganizationSelectionChallenge(null);
                setOAuthContactChallenge(challenge);
              }}
              onOrganizationSelection={(challenge) => {
                setOAuthContactChallenge(null);
                setLoginBindingChallenge(null);
                setOrganizationSelectionChallenge(challenge);
                setOrganizationSelectionErrorMessage("");
                setSelectedOrganizationId("");
                setSelectingPersonalLogin(false);
              }}
              service={controller.service}
            />
          ) : loginBindingChallenge ? (
            <SdkworkAuthLoginBindingPanel
              challenge={loginBindingChallenge}
              oauthRedirectUri={(providerCode) => buildSdkworkAuthOAuthCallbackUri(
                providerCode,
                redirectTarget,
                { basePath, fallbackRoute: homePath },
              )}
              onAuthenticated={async (session) => {
                setLoginBindingChallenge(null);
                controller.applySession(session);
                await finishCallbackSession();
              }}
              onBindingRequired={(challenge) => {
                setOAuthContactChallenge(null);
                setOrganizationSelectionChallenge(null);
                setLoginBindingChallenge(challenge);
              }}
              onCancel={() => navigate(loginRoute, { replace: true })}
              onOrganizationSelection={(challenge) => {
                setOAuthContactChallenge(null);
                setLoginBindingChallenge(null);
                setOrganizationSelectionChallenge(challenge);
                setOrganizationSelectionErrorMessage("");
                setSelectedOrganizationId("");
                setSelectingPersonalLogin(false);
              }}
              service={controller.service}
            />
          ) : organizationSelectionChallenge ? (
            <SdkworkOrganizationSelectionPanel
              challenge={organizationSelectionChallenge}
              copy={organizationSelectionCopy}
              errorMessage={organizationSelectionErrorMessage}
              onCancel={() => {
                if (selectedOrganizationId || selectingPersonalLogin) {
                  return;
                }
                setOrganizationSelectionChallenge(null);
                setOrganizationSelectionErrorMessage("");
                navigate(loginRoute, { replace: true });
              }}
              onSelectOrganization={handleSelectOrganization}
              onSelectPersonal={
                requiredLoginScope !== "ORGANIZATION"
                  && organizationSelectionChallenge.challengeType === "LOGIN_CONTEXT_SELECTION"
                  ? handleSelectPersonalLogin
                  : undefined
              }
              offerTenantAdministration={requiredLoginScope !== "ORGANIZATION"
                && organizationSelectionChallenge.organizations.some(
                  (organization) => organization.membershipKind === "owner"
                    || organization.membershipKind === "admin",
                )}
              selectedOrganizationId={selectedOrganizationId}
              selectingPersonal={selectingPersonalLogin}
            />
          ) : isProcessing ? (
            <>
              <p
                aria-live="polite"
                className="text-sm leading-7 text-zinc-600 dark:text-zinc-300"
                role="status"
              >
                {copy.callback.processingDescription}
              </p>
              <div className="rounded-2xl border border-zinc-200 bg-zinc-50 p-4 dark:border-zinc-800 dark:bg-zinc-950/60">
                <div className="flex items-center gap-3 text-sm text-zinc-700 dark:text-zinc-200">
                  <ShieldCheck className="h-5 w-5 text-primary-500" />
                  <span>{copy.callback.processingHint}</span>
                </div>
              </div>
            </>
          ) : (
            <>
              <p
                className="text-sm leading-7 text-zinc-600 dark:text-zinc-300"
                role="alert"
              >
                {errorMessage}
              </p>
              <Button
                className="h-auto w-full py-3 font-bold"
                onClick={() => navigate(loginRoute, { replace: true })}
                type="button"
              >
                {copy.callback.backToLogin}
                <ArrowRight className="h-4 w-4 rotate-180" />
              </Button>
            </>
          )}
        </div>
      </div>
      </div>
    </>
  );
}

export function SdkworkAuthOAuthCallbackPage({
  routerContextMode = "auto",
  ...props
}: SdkworkAuthOAuthCallbackPageProps) {
  return (
    <SdkworkAuthPageRouterContextBoundary mode={routerContextMode}>
      <SdkworkAuthOAuthCallbackPageContent {...props} />
    </SdkworkAuthPageRouterContextBoundary>
  );
}
