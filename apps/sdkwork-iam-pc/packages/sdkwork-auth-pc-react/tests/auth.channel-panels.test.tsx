import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";
import { SdkworkThemeProvider } from "@sdkwork/ui-pc-react/theme";
import { describe, expect, it, vi } from "vitest";

import {
  SdkworkAuthEnterpriseLoginPanel,
  SdkworkAuthPersonalLoginPanel,
} from "../src/channels/AuthChannelPanels.tsx";
import { SDKWORK_AUTH_I18N_CATALOG } from "../src/auth-copy.ts";
import type { SdkworkAuthController } from "../src/auth-controller.ts";

function renderPanel(panel: ReactNode) {
  return render(
    <SdkworkThemeProvider defaultTheme="light">
      <SdkworkI18nProvider
        catalogs={[SDKWORK_AUTH_I18N_CATALOG]}
        locale="en-US"
      >
        {panel}
      </SdkworkI18nProvider>
    </SdkworkThemeProvider>,
  );
}

function createController() {
  const session = { accessToken: "access", authToken: "auth" };
  return {
    signIn: vi.fn().mockResolvedValue(session),
    signInWithEmailCode: vi.fn().mockResolvedValue(session),
    signInWithPhoneCode: vi.fn().mockResolvedValue(session),
    signInWithSessionBridge: vi.fn().mockResolvedValue(session),
    sendVerifyCode: vi.fn().mockResolvedValue(undefined),
  };
}

describe("IAM PC account-channel panels", () => {
  it("submits the personal channel explicitly from the personal login panel", async () => {
    const controller = createController();
    renderPanel(
      <SdkworkAuthPersonalLoginPanel
        controller={controller as unknown as SdkworkAuthController}
        loginMethods={["password"]}
      />,
    );

    fireEvent.change(screen.getByLabelText(/^account$/i), {
      target: { value: "ada@example.com" },
    });
    fireEvent.change(screen.getByLabelText(/^password$/i), {
      target: { value: "secret" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^sign in$/i }));

    await waitFor(() => {
      expect(controller.signIn).toHaveBeenCalledWith({
        accountType: "personal",
        password: "secret",
        username: "ada@example.com",
      });
    });
  });

  it("submits the enterprise channel explicitly from the enterprise login panel", async () => {
    const controller = createController();
    renderPanel(
      <SdkworkAuthEnterpriseLoginPanel
        controller={controller as unknown as SdkworkAuthController}
        loginMethods={["password"]}
      />,
    );

    fireEvent.change(screen.getByLabelText(/^account$/i), {
      target: { value: "owner@example.com" },
    });
    fireEvent.change(screen.getByLabelText(/^password$/i), {
      target: { value: "secret" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^sign in$/i }));

    await waitFor(() => {
      expect(controller.signIn).toHaveBeenCalledWith({
        accountType: "enterprise",
        password: "secret",
        username: "owner@example.com",
      });
    });
  });
});
