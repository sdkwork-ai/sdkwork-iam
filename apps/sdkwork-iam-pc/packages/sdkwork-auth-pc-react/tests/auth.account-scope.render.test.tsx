import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { createSdkworkAuthController } from "../src/auth-controller.ts";
import { SdkworkAuthPage } from "../src/pages/AuthPage.tsx";
import type { SdkworkAuthRuntimeConfig } from "../src/auth-runtime-config.ts";

afterEach(() => {
  cleanup();
});

function renderAuthPage(options: {
  readonly remotePolicy?: unknown;
  readonly remotePolicyError?: boolean;
  readonly runtimeConfig?: SdkworkAuthRuntimeConfig;
}) {
  const getAccountScopePolicy = options.remotePolicyError
    ? vi.fn().mockRejectedValue(new Error("runtime metadata unavailable"))
    : vi.fn().mockResolvedValue(options.remotePolicy);
  const signIn = vi.fn().mockResolvedValue({
    accessToken: "access",
    authToken: "auth",
  });
  const controller = createSdkworkAuthController({
    service: {
      confirmLoginQrCode: vi.fn(),
      selectLoginContext: vi.fn(),
      selectOrganization: vi.fn(),
      selectPersonalLogin: vi.fn(),
      signIn,
      signInWithPhoneCode: vi.fn(),
      signInWithEmailCode: vi.fn(),
      signInWithOAuth: vi.fn(),
      register: vi.fn(),
      requestPasswordReset: vi.fn(),
      resetPassword: vi.fn(),
      sendVerifyCode: vi.fn(),
      signOut: vi.fn(),
      getOAuthAuthorizationUrl: vi.fn(),
      generateLoginQrCode: vi.fn(),
      checkLoginQrCodeStatus: vi.fn(),
      listOAuthProviders: vi.fn().mockResolvedValue([]),
      listScanLoginModes: vi.fn().mockResolvedValue([]),
      getLoginFollowQr: vi.fn().mockResolvedValue(null),
      getCurrentSession: vi.fn().mockResolvedValue(null),
      getCurrentUser: vi.fn().mockResolvedValue(null),
      getAccountScopePolicy,
      getVerificationPolicy: vi.fn().mockResolvedValue({
        emailCodeLoginEnabled: false,
        emailRegistrationVerificationRequired: false,
        phoneCodeLoginEnabled: false,
        phoneRegistrationVerificationRequired: false,
      }),
    },
  });
  const result = render(
    <MemoryRouter initialEntries={["/auth/login"]}>
      <Routes>
        <Route
          path="/auth/login"
          element={(
            <SdkworkAuthPage
              controller={controller}
              runtimeConfig={{
                loginMethods: ["password"],
                oauthProviders: [],
                qrLoginEnabled: false,
                ...options.runtimeConfig,
              }}
            />
          )}
        />
      </Routes>
    </MemoryRouter>,
  );
  return { ...result, getAccountScopePolicy, signIn };
}

describe("IAM PC auth page account-scope policy", () => {
  it("renders no credential form and no self-heal when the server disables both channels", async () => {
    const { container } = renderAuthPage({
      remotePolicy: {
        personalLoginEnabled: false,
        enterpriseLoginEnabled: false,
        personalRegistrationEnabled: false,
        enterpriseRegistrationEnabled: false,
      },
    });

    await waitFor(() => {
      expect(container.querySelector("[data-sdkwork-auth-policy-unavailable]")).not.toBeNull();
    });
    expect(screen.queryByLabelText(/^account$/i)).toBeNull();
    expect(screen.queryByRole("button", { name: /^sign in$/i })).toBeNull();
  });

  it("lets the server-resolved policy override a static both-channel declaration", async () => {
    renderAuthPage({
      remotePolicy: {
        personalLoginEnabled: true,
        enterpriseLoginEnabled: false,
        personalRegistrationEnabled: true,
        enterpriseRegistrationEnabled: false,
      },
      runtimeConfig: {
        accountScopePolicy: {
          personalLoginEnabled: true,
          enterpriseLoginEnabled: true,
          personalRegistrationEnabled: true,
          enterpriseRegistrationEnabled: true,
        },
      },
    });

    await screen.findByRole("heading", { level: 1, name: /welcome back/i });
    await waitFor(() => {
      expect(screen.queryByRole("radio", { name: /enterprise/i })).toBeNull();
    });
    expect(screen.getByLabelText(/^account$/i)).not.toBeNull();
  });

  it("offers only the enterprise channel for an enterprise-only server policy", async () => {
    renderAuthPage({
      remotePolicy: {
        personalLoginEnabled: false,
        enterpriseLoginEnabled: true,
        personalRegistrationEnabled: false,
        enterpriseRegistrationEnabled: true,
      },
    });

    await screen.findByRole("heading", { level: 1, name: /welcome back/i });
    await waitFor(() => {
      expect(screen.queryByRole("radio", { name: /personal/i })).toBeNull();
    });
    expect(screen.getByLabelText(/^account$/i)).not.toBeNull();
  });

  it("uses the host's enterprise default when the server allows both channels", async () => {
    renderAuthPage({
      remotePolicy: {
        personalLoginEnabled: true,
        enterpriseLoginEnabled: true,
        personalRegistrationEnabled: true,
        enterpriseRegistrationEnabled: true,
      },
      runtimeConfig: { defaultAccountType: "enterprise" },
    });

    const enterpriseChoice = await screen.findByRole("radio", { name: /enterprise/i });
    await waitFor(() => {
      expect(enterpriseChoice.getAttribute("aria-checked")).toBe("true");
    });
  });

  it("keeps an enterprise-required host on enterprise when the runtime policy read fails", async () => {
    const { signIn } = renderAuthPage({
      remotePolicyError: true,
      runtimeConfig: {
        defaultAccountType: "enterprise",
        loginMethods: ["password"],
        oauthProviders: [],
        qrLoginEnabled: false,
        requiredLoginScope: "ORGANIZATION",
      },
    });

    await screen.findByRole("heading", { level: 1, name: /welcome back/i });
    expect(screen.queryByRole("radio", { name: /personal/i })).toBeNull();
    fireEvent.change(screen.getByLabelText(/^account$/i), {
      target: { value: "owner@example.com" },
    });
    fireEvent.change(screen.getByLabelText(/^password$/i), {
      target: { value: "secret" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^sign in$/i }));

    await waitFor(() => {
      expect(signIn).toHaveBeenCalledWith(expect.objectContaining({
        accountType: "enterprise",
        username: "owner@example.com",
      }));
    });
  });
});
