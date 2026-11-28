import {
  createClient as createAppbaseAppClient,
  type SdkworkAppClient as AppbaseAppSdkClient,
} from "@sdkwork/iam-app-sdk";
import {
  initializeCredentialEntryTokenManager,
  readBootstrapAccessTokenFromProcessEnv,
} from "@sdkwork/iam-credential-entry";
import {
  createIamRuntime,
  createMemoryIamTokenStore,
  isIamLoginContextSelectionChallenge,
  type AuthTokenManager,
  type AuthTokens,
  type IamContextStore,
  type IamRuntime,
  type IamRuntimeConfig,
  type IamRuntimeTokenManagerAwareClient,
  type IamStoredSession,
  type IamTokenStore,
  type SdkworkIamService,
} from "@sdkwork/iam-runtime";
import {createTokenManager, readRuntimeEnv, resolveBaseUrlWithAlignProtocol} from "@sdkwork/sdk-common";
import {
  createSdkworkAppbasePcAuthSessionBridge,
  type CreateSdkworkAppbasePcAuthSessionBridgeOptions,
  type SdkworkAppbasePcAuthSessionBridge,
} from "./appbasePcAuthSessionBridge.ts";
import {
  attachSdkworkSdkSessionAuthBoundary,
  type SdkworkSdkClientWithHttp,
} from "./attachSdkworkSdkSessionAuthBoundary.ts";
import {
  createSdkworkSessionAuthUnauthorizedIntegration,
  type CreateSdkworkSessionAuthUnauthorizedIntegrationOptions,
} from "./createSdkworkSessionAuthUnauthorizedIntegration.ts";
import {
  createSdkworkAuthMessagingClient,
  type SdkworkAppbasePcAuthRuntimeMessagingClient,
} from "./authMessagingClient.ts";

/** Single shared API base-url key resolved through `@sdkwork/sdk-common`. */
const SDKWORK_API_BASE_URL_ENV_KEY = "SDKWORK_API_BASE_URL";

/**
 * Resolve the shared SDK API base url through `@sdkwork/sdk-common`.
 *
 * `SDKWORK_API_BASE_URL` replaces the per-app
 * `VITE_SDKWORK_<APP>_*_API_BASE_URL` keys. The resolver reads the configured
 * candidates and picks the API host matching the current page environment +
 * brand, preferring the current protocol. The generated App SDK appends its own
 * `/app/v3/api` prefix, so the returned value is a bare origin (path
 * preservation stays off).
 *
 * Returns `undefined` when the shared key is not configured so callers fall
 * back to their config-derived base url instead of deriving a host from the
 * current page location.
 */
function resolveSharedSdkApiBaseUrl(): string | undefined {
  if (!readRuntimeEnv(SDKWORK_API_BASE_URL_ENV_KEY)) {
    return undefined;
  }

  return resolveBaseUrlWithAlignProtocol({ envKey: SDKWORK_API_BASE_URL_ENV_KEY }).url || undefined;
}

export interface SdkworkAppbasePcAuthRuntimeAppConfig {
  appId: string;
  deploymentMode: IamRuntimeConfig["deploymentMode"];
  environment: IamRuntimeConfig["environment"];
  platform?: string;
}

export interface SdkworkAppbasePcAuthRuntimeBaseUrls {
  appbaseAppApiBaseUrl: string;
}

/**
 * Strip a trailing `/app/v3/api` segment from `appbaseAppApiBaseUrl` before
 * passing it to the generated app SDK client.
 *
 * The generated App SDK already hard-codes `APP_API_PREFIX = "/app/v3/api"`
 * inside `appApiPath()` and prepends it to every request URL. If the caller
 * supplies a base URL that already includes the prefix (for example
 * `https://api.example.com/app/v3/api`), the SDK would otherwise produce
 * double-prefixed URLs like `https://api.example.com/app/v3/api/app/v3/api/...`
 * which the gateway returns as 404.
 *
 * This mirrors `resolveBackendOrigin` for the backend SDK in
 * `@sdkwork/iam-application-bootstrap` so both surfaces accept either an
 * origin (`https://api.example.com`) or a prefixed URL
 * (`https://api.example.com/app/v3/api`) interchangeably.
 */
function resolveAppOrigin(baseUrl: string): string {
  const trimmed = (baseUrl ?? "").trim().replace(/\/+$/u, "");
  if (trimmed.endsWith("/app/v3/api")) {
    return trimmed.slice(0, -"/app/v3/api".length);
  }
  return trimmed;
}

function resolveAppSdkBaseUrl(baseUrl: string): string {
  return resolveAppOrigin(baseUrl);
}

export interface SdkworkAppbasePcAuthRuntimeClientConfig extends Record<string, unknown> {
  authMode: "dual-token";
  baseUrl: string;
  platform: string;
  tokenManager: AuthTokenManager;
}

export interface SdkworkAppbasePcAuthRuntimeHooks {
  onSessionChanged?: (session: IamStoredSession | null) => Promise<unknown> | unknown;
}

export interface SdkworkAppbasePcAuthRuntimeCredentialEntryOptions {
  prepareTokens?: () => void;
}

export type SdkworkAppbasePcAuthRuntimeSdkClient = Partial<IamRuntimeTokenManagerAwareClient>;

export interface CreateSdkworkAppbasePcAuthRuntimeOptions {
  app: SdkworkAppbasePcAuthRuntimeAppConfig;
  baseUrls: SdkworkAppbasePcAuthRuntimeBaseUrls;
  contextStore?: IamContextStore;
  createAppbaseAppClient?: (config: SdkworkAppbasePcAuthRuntimeClientConfig) => AppbaseAppSdkClient;
  credentialEntry?: SdkworkAppbasePcAuthRuntimeCredentialEntryOptions;
  hooks?: SdkworkAppbasePcAuthRuntimeHooks;
  localeProvider?: () => string | undefined;
  messagingClient?: SdkworkAppbasePcAuthRuntimeMessagingClient;
  requiredLoginScope?: IamRuntimeConfig["requiredLoginScope"];
  sdkClients?: readonly SdkworkAppbasePcAuthRuntimeSdkClient[];
  sessionAuth?: boolean | CreateSdkworkSessionAuthUnauthorizedIntegrationOptions;
  sessionBridge?: CreateSdkworkAppbasePcAuthSessionBridgeOptions;
  tokenManager?: AuthTokenManager;
  tokenStore?: IamTokenStore;
}

export interface SdkworkAppbasePcAuthRuntimeComposition {
  appbaseApp: AppbaseAppSdkClient;
  attachSdkClient<TClient extends SdkworkSdkClientWithHttp>(client: TClient): TClient;
  contextStore: IamContextStore;
  getRuntime(): IamRuntime;
  runtime: IamRuntime;
  sessionBridge?: SdkworkAppbasePcAuthSessionBridge;
  tokenManager: AuthTokenManager;
  tokenStore: IamTokenStore;
}

export function createSdkworkAppbasePcAuthRuntime(
  options: CreateSdkworkAppbasePcAuthRuntimeOptions,
): SdkworkAppbasePcAuthRuntimeComposition {
  const tokenManager = options.tokenManager ?? createTokenManager();
  const bootstrapAccessToken = readBootstrapAccessTokenFromProcessEnv();
  if (options.credentialEntry?.prepareTokens) {
    options.credentialEntry.prepareTokens();
  }
  const sessionBridge = options.sessionBridge
    ? createSdkworkAppbasePcAuthSessionBridge(options.sessionBridge)
    : undefined;
  const tokenStore = options.tokenStore ?? sessionBridge?.tokenStore ?? createMemoryIamTokenStore();
  const platform = options.app.platform ?? "pc";
  // The shared `SDKWORK_API_BASE_URL` key resolved through `@sdkwork/sdk-common`
  // wins; the caller-supplied `appbaseAppApiBaseUrl` only survives as a fallback.
  const appbaseAppApiBaseUrl = resolveSharedSdkApiBaseUrl()
    ?? options.baseUrls.appbaseAppApiBaseUrl;
  const appSdkBaseUrl = resolveAppSdkBaseUrl(appbaseAppApiBaseUrl);
  let runtimeForSessionAuth: IamRuntime | undefined;
  const clearRuntimeSession = () => {
    void runtimeForSessionAuth?.clearSession();
  };
  const rawAppbaseApp = wrapCredentialEntryClient(
    (options.createAppbaseAppClient ?? createAppbaseAppClient)({
      authMode: "dual-token",
      baseUrl: appSdkBaseUrl,
      platform,
      tokenManager,
    }),
    tokenManager,
    bootstrapAccessToken,
  );
  const appbaseApp = wrapAppbaseAppClientWithSessionAuth(
    rawAppbaseApp,
    options,
    clearRuntimeSession,
  );
  const messagingClient = options.messagingClient
    ? createSdkworkAuthMessagingClient(options.messagingClient)
    : undefined;
  const sdkClients = wrapSdkClientsWithSessionAuth(
    options.messagingClient
      ? [...(options.sdkClients ?? []), options.messagingClient]
      : options.sdkClients,
    options,
    clearRuntimeSession,
  );

  const baseRuntime = createIamRuntime({
    bootstrapAccessToken,
    clients: {
      appbaseApp,
      ...(messagingClient ? { messaging: messagingClient } : {}),
      sdkClients,
    },
    config: {
      appApiBaseUrl: appbaseAppApiBaseUrl,
      appId: options.app.appId,
      deploymentMode: options.app.deploymentMode,
      environment: options.app.environment,
      ...(options.requiredLoginScope ? { requiredLoginScope: options.requiredLoginScope } : {}),
    },
    contextStore: options.contextStore ?? sessionBridge?.contextStore,
    localeProvider: options.localeProvider,
    tokenManager,
    tokenStore,
  });
  runtimeForSessionAuth = baseRuntime;
  const runtime = createRuntimeWithHooks(
    baseRuntime,
    options.hooks,
  );
  runtimeForSessionAuth = runtime;

  return {
    appbaseApp,
    attachSdkClient: <TClient extends SdkworkSdkClientWithHttp>(client: TClient): TClient =>
      shouldEnableSessionAuth(options.sessionAuth)
        ? attachSdkworkSdkSessionAuthBoundary(
            client,
            resolveSessionAuthIntegrationOptions(options, clearRuntimeSession),
          )
        : client,
    contextStore: runtime.contextStore,
    getRuntime: () => runtime,
    runtime,
    ...(sessionBridge ? { sessionBridge } : {}),
    tokenManager,
    tokenStore: runtime.tokenStore,
  };
}

function createRuntimeWithHooks(
  runtime: IamRuntime,
  hooks: SdkworkAppbasePcAuthRuntimeHooks | undefined,
): IamRuntime {
  if (!hooks?.onSessionChanged) {
    return runtime;
  }

  const emitSessionChanged = createSessionChangedEmitter(runtime.tokenManager, hooks.onSessionChanged);

  return {
    ...runtime,
    hydrateTokenManager: async () => {
      const tokens = await runtime.hydrateTokenManager();
      await emitSessionChanged(tokens);
      return tokens;
    },
    service: createServiceWithHooks(runtime.service, emitSessionChanged),
  };
}

function createServiceWithHooks(
  service: SdkworkIamService,
  emitSessionChanged: (session: IamStoredSession | AuthTokens | null) => Promise<void>,
): SdkworkIamService {
  return {
    ...service,
    auth: {
      ...service.auth,
      registrations: {
        create: async (body) => {
          const session = await service.auth.registrations.create(body);
          if (!isIamLoginContextSelectionChallenge(session)) {
            await emitSessionChanged(session);
          }
          return session;
        },
      },
      sessions: {
        ...service.auth.sessions,
        create: async (body) => {
          const session = await service.auth.sessions.create(body);
          if (!isIamLoginContextSelectionChallenge(session)) {
            await emitSessionChanged(session);
          }
          return session;
        },
        current: {
          ...service.auth.sessions.current,
          delete: async () => {
            await service.auth.sessions.current.delete();
            await emitSessionChanged(null);
          },
          retrieve: async () => {
            const session = await service.auth.sessions.current.retrieve();
            await emitSessionChanged(session);
            return session;
          },
          update: async (body) => {
            const session = await service.auth.sessions.current.update(body);
            await emitSessionChanged(session);
            return session;
          },
        },
        refresh: async (body) => {
          const session = await service.auth.sessions.refresh(body);
          await emitSessionChanged(session);
          return session;
        },
      },
    },
    oauth: {
      ...service.oauth,
      sessions: {
        create: async (body) => {
          const session = await service.oauth.sessions.create(body);
          if (!isIamLoginContextSelectionChallenge(session)) {
            await emitSessionChanged(session);
          }
          return session;
        },
      },
    },
  };
}

function createSessionChangedEmitter(
  tokenManager: AuthTokenManager,
  onSessionChanged: NonNullable<SdkworkAppbasePcAuthRuntimeHooks["onSessionChanged"]>,
): (session: IamStoredSession | AuthTokens | null) => Promise<void> {
  let lastSessionKey = serializeStoredSession(tokenManager.getTokens());

  return async (session) => {
    const storedSession = session ? toStoredSession(session) : {};
    const nextSessionKey = serializeStoredSession(storedSession);
    if (nextSessionKey === lastSessionKey) {
      return;
    }

    lastSessionKey = nextSessionKey;
    await onSessionChanged(nextSessionKey ? storedSession : null);
  };
}

function toStoredSession(session: IamStoredSession | AuthTokens): IamStoredSession {
  return {
    ...(optionalString(session.accessToken) ? { accessToken: optionalString(session.accessToken) } : {}),
    ...(optionalString(session.authToken) ? { authToken: optionalString(session.authToken) } : {}),
    ...(optionalString(session.refreshToken) ? { refreshToken: optionalString(session.refreshToken) } : {}),
  };
}

function serializeStoredSession(session: IamStoredSession | AuthTokens): string | null {
  const storedSession = toStoredSession(session);
  if (!storedSession.accessToken && !storedSession.authToken && !storedSession.refreshToken) {
    return null;
  }

  return JSON.stringify({
    accessToken: storedSession.accessToken ?? "",
    authToken: storedSession.authToken ?? "",
    refreshToken: storedSession.refreshToken ?? "",
  });
}

function optionalString(value: unknown): string | undefined {
  const normalized = typeof value === "string" ? value.trim() : "";
  return normalized || undefined;
}

function shouldEnableSessionAuth(
  sessionAuth: CreateSdkworkAppbasePcAuthRuntimeOptions["sessionAuth"],
): boolean {
  if (sessionAuth === false) {
    return false;
  }
  return typeof window !== "undefined";
}

function resolveSessionAuthIntegrationOptions(
  options: CreateSdkworkAppbasePcAuthRuntimeOptions,
  clearRuntimeSession?: () => void,
): CreateSdkworkSessionAuthUnauthorizedIntegrationOptions {
  const sessionAuth = options.sessionAuth;
  const integrationOptions =
    sessionAuth === true || sessionAuth === undefined || sessionAuth === false
      ? {}
      : sessionAuth;

  return {
    ...integrationOptions,
    clearSession:
      integrationOptions.clearSession
      ?? clearRuntimeSession
      ?? options.sessionBridge?.clearSession,
  };
}

/**
 * Wraps a credential-entry IAM app SDK client so its TokenManager is prepared
 * with the bootstrap Access-Token before any credential-entry method call.
 *
 * When no real IAM session exists yet, the bootstrap Access-Token lets
 * credential-entry routes (login, registration, device authorization) run
 * without a fully persisted session; the token is never written to storage.
 */
export function wrapCredentialEntryClient(
  client: AppbaseAppSdkClient,
  tokenManager: AuthTokenManager,
  bootstrapAccessToken?: string,
): AppbaseAppSdkClient {
  if (bootstrapAccessToken) {
    initializeCredentialEntryTokenManager(tokenManager, () => bootstrapAccessToken);
  }
  return client;
}

function wrapAppbaseAppClientWithSessionAuth(
  client: AppbaseAppSdkClient,
  options: CreateSdkworkAppbasePcAuthRuntimeOptions,
  clearRuntimeSession?: () => void,
): AppbaseAppSdkClient {
  if (!shouldEnableSessionAuth(options.sessionAuth)) {
    return client;
  }
  return attachSdkworkSdkSessionAuthBoundary(
    client as AppbaseAppSdkClient & SdkworkSdkClientWithHttp,
    resolveSessionAuthIntegrationOptions(options, clearRuntimeSession),
  ) as AppbaseAppSdkClient;
}

function wrapSdkClientsWithSessionAuth(
  sdkClients: readonly SdkworkAppbasePcAuthRuntimeSdkClient[] | undefined,
  options: CreateSdkworkAppbasePcAuthRuntimeOptions,
  clearRuntimeSession?: () => void,
): readonly SdkworkAppbasePcAuthRuntimeSdkClient[] | undefined {
  if (!sdkClients?.length || !shouldEnableSessionAuth(options.sessionAuth)) {
    return sdkClients;
  }

  const integrationOptions = resolveSessionAuthIntegrationOptions(options, clearRuntimeSession);
  return sdkClients.map((client) =>
    attachSdkworkSdkSessionAuthBoundary(
      client as SdkworkAppbasePcAuthRuntimeSdkClient & SdkworkSdkClientWithHttp,
      integrationOptions,
    ),
  );
}
