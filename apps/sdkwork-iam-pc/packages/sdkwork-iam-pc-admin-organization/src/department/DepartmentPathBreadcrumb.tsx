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
  /**
   * Accessible name for the breadcrumb landmark.
   *
   * Only the `"landmark"` variant renders a landmark; the `"inline"` variant is
   * named by the control that wraps it.
   */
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
  /**
   * How the chain is wrapped.
   *
   * `"landmark"` (default) renders a labelled `<nav>` for a location that is
   * read, not activated. `"inline"` renders the same chain as plain spans, for
   * a caller that wraps it in its own control: a `<button>` may contain
   * phrasing content only, so it must not contain a `<nav>` landmark.
   */
  readonly variant?: "inline" | "landmark";
}

interface PathSegment {
  /** Stable key: ids repeat on synthetic nodes, so the index disambiguates. */
  key: string;
  /** Segments without a node are the leading glyph rather than a path level. */
  isNode: boolean;
  content: ReactNode;
}

/**
 * Renders a department ancestor chain as a breadcrumb.
 *
 * The chain describes where a new or edited department lands, so its default
 * form is plain text: a location is not a set of links, and the surrounding
 * dialog performs no navigation. The interactive use — clicking the path to
 * pick the parent department — belongs to `SdkworkIamDepartmentParentPicker`,
 * which wraps this chain in its own button.
 */
export function SdkworkIamDepartmentPathBreadcrumb({
  nodes,
  ariaLabel = "Department path",
  leadingIcon,
  maxVisible,
  className,
  variant = "landmark",
}: SdkworkIamDepartmentPathBreadcrumbProps) {
  const visible = useMemo(() => collapsePathNodes(nodes, maxVisible), [nodes, maxVisible]);
  const segments = useMemo(() => buildPathSegments(visible, leadingIcon), [visible, leadingIcon]);

  if (visible.length === 0) {
    return null;
  }

  if (variant === "inline") {
    return (
      <span
        className={["flex min-w-0 flex-wrap items-center gap-1.5 text-sm", className ?? ""]
          .filter(Boolean)
          .join(" ")}
        data-sdkwork-department-path=""
      >
        {segments.map((segment) => segment.content)}
      </span>
    );
  }

  return (
    <Breadcrumb aria-label={ariaLabel} className={className}>
      <BreadcrumbList data-sdkwork-department-path="">
        {segments.map((segment) => (
          <BreadcrumbItem
            className={segment.isNode ? "min-w-0" : "shrink-0"}
            key={segment.key}
          >
            {segment.content}
          </BreadcrumbItem>
        ))}
      </BreadcrumbList>
    </Breadcrumb>
  );
}

function buildPathSegments(
  nodes: readonly SdkworkIamDepartmentPathNode[],
  leadingIcon: ReactNode,
): readonly PathSegment[] {
  const segments: PathSegment[] = [
    {
      content: (
        <span
          className="inline-flex shrink-0 items-center text-[var(--sdk-color-text-muted)]"
          key="leading"
        >
          {leadingIcon ?? <House className="h-3.5 w-3.5" aria-hidden="true" />}
        </span>
      ),
      isNode: false,
      key: "leading",
    },
  ];

  nodes.forEach((node, index) => {
    const isLast = index === nodes.length - 1;
    const key = `${node.isRoot ? "root" : node.id ?? "synthetic"}:${index}`;
    segments.push({
      content: (
        <span
          className="flex min-w-0 items-center gap-1"
          data-sdkwork-department-path-node={node.isRoot ? "root" : "department"}
          key={key}
        >
          {index > 0 ? (
            <span aria-hidden="true" className="shrink-0 text-[var(--sdk-color-text-muted)]">
              /
            </span>
          ) : null}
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
      ),
      isNode: true,
      key,
    });
  });

  return segments;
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
