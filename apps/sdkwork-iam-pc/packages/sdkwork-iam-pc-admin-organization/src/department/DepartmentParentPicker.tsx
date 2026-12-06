import { useId, useMemo, useState, type KeyboardEvent } from "react";
import { Check, FolderTree, Pencil } from "lucide-react";
import {
  cn,
  Input,
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@sdkwork/ui-pc-react";

import type { SdkworkIamDepartment } from "../types/organization-admin-types";
import type { SdkworkIamDepartmentPathNode } from "./department-path";
import { SdkworkIamDepartmentPathBreadcrumb } from "./DepartmentPathBreadcrumb";

/** Copy the parent picker renders; the package owns no i18n source of its own. */
export interface SdkworkIamDepartmentParentPickerCopy {
  /** Accessible name of the breadcrumb button; `{path}` is the current parent chain. */
  editLabelTemplate: string;
  /** Shown while a search term matches no department. */
  emptyTitle: string;
  /** Behaviour note under the list, for example how to create a top-level department. */
  hint?: string;
  /** Placeholder and accessible name of the search field. */
  searchPlaceholder: string;
  /** Heading of the chooser. */
  title: string;
}

export interface SdkworkIamDepartmentParentPickerProps {
  /** Every department of the organization, in any order. */
  departments: readonly SdkworkIamDepartment[];
  /** Department that must not be offered, typically the one being edited. */
  excludedDepartmentId?: string;
  /** Current `parentDepartmentId`; empty means "top-level department". */
  value: string;
  onChange: (parentDepartmentId: string) => void;
  /** Chain the button shows: the current parents plus the pending node. */
  pathNodes: readonly SdkworkIamDepartmentPathNode[];
  /**
   * Node name for the organization root, which is the "no parent" choice.
   *
   * The root has no department row, so the picker cannot derive this label.
   */
  rootLabel: string;
  copy: SdkworkIamDepartmentParentPickerCopy;
}

interface ParentOption {
  /** Empty id is the organization root, i.e. "create a top-level department". */
  readonly departmentId: string;
  readonly depth: number;
  readonly label: string;
  readonly code?: string;
}

/**
 * Parent department chooser, opened from the ancestor breadcrumb.
 *
 * The breadcrumb above the form is already the answer to "where will this
 * department land", so it is also the control that changes the answer: one
 * gesture edits the position instead of scrolling past a second, disconnected
 * picker. The popover keeps the list scannable (depth-ordered, indented, and
 * searchable) because a flat select cannot express a hierarchy.
 *
 * The trigger is a button and the popup a `listbox`, not a `dialog`: this
 * renders inside the department modal, and a second dialog role there would be
 * announced as a dialog inside a dialog.
 */
export function SdkworkIamDepartmentParentPicker({
  departments,
  excludedDepartmentId,
  value,
  onChange,
  pathNodes,
  rootLabel,
  copy,
}: SdkworkIamDepartmentParentPickerProps) {
  const listboxId = useId();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);

  const options = useMemo<readonly ParentOption[]>(
    () => [
      { departmentId: "", depth: 0, label: rootLabel },
      ...buildParentOptions(departments, excludedDepartmentId),
    ],
    [departments, excludedDepartmentId, rootLabel],
  );

  const matches = useMemo(() => {
    const term = query.trim().toLowerCase();
    if (!term) {
      return options;
    }
    // The root choice is not a search result: hiding it would strand an
    // operator who wants a top-level department.
    return options.filter(
      (option) =>
        option.departmentId === "" ||
        option.label.toLowerCase().includes(term) ||
        (option.code ?? "").toLowerCase().includes(term),
    );
  }, [options, query]);

  const activeOptionIndex =
    matches.length === 0 ? -1 : Math.min(Math.max(activeIndex, 0), matches.length - 1);

  const parentPath = useMemo(() => {
    // The last node is the pending department itself, not a parent, so it has no
    // place in the button's accessible name.
    const parents = pathNodes.filter((node) => node.isRoot || node.id !== null);
    return parents.map((node) => node.name).join(" / ");
  }, [pathNodes]);

  const commit = (parentDepartmentId: string) => {
    onChange(parentDepartmentId);
    setOpen(false);
  };

  const handleOpenChange = (next: boolean) => {
    setOpen(next);
    if (!next) {
      return;
    }
    setQuery("");
    setActiveIndex(Math.max(0, options.findIndex((option) => option.departmentId === value)));
  };

  const handleSearchKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActiveIndex(Math.min(activeOptionIndex + 1, matches.length - 1));
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      setActiveIndex(Math.max(activeOptionIndex - 1, 0));
      return;
    }
    if (event.key === "Enter") {
      const option = activeOptionIndex >= 0 ? matches[activeOptionIndex] : undefined;
      if (!option) {
        return;
      }
      event.preventDefault();
      commit(option.departmentId);
      return;
    }
    if (event.key === "Tab") {
      setOpen(false);
    }
  };

  const activeOptionId =
    activeOptionIndex >= 0 ? `${listboxId}-${activeOptionIndex}` : undefined;

  return (
    <Popover onOpenChange={handleOpenChange} open={open}>
      <PopoverTrigger asChild>
        <button
          aria-haspopup="listbox"
          aria-label={copy.editLabelTemplate.replace("{path}", parentPath || rootLabel)}
          className={cn(
            "group flex w-full min-w-0 max-w-full items-center gap-1 rounded-[var(--sdk-radius-control)] border border-transparent px-1.5 py-1 text-left transition-colors",
            "hover:border-[var(--sdk-color-border-default)] hover:bg-[var(--sdk-color-surface-panel-muted)]",
            "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--sdk-color-brand-primary)]",
          )}
          data-sdkwork-department-parent-trigger=""
          type="button"
        >
          <SdkworkIamDepartmentPathBreadcrumb nodes={pathNodes} variant="inline" />
          <Pencil
            aria-hidden="true"
            className="h-3 w-3 shrink-0 text-[var(--sdk-color-text-muted)] group-hover:text-[var(--sdk-color-text-primary)]"
          />
        </button>
      </PopoverTrigger>
      <PopoverContent align="start" className="w-80 p-0" sideOffset={4}>
        <div className="border-b border-[var(--sdk-color-border-default)] px-3 py-2">
          <span className="block text-sm font-medium text-[var(--sdk-color-text-primary)]">
            {copy.title}
          </span>
        </div>
        <div className="p-2">
          <Input
            aria-activedescendant={activeOptionId}
            aria-autocomplete="list"
            aria-controls={listboxId}
            aria-expanded={open}
            aria-label={copy.searchPlaceholder}
            autoComplete="off"
            onChange={(event) => {
              setQuery(event.target.value);
              setActiveIndex(0);
            }}
            onKeyDown={handleSearchKeyDown}
            placeholder={copy.searchPlaceholder}
            role="combobox"
            value={query}
          />
        </div>
        <div
          aria-label={copy.title}
          className="max-h-64 overflow-y-auto px-1 pb-1"
          id={listboxId}
          role="listbox"
        >
          {matches.map((option, index) => {
            const selected = option.departmentId === value;
            const active = index === activeOptionIndex;
            return (
              <button
                aria-selected={selected}
                className={cn(
                  "flex w-full min-w-0 items-center justify-between gap-3 rounded-[var(--sdk-radius-control)] px-2 py-2 text-left text-sm",
                  selected
                    ? "bg-[var(--sdk-color-brand-primary-soft)]"
                    : active
                      ? "bg-[var(--sdk-color-surface-panel-muted)]"
                      : "",
                )}
                data-sdkwork-department-parent-option={option.departmentId || "root"}
                id={`${listboxId}-${index}`}
                key={option.departmentId || "__root__"}
                onClick={() => commit(option.departmentId)}
                onMouseEnter={() => setActiveIndex(index)}
                role="option"
                tabIndex={-1}
                type="button"
              >
                <span
                  className="flex min-w-0 items-center gap-1.5 text-[var(--sdk-color-text-primary)]"
                  style={{ paddingLeft: `${option.depth * 14}px` }}
                >
                  {option.departmentId === "" ? (
                    <FolderTree
                      aria-hidden="true"
                      className="h-3.5 w-3.5 shrink-0 text-[var(--sdk-color-text-muted)]"
                    />
                  ) : null}
                  <span className="truncate">{option.label}</span>
                </span>
                {selected ? (
                  <Check
                    aria-hidden="true"
                    className="h-4 w-4 shrink-0 text-[var(--sdk-color-brand-primary)]"
                  />
                ) : null}
              </button>
            );
          })}
          {query.trim().length > 0 && matches.length <= 1 ? (
            <p className="px-3 py-4 text-center text-xs text-[var(--sdk-color-text-muted)]">
              {copy.emptyTitle}
            </p>
          ) : null}
        </div>
        {copy.hint ? (
          <p className="border-t border-[var(--sdk-color-border-default)] px-3 py-2 text-xs text-[var(--sdk-color-text-muted)]">
            {copy.hint}
          </p>
        ) : null}
      </PopoverContent>
    </Popover>
  );
}

/**
 * Flattens the department forest into indented options for the picker.
 *
 * Ordering is depth-first with siblings sorted by name, so the list reads like
 * the tree beside it. The department record carries no `sortOrder` on this
 * surface, so name order is the stable tiebreak available here.
 * `excludedDepartmentId` removes a node together with its subtree: a department
 * is never a valid parent of itself or of its descendants, and re-admitting a
 * descendant through the orphan sweep below would propose a cycle.
 */
function buildParentOptions(
  departments: readonly SdkworkIamDepartment[],
  excludedDepartmentId?: string,
): readonly ParentOption[] {
  const excluded = collectExcludedDepartmentIds(departments, excludedDepartmentId);
  const byParent = new Map<string, SdkworkIamDepartment[]>();
  for (const department of departments) {
    const key = department.parentDepartmentId ?? "";
    const siblings = byParent.get(key) ?? [];
    siblings.push(department);
    byParent.set(key, siblings);
  }
  for (const siblings of byParent.values()) {
    siblings.sort((left, right) => left.name.localeCompare(right.name));
  }
  const options: ParentOption[] = [];
  const visited = new Set<string>();
  const visit = (parent: string, depth: number) => {
    for (const department of byParent.get(parent) ?? []) {
      if (visited.has(department.departmentId) || excluded.has(department.departmentId)) {
        continue;
      }
      visited.add(department.departmentId);
      options.push(toOption(department, depth));
      visit(department.departmentId, depth + 1);
    }
  };
  visit("", 0);
  // Departments whose parent is outside this page still stay reachable.
  for (const department of departments) {
    if (visited.has(department.departmentId) || excluded.has(department.departmentId)) {
      continue;
    }
    visited.add(department.departmentId);
    options.push(toOption(department, 0));
    visit(department.departmentId, 1);
  }
  return options;
}

/** The excluded department plus every descendant of it. */
function collectExcludedDepartmentIds(
  departments: readonly SdkworkIamDepartment[],
  excludedDepartmentId: string | undefined,
): ReadonlySet<string> {
  if (!excludedDepartmentId) {
    return new Set<string>();
  }
  const childrenByParent = new Map<string, string[]>();
  for (const department of departments) {
    const key = department.parentDepartmentId ?? "";
    const children = childrenByParent.get(key) ?? [];
    children.push(department.departmentId);
    childrenByParent.set(key, children);
  }
  const excluded = new Set<string>();
  const pending = [excludedDepartmentId];
  while (pending.length > 0) {
    const current = pending.pop();
    if (current === undefined || excluded.has(current)) {
      continue;
    }
    excluded.add(current);
    pending.push(...(childrenByParent.get(current) ?? []));
  }
  return excluded;
}

function toOption(department: SdkworkIamDepartment, depth: number): ParentOption {
  return {
    ...(department.code ? { code: department.code } : {}),
    departmentId: department.departmentId,
    depth,
    label: department.name || department.code || department.departmentId,
  };
}
