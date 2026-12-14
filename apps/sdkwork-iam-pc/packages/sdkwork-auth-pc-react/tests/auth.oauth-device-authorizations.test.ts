import { describe, expect, it, vi } from "vitest";

import {
  createSdkworkAuthService,
  type SdkworkAuthClient,
} from "../src/index.ts";
import { mockAccessToken, mockAuthToken } from "./authJwtFixtures.ts";

describe("sdkwork-auth-pc-react OAuth device authorization migration", () => {
  it("routes OAuth and QR login flows through the OAuth device authorization SDK surface", async () => {
    const authorizationUrlsCreate = vi.fn().mockResolvedValue({
      data: {
        authUrl: "https://auth.sdkwork.ai/oauth/github",
      },
    });
    const oauthSessionCreate = vi.fn().mockResolvedValue({
      data: {
        accessToken: mockAccessToken("oauth-access"),
        authToken: mockAuthToken("oauth-auth"),
      },
    });
    const deviceAuthorizationsCreate = vi.fn().mockResolvedValue({
      data: {
        deviceAuthorizationId: "device-auth-1",
        qrContent: {
          content: "sdkwork://auth/qr-login?device_authorization_id=device-auth-1",
          mode: "fallback_url",
        },
        status: "pending",
      },
    });
    const deviceAuthorizationsRetrieve = vi.fn().mockResolvedValue({
      data: {
        deviceAuthorizationId: "device-auth-1",
        status: "completed",
      },
    });
    const scansCreate = vi.fn().mockResolvedValue({
      data: {
        deviceAuthorizationId: "device-auth-1",
        status: "scanned",
      },
    });
    const passwordCompletionsCreate = vi.fn().mockResolvedValue({
      data: {
        accessToken: mockAccessToken("qr-access"),
        authToken: mockAuthToken("qr-auth"),
      },
    });
    const client = {
      auth: {},
      oauth: {
        authorizationUrls: {
          create: authorizationUrlsCreate,
        },
        sessions: {
          create: oauthSessionCreate,
        },
        deviceAuthorizations: {
          create: deviceAuthorizationsCreate,
          retrieve: deviceAuthorizationsRetrieve,
          scans: {
            create: scansCreate,
          },
          passwordCompletions: {
            create: passwordCompletionsCreate,
          },
        },
      },
    };
    const service = createSdkworkAuthService({
      commitSession: vi.fn(),
      getClient: () => client as unknown as SdkworkAuthClient,
    });

    await expect(service.getOAuthAuthorizationUrl({
      provider: "github",
      redirectUri: "https://app.sdkwork.ai/oauth/callback",
      scope: "profile email",
      state: "state-1",
    })).resolves.toBe("https://auth.sdkwork.ai/oauth/github");
    await service.signInWithOAuth({
      code: "oauth-code",
      provider: "github",
      state: "state-1",
    });
    await expect(service.generateLoginQrCode()).resolves.toMatchObject({
      qrContent: "sdkwork://auth/qr-login?device_authorization_id=device-auth-1",
      sessionKey: "device-auth-1",
      type: "fallback_url",
    });
    await expect(service.checkLoginQrCodeStatus(" device-auth-1 ")).resolves.toMatchObject({
      status: "confirmed",
    });
    await expect(service.callbackLoginQrCode({
      scanSource: "browser",
      sessionKey: " device-auth-1 ",
    })).resolves.toMatchObject({
      status: "scanned",
    });
    await expect(service.confirmLoginQrCode({
      password: "qr-secret",
      sessionKey: " device-auth-1 ",
      username: "qr-user",
    })).resolves.toMatchObject({
      status: "confirmed",
    });

    expect(authorizationUrlsCreate).toHaveBeenCalledWith({
      provider: "GITHUB",
      redirectUri: "https://app.sdkwork.ai/oauth/callback",
      scope: "profile email",
      state: "state-1",
    });
    expect(oauthSessionCreate).toHaveBeenCalledWith({
      code: "oauth-code",
      deviceId: undefined,
      deviceType: undefined,
      provider: "GITHUB",
      state: "state-1",
    });
    expect(deviceAuthorizationsCreate).toHaveBeenCalledWith({
      purpose: "login",
    });
    expect(deviceAuthorizationsRetrieve).toHaveBeenCalledWith("device-auth-1");
    expect(scansCreate).toHaveBeenCalledWith("device-auth-1", {
      scanSource: "browser",
    });
    expect(passwordCompletionsCreate).toHaveBeenCalledWith("device-auth-1", {
      password: "qr-secret",
      username: "qr-user",
    });
  });

  it("carries the short scan token and exchanges a completed QR even without sessionReady", async () => {
    const deviceAuthorizationsCreate = vi.fn().mockResolvedValue({
      data: {
        deviceAuthorizationId: "qr-key-2",
        pollSecret: "poll-secret",
        qrContent: {
          content: "https://app.example/auth/login?session_key=qr-key-2&scan_token=qrs-scan",
          mode: "url",
        },
        scanToken: "qrs-scan",
        sessionKey: "qr-key-2",
        status: "pending",
      },
    });
    const deviceAuthorizationsRetrieve = vi.fn().mockResolvedValue({
      data: {
        deviceAuthorizationId: "qr-key-2",
        sessionReady: false,
        status: "completed",
      },
    });
    const scansCreate = vi.fn().mockResolvedValue({
      data: { deviceAuthorizationId: "qr-key-2", status: "scanned" },
    });
    const passwordCompletionsCreate = vi.fn().mockResolvedValue({
      data: {
        accessToken: mockAccessToken("qr-access"),
        authToken: mockAuthToken("qr-auth"),
      },
    });
    const sessionExchangesCreate = vi.fn().mockResolvedValue({
      data: {
        accessToken: mockAccessToken("qr-access"),
        authToken: mockAuthToken("qr-auth"),
        user: { id: "user-1", tenantId: "100001", username: "qr-user" },
      },
    });
    const sessionCompletionsCreate = vi.fn().mockResolvedValue({
      data: { deviceAuthorizationId: "qr-key-2", status: "completed" },
    });
    const client = {
      auth: {},
      oauth: {
        deviceAuthorizations: {
          create: deviceAuthorizationsCreate,
          retrieve: deviceAuthorizationsRetrieve,
          scans: { create: scansCreate },
          passwordCompletions: { create: passwordCompletionsCreate },
          sessionExchanges: { create: sessionExchangesCreate },
          sessionCompletions: { create: sessionCompletionsCreate },
        },
      },
    };
    const commitSession = vi.fn();
    const service = createSdkworkAuthService({
      commitSession,
      getClient: () => client as unknown as SdkworkAuthClient,
    });

    const qrCode = await service.generateLoginQrCode({ purpose: "login", qrMode: "url" });
    expect(qrCode).toMatchObject({
      pollSecret: "poll-secret",
      scanToken: "qrs-scan",
      sessionKey: "qr-key-2",
    });
    expect(deviceAuthorizationsCreate).toHaveBeenCalledWith({
      purpose: "login",
      qrMode: "url",
    });

    await service.callbackLoginQrCode({
      scanSource: "browser",
      scanToken: "qrs-scan",
      sessionKey: "qr-key-2",
    });
    expect(scansCreate).toHaveBeenCalledWith("qr-key-2", {
      scanSource: "browser",
      scanToken: "qrs-scan",
    });

    await service.confirmLoginQrCode({
      password: "qr-secret",
      scanToken: "qrs-scan",
      sessionKey: "qr-key-2",
      username: "qr-user",
    });
    expect(passwordCompletionsCreate).toHaveBeenCalledWith("qr-key-2", {
      password: "qr-secret",
      scanToken: "qrs-scan",
      username: "qr-user",
    });

    const status = await service.checkLoginQrCodeStatus("qr-key-2", {
      pollSecret: "poll-secret",
    });
    expect(status.status).toBe("confirmed");
    expect(sessionExchangesCreate).toHaveBeenCalledWith("qr-key-2", {
      pollSecret: "poll-secret",
    });
    expect(commitSession).toHaveBeenCalled();

    await service.completeLoginQrCodeSession({
      scanToken: "qrs-scan",
      sessionKey: "qr-key-2",
    });
    expect(sessionCompletionsCreate).toHaveBeenCalledWith("qr-key-2", {
      scanToken: "qrs-scan",
    });
  });
});
