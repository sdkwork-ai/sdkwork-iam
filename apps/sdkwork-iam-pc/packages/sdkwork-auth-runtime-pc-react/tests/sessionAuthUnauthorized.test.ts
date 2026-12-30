import { describe, expect, it } from "vitest";

import {
  attachSdkworkSdkSessionAuthBoundary,
  type SdkworkSdkClientWithHttp,
  handleSdkworkSessionAuthUnauthorizedError,
  isSdkworkSdkSessionAuthError,
  resolveSdkworkSessionAuthUnauthorizedMode,
} from "../src/index.ts";

describe("session auth unauthorized integration", () => {
  it("detects canonical SDK session auth errors", () => {
    expect(isSdkworkSdkSessionAuthError({
      code: "4010",
      msg: "app session token has expired",
    })).toBe(true);
    expect(isSdkworkSdkSessionAuthError({
      httpStatus: 401,
      message: "Authentication failed",
    })).toBe(true);
  });

  it("does not mistake a payment-gateway rejection for a session auth error", () => {
    // A PSP rejection (41101) legitimately embeds the PSP's own HTTP status
    // ("HTTP 401 Unauthorized: {...SIGN_ERROR...}") in its detail. The
    // session boundary must not match that text — the error code (41101) and
    // HTTP status (400) are business errors, not login failures.
    expect(isSdkworkSdkSessionAuthError({
      code: 41101,
      status: 400,
      detail: 'payment provider checkout failed: HTTP 401 Unauthorized: {"code":"SIGN_ERROR","message":"签名错误"}; the payment gateway rejected the request signature',
      title: "Payment gateway rejected the request",
    })).toBe(false);
    expect(isSdkworkSdkSessionAuthError({
      code: 40001,
      status: 400,
      detail: "validation failed",
    })).toBe(false);
  });

  it("does not treat a non-401 dependency failure as a session auth error", () => {
    // Regression: the App Center analytics page fans out across several
    // dependency backends. Free-text matching classified a 404/403/5xx whose
    // detail merely looked auth-shaped as an expired session, which cleared the
    // operator's session and navigated to /auth/login. Classification is now
    // structural: an explicit non-401 status is always a dependency failure.
    expect(isSdkworkSdkSessionAuthError({
      code: "NOT_FOUND",
      detail: "invalid token",
      httpStatus: 404,
      message: "invalid token",
    })).toBe(false);
    expect(isSdkworkSdkSessionAuthError({
      code: "FORBIDDEN",
      httpStatus: 403,
      message: "not logged in",
    })).toBe(false);
    expect(isSdkworkSdkSessionAuthError({
      code: "BAD_GATEWAY",
      httpStatus: 502,
      message: "token has expired",
    })).toBe(false);
    expect(isSdkworkSdkSessionAuthError({
      detail: "invalid or expired iam session",
      status: 500,
    })).toBe(false);
  });

  it("still detects a genuine session auth failure without an HTTP status", () => {
    // Envelope failures carry a business code and no HTTP status at all, so the
    // structural check must keep matching the code alone.
    expect(isSdkworkSdkSessionAuthError({
      code: "TOKEN_EXPIRED",
      msg: "whatever the backend says",
    })).toBe(true);
    expect(isSdkworkSdkSessionAuthError({
      businessCode: "40103",
      message: "session rejected",
    })).toBe(true);
  });

  it("resolves modal mode on localhost by default", () => {
    expect(resolveSdkworkSessionAuthUnauthorizedMode({
      hostname: "127.0.0.1",
      readEnv: () => undefined,
    })).toBe("modal");
  });

  it("honors explicit redirect mode", () => {
    expect(resolveSdkworkSessionAuthUnauthorizedMode({
      hostname: "127.0.0.1",
      readEnv: (name) =>
        name === "VITE_SDKWORK_SESSION_AUTH_UNAUTHORIZED_MODE" ? "redirect" : undefined,
    })).toBe("redirect");
  });

  it("clears an invalid session in debug mode without redirecting", () => {
    let cleared = false;
    let reset = false;
    const handled = handleSdkworkSessionAuthUnauthorizedError(
      {
        code: 40103,
        detail: "invalid or expired IAM session",
        status: 401,
        title: "Invalid token",
      },
      {
        clearSession: () => {
          cleared = true;
        },
        resetClients: () => {
          reset = true;
        },
        readEnv: (name) =>
          name === "VITE_SDKWORK_SESSION_AUTH_UNAUTHORIZED_MODE" ? "debug" : undefined,
      },
    );

    expect(handled).toBe(true);
    expect(cleared).toBe(true);
    expect(reset).toBe(true);
  });

  it("does not nest the redirect param when an unauthorized response arrives on an auth route", () => {
    let redirectedTo: string | undefined;
    const handled = handleSdkworkSessionAuthUnauthorizedError(
      {
        httpStatus: 401,
        message: "Authentication failed",
      },
      {
        readCurrentPath: () => "/auth/login?redirect=%2Fconsole%2Fdashboard",
        readEnv: (name) =>
          name === "VITE_SDKWORK_SESSION_AUTH_UNAUTHORIZED_MODE" ? "redirect" : undefined,
        redirectToLogin: (loginUrl) => {
          redirectedTo = loginUrl;
        },
        shouldRedirectOnUnauthorized: () => true,
      },
    );

    expect(handled).toBe(true);
    expect(redirectedTo).toBe("/auth/login");
  });

  it("keeps a single-level redirect target when an unauthorized response arrives on a protected path", () => {
    let redirectedTo: string | undefined;
    const handled = handleSdkworkSessionAuthUnauthorizedError(
      {
        httpStatus: 401,
        message: "Authentication failed",
      },
      {
        readCurrentPath: () => "/console/dashboard",
        readEnv: (name) =>
          name === "VITE_SDKWORK_SESSION_AUTH_UNAUTHORIZED_MODE" ? "redirect" : undefined,
        redirectToLogin: (loginUrl) => {
          redirectedTo = loginUrl;
        },
        shouldRedirectOnUnauthorized: () => true,
      },
    );

    expect(handled).toBe(true);
    expect(redirectedTo).toBe("/auth/login?redirect=%2Fconsole%2Fdashboard");
  });

  it("does not clear an authenticated session for Access-Token-only or anonymous requests", async () => {
    let clearCalls = 0;
    const client: SdkworkSdkClientWithHttp = {
      http: {
        request: async <TResponse>(_path: string, _options?: unknown): Promise<TResponse> =>
          Promise.reject({ httpStatus: 401 }),
      },
    };

    attachSdkworkSdkSessionAuthBoundary(client, {
      clearSession: () => {
        clearCalls += 1;
      },
      readEnv: (name) =>
        name === "VITE_SDKWORK_SESSION_AUTH_UNAUTHORIZED_MODE" ? "modal" : undefined,
    });

    await expect(client.http!.request("/oauth/device_authorizations", {
      credentialEntryBootstrap: true,
    })).rejects.toMatchObject({ httpStatus: 401 });
    await expect(client.http!.request("/oauth/device_authorizations/qr-1", {
      accessTokenOnly: true,
    })).rejects.toMatchObject({ httpStatus: 401 });
    await expect(client.http!.request("/oauth/providers", {
      skipAuth: true,
    })).rejects.toMatchObject({ httpStatus: 401 });

    expect(clearCalls).toBe(0);
  });

  it("still clears a session for a protected SDK request that returns 401", async () => {
    let clearCalls = 0;
    const client: SdkworkSdkClientWithHttp = {
      http: {
        request: async <TResponse>(_path: string, _options?: unknown): Promise<TResponse> =>
          Promise.reject({ httpStatus: 401 }),
      },
    };

    attachSdkworkSdkSessionAuthBoundary(client, {
      clearSession: () => {
        clearCalls += 1;
      },
      readEnv: (name) =>
        name === "VITE_SDKWORK_SESSION_AUTH_UNAUTHORIZED_MODE" ? "modal" : undefined,
    });

    await expect(client.http!.request("/backend/v3/api/iam/users")).rejects.toMatchObject({
      httpStatus: 401,
    });

    expect(clearCalls).toBe(1);
  });

  it("does not clear an authenticated session for a credential-entry SDK stream", async () => {
    let clearCalls = 0;
    const client: SdkworkSdkClientWithHttp = {
      http: {
        request: async <TResponse>(_path: string, _options?: unknown): Promise<TResponse> =>
          Promise.reject(new Error("The stream fixture does not issue requests")),
        async *streamJson<TResponse>(_path: string, _options?: unknown): AsyncIterable<TResponse> {
          throw { httpStatus: 401 };
        },
      },
    };

    attachSdkworkSdkSessionAuthBoundary(client, {
      clearSession: () => {
        clearCalls += 1;
      },
      readEnv: (name) =>
        name === "VITE_SDKWORK_SESSION_AUTH_UNAUTHORIZED_MODE" ? "modal" : undefined,
    });

    const readStream = async () => {
      for await (const _item of client.http!.streamJson!("/oauth/device_authorizations", {
        credentialEntryBootstrap: true,
      })) {
      }
    };

    await expect(readStream()).rejects.toMatchObject({ httpStatus: 401 });
    expect(clearCalls).toBe(0);
  });

  it("skips the session handler when another tab replaced the request session", async () => {
    let clearCalls = 0;
    let redirectCalls = 0;
    let currentIdentity = "session-old";
    const client: SdkworkSdkClientWithHttp = {
      http: {
        request: async <TResponse>(_path: string, _options?: unknown): Promise<TResponse> => {
          // Another tab signs in while this request is in flight: the stored
          // session changes before the superseded request's 401 arrives.
          currentIdentity = "session-new";
          throw { httpStatus: 401, problem: { code: 40103 } };
        },
      },
    };

    attachSdkworkSdkSessionAuthBoundary(client, {
      captureRequestSession: () => currentIdentity,
      isRequestSessionCurrent: (captured) => currentIdentity === captured,
      clearSession: () => {
        clearCalls += 1;
      },
      readEnv: (name) =>
        name === "VITE_SDKWORK_SESSION_AUTH_UNAUTHORIZED_MODE" ? "redirect" : undefined,
      redirectToLogin: () => {
        redirectCalls += 1;
      },
    });

    await expect(client.http!.request("/backend/v3/api/ai/model_vendors")).rejects.toMatchObject({
      httpStatus: 401,
    });
    expect(clearCalls).toBe(0);
    expect(redirectCalls).toBe(0);
  });

  it("still escalates a 401 when the captured request session is current", async () => {
    let clearCalls = 0;
    const currentIdentity = "session-current";
    const client: SdkworkSdkClientWithHttp = {
      http: {
        request: async <TResponse>(_path: string, _options?: unknown): Promise<TResponse> =>
          Promise.reject({ httpStatus: 401, problem: { code: 40103 } }),
      },
    };

    attachSdkworkSdkSessionAuthBoundary(client, {
      captureRequestSession: () => currentIdentity,
      isRequestSessionCurrent: (captured) => currentIdentity === captured,
      clearSession: () => {
        clearCalls += 1;
      },
      readEnv: (name) =>
        name === "VITE_SDKWORK_SESSION_AUTH_UNAUTHORIZED_MODE" ? "debug" : undefined,
    });

    await expect(client.http!.request("/backend/v3/api/ai/model_vendors")).rejects.toMatchObject({
      httpStatus: 401,
    });
    expect(clearCalls).toBe(1);
  });
});
