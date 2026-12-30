import { describe, expect, it, vi } from "vitest";

import {
  assertSdkworkIamH5AuthI18nCatalogParity,
  blockWechatAutoAuthorization,
  clearScanLoginUrlContext,
  clearOAuthFlowContext,
  clearWechatAutoAuthorizationBlock,
  createSdkworkIamH5AuthController,
  createSdkworkIamH5AuthMessages,
  isWechatAutoAuthorizationBlocked,
  readOAuthFlowContext,
  resolveSdkworkIamH5VerifyType,
  storeOAuthFlowContext,
} from "../src/index";

describe("@sdkwork/iam-h5-auth", () => {
  it("creates sessions and clears them on logout through the IAM service", async () => {
    const service = {
      auth: {
        sessions: {
          create: vi.fn().mockResolvedValue({
            accessToken: "token",
            authToken: "auth-token",
            sessionId: "sess-1",
            userId: "1",
          }),
          current: {
            delete: vi.fn().mockResolvedValue(undefined),
          },
        },
      },
    };

    const controller = createSdkworkIamH5AuthController({ service: service as never });
    const result = await controller.login({ username: "alice", password: "secret" });
    expect(result).toMatchObject({
      kind: "session",
      session: {
        sessionId: "sess-1",
        userId: "1",
      },
    });
    await controller.logout();

    expect(service.auth.sessions.create).toHaveBeenCalledWith({
      grantType: "password",
      password: "secret",
      username: "alice",
    });
    expect(service.auth.sessions.current.delete).toHaveBeenCalled();
    expect(controller.getState().session).toBeUndefined();
  });

  it("returns login context selection challenge without committing a session", async () => {
    const service = {
      auth: {
        sessions: {
          create: vi.fn().mockResolvedValue({
            challengeType: "LOGIN_CONTEXT_SELECTION",
            continuationToken: "continue-1",
            options: [{ loginScope: "TENANT", organizationId: "0", displayName: "Personal account" }],
            organizations: [{ organizationId: "org-1", displayName: "Org One" }],
          }),
          loginContextSelection: {
            create: vi.fn().mockResolvedValue({
              accessToken: "token",
              authToken: "auth-token",
              sessionId: "sess-2",
              userId: "1",
            }),
          },
        },
      },
    };

    const controller = createSdkworkIamH5AuthController({ service: service as never });
    const result = await controller.login({ username: "alice", password: "secret" });

    expect(result.kind).toBe("loginContextSelectionRequired");
    expect(controller.getState().status).toBe("loginContextSelectionRequired");
    expect(controller.getState().session).toBeUndefined();

    await expect(controller.selectPersonalLogin({ continuationToken: "continue-1" })).resolves.toMatchObject({
      sessionId: "sess-2",
    });
    expect(service.auth.sessions.loginContextSelection.create).toHaveBeenCalledWith({
      continuationToken: "continue-1",
      loginScope: "TENANT",
      organizationId: "0",
    });
  });

  it("forwards the selected login account type to the generated IAM app SDK", async () => {
    const service = {
      auth: {
        sessions: {
          create: vi.fn().mockResolvedValue({
            accessToken: "token",
            authToken: "auth-token",
            sessionId: "sess-enterprise",
            userId: "1",
          }),
        },
      },
    };

    const controller = createSdkworkIamH5AuthController({ service: service as never });
    await controller.login({
      accountType: "enterprise",
      password: "secret",
      username: "owner",
    });
    expect(service.auth.sessions.create).toHaveBeenCalledWith({
      accountType: "enterprise",
      grantType: "password",
      password: "secret",
      username: "owner",
    });
  });

  it("reads the server-resolved account-scope policy from IAM runtime metadata", async () => {
    const retrieve = vi.fn().mockResolvedValue({
      accountScopePolicy: {
        personalLoginEnabled: false,
        enterpriseLoginEnabled: true,
        personalRegistrationEnabled: true,
        enterpriseRegistrationEnabled: true,
      },
    });
    const service = {
      system: {
        iam: {
          runtime: {
            retrieve,
          },
        },
      },
    };

    const controller = createSdkworkIamH5AuthController({ service: service as never });
    await expect(controller.getAccountScopePolicy?.()).resolves.toEqual({
      personalLoginEnabled: false,
      enterpriseLoginEnabled: true,
      personalRegistrationEnabled: false,
      enterpriseRegistrationEnabled: true,
    });
    expect(retrieve).toHaveBeenCalledOnce();
  });

  it("creates typed WeChat mini program and OAuth sessions", async () => {
    const service = {
      oauth: {
        authorizationUrls: {
          create: vi.fn().mockResolvedValue({ authUrl: "https://open.weixin.qq.com/auth" }),
        },
        miniProgramSessions: {
          create: vi.fn().mockResolvedValue({ authToken: "mini-auth", accessToken: "mini-access" }),
        },
        sessions: {
          create: vi.fn().mockResolvedValue({ authToken: "oauth-auth", accessToken: "oauth-access" }),
        },
      },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });

    await expect(controller.loginWithMiniProgram({
      jsCode: "wx-code",
      surfaceCode: "consumer-mini",
    })).resolves.toMatchObject({ kind: "session", session: { authToken: "mini-auth" } });
    await expect(controller.loginWithOAuth({
      code: "oauth-code",
      provider: "wechat",
      redirectUri: "https://example.com/auth/callback",
      state: "oauth-state",
    })).resolves.toMatchObject({ kind: "session", session: { authToken: "oauth-auth" } });
    await expect(controller.createOAuthAuthorizationUrl({
      provider: "wechat",
      redirectUri: "https://example.com/auth/callback",
    })).resolves.toBe("https://open.weixin.qq.com/auth");

    expect(service.oauth.miniProgramSessions.create).toHaveBeenCalledWith({
      jsCode: "wx-code",
      surfaceCode: "consumer-mini",
    });
  });

  it("returns an email ownership-proof challenge and completes it through the contact-binding API", async () => {
    const service = {
      oauth: {
        sessions: {
          create: vi.fn().mockResolvedValue({
            challengeType: "OAUTH_EMAIL_BINDING_REQUIRED",
            channel: "email",
            continuationToken: "ticket-1",
            contactAssociation: {
              maskedEmail: "us***@example.com",
              reason: "existing_account",
              verificationCodeScene: "OAUTH_EMAIL_BINDING",
            },
          }),
        },
        phoneBindingSessions: {
          create: vi.fn().mockResolvedValue({
            accessToken: "linked-access",
            authToken: "linked-auth",
          }),
          verificationCodeRequests: {
            create: vi.fn().mockResolvedValue({ accepted: true }),
          },
        },
      },
    };
    const verificationCodeClient = { send: vi.fn().mockResolvedValue(undefined) };
    const controller = createSdkworkIamH5AuthController({
      service: service as never,
      verificationCodeClient,
    });

    const challenged = await controller.loginWithOAuth({
      code: "oauth-code",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
      state: "oauth-state",
    });
    expect(challenged.kind).toBe("oauthContactBindingRequired");
    if (challenged.kind !== "oauthContactBindingRequired") {
      return;
    }
    expect(challenged.challenge.channel).toBe("email");
    expect(challenged.challenge.maskedEmail).toBe("us***@example.com");
    expect(controller.getState().status).toBe("oauthContactBindingRequired");

    await expect(controller.requestOAuthContactBindingCode({
      channel: "email",
      continuationToken: "ticket-1",
      target: "user@example.com",
    })).resolves.toEqual({});
    expect(service.oauth.phoneBindingSessions.verificationCodeRequests.create)
      .toHaveBeenCalledWith({
        channel: "email",
        continuationToken: "ticket-1",
        email: "user@example.com",
      });
    // The IAM endpoint owns SMS/email issuance; the client must not send a
    // second code through the standalone messaging client.
    expect(verificationCodeClient.send).not.toHaveBeenCalled();

    const completed = await controller.completeOAuthContactBinding({
      channel: "email",
      code: "123456",
      continuationToken: "ticket-1",
      target: "user@example.com",
    });
    expect(completed).toMatchObject({
      kind: "session",
      session: { authToken: "linked-auth" },
    });
    expect(service.oauth.phoneBindingSessions.create).toHaveBeenCalledWith({
      channel: "email",
      continuationToken: "ticket-1",
      email: "user@example.com",
      verificationCode: "123456",
    });
  });

  it("parses provider scan-login OAuth states with and without poll secret", async () => {
    const {
      readScanLoginPollSecretFromOAuthState,
      readScanLoginProviderFromOAuthState,
      readScanLoginScanTokenFromOAuthState,
      readScanLoginSessionKeyFromOAuthState,
      buildScanLoginOAuthState,
    } = await import("../src/index");

    // New provider-mode format: p:<provider>:<sessionKey>:<pollSecret>
    const providerState = "p:wechat_open:qr-session-1:qr-poll-secret-1";
    expect(readScanLoginProviderFromOAuthState(providerState)).toBe("wechat_open");
    expect(readScanLoginSessionKeyFromOAuthState(providerState)).toBe("qr-session-1");
    expect(readScanLoginPollSecretFromOAuthState(providerState)).toBe("qr-poll-secret-1");

    // Legacy provider-mode format (no poll secret) stays parseable.
    const legacyProviderState = "p:dingtalk:qr-session-2";
    expect(readScanLoginProviderFromOAuthState(legacyProviderState)).toBe("dingtalk");
    expect(readScanLoginSessionKeyFromOAuthState(legacyProviderState)).toBe("qr-session-2");
    expect(readScanLoginPollSecretFromOAuthState(legacyProviderState)).toBeUndefined();

    // Legacy WeChat URL-mode format: scan:<sessionKey>
    const wechatState = "scan:qr-session-3";
    expect(readScanLoginProviderFromOAuthState(wechatState)).toBe("wechat");
    expect(readScanLoginSessionKeyFromOAuthState(wechatState)).toBe("qr-session-3");
    expect(readScanLoginPollSecretFromOAuthState(wechatState)).toBeUndefined();
    expect(readScanLoginScanTokenFromOAuthState(wechatState)).toBeUndefined();

    // H5 OAuth state now carries the short scanner token so the callback can
    // complete a QR session without sessionStorage (private browsing).
    const scannableWechatState = buildScanLoginOAuthState(
      "qr-session-4",
      undefined,
      "qrs-scan-token-4",
    );
    expect(scannableWechatState).toBe("scan:qr-session-4:qrs-scan-token-4");
    expect(readScanLoginProviderFromOAuthState(scannableWechatState)).toBe("wechat");
    expect(readScanLoginSessionKeyFromOAuthState(scannableWechatState)).toBe("qr-session-4");
    expect(readScanLoginScanTokenFromOAuthState(scannableWechatState)).toBe("qrs-scan-token-4");
    expect(readScanLoginPollSecretFromOAuthState(scannableWechatState)).toBeUndefined();
    expect(buildScanLoginOAuthState("qr-session-5")).toBe("scan:qr-session-5");

    // Server-generated opaque states carry no scan-login context.
    expect(readScanLoginSessionKeyFromOAuthState("oauthstate_abc")).toBeUndefined();
    expect(readScanLoginProviderFromOAuthState(undefined)).toBeUndefined();
    expect(readScanLoginPollSecretFromOAuthState(undefined)).toBeUndefined();
    expect(readScanLoginScanTokenFromOAuthState(undefined)).toBeUndefined();
  });

  it("logs in with a phone or email verification code through sessions.create", async () => {
    const service = {
      auth: {
        sessions: {
          create: vi.fn().mockResolvedValue({
            accessToken: "token",
            authToken: "auth-token",
            sessionId: "sess-code",
            userId: "1",
          }),
        },
      },
    };

    const controller = createSdkworkIamH5AuthController({ service: service as never });
    const phoneResult = await controller.loginWithCode({ target: "13800138000", code: "8888" });
    expect(phoneResult).toMatchObject({ kind: "session", session: { sessionId: "sess-code" } });
    expect(service.auth.sessions.create).toHaveBeenLastCalledWith({
      code: "8888",
      grantType: "phone_code",
      phone: "13800138000",
    });

    const emailResult = await controller.loginWithCode({ target: "a@example.com", code: "8888" });
    expect(emailResult).toMatchObject({ kind: "session", session: { sessionId: "sess-code" } });
    expect(service.auth.sessions.create).toHaveBeenLastCalledWith({
      code: "8888",
      grantType: "email_code",
      email: "a@example.com",
    });
  });

  it("returns login context selection challenge for code login", async () => {
    const service = {
      auth: {
        sessions: {
          create: vi.fn().mockResolvedValue({
            challengeType: "LOGIN_CONTEXT_SELECTION",
            continuationToken: "continue-code",
            options: [{ loginScope: "TENANT", organizationId: "0", displayName: "Personal account" }],
            organizations: [],
          }),
        },
      },
    };

    const controller = createSdkworkIamH5AuthController({ service: service as never });
    const result = await controller.loginWithCode({ target: "13800138000", code: "8888" });
    expect(result.kind).toBe("loginContextSelectionRequired");
    expect(controller.getState().status).toBe("loginContextSelectionRequired");
    expect(controller.getState().session).toBeUndefined();
  });

  it("registers an account through registrations.create with a verification code", async () => {
    const service = {
      auth: {
        registrations: {
          create: vi.fn().mockResolvedValue({
            accessToken: "token",
            authToken: "auth-token",
            sessionId: "sess-register",
            userId: "1",
          }),
        },
      },
    };

    const controller = createSdkworkIamH5AuthController({ service: service as never });
    await expect(controller.register({
      account: "13800138000",
      code: "8888",
      confirmPassword: "secret",
      password: "secret",
    })).resolves.toMatchObject({ kind: "session", session: { sessionId: "sess-register" } });
    expect(service.auth.registrations.create).toHaveBeenCalledWith({
      channel: "PHONE",
      confirmPassword: "secret",
      password: "secret",
      username: "13800138000",
      verificationCode: "8888",
    });
  });

  it("registers an enterprise account with accountType and organizationName", async () => {
    const service = {
      auth: {
        registrations: {
          create: vi.fn().mockResolvedValue({
            accessToken: "token",
            authToken: "auth-token",
            sessionId: "sess-enterprise",
            userId: "7",
          }),
        },
      },
    };

    const controller = createSdkworkIamH5AuthController({ service: service as never });
    await expect(controller.register({
      account: "boss@example.com",
      accountType: "enterprise",
      confirmPassword: "secret",
      organizationName: "Acme Inc",
      password: "secret",
    })).resolves.toMatchObject({ kind: "session", session: { sessionId: "sess-enterprise" } });
    expect(service.auth.registrations.create).toHaveBeenCalledWith({
      accountType: "enterprise",
      confirmPassword: "secret",
      organizationName: "Acme Inc",
      password: "secret",
      username: "boss@example.com",
    });
  });

  it("resets the password through passwordResetRequests and passwordResets", async () => {
    const service = {
      auth: {
        passwordResetRequests: {
          create: vi.fn().mockResolvedValue(undefined),
        },
        passwordResets: {
          create: vi.fn().mockResolvedValue(undefined),
        },
      },
    };

    const controller = createSdkworkIamH5AuthController({ service: service as never });
    await controller.resetPassword({
      account: "a@example.com",
      code: "8888",
      newPassword: "new-secret",
    });
    expect(service.auth.passwordResetRequests.create).toHaveBeenCalledWith({
      account: "a@example.com",
      channel: "EMAIL",
    });
    expect(service.auth.passwordResets.create).toHaveBeenCalledWith({
      account: "a@example.com",
      code: "8888",
      confirmPassword: "new-secret",
      newPassword: "new-secret",
    });
    expect(controller.getState().session).toBeUndefined();
  });

  it("sends verification codes through the injected verification code client when no IAM endpoint is available", async () => {
    const service = { auth: {} };
    const verificationCodeClient = {
      send: vi.fn().mockResolvedValue(undefined),
    };
    const controller = createSdkworkIamH5AuthController({
      service: service as never,
      verificationCodeClient,
    });

    await controller.sendVerificationCode({
      scene: "LOGIN",
      target: "13800138000",
      verifyType: "PHONE",
    });
    expect(verificationCodeClient.send).toHaveBeenCalledWith({
      scene: "LOGIN",
      target: "13800138000",
      verifyType: "PHONE",
    });
  });

  it("uses the IAM verification-code endpoint in the H5 runtime when no messaging client is injected", async () => {
    const create = vi.fn().mockResolvedValue({ accepted: true });
    const service = {
      auth: {
        verificationCodeRequests: { create },
      },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });

    await controller.sendVerificationCode({
      scene: "LOGIN",
      target: "user@example.com",
      verifyType: "EMAIL",
    });
    expect(create).toHaveBeenCalledWith({
      channel: "email",
      scene: "LOGIN",
      target: "user@example.com",
    });
  });

  it("fails closed when no verification code client is injected", async () => {
    const controller = createSdkworkIamH5AuthController({ service: { auth: {} } as never });
    await expect(controller.sendVerificationCode({
      scene: "REGISTER",
      target: "13800138000",
      verifyType: "PHONE",
    })).rejects.toThrow(/unavailable/i);
  });

  it("resolves the verification channel from the account value", () => {
    expect(resolveSdkworkIamH5VerifyType("13800138000")).toBe("PHONE");
    expect(resolveSdkworkIamH5VerifyType("a@example.com")).toBe("EMAIL");
    expect(resolveSdkworkIamH5VerifyType("  user@corp.cn ")).toBe("EMAIL");
  });

  it("keeps en-US and zh-CN auth message catalogs in parity", () => {
    expect(() => assertSdkworkIamH5AuthI18nCatalogParity()).not.toThrow();
    const zh = createSdkworkIamH5AuthMessages("zh-CN");
    const en = createSdkworkIamH5AuthMessages("en-US");
    expect(zh.modes.loginPwd).toBe("密码登录");
    expect(zh.actions.agreeAndLogin).toBe("同意并登录");
    expect(zh.toasts.agreeTermsFirst).toBe("请先阅读并同意条款");
    expect(en.modes.loginPwd).toBe("Password sign in");
    expect(en.actions.agreeAndLogin).toBe("Agree & Sign in");
    expect(Object.keys(zh).sort()).toEqual(Object.keys(en).sort());
    expect(zh.oauth.authorizeWithWechat).toBe("微信授权登录");
    expect(en.oauth.authorizeWithWechat).toBe("Authorize with WeChat");
    expect(zh.oauth.silentSigningIn).toContain("静默");
    expect(en.oauth.silentSigningIn).toContain("silent");
  });

  it("forwards the WeChat OAuth scope to authorizationUrls.create", async () => {
    const service = {
      oauth: {
        authorizationUrls: {
          create: vi.fn().mockResolvedValue({ authUrl: "https://open.weixin.qq.com/auth" }),
        },
      },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });

    await expect(controller.createOAuthAuthorizationUrl({
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
      scope: "snsapi_base",
      state: "scan:qr-1",
    })).resolves.toBe("https://open.weixin.qq.com/auth");

    expect(service.oauth.authorizationUrls.create).toHaveBeenCalledWith({
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
      scope: "snsapi_base",
      state: "scan:qr-1",
    });
  });

  it("begins a silent WeChat authorization: snsapi_base scope and stored flow context", async () => {
    const service = {
      oauth: {
        authorizationUrls: {
          create: vi.fn().mockResolvedValue({ authUrl: "https://open.weixin.qq.com/auth" }),
        },
      },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });

    await expect(controller.beginOAuthAuthorization({
      mode: "silent",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
    })).resolves.toBeUndefined();

    expect(service.oauth.authorizationUrls.create).toHaveBeenCalledWith({
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
      scope: "snsapi_base",
    });
    // Navigation to the provider page never completes inside jsdom, so the
    // flow stays pending with the context stored for the callback screen.
    expect(controller.getState().status).toBe("loading");
    expect(readOAuthFlowContext()).toEqual({
      mode: "silent",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
    });
    clearOAuthFlowContext();
  });

  it("begins an explicit WeChat authorization with snsapi_userinfo (点击授权)", async () => {
    const service = {
      oauth: {
        authorizationUrls: {
          create: vi.fn().mockResolvedValue({ url: "https://open.weixin.qq.com/consent" }),
        },
      },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });

    await expect(controller.beginOAuthAuthorization({
      mode: "explicit",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
      state: "scan:qr-1",
    })).resolves.toBeUndefined();

    expect(service.oauth.authorizationUrls.create).toHaveBeenCalledWith({
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
      scope: "snsapi_userinfo",
      state: "scan:qr-1",
    });
    expect(readOAuthFlowContext()?.mode).toBe("explicit");
    clearOAuthFlowContext();
  });

  it("clears the stored flow context when beginning authorization fails", async () => {
    storeOAuthFlowContext({
      mode: "explicit",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
    });
    const service = {
      oauth: {
        authorizationUrls: {
          create: vi.fn().mockRejectedValue(new Error("provider is not configured")),
        },
      },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });

    await expect(controller.beginOAuthAuthorization({
      mode: "silent",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
    })).rejects.toThrow("provider is not configured");

    expect(controller.getState().status).toBe("error");
    expect(readOAuthFlowContext()).toBeUndefined();
  });

  it("round-trips the OAuth flow context through sessionStorage", () => {
    expect(readOAuthFlowContext()).toBeUndefined();
    storeOAuthFlowContext({
      mode: "silent",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
    });
    expect(readOAuthFlowContext()).toEqual({
      mode: "silent",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
    });
    clearOAuthFlowContext();
    expect(readOAuthFlowContext()).toBeUndefined();

    // Invalid or partial records are rejected instead of half-read.
    storeOAuthFlowContext({
      mode: "silent",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
    });
    window.sessionStorage.setItem(
      "sdkwork.iam.h5.oauthFlow",
      JSON.stringify({ mode: "mystery", provider: "wechat", redirectUri: "x" }),
    );
    expect(readOAuthFlowContext()).toBeUndefined();
    clearOAuthFlowContext();
  });

  it("round-trips the WeChat auto-authorization block", () => {
    expect(isWechatAutoAuthorizationBlocked()).toBe(false);
    blockWechatAutoAuthorization();
    expect(isWechatAutoAuthorizationBlocked()).toBe(true);
    clearWechatAutoAuthorizationBlock();
    expect(isWechatAutoAuthorizationBlocked()).toBe(false);
  });

  it("clears the WeChat auto-authorization block when an authorization begins", async () => {
    blockWechatAutoAuthorization();
    const service = {
      oauth: {
        authorizationUrls: {
          create: vi.fn().mockResolvedValue({ authUrl: "https://open.weixin.qq.com/auth" }),
        },
      },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });

    await controller.beginOAuthAuthorization({
      mode: "explicit",
      provider: "wechat",
      redirectUri: "https://example.com/oauth/callback",
    });

    // Beginning an authorization is explicit user intent; the deny-loop
    // guard no longer applies.
    expect(isWechatAutoAuthorizationBlocked()).toBe(false);
    clearOAuthFlowContext();
  });

  it("reads scan_token and the selected official-account OAuth context from a scan URL", async () => {
    clearScanLoginUrlContext();
    window.history.replaceState(
      {},
      "",
      "/auth/login?session_key=qr-1&purpose=register&scan_source=qr&scan_token=qrs-1&oauth_account_id=acct-1&oauth_scope=base#poll_secret=poll-1",
    );
    const complete = vi.fn().mockResolvedValue({});
    const service = {
      oauth: {
        deviceAuthorizations: {
          sessionCompletions: { create: complete },
        },
      },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });

    expect(controller.resolveScanLoginContext()).toMatchObject({
      oauthAccountId: "acct-1",
      oauthScope: "base",
      pollSecret: "poll-1",
      purpose: "register",
      scanToken: "qrs-1",
      sessionKey: "qr-1",
    });

    await controller.completeScanLogin({
      pollSecret: "poll-1",
      scanToken: "qrs-1",
      sessionKey: "qr-1",
    });
    expect(complete).toHaveBeenCalledWith("qr-1", {
      pollSecret: "poll-1",
      scanToken: "qrs-1",
    });

    clearScanLoginUrlContext();
    window.history.replaceState({}, "", "/");
  });

  it("surfaces LOGIN_BINDING_REQUIRED and completes a phone binding", async () => {
    const service = {
      auth: {
        sessions: {
          create: vi.fn().mockResolvedValue({
            challengeType: "LOGIN_BINDING_REQUIRED",
            continuationToken: "bind-1",
            binding: {
              boundChannels: [],
              missingChannels: ["phone"],
              phase: "login",
              requiredChannels: ["phone"],
            },
          }),
        },
        bindingSessions: {
          create: vi.fn().mockResolvedValue({
            accessToken: "token",
            authToken: "auth-token",
            sessionId: "sess-bind",
            userId: "1",
          }),
          verificationCodeRequests: {
            create: vi.fn().mockResolvedValue({ accepted: true, devCode: "123456" }),
          },
        },
      },
    };
    const controller = createSdkworkIamH5AuthController({ service: service as never });

    const login = await controller.login({ username: "alice", password: "secret" });
    expect(login.kind).toBe("loginBindingRequired");
    expect(controller.getState().status).toBe("loginBindingRequired");
    expect(controller.getState().loginBindingChallenge?.missingChannels).toEqual(["phone"]);

    const code = await controller.requestLoginBindingCode({
      channel: "phone",
      continuationToken: "bind-1",
      target: "13800138000",
    });
    expect(code.devCode).toBe("123456");
    expect(service.auth.bindingSessions.verificationCodeRequests.create).toHaveBeenCalledWith({
      channel: "phone",
      continuationToken: "bind-1",
      target: "13800138000",
    });

    const completed = await controller.completeLoginBinding({
      channel: "phone",
      continuationToken: "bind-1",
      target: "13800138000",
      verificationCode: "123456",
    });
    expect(completed.kind).toBe("session");
    expect(controller.getState().session?.accessToken).toBe("token");
    expect(controller.getState().loginBindingChallenge).toBeUndefined();
  });
});
