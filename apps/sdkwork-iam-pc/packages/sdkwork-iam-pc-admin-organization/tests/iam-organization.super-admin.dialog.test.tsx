import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";

import { OrganizationSuperAdminDialog } from "../src/superAdmin/OrganizationSuperAdminDialog";
import type {
  SdkworkIamOrganizationSuperAdmin,
  SdkworkIamOrganizationSuperAdminCandidate,
  SdkworkIamOrganizationSuperAdminUserDraft,
} from "../src/types/organization-admin-types";

const ORGANIZATION_ID = "org-1";

const ALICE: SdkworkIamOrganizationSuperAdminCandidate = {
  displayName: "Alice Chen",
  email: "alice@example.com",
  id: "1001",
  status: "active",
  username: "alice",
};

const ASSIGNED_ALICE: SdkworkIamOrganizationSuperAdmin = {
  assigned: true,
  displayName: "Alice Chen",
  membershipKind: "owner",
  organizationId: ORGANIZATION_ID,
  userId: "1001",
  username: "alice",
};

type DialogProps = Parameters<typeof OrganizationSuperAdminDialog>[0];

/**
 * Renders the dialog with callable mocks kept separately, so a test can retarget
 * a callback after render without losing the mock typing through the props
 * spread.
 */
function renderDialog(
  overrides: Partial<Omit<DialogProps, "onClose" | "onCreateCandidate" | "onSave" | "onSearchCandidates">> = {},
) {
  const mocks = {
    onClose: vi.fn<() => void>(),
    onCreateCandidate: vi.fn<
      (draft: SdkworkIamOrganizationSuperAdminUserDraft) => Promise<SdkworkIamOrganizationSuperAdminCandidate>
    >(async () => ALICE),
    onSave: vi.fn<(userId: string) => Promise<SdkworkIamOrganizationSuperAdmin>>(
      async () => ASSIGNED_ALICE,
    ),
    onSearchCandidates: vi.fn<
      (query: string) => Promise<readonly SdkworkIamOrganizationSuperAdminCandidate[]>
    >(async () => [ALICE]),
  };
  const view = render(
    <SdkworkI18nProvider locale="zh-CN">
      <OrganizationSuperAdminDialog
        createUserAllowed
        open
        organizationId={ORGANIZATION_ID}
        organizationName="Acme Group"
        {...mocks}
        {...overrides}
      />
    </SdkworkI18nProvider>,
  );
  return { mocks, view };
}

describe("organization super administrator dialog", () => {
  it("explains the enterprise-sign-in consequence and the replacement rule", async () => {
    renderDialog({
      superAdmin: {
        assigned: true,
        displayName: "Old Owner",
        email: "old@example.com",
        membershipId: "iamom-old",
        membershipKind: "owner",
        organizationId: ORGANIZATION_ID,
        userId: "1000",
        username: "old",
      },
    });

    expect(await screen.findByText("设置超级管理员")).toBeTruthy();
    expect(screen.getByText(/为“Acme Group”指定一名超级管理员/u)).toBeTruthy();
    expect(screen.getByText("当前超级管理员")).toBeTruthy();
    expect(screen.getByText("Old Owner")).toBeTruthy();
    // The demotion consequence is stated before the operator commits.
    expect(screen.getByText(/原超级管理员将降级为组织管理员/u)).toBeTruthy();
  });

  it("lists candidates from the server and appoints the selected one", async () => {
    const { mocks } = renderDialog();

    await waitFor(() => expect(mocks.onSearchCandidates).toHaveBeenCalledWith(""));
    const option = await screen.findByRole("option", { name: /Alice Chen/u });
    fireEvent.click(option);
    expect(option.getAttribute("aria-selected")).toBe("true");

    fireEvent.click(screen.getByRole("button", { name: "设为超级管理员" }));

    await waitFor(() => expect(mocks.onSave).toHaveBeenCalledWith("1001"));
    await waitFor(() => expect(mocks.onClose).toHaveBeenCalled());
  });

  it("tells the operator when the organization has no super administrator yet", async () => {
    renderDialog({
      superAdmin: { assigned: false, organizationId: ORGANIZATION_ID },
    });

    expect(await screen.findByText(/该组织尚未设置超级管理员/u)).toBeTruthy();
    expect(screen.queryByText("当前超级管理员")).toBeNull();
  });

  it("creates the not-yet-registered person, then hands confirmation to the operator", async () => {
    const { mocks } = renderDialog();
    mocks.onCreateCandidate.mockResolvedValue({
      displayName: "Carol Wang",
      email: "carol@example.com",
      id: "1003",
      status: "active",
      username: "carol",
    });
    // A search that finds nobody is the moment the operator learns the person is
    // not registered, so the create affordance sits in that empty state.
    mocks.onSearchCandidates.mockResolvedValue([]);

    fireEvent.click(await screen.findByRole("button", { name: "新建用户并设为超级管理员" }));

    fireEvent.change(screen.getByLabelText("用户名"), { target: { value: "carol" } });
    fireEvent.change(screen.getByLabelText("显示名称"), { target: { value: "Carol Wang" } });
    fireEvent.change(screen.getByLabelText("邮箱"), { target: { value: "carol@example.com" } });

    fireEvent.click(screen.getByRole("button", { name: "创建用户并选中" }));

    await waitFor(() =>
      expect(mocks.onCreateCandidate).toHaveBeenCalledWith({
        displayName: "Carol Wang",
        email: "carol@example.com",
        initialPassword: undefined,
        phone: undefined,
        username: "carol",
      }),
    );

    // Creation selects the new account but does not appoint it: the operator
    // still confirms the handover on the select path.
    await screen.findByText(/已创建用户“Carol Wang”/u);
    expect(mocks.onSave).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "设为超级管理员" }));
    await waitFor(() => expect(mocks.onSave).toHaveBeenCalledWith("1003"));
  });

  it("blocks an invalid new user before calling the create operation", async () => {
    const { mocks } = renderDialog();
    mocks.onSearchCandidates.mockResolvedValue([]);

    fireEvent.click(await screen.findByRole("button", { name: "新建用户并设为超级管理员" }));
    fireEvent.change(screen.getByLabelText("用户名"), { target: { value: "-invalid handle" } });
    fireEvent.click(screen.getByRole("button", { name: "创建用户并选中" }));

    expect(await screen.findByText(/用户名需以字母或数字开头/u)).toBeTruthy();
    expect(mocks.onCreateCandidate).not.toHaveBeenCalled();
  });

  it("hides the create path when the host session cannot create users", async () => {
    const { mocks } = renderDialog({ createUserAllowed: false });
    mocks.onSearchCandidates.mockResolvedValue([]);

    expect(await screen.findByText("没有找到匹配的用户。")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "新建用户并设为超级管理员" })).toBeNull();
    expect(screen.queryByRole("option", { name: "新建用户" })).toBeNull();
  });

  it("keeps the dialog open and reports the failure when the handover is rejected", async () => {
    const { mocks } = renderDialog();
    mocks.onSave.mockRejectedValue(new Error("the selected user is not an active user of this tenant"));

    const option = await screen.findByRole("option", { name: /Alice Chen/u });
    fireEvent.click(option);
    fireEvent.click(screen.getByRole("button", { name: "设为超级管理员" }));

    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByText(/not an active user of this tenant/u)).toBeTruthy();
    expect(mocks.onClose).not.toHaveBeenCalled();
  });

  it("disables the primary action when the current super administrator is reselected", async () => {
    renderDialog({
      superAdmin: {
        assigned: true,
        displayName: "Alice Chen",
        membershipId: "iamom-1",
        membershipKind: "owner",
        organizationId: ORGANIZATION_ID,
        userId: "1001",
        username: "alice",
      },
    });

    await screen.findByRole("option", { name: /Alice Chen/u });
    const submit = screen.getByRole("button", { name: "已是超级管理员" });
    expect(submit).toBeTruthy();
    expect((submit as HTMLButtonElement).disabled).toBe(true);
  });

  it("labels the candidate list for assistive technology", async () => {
    renderDialog();
    const listbox = await screen.findByRole("listbox", { name: "可选用户" });
    // The listbox renders before the debounced server search answers, so the
    // assertion waits for the options instead of sampling the empty frame.
    await waitFor(() => expect(within(listbox).getAllByRole("option")).toHaveLength(1));
  });

  it("changes certification directly for the current super administrator", async () => {
    const onCertificationChange = vi.fn().mockResolvedValue({
      assigned: true, certified: true, organizationId: ORGANIZATION_ID, userId: "1001",
    });
    const { view } = renderDialog({
      onCertificationChange,
      superAdmin: {
        assigned: true, certified: false, displayName: "Alice Chen", organizationId: ORGANIZATION_ID, userId: "1001",
      },
    });
    expect(screen.getByText("未认证")).toBeTruthy();
    expect(screen.getByText(/仅对企业控制台授予有范围约束的角色/u)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "直接认证" }));
    await waitFor(() => expect(onCertificationChange).toHaveBeenCalledWith(true));
    expect(onCertificationChange).toHaveBeenCalledTimes(1);
    view.rerender(
      <SdkworkI18nProvider locale="zh-CN">
        <OrganizationSuperAdminDialog
          createUserAllowed={true} onClose={vi.fn()} onCreateCandidate={vi.fn()}
          onSave={vi.fn()} onSearchCandidates={vi.fn().mockResolvedValue([])}
          onCertificationChange={onCertificationChange}
          open organizationId={ORGANIZATION_ID} organizationName="Acme Group"
          superAdmin={{ assigned: true, certified: true, organizationId: ORGANIZATION_ID, userId: "1001" }}
        />
      </SdkworkI18nProvider>,
    );
    expect(screen.getByText("已认证")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "取消认证" }));
    await waitFor(() => expect(onCertificationChange).toHaveBeenLastCalledWith(false));
  });

  it("requires a super administrator before enabling certification", () => {
    renderDialog({ onCertificationChange: vi.fn(), superAdmin: { assigned: false, certified: false, organizationId: ORGANIZATION_ID } });
    expect(screen.getByText("请先设置超级管理员，再进行认证。")).toBeTruthy();
    expect((screen.getByRole("button", { name: "直接认证" }) as HTMLButtonElement).disabled).toBe(true);
  });
});
