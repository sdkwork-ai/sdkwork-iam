import { describe, expect, it, vi } from "vitest";

import {
  createSdkworkAuthService,
  readSdkworkAuthLoginBindingChallenge,
  readSdkworkAuthOAuthContactChallenge,
  SdkworkAuthLoginBindingRequiredError,
} from "../src/auth-service.ts";
import { createSdkworkIamRuntimeAuthService } from "../src/auth-iam-runtime.ts";
import { mockAccessToken, mockAuthToken } from "./authJwtFixtures.ts";

describe("sdkwork auth login binding challenge", () => {
  it("normalizes the unwrapped challenge returned by the IAM SDK", () => {
    const challenge = readSdkworkAuthLoginBindingChallenge({
      accessToken: null,
      authToken: null,
      binding: {
        boundChannels: [],
        missingChannels: ["phone", "wechat"],
        phase: "login",
        requiredChannels: ["phone", "wechat"],
      },
      challengeType: "LOGIN_BINDING_REQUIRED",
      continuationToken: "binding-ticket",
      expiresAt: 1234,
    });
    expect(challenge).toEqual({
      boundChannels: [],
      challengeType: "LOGIN_BINDING_REQUIRED",
      continuationToken: "binding-ticket",
      expiresAt: 1234,
      missingChannels: ["phone", "wechat"],
      phase: "login",
      requiredChannels: ["phone", "wechat"],
    });
    expect(new SdkworkAuthLoginBindingRequiredError(challenge!)).toBeInstanceOf(Error);
  });

  it("reads a raw API envelope and ignores unrelated challenges", () => {
    expect(
      readSdkworkAuthLoginBindingChallenge({
        code: 0,
        data: {
          challengeType: "LOGIN_BINDING_REQUIRED",
          continuationToken: "raw-ticket",
          binding: { missingChannels: ["email"], phase: "register" },
        },
      }),
    ).toMatchObject({
      continuationToken: "raw-ticket",
      missingChannels: ["email"],
      phase: "register",
    });

    expect(
      readSdkworkAuthLoginBindingChallenge({
        challengeType: "LOGIN_CONTEXT_SELECTION",
        continuationToken: "context-ticket",
      }),
    ).toBeUndefined();
  });

  it("keeps a QR password completion binding challenge out of the confirmed state", async () => {
    const service = createSdkworkAuthService({
      clearSession: () => {},
      commitSession: () => {},
      getClient: () => ({
        oauth: {
          deviceAuthorizations: {
            passwordCompletions: {
              create: async () => ({
                accessToken: null,
                authToken: null,
                binding: {
                  boundChannels: [],
                  missingChannels: ["phone"],
                  phase: "login",
                  requiredChannels: ["phone"],
                },
                challengeType: "LOGIN_BINDING_REQUIRED",
                continuationToken: "qr-binding-ticket",
              }),
            },
          },
        },
      }) as never,
    });

    const result = await service.confirmLoginQrCode({
      password: "secret",
      sessionKey: "qr-session",
      username: "alice",
    });
    expect(result.status).toBe("organizationSelectionRequired");
    expect(result.loginBindingChallenge).toMatchObject({
      continuationToken: "qr-binding-ticket",
      missingChannels: ["phone"],
      phase: "login",
    });
    expect(result.session).toBeUndefined();
  });

  it("surfaces a QR poll LOGIN_BINDING_REQUIRED challenge instead of starting a session exchange", async () => {
    const sessionExchange = vi.fn();
    const service = createSdkworkIamRuntimeAuthService({
      getRuntime: () => ({
        service: {
          auth: {
            passwordResetRequests: { create: vi.fn() },
            passwordResets: { create: vi.fn() },
            registrations: { create: vi.fn() },
            sessions: {
              create: vi.fn(),
              current: { delete: vi.fn(), retrieve: vi.fn() },
            },
            iam: { users: { current: { retrieve: vi.fn() } } },
          } as never,
          oauth: {
            deviceAuthorizations: {
              retrieve: vi.fn().mockResolvedValue({
                data: {
                  status: "login_context_selection_required",
                  challengeType: "LOGIN_BINDING_REQUIRED",
                  continuationToken: "qr-binding-ticket",
                  expiresAt: 1234,
                  binding: {
                    phase: "login",
                    requiredChannels: ["phone"],
                    boundChannels: [],
                    missingChannels: ["phone"],
                  },
                },
              }),
              sessionExchanges: { create: sessionExchange },
            },
          },
          iam: { users: { current: { retrieve: vi.fn() } } },
        } as never,
        tokenStore: { get: () => ({}), set: vi.fn() },
      }),
    });

    const result = await service.checkLoginQrCodeStatus("qr-session", {
      pollSecret: "desktop-poll-secret",
    });
    expect(result.status).toBe("organizationSelectionRequired");
    expect(result.loginBindingChallenge).toMatchObject({
      continuationToken: "qr-binding-ticket",
      missingChannels: ["phone"],
      phase: "login",
    });
    expect(result.session).toBeUndefined();
    expect(sessionExchange).not.toHaveBeenCalled();
  });

  it("reads an OAuth contact-binding challenge and surfaces it from a QR poll", async () => {
    expect(readSdkworkAuthOAuthContactChallenge({
      challengeType: "OAUTH_EMAIL_BINDING_REQUIRED",
      channel: "email",
      continuationToken: "contact-ticket",
      contactAssociation: {
        reason: "existing_account",
        maskedEmail: "us***@example.com",
        verificationCodeScene: "OAUTH_EMAIL_BINDING",
      },
    })).toMatchObject({
      challengeType: "OAUTH_EMAIL_BINDING_REQUIRED",
      channel: "email",
      continuationToken: "contact-ticket",
      maskedEmail: "us***@example.com",
      reason: "existing_account",
      verificationCodeScene: "OAUTH_EMAIL_BINDING",
    });

    const sessionExchange = vi.fn();
    const service = createSdkworkIamRuntimeAuthService({
      getRuntime: () => ({
        service: {
          auth: {
            passwordResetRequests: { create: vi.fn() },
            passwordResets: { create: vi.fn() },
            registrations: { create: vi.fn() },
            sessions: {
              create: vi.fn(),
              current: { delete: vi.fn(), retrieve: vi.fn() },
            },
          } as never,
          oauth: {
            deviceAuthorizations: {
              retrieve: vi.fn().mockResolvedValue({
                data: {
                  status: "login_context_selection_required",
                  challengeType: "OAUTH_PHONE_BINDING_REQUIRED",
                  channel: "phone",
                  continuationToken: "contact-ticket-2",
                  contactAssociation: {
                    reason: "missing_phone",
                    verificationCodeScene: "OAUTH_PHONE_BINDING",
                  },
                },
              }),
              sessionExchanges: { create: sessionExchange },
            },
          },
          iam: { users: { current: { retrieve: vi.fn() } } },
        } as never,
        tokenStore: { get: () => ({}), set: vi.fn() },
      }),
    });

    const result = await service.checkLoginQrCodeStatus("qr-session", {
      pollSecret: "desktop-poll-secret",
    });
    expect(result.oauthContactChallenge).toMatchObject({
      challengeType: "OAUTH_PHONE_BINDING_REQUIRED",
      channel: "phone",
      continuationToken: "contact-ticket-2",
    });
    expect(result.session).toBeUndefined();
    expect(sessionExchange).not.toHaveBeenCalled();
  });

  it("commits the session returned by completeOAuthContactBinding", async () => {
    const contactCreate = vi.fn().mockResolvedValue({
      accessToken: mockAccessToken("contact-access"),
      authToken: mockAuthToken("contact-auth"),
      sessionId: "contact-session",
    });
    const tokenStore = {
      get: vi.fn().mockReturnValue({}),
      set: vi.fn(),
      clear: vi.fn(),
    };
    const service = createSdkworkIamRuntimeAuthService({
      getRuntime: () => ({
        service: {
          auth: {
            passwordResetRequests: { create: vi.fn() },
            passwordResets: { create: vi.fn() },
            registrations: { create: vi.fn() },
            sessions: {
              create: vi.fn(),
              current: { delete: vi.fn(), retrieve: vi.fn() },
            },
          } as never,
          oauth: {
            phoneBindingSessions: {
              create: contactCreate,
            },
          },
          iam: { users: { current: { retrieve: vi.fn() } } },
        } as never,
        tokenStore,
      }),
    });

    const session = await service.completeOAuthContactBinding?.({
      channel: "email",
      continuationToken: "contact-ticket",
      target: "user@example.com",
      verificationCode: "123456",
    });
    expect(contactCreate).toHaveBeenCalledWith({
      channel: "email",
      continuationToken: "contact-ticket",
      email: "user@example.com",
      verificationCode: "123456",
    });
    expect(session).toMatchObject({
      accessToken: mockAccessToken("contact-access"),
      authToken: mockAuthToken("contact-auth"),
      sessionId: "contact-session",
    });
    expect(tokenStore.set).toHaveBeenCalled();
  });

  it("commits the session returned by completeLoginBinding to the runtime token store", async () => {
    const bindingCreate = vi.fn().mockResolvedValue({
      accessToken: mockAccessToken("binding-access"),
      authToken: mockAuthToken("binding-auth"),
      expiresAt: "2099-01-01T00:00:00.000Z",
      sessionId: "binding-session",
    });
    const tokenStore = {
      get: vi.fn().mockReturnValue({}),
      set: vi.fn(),
      clear: vi.fn(),
    };
    const service = createSdkworkIamRuntimeAuthService({
      getRuntime: () => ({
        service: {
          auth: {
            bindingSessions: { create: bindingCreate },
            passwordResetRequests: { create: vi.fn() },
            passwordResets: { create: vi.fn() },
            registrations: { create: vi.fn() },
            sessions: {
              create: vi.fn(),
              current: { delete: vi.fn(), retrieve: vi.fn() },
            },
            iam: { users: { current: { retrieve: vi.fn() } } },
          } as never,
          oauth: {},
          iam: { users: { current: { retrieve: vi.fn() } } },
        } as never,
        tokenStore,
      }),
    });

    const session = await service.completeLoginBinding?.({
      channel: "phone",
      continuationToken: "qr-binding-ticket",
      target: "13800138000",
      verificationCode: "123456",
    });
    expect(bindingCreate).toHaveBeenCalledWith({
      channel: "phone",
      continuationToken: "qr-binding-ticket",
      target: "13800138000",
      verificationCode: "123456",
    });
    expect(session).toMatchObject({
      accessToken: mockAccessToken("binding-access"),
      authToken: mockAuthToken("binding-auth"),
      expiresAt: "2099-01-01T00:00:00.000Z",
      sessionId: "binding-session",
    });
    expect(tokenStore.set).toHaveBeenCalledWith(expect.objectContaining({
      accessToken: mockAccessToken("binding-access"),
      authToken: mockAuthToken("binding-auth"),
      expiresAt: "2099-01-01T00:00:00.000Z",
      sessionId: "binding-session",
    }));
  });

  it("raises the typed binding challenge when binding has another required channel", async () => {
    const service = createSdkworkIamRuntimeAuthService({
      getRuntime: () => ({
        service: {
          auth: {
            bindingSessions: {
              create: vi.fn().mockResolvedValue({
                accessToken: null,
                authToken: null,
                challengeType: "LOGIN_BINDING_REQUIRED",
                continuationToken: "next-ticket",
                binding: {
                  phase: "login",
                  requiredChannels: ["phone", "email"],
                  boundChannels: ["phone"],
                  missingChannels: ["email"],
                },
              }),
            },
            passwordResetRequests: { create: vi.fn() },
            passwordResets: { create: vi.fn() },
            registrations: { create: vi.fn() },
            sessions: {
              create: vi.fn(),
              current: { delete: vi.fn(), retrieve: vi.fn() },
            },
            iam: { users: { current: { retrieve: vi.fn() } } },
          } as never,
          oauth: {},
          iam: { users: { current: { retrieve: vi.fn() } } },
        } as never,
        tokenStore: { get: () => ({}), set: vi.fn() },
      }),
    });

    await expect(service.completeLoginBinding?.({
      channel: "phone",
      continuationToken: "qr-binding-ticket",
      target: "13800138000",
      verificationCode: "123456",
    })).rejects.toMatchObject({
      name: "SdkworkAuthLoginBindingRequiredError",
      challenge: {
        continuationToken: "next-ticket",
        missingChannels: ["email"],
      },
    });
  });
});
