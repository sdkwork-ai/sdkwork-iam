import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";

import { OrganizationSuperAdminDialog } from "../src/superAdmin/OrganizationSuperAdminDialog";
import type {
  SdkworkIamOrganizationSuperAdmin,
  SdkworkIamOrganizationSuperAdminCandidate,
  SdkworkIamOrganizationSuperAdminUserDraft,
} from "../src/types/organization-admin-types";
import type {
  SdkworkIamUserPickerPage,
  SdkworkIamUserPickerQuery,
  SdkworkIamUserPickerUser,
} from "@sdkwork/iam-pc-admin-core";

const ORGANIZATION_ID = "org-1";

const ALICE: SdkworkIamOrganizationSuperAdminCandidate = {
  displayName: "Alice Chen",
  email: "alice@example.com",
  id: "1001",
  status: "active",
  username: "alice",
};

const BOB: SdkworkIamOrganizationSuperAdminCandidate = {
  displayName: "Bob Li",
  email: "bob@example.com",
  id: "1002",
  status: "active",
  username: "bob",
};

const ASSIGNED_ALICE: SdkworkIamOrganizationSuperAdmin = {
  assigned: true,
  displayName: "Alice Chen",
  email: "alice@example.com",
  membershipKind: "owner",
  organizationId: ORGANIZATION_ID,
  userId: "1001",
  username: "alice",
};

function toPickerUser(candidate: SdkworkIamOrganizationSuperAdminCandidate): SdkworkIamUserPickerUser {
  return {
    displayName: candidate.displayName,
    email: candidate.email ?? undefined,
    id: candidate.id,
    phone: candidate.phone ?? undefined,
    status: candidate.status ?? undefined,
    username: candidate.username,
  };
}

function candidatePage(candidates: readonly SdkworkIamOrganizationSuperAdminCandidate[]): SdkworkIamUserPickerPage {
  return {
    items: candidates.map(toPickerUser),
    pageInfo: {
      mode: "offset",
      page: 1,
      pageSize: 20,
      totalItems: String(candidates.length),
      totalPages: 1,
    },
  };
}

type DialogProps = Parameters<typeof OrganizationSuperAdminDialog>[0];

/**
 * Renders the dialog with callable mocks kept separately, so a test can retarget
 * a callback after render without losing the mock typing through the props
 * spread.
 */
function renderDialog(
  overrides: Partial<DialogProps> = {},
) {
  const mocks = {
    onClose: vi.fn<() => void>(),
    onCreateCandidate: vi.fn<
      (draft: SdkworkIamOrganizationSuperAdminUserDraft) => Promise<SdkworkIamOrganizationSuperAdminCandidate>
    >(async () => ALICE),
    onLoadCandidates: vi.fn<
      (query: SdkworkIamUserPickerQuery) => Promise<SdkworkIamUserPickerPage>
    >(async () => candidatePage([ALICE, BOB])),
    onSave: vi.fn<(userId: string) => Promise<SdkworkIamOrganizationSuperAdmin>>(
      async () => ASSIGNED_ALICE,
    ),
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
    // The management dialog owns no inline picker; the change action opens it.
    expect(screen.getByRole("button", { name: "更换超级管理员" })).toBeTruthy();
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("opens a separate user selector for an unset organization and saves the picked user", async () => {
    const { mocks } = renderDialog({
      superAdmin: { assigned: false, organizationId: ORGANIZATION_ID },
    });

    expect(await screen.findByText(/该组织尚未设置超级管理员/u)).toBeTruthy();
    const selectButton = screen.getByRole("button", { name: "选择用户" });

    fireEvent.click(selectButton);

    expect(await screen.findByText("选择超级管理员")).toBeTruthy();
    await waitFor(() =>
      expect(mocks.onLoadCandidates).toHaveBeenCalledWith({ page: 1, pageSize: 20, q: "" }),
    );
    const alice = await screen.findByRole("radio", { name: /Alice Chen/u });
    fireEvent.click(alice);
    expect(alice.getAttribute("aria-checked")).toBe("true");

    const save = screen.getByRole("button", { name: "保存设置" });
    expect((save as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(save);

    await waitFor(() => expect(mocks.onSave).toHaveBeenCalledWith("1001"));
    await waitFor(() => expect(screen.queryByText("选择超级管理员")).toBeNull());
    // The management dialog stays open and reports the resulting owner.
    expect(await screen.findByText(/已将 Alice Chen（alice）设为该组织的超级管理员/u)).toBeTruthy();
    expect(mocks.onClose).not.toHaveBeenCalled();
  });

  it("marks the current super administrator unavailable when replacing the owner", async () => {
    const { mocks } = renderDialog({
      superAdmin: ASSIGNED_ALICE,
      onLoadCandidates: async () => candidatePage([ALICE, BOB]),
    });

    expect(await screen.findByText("Alice Chen")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "更换超级管理员" }));

    const current = await screen.findByRole("radio", { name: /Alice Chen.*当前超级管理员/u });
    expect(current.getAttribute("aria-disabled")).toBe("true");
    expect(current.getAttribute("aria-checked")).toBe("false");

    const bob = screen.getByRole("radio", { name: /Bob Li/u });
    fireEvent.click(bob);
    fireEvent.click(screen.getByRole("button", { name: "保存设置" }));

    await waitFor(() => expect(mocks.onSave).toHaveBeenCalledWith("1002"));
  });

  it("creates the not-yet-registered person in a nested user modal, then saves the selection", async () => {
    const { mocks } = renderDialog({
      onLoadCandidates: async () => candidatePage([]),
    });
    mocks.onCreateCandidate.mockResolvedValue({
      displayName: "Carol Wang",
      email: "carol@example.com",
      id: "1003",
      status: "active",
      username: "carol",
    });
    mocks.onSave.mockResolvedValue({
      assigned: true,
      displayName: "Carol Wang",
      email: "carol@example.com",
      membershipKind: "owner",
      organizationId: ORGANIZATION_ID,
      userId: "1003",
      username: "carol",
    });

    fireEvent.click(await screen.findByRole("button", { name: "选择用户" }));
    await screen.findByText("选择超级管理员");
    fireEvent.click(await screen.findByRole("button", { name: "新建用户" }));

    expect(await screen.findByRole("heading", { name: "新建用户" })).toBeTruthy();
    fireEvent.change(screen.getByLabelText(/显示名称/u), { target: { value: "Carol Wang" } });
    fireEvent.change(screen.getByLabelText(/用户名/u), { target: { value: "carol" } });
    fireEvent.change(screen.getByLabelText(/邮箱/u), { target: { value: "carol@example.com" } });

    fireEvent.click(screen.getByRole("button", { name: "创建并选中" }));

    await waitFor(() =>
      expect(mocks.onCreateCandidate).toHaveBeenCalledWith(expect.objectContaining({
        displayName: "Carol Wang",
        email: "carol@example.com",
        username: "carol",
      })),
    );
    // Creation selects the new user in the picker; the operator still saves.
    expect(mocks.onSave).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByRole("heading", { name: "新建用户" })).toBeNull());
    const carol = await screen.findByRole("radio", { name: /Carol Wang/u });
    expect(carol.getAttribute("aria-checked")).toBe("true");

    fireEvent.click(screen.getByRole("button", { name: "保存设置" }));
    await waitFor(() => expect(mocks.onSave).toHaveBeenCalledWith("1003"));
  });

  it("hides the create path when the host session cannot create users", async () => {
    renderDialog({
      createUserAllowed: false,
      onLoadCandidates: async () => candidatePage([]),
    });

    fireEvent.click(await screen.findByRole("button", { name: "选择用户" }));
    await screen.findByText("选择超级管理员");
    expect(await screen.findByText("暂无用户")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "新建用户" })).toBeNull();
  });

  it("keeps the selector open and localizes failures when saving is rejected", async () => {
    const { mocks } = renderDialog({
      superAdmin: { assigned: false, organizationId: ORGANIZATION_ID },
    });
    mocks.onSave.mockRejectedValue(new Error("An internal error occurred"));

    fireEvent.click(await screen.findByRole("button", { name: "选择用户" }));
    fireEvent.click(await screen.findByRole("radio", { name: /Alice Chen/u }));
    fireEvent.click(screen.getByRole("button", { name: "保存设置" }));

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("超级管理员设置失败，请重试。");
    expect(screen.getByText("选择超级管理员")).toBeTruthy();
    expect(mocks.onClose).not.toHaveBeenCalled();
  });

  it("explains an inactive selected user with localized copy", async () => {
    const { mocks } = renderDialog({
      superAdmin: { assigned: false, organizationId: ORGANIZATION_ID },
    });
    mocks.onSave.mockRejectedValue(
      new Error("the selected user is not an active user of this tenant"),
    );

    fireEvent.click(await screen.findByRole("button", { name: "选择用户" }));
    fireEvent.click(await screen.findByRole("radio", { name: /Alice Chen/u }));
    fireEvent.click(screen.getByRole("button", { name: "保存设置" }));

    expect(await screen.findByText(/所选用户不是当前租户的有效用户/u)).toBeTruthy();
  });

  it("shows loading and a retryable load error for the current owner read", async () => {
    const onRetryLoad = vi.fn();
    const { view } = renderDialog({
      loading: true,
      onRetryLoad,
    });
    expect(screen.getByText("正在读取当前超级管理员…")).toBeTruthy();

    view.rerender(
      <SdkworkI18nProvider locale="zh-CN">
        <OrganizationSuperAdminDialog
          createUserAllowed
          loadError="超级管理员信息加载失败，请重试。"
          onClose={vi.fn()}
          onCreateCandidate={vi.fn()}
          onLoadCandidates={vi.fn().mockResolvedValue(candidatePage([]))}
          onRetryLoad={onRetryLoad}
          onSave={vi.fn()}
          open
          organizationId={ORGANIZATION_ID}
          organizationName="Acme Group"
        />
      </SdkworkI18nProvider>,
    );

    expect(screen.getByText("超级管理员信息加载失败，请重试。")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(onRetryLoad).toHaveBeenCalledTimes(1);
  });

  it("searches candidates server-side through the picker", async () => {
    const { mocks } = renderDialog({
      superAdmin: { assigned: false, organizationId: ORGANIZATION_ID },
    });

    fireEvent.click(await screen.findByRole("button", { name: "选择用户" }));
    await waitFor(() =>
      expect(mocks.onLoadCandidates).toHaveBeenCalledWith({ page: 1, pageSize: 20, q: "" }),
    );
    const search = screen.getByLabelText("搜索用户");
    fireEvent.change(search, { target: { value: "bob" } });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));

    await waitFor(() =>
      expect(mocks.onLoadCandidates).toHaveBeenLastCalledWith({ page: 1, pageSize: 20, q: "bob" }),
    );
  });

  it("changes certification directly for the current super administrator", async () => {
    const onCertificationChange = vi.fn().mockResolvedValue({
      assigned: true, certified: true, organizationId: ORGANIZATION_ID, userId: "1001",
    });
    renderDialog({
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
    expect(await screen.findByText("已认证")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "取消认证" }));
    await waitFor(() => expect(onCertificationChange).toHaveBeenLastCalledWith(false));
  });

  it("requires a super administrator before enabling certification", () => {
    renderDialog({
      onCertificationChange: vi.fn(),
      superAdmin: { assigned: false, certified: false, organizationId: ORGANIZATION_ID },
    });
    expect(screen.getByText("请先设置超级管理员，再进行认证。")).toBeTruthy();
    expect((screen.getByRole("button", { name: "直接认证" }) as HTMLButtonElement).disabled).toBe(true);
  });
});
