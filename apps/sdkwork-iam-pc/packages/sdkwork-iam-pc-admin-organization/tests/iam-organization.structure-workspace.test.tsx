import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { SdkworkIamOrganizationStructureWorkspace } from "../src";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";

describe("organization structure workspace", () => {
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
        departmentTree,
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentAssignments: vi.fn().mockResolvedValue([{
        assignmentId: "da-1",
        departmentId: "dept-product",
        displayName: "Alice",
        id: "da-1",
        isPrimary: true,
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
    await waitFor(() => expect(controller.listDepartmentAssignments).toHaveBeenCalledWith("dept-product", { page: 1, page_size: 20 }));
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
        departmentTree,
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentAssignments: vi.fn().mockResolvedValue([]),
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
        departmentTree: [],
        departments: [],
        memberships: [],
        organizations: [],
        positions: [],
        roleBindings: [],
        status: "idle",
        tree: [],
      }),
      listDepartmentAssignments: vi.fn().mockResolvedValue([]),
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
});
