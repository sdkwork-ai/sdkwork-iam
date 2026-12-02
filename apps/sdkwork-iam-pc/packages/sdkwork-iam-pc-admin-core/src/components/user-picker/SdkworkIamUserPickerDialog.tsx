import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent, type Key } from "react";
import { Check, Plus, Search, UserRound } from "lucide-react";
import {
  Button,
  EntityPickerDialog,
  Input,
  Modal,
  ModalBody,
  ModalContent,
  ModalDescription,
  ModalFooter,
  ModalHeader,
  ModalTitle,
} from "@sdkwork/ui-pc-react";

import { CatalogPagination } from "../CatalogPagination";
import {
  formatUserPickerTemplate,
  type SdkworkIamUserPickerCopy,
  type SdkworkIamUserPickerCreateDraft,
  type SdkworkIamUserPickerPage,
  type SdkworkIamUserPickerQuery,
  type SdkworkIamUserPickerSelectionMode,
  type SdkworkIamUserPickerUser,
} from "./types";

export interface SdkworkIamUserPickerDialogProps {
  /** Whether the dialog is mounted. */
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** All user-facing copy; the caller owns its i18n catalog. */
  copy: SdkworkIamUserPickerCopy;
  /** Resolves one page of selectable people (`page` is 1-based). */
  loadUsers: (query: SdkworkIamUserPickerQuery) => Promise<SdkworkIamUserPickerPage>;
  /** Receives the confirmed selection; the dialog closes itself first. */
  onConfirm: (users: readonly SdkworkIamUserPickerUser[]) => void;
  selectionMode?: SdkworkIamUserPickerSelectionMode;
  /** Rows already accounted for elsewhere: rendered but not selectable. */
  disabledUserIds?: readonly string[];
  /** Selection the dialog opens with. */
  defaultSelectedUsers?: readonly SdkworkIamUserPickerUser[];
  /** Server page size; the picker also offers page-number navigation. */
  pageSize?: number;
  /** Keeps the footer confirm button busy while the host persists the choice. */
  confirmLoading?: boolean;
  /**
   * Enables the in-dialog "add person" action.
   *
   * The host decides what creating a person means for its surface (for an
   * organization membership the host also joins the organization), so the
   * resolved user is exactly what the picker then selects.
   */
  createUser?: (draft: SdkworkIamUserPickerCreateDraft) => Promise<SdkworkIamUserPickerUser>;
}

const DEFAULT_PAGE_SIZE = 20;

/**
 * Searchable, paged, multi- or single-select user picker.
 *
 * Thin adapter over the domain-neutral `EntityPickerDialog` kernel: paging,
 * loading/error/empty state and the selection model come from the kernel, while
 * this component owns the server paging contract (`loadUsers`), the search box,
 * the paged footer and the optional inline "add person" form.
 */
export function SdkworkIamUserPickerDialog({
  open,
  onOpenChange,
  copy,
  loadUsers,
  onConfirm,
  selectionMode = "multiple",
  disabledUserIds = [],
  defaultSelectedUsers = [],
  pageSize = DEFAULT_PAGE_SIZE,
  confirmLoading = false,
  createUser,
}: SdkworkIamUserPickerDialogProps) {
  const [searchInput, setSearchInput] = useState("");
  const [query, setQuery] = useState("");
  const [page, setPage] = useState(1);
  const [items, setItems] = useState<readonly SdkworkIamUserPickerUser[]>([]);
  const [pageInfo, setPageInfo] = useState<SdkworkIamUserPickerPage["pageInfo"]>(undefined);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | undefined>(undefined);
  const [selectedUsers, setSelectedUsers] = useState<Map<string, SdkworkIamUserPickerUser>>(
    () => new Map(defaultSelectedUsers.map((user) => [user.id, user])),
  );
  const [createOpen, setCreateOpen] = useState(false);
  const [createDraft, setCreateDraft] = useState<SdkworkIamUserPickerCreateDraft>({
    displayName: "",
    initialPassword: "",
    username: "",
  });
  const [createPasswordConfirm, setCreatePasswordConfirm] = useState("");
  const [createError, setCreateError] = useState<string | undefined>(undefined);
  const [createSubmitAttempted, setCreateSubmitAttempted] = useState(false);
  const [creating, setCreating] = useState(false);
  // Guards against a slow response from a previous page/search overwriting the
  // newest one.
  const sequenceRef = useRef(0);

  const disabledIdSet = useMemo(() => new Set(disabledUserIds), [disabledUserIds]);

  const loadPage = useCallback(
    async (nextPage: number, nextQuery: string) => {
      const sequence = sequenceRef.current + 1;
      sequenceRef.current = sequence;
      setLoading(true);
      setLoadError(undefined);
      try {
        const result = await loadUsers({ page: nextPage, pageSize, q: nextQuery });
        if (sequence !== sequenceRef.current) {
          return;
        }
        setItems(result.items);
        setPageInfo(result.pageInfo);
      } catch (error) {
        if (sequence !== sequenceRef.current) {
          return;
        }
        setItems([]);
        setPageInfo(undefined);
        setLoadError(error instanceof Error ? error.message : copy.errorTitle);
      } finally {
        if (sequence === sequenceRef.current) {
          setLoading(false);
        }
      }
    },
    [copy.errorTitle, loadUsers, pageSize],
  );

  // Every open starts from a clean query and the caller's initial selection.
  useEffect(() => {
    if (!open) {
      return;
    }
    sequenceRef.current += 1;
    setSearchInput("");
    setQuery("");
    setPage(1);
    setItems([]);
    setPageInfo(undefined);
    setLoadError(undefined);
    setCreateOpen(false);
    setCreateError(undefined);
    setCreateSubmitAttempted(false);
    setSelectedUsers(new Map(defaultSelectedUsers.map((user) => [user.id, user])));
    void loadPage(1, "");
    // `defaultSelectedUsers` is an opening snapshot, not a live binding.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const selectedIds = useMemo(() => [...selectedUsers.keys()], [selectedUsers]);

  const handleSelectedIdsChange = useCallback((ids: Key[]) => {
    setSelectedUsers((current) => {
      const next = new Map<string, SdkworkIamUserPickerUser>();
      for (const rawId of ids) {
        const id = String(rawId);
        const known = current.get(id);
        if (known) {
          next.set(id, known);
          continue;
        }
        // A row selected on another page is resolved from the page that is on
        // screen right now; ids we cannot describe are dropped rather than
        // echoed back as half-filled records.
        const fromItems = items.find((item) => item.id === id);
        if (fromItems) {
          next.set(id, fromItems);
        }
      }
      return next;
    });
  }, [items]);

  const submitSearch = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const nextQuery = searchInput.trim();
    setQuery(nextQuery);
    setPage(1);
    void loadPage(1, nextQuery);
  };

  const resetSearch = () => {
    setSearchInput("");
    setQuery("");
    setPage(1);
    void loadPage(1, "");
  };

  const changePage = (nextPage: number) => {
    if (nextPage < 1) {
      return;
    }
    setPage(nextPage);
    void loadPage(nextPage, query);
  };

  const confirmSelection = () => {
    if (selectedUsers.size === 0) {
      return;
    }
    onConfirm([...selectedUsers.values()]);
    onOpenChange(false);
  };

  const openCreate = () => {
    setCreateDraft({ displayName: "", username: "" });
    setCreatePasswordConfirm("");
    setCreateError(undefined);
    setCreateSubmitAttempted(false);
    setCreateOpen(true);
  };

  const nameMissing = createDraft.displayName.trim().length === 0;
  const usernameMissing = createDraft.username.trim().length === 0;
  const password = createDraft.initialPassword?.trim() ?? "";
  // The credential only exists when a password is issued, so a passwordless
  // account needs a code-login contact (email or phone) to be able to sign in at
  // all. Blocking that combination is what keeps a created member from becoming
  // an account nobody can log in with.
  const passwordOutOfRange = password.length > 0 && (password.length < 8 || password.length > 64);
  const passwordMismatch = password.length > 0 && createPasswordConfirm !== password;
  const loginCapabilityMissing = password.length === 0
    && !(createDraft.email?.trim() || createDraft.phone?.trim());

  const submitCreate = async () => {
    setCreateSubmitAttempted(true);
    setCreateError(undefined);
    if (nameMissing || usernameMissing || passwordOutOfRange || passwordMismatch || loginCapabilityMissing || !createUser) {
      return;
    }
    setCreating(true);
    try {
      const created = await createUser({
        displayName: createDraft.displayName.trim(),
        ...(password.length > 0 ? { initialPassword: password } : {}),
        username: createDraft.username.trim(),
        ...(createDraft.email?.trim() ? { email: createDraft.email.trim() } : {}),
        ...(createDraft.phone?.trim() ? { phone: createDraft.phone.trim() } : {}),
      });
      setItems((current) => [created, ...current.filter((item) => item.id !== created.id)]);
      setSelectedUsers((current) => {
        const next = selectionMode === "single" ? new Map<string, SdkworkIamUserPickerUser>() : new Map(current);
        next.set(created.id, created);
        return next;
      });
      setCreateOpen(false);
    } catch (error) {
      setCreateError(error instanceof Error ? error.message : copy.createFailed);
    } finally {
      setCreating(false);
    }
  };

  const selectedCount = selectedUsers.size;
  const trimmedQuery = query.trim();

  return (
    <>
      <EntityPickerDialog<SdkworkIamUserPickerUser>
        actions={createUser ? (
          <Button onClick={openCreate} size="sm" type="button" variant="outline">
            <Plus className="h-4 w-4" />
            {copy.create}
          </Button>
        ) : undefined}
        cancelLabel={copy.cancel}
        clearLabel={copy.clear}
        // A definite height keeps the picker's body scrollable and its
        // selection footer pinned instead of letting a long page grow the modal
        // past the viewport (where the confirm action would be unreachable).
        className="h-[min(86vh,54rem)]"
        confirmLabel={selectedCount > 0 && selectionMode === "multiple"
          ? formatUserPickerTemplate(copy.confirmCount, { count: selectedCount })
          : copy.confirm}
        confirmLoading={confirmLoading}
        description={copy.description}
        emptyDescription={trimmedQuery ? copy.noSearchResultsDescription : copy.emptyDescription}
        emptyKeyword={trimmedQuery || undefined}
        emptyTitle={trimmedQuery ? copy.noSearchResultsTitle : copy.emptyTitle}
        error={loadError}
        errorTitle={copy.errorTitle}
        filters={(
          <form className="flex w-full min-w-0 items-center gap-2" onSubmit={submitSearch} role="search">
            <div className="relative min-w-0 flex-1">
              <Search aria-hidden="true" className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--sdk-color-text-muted)]" />
              <Input
                aria-label={copy.searchLabel}
                className="pl-9"
                onChange={(event) => setSearchInput(event.target.value)}
                placeholder={copy.searchPlaceholder}
                value={searchInput}
              />
            </div>
            <Button disabled={loading} size="sm" type="submit" variant="outline">
              {copy.searchAction}
            </Button>
            {trimmedQuery ? (
              <Button disabled={loading} onClick={resetSearch} size="sm" type="button" variant="ghost">
                {copy.searchReset}
              </Button>
            ) : null}
          </form>
        )}
        getItemId={(user) => user.id}
        getItemLabel={(user) => user.displayName}
        items={[...items]}
        layout="list"
        loading={loading}
        loadingLabel={copy.loadingLabel}
        onConfirm={() => confirmSelection()}
        onOpenChange={onOpenChange}
        onSelectedIdsChange={handleSelectedIdsChange}
        open={open}
        pagination={(
          <CatalogPagination
            busy={loading}
            copy={copy.pagination}
            onPageChange={changePage}
            pageInfo={pageInfo}
          />
        )}
        renderItem={({ item, selected, toggleSelection }) => {
          const disabled = disabledIdSet.has(item.id);
          return (
            <UserPickerRow
              alreadySelectedLabel={copy.alreadySelected}
              disabled={disabled}
              item={item}
              onToggle={toggleSelection}
              selected={selected}
              selectionMode={selectionMode}
            />
          );
        }}
        resultsSummary={pageInfo?.totalItems !== undefined
          ? formatUserPickerTemplate(copy.resultsSummary, { total: String(pageInfo.totalItems) })
          : undefined}
        selectedIds={selectedIds}
        selectionMode={selectionMode}
        selectionSummary={selectedCount > 0
          ? formatUserPickerTemplate(copy.selectedSummary, { count: selectedCount })
          : copy.noneSelected}
        size="xl"
        title={copy.title}
      />

      {createUser ? (
        <Modal onOpenChange={(next) => { if (!creating) setCreateOpen(next); }} open={createOpen}>
          <ModalContent size="md">
            <ModalHeader>
              <ModalTitle>{copy.createTitle}</ModalTitle>
              <ModalDescription>{copy.createDescription}</ModalDescription>
            </ModalHeader>
            <ModalBody className="space-y-4">
              <span className="text-xs text-[var(--sdk-color-text-muted)]">{copy.requiredHint}</span>
              <PickerTextField
                error={(createSubmitAttempted || createDraft.displayName.length > 0) && nameMissing ? copy.createNameRequired : undefined}
                label={copy.createName}
                onChange={(displayName) => setCreateDraft((current) => ({ ...current, displayName }))}
                required
                value={createDraft.displayName}
              />
              <PickerTextField
                error={(createSubmitAttempted || createDraft.username.length > 0) && usernameMissing ? copy.createUsernameRequired : undefined}
                label={copy.createUsername}
                onChange={(username) => setCreateDraft((current) => ({ ...current, username }))}
                required
                value={createDraft.username}
              />
              <PickerTextField
                label={copy.createEmail}
                onChange={(email) => setCreateDraft((current) => ({ ...current, email }))}
                value={createDraft.email ?? ""}
              />
              <PickerTextField
                label={copy.createPhone}
                onChange={(phone) => setCreateDraft((current) => ({ ...current, phone }))}
                value={createDraft.phone ?? ""}
              />
              <PickerTextField
                error={createSubmitAttempted && passwordOutOfRange ? copy.passwordOutOfRange : undefined}
                hint={copy.createPasswordHint}
                label={copy.createPassword}
                onChange={(initialPassword) => setCreateDraft((current) => ({ ...current, initialPassword }))}
                type="password"
                value={createDraft.initialPassword ?? ""}
              />
              <PickerTextField
                error={createSubmitAttempted && passwordMismatch ? copy.passwordMismatch : undefined}
                label={copy.createPasswordConfirm}
                onChange={setCreatePasswordConfirm}
                type="password"
                value={createPasswordConfirm}
              />
              {createSubmitAttempted && loginCapabilityMissing ? (
                <p className="text-sm text-[var(--sdk-color-state-danger)]" role="alert">
                  {copy.loginCapabilityRequired}
                </p>
              ) : null}
              {createError ? (
                <p className="text-sm text-[var(--sdk-color-state-danger)]" role="alert">{createError}</p>
              ) : null}
            </ModalBody>
            <ModalFooter>
              <Button disabled={creating} onClick={() => setCreateOpen(false)} type="button" variant="secondary">
                {copy.createCancel}
              </Button>
              <Button disabled={creating} loading={creating} onClick={() => void submitCreate()} type="button">
                {copy.createSubmit}
              </Button>
            </ModalFooter>
          </ModalContent>
        </Modal>
      ) : null}
    </>
  );
}

function UserPickerRow({
  alreadySelectedLabel,
  disabled,
  item,
  onToggle,
  selected,
  selectionMode,
}: {
  alreadySelectedLabel: string;
  disabled: boolean;
  item: SdkworkIamUserPickerUser;
  onToggle: () => void;
  selected: boolean;
  selectionMode: SdkworkIamUserPickerSelectionMode;
}) {
  const secondary = [item.username ? `@${item.username}` : undefined, item.email ?? item.phone ?? item.userId]
    .filter((value): value is string => Boolean(value))
    .join(" · ");
  const initials = item.displayName.trim().slice(0, 1).toUpperCase() || "?";

  return (
    <div
      aria-checked={selected}
      aria-disabled={disabled || undefined}
      className={[
        "flex w-full min-w-0 items-center gap-3 rounded-[var(--sdk-radius-panel)] border px-3 py-2.5 text-left transition-colors",
        selected
          ? "border-[var(--sdk-color-brand-primary)] bg-[var(--sdk-color-brand-primary-soft)]"
          : "border-[var(--sdk-color-border-subtle)] bg-[var(--sdk-color-surface-panel)]",
        disabled ? "cursor-not-allowed opacity-60" : "cursor-pointer hover:border-[var(--sdk-color-border-default)] hover:bg-[var(--sdk-color-surface-panel-muted)]",
        disabled ? "" : "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--sdk-color-border-focus)]",
      ].join(" ")}
      data-sdk-region="user-picker-row"
      onClick={disabled ? undefined : onToggle}
      onKeyDown={disabled ? undefined : (event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          onToggle();
        }
      }}
      role={selectionMode === "single" ? "radio" : "checkbox"}
      tabIndex={disabled ? -1 : 0}
    >
      <span
        aria-hidden="true"
        className={[
          "flex h-4 w-4 shrink-0 items-center justify-center border",
          selectionMode === "single" ? "rounded-full" : "rounded",
          selected
            ? "border-[var(--sdk-color-brand-primary)] bg-[var(--sdk-color-brand-primary)] text-[var(--sdk-color-text-inverse)]"
            : "border-[var(--sdk-color-border-default)]",
        ].join(" ")}
      >
        {selected ? <Check className="h-3 w-3" /> : null}
      </span>
      <span
        aria-hidden="true"
        className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-[var(--sdk-color-surface-panel-muted)] text-xs font-semibold text-[var(--sdk-color-text-secondary)]"
      >
        {initials || <UserRound className="h-4 w-4" />}
      </span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm font-medium text-[var(--sdk-color-text-primary)]">
          {item.displayName || item.username || item.id}
        </span>
        {secondary ? (
          <span className="block truncate text-xs text-[var(--sdk-color-text-muted)]">{secondary}</span>
        ) : null}
      </span>
      {disabled ? (
        <span className="shrink-0 text-xs text-[var(--sdk-color-text-muted)]">{alreadySelectedLabel}</span>
      ) : null}
    </div>
  );
}

function PickerTextField({
  error,
  hint,
  label,
  onChange,
  required,
  type,
  value,
}: {
  error?: string;
  hint?: string;
  label: string;
  onChange: (value: string) => void;
  required?: boolean;
  type?: "password" | "text";
  value: string;
}) {
  return (
    <label className="block space-y-1.5 text-sm">
      <span className="flex items-center gap-1 font-medium text-[var(--sdk-color-text-primary)]">
        {label}
        {required ? <span aria-hidden="true" className="text-[var(--sdk-color-state-danger)]">*</span> : null}
      </span>
      <Input
        aria-invalid={error ? true : undefined}
        aria-required={required ? true : undefined}
        onChange={(event) => onChange(event.target.value)}
        type={type ?? "text"}
        value={value}
      />
      {error
        ? <span className="block text-xs text-[var(--sdk-color-state-danger)]" role="alert">{error}</span>
        : hint ? <span className="block text-xs text-[var(--sdk-color-text-muted)]">{hint}</span> : null}
    </label>
  );
}
