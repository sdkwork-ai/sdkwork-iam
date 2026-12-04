import type { SdkworkIamDepartment } from "../types/organization-admin-types";

/**
 * One resolved node of a department ancestor chain.
 *
 * `id` is `null` only for the synthetic organization-root node, which has no
 * department row behind it. Callers use that marker to render "organization
 * root" without inventing a fake department id that could collide with a real
 * `departmentId`.
 */
export interface SdkworkIamDepartmentPathNode {
  readonly code?: string;
  readonly id: string | null;
  readonly name: string;
  readonly isRoot: boolean;
}

/**
 * A department plus its ancestor chain, ordered from the organization root down
 * to the department itself.
 */
export interface SdkworkIamDepartmentPath {
  readonly depth: number;
  readonly nodes: readonly SdkworkIamDepartmentPathNode[];
}

/** Upper bound on ancestor hops, so a corrupted `parentDepartmentId` cycle cannot hang the page. */
const MAX_PATH_DEPTH = 64;

interface DepartmentLookup {
  readonly byId: ReadonlyMap<string, SdkworkIamDepartment>;
}

function buildLookup(departments: readonly SdkworkIamDepartment[]): DepartmentLookup {
  const byId = new Map<string, SdkworkIamDepartment>();
  for (const department of departments) {
    if (department.departmentId) {
      byId.set(department.departmentId, department);
    }
  }
  return { byId };
}

function parentOf(
  lookup: DepartmentLookup,
  department: SdkworkIamDepartment,
): SdkworkIamDepartment | undefined {
  const parentId = department.parentDepartmentId;
  if (!parentId) {
    return undefined;
  }
  const parent = lookup.byId.get(parentId);
  // A self-reference is corrupt data, not a cycle worth following.
  if (!parent || parent.departmentId === department.departmentId) {
    return undefined;
  }
  return parent;
}

/**
 * Resolves the ancestor chain of `departmentId`, root first, department last.
 *
 * The chain is walked through `parentDepartmentId` rather than trusting a
 * server `path` string: a department fetched only through a filtered page can
 * carry a stale or absent `path`, while the parent pointer is what the tree
 * itself renders from. A parent that is missing from `departments` (filtered out
 * by scope, or a stale reference) terminates the chain instead of being skipped,
 * so no phantom level is invented.
 *
 * Returns `undefined` when `departmentId` is empty or not in `departments`.
 */
export function resolveSdkworkIamDepartmentPath(
  departments: readonly SdkworkIamDepartment[],
  departmentId: string | undefined,
): SdkworkIamDepartmentPath | undefined {
  if (!departmentId) {
    return undefined;
  }
  const lookup = buildLookup(departments);
  const target = lookup.byId.get(departmentId);
  if (!target) {
    return undefined;
  }

  const chain: SdkworkIamDepartment[] = [];
  const visited = new Set<string>();
  let current: SdkworkIamDepartment | undefined = target;
  while (current && chain.length < MAX_PATH_DEPTH) {
    if (visited.has(current.departmentId)) {
      break;
    }
    visited.add(current.departmentId);
    chain.push(current);
    current = parentOf(lookup, current);
  }
  chain.reverse();

  return {
    depth: chain.length,
    nodes: chain.map((department) => ({
      ...(department.code ? { code: department.code } : {}),
      id: department.departmentId,
      name: department.name || department.code || department.departmentId,
      isRoot: false,
    })),
  };
}

/**
 * The chain that will contain a department created under `parentDepartmentId`,
 * including the trailing node describing the department being created.
 *
 * `parentDepartmentId` empty means "top-level department": the chain is just the
 * organization root plus the new node. `placeholderName` is what the final node
 * renders as before the operator types a name.
 */
export function resolveSdkworkIamDepartmentCreatePath(
  departments: readonly SdkworkIamDepartment[],
  parentDepartmentId: string | undefined,
  rootName: string,
  placeholderName: string,
): readonly SdkworkIamDepartmentPathNode[] {
  const parentPath = resolveSdkworkIamDepartmentPath(departments, parentDepartmentId);
  const parentNodes: readonly SdkworkIamDepartmentPathNode[] = parentPath
    ? parentPath.nodes
    : [{ id: null, isRoot: true, name: rootName }];
  return [
    ...parentNodes,
    { id: null, isRoot: false, name: placeholderName },
  ];
}

/** The full chain of one existing department, including the node being edited. */
export function resolveSdkworkIamDepartmentEditPath(
  departments: readonly SdkworkIamDepartment[],
  department: SdkworkIamDepartment | undefined,
  rootName: string,
): readonly SdkworkIamDepartmentPathNode[] {
  const path = resolveSdkworkIamDepartmentPath(departments, department?.departmentId);
  if (path) {
    return path.nodes;
  }
  return department
    ? [{ id: department.departmentId, isRoot: false, name: department.name }]
    : [{ id: null, isRoot: true, name: rootName }];
}
