import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";
import { SdkworkThemeProvider } from "@sdkwork/ui-pc-react/theme";
import { describe, expect, it, vi } from "vitest";

import { SDKWORK_AUTH_I18N_CATALOG } from "../src/auth-copy.ts";
import { SdkworkAuthOAuthContactBindingPanel } from "../src/components/auth/OAuthContactBindingPanel.tsx";
import type { SdkworkAuthService } from "../src/auth-service.ts";

function renderPanel(panel: ReactNode) {
  return render(
    <SdkworkThemeProvider defaultTheme="light">
      <SdkworkI18nProvider catalogs={[SDKWORK_AUTH_I18N_CATALOG]} locale="en-US">
        {panel}
      </SdkworkI18nProvider>
    </SdkworkThemeProvider>,
  );
}

describe("SDKWork PC OAuth contact binding panel", () => {
  it("requests an email verification code and completes contact binding", async () => {
    const requestOAuthContactBindingCode = vi.fn().mockResolvedValue({ devCode: "123456" });
    const completeOAuthContactBinding = vi.fn().mockResolvedValue({
      accessToken: "access",
      authToken: "auth",
    });
    const onAuthenticated = vi.fn().mockResolvedValue(undefined);
    renderPanel(
      <SdkworkAuthOAuthContactBindingPanel
        challenge={{
          challengeType: "OAUTH_EMAIL_BINDING_REQUIRED",
          channel: "email",
          continuationToken: "contact-ticket",
          maskedEmail: "us***@example.com",
          reason: "existing_account",
          verificationCodeScene: "OAUTH_EMAIL_BINDING",
        }}
        onAuthenticated={onAuthenticated}
        service={{
          requestOAuthContactBindingCode,
          completeOAuthContactBinding,
        } as unknown as SdkworkAuthService}
      />,
    );

    expect(screen.getByText("Verify your account")).toBeTruthy();
    expect(screen.getByText("us***@example.com")).toBeTruthy();
    fireEvent.change(screen.getByLabelText(/email address/i), {
      target: { value: "user@example.com" },
    });
    fireEvent.click(screen.getByRole("button", { name: /send code/i }));
    await waitFor(() => {
      expect(requestOAuthContactBindingCode).toHaveBeenCalledWith({
        channel: "email",
        continuationToken: "contact-ticket",
        target: "user@example.com",
      });
    });
    await waitFor(() => {
      expect(
        (screen.getByLabelText(/verification code/i) as HTMLInputElement).value,
      ).toBe("123456");
    });
    fireEvent.click(screen.getByRole("button", { name: /verify and continue/i }));
    await waitFor(() => {
      expect(completeOAuthContactBinding).toHaveBeenCalledWith({
        channel: "email",
        continuationToken: "contact-ticket",
        target: "user@example.com",
        verificationCode: "123456",
      });
    });
    await waitFor(() => {
      expect(onAuthenticated).toHaveBeenCalledWith({
        accessToken: "access",
        authToken: "auth",
      });
    });
  });

  it("supports phone contact binding", async () => {
    const requestOAuthContactBindingCode = vi.fn().mockResolvedValue({});
    renderPanel(
      <SdkworkAuthOAuthContactBindingPanel
        challenge={{
          challengeType: "OAUTH_PHONE_BINDING_REQUIRED",
          channel: "phone",
          continuationToken: "contact-ticket-phone",
          reason: "missing_phone",
          verificationCodeScene: "OAUTH_PHONE_BINDING",
        }}
        onAuthenticated={vi.fn()}
        service={{
          requestOAuthContactBindingCode,
          completeOAuthContactBinding: vi.fn(),
        } as unknown as SdkworkAuthService}
      />,
    );

    fireEvent.change(screen.getByLabelText(/phone number/i), {
      target: { value: "13800138000" },
    });
    fireEvent.click(screen.getByRole("button", { name: /send code/i }));
    await waitFor(() => {
      expect(requestOAuthContactBindingCode).toHaveBeenCalledWith({
        channel: "phone",
        continuationToken: "contact-ticket-phone",
        target: "13800138000",
      });
    });
  });
});
