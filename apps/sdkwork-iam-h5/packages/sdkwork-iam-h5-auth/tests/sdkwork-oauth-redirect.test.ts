import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  completeSdkworkIamH5OAuthRedirect,
  createBrowserSdkworkIamH5OAuthFlowStore,
  createSdkworkIamH5AuthController,
  createSdkworkIamH5OAuthRedirect,
  parseSdkworkIamH5OAuthCallback,
  SDKWORK_IAM_H5_OAUTH_FLOW_STORAGE_KEY,
} from "../src/index";

const REDIRECT = "https://h5.example.test/auth/callback";
const SESSION = {
  accessToken: "access.1",
  authToken: "auth.1",
  refreshToken: "refresh.1",
  sessionId: "session-1",
  context: { userId: "user-1", tenantId: "tenant-1", organizationId: "0", loginScope: "TENANT" },
};

const storage = new Map<string, string>();

function installStorage(): void {
  globalThis.localStorage = {
    getItem: key => storage.get(key) ?? null,
    setItem: (key, value) => { storage.set(key, value); },
    removeItem: (key) => { storage.delete(key); },
    clear: () => { storage.clear(); },
    get length() { return storage.size; },
    key: (index: number) => [...storage.keys()][index] ?? null,
  };
}

describe("SDKWork OAuth redirect flow (H5/mobile)", () => {
  beforeEach(() => {
    storage.clear();
    installStorage();
  });

  it("builds a PKCE S256 authorize URL and persists the pending flow", async () => {
    const { authorizeUrl, pending } = await createSdkworkIamH5OAuthRedirect({
      authorizeBaseUrl: "https://platform.example.test/",
      clientId: "birdcoder",
      redirectUri: REDIRECT,
      surface: "h5",
    });
    const url = new URL(authorizeUrl);
    expect(url.origin).toBe("https://platform.example.test");
    expect(url.pathname).toBe("/iam/oauth/authorize");
    expect(url.searchParams.get("response_type")).toBe("code");
    expect(url.searchParams.get("client_id")).toBe("birdcoder");
    expect(url.searchParams.get("redirect_uri")).toBe(REDIRECT);
    expect(url.searchParams.get("scope")).toBe("openid profile offline_access");
    expect(url.searchParams.get("state")).toBe(pending.state);
    expect(url.searchParams.get("code_challenge_method")).toBe("S256");
    expect(pending.codeVerifier.length).toBeGreaterThanOrEqual(43);
    expect(storage.get(SDKWORK_IAM_H5_OAUTH_FLOW_STORAGE_KEY)).toContain(pending.state);
    expect(parseSdkworkIamH5OAuthCallback(`${REDIRECT}?code=c&state=s`)).toMatchObject({
      code: "c",
      state: "s",
    });
  });

  it("redeems the callback through the unified session exchange with the app surface", async () => {
    const { pending } = await createSdkworkIamH5OAuthRedirect({
      authorizeBaseUrl: "https://platform.example.test",
      clientId: "birdcoder",
      redirectUri: REDIRECT,
      surface: "android",
    });
    const create = vi.fn(async () => SESSION);
    const service = {
      oauth: {
        sessionExchanges: { create },
      },
    };
    const session = await completeSdkworkIamH5OAuthRedirect({
      service: service as never,
      href: `${REDIRECT}?code=one-time-code&state=${pending.state}`,
      deviceId: "device-1",
    });
    expect(session).toMatchObject({ accessToken: "access.1", authToken: "auth.1" });
    expect(create).toHaveBeenCalledWith({
      authorizationCode: "one-time-code",
      clientId: "birdcoder",
      codeVerifier: pending.codeVerifier,
      deviceId: "device-1",
      redirectUri: REDIRECT,
      surface: "android",
    });
    expect(createBrowserSdkworkIamH5OAuthFlowStore().load()).toBeNull();
  });

  it("rejects a mismatched state without consuming the pending flow", async () => {
    const { pending } = await createSdkworkIamH5OAuthRedirect({
      authorizeBaseUrl: "https://platform.example.test",
      clientId: "birdcoder",
      redirectUri: REDIRECT,
    });
    const create = vi.fn(async () => SESSION);
    const service = { oauth: { sessionExchanges: { create } } };
    await expect(completeSdkworkIamH5OAuthRedirect({
      service: service as never,
      href: `${REDIRECT}?code=code&state=wrong`,
    })).rejects.toThrow(/state does not match/i);
    expect(createBrowserSdkworkIamH5OAuthFlowStore().load()?.state).toBe(pending.state);
    expect(create).not.toHaveBeenCalled();
  });

  it("clears the pending flow on provider denial, expiry, and exchange failure", async () => {
    const service = { oauth: { sessionExchanges: { create: vi.fn(async () => SESSION) } } };
    const first = await createSdkworkIamH5OAuthRedirect({
      authorizeBaseUrl: "https://platform.example.test",
      clientId: "birdcoder",
      redirectUri: REDIRECT,
    });
    await expect(completeSdkworkIamH5OAuthRedirect({
      service: service as never,
      href: `${REDIRECT}?error=access_denied&error_description=denied&state=${first.pending.state}`,
    })).rejects.toThrow("denied");
    expect(createBrowserSdkworkIamH5OAuthFlowStore().load()).toBeNull();

    const second = await createSdkworkIamH5OAuthRedirect({
      authorizeBaseUrl: "https://platform.example.test",
      clientId: "birdcoder",
      flowTtlMs: 1,
      redirectUri: REDIRECT,
    });
    await expect(completeSdkworkIamH5OAuthRedirect({
      service: service as never,
      href: `${REDIRECT}?code=late&state=${second.pending.state}`,
      now: () => second.pending.expiresAt + 1,
    })).rejects.toThrow(/expired/i);
    expect(createBrowserSdkworkIamH5OAuthFlowStore().load()).toBeNull();

    const third = await createSdkworkIamH5OAuthRedirect({
      authorizeBaseUrl: "https://platform.example.test",
      clientId: "birdcoder",
      redirectUri: REDIRECT,
    });
    const rejected = vi.fn(async () => { throw new Error("invalid code"); });
    await expect(completeSdkworkIamH5OAuthRedirect({
      service: { oauth: { sessionExchanges: { create: rejected } } } as never,
      href: `${REDIRECT}?code=bad&state=${third.pending.state}`,
    })).rejects.toThrow("invalid code");
    expect(createBrowserSdkworkIamH5OAuthFlowStore().load()).toBeNull();
  });

  it("exposes controller begin and callback methods that update auth state", async () => {
    const create = vi.fn(async () => SESSION);
    const service = {
      oauth: { sessionExchanges: { create } },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });
    const { authorizeUrl } = await controller.beginSdkworkOAuthAuthorization({
      authorizeBaseUrl: "https://platform.example.test",
      clientId: "birdcoder",
      redirectUri: REDIRECT,
      surface: "ios",
    });
    const state = new URL(authorizeUrl).searchParams.get("state");
    expect(state).toBeTruthy();
    const result = await controller.completeSdkworkOAuthCallback({
      href: `${REDIRECT}?code=code-1&state=${state}`,
    });
    expect(result.kind).toBe("session");
    expect(controller.getState().status).toBe("ready");
    expect(controller.getState().session?.accessToken).toBe("access.1");
  });
});
