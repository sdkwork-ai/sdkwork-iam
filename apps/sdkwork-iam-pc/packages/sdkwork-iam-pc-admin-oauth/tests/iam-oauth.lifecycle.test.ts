import { describe, expect, it } from "vitest";

import { createSdkworkIamOauthAdminController } from "../src/services/oauth-admin-controller";

/**
 * One `resourceAccounts` row, narrowed for assertion.
 *
 * The admin snapshot is resource-generic, so every list is typed `unknown[]` and
 * a column assertion is a type error rather than a runtime surprise. Narrowing
 * once here keeps each test reading like the operator's view instead of a wall
 * of casts, and a row that is not an object fails with the index that broke.
 */
function resourceAccountRow(
  controller: ReturnType<typeof createSdkworkIamOauthAdminController>,
  index = 0,
): Record<string, unknown> {
  const row: unknown = controller.getState().resourceAccounts[index];
  if (typeof row !== "object" || row === null) {
    throw new Error(`resourceAccounts[${index}] is not an object`);
  }
  return row as Record<string, unknown>;
}

/**
 * Stateful in-memory IAM OAuth backend that mirrors the real backend's
 * observable behaviour for the quick-setup surface:
 * - `integrations.create` provisions a client + secret (echoed back as
 *   `providerClientSecret` on account rows, like the read enrichment);
 * - `resourceAccounts.create/list/update` round-trip every profile column
 *   (AppID, type, original id, config JSON, enabled);
 * - `webhookConfigs` rows bind to a `resourceAccountId`.
 *
 * Used to prove the full create -> list -> edit -> save -> re-edit lifecycle
 * keeps the complete account record visible to the operator.
 */
function createStatefulOauthBackend() {
  const integrations = new Map<string, Record<string, unknown>>();
  const accounts = new Map<string, Record<string, unknown>>();
  const webhooks: Array<Record<string, unknown>> = [];
  const secretsByIntegration = new Map<string, string>();
  const clientIdByIntegration = new Map<string, string>();
  const redirectByIntegration = new Map<string, string>();
  let integrationSeq = 1;
  let accountSeq = 1;
  let webhookSeq = 1;

  const listAccounts = async (query?: Record<string, unknown>) => {
    let rows = [...accounts.values()];
    const q = typeof query?.q === "string" ? query.q.trim().toLowerCase() : "";
    if (q) {
      rows = rows.filter((row) =>
        String(row.providerAccountId ?? "").toLowerCase().includes(q)
        || String(row.providerAccountOriginalId ?? "").toLowerCase().includes(q)
        || String(row.displayName ?? "").toLowerCase().includes(q));
    }
    return { items: rows.map((row) => ({ ...row })) };
  };

  const accountRow = (body: Record<string, unknown>): Record<string, unknown> => {
    const config = body.config && typeof body.config === "object"
      ? { ...(body.config as Record<string, unknown>) }
      : {};
    return {
      id: `iamora-${accountSeq++}`,
      integrationId: body.integrationId,
      providerCode: body.providerCode,
      resourceAccountCode: body.resourceAccountCode,
      resourceAccountKind: body.resourceAccountKind,
      displayName: body.displayName,
      providerAccountId: body.providerAccountId,
      ...(body.providerAccountType ? { providerAccountType: body.providerAccountType } : {}),
      ...(body.providerAccountOriginalId ? { providerAccountOriginalId: body.providerAccountOriginalId } : {}),
      providerConfigJson: JSON.stringify(config),
      enabled: body.enabled ?? true,
      authorizationStatus: "pending",
      // The read enrichment echoes the linked client secret back on rows.
      providerClientSecret: secretsByIntegration.get(String(body.integrationId)),
    };
  };

  const syncNotifyWebhook = (row: Record<string, unknown>): void => {
    let config: Record<string, unknown> = {};
    try {
      const parsed: unknown = JSON.parse(String(row.providerConfigJson ?? "{}"));
      if (typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)) {
        config = parsed as Record<string, unknown>;
      }
    } catch {
      return;
    }
    const notify = config.notify;
    if (typeof notify !== "object" || notify === null || Array.isArray(notify)) return;
    const notifyRecord = notify as Record<string, unknown>;
    const url = typeof notifyRecord.url === "string" ? notifyRecord.url.trim() : "";
    if (!url || typeof row.id !== "string") return;
    const verificationTokenStatus = typeof notifyRecord.token === "string" && notifyRecord.token.trim() !== ""
      ? "configured"
      : "missing";
    const encodingAesKeyStatus = typeof notifyRecord.encodingAesKey === "string" && notifyRecord.encodingAesKey.trim() !== ""
      ? "configured"
      : "missing";
    const existing = webhooks.find((webhook) =>
      webhook.resourceAccountId === row.id && webhook.webhookKind === "message_push");
    if (existing) {
      Object.assign(existing, {
        callbackUrl: url,
        verificationTokenStatus,
        encodingAesKeyStatus,
      });
      return;
    }
    webhooks.push({
      id: `iamowh-${webhookSeq++}`,
      integrationId: row.integrationId,
      providerCode: "wechat",
      resourceAccountId: row.id,
      webhookCode: `oa-notify-${String(row.id)}`,
      webhookKind: "message_push",
      displayName: row.displayName,
      callbackUrl: url,
      verificationTokenStatus,
      encodingAesKeyStatus,
    });
  };

  return {
    clientIdByIntegration,
    redirectByIntegration,
    secretsByIntegration,
    webhooks,
    service: {
      iam: {
        oauth: {
          integrations: {
            list: async () => ({
              items: [...integrations.values()].map((row) => {
                const integrationId = String(row.id);
                return {
                  ...row,
                  // The read enrichment echoes the linked client credentials
                  // and the web surface callback back on integration rows.
                  providerClientId: row.providerClientId ?? clientIdByIntegration.get(integrationId),
                  providerClientSecret: secretsByIntegration.get(integrationId),
                  redirectUri: redirectByIntegration.get(integrationId),
                };
              }),
            }),
            create: async (body: Record<string, unknown>) => {
              const row = {
                id: `iamoi-${integrationSeq++}`,
                integrationCode: body.integrationCode,
                providerCode: body.providerCode,
                providerClientId: body.providerClientId,
                displayName: body.displayName,
                enabled: body.enabled ?? true,
                ...(body.redirectUri ? { redirectUri: body.redirectUri } : {}),
              };
              integrations.set(String(row.id), row);
              if (typeof body.providerClientId === "string") {
                clientIdByIntegration.set(String(row.id), body.providerClientId);
              }
              if (typeof body.providerClientSecret === "string") {
                secretsByIntegration.set(String(row.id), body.providerClientSecret);
              }
              if (typeof body.redirectUri === "string") {
                redirectByIntegration.set(String(row.id), body.redirectUri);
              }
              return { ...row };
            },
            update: async (id: string, patch: Record<string, unknown>) => {
              const row = integrations.get(id);
              if (row) {
                Object.assign(row, patch);
              }
              // Credential cascades mirror the backend: the client id and the
              // encoded secret row rotate together with the integration.
              if (patch.providerClientId !== undefined) {
                clientIdByIntegration.set(id, String(patch.providerClientId));
                if (row) {
                  row.providerClientId = patch.providerClientId;
                }
              }
              if (patch.providerClientSecret !== undefined) {
                secretsByIntegration.set(id, String(patch.providerClientSecret));
              }
              if (patch.redirectUri !== undefined) {
                redirectByIntegration.set(id, String(patch.redirectUri));
              }
              return { ...(row ?? { id }) };
            },
            delete: async () => undefined,
            retrieve: async (id: string) => ({ ...(integrations.get(id) ?? { id }) }),
          },
          resourceAccounts: {
            list: listAccounts,
            create: async (body: Record<string, unknown>) => {
              const row = accountRow(body);
              accounts.set(String(row.id), row);
              syncNotifyWebhook(row);
              return { ...row };
            },
            update: async (id: string, patch: Record<string, unknown>) => {
              const row = accounts.get(id);
              if (!row) {
                return { id };
              }
              if (patch.config && typeof patch.config === "object") {
                row.providerConfigJson = JSON.stringify(patch.config);
              }
              if (patch.providerAccountId !== undefined) {
                row.providerAccountId = patch.providerAccountId;
              }
              if (patch.providerAccountType !== undefined) {
                if (patch.providerAccountType === "") {
                  delete row.providerAccountType;
                } else {
                  row.providerAccountType = patch.providerAccountType;
                }
              }
              if (patch.providerAccountOriginalId !== undefined) {
                if (patch.providerAccountOriginalId === "") {
                  delete row.providerAccountOriginalId;
                } else {
                  row.providerAccountOriginalId = patch.providerAccountOriginalId;
                }
              }
              if (patch.providerClientSecret !== undefined) {
                secretsByIntegration.set(String(row.integrationId), String(patch.providerClientSecret));
                row.providerClientSecret = patch.providerClientSecret;
              }
              if (patch.enabled !== undefined) {
                row.enabled = patch.enabled;
              }
              if (patch.qrDefaultEnabled !== undefined) {
                row.qrDefaultEnabled = patch.qrDefaultEnabled;
              }
              if (patch.displayName !== undefined) {
                row.displayName = patch.displayName;
              }
              syncNotifyWebhook(row);
              return { ...row };
            },
            delete: async (id: string) => {
              accounts.delete(id);
              return undefined;
            },
            verifications: { create: async () => ({}) },
            authorizationRefreshes: { create: async () => ({}) },
            miniProgramLoginChecks: { create: async () => ({}) },
            followQrCodes: {
              create: async () => ({
                expireSeconds: 0,
                permanent: true,
                qrCode: "https://mp.weixin.qq.com/cgi-bin/showqrcode?ticket=t",
                qrContent: "https://mp.weixin.qq.com/cgi-bin/showqrcode?ticket=t",
                qrMode: "official_account",
                scene: "follow:iamora-1",
                ticket: "t",
              }),
            },
          },
          webhookConfigs: {
            list: async () => ({ items: webhooks.map((row) => ({ ...row })) }),
            create: async (body: Record<string, unknown>) => {
              const row = {
                id: `iamowh-${webhookSeq++}`,
                ...body,
              };
              webhooks.push(row);
              return { ...row };
            },
            update: async (id: string, patch: Record<string, unknown>) => {
              const row = webhooks.find((item) => item.id === id);
              if (row) {
                Object.assign(row, patch);
              }
              return { ...(row ?? { id }) };
            },
          },
          // Unused by the quick-setup lifecycle but present so resource
          // sessions created by `controller.load` never hit a missing key.
          accountLinks: { list: async () => ({ items: [] }), update: async () => ({}) },
          callbackEvents: { list: async () => ({ items: [] }) },
          claimMappings: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}) },
          clients: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}), delete: async () => ({}), retrieve: async () => ({}) },
          diagnosticRuns: { list: async () => ({ items: [] }), create: async () => ({}), retrieve: async () => ({}) },
          flowConfigs: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}) },
          grants: { list: async () => ({ items: [] }), delete: async () => ({}) },
          operationalResources: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}), delete: async () => ({}), publishes: { create: async () => ({}) } },
          operatorPlatforms: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}), preAuthorizations: { create: async () => ({}) } },
          policies: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}) },
          providerCatalog: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}), retrieve: async () => ({}) },
          resourceAuthorizations: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}) },
          scopeProfiles: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}) },
          scanLoginPreviews: { create: async () => ({}) },
          scanLoginSettings: { retrieve: async () => ({}), update: async () => ({}) },
          secrets: { list: async () => ({ items: [] }), create: async () => ({}), delete: async () => ({}) },
          surfaces: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}), delete: async () => ({}) },
          tenantBindings: { list: async () => ({ items: [] }), create: async () => ({}), update: async () => ({}) },
        },
        installations: {
          list: async () => ({ items: [] }),
          management: {
            update: async () => ({}),
          },
        },
      },
    },
  };
}

describe("SDKWork IAM OAuth account lifecycle (create -> list -> edit -> save)", () => {
  it("round-trips the complete official account record and only rotates a changed secret", async () => {
    const backend = createStatefulOauthBackend();
    const controller = createSdkworkIamOauthAdminController(backend.service as never);

    // 1. Create an official account with every profile field filled.
    await controller.createAccountSetup("official_account", {
      accountType: "subscription",
      appId: "wx-oa-001",
      appSecret: "oa-secret-1",
      displayName: "My subscription account",
      enabled: true,
      originalId: "gh_abc123",
      redirectUri: "https://app.example.com/oauth/callback",
      config: {
        webDomain: "app.example.com",
        logoUrl: "data:image/png;base64,AAAA",
        notify: { url: "https://app.example.com/wechat/notify" },
      },
    });

    // 2. The list row echoes the complete record — the edit drawer reads
    //    exactly this row, so every field is visible when editing.
    await controller.load(["resourceAccounts"]);
    const row = resourceAccountRow(controller);
    expect(row).toMatchObject({
      displayName: "My subscription account",
      enabled: true,
      providerAccountId: "wx-oa-001",
      providerAccountOriginalId: "gh_abc123",
      providerAccountType: "subscription",
      providerClientSecret: "oa-secret-1",
      resourceAccountKind: "official_account",
    });
    expect(JSON.parse(String(row.providerConfigJson))).toMatchObject({
      logoUrl: "data:image/png;base64,AAAA",
      notify: { url: "https://app.example.com/wechat/notify" },
      redirectUri: "https://app.example.com/oauth/callback",
      webDomain: "app.example.com",
    });

    // 3. Saving the developer config without touching the secret never
    //    rotates it, and the webhook row binds to the account.
    await controller.updateAccountConfig("iamora-1", {
      webDomain: "app.example.com",
      redirectUri: "https://app.example.com/oauth/callback",
      logoUrl: "data:image/png;base64,AAAA",
      notify: { url: "https://app.example.com/wechat/notify" },
    });
    expect(backend.secretsByIntegration.get("iamoi-1")).toBe("oa-secret-1");
    expect(backend.webhooks).toHaveLength(1);
    expect(backend.webhooks[0]).toMatchObject({
      callbackUrl: "https://app.example.com/wechat/notify",
      resourceAccountId: "iamora-1",
    });

    // 4. Rotating the secret persists and the next read echoes the new value.
    await controller.updateAccountCredentials("iamora-1", { appSecret: "oa-secret-2" });
    expect(backend.secretsByIntegration.get("iamoi-1")).toBe("oa-secret-2");
    await controller.load(["resourceAccounts"]);
    expect(resourceAccountRow(controller).providerClientSecret).toBe("oa-secret-2");

    // 5. Clearing the original id persists (the explicit empty value wins).
    await controller.updateAccountProfile("iamora-1", "iamoi-1", {
      accountType: "subscription",
      displayName: "My subscription account",
      originalId: "",
    });
    await controller.load(["resourceAccounts"]);
    expect(resourceAccountRow(controller).providerAccountOriginalId).toBeUndefined();
  });

  it("round-trips the complete mini program record without a callback URL", async () => {
    const backend = createStatefulOauthBackend();
    const controller = createSdkworkIamOauthAdminController(backend.service as never);

    // 1. Create a mini program account — the callback URL stays optional.
    await controller.createAccountSetup("mini_program", {
      accountType: "enterprise",
      appId: "wx-mini-001",
      appSecret: "mini-secret-1",
      displayName: "My mini program",
      enabled: true,
      originalId: "gh_mini_001",
      redirectUri: "",
      config: {
        domains: {
          request: ["https://api.example.com"],
          downloadFile: ["https://dl.example.com"],
        },
      },
    });

    // 2. The complete record is visible on the list row (edit source).
    await controller.load(["resourceAccounts"]);
    const row = resourceAccountRow(controller);
    expect(row).toMatchObject({
      displayName: "My mini program",
      enabled: true,
      providerAccountId: "wx-mini-001",
      providerAccountOriginalId: "gh_mini_001",
      providerAccountType: "enterprise",
      providerClientSecret: "mini-secret-1",
      resourceAccountKind: "mini_program",
    });
    expect(JSON.parse(String(row.providerConfigJson))).toMatchObject({
      domains: {
        request: ["https://api.example.com"],
        downloadFile: ["https://dl.example.com"],
      },
    });

    // 3. Saving mini program developer config (no notify) touches no webhooks.
    await controller.updateAccountConfig("iamora-1", {
      domains: {
        request: ["https://api.example.com"],
        downloadFile: ["https://dl.example.com"],
        socket: ["https://socket.example.com"],
      },
    });
    expect(backend.webhooks).toHaveLength(0);
    expect(backend.secretsByIntegration.get("iamoi-1")).toBe("mini-secret-1");

    // 4. Rotating the mini program secret echoes back on the next read.
    await controller.updateAccountCredentials("iamora-1", { appSecret: "mini-secret-2" });
    await controller.load(["resourceAccounts"]);
    expect(resourceAccountRow(controller).providerClientSecret).toBe("mini-secret-2");
  });

  it("round-trips a provider connection record through create -> list -> edit", async () => {
    const backend = createStatefulOauthBackend();
    const controller = createSdkworkIamOauthAdminController(backend.service as never);

    // 1. Create a third-party provider connection with full credentials.
    await controller.createIntegration({
      appId: "",
      displayName: "GitHub login",
      enabled: true,
      integrationCode: "login-github",
      providerCatalogId: "catalog:0:github",
      providerClientId: "github-client-1",
      providerClientSecret: "github-secret-1",
      providerCode: "github",
      providerTenantId: "",
      redirectUri: "https://app.example.com/oauth/callback",
      surfaceKind: "web",
    });

    // 2. The integration list row echoes the complete record — the edit
    //    drawer prefills from exactly this row.
    await controller.load(["integrations"]);
    const row = controller.getState().integrations[0];
    expect(row).toMatchObject({
      displayName: "GitHub login",
      enabled: true,
      providerClientId: "github-client-1",
      providerClientSecret: "github-secret-1",
      redirectUri: "https://app.example.com/oauth/callback",
    });

    // 3. Saving the profile without touching the secret never re-rotates it.
    await controller.updateIntegrationSetup("iamoi-1", {
      displayName: "GitHub login (renamed)",
      enabled: true,
      integrationCode: "",
      providerClientId: "github-client-1",
      providerClientSecret: "",
      providerCode: "github",
      redirectUri: "https://app.example.com/oauth/callback",
    });
    expect(backend.secretsByIntegration.get("iamoi-1")).toBe("github-secret-1");

    // 4. Rotating the secret and the client id persists, and the next read
    //    echoes the new values.
    await controller.updateIntegrationSetup("iamoi-1", {
      displayName: "GitHub login (renamed)",
      enabled: true,
      integrationCode: "",
      providerClientId: "github-client-2",
      providerClientSecret: "github-secret-2",
      providerCode: "github",
      redirectUri: "https://app.example.com/oauth/callback",
    });
    expect(backend.clientIdByIntegration.get("iamoi-1")).toBe("github-client-2");
    expect(backend.secretsByIntegration.get("iamoi-1")).toBe("github-secret-2");
    await controller.load(["integrations"]);
    expect(controller.getState().integrations[0]).toMatchObject({
      providerClientId: "github-client-2",
      providerClientSecret: "github-secret-2",
    });
  });
});
