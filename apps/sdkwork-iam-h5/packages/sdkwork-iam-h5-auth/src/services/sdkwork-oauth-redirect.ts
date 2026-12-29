/**
 * SDKWork first-party OAuth redirect flow for mobile H5 and native shells.
 *
 * The client creates a PKCE S256 challenge + state, persists the pending flow
 * (verifier and state only, never tokens), opens the SDKWork authorize
 * endpoint, and later redeems the callback code through the unified
 * `oauth.sessionExchanges.create` operation with the app surface
 * (`h5`/`web` for browser shells, `ios`/`android` for native wrappers).
 */
import type { IamOAuthSessionExchangeInput, IamSession, SdkworkIamService } from "@sdkwork/iam-service";

/** Durable browser key for the pending SDKWork OAuth redirect flow. */
export const SDKWORK_IAM_H5_OAUTH_FLOW_STORAGE_KEY = "sdkwork.iam.h5.sdkworkOAuthFlow.v1";

/** Surface values sent on the unified session exchange. */
export type SdkworkIamH5OAuthSurface = IamOAuthSessionExchangeInput["surface"];

/** Pending SDKWork OAuth authorization flow. */
export interface SdkworkIamH5OAuthPendingFlow {
  clientId: string;
  codeChallenge: string;
  codeVerifier: string;
  createdAt: number;
  expiresAt: number;
  redirectUri: string;
  state: string;
  surface: NonNullable<SdkworkIamH5OAuthSurface>;
}

/** Minimal storage face for the pending OAuth flow. */
export interface SdkworkIamH5OAuthFlowStorage {
  getItem(key: string): string | null;
  removeItem(key: string): void;
  setItem(key: string, value: string): void;
}

/** Pending-flow persistence for the SDKWork OAuth redirect. */
export interface SdkworkIamH5OAuthFlowStore {
  clear(): void;
  load(): SdkworkIamH5OAuthPendingFlow | null;
  save(flow: SdkworkIamH5OAuthPendingFlow): void;
}

const DEFAULT_FLOW_TTL_MS = 5 * 60 * 1000;
const DEFAULT_SCOPES = ["openid", "profile", "offline_access"] as const;
const AUTHORIZE_PATH = "/iam/oauth/authorize";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isValidPendingFlow(value: unknown): value is SdkworkIamH5OAuthPendingFlow {
  if (!isRecord(value)) return false;
  for (const field of ["clientId", "codeChallenge", "codeVerifier", "redirectUri", "state", "surface"] as const) {
    if (typeof value[field] !== "string" || value[field].trim() === "") return false;
  }
  return Number.isFinite(value.createdAt) && Number.isFinite(value.expiresAt);
}

function defaultFlowStorage(): SdkworkIamH5OAuthFlowStorage | null {
  try {
    const storage = globalThis.localStorage;
    return storage
      && typeof storage.getItem === "function"
      && typeof storage.removeItem === "function"
      && typeof storage.setItem === "function"
      ? storage
      : null;
  } catch {
    return null;
  }
}

/**
 * Create the browser-backed pending-flow store.
 * @param storage - storage surface; defaults to `globalThis.localStorage`.
 * @param now - clock used to drop expired flows on read.
 * @returns the pending-flow store.
 */
export function createBrowserSdkworkIamH5OAuthFlowStore(
  storage: SdkworkIamH5OAuthFlowStorage | null = defaultFlowStorage(),
  now: () => number = Date.now,
): SdkworkIamH5OAuthFlowStore {
  let memory: SdkworkIamH5OAuthPendingFlow | null = null;
  if (storage === null) {
    return {
      clear: () => { memory = null; },
      load: () => {
        if (memory === null) return null;
        if (memory.expiresAt <= now()) {
          memory = null;
          return null;
        }
        return memory;
      },
      save: (flow) => { memory = flow; },
    };
  }
  const clear = (): void => {
    try {
      storage.removeItem(SDKWORK_IAM_H5_OAUTH_FLOW_STORAGE_KEY);
    } catch {
      // Storage may be denied in private mode; the flow cannot resume.
    }
  };
  return {
    clear,
    load(): SdkworkIamH5OAuthPendingFlow | null {
      let parsed: unknown;
      try {
        const raw = storage.getItem(SDKWORK_IAM_H5_OAUTH_FLOW_STORAGE_KEY);
        if (raw === null || raw.trim() === "") return null;
        parsed = JSON.parse(raw);
      } catch {
        clear();
        return null;
      }
      if (!isValidPendingFlow(parsed)) {
        clear();
        return null;
      }
      if (parsed.expiresAt <= now()) {
        clear();
        return null;
      }
      return parsed;
    },
    save(flow): void {
      try {
        storage.setItem(SDKWORK_IAM_H5_OAUTH_FLOW_STORAGE_KEY, JSON.stringify(flow));
      } catch {
        // Storage may be denied; the return navigation cannot recover the flow.
      }
    },
  };
}

function toBase64Url(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/u, "");
}

function randomToken(byteLength: number): string {
  const crypto = globalThis.crypto;
  if (!crypto?.getRandomValues) {
    throw new Error("WebCrypto getRandomValues is required for SDKWork OAuth PKCE");
  }
  const bytes = new Uint8Array(byteLength);
  crypto.getRandomValues(bytes);
  return toBase64Url(bytes);
}

async function sha256Base64Url(value: string): Promise<string> {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    throw new Error("WebCrypto SHA-256 is required for SDKWork OAuth PKCE S256");
  }
  const digest = await subtle.digest("SHA-256", new TextEncoder().encode(value));
  return toBase64Url(new Uint8Array(digest));
}

export interface CreateSdkworkIamH5OAuthRedirectInput {
  authorizeBaseUrl: string;
  clientId: string;
  redirectUri: string;
  scopes?: readonly string[];
  surface?: SdkworkIamH5OAuthSurface;
  flowStore?: SdkworkIamH5OAuthFlowStore;
  flowTtlMs?: number;
  now?: () => number;
}

/**
 * Create and persist one SDKWork OAuth authorization-code redirect request.
 * @param input - client identity, redirect URI, authorize origin, and flow storage.
 * @returns the authorize URL and the stored pending flow.
 */
export async function createSdkworkIamH5OAuthRedirect(
  input: CreateSdkworkIamH5OAuthRedirectInput,
): Promise<{ authorizeUrl: string; pending: SdkworkIamH5OAuthPendingFlow }> {
  const clientId = input.clientId.trim();
  const redirectUri = input.redirectUri.trim();
  const authorizeBaseUrl = input.authorizeBaseUrl.trim().replace(/\/+$/u, "");
  if (!clientId) throw new Error("SDKWork OAuth clientId is required");
  if (!redirectUri) throw new Error("SDKWork OAuth redirectUri is required");
  if (!authorizeBaseUrl) throw new Error("SDKWork OAuth authorizeBaseUrl is required");

  const codeVerifier = randomToken(32);
  const codeChallenge = await sha256Base64Url(codeVerifier);
  const state = randomToken(24);
  const now = input.now ?? Date.now;
  const startedAt = now();
  const pending: SdkworkIamH5OAuthPendingFlow = {
    clientId,
    codeChallenge,
    codeVerifier,
    createdAt: startedAt,
    expiresAt: startedAt + (input.flowTtlMs ?? DEFAULT_FLOW_TTL_MS),
    redirectUri,
    state,
    surface: input.surface ?? "h5",
  };
  const url = new URL(`${authorizeBaseUrl}${AUTHORIZE_PATH}`);
  url.searchParams.set("response_type", "code");
  url.searchParams.set("client_id", clientId);
  url.searchParams.set("redirect_uri", redirectUri);
  url.searchParams.set("scope", (input.scopes ?? DEFAULT_SCOPES).join(" "));
  url.searchParams.set("state", state);
  url.searchParams.set("code_challenge", codeChallenge);
  url.searchParams.set("code_challenge_method", "S256");
  (input.flowStore ?? createBrowserSdkworkIamH5OAuthFlowStore()).save(pending);
  return { authorizeUrl: url.toString(), pending };
}

/** Parsed callback parameters carried by one redirect URL. */
export interface SdkworkIamH5OAuthCallbackParams {
  code?: string;
  error?: string;
  errorDescription?: string;
  state?: string;
}

/**
 * Parse OAuth callback parameters from a URL.
 * @param href - absolute callback URL.
 * @returns the callback parameters, or undefined for an invalid URL.
 */
export function parseSdkworkIamH5OAuthCallback(href: string): SdkworkIamH5OAuthCallbackParams | undefined {
  let url: URL;
  try {
    url = new URL(href);
  } catch {
    return undefined;
  }
  const read = (name: string): string | undefined => {
    const value = url.searchParams.get(name)?.trim();
    return value === undefined || value === "" ? undefined : value;
  };
  const code = read("code");
  const error = read("error");
  if (code === undefined && error === undefined) return undefined;
  const state = read("state");
  const errorDescription = read("error_description");
  return {
    ...(code === undefined ? {} : { code }),
    ...(error === undefined ? {} : { error }),
    ...(errorDescription === undefined ? {} : { errorDescription }),
    ...(state === undefined ? {} : { state }),
  };
}

function redirectShapeMatches(expected: string, actual: URL): boolean {
  let target: URL;
  try {
    target = new URL(expected);
  } catch {
    return false;
  }
  const normalizePath = (value: string): string => value.replace(/\/+$/u, "");
  return target.protocol === actual.protocol
    && target.host.toLowerCase() === actual.host.toLowerCase()
    && normalizePath(target.pathname) === normalizePath(actual.pathname);
}

export interface CompleteSdkworkIamH5OAuthRedirectInput {
  service: Pick<SdkworkIamService, "oauth">;
  href: string;
  flowStore?: SdkworkIamH5OAuthFlowStore;
  deviceId?: string;
  now?: () => number;
}

/**
 * Validate and redeem a SDKWork OAuth redirect callback.
 *
 * The pending flow is cleared on success, provider error, expiry, or exchange
 * failure. A state mismatch leaves the flow intact for the real callback.
 * @param input - IAM service, callback URL, flow storage, and optional device id.
 * @returns the committed IAM session.
 */
export async function completeSdkworkIamH5OAuthRedirect(
  input: CompleteSdkworkIamH5OAuthRedirectInput,
): Promise<IamSession> {
  const flowStore = input.flowStore ?? createBrowserSdkworkIamH5OAuthFlowStore();
  const pending = flowStore.load();
  if (!pending) {
    throw new Error("No SDKWork OAuth login is in progress");
  }
  let url: URL;
  try {
    url = new URL(input.href);
  } catch {
    throw new Error("SDKWork OAuth callback URL is invalid");
  }
  if (!redirectShapeMatches(pending.redirectUri, url)) {
    throw new Error("SDKWork OAuth callback does not match the pending redirect URI");
  }
  const params = parseSdkworkIamH5OAuthCallback(input.href);
  if (!params) {
    throw new Error("SDKWork OAuth callback is missing code or error");
  }
  if (params.error !== undefined) {
    if (params.state !== undefined && params.state !== pending.state) {
      throw new Error("SDKWork OAuth callback state does not match the pending login");
    }
    flowStore.clear();
    throw new Error(params.errorDescription || params.error);
  }
  if (!params.code || !params.state) {
    throw new Error("SDKWork OAuth callback is missing code or state");
  }
  if (params.state !== pending.state) {
    throw new Error("SDKWork OAuth callback state does not match the pending login");
  }
  if (pending.expiresAt <= (input.now ?? Date.now)()) {
    flowStore.clear();
    throw new Error("SDKWork OAuth login expired; start the login again");
  }
  const deviceId = input.deviceId?.trim();
  try {
    const session = await input.service.oauth.sessionExchanges.create({
      authorizationCode: params.code,
      clientId: pending.clientId,
      codeVerifier: pending.codeVerifier,
      redirectUri: pending.redirectUri,
      surface: pending.surface,
      ...(deviceId === undefined || deviceId === "" ? {} : { deviceId }),
    });
    flowStore.clear();
    return session;
  } catch (error) {
    flowStore.clear();
    throw error;
  }
}

const OAUTH_CALLBACK_QUERY_PARAMS = [
  "code",
  "state",
  "error",
  "error_description",
  "trace_id",
  "error_code",
] as const;

/**
 * Remove OAuth callback parameters from the current browser URL.
 */
export function clearSdkworkIamH5OAuthCallbackUrl(): void {
  if (typeof window === "undefined") return;
  const url = new URL(window.location.href);
  for (const name of OAUTH_CALLBACK_QUERY_PARAMS) url.searchParams.delete(name);
  const next = url.toString();
  if (next === window.location.href) return;
  window.history.replaceState(window.history.state, "", next);
}
