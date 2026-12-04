import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { SdkworkIamOrganizationAdminWorkspace, SdkworkIamOrganizationStructureWorkspace } from "../src";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";

const ALL_PERMISSIONS = {
  assignments: { create: true, delete: true, read: true, update: true },
  departments: { create: true, delete: true, update: true },
  memberships: { create: true, read: true },
  users: { create: true },
};

/**
 * Layout regression: the workspace root and every data table (main list and
 * detail tab tables) must fill the available viewport height via the flex
 * chain, and every list must render the shared page-number pagination bar.
 */
function createController() {
  const organization = { id: "org-1", name: "Platform", organizationId: "org-1" };
  return {
    getState: () => ({
      departments: [],
      departmentAssignments: [],
      departmentTree: [],
      departmentListPageInfo: { page: 1, pageSize: 20, totalItems: "0" },
      memberships: [],
      membershipListPageInfo: { page: 1, pageSize: 20, totalItems: "0" },
      organizationListPageInfo: { page: 1, pageSize: 20, totalItems: "1" },
      organizations: [],
      positionListPageInfo: { page: 1, pageSize: 20, totalItems: "0" },
      positions: [],
      roleBindingListPageInfo: { page: 1, pageSize: 20, totalItems: "0" },
      roleBindings: [],
      status: "idle",
      tree: [],
    }),
    buildDepartmentTree: (items: unknown[]) => items,
    listDepartments: vi.fn().mockResolvedValue([]),
    listMemberships: vi.fn().mockResolvedValue([]),
    listOrganizations: vi.fn().mockResolvedValue([organization]),
    listPositions: vi.fn().mockResolvedValue([]),
    listRoleBindings: vi.fn().mockResolvedValue([]),
    loadMoreOrganizations: vi.fn().mockResolvedValue([]),
    selectOrganization: vi.fn().mockResolvedValue(organization),
  };
}

describe("organization administration workspace layout", () => {
  it("fills the available height for the main table and the detail section tables", async () => {
    const controller = createController();
    const { container } = render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationAdminWorkspace
          controller={controller as never}
          permissions={{
            departments: { create: true, delete: true, read: true, update: true },
            memberships: { create: true, read: true, update: true },
            organizations: { create: true, delete: true, update: true },
            positions: { read: true },
            roleBindings: { read: true },
            superAdmin: { createUser: false, read: false, update: false },
          }}
        />
      </SdkworkI18nProvider>,
    );

    await waitFor(() => expect(screen.getByText("Platform")).toBeTruthy());

    // Root fills the host viewport.
    expect(container.querySelector(".flex.h-full.min-h-0.flex-col")).toBeTruthy();

    // Main table stretches; the surface fills the table root; the viewport scrolls.
    const mainTable = container.querySelector('[data-sdk-ui="data-table"]');
    expect(mainTable?.className).toContain("min-h-0 flex-1");
    const surface = container.querySelector('[data-slot="data-table-surface"]');
    expect(surface?.className).toContain("flex-1");
    const viewport = container.querySelector('[data-slot="table-viewport"]');
    expect(viewport?.className).toContain("min-h-0 flex-1");
    expect(viewport?.className).toContain("overflow-auto");

    // Page-number pagination bar renders for the main list.
    await waitFor(() => expect(screen.getByText("共 1 条")).toBeTruthy());
    expect(controller.listOrganizations).toHaveBeenCalledWith({ page: 1, page_size: 20 });

    // Selecting an organization switches the main table to natural height and
    // the detail section fills the remaining viewport height.
    fireEvent.click(screen.getByRole("button", { name: "查看详情" }));
    await waitFor(() => expect(screen.getByText("正在管理 Platform")).toBeTruthy());

    const detailSection = container.querySelector("section.flex.min-h-0.flex-1.flex-col");
    expect(detailSection).toBeTruthy();

    const tables = container.querySelectorAll('[data-sdk-ui="data-table"]');
    const detailTable = [...tables].find((table) => table.className.includes("min-h-0 flex-1"));
    expect(detailTable).toBeTruthy();
  });

  // Layout regression: the department tree panel is a full-height column. Its
  // header keeps its intrinsic height, the tree body absorbs the remaining
  // viewport height and scrolls inside the panel, and neither the panel nor the
  // tree may grow the page when the tree is deep or leave a gap when it is
  // shallow.
  it("makes the department tree panel fill the available height and scroll internally", async () => {
    const departmentTree = [
      { children: [], departmentId: "dept-product", depth: 0, id: "dept-product", name: "产品研发", organizationId: "org-1" },
      { children: [], departmentId: "dept-sales", depth: 0, id: "dept-sales", name: "销售", organizationId: "org-1" },
    ];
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
      listDepartmentMembers: vi.fn().mockResolvedValue([]),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    const { container } = render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("部门结构");

    // The panel is its own flex column instead of one tall scroll box.
    const aside = container.querySelector("aside");
    expect(aside?.className).toContain("flex");
    expect(aside?.className).toContain("min-h-0");
    expect(aside?.className).toContain("flex-col");
    expect(aside?.className).not.toContain("overflow-y-auto");

    // The header keeps its intrinsic height so the tree body owns the rest.
    const header = aside?.firstElementChild;
    expect(header?.className).toContain("shrink-0");

    // The tree root absorbs the remaining height and scrolls itself.
    const tree = aside?.querySelector('[data-sdk-ui="tree"]');
    expect(tree?.className).toContain("min-h-0");
    expect(tree?.className).toContain("flex-1");
    expect(tree?.className).toContain("overflow-y-auto");
  });

  // Layout/interaction regression: the per-department action icons are revealed
  // on hover or keyboard focus. Painting them permanently turns a department
  // list into a wall of controls. Hiding them must not remove them from the
  // accessibility tree or leave an invisible click target behind, so the same
  // element has to carry the focus-within reveal and the pointer-events gate.
  it("reveals the department row actions only on hover or focus", async () => {
    const departmentTree = [
      { children: [], departmentId: "dept-product", depth: 0, id: "dept-product", name: "产品研发", organizationId: "org-1" },
    ];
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
      listDepartmentMembers: vi.fn().mockResolvedValue([]),
      listDepartments: vi.fn().mockResolvedValue(departmentTree),
      listMemberships: vi.fn().mockResolvedValue([]),
      selectOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "SDKWork", organizationId: "org-1" }),
    };

    const { container } = render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationStructureWorkspace controller={controller as never} organizationId="org-1" permissions={ALL_PERMISSIONS} />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("部门结构");

    const actions = container.querySelector("[data-sdkwork-department-actions]");
    expect(actions).toBeTruthy();
    const className = actions?.className ?? "";

    // Hidden until the row is hovered…
    expect(className).toContain("opacity-0");
    expect(className).toContain("group-hover:opacity-100");
    // …but revealed when a child control takes keyboard focus.
    expect(className).toContain("focus-within:opacity-100");
    // …and an invisible row must not intercept clicks meant for the row itself.
    expect(className).toContain("pointer-events-none");
    expect(className).toContain("group-hover:pointer-events-auto");
    expect(className).toContain("focus-within:pointer-events-auto");

    // The actions stay queryable for assistive technology while visually hidden.
    expect(screen.getByRole("button", { name: "添加下级部门" })).toBeTruthy();
  });
});
