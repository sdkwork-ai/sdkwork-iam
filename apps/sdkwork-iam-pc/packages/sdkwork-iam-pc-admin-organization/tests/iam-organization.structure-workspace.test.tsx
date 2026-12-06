import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { SdkworkIamOrganizationStructureWorkspace } from "../src";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";

/**
 * Full grants for the common case.
 *
 * The workspace fails closed when `permissions` is omitted, so a test that
 * exercises ordinary behaviour must state the grants it relies on instead of
 * inheriting an implicit "everything allowed" default.
 */
const ALL_PERMISSIONS = {
  assignments: { create: true, delete: true, read: true, update: true },
  departments: { create: true, delete: true, update: true },
  memberships: { create: true, read: true, update: true },
  positionsCreate: true,
  rolesCreate: true,
  rolesDelete: true,
  users: { create: true },
};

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
    // The directory keeps every department, so the panel title can resolve the
    // full ancestor chain instead of only the selected department's own name.
    const departments = [
      { code: "eng", departmentId: "dept-eng", id: "dept-eng", name: "研发中心", organizationId: "org-1" },
      { code: "product", departmentId: "dept-product", id: "dept-product", name: "产品研发", organizationId: "org-1", parentDepartmentId: "dept-eng" },
    ];
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentMembers: [],
        departmentTree,
        departments,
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
      listDepartments: vi.fn().mockResolvedValue(departments),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    expect(screen.getAllByText("产品研发").length).toBeGreaterThan(0);
    await screen.findByText("Alice");
    expect(screen.getAllByText("user-1").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: /移出/ })).toBeNull();
    // The panel title is the ancestor path ("研发中心 / 产品研发"), not a bare name.
    await waitFor(() => expect(document.querySelector('[data-sdkwork-department-path]')).not.toBeNull());
    const pathText = document.querySelector('[data-sdkwork-department-path]')?.textContent ?? "";
    expect(pathText).toContain("研发中心");
    expect(pathText).toContain("产品研发");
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

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} onBack={() => undefined} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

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

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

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

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "创建一级部门" }));
    await screen.findByLabelText(/名称/u);

    // Name and code are the two required identifiers of a department.
    expect(screen.getAllByText("*")).toHaveLength(2);
    // The landing position is edited through the breadcrumb, so the form no
    // longer asks the same question again in a second parent field.
    expect(screen.queryByText("上级部门")).toBeNull();
    expect(screen.queryByText("上级部门 ID")).toBeNull();
    // The trailing node names the department being created until a name is typed.
    expect(screen.getByText("新建部门")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "修改上级部门：组织根目录" }));

    const picker = await screen.findByRole("listbox", { name: "选择上级部门" });
    expect(screen.getByText(/选择父部门即可创建为其下级/u)).toBeTruthy();
    // Departments are offered by name, in hierarchy order, not typed as raw ids.
    fireEvent.click(within(picker).getByRole("option", { name: "产品研发" }));
    expect(
      screen.getByRole("button", { name: "修改上级部门：产品研发" }),
    ).toBeTruthy();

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

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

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

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "添加部门成员" }));

    fireEvent.click(await screen.findByRole("checkbox", { name: /Alice/u }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Bob/u }));
    fireEvent.click(screen.getByRole("button", { name: "添加所选成员（2）" }));

    await waitFor(() => expect(controller.createDepartmentAssignment).toHaveBeenCalledTimes(2));
    // The backend rejects an assignment body that names only the membership, and
    // it rejects an organization that disagrees with the membership row, so
    // every committed row carries the department, the organization being edited,
    // the membership and the person behind it.
    expect(controller.createDepartmentAssignment.mock.calls[0]?.[0]).toEqual({
      departmentId: "dept-product",
      organizationId: "org-1",
      organizationMembershipId: "mem-1",
      userId: "user-1",
    });
    expect(controller.createDepartmentAssignment.mock.calls[1]?.[0]).toEqual({
      departmentId: "dept-product",
      organizationId: "org-1",
      organizationMembershipId: "mem-2",
      userId: "user-2",
    });
    // A batch that fully succeeds ends the task: the picker must close itself so
    // the operator sees the updated member table instead of an empty dialog.
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "添加所选成员（2）" })).toBeNull();
    });
  });

  // Refreshing the member table is a consequence of the write, not a condition
  // for it: a failed refresh must not turn a fully successful batch into a
  // reported error, and must not leave the dialog in the operator's way.
  it("closes the picker and reports success even when the follow-up refresh fails", async () => {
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
      createDepartmentAssignment: vi.fn().mockResolvedValue({ assignmentId: "assign-1" }),
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentAssignmentListPageInfo: undefined,
        departmentMembers: [],
        departmentMemberListPageInfo: undefined,
        departmentTree,
        departments: [],
        membershipListPageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: 1, totalPages: 1 },
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      // Every read of the member table fails, which is what used to strand the
      // dialog: the success path awaited this before closing.
      listDepartmentMembers: vi.fn().mockRejectedValue(new Error("list unavailable")),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([
        { departments: [], displayName: "Alice", id: "mem-1", membershipId: "mem-1", userId: "user-1", username: "alice" },
      ]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "添加部门成员" }));
    fireEvent.click(await screen.findByRole("checkbox", { name: /Alice/u }));
    fireEvent.click(screen.getByRole("button", { name: "添加所选成员（1）" }));

    await waitFor(() => expect(controller.createDepartmentAssignment).toHaveBeenCalledTimes(1));
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "添加所选成员（1）" })).toBeNull();
    });
    // The write succeeded, so the failure notice for the batch must not appear.
    expect(screen.queryByText("组织结构操作未能完成。")).toBeNull();
    expect(screen.getByText("已添加 1 位部门成员。")).toBeTruthy();
  });

  // Regression: the picker used to disable only the members on the member
  // table's *current page*. A member already assigned to the department but
  // sitting on another page stayed selectable, and the insert then hit the
  // assignment unique key and surfaced as an opaque 50001. The roster row now
  // carries its own `departments`, so the picker refuses it on every page with
  // the reason printed on the row.
  it("refuses a member the roster reports as already in this department", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const createDepartmentAssignment = vi.fn().mockResolvedValue({ assignmentId: "assign-1" });
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      createDepartmentAssignment,
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentAssignmentListPageInfo: undefined,
        // The member table is showing nothing, so the old page-derived rule
        // knew nothing and would have allowed both rows.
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
      listMemberships: vi.fn().mockResolvedValue([
        {
          departments: [{ assignmentId: "assign-existing", departmentId: "dept-product" }],
          displayName: "Alice",
          id: "mem-1",
          membershipId: "mem-1",
          userId: "user-1",
          username: "alice",
        },
        { departments: [], displayName: "Bob", id: "mem-2", membershipId: "mem-2", userId: "user-2", username: "bob" },
      ]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "添加部门成员" }));

    const alice = await screen.findByRole("checkbox", { name: /Alice/u });
    expect(alice.getAttribute("aria-disabled")).toBe("true");
    // The row states why it cannot be picked instead of ignoring the click.
    expect(screen.getByText("已在该部门")).toBeTruthy();
    fireEvent.click(alice);
    expect(alice.getAttribute("aria-checked")).toBe("false");

    fireEvent.click(screen.getByRole("checkbox", { name: /Bob/u }));
    fireEvent.click(screen.getByRole("button", { name: "添加所选成员（1）" }));

    await waitFor(() => expect(createDepartmentAssignment).toHaveBeenCalledTimes(1));
    expect(createDepartmentAssignment.mock.calls[0]?.[0]).toMatchObject({
      organizationMembershipId: "mem-2",
      userId: "user-2",
    });
  });

  // A batch is one create call per member, so one rejection must not silently
  // drop the members that did land. The failed rows are reported and the picker
  // re-opens with exactly them still selected, so the retry is one click.
  it("keeps the successful rows and retries only the failed ones", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const createDepartmentAssignment = vi
      .fn()
      .mockResolvedValueOnce({ assignmentId: "assign-1" })
      .mockRejectedValueOnce(new Error("assignment organization must match the organization membership"));
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      createDepartmentAssignment,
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
      listMemberships: vi.fn().mockResolvedValue([
        { departments: [], displayName: "Alice", id: "mem-1", membershipId: "mem-1", userId: "user-1", username: "alice" },
        { departments: [], displayName: "Bob", id: "mem-2", membershipId: "mem-2", userId: "user-2", username: "bob" },
      ]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "添加部门成员" }));
    fireEvent.click(await screen.findByRole("checkbox", { name: /Alice/u }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Bob/u }));
    fireEvent.click(screen.getByRole("button", { name: "添加所选成员（2）" }));

    await waitFor(() => expect(createDepartmentAssignment).toHaveBeenCalledTimes(2));
    // Alice landed, so the success notice counts one, not two.
    expect(await screen.findByText("已添加 1 位部门成员。")).toBeTruthy();
    // The failed member is named with the server reason and left selected for a retry.
    expect(await screen.findByText(/assignment organization must match the organization membership/u)).toBeTruthy();
    expect(screen.getByRole("button", { name: "添加所选成员（1）" })).toBeTruthy();

    createDepartmentAssignment.mockResolvedValueOnce({ assignmentId: "assign-3" });
    fireEvent.click(screen.getByRole("button", { name: "添加所选成员（1）" }));

    await waitFor(() => expect(createDepartmentAssignment).toHaveBeenCalledTimes(3));
    expect(createDepartmentAssignment.mock.calls[2]?.[0]).toMatchObject({
      organizationMembershipId: "mem-2",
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

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

    await screen.findByText("Alice");
    expect(screen.queryByText("Bob")).toBeNull();

    fireEvent.click(screen.getByRole("treeitem", { name: /销售/u }) ?? screen.getByText("销售"));

    await screen.findByText("Bob");
    expect(screen.queryByText("Alice")).toBeNull();
    expect(listDepartmentMembers).toHaveBeenCalledWith("org-1", "dept-sales", { page: 1, page_size: 20 });
  });

  // Regression: paging used to drop the submitted search term, so page 2 of a
  // filtered roster silently returned unfiltered rows. Every page read must keep
  // carrying the applied `q`, and the pager must stay in range.
  it("keeps the search filter across pages and clamps an out-of-range page", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const member = {
      departments: [{ assignmentId: "da-1", departmentId: "dept-product", isPrimary: true }],
      displayName: "Alice",
      isPrimary: true,
      membershipId: "mem-1",
      positions: [],
      userId: "user-1",
    };
    let pageInfo: Record<string, unknown> = {
      page: 1,
      pageSize: 20,
      totalItems: "45",
      totalPages: 3,
    };
    const listDepartmentMembers = vi.fn(async () => [member]);
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      getState: vi.fn(() => ({
        departmentAssignments: [],
        departmentMembers: [],
        departmentMemberListPageInfo: pageInfo,
        departmentTree,
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      })),
      listDepartmentMembers,
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

    await screen.findByText("Alice");

    // Submit a filter, then page forward: the term must survive the page change.
    fireEvent.change(screen.getByLabelText("搜索部门成员"), { target: { value: "alice" } });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await waitFor(() => expect(listDepartmentMembers).toHaveBeenCalledWith("org-1", "dept-product", { page: 1, page_size: 20, q: "alice" }));

    pageInfo = { page: 2, pageSize: 20, totalItems: "45", totalPages: 3 };
    listDepartmentMembers.mockClear();
    fireEvent.click(await screen.findByRole("button", { name: "2" }));
    await waitFor(() => expect(listDepartmentMembers).toHaveBeenCalledWith("org-1", "dept-product", { page: 2, page_size: 20, q: "alice" }));

    // A shrinking result set must snap the pager back instead of showing an
    // empty page that claims to be page 3 of 1.
    pageInfo = { page: 3, pageSize: 20, totalItems: "5", totalPages: 1 };
    listDepartmentMembers.mockClear();
    fireEvent.click(await screen.findByRole("button", { name: "3" }));
    await waitFor(() => expect(listDepartmentMembers).toHaveBeenCalledWith("org-1", "dept-product", { page: 1, page_size: 20, q: "alice" }));
  });

  // Removing a member from one department is a full replacement of that
  // member's department set. It must keep every other department, and when the
  // removed one was the primary it must promote a survivor instead of leaving
  // a member with departments but no primary.
  it("removes a member from the selected department and promotes a new primary", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const member = {
      departments: [
        { assignmentId: "da-1", departmentId: "dept-product", isPrimary: true },
        { assignmentId: "da-2", departmentId: "dept-sales", isPrimary: false },
      ],
      displayName: "Alice",
      isPrimary: true,
      membershipId: "mem-1",
      positions: [],
      userId: "user-1",
    };
    const updateMembershipDepartments = vi.fn().mockResolvedValue([]);
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      getState: vi.fn(() => ({
        departmentAssignments: [],
        departmentMembers: [],
        departmentMemberListPageInfo: { page: 1, pageSize: 20, totalItems: "1", totalPages: 1 },
        departmentTree,
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      })),
      listDepartmentMembers: vi.fn().mockResolvedValue([member]),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
      updateMembershipDepartments,
    };

    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationStructureWorkspace
          controller={controller as never}
          organizationId="org-1"
          permissions={{
            assignments: { create: false, delete: true, read: true, update: true },
            departments: { create: false, delete: false, update: false },
            memberships: { create: false, read: true },
            users: { create: false },
          }}
        />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("Alice");
    // Radix menus open on `pointerdown`, not `click`; the setup stubs the
    // pointer-capture APIs so the portal content mounts under jsdom.
    fireEvent.pointerDown(screen.getByRole("button", { name: "Alice 的操作" }), { button: 0, pointerType: "mouse" });
    fireEvent.click(await screen.findByRole("menuitem", { name: /移出本部门/u }));
    fireEvent.click(await screen.findByRole("button", { name: "移出本部门" }));

    await waitFor(() => expect(updateMembershipDepartments).toHaveBeenCalledWith("mem-1", [
      // The other department survives and inherits the primary flag.
      { departmentId: "dept-sales", isPrimary: true },
    ]));
  });

  // Permissions are fail-closed: an omitted grant must not be treated as
  // allowed, or a host that forgets the prop would render the whole directory
  // and offer writes the server rejects.
  it("hides the roster and its actions when the read grant is missing", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const listDepartmentMembers = vi.fn().mockResolvedValue([]);
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      getState: vi.fn(() => ({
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
      })),
      listDepartmentMembers,
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationStructureWorkspace
          controller={controller as never}
          organizationId="org-1"
          permissions={{
            // Read granted, roster read NOT granted.
            assignments: { create: false, delete: false, read: false, update: false },
            departments: { create: false, delete: false, update: false },
            memberships: { create: false, read: false },
            users: { create: false },
          }}
        />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("部门结构");
    // The forbidden notice replaces the table, and no roster read is issued.
    expect(await screen.findByText(/你没有查看该部门成员的权限/u)).toBeTruthy();
    expect(screen.queryByLabelText("搜索部门成员")).toBeNull();
    expect(listDepartmentMembers).not.toHaveBeenCalled();
  });

  // The member drawer is the single entry point for department, position, and
  // role edits. Moving a member must preserve every other membership instead of
  // replacing the set with only the destination department.
  it("moves a member to another department while keeping the rest", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const departments = [
      { code: "product", departmentId: "dept-product", id: "dept-product", name: "产品研发", organizationId: "org-1" },
      { code: "sales", departmentId: "dept-sales", id: "dept-sales", name: "销售", organizationId: "org-1" },
      { code: "ops", departmentId: "dept-ops", id: "dept-ops", name: "运营", organizationId: "org-1" },
    ];
    const member = {
      departments: [
        { assignmentId: "da-1", departmentId: "dept-product", isPrimary: true, name: "产品研发" },
        { assignmentId: "da-3", departmentId: "dept-ops", isPrimary: false, name: "运营" },
      ],
      displayName: "Alice",
      isPrimary: true,
      membershipId: "mem-1",
      positions: [],
      userId: "user-1",
    };
    const updateMembershipDepartments = vi.fn().mockResolvedValue([]);
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      getState: vi.fn(() => ({
        departmentAssignments: [],
        departmentMembers: [],
        departmentMemberListPageInfo: { page: 1, pageSize: 20, totalItems: "1", totalPages: 1 },
        departmentTree,
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      })),
      listDepartmentMembers: vi.fn().mockResolvedValue([member]),
      listDepartments: vi.fn().mockResolvedValue(departments),
      listMemberships: vi.fn().mockResolvedValue([]),
      listPositionAssignments: vi.fn().mockResolvedValue([]),
      listPositions: vi.fn().mockResolvedValue([]),
      listRoleBindings: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
      updateMembershipDepartments,
    };

    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("Alice");
    fireEvent.pointerDown(screen.getByRole("button", { name: "Alice 的操作" }), { button: 0, pointerType: "mouse" });
    // Radix menu items commit through `keyDown` in jsdom; a synthetic click on
    // the item does not reach the item's select handler.
    fireEvent.keyDown(await screen.findByRole("menuitem", { name: /管理成员/u }), { key: "Enter" });

    // Pick the destination department, then move.
    fireEvent.change(await screen.findByLabelText(/选择目标部门/u), { target: { value: "dept-sales" } });
    fireEvent.click(screen.getByRole("button", { name: "移动到该部门" }));

    await waitFor(() => expect(updateMembershipDepartments).toHaveBeenCalledWith("mem-1", [
      // The unrelated "运营" membership survives; the primary flag follows the move.
      { departmentId: "dept-ops", isPrimary: false },
      { departmentId: "dept-sales", isPrimary: true },
    ]));
  });
  // The create-then-assign path: the operator creates a person from inside the
  // picker and immediately adds them to the department. Each half was covered
  // (controller create; picker selection), but not the composition — which is
  // exactly the route that used to "succeed" while producing no user account.
  it("creates a person from inside the picker and assigns them to the department", async () => {
    const departmentTree = [{
      children: [],
      departmentId: "dept-product",
      depth: 0,
      id: "dept-product",
      name: "产品研发",
      organizationId: "org-1",
    }];
    const createdMembership = {
      departments: [],
      displayName: "张三",
      id: "mem-new",
      membershipId: "mem-new",
      organizationId: "org-1",
      status: "active",
      userId: "user-new",
      username: "zhangsan",
    };
    const createMemberCandidate = vi.fn().mockResolvedValue(createdMembership);
    const createDepartmentAssignment = vi.fn().mockResolvedValue({ assignmentId: "assign-new" });
    const controller = {
      buildDepartmentTree: vi.fn().mockReturnValue(departmentTree),
      checkMemberIdentity: vi.fn().mockResolvedValue(undefined),
      createDepartmentAssignment,
      createMemberCandidate,
      getState: vi.fn().mockReturnValue({
        departmentAssignments: [],
        departmentAssignmentListPageInfo: undefined,
        departmentMembers: [],
        departmentMemberListPageInfo: undefined,
        departmentTree,
        departments: [],
        membershipListPageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: 0, totalPages: 0 },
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

    render(<SdkworkI18nProvider locale="zh-CN"><SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} /></SdkworkI18nProvider>);

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "添加部门成员" }));

    // The picker starts empty for this organization, so "new member" is the way in.
    fireEvent.click(await screen.findByRole("button", { name: "新增成员" }));
    fireEvent.change(screen.getByLabelText(/显示名称/u), { target: { value: "张三" } });
    fireEvent.change(screen.getByLabelText(/用户名/u), { target: { value: "zhangsan" } });
    fireEvent.change(screen.getByLabelText(/初始密码/u), { target: { value: "Passw0rd!" } });
    fireEvent.change(screen.getByLabelText(/确认密码/u), { target: { value: "Passw0rd!" } });
    fireEvent.click(screen.getByRole("button", { name: "创建" }));

    await waitFor(() => expect(createMemberCandidate).toHaveBeenCalledTimes(1));
    expect(createMemberCandidate.mock.calls[0]).toEqual([
      "org-1",
      { displayName: "张三", initialPassword: "Passw0rd!", username: "zhangsan" },
    ]);

    // The created person is selected by the picker, so confirming assigns them.
    fireEvent.click(await screen.findByRole("button", { name: "添加所选成员（1）" }));

    await waitFor(() => expect(createDepartmentAssignment).toHaveBeenCalledTimes(1));
    expect(createDepartmentAssignment.mock.calls[0]?.[0]).toMatchObject({
      departmentId: "dept-product",
      organizationId: "org-1",
      organizationMembershipId: "mem-new",
      userId: "user-new",
    });
  });
  // The create action must not be offered without the grants it needs: an entry
  // point that always fails after collecting the form is worse than no entry
  // point, because the operator only learns about the missing grant at submit.
  it("hides the new-member action when the create grants are missing", async () => {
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
        departmentAssignmentListPageInfo: undefined,
        departmentMembers: [],
        departmentMemberListPageInfo: undefined,
        departmentTree,
        departments: [],
        membershipListPageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: 1, totalPages: 1 },
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentMembers: vi.fn().mockResolvedValue([]),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([
        { departments: [], displayName: "Alice", id: "mem-1", membershipId: "mem-1", userId: "user-1", username: "alice" },
      ]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationStructureWorkspace
          controller={controller as never}
          organizationId="org-1"
          permissions={{
            ...ALL_PERMISSIONS,
            // May read members and assign them, but may not create accounts.
            users: { create: false },
          }}
        />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("部门结构");
    fireEvent.click(screen.getByRole("button", { name: "添加部门成员" }));

    // Rows are still selectable, so adding existing members keeps working.
    expect(await screen.findByRole("checkbox", { name: /Alice/u })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "新增成员" })).toBeNull();
  });
});
