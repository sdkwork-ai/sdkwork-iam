import { useId, useMemo, useState } from "react";
import { Check, ChevronDown, ChevronRight, X } from "lucide-react";
import {
  cn,
  Input,
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@sdkwork/ui-pc-react";

/** One selectable node in a cascading taxonomy. */
export interface SdkworkIamCascadeOption {
  value: string;
  label: string;
  keywords?: readonly string[];
  disabled?: boolean;
  children?: readonly SdkworkIamCascadeOption[];
}

/** Copy injected by the host so the selector owns no i18n source. */
export interface SdkworkIamCascadeSelectCopy {
  clear: string;
  empty: string;
  /** `{level}` is replaced with the one-based cascade depth. */
  levelTemplate: string;
  searchPlaceholder: string;
}

export interface SdkworkIamCascadeSelectProps {
  className?: string;
  clearable?: boolean;
  copy: SdkworkIamCascadeSelectCopy;
  disabled?: boolean;
  error?: string;
  hint?: string;
  id?: string;
  invalid?: boolean;
  label: string;
  onChange: (value: string) => void;
  options: readonly SdkworkIamCascadeOption[];
  placeholder?: string;
  required?: boolean;
  searchable?: boolean;
  value: string;
}

interface CascadePathEntry {
  node: SdkworkIamCascadeOption;
  labels: readonly string[];
}

/** Resolve the full path for a committed value (leaf code). */
export function resolveSdkworkIamCascadePath(
  options: readonly SdkworkIamCascadeOption[],
  value: string,
): readonly SdkworkIamCascadeOption[] {
  if (!value) {
    return [];
  }
  const visit = (
    nodes: readonly SdkworkIamCascadeOption[],
    trail: readonly SdkworkIamCascadeOption[],
  ): readonly SdkworkIamCascadeOption[] | undefined => {
    for (const node of nodes) {
      const next = [...trail, node];
      if (node.value === value) {
        return next;
      }
      if (node.children?.length) {
        const found = visit(node.children, next);
        if (found) {
          return found;
        }
      }
    }
    return undefined;
  };
  return visit(options, []) ?? [];
}

/** Localized label for a stored value, including legacy free-form values. */
export function resolveSdkworkIamCascadeLabel(
  options: readonly SdkworkIamCascadeOption[],
  value: string | undefined,
): string {
  const path = resolveSdkworkIamCascadePath(options, value ?? "");
  return path.length > 0 ? path[path.length - 1]!.label : (value ?? "");
}

function collectLeaves(
  options: readonly SdkworkIamCascadeOption[],
  trail: readonly SdkworkIamCascadeOption[] = [],
  trailLabels: readonly string[] = [],
): readonly CascadePathEntry[] {
  const result: CascadePathEntry[] = [];
  for (const node of options) {
    const nextTrail = [...trail, node];
    const nextLabels = [...trailLabels, node.label];
    if (node.children?.length) {
      result.push(...collectLeaves(node.children, nextTrail, nextLabels));
    } else if (!node.disabled) {
      result.push({ node, labels: nextLabels });
    }
  }
  return result;
}

function matchesQuery(entry: CascadePathEntry, query: string): boolean {
  const term = query.trim().toLowerCase();
  if (!term) {
    return true;
  }
  const haystack = [
    ...entry.labels,
    entry.node.value,
    ...(entry.node.keywords ?? []),
  ]
    .join(" ")
    .toLowerCase();
  return term.split(/\s+/u).every((token) => haystack.includes(token));
}

/**
 * Generic dropdown cascader for single-value form fields.
 *
 * Reuses the design-system Popover/Input primitives and follows the same
 * keyboard and screen-reader contract as the other SDKWork pickers: the
 * trigger is a combobox, every cascade column is a named listbox, options
 * expose `aria-selected`, and Escape/outside-click return focus to the trigger.
 * An empty or unrecognized persisted value stays visible as its raw value so
 * legacy records are never silently cleared while editing.
 */
export function SdkworkIamCascadeSelect({
  className,
  clearable = true,
  copy,
  disabled = false,
  error,
  hint,
  id: providedId,
  invalid = false,
  label,
  onChange,
  options,
  placeholder,
  required = false,
  searchable = true,
  value,
}: SdkworkIamCascadeSelectProps) {
  const generatedId = useId();
  const id = providedId ?? `sdkwork-iam-cascade-${generatedId.replace(/[^a-zA-Z0-9_-]/g, "")}`;
  const labelId = `${id}-label`;
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activePath, setActivePath] = useState<readonly string[]>([]);

  const selectedPath = useMemo(
    () => resolveSdkworkIamCascadePath(options, value),
    [options, value],
  );
  const selectedNode = selectedPath[selectedPath.length - 1];
  const displayText = selectedNode?.label ?? value;
  const leaves = useMemo(() => collectLeaves(options), [options]);
  const searchResults = useMemo(
    () => (query.trim() ? leaves.filter((entry) => matchesQuery(entry, query)) : []),
    [leaves, query],
  );

  const columns = useMemo(() => {
    const result: (readonly SdkworkIamCascadeOption[])[] = [options];
    for (const pathValue of activePath) {
      const column = result[result.length - 1]!;
      const node = column.find((candidate) => candidate.value === pathValue);
      if (!node || !node.children?.length) {
        break;
      }
      result.push(node.children);
    }
    return result;
  }, [activePath, options]);

  const handleOpenChange = (nextOpen: boolean) => {
    setOpen(nextOpen);
    if (nextOpen) {
      setQuery("");
      setActivePath(selectedPath.map((node) => node.value));
    }
  };

  const commit = (nextValue: string) => {
    onChange(nextValue);
    setOpen(false);
    setQuery("");
  };

  const levelLabel = (level: number) =>
    copy.levelTemplate.replace("{level}", String(level + 1));

  const selectNode = (node: SdkworkIamCascadeOption, columnIndex: number) => {
    if (node.disabled) {
      return;
    }
    if (node.children?.length) {
      setActivePath([
        ...activePath.slice(0, columnIndex),
        node.value,
      ]);
      return;
    }
    commit(node.value);
  };

  const triggerClasses = cn(
    "flex h-10 w-full items-center justify-between gap-2 rounded-[var(--sdk-radius-field)] border border-[var(--sdk-color-border-default)] bg-[var(--sdk-color-surface-panel)] px-3 py-2 text-left text-sm text-[var(--sdk-color-text-primary)] shadow-[var(--sdk-shadow-sm)] outline-none ring-offset-[var(--sdk-color-surface-canvas)] placeholder:text-[var(--sdk-color-text-muted)] focus-visible:ring-2 focus-visible:ring-[var(--sdk-color-border-focus)] disabled:cursor-not-allowed disabled:opacity-60",
    invalid && "border-[var(--sdk-color-state-danger)]",
    className,
  );

  return (
    <div className="block space-y-1.5 text-sm">
      <span
        className="flex items-center gap-1 font-medium text-[var(--sdk-color-text-primary)]"
        id={labelId}
      >
        {label}
        {required ? (
          <span aria-hidden="true" className="text-[var(--sdk-color-state-danger)]">*</span>
        ) : null}
      </span>
      <Popover onOpenChange={handleOpenChange} open={open}>
        <div className="relative">
          <PopoverTrigger asChild>
            <button
              aria-controls={`${id}-panel`}
              aria-expanded={open}
              aria-haspopup="listbox"
              aria-invalid={invalid || undefined}
              aria-labelledby={labelId}
              className={triggerClasses}
              data-sdkwork-cascade-trigger=""
              disabled={disabled}
              id={id}
              role="combobox"
              type="button"
            >
              <span
                className={cn(
                  "min-w-0 flex-1 truncate",
                  clearable && value && !disabled ? "pr-7" : undefined,
                  !displayText && "text-[var(--sdk-color-text-muted)]",
                )}
              >
                {displayText || placeholder || ""}
              </span>
              <ChevronDown
                aria-hidden="true"
                className="h-4 w-4 shrink-0 text-[var(--sdk-color-text-muted)]"
              />
            </button>
          </PopoverTrigger>
          {clearable && value && !disabled ? (
            <button
              aria-label={copy.clear}
              className="absolute right-9 top-1/2 inline-flex h-6 w-6 -translate-y-1/2 items-center justify-center rounded-[var(--sdk-radius-control)] text-[var(--sdk-color-text-muted)] hover:bg-[var(--sdk-color-surface-panel-muted)] hover:text-[var(--sdk-color-text-primary)]"
              data-sdkwork-cascade-clear=""
              onClick={(event) => {
                event.preventDefault();
                event.stopPropagation();
                onChange("");
                setOpen(false);
              }}
              type="button"
            >
              <X aria-hidden="true" className="h-3.5 w-3.5" />
            </button>
          ) : null}
        </div>
        <PopoverContent
          align="start"
          className="w-[30rem] max-w-[calc(100vw-2rem)] min-w-[20rem] p-0"
          data-sdkwork-cascade-panel=""
          id={`${id}-panel`}
          onEscapeKeyDown={(event) => {
            event.preventDefault();
            event.stopPropagation();
            setOpen(false);
          }}
          sideOffset={6}
        >
          {searchable ? (
            <div className="border-b border-[var(--sdk-color-border-default)] p-2">
              <Input
                aria-label={copy.searchPlaceholder}
                autoComplete="off"
                onChange={(event) => setQuery(event.target.value)}
                placeholder={copy.searchPlaceholder}
                value={query}
              />
            </div>
          ) : null}
          {query.trim() ? (
            <div
              aria-label={copy.searchPlaceholder}
              className="max-h-72 overflow-y-auto p-1.5"
              role="listbox"
            >
              {searchResults.length === 0 ? (
                <p className="px-3 py-4 text-center text-xs text-[var(--sdk-color-text-muted)]">
                  {copy.empty}
                </p>
              ) : (
                searchResults.map((entry) => (
                  <button
                    aria-selected={entry.node.value === value}
                    className="flex w-full items-center justify-between gap-2 rounded-[var(--sdk-radius-control)] px-2 py-2 text-left text-sm text-[var(--sdk-color-text-primary)] hover:bg-[var(--sdk-color-surface-panel-muted)]"
                    key={entry.node.value}
                    onClick={() => commit(entry.node.value)}
                    role="option"
                    type="button"
                  >
                    <span className="truncate">{entry.labels.join(" / ")}</span>
                    {entry.node.value === value ? (
                      <Check
                        aria-hidden="true"
                        className="h-4 w-4 shrink-0 text-[var(--sdk-color-brand-primary)]"
                      />
                    ) : null}
                  </button>
                ))
              )}
            </div>
          ) : (
            <div className="flex max-h-80">
              {columns.map((nodes, columnIndex) => (
                <div
                  className="min-w-0 flex-1 overflow-y-auto border-r border-[var(--sdk-color-border-default)] p-1.5 last:border-r-0"
                  data-sdkwork-cascade-column={columnIndex}
                  key={`column-${columnIndex}`}
                >
                  <div className="px-2 pb-1 pt-1 text-[11px] font-semibold uppercase tracking-wide text-[var(--sdk-color-text-muted)]">
                    {levelLabel(columnIndex)}
                  </div>
                  <div
                    aria-label={`${label} ${levelLabel(columnIndex)}`}
                    role="listbox"
                  >
                    {nodes.length === 0 ? (
                      <p className="px-2 py-3 text-xs text-[var(--sdk-color-text-muted)]">
                        {copy.empty}
                      </p>
                    ) : (
                      nodes.map((node) => {
                        const selected =
                          selectedNode?.value === node.value
                          || activePath[columnIndex] === node.value;
                        return (
                          <button
                            aria-selected={selected}
                            className={cn(
                              "flex w-full items-center justify-between gap-2 rounded-[var(--sdk-radius-control)] px-2 py-2 text-left text-sm text-[var(--sdk-color-text-primary)] transition-colors hover:bg-[var(--sdk-color-surface-panel-muted)] disabled:cursor-not-allowed disabled:opacity-50",
                              selected && "bg-[var(--sdk-color-brand-primary-soft)]",
                            )}
                            disabled={node.disabled}
                            key={node.value}
                            onClick={() => selectNode(node, columnIndex)}
                            role="option"
                            type="button"
                          >
                            <span
                              className={cn(
                                "min-w-0 flex-1 truncate",
                                selected && "font-semibold text-[var(--sdk-color-brand-primary)]",
                              )}
                            >
                              {node.label}
                            </span>
                            {node.children?.length ? (
                              <ChevronRight
                                aria-hidden="true"
                                className="h-3.5 w-3.5 shrink-0 text-[var(--sdk-color-text-muted)]"
                              />
                            ) : selected ? (
                              <Check
                                aria-hidden="true"
                                className="h-4 w-4 shrink-0 text-[var(--sdk-color-brand-primary)]"
                              />
                            ) : null}
                          </button>
                        );
                      })
                    )}
                  </div>
                </div>
              ))}
            </div>
          )}
        </PopoverContent>
      </Popover>
      {error ? (
        <span className="block text-xs text-[var(--sdk-color-state-danger)]" role="alert">
          {error}
        </span>
      ) : hint ? (
        <span className="block text-xs text-[var(--sdk-color-text-muted)]">{hint}</span>
      ) : null}
    </div>
  );
}
