import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { SdkworkIamOrganizationStructureWorkspace } from "../src";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";

describe("organization structure workspace", () => {
  // Regression: the department member table used to read
  // `department_assignments.list`, whose backend handler ignores `departmentId`
  // and returns bare ids for the whole tenant — every department showed the same
  // (and underivable) rows. The table now reads the roster, which is filtered by
  // `department_id` server-side and carries the person behind the membership.
  it("renders a department tree beside the selected department member directory", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentMembers: [],
        departmentTree,
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentMembers: vi.fn().mockResolvedValue([{
        departments: [{ assignmentId: "da-1", departmentId: "dept-product", isPrimary: true }],
        displayName: "Alice",
        id: "da-1",
        isPrimary: true,
        membershipId: "mem-1",
        positions: [],
        userId: "user-1",
      }]),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    expect(screen.getAllByText("产品研发").length).toBeGreaterThan(0);
    await screen.findByText("Alice");
    expect(screen.getAllByText("user-1").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: /移出/ })).toBeNull();
    // The department id is the server-side filter, not a client-side slice.
    await waitFor(() => expect(controller.listDepartmentMembers).toHaveBeenCalledWith("org-1", "dept-product", { page: 1, page_size: 20 }));
  });

  // Regression: the organization header is a separate read from the department
  // directory. `GET /backend/v3/api/iam/organizations/{id}` used to be rejected
  // as soon as the organization carried a business `code`, and the page then
  // blanked the department tree it had already loaded. The header must degrade
  // on its own: fall back to the page title, keep the identifier visible, and
  // keep the directory.
  it("keeps the department directory when the organization read fails", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentMembers: [],
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentMembers: vi.fn().mockResolvedValue([]),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockRejectedValue(new Error("iam.organizations.retrieve failed")),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} onBack={() => undefined} organizationId="org-1" /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    expect(screen.getAllByText("产品研发").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "返回组织管理" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "组织架构" })).toBeTruthy();
    expect(screen.getByText("org-1")).toBeTruthy();
    expect(screen.getByRole("button", { name: "重新加载组织架构" })).toBeTruthy();
  });

  it("offers the top-level department action while the organization has no departments", async () => {
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue([]),
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentMembers: [],
        departmentTree: [],
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentMembers: vi.fn().mockResolvedValue([]),
      listDepartments: vi.fn().mockResolvedValue([]),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    expect(screen.getByText("在左侧选择一个部门，即可在此查看并分配该部门的成员。")).toBeTruthy();
    expect(await screen.findAllByRole("button", { name: "创建一级部门" })).not.toHaveLength(0);
    expect(screen.getByRole("heading", { name: "SDKWork" })).toBeTruthy();
  });

  // `POST /backend/v3/api/iam/departments` requires `code` and `name`
  // ("organizationId, code, and name are required"), so the drawer has to mark
  // both as required and refuse an incomplete submit locally instead of sending
  // a body the server rejects.
  it("marks the required department fields and blocks an incomplete create submit", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      createDepartment: vi.fn().mockResolvedValue({
        code: "PRODUCT",
        departmentId: "dept-new",
        name: "产品",
        organizationId: "org-1",
      }),
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentMembers: [],
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentMembers: vi.fn().mockResolvedValue([]),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "创建一级部门" }));
    await screen.findByLabelText(/名称/u);

    // Name and code are the two required identifiers of a department.
    expect(screen.getAllByText("*")).toHaveLength(2);
    expect(screen.getByText("留空表示创建为一级部门。")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "创建" }));

    expect(await screen.findByText("请输入部门名称。")).toBeTruthy();
    expect(screen.getByText("请输入部门编码。")).toBeTruthy();
    expect(controller.createDepartment).not.toHaveBeenCalled();
  });

  it("creates the department once both required fields carry a value", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      createDepartment: vi.fn().mockResolvedValue({
        code: "PRODUCT",
        departmentId: "dept-new",
        name: "产品",
        organizationId: "org-1",
      }),
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentMembers: [],
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentMembers: vi.fn().mockResolvedValue([]),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "创建一级部门" }));
    await screen.findByLabelText(/名称/u);

    fireEvent.change(screen.getByLabelText(/名称/u), { target: { value: "产品" } });
    fireEvent.change(screen.getByLabelText(/编码/u), { target: { value: "PRODUCT" } });
    fireEvent.click(screen.getByRole("button", { name: "创建" }));

    await waitFor(() => expect(controller.createDepartment).toHaveBeenCalledTimes(1));
    // The shared form normalizes the code to the lowercase pattern the backend
    // accepts, so an operator typing PRODUCT still submits a valid code.
    expect(controller.createDepartment.mock.calls[0]?.[0]).toMatchObject({
      code: "product",
      name: "产品",
      organizationId: "org-1",
      parentDepartmentId: "",
    });
  });

  // The member add flow is a searchable, paged picker dialog: one operator
  // gesture can add several organization members, and every committed row is a
  // `department_assignments.create` call carrying its membership id.
  it("adds several members picked from the searchable dialog", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const memberships = [
      { displayName: "Alice", id: "mem-1", membershipId: "mem-1", userId: "user-1", username: "alice" },
      { displayName: "Bob", id: "mem-2", membershipId: "mem-2", userId: "user-2", username: "bob" },
    ];
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      createDepartmentAssignment: vi.fn().mockResolvedValue({ assignmentId: "assign-1" }),
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentAssignmentListPageInfo: undefined,
        departmentMembers: [],
        departmentMemberListPageInfo: undefined,
        departmentTree,
        departments: [],
        membershipListPageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: 2, totalPages: 1 },
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentMembers: vi.fn().mockResolvedValue([]),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue(memberships),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "添加部门成员" }));

    fireEvent.click(await screen.findByRole("checkbox", { name: /Alice/u }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Bob/u }));
    fireEvent.click(screen.getByRole("button", { name: "添加所选成员（2）" }));

    await waitFor(() => expect(controller.createDepartmentAssignment).toHaveBeenCalledTimes(2));
    // The backend rejects an assignment body that names only the membership, so
    // every committed row carries both identities.
    expect(controller.createDepartmentAssignment.mock.calls[0]?.[0]).toEqual({
      departmentId: "dept-product",
      organizationMembershipId: "mem-1",
      userId: "user-1",
    });
    expect(controller.createDepartmentAssignment.mock.calls[1]?.[0]).toEqual({
      departmentId: "dept-product",
      organizationMembershipId: "mem-2",
      userId: "user-2",
    });
  });

  // Regression for "clicking any department shows the same member list": the
  // member table must re-read the roster for the newly selected department, and
  // it must not keep the previous department's rows while that read is pending.
  it("loads the members of the department the operator selects", async () => {
    const departmentTree = [
      {
        children: [],
        departmentId: "dept-product",
        depth: 0,
        id: "dept-product",
        name: "产品研发",
        organizationId: "org-1",
      },
      {
        children: [],
        departmentId: "dept-sales",
        depth: 0,
        id: "dept-sales",
        name: "销售",
        organizationId: "org-1",
      },
    ];
    const memberFor = (departmentId: string, displayName: string, userId: string) => ({
      departments: [{ assignmentId: `da-${departmentId}`, departmentId, isPrimary: true }],
      displayName,
      isPrimary: true,
      membershipId: `mem-${userId}`,
      positions: [],
      userId,
    });
    const listDepartmentMembers = vi.fn(async (_organizationId: string, departmentId: string) =>
      departmentId === "dept-sales"
        ? [memberFor("dept-sales", "Bob", "user-2")]
        : [memberFor("dept-product", "Alice", "user-1")]);
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentMembers: [],
        departmentTree,
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentMembers,
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" /></SdkworkI18nProvider>);

    await screen.findByText("Alice");
    expect(screen.queryByText("Bob")).toBeNull();

    fireEvent.click(screen.getByRole("treeitem", { name: /销售/u }) ?? screen.getByText("销售"));

    await screen.findByText("Bob");
    expect(screen.queryByText("Alice")).toBeNull();
    expect(listDepartmentMembers).toHaveBeenCalledWith("org-1", "dept-sales", { page: 1, page_size: 20 });
  });
});
