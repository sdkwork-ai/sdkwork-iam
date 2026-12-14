import { describe, expect, it } from "vitest";

import {
  createSdkworkAuthService,
  readSdkworkAuthLoginBindingChallenge,
  SdkworkAuthLoginBindingRequiredError,
} from "../src/auth-service.ts";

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
});
