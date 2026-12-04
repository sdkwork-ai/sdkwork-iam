import type { ReactNode } from "react";
import { useMemo } from "react";
import { FolderTree, House } from "lucide-react";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbList,
} from "@sdkwork/ui-pc-react";

import type { SdkworkIamDepartmentPathNode } from "./department-path";

export interface SdkworkIamDepartmentPathBreadcrumbProps {
  /**
   * Nodes ordered from the organization root down to the innermost node.
   *
   * Build this with `resolveSdkworkIamDepartmentPath`,
   * `resolveSdkworkIamDepartmentCreatePath`, or
   * `resolveSdkworkIamDepartmentEditPath` so every caller resolves the chain the
   * same way.
   */
  readonly nodes: readonly SdkworkIamDepartmentPathNode[];
  /** Accessible name for the breadcrumb landmark. */
  readonly ariaLabel?: string;
  /** Rendered before the chain; defaults to a home glyph. */
  readonly leadingIcon?: ReactNode;
  /**
   * Collapse the middle of a deep chain into an ellipsis.
   *
   * The tail (the node the operator is acting on) always stays visible, because
   * that is the fact the breadcrumb exists to communicate.
   */
  readonly maxVisible?: number;
  readonly className?: string;
}

/**
 * Renders a department ancestor chain as a breadcrumb.
 *
 * Every node is plain text. These nodes describe where a new or edited
 * department will land, so making them interactive would promise navigation the
 * surrounding drawer does not perform.
 */
export function SdkworkIamDepartmentPathBreadcrumb({
  nodes,
  ariaLabel = "Department path",
  leadingIcon,
  maxVisible,
  className,
}: SdkworkIamDepartmentPathBreadcrumbProps) {
  const visible = useMemo(() => collapsePathNodes(nodes, maxVisible), [nodes, maxVisible]);

  if (visible.length === 0) {
    return null;
  }

  return (
    <Breadcrumb aria-label={ariaLabel} className={className}>
      <BreadcrumbList data-sdkwork-department-path="">
        <BreadcrumbItem className="shrink-0 text-[var(--sdk-color-text-muted)]">
          {leadingIcon ?? <House className="h-3.5 w-3.5" aria-hidden="true" />}
        </BreadcrumbItem>
        {visible.map((node, index) => {
          const isLast = index === visible.length - 1;
          return (
            <BreadcrumbItem
              className="min-w-0"
              data-sdkwork-department-path-node={node.isRoot ? "root" : "department"}
              key={nodeKey(node, index)}
            >
              {index > 0 ? (
                <span aria-hidden="true" className="shrink-0 text-[var(--sdk-color-text-muted)]">
                  /
                </span>
              ) : null}
              <span className="flex min-w-0 items-center gap-1">
                {node.isRoot ? (
                  <FolderTree
                    aria-hidden="true"
                    className="h-3.5 w-3.5 shrink-0 text-[var(--sdk-color-text-muted)]"
                  />
                ) : null}
                <span
                  aria-current={isLast ? "page" : undefined}
                  className={
                    isLast
                      ? "truncate font-medium text-[var(--sdk-color-text-primary)]"
                      : "truncate text-[var(--sdk-color-text-secondary)]"
                  }
                  title={node.name}
                >
                  {node.name}
                </span>
              </span>
            </BreadcrumbItem>
          );
        })}
      </BreadcrumbList>
    </Breadcrumb>
  );
}

/** Stable key for a path node: ids repeat on synthetic nodes, so the index disambiguates. */
function nodeKey(node: SdkworkIamDepartmentPathNode, index: number): string {
  return `${node.isRoot ? "root" : node.id ?? "synthetic"}:${index}`;
}

/** The marker that replaces a collapsed run of middle nodes. */
const ELLIPSIS_NODE: SdkworkIamDepartmentPathNode = {
  id: null,
  isRoot: false,
  name: "…",
};

function collapsePathNodes(
  nodes: readonly SdkworkIamDepartmentPathNode[],
  maxVisible: number | undefined,
): readonly SdkworkIamDepartmentPathNode[] {
  if (!maxVisible || maxVisible < 3 || nodes.length <= maxVisible) {
    return nodes;
  }
  // Keep the head (root context) and the tail (current position), replacing the
  // middle with one ellipsis: with maxVisible = 3 that is "root … current".
  const headCount = 1;
  const tailCount = Math.max(1, maxVisible - headCount - 1);
  return [
    ...nodes.slice(0, headCount),
    ELLIPSIS_NODE,
    ...nodes.slice(nodes.length - tailCount),
  ];
}
