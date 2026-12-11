import { describe, expect, it, vi } from "vitest";

import { buildSdkworkIamOrganizationTree, createSdkworkIamOrganizationController } from "../src/index";
import { describeMemberCreateError } from "../src/pages/OrganizationStructureWorkspace";

describe("@sdkwork/iam-pc-admin-organization", () => {
  it("lists organization hierarchy, memberships, departments, and department assignments through the mature Organization system", async () => {
    const service = {
      iam: {
        organizations: {
          list: vi.fn().mockResolvedValue([
            {
              name: "Headquarters",
              organizationId: "org-root",
              tenantBoundaryKind: "root_tenant",
            },
            {
              name: "Research",
              organizationId: "org-child",
              parentOrganizationId: "org-root",
              tenantBoundaryKind: "sub_tenant",
            },
          ]),
          tree: {
            retrieve: vi.fn().mockResolvedValue([
              {
                name: "Headquarters",
                organizationId: "org-root",
                children: [
                  {
                    name: "Research",
                    organizationId: "org-child",
                    parentOrganizationId: "org-root",
                  },
                ],
              },
            ]),
          },
        },
        organizationMemberships: {
          create: vi.fn().mockResolvedValue({
            id: "membership-2",
            membershipId: "membership-2",
            organizationId: "org-child",
            userId: "user-2",
          }),
          list: vi.fn().mockResolvedValue({
            items: [
              {
                displayName: "Alice",
                email: "alice@example.com",
                id: "membership-1",
                membershipId: "membership-1",
                organizationId: "org-child",
                userId: "1",
              },
            ],
          }),
        },
        departments: {
          list: vi.fn().mockResolvedValue({
            items: [
              {
                departmentId: "dept-root",
                name: "Research Center",
                organizationId: "org-child",
              },
              {
                departmentId: "dept-platform",
                name: "Platform",
                organizationId: "org-child",
                parentDepartmentId: "dept-root",
              },
            ],
          }),
          tree: {
            retrieve: vi.fn().mockResolvedValue([
              {
                children: [
                  {
                    departmentId: "dept-platform",
                    name: "Platform",
                    organizationId: "org-child",
                    parentDepartmentId: "dept-root",
                  },
                ],
                departmentId: "dept-root",
                name: "Research Center",
                organizationId: "org-child",
              },
            ]),
          },
        },
        departmentAssignments: {
          list: vi.fn().mockResolvedValue({
            items: [
              {
                departmentAssignmentId: "assignment-1",
                departmentId: "dept-platform",
                displayName: "Alice",
                organizationId: "org-child",
                organizationMembershipId: "membership-1",
                positionName: "Platform Lead",
                userId: "1",
              },
            ],
          }),
        },
        positions: {
          list: vi.fn().mockResolvedValue({
            items: [
              {
                departmentId: "dept-platform",
                name: "Platform Lead",
                positionId: "position-1",
              },
            ],
          }),
        },
        roleBindings: {
          list: vi.fn().mockResolvedValue({
            items: [
              {
                principalId: "membership-1",
                principalKind: "organization_membership",
                roleId: "role-admin",
                scopeId: "org-child",
                scopeKind: "organization",
              },
            ],
          }),
        },
      },
    };

    const controller = createSdkworkIamOrganizationController(service as never);

    await controller.listOrganizations({ tenantId: "100001" });
    expect(controller.getState().tree).toMatchObject([
      {
        children: [
          {
            depth: 1,
            organizationId: "org-child",
          },
        ],
        depth: 0,
        organizationId: "org-root",
      },
    ]);

    await expect(controller.selectOrganization("org-child")).resolves.toMatchObject({
      organizationId: "org-child",
    });
    await expect(controller.listMemberships("org-child")).resolves.toEqual([
      {
        // The roster projects each membership's active department assignments,
        // which is what lets the member picker refuse a row that is already in
        // the department being edited.
        departments: [],
        displayName: "Alice",
        email: "alice@example.com",
        id: "membership-1",
        membershipId: "membership-1",
        organizationId: "org-child",
        status: undefined,
        userId: "1",
        username: undefined,
      },
    ]);
    await expect(controller.addMembership("org-child", { userId: "user-2" })).resolves.toMatchObject({
      id: "membership-2",
      membershipId: "membership-2",
      organizationId: "org-child",
      userId: "user-2",
    });
    await expect(controller.listDepartments("org-child")).resolves.toMatchObject([
      {
        departmentId: "dept-root",
      },
      {
        departmentId: "dept-platform",
        parentDepartmentId: "dept-root",
      },
    ]);
    await expect(controller.buildDepartmentTree()).toMatchObject([
      {
        children: [
          {
            departmentId: "dept-platform",
            depth: 1,
          },
        ],
        departmentId: "dept-root",
        depth: 0,
      },
    ]);
    await expect(controller.listDepartmentAssignments("dept-platform")).resolves.toEqual([
      {
        assignmentId: "assignment-1",
        departmentId: "dept-platform",
        displayName: "Alice",
        id: "assignment-1",
        organizationId: "org-child",
        organizationMembershipId: "membership-1",
        positionName: "Platform Lead",
        isPrimary: undefined,
        status: undefined,
        userId: "1",
      },
    ]);
    await expect(controller.listPositions({ departmentId: "dept-platform" })).resolves.toMatchObject([
      {
        positionId: "position-1",
      },
    ]);
    await expect(controller.listRoleBindings({ scopeId: "org-child" })).resolves.toMatchObject([
      {
        principalId: "membership-1",
        scopeKind: "organization",
      },
    ]);

    expect(service.iam.organizations.list).toHaveBeenCalledWith({ page_size: 20, tenantId: "100001" });
    expect(service.iam.organizationMemberships.list).toHaveBeenCalledWith({
      page_size: 20,
      organizationId: "org-child",
    });
    expect(service.iam.organizationMemberships.create).toHaveBeenCalledWith({
      organizationId: "org-child",
      userId: "user-2",
    });
    expect(service.iam.departments.list).toHaveBeenCalledWith({ page_size: 20, organizationId: "org-child" });
    expect(service.iam.departmentAssignments.list).toHaveBeenCalledWith({
      page_size: 20,
      departmentId: "dept-platform",
    });
    expect(service.iam.positions.list).toHaveBeenCalledWith({ page_size: 20, departmentId: "dept-platform" });
    expect(service.iam.roleBindings.list).toHaveBeenCalledWith({ page_size: 20, scopeId: "org-child" });
    expect(Object.prototype.hasOwnProperty.call(service.iam.organizations, "members")).toBe(false);
    expect(Object.prototype.hasOwnProperty.call(controller, "listMembers")).toBe(false);
    expect(Object.prototype.hasOwnProperty.call(controller, "addMember")).toBe(false);
    expect(Object.prototype.hasOwnProperty.call(controller.getState(), "members")).toBe(false);
  });

  // Regression: the department member table must read a department-filtered
  // roster. `departmentAssignments.list` ignores `departmentId` on the backend
  // and carries ids only, so every department rendered the same rows.
  it("reads the department member roster with the department as a server filter", async () => {
    const rosterList = vi.fn().mockResolvedValue({
      items: [{
        departments: [
          { assignmentId: "da-1", code: "PLATFORM", departmentId: "dept-platform", isPrimary: true, name: "平台" },
        ],
        displayName: "Alice",
        email: "alice@example.com",
        joinedAt: "2026-01-01T00:00:00Z",
        membershipId: "membership-1",
        membershipKind: "employee",
        organizationId: "org-child",
        positions: [
          { code: "LEAD", departmentId: "dept-platform", isPrimary: true, name: "负责人", positionId: "position-1" },
        ],
        status: "active",
        userId: "user-1",
        username: "alice",
      }],
      pageInfo: { hasMore: false, mode: "offset", page: 1, pageSize: 20, totalItems: "1" },
    });
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: { list: vi.fn(), roster: { list: rosterList } },
          organizations: { list: vi.fn() },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
        },
      } as never,
    });

    const members = await controller.listDepartmentMembers("org-child", "dept-platform", { page: 1, page_size: 20 });

    expect(rosterList).toHaveBeenCalledWith({
      departmentId: "dept-platform",
      organizationId: "org-child",
      page: 1,
      page_size: 20,
    });
    expect(members).toEqual([{
      departments: [{ assignmentId: "da-1", code: "PLATFORM", departmentId: "dept-platform", isPrimary: true, name: "平台" }],
      displayName: "Alice",
      email: "alice@example.com",
      employeeNo: undefined,
      isPrimary: undefined,
      joinedAt: "2026-01-01T00:00:00Z",
      membershipId: "membership-1",
      membershipKind: "employee",
      organizationId: "org-child",
      positionName: "负责人",
      positions: [{ code: "LEAD", departmentId: "dept-platform", isPrimary: true, name: "负责人", positionId: "position-1" }],
      status: "active",
      userId: "user-1",
      username: "alice",
    }]);
    expect(controller.getState().departmentMembers).toHaveLength(1);
    expect(controller.getState().departmentMemberListPageInfo).toMatchObject({ totalItems: "1" });
  });

  it("builds organization trees without a controller", () => {    expect(
      buildSdkworkIamOrganizationTree([
        {
          id: "root",
          name: "Root",
          organizationId: "root",
        },
        {
          id: "child",
          name: "Child",
          organizationId: "child",
          parentId: "root",
        },
      ]),
    ).toMatchObject([
      {
        children: [
          {
            depth: 1,
            organizationId: "child",
          },
        ],
        depth: 0,
        organizationId: "root",
      },
    ]);
  });

  it("retrieves an organization directly for a refreshable structure route", async () => {
    const retrieve = vi.fn().mockResolvedValue({ name: "Deep-linked organization", organizationId: "org-deep" });
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: { list: vi.fn() },
          organizations: { list: vi.fn(), retrieve },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
        },
      } as never,
    });

    await expect(controller.selectOrganization("org-deep")).resolves.toMatchObject({
      name: "Deep-linked organization",
      organizationId: "org-deep",
    });
    expect(retrieve).toHaveBeenCalledWith("org-deep");
  });

  it("initializes organization resources through the IAM service and parses the result", async () => {
    const initializeResources = vi.fn().mockResolvedValue({
      organizationId: "org-root",
      createdRoleCodes: ["org_admin", "org_auditor"],
      existingRoleCodes: ["org_finance"],
    });
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          organizations: { initializeResources },
        },
      } as never,
    });

    await expect(controller.initializeOrganizationResources("org-root")).resolves.toEqual({
      organizationId: "org-root",
      createdRoleCodes: ["org_admin", "org_auditor"],
      existingRoleCodes: ["org_finance"],
    });
    expect(initializeResources).toHaveBeenCalledWith("org-root", {});
  });

  it("creates, updates, and deletes organizations, departments, and memberships", async () => {
    const service = {
      iam: {
        organizations: {
          create: vi.fn().mockResolvedValue({ organizationId: "org-new", name: "New Org" }),
          update: vi.fn().mockResolvedValue({ organizationId: "org-new", name: "Updated Org" }),
          delete: vi.fn().mockResolvedValue(undefined),
          list: vi.fn().mockResolvedValue([]),
        },
        organizationMemberships: {
          create: vi.fn().mockResolvedValue({ membershipId: "m-1", userId: "1", organizationId: "org-new" }),
          update: vi.fn().mockResolvedValue({ membershipId: "m-1", userId: "1", status: "inactive" }),
          list: vi.fn().mockResolvedValue({ items: [] }),
        },
        departments: {
          create: vi.fn().mockResolvedValue({ departmentId: "dept-1", name: "Engineering", organizationId: "org-new" }),
          delete: vi.fn().mockResolvedValue(undefined),
          list: vi.fn().mockResolvedValue({ items: [] }),
        },
        departmentAssignments: {
          create: vi.fn().mockResolvedValue({ assignmentId: "da-1", departmentId: "dept-1", isPrimary: false, organizationMembershipId: "m-1", userId: "1" }),
          update: vi.fn().mockResolvedValue({ assignmentId: "da-1", departmentId: "dept-1", isPrimary: true, organizationMembershipId: "m-1", userId: "1" }),
          list: vi.fn().mockResolvedValue({ items: [] }),
        },
      },
    };

    const controller = createSdkworkIamOrganizationController({ service: service as never });

    await expect(controller.createOrganization({ name: "New Org" })).resolves.toMatchObject({
      organizationId: "org-new",
    });
    await expect(controller.updateOrganization("org-new", { name: "Updated Org" })).resolves.toMatchObject({
      name: "Updated Org",
    });
    await expect(controller.createDepartment({ name: "Engineering", organizationId: "org-new" })).resolves.toMatchObject({
      departmentId: "dept-1",
    });
    await expect(controller.addMembership("org-new", { userId: "1" })).resolves.toMatchObject({
      userId: "1",
    });
    await expect(controller.updateMembership("m-1", { status: "inactive" })).resolves.toMatchObject({
      status: "inactive",
    });
    await expect(controller.createDepartmentAssignment({ departmentId: "dept-1", organizationId: "org-new", organizationMembershipId: "m-1", userId: "1" })).resolves.toMatchObject({
      assignmentId: "da-1",
      isPrimary: false,
    });
    await expect(controller.updateDepartmentAssignment("da-1", { isPrimary: true })).resolves.toMatchObject({
      assignmentId: "da-1",
      isPrimary: true,
    });
    await controller.deleteDepartment("dept-1");
    await controller.deleteOrganization("org-new");

    expect(service.iam.organizations.create).toHaveBeenCalledWith({ name: "New Org" });
    expect(service.iam.departments.create).toHaveBeenCalledWith({ name: "Engineering", organizationId: "org-new" });
    expect(service.iam.organizationMemberships.update).toHaveBeenCalledWith("m-1", { status: "inactive" });
    // The organization the caller names is forwarded verbatim: the server
    // rejects the assignment with `iam_assignment_organization_mismatch` when
    // the body's organization disagrees with the membership row, so the host
    // must be able to pin the organization it is editing instead of letting the
    // controller infer it from a roster read.
    expect(service.iam.departmentAssignments.create).toHaveBeenCalledWith({
      departmentId: "dept-1",
      organizationId: "org-new",
      organizationMembershipId: "m-1",
      userId: "1",
    });
    expect(service.iam.departmentAssignments.update).toHaveBeenCalledWith("da-1", { isPrimary: true });
    expect(service.iam.organizations.delete).toHaveBeenCalledWith("org-new");
  });

  it("normalizes organization drafts into the wire payload the backend create/update handlers read", async () => {
    const create = vi.fn().mockResolvedValue({
      address: "北京市朝阳区",
      code: "sub",
      contactEmail: "contact@sub.example.com",
      contactPhone: "13800000000",
      description: "制造子公司",
      industryCategory: "manufacturing",
      logo: { kind: "image", publicUrl: "data:image/png;base64,AAA", url: "data:image/png;base64,AAA" },
      logoUrl: "data:image/png;base64,AAA",
      name: "制造子公司",
      organizationCategory: "subsidiary",
      organizationId: "org-sub",
      organizationKind: "enterprise",
      parentOrganizationId: "org-root",
    });
    const update = vi.fn().mockResolvedValue({ name: "根组织", organizationId: "org-root" });
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: { list: vi.fn() },
          organizations: { create, list: vi.fn().mockResolvedValue([]), update },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
        },
      } as never,
    });

    const created = await controller.createOrganization({
      address: "北京市朝阳区",
      code: "sub",
      contactEmail: "contact@sub.example.com",
      contactPhone: "13800000000",
      description: "制造子公司",
      industryCategory: "manufacturing",
      logoUrl: "data:image/png;base64,AAA",
      name: "制造子公司",
      organizationCategory: "子公司",
      organizationKind: "enterprise",
      parentId: "org-root",
    });

    // The backend create handler reads `parentOrganizationId`, never the
    // draft-facing `parentId`; every supplied profile field must survive the
    // rename.
    expect(create).toHaveBeenCalledWith({
      address: "北京市朝阳区",
      code: "sub",
      contactEmail: "contact@sub.example.com",
      contactPhone: "13800000000",
      description: "制造子公司",
      industryCategory: "manufacturing",
      logoUrl: "data:image/png;base64,AAA",
      name: "制造子公司",
      organizationCategory: "子公司",
      organizationKind: "enterprise",
      parentOrganizationId: "org-root",
    });
    expect(created).toMatchObject({
      industryCategory: "manufacturing",
      logoUrl: "data:image/png;base64,AAA",
      organizationCategory: "subsidiary",
      organizationKind: "enterprise",
      parentId: "org-root",
    });

    // An empty parentId is the explicit "move to root" request and must be
    // forwarded as an empty parentOrganizationId, not dropped.
    await controller.updateOrganization("org-root", { name: "根组织", parentId: "" });
    expect(update).toHaveBeenCalledWith("org-root", { name: "根组织", parentOrganizationId: "" });
  });

  it("sends an explicit logo null when the drawer removes the stored logo", async () => {
    const update = vi.fn().mockResolvedValue({ name: "Platform", organizationId: "org-1" });
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: { list: vi.fn() },
          organizations: { list: vi.fn().mockResolvedValue([]), update },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
        },
      } as never,
    });

    // Removing the logo is an explicit `logo: null` patch; an omitted key
    // means "leave the snapshot unchanged" on the backend, so the shared
    // upload component's remove affordance would otherwise do nothing.
    await controller.updateOrganization("org-1", { logo: undefined, logoUrl: "", name: "Platform" });
    expect(update).toHaveBeenCalledWith("org-1", { logo: null, name: "Platform" });

    // An update that does not mention the logo must leave the snapshot alone.
    await controller.updateOrganization("org-1", { name: "Platform" });
    expect(update).toHaveBeenLastCalledWith("org-1", { name: "Platform" });
  });

  // Creating a member is two backend calls: the account and its organization
  // membership. The account only gets a password credential when the operator
  // issues one, so the issued password has to travel with the create body.
  it("creates the account with its password and then joins the organization", async () => {
    const createUser = vi.fn().mockResolvedValue({
      displayName: "Carol",
      userId: "user-9",
      username: "carol",
    });
    const createMembership = vi.fn().mockResolvedValue({ membershipId: "mem-9" });
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: { create: createMembership, list: vi.fn() },
          organizations: { list: vi.fn().mockResolvedValue([]) },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
          users: { create: createUser, list: vi.fn().mockResolvedValue({ items: [] }) },
        },
      } as never,
    });

    const membership = await controller.createMemberCandidate("org-1", {
      displayName: "Carol",
      email: "carol@sdkwork.com",
      initialPassword: "Passw0rd!",
      username: "carol",
    });

    expect(createUser).toHaveBeenCalledWith({
      displayName: "Carol",
      email: "carol@sdkwork.com",
      initialPassword: "Passw0rd!",
      username: "carol",
    });
    expect(createMembership).toHaveBeenCalledWith({
      membershipKind: "employee",
      organizationId: "org-1",
      userId: "user-9",
    });
    expect(membership).toMatchObject({
      displayName: "Carol",
      membershipId: "mem-9",
      organizationId: "org-1",
      userId: "user-9",
      username: "carol",
    });
  });

  // A join failure leaves the account behind, so the retry from the picker must
  // adopt that same account instead of failing with "username already exists".
  // An identity that is already taken is refused, not silently reused.
  //
  // This used to adopt the existing account: the organization membership was
  // created for the *other* person, the password the operator had just typed was
  // discarded, and the "new member" could not sign in. The error carries the
  // field so the console can say which value to change.
  it("refuses a taken identity instead of reusing the existing account", async () => {
    const createUser = vi.fn();
    const createMembership = vi.fn();
    const listUsers = vi.fn().mockResolvedValue({
      items: [{ displayName: "Carol", email: "carol@sdkwork.com", userId: "user-9", username: "carol" }],
    });
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: { create: createMembership, list: vi.fn() },
          organizations: { list: vi.fn().mockResolvedValue([]) },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
          users: { create: createUser, list: listUsers },
        },
      } as never,
    });

    await expect(controller.createMemberCandidate("org-1", {
      displayName: "Carol",
      username: "carol",
    })).rejects.toMatchObject({ field: "username" });

    // Nothing was written: no account, and no membership for an existing one.
    expect(createUser).not.toHaveBeenCalled();
    expect(createMembership).not.toHaveBeenCalled();
  });

  it("reports which identity field is taken", async () => {
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: { create: vi.fn(), list: vi.fn() },
          organizations: { list: vi.fn().mockResolvedValue([]) },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
          users: {
            create: vi.fn(),
            list: vi.fn().mockImplementation(({ q }: { q: string }) => Promise.resolve({
              items: q === "taken@example.com"
                ? [{ email: "taken@example.com", userId: "user-2", username: "someone" }]
                : [],
            })),
          },
        },
      } as never,
    });

    await expect(controller.checkMemberIdentity({ displayName: "X", username: "fresh" }))
      .resolves.toBeUndefined();
    await expect(controller.checkMemberIdentity({
      displayName: "X",
      email: "taken@example.com",
      username: "fresh",
    })).resolves.toBe("email");
  });

  // The member picker reads `listMemberships`, which goes through a different
  // projection (`toOrganizationMembership`) than the member table's roster read.
  // The picker decides "already in this department" from the row's own
  // `departments`, so this projection must keep them — without it every row
  // looked addable and the insert failed on the assignment unique key instead.
  it("keeps each membership's departments so the picker can refuse rows already assigned", async () => {
    const list = vi.fn().mockResolvedValue({
      items: [
        {
          departments: [
            { assignmentId: "da-1", departmentId: "dept-product", isPrimary: true, name: "产品研发" },
          ],
          displayName: "Alice",
          id: "membership-1",
          membershipId: "membership-1",
          organizationId: "org-1",
          status: "active",
          userId: "user-1",
        },
        {
          // No departments at all: a brand new member of the organization.
          displayName: "Bob",
          id: "membership-2",
          membershipId: "membership-2",
          organizationId: "org-1",
          status: "active",
          userId: "user-2",
        },
      ],
      pageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: "2" },
    });
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: { create: vi.fn(), list, roster: { list: vi.fn() }, update: vi.fn() },
          organizations: { list: vi.fn() },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
          users: { create: vi.fn(), list: vi.fn() },
        },
      } as never,
    });

    const memberships = await controller.listMemberships("org-1", { page: 1, page_size: 20 });

    expect(memberships[0]?.departments).toEqual([
      { assignmentId: "da-1", departmentId: "dept-product", isPrimary: true, name: "产品研发" },
    ]);
    // A member with no assignment must project an empty list, not `undefined`,
    // so callers can treat "already in this department" as a plain `some()`.
    expect(memberships[1]?.departments).toEqual([]);
  });

  // Adding a person who is already an organization member answers 409. That is
  // the state the operator wanted, reached another way: reporting it as "joining
  // the organization failed" blocks the department assignment that should follow.
  it("treats a duplicate organization join as the intended outcome and reads the membership back", async () => {
    const duplicate = Object.assign(new Error("Conflict"), { code: 40901, status: 409 });
    const createMembership = vi.fn().mockRejectedValue(duplicate);
    const rosterList = vi.fn().mockResolvedValue({
      items: [{ displayName: "Carol", membershipId: "mem-existing", organizationId: "org-1", userId: "user-9" }],
      pageInfo: { mode: "offset", page: 1, pageSize: 200, totalItems: "1" },
    });
    const controller = createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: { create: createMembership, list: vi.fn(), roster: { list: rosterList } },
          organizations: { list: vi.fn().mockResolvedValue([]) },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
          users: {
            create: vi.fn().mockResolvedValue({ displayName: "Carol", userId: "user-9", username: "carol" }),
            list: vi.fn().mockResolvedValue({ items: [] }),
          },
        },
      } as never,
    });

    const membership = await controller.createMemberCandidate("org-1", {
      displayName: "Carol",
      username: "carol",
    });

    // The row handed back is the real existing membership, not a fabricated one.
    expect(membership).toMatchObject({ membershipId: "mem-existing", userId: "user-9" });
    expect(rosterList).toHaveBeenCalledWith({ organizationId: "org-1", page: 1, pageSize: 200 });
  });
});

// Classification of member-create failures.
//
// The console must not show a zh-CN operator the server's English detail, and it
// must not mislabel the cause: "no permission" shown for a password-policy
// rejection sends the operator to the wrong fix. Anything unrecognized stays
// `undefined` so the raw detail survives.
describe("describeMemberCreateError", () => {
  const copy = {
    createPasswordRejected: "PASSWORD_REJECTED",
    createPermissionDenied: "PERMISSION_DENIED",
    createServiceUnavailable: "SERVICE_UNAVAILABLE",
  };

  it("classifies platform codes", () => {
    for (const code of [40101, 40301, 40303]) {
      expect(describeMemberCreateError(Object.assign(new Error("x"), { code }), copy))
        .toBe("PERMISSION_DENIED");
    }
    expect(describeMemberCreateError(Object.assign(new Error("x"), { code: 50301 }), copy))
      .toBe("SERVICE_UNAVAILABLE");
  });

  it("falls back to the wording when the transport dropped the code", () => {
    expect(describeMemberCreateError(new Error("Forbidden"), copy)).toBe("PERMISSION_DENIED");
    expect(describeMemberCreateError(new Error("permission denied"), copy)).toBe("PERMISSION_DENIED");
    expect(describeMemberCreateError(new Error("the service is temporarily unavailable"), copy))
      .toBe("SERVICE_UNAVAILABLE");
    expect(describeMemberCreateError(new Error("initialPassword must be 8-64 characters"), copy))
      .toBe("PASSWORD_REJECTED");
  });

  it("leaves an unclassified failure alone", () => {
    expect(describeMemberCreateError(new Error("socket hang up"), copy)).toBeUndefined();
    expect(describeMemberCreateError(undefined, copy)).toBeUndefined();
    expect(describeMemberCreateError("plain string", copy)).toBeUndefined();
  });
});

// The advice attached to an identity clash depends on why the value is unusable.
describe("identity clash reason", () => {
  function controllerWithRoster(rosterItems: unknown[]) {
    return createSdkworkIamOrganizationController({
      service: {
        iam: {
          departmentAssignments: { list: vi.fn() },
          departments: { list: vi.fn() },
          organizationMemberships: {
            create: vi.fn(),
            list: vi.fn(),
            roster: {
              list: vi.fn().mockResolvedValue({
                items: rosterItems,
                pageInfo: { mode: "offset", page: 1, pageSize: 200, totalItems: "1" },
              }),
            },
          },
          organizations: { list: vi.fn().mockResolvedValue([]) },
          positions: { list: vi.fn() },
          roleBindings: { list: vi.fn() },
          users: {
            create: vi.fn(),
            list: vi.fn().mockResolvedValue({
              items: [{ email: "carol@example.com", userId: "user-9", username: "carol" }],
            }),
          },
        },
      } as never,
    });
  }

  it("reports an existing member as such, so the operator picks them instead", async () => {
    const controller = controllerWithRoster([
      { displayName: "Carol", membershipId: "mem-9", organizationId: "org-1", userId: "user-9", username: "carol" },
    ]);

    await expect(controller.createMemberCandidate("org-1", {
      displayName: "Carol",
      username: "carol",
    })).rejects.toMatchObject({ field: "username", reason: "member" });
  });

  // What a create-then-failed-join leaves behind: the account exists but never
  // joined. Saying "choose another username" here would create a second account
  // for the same person.
  it("reports an unjoined account as an orphan rather than a plain clash", async () => {
    const controller = controllerWithRoster([]);

    await expect(controller.createMemberCandidate("org-1", {
      displayName: "Carol",
      username: "carol",
    })).rejects.toMatchObject({ field: "username", reason: "orphan" });
  });
});
