import { describe, expect, it, vi } from "vitest";

import { createSdkworkIamOauthAdminController } from "../src/services/oauth-admin-controller";
import { createIamOauthOfficialAccountController } from "../src/services/official-account-operator-operations";
import { createOauthServiceMock } from "./fixtures/oauth-service-mock";

const STORED_CONFIG = {
  businessDomains: ["h5.example.com"],
  customMenu: { buttons: [] },
  jsSecureDomains: ["api.example.com"],
  logoUrl: "drive://spaces/space-1/nodes/node-1",
  messageAutomation: {
    enabled: true,
    agent: {
      agentId: "agent-1",
      enabled: true,
      replyViaCustomerService: true,
      responseTimeoutSeconds: 30,
      fallbackText: "later",
    },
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

function officialAccountRow(overrides: Record<string, unknown> = {}): Record<string, unknown> {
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
    ...overrides,
  };
}

/** The complete drawer-shaped patch the official-account panel submits on save. */
function panelPatch(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    accountType: "service",
    appId: "wx-test-oa-001",
    appSecret: "",
    businessDomains: ["h5.example.com"],
    customMenu: { buttons: [] },
    displayName: "My official account",
    enabled: true,
    jsSecureDomains: ["api.example.com"],
    logoUrl: "drive://spaces/space-1/nodes/node-1",
    notifyEncodingAesKey: "",
    notifyEncryptMode: "safe",
    notifyToken: "",
    notifyUrl: "https://app.example.com/wechat/notify",
    originalId: "gh_oa001",
    qrDefaultEnabled: false,
    redirectUri: "https://app.example.com/oauth/callback",
    webAuthDomains: ["app.example.com"],
    ...overrides,
  };
}

function setup() {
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
  (service.iam.oauth.webhookConfigs.list as ReturnType<typeof vi.fn>).mockResolvedValue({
    items: [{ id: "iamowh-1", resourceAccountId: "iamora-1" }],
  });
  const admin = createSdkworkIamOauthAdminController({ service: service as never });
  const official = createIamOauthOfficialAccountController(admin);
  return { admin, official, service };
}

function clearWriteMocks(service: ReturnType<typeof createOauthServiceMock>) {
  vi.mocked(service.iam.oauth.resourceAccounts.list).mockClear();
  vi.mocked(service.iam.oauth.resourceAccounts.update).mockClear();
  vi.mocked(service.iam.oauth.integrations.list).mockClear();
  vi.mocked(service.iam.oauth.integrations.update).mockClear();
  vi.mocked(service.iam.oauth.webhookConfigs.list).mockClear();
  vi.mocked(service.iam.oauth.webhookConfigs.update).mockClear();
  vi.mocked(service.iam.oauth.webhookConfigs.create).mockClear();
}

describe("official-account save request fan-out regression", () => {
  it("seeds the admin snapshot from the page list without an extra list call", async () => {
    const { admin, official, service } = setup();
    await official.load();

    expect(service.iam.oauth.resourceAccounts.list).toHaveBeenCalledTimes(1);
    expect(admin.getState().resourceAccounts).toHaveLength(1);
    expect(admin.getState().resourceAccounts[0]).toMatchObject({
      id: "iamora-1",
      integrationId: "iamoi-1",
    });
    // The page only needs the visible resource-account page, not the 19-list
    // admin snapshot.
    expect(service.iam.oauth.integrations.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.clients.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.flowConfigs.list).not.toHaveBeenCalled();
  });

  it("saves a display-name edit with one account PATCH and one list refresh", async () => {
    const { admin, official, service } = setup();
    await official.load();
    clearWriteMocks(service);

    await official.update("iamora-1", panelPatch({ displayName: "Renamed" }));

    expect(service.iam.oauth.resourceAccounts.update).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.resourceAccounts.update).toHaveBeenCalledWith("iamora-1", {
      displayName: "Renamed",
    });
    // The backend PATCH cascades the profile fields to the linked integration,
    // so the client sends only the account write.
    expect(service.iam.oauth.integrations.update).not.toHaveBeenCalled();
    // The post-save visible list refresh is the only list call.
    expect(service.iam.oauth.resourceAccounts.list).toHaveBeenCalledTimes(1);
    expect(admin.getState().resourceAccounts).toHaveLength(1);
    expect(service.iam.oauth.integrations.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.webhookConfigs.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.clients.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.flowConfigs.list).not.toHaveBeenCalled();
  });

  it("does not rewrite an unchanged drawer save", async () => {
    const { official, service } = setup();
    await official.load();
    clearWriteMocks(service);

    await official.update("iamora-1", panelPatch());

    expect(service.iam.oauth.resourceAccounts.update).not.toHaveBeenCalled();
    expect(service.iam.oauth.integrations.update).not.toHaveBeenCalled();
    expect(service.iam.oauth.webhookConfigs.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.resourceAccounts.list).toHaveBeenCalledTimes(1);
  });

  it("keeps stored push secrets and message automation on a config edit", async () => {
    const { official, service } = setup();
    await official.load();
    clearWriteMocks(service);

    await official.update("iamora-1", panelPatch({
      notifyUrl: "https://app.example.com/wechat/notify-v2",
    }));

    expect(service.iam.oauth.resourceAccounts.update).toHaveBeenCalledTimes(1);
    const patch = vi.mocked(service.iam.oauth.resourceAccounts.update).mock.calls[0]?.[1] as {
      config?: Record<string, unknown>;
    };
    expect(patch.config).toMatchObject({
      businessDomains: ["h5.example.com"],
      jsSecureDomains: ["api.example.com"],
      logoUrl: "drive://spaces/space-1/nodes/node-1",
      messageAutomation: STORED_CONFIG.messageAutomation,
      notify: {
        encodingAesKey: "stored-aes-key",
        encryptMode: "safe",
        token: "stored-token",
        url: "https://app.example.com/wechat/notify-v2",
      },
      webAuthDomains: ["app.example.com"],
    });
    expect(service.iam.oauth.webhookConfigs.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.webhookConfigs.update).not.toHaveBeenCalled();
    expect(service.iam.oauth.webhookConfigs.create).not.toHaveBeenCalled();
    expect(service.iam.oauth.clients.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.flowConfigs.list).not.toHaveBeenCalled();
  });

  it("persists a QR-login switch through the batch write without the 19-resource reload", async () => {
    const { admin, official, service } = setup();
    await official.load();
    clearWriteMocks(service);

    await official.update("iamora-1", panelPatch({ qrDefaultEnabled: true }));

    expect(service.iam.oauth.resourceAccounts.update).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.resourceAccounts.update).toHaveBeenCalledWith("iamora-1", {
      enabled: true,
      qrDefaultEnabled: true,
    });
    expect(service.iam.oauth.integrations.update).not.toHaveBeenCalled();
    expect(service.iam.oauth.resourceAccounts.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.clients.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.flowConfigs.list).not.toHaveBeenCalled();
    expect(admin.getState().resourceAccounts).toHaveLength(1);
  });
});

describe("scan-login toggle targeted reload regression", () => {
  it("does not reload admin snapshots after the toggle; callers refresh visible settings", async () => {
    const service = createOauthServiceMock();
    (service.iam.oauth.providerCatalog.list as ReturnType<typeof vi.fn>).mockResolvedValue({
      items: [{ id: "iamopc-1", providerCode: "sdkwork", providerName: "SDKWork" }],
    });
    const admin = createSdkworkIamOauthAdminController({ service: service as never });
    await admin.load(["providerCatalog"]);
    expect(admin.getState().providerCatalog).toHaveLength(1);
    vi.mocked(service.iam.oauth.providerCatalog.list).mockClear();
    vi.mocked(service.iam.oauth.resourceAccounts.list).mockClear();
    vi.mocked(service.iam.oauth.integrations.list).mockClear();
    vi.mocked(service.iam.oauth.resourceAccounts.update).mockClear();

    await admin.setResourceAccountQrLogin("iamora-1", true);

    expect(service.iam.oauth.resourceAccounts.update).toHaveBeenCalledWith("iamora-1", {
      enabled: true,
      qrDefaultEnabled: true,
    });
    // The scan-login page and shared official-account controller each refresh
    // their own visible settings/page after this call; the admin controller
    // does not add another 19-snapshot reload on top.
    expect(service.iam.oauth.resourceAccounts.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.integrations.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.providerCatalog.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.clients.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.flowConfigs.list).not.toHaveBeenCalled();
    expect(admin.getState().providerCatalog).toHaveLength(1);
  });
});

describe("mutation targeted reload regression", () => {
  it("refreshes only the resource family affected by each save", async () => {
    const service = createOauthServiceMock();
    const controller = createSdkworkIamOauthAdminController({ service: service as never });

    await controller.createFlowConfig({
      flowKind: "authorization_code",
      flowPurpose: "login",
      integrationId: "iamoi-1",
      oauthClientId: "iamoc-1",
    });
    expect(service.iam.oauth.flowConfigs.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.integrations.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.resourceAccounts.list).not.toHaveBeenCalled();

    vi.mocked(service.iam.oauth.flowConfigs.list).mockClear();
    await controller.updatePolicyStatus("iamoop-1", true);
    expect(service.iam.oauth.policies.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.flowConfigs.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.integrations.list).not.toHaveBeenCalled();

    vi.mocked(service.iam.oauth.policies.list).mockClear();
    await controller.createClient({
      clientCode: "client-1",
      displayName: "Client",
      integrationId: "iamoi-1",
      providerClientId: "wx-1",
      providerCode: "wechat",
      providerTenantId: "",
    });
    expect(service.iam.oauth.clients.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.policies.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.flowConfigs.list).not.toHaveBeenCalled();
  });

  it("lets a focused provider page refresh only the integration list after connection saves", async () => {
    const service = createOauthServiceMock();
    const controller = createSdkworkIamOauthAdminController({ service: service as never });

    await controller.createIntegration({
      appId: "wx-1",
      displayName: "WeChat login",
      enabled: true,
      integrationCode: "wechat-login",
      providerCatalogId: "",
      providerClientId: "wx-1",
      providerClientSecret: "secret",
      providerCode: "wechat",
      providerTenantId: "",
      redirectUri: "https://app.example.com/oauth/callback",
      surfaceKind: "web",
    }, ["integrations"]);
    expect(service.iam.oauth.integrations.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.clients.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.secrets.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.surfaces.list).not.toHaveBeenCalled();

    await controller.updateIntegration("iamoi-1", false, ["integrations"]);
    expect(service.iam.oauth.integrations.list).toHaveBeenCalledTimes(2);
    expect(service.iam.oauth.clients.list).not.toHaveBeenCalled();
  });

  it("refreshes the cascaded slice when an integration save changes credentials or surfaces", async () => {
    const service = createOauthServiceMock();
    const controller = createSdkworkIamOauthAdminController({ service: service as never });

    await controller.updateIntegrationSetup("iamoi-1", {
      displayName: "WeChat login",
      enabled: true,
      integrationCode: "wechat-login",
      providerCode: "wechat",
      providerClientId: "wx-1",
      providerClientSecret: "secret",
      redirectUri: "https://app.example.com/oauth/callback",
    });

    expect(service.iam.oauth.integrations.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.clients.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.secrets.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.surfaces.list).toHaveBeenCalledTimes(1);
    expect(service.iam.oauth.flowConfigs.list).not.toHaveBeenCalled();
    expect(service.iam.oauth.resourceAccounts.list).not.toHaveBeenCalled();
  });
});
