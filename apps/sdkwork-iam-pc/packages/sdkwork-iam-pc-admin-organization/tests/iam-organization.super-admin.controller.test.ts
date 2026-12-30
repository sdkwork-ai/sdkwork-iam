import { describe, expect, it, vi } from "vitest";

import { createSdkworkIamOrganizationController } from "../src/index";

/**
 * The organization super administrator is the account an enterprise signs in
 * with, so the controller has to expose it as a first-class organization fact
 * rather than as a raw membership list the console filters itself.
 */
function createService() {
  return {
    iam: {
      organizations: {
        superAdmin: {
          retrieve: vi.fn(),
          update: vi.fn(),
        },
      },
      users: {
        create: vi.fn(),
        list: vi.fn(),
      },
    },
  };
}

describe("organization super administrator controller", () => {
  it("reads the assigned super administrator and keeps the wire shape out of the console", async () => {
    const service = createService();
    service.iam.organizations.superAdmin.retrieve.mockResolvedValue({
      assigned: true,
      displayName: "Alice Chen",
      email: "alice@example.com",
      membershipId: "iamom-1",
      membershipKind: "owner",
      organizationId: "org-1",
      userId: "1001",
      username: "alice",
    });
    const controller = createSdkworkIamOrganizationController(service as never);

    await expect(controller.retrieveSuperAdmin("org-1")).resolves.toEqual({
      assigned: true,
      displayName: "Alice Chen",
      email: "alice@example.com",
      membershipId: "iamom-1",
      membershipKind: "owner",
      organizationId: "org-1",
      phone: undefined,
      userId: "1001",
      username: "alice",
    });
    expect(service.iam.organizations.superAdmin.retrieve).toHaveBeenCalledWith("org-1");
  });

  it("reports an unassigned organization instead of failing the dialog", async () => {
    const service = createService();
    service.iam.organizations.superAdmin.retrieve.mockResolvedValue({
      assigned: false,
      organizationId: "org-1",
      userId: null,
    });
    const controller = createSdkworkIamOrganizationController(service as never);

    await expect(controller.retrieveSuperAdmin("org-1")).resolves.toMatchObject({
      assigned: false,
      organizationId: "org-1",
      userId: undefined,
    });
  });

  it("appoints the chosen user through the dedicated handover operation", async () => {
    const service = createService();
    service.iam.organizations.superAdmin.update.mockResolvedValue({
      assigned: true,
      displayName: "Bob Li",
      membershipId: "iamom-2",
      membershipKind: "owner",
      organizationId: "org-1",
      userId: "1002",
      username: "bob",
    });
    const controller = createSdkworkIamOrganizationController(service as never);

    const assigned = await controller.updateSuperAdmin("org-1", "1002");

    expect(service.iam.organizations.superAdmin.update).toHaveBeenCalledWith("org-1", { userId: "1002" });
    expect(assigned).toMatchObject({ assigned: true, membershipKind: "owner", userId: "1002" });
  });

  it("passes an explicit certification boolean and returns the server snapshot", async () => {
    const service = createService();
    service.iam.organizations.superAdmin.update.mockResolvedValue({
      assigned: true, certified: true, membershipId: "iamom-2", organizationId: "org-1", userId: "1002",
    });
    const controller = createSdkworkIamOrganizationController(service as never);
    const certified = await controller.setOrganizationCertified("org-1", true);
    expect(service.iam.organizations.superAdmin.update).toHaveBeenCalledWith("org-1", { certified: true });
    expect(certified).toMatchObject({ assigned: true, certified: true });
  });

  it("rejects a response that does not confirm the requested certification state", async () => {
    const service = createService();
    service.iam.organizations.superAdmin.update.mockResolvedValue({ assigned: true, certified: true, organizationId: "org-1" });
    const controller = createSdkworkIamOrganizationController(service as never);
    await expect(controller.setOrganizationCertified("org-1", false)).rejects.toThrow("certification response is invalid");
  });

  it("searches picker candidates server-side and keeps the free-text term in the query", async () => {
    const service = createService();
    service.iam.users.list.mockResolvedValue({
      items: [
        { displayName: "Alice Chen", email: "alice@example.com", id: "1001", status: "active", username: "alice" },
        { displayName: "Broken", id: "", username: "" },
      ],
    });
    const controller = createSdkworkIamOrganizationController(service as never);

    const candidates = await controller.searchSuperAdminCandidates("alice");

    expect(service.iam.users.list).toHaveBeenCalledWith({ page: 1, page_size: 20, q: "alice" });
    // A user row without a usable identity is dropped, never rendered as a blank option.
    expect(candidates).toEqual([
      { displayName: "Alice Chen", email: "alice@example.com", id: "1001", phone: undefined, status: "active", username: "alice" },
    ]);
  });

  it("searches without a query string when the picker field is blank", async () => {
    const service = createService();
    service.iam.users.list.mockResolvedValue({ items: [] });
    const controller = createSdkworkIamOrganizationController(service as never);

    await controller.searchSuperAdminCandidates("   ");

    expect(service.iam.users.list).toHaveBeenCalledWith({ page: 1, page_size: 20 });
  });

  it("reads one paged candidate page with server paging metadata", async () => {
    const service = createService();
    service.iam.users.list.mockResolvedValue({
      items: [
        { displayName: "Bob Li", email: "bob@example.com", id: "1002", status: "active", username: "bob" },
      ],
      pageInfo: {
        mode: "offset",
        page: 2,
        pageSize: 10,
        totalItems: "25",
        totalPages: 3,
      },
    });
    const controller = createSdkworkIamOrganizationController(service as never);

    const page = await controller.listSuperAdminCandidates({ page: 2, pageSize: 10, q: "bo" });

    expect(service.iam.users.list).toHaveBeenCalledWith({ page: 2, page_size: 10, q: "bo" });
    expect(page.items).toEqual([
      { displayName: "Bob Li", email: "bob@example.com", id: "1002", phone: undefined, status: "active", username: "bob" },
    ]);
    expect(page.pageInfo).toEqual({
      mode: "offset",
      page: 2,
      pageSize: 10,
      totalItems: "25",
      totalPages: 3,
    });
  });

  it("creates the not-yet-registered user with only the fields the operator supplied", async () => {
    const service = createService();
    service.iam.users.create.mockResolvedValue({
      displayName: "Carol Wang",
      id: "1003",
      status: "active",
      username: "carol",
    });
    const controller = createSdkworkIamOrganizationController(service as never);

    const created = await controller.createSuperAdminCandidate({
      displayName: "Carol Wang",
      email: "carol@example.com",
      initialPassword: "",
      phone: "",
      username: "carol",
    });

    expect(service.iam.users.create).toHaveBeenCalledWith({
      displayName: "Carol Wang",
      email: "carol@example.com",
      username: "carol",
    });
    expect(created).toMatchObject({ id: "1003", username: "carol" });
  });

  it("passes the initial password only when the operator set one", async () => {
    const service = createService();
    service.iam.users.create.mockResolvedValue({ displayName: "Dan", id: "1004", username: "dan" });
    const controller = createSdkworkIamOrganizationController(service as never);

    await controller.createSuperAdminCandidate({
      displayName: "Dan",
      initialPassword: "s3cret-pass",
      username: "dan",
    });

    expect(service.iam.users.create).toHaveBeenCalledWith({
      displayName: "Dan",
      initialPassword: "s3cret-pass",
      username: "dan",
    });
  });

  it("requires both identity fields before creating a user", async () => {
    const service = createService();
    const controller = createSdkworkIamOrganizationController(service as never);

    await expect(
      controller.createSuperAdminCandidate({ displayName: "  ", username: "dan" }),
    ).rejects.toThrow(/displayName/u);
    expect(service.iam.users.create).not.toHaveBeenCalled();
  });
});
