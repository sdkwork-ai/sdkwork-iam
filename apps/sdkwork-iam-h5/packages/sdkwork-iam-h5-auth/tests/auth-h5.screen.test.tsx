import { fireEvent, render, screen } from "@testing-library/react";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";
import { describe, expect, it, vi } from "vitest";

import {
  SDKWORK_IAM_H5_AUTH_I18N_CATALOG,
  SdkworkIamH5AuthEnterpriseLoginScreen,
  SdkworkIamH5AuthPersonalLoginScreen,
  SdkworkIamH5AuthLoginScreen,
} from "../src/index";
import type {
  SdkworkIamH5AuthController,
  SdkworkIamH5OAuthProvider,
} from "../src/index";

function createFakeController(overrides: Partial<SdkworkIamH5AuthController> = {}) {
  const provider: SdkworkIamH5OAuthProvider[] = [];
  return {
    beginOAuthAuthorization: vi.fn().mockResolvedValue(undefined),
    completeScanLogin: vi.fn().mockResolvedValue(undefined),
    createOAuthAuthorizationUrl: vi.fn().mockResolvedValue("https://open.weixin.qq.com/auth"),
    getAccountScopePolicy: vi.fn().mockResolvedValue(undefined),
    getState: () => ({ status: "idle" as const }),
    listOAuthProviders: vi.fn().mockResolvedValue(provider),
    login: vi.fn().mockResolvedValue({ kind: "session", session: { sessionId: "s" } }),
    loginWithCode: vi.fn().mockResolvedValue({ kind: "session", session: { sessionId: "s" } }),
    loginWithOAuth: vi.fn().mockResolvedValue({ sessionId: "s" }),
    loginWithMiniProgram: vi.fn().mockResolvedValue({ sessionId: "s" }),
    logout: vi.fn().mockResolvedValue(undefined),
    register: vi.fn().mockResolvedValue({ kind: "session", session: { sessionId: "s" } }),
    resetPassword: vi.fn().mockResolvedValue(undefined),
    resolveScanLoginContext: () => undefined,
    selectOrganization: vi.fn().mockResolvedValue({ sessionId: "s" }),
    selectPersonalLogin: vi.fn().mockResolvedValue({ sessionId: "s" }),
    sendVerificationCode: vi.fn().mockResolvedValue(undefined),
    ...overrides,
  } as unknown as SdkworkIamH5AuthController;
}
function renderLogin(
  controller: SdkworkIamH5AuthController,
  runtimeConfig?: {
    accountScopePolicy?: {
      personalLoginEnabled?: boolean;
      enterpriseLoginEnabled?: boolean;
      personalRegistrationEnabled?: boolean;
      enterpriseRegistrationEnabled?: boolean;
    };
  },
) {
  return render(
    <SdkworkI18nProvider catalogs={[SDKWORK_IAM_H5_AUTH_I18N_CATALOG]} locale="zh-CN">
      <SdkworkIamH5AuthLoginScreen controller={controller} runtimeConfig={runtimeConfig} />
    </SdkworkI18nProvider>,
  );
}

/** Toggles the round terms checkbox (the visible span is decorative). */
function clickTermsCheckbox() {
  fireEvent.click(screen.getByRole("checkbox"));
}

describe("@sdkwork/iam-h5-auth login screen (design)", () => {
  it("renders the password-login design: title, account/password inputs, disabled primary action, mode links, third-party divider and terms footer", () => {
    renderLogin(createFakeController());

    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("密码登录");
    expect(screen.getByText("账号")).toBeTruthy();
    expect(screen.getByPlaceholderText("手机号或邮箱")).toBeTruthy();
    expect(screen.getByPlaceholderText("请输入密码")).toBeTruthy();

    const primary = screen.getByRole("button", { name: "同意并登录" });
    expect((primary as HTMLButtonElement).disabled).toBe(true);

    expect(screen.getByText("用验证码登录")).toBeTruthy();
    expect(screen.getByText("找回密码")).toBeTruthy();
    expect(screen.getByText("注册账号")).toBeTruthy();
    expect(screen.getByText("其他开放平台登录")).toBeTruthy();
    expect(screen.getByRole("checkbox")).toBeTruthy();
    expect(screen.getByRole("button", { name: "软件许可及服务协议" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "隐私保护指引" })).toBeTruthy();
  });

  it("switches to code login, register and forgot modes and back", () => {
    renderLogin(createFakeController());

    fireEvent.click(screen.getByText("用验证码登录"));
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("验证码登录");
    expect(screen.getByPlaceholderText("请输入验证码")).toBeTruthy();
    expect(screen.getByText("获取验证码")).toBeTruthy();
    expect(screen.getByText("用密码登录")).toBeTruthy();

    fireEvent.click(screen.getByText("注册账号"));
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("手机号注册");
    expect(screen.getByPlaceholderText("请输入密码")).toBeTruthy();
    expect(screen.getByPlaceholderText("请输入验证码")).toBeTruthy();

    fireEvent.click(screen.getByText("返回登录"));
    fireEvent.click(screen.getByText("找回密码"));
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("找回密码");
    expect(screen.getByPlaceholderText("设置新密码")).toBeTruthy();
    expect(screen.getByText("返回登录")).toBeTruthy();
  });

  it("opens directly in the mode a route asks for", () => {
    // `/auth/register` and `/auth/forgot-password` are separate routes that mount
    // this one screen; the mode must be the entry point, not something the user
    // has to click through to after a deep link.
    const register = render(
      <SdkworkI18nProvider catalogs={[SDKWORK_IAM_H5_AUTH_I18N_CATALOG]} locale="zh-CN">
        <SdkworkIamH5AuthLoginScreen controller={createFakeController()} initialMode="register" />
      </SdkworkI18nProvider>,
    );
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("手机号注册");
    expect(screen.getByPlaceholderText("请输入验证码")).toBeTruthy();
    register.unmount();

    render(
      <SdkworkI18nProvider catalogs={[SDKWORK_IAM_H5_AUTH_I18N_CATALOG]} locale="zh-CN">
        <SdkworkIamH5AuthLoginScreen controller={createFakeController()} initialMode="forgot" />
      </SdkworkI18nProvider>,
    );
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("找回密码");
    expect(screen.getByPlaceholderText("设置新密码")).toBeTruthy();
  });

  it("requires agreeing to the terms before submitting", async () => {
    const controller = createFakeController();
    renderLogin(controller);

    fireEvent.change(screen.getByPlaceholderText("手机号或邮箱"), {
      target: { value: "13800138000" },
    });
    fireEvent.change(screen.getByPlaceholderText("请输入密码"), { target: { value: "secret" } });

    const primary = screen.getByRole("button", { name: "同意并登录" }) as HTMLButtonElement;
    // "我已阅读" is checked by default, so the primary action is enabled.
    expect(primary.disabled).toBe(false);

    fireEvent.click(screen.getByText("软件许可及服务协议"));
    expect(screen.getByText("知道了")).toBeTruthy();
    fireEvent.click(screen.getByText("知道了"));

    // Unchecking the agreement disables submission; re-checking re-enables it.
    clickTermsCheckbox();
    expect(primary.disabled).toBe(true);

    clickTermsCheckbox();
    expect(primary.disabled).toBe(false);

    fireEvent.click(primary);
    await vi.waitFor(() => {
      expect(controller.login).toHaveBeenCalledWith({ password: "secret", username: "13800138000" });
    });
  });

  it("sends the verification code through the controller and starts the countdown", async () => {
    const controller = createFakeController();
    renderLogin(controller);

    fireEvent.click(screen.getByText("用验证码登录"));
    fireEvent.change(screen.getByPlaceholderText("手机号或邮箱"), {
      target: { value: "13800138000" },
    });
    fireEvent.click(screen.getByText("获取验证码"));

    await vi.waitFor(() => {
      expect(controller.sendVerificationCode).toHaveBeenCalledWith({
        scene: "LOGIN",
        target: "13800138000",
        verifyType: "PHONE",
      });
    });
    await vi.waitFor(() => {
      expect(screen.getByText(/^60s$/)).toBeTruthy();
    });
  });

  it("fails closed with a friendly message when the verification code client is absent", async () => {
    const controller = createFakeController({
      sendVerificationCode: vi.fn().mockRejectedValue(new Error("Verification code service is unavailable in this app; try password login.")),
    });
    renderLogin(controller);

    fireEvent.click(screen.getByText("用验证码登录"));
    fireEvent.change(screen.getByPlaceholderText("手机号或邮箱"), {
      target: { value: "13800138000" },
    });
    fireEvent.click(screen.getByText("获取验证码"));

    await vi.waitFor(() => {
      expect(screen.getByText("验证码服务暂不可用，请使用密码登录")).toBeTruthy();
    });
  });

  it("auto-authorizes WeChat for an official-account web-OAuth scan link with the configured account and scan state", async () => {
    Object.defineProperty(navigator, "userAgent", {
      configurable: true,
      value:
        "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 " +
        "(KHTML, like Gecko) Mobile/15E148 MicroMessenger/8.0.49",
    });
    const beginOAuthAuthorization = vi.fn().mockResolvedValue(undefined);
    const controller = createFakeController({
      beginOAuthAuthorization,
      listOAuthProviders: vi.fn().mockResolvedValue([{
        providerCode: "wechat",
        displayName: "WeChat",
        loginScope: "base",
        supportsLogin: true,
      }]),
      resolveScanLoginContext: () => ({
        oauthAccountId: "acct-1",
        oauthScope: "userinfo",
        scanToken: "qrs-scan-1",
        sessionKey: "qr-session-1",
      }),
    });
    renderLogin(controller);

    await vi.waitFor(() => {
      expect(beginOAuthAuthorization).toHaveBeenCalledWith({
        accountId: "acct-1",
        mode: "explicit",
        provider: "wechat",
        redirectUri: `${window.location.origin}/oauth/callback`,
        state: "scan:qr-session-1:qrs-scan-1",
      });
    });
  });

  it("starts the explicit WeChat consent flow when the WeChat entry is clicked without host takeover", async () => {
    // WeChat web authorization only runs inside the WeChat in-app browser.
    Object.defineProperty(navigator, "userAgent", {
      configurable: true,
      value:
        "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 " +
        "(KHTML, like Gecko) Mobile/15E148 MicroMessenger/8.0.49",
    });
    const controller = createFakeController({
      listOAuthProviders: vi.fn().mockResolvedValue([]),
    });
    renderLogin(controller);

    // Fallback third-party row renders the WeChat glyph (green #07C160 path).
    const wechatButton = screen.getByRole("button", { name: "微信" });
    expect(wechatButton.querySelector('svg path[fill="#07C160"]')).not.toBeNull();

    fireEvent.click(wechatButton);

    await vi.waitFor(() => {
      expect(controller.beginOAuthAuthorization).toHaveBeenCalledTimes(1);
    });
    // 点击授权：显式 consent flow (snsapi_userinfo)。
    expect(controller.beginOAuthAuthorization).toHaveBeenCalledWith(
      expect.objectContaining({ mode: "explicit", provider: "wechat" }),
    );
  });

  it("explains the WeChat-only constraint when the entry is clicked outside WeChat", async () => {
    // Reset the UA to a non-WeChat browser (the previous test stubbed it).
    Object.defineProperty(navigator, "userAgent", {
      configurable: true,
      value:
        "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 " +
        "(KHTML, like Gecko) Mobile/15E148",
    });
    const controller = createFakeController({
      listOAuthProviders: vi.fn().mockResolvedValue([]),
    });
    renderLogin(controller);

    const wechatButton = screen.getByRole("button", { name: "微信" });
    fireEvent.click(wechatButton);

    await vi.waitFor(() => {
      expect(screen.getByText(/微信登录仅支持在微信中打开/)).toBeTruthy();
    });
    expect(controller.beginOAuthAuthorization).not.toHaveBeenCalled();
  });

  it("sends the enterprise account type when the server policy allows enterprise login only", async () => {
    const controller = createFakeController();
    renderLogin(controller, {
      accountScopePolicy: {
        personalLoginEnabled: false,
        enterpriseLoginEnabled: true,
        personalRegistrationEnabled: false,
        enterpriseRegistrationEnabled: true,
      },
    });

    expect(screen.queryByRole("radio", { name: "个人" })).toBeNull();
    fireEvent.change(screen.getByPlaceholderText("手机号或邮箱"), {
      target: { value: "owner@example.com" },
    });
    fireEvent.change(screen.getByPlaceholderText("请输入密码"), { target: { value: "secret" } });
    fireEvent.click(screen.getByRole("button", { name: "同意并登录" }));

    await vi.waitFor(() => {
      expect(controller.login).toHaveBeenCalledWith({
        accountType: "enterprise",
        password: "secret",
        username: "owner@example.com",
      });
    });
  });

  it("renders no credential form when the server disables both login channels", () => {
    const controller = createFakeController();
    const { container } = renderLogin(controller, {
      accountScopePolicy: {
        personalLoginEnabled: false,
        enterpriseLoginEnabled: false,
      },
    });

    expect(container.querySelector("[data-sdkwork-h5-auth-policy-unavailable]")).not.toBeNull();
    expect(screen.queryByPlaceholderText("手机号或邮箱")).toBeNull();
  });

  it("lets the server-resolved policy override a static both-channel declaration", async () => {
    const controller = createFakeController({
      getAccountScopePolicy: vi.fn().mockResolvedValue({
        personalLoginEnabled: true,
        enterpriseLoginEnabled: false,
        personalRegistrationEnabled: true,
        enterpriseRegistrationEnabled: false,
      }),
    });
    renderLogin(controller, {
      accountScopePolicy: {
        personalLoginEnabled: true,
        enterpriseLoginEnabled: true,
        personalRegistrationEnabled: true,
        enterpriseRegistrationEnabled: true,
      },
    });

    await vi.waitFor(() => {
      expect(screen.queryByRole("radio", { name: "企业" })).toBeNull();
    });
    expect(screen.getByPlaceholderText("手机号或邮箱")).toBeTruthy();
  });

  it("renders unavailable when a fixed personal channel is disabled by the server policy", () => {
    const controller = createFakeController();
    const { container } = render(
      <SdkworkI18nProvider catalogs={[SDKWORK_IAM_H5_AUTH_I18N_CATALOG]} locale="zh-CN">
        <SdkworkIamH5AuthPersonalLoginScreen
          controller={controller}
          runtimeConfig={{
            accountScopePolicy: {
              personalLoginEnabled: false,
              enterpriseLoginEnabled: true,
              personalRegistrationEnabled: false,
              enterpriseRegistrationEnabled: true,
            },
          }}
        />
      </SdkworkI18nProvider>,
    );

    expect(container.querySelector("[data-sdkwork-h5-auth-policy-unavailable]")).not.toBeNull();
    expect(screen.queryByPlaceholderText("手机号或邮箱")).toBeNull();
  });

  it("uses the enterprise channel wrapper to submit the enterprise account type", async () => {
    const controller = createFakeController();
    render(
      <SdkworkI18nProvider catalogs={[SDKWORK_IAM_H5_AUTH_I18N_CATALOG]} locale="zh-CN">
        <SdkworkIamH5AuthEnterpriseLoginScreen
          controller={controller}
          runtimeConfig={{
            accountScopePolicy: {
              personalLoginEnabled: true,
              enterpriseLoginEnabled: true,
              personalRegistrationEnabled: true,
              enterpriseRegistrationEnabled: true,
            },
          }}
        />
      </SdkworkI18nProvider>,
    );

    expect(screen.queryByRole("radio", { name: "个人" })).toBeNull();
    fireEvent.change(screen.getByPlaceholderText("手机号或邮箱"), {
      target: { value: "owner@example.com" },
    });
    fireEvent.change(screen.getByPlaceholderText("请输入密码"), { target: { value: "secret" } });
    fireEvent.click(screen.getByRole("button", { name: "同意并登录" }));

    await vi.waitFor(() => {
      expect(controller.login).toHaveBeenCalledWith({
        accountType: "enterprise",
        password: "secret",
        username: "owner@example.com",
      });
    });
  });
});
