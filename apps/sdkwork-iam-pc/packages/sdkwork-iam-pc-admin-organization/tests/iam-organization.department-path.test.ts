import { describe, expect, it } from "vitest";

import {
  resolveSdkworkIamDepartmentCreatePath,
  resolveSdkworkIamDepartmentEditPath,
  resolveSdkworkIamDepartmentPath,
} from "../src";

/**
 * `resolveSdkworkIamDepartmentPath` is the single place that turns a department
 * list plus a target id into the ancestor chain every department form renders.
 * Walking `parentDepartmentId` (not a server `path` string) is what keeps the
 * breadcrumb correct for a department fetched through a filtered page.
 */
const departments = [
  { departmentId: "dept-root", id: "dept-root", name: "总部", organizationId: "org-1" },
  { departmentId: "dept-rnd", id: "dept-rnd", name: "研发中心", organizationId: "org-1", parentDepartmentId: "dept-root" },
  { departmentId: "dept-platform", id: "dept-platform", name: "平台组", organizationId: "org-1", parentDepartmentId: "dept-rnd" },
];

describe("department path resolution", () => {
  it("resolves the ancestor chain root first and the department last", () => {
    expect(resolveSdkworkIamDepartmentPath(departments, "dept-platform")).toEqual({
      depth: 3,
      nodes: [
        { id: "dept-root", isRoot: false, name: "总部" },
        { id: "dept-rnd", isRoot: false, name: "研发中心" },
        { id: "dept-platform", isRoot: false, name: "平台组" },
      ],
    });
  });

  it("returns a single node for a top-level department", () => {
    expect(resolveSdkworkIamDepartmentPath(departments, "dept-root")).toEqual({
      depth: 1,
      nodes: [{ id: "dept-root", isRoot: false, name: "总部" }],
    });
  });

  it("resolves nothing for an empty or unknown department id", () => {
    expect(resolveSdkworkIamDepartmentPath(departments, undefined)).toBeUndefined();
    expect(resolveSdkworkIamDepartmentPath(departments, "")).toBeUndefined();
    expect(resolveSdkworkIamDepartmentPath(departments, "dept-missing")).toBeUndefined();
  });

  // A parent filtered out of the list must terminate the chain instead of
  // being skipped, otherwise the breadcrumb would claim a shallower position
  // than the department actually has.
  it("stops at a parent that is absent from the known departments", () => {
    const orphaned = [
      { departmentId: "dept-orphan", id: "dept-orphan", name: "孤立部门", organizationId: "org-1", parentDepartmentId: "dept-unknown" },
    ];
    expect(resolveSdkworkIamDepartmentPath(orphaned, "dept-orphan")).toEqual({
      depth: 1,
      nodes: [{ id: "dept-orphan", isRoot: false, name: "孤立部门" }],
    });
  });

  // Corrupt data must not hang the page: a parent cycle stops the walk.
  it("survives a parent reference cycle", () => {
    const cyclic = [
      { departmentId: "dept-a", id: "dept-a", name: "A", organizationId: "org-1", parentDepartmentId: "dept-b" },
      { departmentId: "dept-b", id: "dept-b", name: "B", organizationId: "org-1", parentDepartmentId: "dept-a" },
    ];
    const path = resolveSdkworkIamDepartmentPath(cyclic, "dept-a");
    expect(path?.nodes.map((node) => node.id)).toEqual(["dept-b", "dept-a"]);
  });

  it("treats a self-referencing parent as a root department", () => {
    const selfParented = [
      { departmentId: "dept-self", id: "dept-self", name: "自引用", organizationId: "org-1", parentDepartmentId: "dept-self" },
    ];
    expect(resolveSdkworkIamDepartmentPath(selfParented, "dept-self")).toEqual({
      depth: 1,
      nodes: [{ id: "dept-self", isRoot: false, name: "自引用" }],
    });
  });

  it("falls back to code then id when a department has no name", () => {
    const unnamed = [{ code: "PLATFORM", departmentId: "dept-code", id: "dept-code", name: "", organizationId: "org-1" }];
    expect(resolveSdkworkIamDepartmentPath(unnamed, "dept-code")?.nodes[0]?.name).toBe("PLATFORM");
  });
});

describe("department form path", () => {
  it("renders the organization root plus the pending node when creating a top-level department", () => {
    expect(
      resolveSdkworkIamDepartmentCreatePath(departments, "", "组织根目录", "新部门"),
    ).toEqual([
      { id: null, isRoot: true, name: "组织根目录" },
      { id: null, isRoot: false, name: "新部门" },
    ]);
  });

  it("appends the pending node to the selected parent chain", () => {
    expect(
      resolveSdkworkIamDepartmentCreatePath(departments, "dept-rnd", "组织根目录", "新部门"),
    ).toEqual([
      { id: "dept-root", isRoot: false, name: "总部" },
      { id: "dept-rnd", isRoot: false, name: "研发中心" },
      { id: null, isRoot: false, name: "新部门" },
    ]);
  });

  // A stale parent id (the department was deleted in another tab) must not
  // produce an empty breadcrumb: the form still shows the organization root so
  // the operator can see where the department will land.
  it("falls back to the organization root when the parent id is unknown", () => {
    expect(
      resolveSdkworkIamDepartmentCreatePath(departments, "dept-deleted", "组织根目录", "新部门"),
    ).toEqual([
      { id: null, isRoot: true, name: "组织根目录" },
      { id: null, isRoot: false, name: "新部门" },
    ]);
  });

  it("shows the full chain of the department being edited", () => {
    expect(
      resolveSdkworkIamDepartmentEditPath(departments, departments[2], "组织根目录"),
    ).toEqual([
      { id: "dept-root", isRoot: false, name: "总部" },
      { id: "dept-rnd", isRoot: false, name: "研发中心" },
      { id: "dept-platform", isRoot: false, name: "平台组" },
    ]);
  });
});
