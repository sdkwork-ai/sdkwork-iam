import { fireEvent, render, screen, waitFor } from "@testing-library/react";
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

    fireEvent.click(screen.getByRole("button", { name: "查看详情" }));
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
    fireEvent.click(screen.getByRole("button", { name: "应用管理" }));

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
    fireEvent.click(screen.getByRole("button", { name: "开通席位订阅" }));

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
    fireEvent.click(screen.getByRole("button", { name: "组织结构" }));

    expect(onOpenStructure).toHaveBeenCalledWith(expect.objectContaining({ organizationId: "org-1" }));
    expect(screen.queryByText("正在管理 Platform")).toBeNull();
  });
});
