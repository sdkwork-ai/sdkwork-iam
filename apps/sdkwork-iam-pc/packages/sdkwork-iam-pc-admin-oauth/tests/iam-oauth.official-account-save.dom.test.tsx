import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";

import { SdkworkIamOauthOfficialAccountsPage } from "../src";
import { createSdkworkIamOauthAdminController } from "../src/services/oauth-admin-controller";
import { createOauthServiceMock } from "./fixtures/oauth-service-mock";

const STORED_CONFIG = {
  businessDomains: ["h5.example.com"],
  customMenu: { buttons: [] },
  jsSecureDomains: ["api.example.com"],
  logoUrl: "drive://spaces/space-1/nodes/node-1",
  messageAutomation: {
    enabled: true,
    agent: { agentId: "agent-1", enabled: true, replyViaCustomerService: true, responseTimeoutSeconds: 30, fallbackText: "later" },
  },
  notify: {
    encodingAesKey: "stored-aes-key",
    encryptMode: "safe",
    token: "stored-token",
    url: "https://app.example.com/wechat/notify",
  },
  redirectUri: "https://app.example.com/oauth/callback",
  webAuthDomains: ["app.example.com"],
};

function officialAccountRow(): Record<string, unknown> {
  return {
    id: "iamora-1",
    integrationId: "iamoi-1",
    providerCode: "wechat",
    resourceAccountCode: "oa-wx-test",
    resourceAccountKind: "official_account",
    displayName: "My official account",
    providerAccountId: "wx-test-oa-001",
    providerAccountType: "service",
    providerAccountOriginalId: "gh_oa001",
    providerConfigJson: JSON.stringify(STORED_CONFIG),
    enabled: true,
    qrDefaultEnabled: false,
  };
}

describe("official-account page save fan-out regression", () => {
  it("clicks Save in the real page and sends only the changed write plus page refresh", async () => {
    const service = createOauthServiceMock();
    const row = officialAccountRow();
    (service.iam.oauth.resourceAccounts.list as ReturnType<typeof vi.fn>).mockResolvedValue({
      items: [row],
      pageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: "1" },
    });
    (service.iam.oauth.resourceAccounts.update as ReturnType<typeof vi.fn>).mockImplementation(
      async (_id: string, patch: Record<string, unknown>) => ({ ...row, ...patch }),
    );
    (service.iam.oauth.integrations.update as ReturnType<typeof vi.fn>).mockResolvedValue({
      id: "iamoi-1",
    });
    const admin = createSdkworkIamOauthAdminController({ service: service as never });
    const { unmount } = render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOauthOfficialAccountsPage controller={admin} />
      </SdkworkI18nProvider>,
    );

    fireEvent.click(await screen.findByText("My official account"));
    const displayName = await screen.findByDisplayValue("My official account");
    const footer = document.querySelector('[data-sdk-ui="drawer-footer"]');
    const buttons = footer?.querySelectorAll("button") ?? [];
    expect(buttons.length).toBeGreaterThanOrEqual(2);

    vi.mocked(service.iam.oauth.resourceAccounts.update).mockClear();
    vi.mocked(service.iam.oauth.resourceAccounts.list).mockClear();
    vi.mocked(service.iam.oauth.integrations.update).mockClear();
    vi.mocked(service.iam.oauth.integrations.list).mockClear();
    vi.mocked(service.iam.oauth.webhookConfigs.list).mockClear();
    vi.mocked(service.iam.oauth.clients.list).mockClear();
    vi.mocked(service.iam.oauth.flowConfigs.list).mockClear();

    fireEvent.change(displayName, { target: { value: "Renamed official account" } });
    fireEvent.click(buttons[buttons.length - 1]!);

    await waitFor(() => {
      expect(service.iam.oauth.resourceAccounts.update).toHaveBeenCalledWith("iamora-1", {
        displayName: "Renamed official account",
      });
    });
    expect(service.iam.oauth.resourceAccounts.update).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.integrations.update).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.integrations.update).toHaveBeenCalledWith("iamoi-1", {
      displayName: "Renamed official account",
    });
    expect(service.iam.oauth.resourceAccounts.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.integrations.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.webhookConfigs.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.clients.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.flowConfigs.list).not.toHaveBeenCalled();
    unmount();
  });
});
