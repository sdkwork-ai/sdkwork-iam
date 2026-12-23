import { describe, expect, it, vi } from "vitest";

import { createSdkworkIamService } from "../src/index.ts";

/**
 * The list-query hand-off between this facade and the generated SDK clients.
 *
 * Every generated `list` declares its page size as `pageSize` and emits the wire
 * query name `page_size` itself: `buildQueryString` only serialises the parameter
 * list spelled out inside the method, so a key the method does not read is never
 * sent. Handing the client the *wire* spelling therefore loses the page size
 * silently — the request still succeeds and the server falls back to its own
 * default page.
 *
 * `sdkwork-iam-runtime` pins that SDK behaviour against a stubbed fetch; this file
 * pins this facade's side of the bargain.
 */
describe("IAM service list query hand-off", () => {
  it("hands the generated SDK the page-size spelling it reads", async () => {
    const backendClient = {
      iam: {
        tenants: { list: vi.fn().mockResolvedValue({ items: [] }) },
      },
    };
    const service = createSdkworkIamService({
      appbaseAppClient: {},
      appbaseBackendClient: backendClient as never,
    });

    await service.iam.tenants.list({ page_size: 20, status: "active" });

    // `pageSize`, not `page_size`: the SDK maps it to the wire query name itself.
    expect(backendClient.iam.tenants.list).toHaveBeenCalledWith({
      pageSize: 20,
      status: "active",
    });
  });

  it("carries the page size through the cloud account facade as well", async () => {
    const providerAccounts = {
      credentials: { list: vi.fn().mockResolvedValue({ items: [] }) },
      list: vi.fn().mockResolvedValue({ items: [] }),
    };
    const service = createSdkworkIamService({
      appbaseAppClient: {},
      appbaseBackendClient: { iam: { providerAccounts } } as never,
    });

    await service.iam.providerAccounts.list({ mine: true, page_size: 40 });
    await service.iam.providerAccounts.credentials.list("acct-1", { page_size: 40 });

    expect(providerAccounts.list).toHaveBeenCalledWith({ mine: "true", pageSize: 40 });
    expect(providerAccounts.credentials.list).toHaveBeenCalledWith("acct-1", { pageSize: 40 });
  });

  /**
   * Organization administration reads belong to backend-api.
   *
   * app-api rejects a client-supplied current-organization selector with
   * `40001` before the handler runs (API_SPEC section 10), so routing the
   * directory reads through the app client made the personnel screen fail to
   * load entirely. backend-api treats the organization as a managed resource
   * and still enforces the caller's authorized scope server-side, so every
   * administration read must reach the backend client and never the app one.
   */
  it("routes organization administration reads to the backend client only", async () => {
    const appIam = {
      departments: { list: vi.fn().mockResolvedValue({ items: [] }) },
      organizationMemberships: { list: vi.fn().mockResolvedValue({ items: [] }) },
      positions: { list: vi.fn().mockResolvedValue({ items: [] }) },
      departmentAssignments: { list: vi.fn().mockResolvedValue({ items: [] }) },
      positionAssignments: { list: vi.fn().mockResolvedValue({ items: [] }) },
    };
    const backendIam = {
      departments: {
        list: vi.fn().mockResolvedValue({ items: [] }),
        tree: { retrieve: vi.fn().mockResolvedValue({ item: { nodes: [] } }) },
      },
      organizationMemberships: {
        list: vi.fn().mockResolvedValue({ items: [] }),
        roster: { list: vi.fn().mockResolvedValue({ items: [] }) },
      },
      positions: { list: vi.fn().mockResolvedValue({ items: [] }) },
      departmentAssignments: { list: vi.fn().mockResolvedValue({ items: [] }) },
      positionAssignments: { list: vi.fn().mockResolvedValue({ items: [] }) },
    };
    const service = createSdkworkIamService({
      appbaseAppClient: { iam: appIam } as never,
      appbaseBackendClient: { iam: backendIam } as never,
    });

    const organizationId = "200001";
    await service.iam.departments.list({ organizationId, pageSize: 200 });
    await service.iam.departments.tree.retrieve({ organizationId });
    await service.iam.organizationMemberships.list({ organizationId });
    await service.iam.organizationMemberships.roster.list({ organizationId });
    await service.iam.positions.list({ organizationId });
    await service.iam.departmentAssignments.list({ organizationId });
    await service.iam.positionAssignments.list({ organizationId });

    for (const resource of [
      appIam.departments,
      appIam.organizationMemberships,
      appIam.positions,
      appIam.departmentAssignments,
      appIam.positionAssignments,
    ]) {
      expect(resource.list).not.toHaveBeenCalled();
    }

    expect(backendIam.departments.list).toHaveBeenCalledWith({ organizationId, pageSize: 200 });
    expect(backendIam.departments.tree.retrieve).toHaveBeenCalledTimes(1);
    expect(backendIam.organizationMemberships.list).toHaveBeenCalledWith({ organizationId, pageSize: 20 });
    expect(backendIam.organizationMemberships.roster.list).toHaveBeenCalledWith({ organizationId, pageSize: 20 });
    expect(backendIam.positions.list).toHaveBeenCalledWith({ organizationId, pageSize: 20 });
    expect(backendIam.departmentAssignments.list).toHaveBeenCalledWith({ organizationId, pageSize: 20 });
    expect(backendIam.positionAssignments.list).toHaveBeenCalledWith({ organizationId, pageSize: 20 });
  });

  /**
   * A host that wires only the app client (the H5 and mini-program runtimes do)
   * must keep working. app-api rejects the current-organization selector with
   * `40001`, so the fallback drops it and lets the token define the scope — the
   * app handler binds that scope anyway, so no result changes.
   */
  it("falls back to app-api without the forbidden organization selector", async () => {
    const appIam = {
      departments: { list: vi.fn().mockResolvedValue({ items: [] }) },
      organizationMemberships: { list: vi.fn().mockResolvedValue({ items: [] }) },
      positions: { list: vi.fn().mockResolvedValue({ items: [] }) },
      departmentAssignments: { list: vi.fn().mockResolvedValue({ items: [] }) },
      positionAssignments: { list: vi.fn().mockResolvedValue({ items: [] }) },
    };
    const service = createSdkworkIamService({ appbaseAppClient: { iam: appIam } as never });

    await service.iam.departments.list({ organizationId: "200001", pageSize: 50 });
    await service.iam.organizationMemberships.list({ organization_id: "200001", page_size: 50 });
    await service.iam.positions.list({ organizationId: "200001" });
    await service.iam.departmentAssignments.list({ organizationId: "200001" });
    await service.iam.positionAssignments.list({ organizationId: "200001" });

    // Page size still travels; the selector does not.
    expect(appIam.departments.list).toHaveBeenCalledWith({ pageSize: 50 });
    expect(appIam.organizationMemberships.list).toHaveBeenCalledWith({ pageSize: 50 });
    for (const call of [
      ...appIam.departments.list.mock.calls,
      ...appIam.organizationMemberships.list.mock.calls,
      ...appIam.positions.list.mock.calls,
      ...appIam.departmentAssignments.list.mock.calls,
      ...appIam.positionAssignments.list.mock.calls,
    ]) {
      const params = call[0] as Record<string, unknown> | undefined;
      expect(Object.keys(params ?? {})).not.toContain("organizationId");
      expect(Object.keys(params ?? {})).not.toContain("organization_id");
    }
  });

  it("carries integration provider filters to the generated backend client", async () => {
    const list = vi.fn().mockResolvedValue({ items: [] });
    const service = createSdkworkIamService({
      appbaseAppClient: {},
      appbaseBackendClient: {
        iamOauth: { iam: { oauth: { integrations: { list } } } },
      } as never,
    });

    await service.iam.oauth.integrations.list({
      page: 1,
      page_size: 2,
      providerCode: "wechat",
      providerClientId: "wx-app-1",
    });

    expect(list).toHaveBeenCalledWith({
      page: 1,
      pageSize: 2,
      providerCode: "wechat",
      providerClientId: "wx-app-1",
    });
  });

  it("carries OAuth list page size and resource-account filters to the generated backend client", async () => {
    const list = vi.fn().mockResolvedValue({ items: [] });
    const service = createSdkworkIamService({
      appbaseAppClient: {},
      appbaseBackendClient: {
        iamOauth: { iam: { oauth: { resourceAccounts: { list } } } },
      } as never,
    });

    await service.iam.oauth.resourceAccounts.list({
      page: 1,
      page_size: 200,
      q: "wx",
      resourceAccountKind: "official_account",
      accountType: "service",
      authorizationStatus: "authorized",
      enabled: "1",
    });

    expect(list).toHaveBeenCalledWith({
      page: 1,
      pageSize: 200,
      q: "wx",
      resourceAccountKind: "official_account",
      accountType: "service",
      authorizationStatus: "authorized",
      enabled: "1",
    });
  });
});
