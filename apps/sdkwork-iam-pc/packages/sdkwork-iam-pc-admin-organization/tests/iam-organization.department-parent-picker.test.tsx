import { useState } from "react";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import {
  SdkworkIamDepartmentForm,
  SdkworkIamDepartmentParentPicker,
  type SdkworkIamDepartment,
  type SdkworkIamDepartmentDraft,
} from "../src";

const DEPARTMENTS: SdkworkIamDepartment[] = [
  { code: "rnd", departmentId: "dept-rnd", id: "dept-rnd", name: "研发中心", organizationId: "org-1" },
  {
    code: "platform",
    departmentId: "dept-platform",
    id: "dept-platform",
    name: "平台组",
    organizationId: "org-1",
    parentDepartmentId: "dept-rnd",
  },
];

const PICKER_COPY = {
  editLabelTemplate: "修改上级部门：{path}",
  emptyTitle: "没有匹配的部门",
  hint: "留在「组织根目录」表示创建为一级部门。",
  searchPlaceholder: "搜索部门名称或编码",
  title: "选择上级部门",
} as const;

const PENDING_NODE = { id: null, isRoot: false as const, name: "名称" };
const ROOT_NODE = { id: null, isRoot: true as const, name: "组织根目录" };

function CreateFormHarness() {
  const [draft, setDraft] = useState<SdkworkIamDepartmentDraft>({
    name: "新部门",
    organizationId: "org-1",
    parentDepartmentId: "",
  });
  return (
    <SdkworkIamDepartmentForm
      copy={{
        codeInvalid: "编码不合法。",
        codeLabel: "编码",
        codeRequired: "请输入部门编码。",
        nameLabel: "名称",
        nameRequired: "请输入部门名称。",
        parentPicker: PICKER_COPY,
        pathAriaLabel: "部门位置",
        pathRootLabel: "组织根目录",
      }}
      departments={DEPARTMENTS}
      draft={draft}
      mode="create"
      onDraftChange={setDraft}
      onParentChange={(parentDepartmentId) =>
        setDraft((current) => ({ ...current, parentDepartmentId }))}
    />
  );
}

function openPicker() {
  fireEvent.click(screen.getByRole("button", { name: "修改上级部门：组织根目录" }));
  return screen.getByRole("listbox", { name: "选择上级部门" });
}

describe("department parent picker", () => {
  it("picks the parent through the breadcrumb instead of a second field", () => {
    render(<CreateFormHarness />);

    // One control for one fact: the breadcrumb is the editor, and the previous
    // "上级部门" select is gone.
    expect(screen.queryByText("上级部门")).toBeNull();
    expect(screen.queryByText(/选择父部门即可创建为其下级/u)).toBeNull();

    const listbox = openPicker();
    expect(within(listbox).getAllByRole("option").map((option) => option.textContent)).toEqual([
      "组织根目录",
      "研发中心",
      "平台组",
    ]);
    expect(screen.getByText(/留在「组织根目录」表示创建为一级部门/u)).toBeTruthy();

    fireEvent.click(within(listbox).getByRole("option", { name: "平台组" }));

    // The chain above the fields now shows the chosen position, and the trigger
    // names it for assistive tech.
    // The chain starts at the outermost real department: the organization root
    // itself is not a department row and only appears for a top-level choice.
    expect(
      screen.getByRole("button", { name: "修改上级部门：研发中心 / 平台组" }),
    ).toBeTruthy();
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("filters by name or code and reports a term that matches nothing", () => {
    render(<CreateFormHarness />);
    const listbox = openPicker();
    const search = screen.getByRole("combobox", { name: "搜索部门名称或编码" });

    fireEvent.change(search, { target: { value: "platform" } });
    expect(within(listbox).getAllByRole("option").map((option) => option.textContent)).toEqual([
      "组织根目录",
      "平台组",
    ]);

    fireEvent.change(search, { target: { value: "研发" } });
    expect(within(listbox).getAllByRole("option").map((option) => option.textContent)).toEqual([
      "组织根目录",
      "研发中心",
    ]);

    fireEvent.change(search, { target: { value: "不存在" } });
    // The root choice always stays reachable: it is the "top-level department"
    // answer, not a department that could be searched away.
    expect(within(listbox).getAllByRole("option").map((option) => option.textContent)).toEqual([
      "组织根目录",
    ]);
    expect(screen.getByText("没有匹配的部门")).toBeTruthy();
  });

  it("moves the active option with the keyboard and commits on Enter", () => {
    render(<CreateFormHarness />);
    openPicker();
    const search = screen.getByRole("combobox", { name: "搜索部门名称或编码" });

    // The active option starts on the current choice (the organization root).
    fireEvent.keyDown(search, { key: "ArrowDown" });
    fireEvent.keyDown(search, { key: "ArrowDown" });
    fireEvent.keyDown(search, { key: "Enter" });

    expect(
      screen.getByRole("button", { name: "修改上级部门：研发中心 / 平台组" }),
    ).toBeTruthy();
  });

  it("keeps the breadcrumb read-only while editing", () => {
    render(
      <SdkworkIamDepartmentForm
        copy={{
          codeInvalid: "编码不合法。",
          codeLabel: "编码",
          codeRequired: "请输入部门编码。",
          nameLabel: "名称",
          nameRequired: "请输入部门名称。",
          pathAriaLabel: "部门位置",
          pathRootLabel: "组织根目录",
        }}
        departments={DEPARTMENTS}
        draft={{ name: "平台组", organizationId: "org-1", parentDepartmentId: "dept-rnd" }}
        editingDepartment={DEPARTMENTS[1]}
        mode="edit"
        onDraftChange={() => {}}
        onParentChange={() => {}}
      />,
    );

    // Moving a department is a tree action with its own confirmation; the edit
    // form states where it currently lives and offers no picker.
    expect(screen.getByLabelText("部门位置")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /修改上级部门/u })).toBeNull();
  });

  it("never offers the edited department or its descendants as a parent", () => {
    render(
      <SdkworkIamDepartmentParentPicker
        copy={PICKER_COPY}
        departments={DEPARTMENTS}
        excludedDepartmentId="dept-rnd"
        onChange={() => {}}
        pathNodes={[ROOT_NODE, PENDING_NODE]}
        rootLabel="组织根目录"
        value=""
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "修改上级部门：组织根目录" }));
    const listbox = screen.getByRole("listbox", { name: "选择上级部门" });

    expect(within(listbox).queryByRole("option", { name: "研发中心" })).toBeNull();
    // The subtree goes with it: nesting a department under its own descendant is
    // the same cycle under a different name.
    expect(within(listbox).queryByRole("option", { name: "平台组" })).toBeNull();
    expect(within(listbox).getAllByRole("option")).toHaveLength(1);
  });
});
