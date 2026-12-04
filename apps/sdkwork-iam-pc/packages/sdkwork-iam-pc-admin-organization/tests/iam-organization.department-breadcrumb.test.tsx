import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { SdkworkIamDepartmentPathBreadcrumb } from "../src";

describe("department path breadcrumb", () => {
  it("renders every node of the chain and marks the last as current", () => {
    const { container } = render(
      <SdkworkIamDepartmentPathBreadcrumb
        ariaLabel="部门位置"
        nodes={[
          { id: null, isRoot: true, name: "组织根目录" },
          { id: "dept-rnd", isRoot: false, name: "研发中心" },
          { id: "dept-platform", isRoot: false, name: "平台组" },
        ]}
      />,
    );

    expect(screen.getByLabelText("部门位置")).toBeTruthy();
    expect(screen.getByText("组织根目录")).toBeTruthy();
    expect(screen.getByText("研发中心")).toBeTruthy();
    const current = screen.getByText("平台组");
    expect(current.getAttribute("aria-current")).toBe("page");

    // The organization root is tagged so hosts and tests can distinguish the
    // synthetic node from a real department.
    const rootNode = container.querySelector('[data-sdkwork-department-path-node="root"]');
    expect(rootNode?.textContent).toContain("组织根目录");
    expect(container.querySelectorAll('[data-sdkwork-department-path-node="department"]')).toHaveLength(2);
  });

  it("collapses a deep chain while keeping the root and the current node visible", () => {
    render(
      <SdkworkIamDepartmentPathBreadcrumb
        nodes={[
          { id: null, isRoot: true, name: "组织根目录" },
          { id: "dept-a", isRoot: false, name: "一级" },
          { id: "dept-b", isRoot: false, name: "二级" },
          { id: "dept-c", isRoot: false, name: "三级" },
          { id: "dept-d", isRoot: false, name: "四级" },
        ]}
        maxVisible={3}
      />,
    );

    expect(screen.getByText("组织根目录")).toBeTruthy();
    expect(screen.getByText("四级")).toBeTruthy();
    // The middle is replaced by the ellipsis marker.
    expect(screen.getByText("…")).toBeTruthy();
    expect(screen.queryByText("二级")).toBeNull();
  });

  it("renders nothing for an empty chain", () => {
    const { container } = render(<SdkworkIamDepartmentPathBreadcrumb nodes={[]} />);
    expect(container.querySelector('[data-sdkwork-department-path]')).toBeNull();
  });
});
