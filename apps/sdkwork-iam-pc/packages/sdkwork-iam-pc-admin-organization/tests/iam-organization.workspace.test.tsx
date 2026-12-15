import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { SdkworkIamOrganizationAdminWorkspace } from "../src";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";

function createController() {
  const organization = { id: "org-1", name: "Platform", organizationId: "org-1" };
  return {
    getState: () => ({ departments: [], departmentAssignments: [], departmentTree: [], memberships: [], organizations: [], positions: [], roleBindings: [], status: "idle", tree: [] }),
    listDepartments: vi.fn().mockResolvedValue([]),
    listMemberships: vi.fn().mockResolvedValue([]),
    listOrganizations: vi.fn().mockResolvedValue([organization]),
    listPositions: vi.fn().mockResolvedValue([]),
    listRoleBindings: vi.fn().mockResolvedValue([]),
    loadMoreOrganizations: vi.fn().mockResolvedValue([]),
    selectOrganization: vi.fn().mockResolvedValue(organization),
  };
}

async function openMoreActions(organizationName: string) {
  const { getByRole } = within(document.body);
  const trigger = getByRole("button", { name: `更多操作 · ${organizationName}`, hidden: true });
  fireEvent.pointerDown(trigger, { button: 0, pointerType: "mouse", ctrlKey: false });
  fireEvent.click(trigger);
  return screen.findByRole("menu", { name: `更多操作 · ${organizationName}`, hidden: true });
}

describe("organization administration workspace", () => {
  it("searches the server and does not expose or load unauthorized administration domains", async () => {
    const controller = createController();
    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationAdminWorkspace
          controller={controller as never}
          permissions={{
            departments: { create: false, delete: false, read: false, update: false },
            memberships: { create: false, read: false, update: false },
            organizations: { create: false, delete: false, update: false },
            positions: { read: false },
            roleBindings: { read: false },
            superAdmin: { createUser: false, read: false, update: false },
          }}
        />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("Platform");
    expect(screen.queryByRole("button", { name: "创建组织" })).toBeNull();
    expect(screen.queryByRole("button", { name: "编辑组织" })).toBeNull();
    expect(screen.queryByRole("button", { name: "删除" })).toBeNull();

    fireEvent.change(screen.getByRole("textbox", { name: "搜索组织" }), { target: { value: "Platform" } });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await waitFor(() => expect(controller.listOrganizations).toHaveBeenLastCalledWith({ q: "Platform", page: 1, page_size: 20 }));

    fireEvent.click(within(await openMoreActions("Platform")).getByText("查看详情"));
    await screen.findByText("正在管理 Platform");
    expect(controller.listDepartments).not.toHaveBeenCalled();
    expect(controller.listMemberships).not.toHaveBeenCalled();
    expect(controller.listPositions).not.toHaveBeenCalled();
    expect(controller.listRoleBindings).not.toHaveBeenCalled();
  });

  it("navigates to the organization structure page when a row is clicked instead of expanding details inline", async () => {
    const controller = createController();
    const onOpenStructure = vi.fn();
    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationAdminWorkspace
          controller={controller as never}
          onOpenStructure={onOpenStructure}
          permissions={{
            departments: { create: false, delete: false, read: true, update: false },
            memberships: { create: false, read: true, update: false },
            organizations: { create: false, delete: false, update: false },
            positions: { read: true },
            roleBindings: { read: true },
            superAdmin: { createUser: false, read: false, update: false },
          }}
        />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("Platform");
    fireEvent.click(screen.getByText("Platform"));

    expect(onOpenStructure).toHaveBeenCalledWith(expect.objectContaining({ organizationId: "org-1" }));
    expect(controller.selectOrganization).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "查看详情" })).toBeNull();
    expect(screen.queryByText("正在管理 Platform")).toBeNull();
  });

  it("opens the organization application management page from the row action", async () => {
    const controller = createController();
    const onOpenApplications = vi.fn();
    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationAdminWorkspace
          controller={controller as never}
          onOpenApplications={onOpenApplications}
          permissions={{
            departments: { create: false, delete: false, read: false, update: false },
            memberships: { create: false, read: false, update: false },
            organizations: { create: false, delete: false, update: false },
            positions: { read: false },
            roleBindings: { read: false },
            superAdmin: { createUser: false, read: false, update: false },
          }}
        />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("Platform");
    fireEvent.click(within(await openMoreActions("Platform")).getByText("应用管理"));

    expect(onOpenApplications).toHaveBeenCalledWith(expect.objectContaining({ organizationId: "org-1" }));
  });

  it("appends a host-injected row action without teaching IAM about the capability", async () => {
    const controller = createController();
    const onGrantSeatSubscription = vi.fn();
    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationAdminWorkspace
          controller={controller as never}
          permissions={{
            departments: { create: false, delete: false, read: false, update: false },
            memberships: { create: false, read: false, update: false },
            organizations: { create: false, delete: false, update: false },
            positions: { read: false },
            roleBindings: { read: false },
            superAdmin: { createUser: false, read: false, update: false },
          }}
          renderOrganizationRowActions={(organization) => (
            <button
              type="button"
              onClick={() => onGrantSeatSubscription(organization)}
            >
              开通席位订阅
            </button>
          )}
        />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("Platform");
    const menu = await openMoreActions("Platform");
    fireEvent.click(within(menu).getByText("开通席位订阅"));

    expect(onGrantSeatSubscription).toHaveBeenCalledWith(
      expect.objectContaining({ organizationId: "org-1", name: "Platform" }),
    );
  });

  it("opens the structure page from the explicit structure action when navigation is wired", async () => {
    const controller = createController();
    const onOpenStructure = vi.fn();
    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationAdminWorkspace
          controller={controller as never}
          onOpenStructure={onOpenStructure}
          permissions={{
            departments: { create: false, delete: false, read: true, update: false },
            memberships: { create: false, read: false, update: false },
            organizations: { create: false, delete: false, update: false },
            positions: { read: false },
            roleBindings: { read: false },
            superAdmin: { createUser: false, read: false, update: false },
          }}
        />
      </SdkworkI18nProvider>,
    );

    await screen.findByText("Platform");
    fireEvent.click(within(await openMoreActions("Platform")).getByText("组织结构"));

    expect(onOpenStructure).toHaveBeenCalledWith(expect.objectContaining({ organizationId: "org-1" }));
    expect(screen.queryByText("正在管理 Platform")).toBeNull();
  });

  it("keeps edit and status visible, and groups other actions when the row opens", async () => {
    const controller = createController();
    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationAdminWorkspace
          controller={controller as never}
          onOpenDetail={vi.fn()}
          onOpenApplications={vi.fn()}
          onOpenStructure={vi.fn()}
          permissions={{
            departments: { create: false, delete: false, read: false, update: false },
            memberships: { create: false, read: false, update: false },
            organizations: { create: false, delete: true, update: true },
            positions: { read: false },
            roleBindings: { read: false },
            superAdmin: { createUser: false, read: true, update: false },
          }}
        />
      </SdkworkI18nProvider>,
    );
    await screen.findByText("Platform");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(screen.queryByRole("menuitem")).toBeNull();
    expect(screen.getByRole("button", { name: "编辑组织 · Platform" })).toBeTruthy();
    expect(screen.getByRole("group", { name: "状态 · Platform" })).toBeTruthy();
    expect(within(screen.getByRole("group", { name: "状态 · Platform", hidden: true })).getAllByRole("button", { hidden: true })).toHaveLength(2);
    const trigger = screen.getByRole("button", { name: "更多操作 · Platform" });
    fireEvent.keyDown(trigger, { key: "Enter" });
    const menu = await screen.findByRole("menu", { name: "更多操作 · Platform" });
    const itemNames = within(menu).getAllByRole("menuitem").map((item) => item.textContent);
    expect(itemNames).toEqual(["组织管理", "应用管理", "组织结构", "超级管理员", "删除"]);
    expect(within(menu).getByRole("menuitem", { name: "超级管理员" }).hasAttribute("data-disabled")).toBe(true);
    fireEvent.keyDown(menu, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(trigger).toHaveFocus();
    expect(controller.selectOrganization).not.toHaveBeenCalled();
  });

  it("only exposes the permitted status transitions and updates the row from the server response", async () => {
    const controller = Object.assign(createController(), {
      updateOrganization: vi.fn().mockResolvedValue({ id: "org-1", name: "Platform", organizationId: "org-1", status: "disabled" }),
    });
    render(
      <SdkworkI18nProvider locale="zh-CN">
        <SdkworkIamOrganizationAdminWorkspace
          controller={controller as never}
          permissions={{
            departments: { create: false, delete: false, read: false, update: false },
            memberships: { create: false, read: false, update: false },
            organizations: { create: false, delete: false, update: true },
            positions: { read: false },
            roleBindings: { read: false },
            superAdmin: { createUser: false, read: false, update: false },
          }}
        />
      </SdkworkI18nProvider>,
    );
    await screen.findByText("Platform");
    const controls = screen.getByRole("group", { name: "状态 · Platform", hidden: true });
    const [active, disabled] = within(controls).getAllByRole("button", { hidden: true });
    expect(active).toBeDefined();
    expect(disabled).toBeDefined();
    if (!active || !disabled) throw new Error("Expected both organization status options");
    fireEvent.click(active);
    expect(controller.updateOrganization).not.toHaveBeenCalled();
    fireEvent.click(disabled);
    expect(controller.updateOrganization).toHaveBeenLastCalledWith("org-1", { status: "disabled" });
    await screen.findByText("组织已停用。");
    expect((active as HTMLButtonElement).disabled).toBe(true);
    expect((disabled as HTMLButtonElement).disabled).toBe(true);
    await waitFor(() => expect(disabled?.getAttribute("aria-pressed")).toBe("true"));
    fireEvent.click(disabled);
    expect(controller.updateOrganization).toHaveBeenCalledTimes(1);
    fireEvent.click(active);
    expect(controller.updateOrganization).toHaveBeenLastCalledWith("org-1", { status: "active" });
  });
});
