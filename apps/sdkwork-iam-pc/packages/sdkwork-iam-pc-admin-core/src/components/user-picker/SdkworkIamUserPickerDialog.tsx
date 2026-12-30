import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type FormEvent,
  type Key,
} from "react";
import { Check, Plus, Search, UserRound, X } from "lucide-react";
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
  PickerSelectionFooter,
} from "@sdkwork/ui-pc-react";

import { CatalogPagination } from "../CatalogPagination";
import {
  formatUserPickerTemplate,
  type SdkworkIamUserPickerCopy,
  type SdkworkIamUserPickerCreateDraft,
  type SdkworkIamUserPickerIdentityField,
  type SdkworkIamUserPickerIdentityIssue,
  type SdkworkIamUserPickerOutcome,
  type SdkworkIamUserPickerPage,
  type SdkworkIamUserPickerQuery,
  type SdkworkIamUserPickerSelectionMode,
  type SdkworkIamUserPickerUnavailableReason,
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
  onConfirm: (users: readonly SdkworkIamUserPickerUser[]) => void | Promise<void>;
  selectionMode?: SdkworkIamUserPickerSelectionMode;
  /** Rows already accounted for elsewhere: rendered but not selectable. */
  disabledUserIds?: readonly string[];
  /**
   * Per-row explanation for a disabled row.
   *
   * Preferred over `disabledUserIds` alone: the row then says *why* it cannot be
   * picked instead of silently ignoring the click. A row named here is disabled
   * even when it is absent from `disabledUserIds`.
   */
  unavailableReasons?: Readonly<Record<string, SdkworkIamUserPickerUnavailableReason>>;
  /** Selection the dialog opens with. */
  defaultSelectedUsers?: readonly SdkworkIamUserPickerUser[];
  /** Server page size; the picker also offers page-number navigation. */
  pageSize?: number;
  /** Keeps the footer confirm button busy while the host persists the choice. */
  confirmLoading?: boolean;
  /**
   * Rows the host already persisted, and rows it could not.
   *
   * The dialog closes on confirm, so a batch that partially failed would
   * otherwise be invisible: the operator would only see a generic error on the
   * page behind it. When the host re-opens the picker with `outcome.failed`,
   * those rows come back selected with the reason attached so the operator can
   * retry exactly them.
   */
  outcome?: SdkworkIamUserPickerOutcome;
  /**
   * Enables the in-dialog "add person" action.
   *
   * The host decides what creating a person means for its surface (for an
   * organization membership the host also joins the organization), so the
   * resolved user is exactly what the picker then selects.
   */
  createUser?: (draft: SdkworkIamUserPickerCreateDraft) => Promise<SdkworkIamUserPickerUser>;
  /**
   * Pre-checks the draft's identities against the tenant directory.
   *
   * Returning an issue blocks submission and renders the host's own localized
   * message under the offending field, so a clash is caught while typing rather
   * than as an opaque failure after submit.
   */
  checkIdentity?: (
    draft: SdkworkIamUserPickerCreateDraft,
  ) => Promise<SdkworkIamUserPickerIdentityIssue | undefined>;
  /**
   * Localizes a create failure the picker cannot classify itself.
   *
   * The dialog owns no i18n catalog, so without this an unexpected backend error
   * (no permission, password rejected by policy, service unavailable) reaches the
   * operator as the server's English `detail` — untranslated in a zh-CN console.
   * Returning `undefined` falls back to the raw message so the cause is not lost.
   */
  describeCreateError?: (error: unknown) => string | undefined;
}

const DEFAULT_PAGE_SIZE = 20;

/** Debounce for search-as-you-type; long enough to skip per-keystroke requests. */
const SEARCH_DEBOUNCE_MS = 300;

/** Debounce for the create form's identity pre-check. */
const IDENTITY_CHECK_DEBOUNCE_MS = 450;

/**
 * Vertical share of the viewport this picker claims for itself.
 *
 * The shared `EntityPickerDialog` kernel defaults to 80% × 80%. At that share
 * the member roster reads as a short box: the page shows far fewer members than
 * the screen could hold, and the list area sits visibly compressed between the
 * header and the pinned footer on a laptop display.
 *
 * The value stays a *share* rather than a pixel height on purpose — the dialog
 * has to grow with the display (a 1080p monitor and a 2K monitor should each get
 * a proportionally tall dialog, not the same fixed box), and a percentage height
 * is also what makes the body scroll while the footer stays pinned. 90% leaves a
 * 5% gutter above and below, which is the largest share that still reads as a
 * dialog rather than a full-screen page.
 */
const PICKER_CONTENT_VIEWPORT_SHARE: CSSProperties = {
  height: "90vh",
  maxHeight: "90vh",
};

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
  unavailableReasons,
  defaultSelectedUsers = [],
  pageSize = DEFAULT_PAGE_SIZE,
  confirmLoading = false,
  outcome,
  createUser,
  checkIdentity,
  describeCreateError,
}: SdkworkIamUserPickerDialogProps) {
  const [searchInput, setSearchInput] = useState("");
  const [query, setQuery] = useState("");
  // The visible page number is owned by the picker kernel; this caller only
  // resets the requested page when the search term changes.
  const [, setPage] = useState(1);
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
  const [confirming, setConfirming] = useState(false);
  const [confirmError, setConfirmError] = useState<string | undefined>(undefined);
  /**
   * Hides rows the host cannot add.
   *
   * Defaults off, on purpose. The picker's job is to show the organization's
   * roster; a member who disappears because they are already in the department
   * reads as a missing person, and the operator cannot tell "not a member" from
   * "filtered out". Blocked rows are therefore shown with their reason, and this
   * toggle is the opt-in for an operator who wants a shortlist.
   */
  const [hideUnavailable, setHideUnavailable] = useState(false);
  // Guards against a slow response from a previous page/search overwriting the
  // newest one.
  const sequenceRef = useRef(0);

  const disabledIdSet = useMemo(() => new Set(disabledUserIds), [disabledUserIds]);

  /**
   * Resolves why a row cannot be picked, or `undefined` when it can.
   *
   * An explicit reason always wins, because it is the host's own explanation; a
   * row that is merely listed in `disabledUserIds` falls back to the generic
   * "already added" copy so the row still explains itself.
   */
  const resolveUnavailableReason = useCallback(
    (id: string): string | undefined => {
      const explicit = unavailableReasons?.[id];
      if (explicit) {
        return explicit;
      }
      return disabledIdSet.has(id) ? copy.alreadySelected : undefined;
    },
    [copy.alreadySelected, disabledIdSet, unavailableReasons],
  );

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
    setConfirming(false);
    setConfirmError(undefined);
    // Rows the host could not persist come back selected, so the operator's next
    // confirm is a retry of exactly the failed subset.
    const retryUsers = outcome?.failed.map((entry) => entry.user) ?? [];
    const seed = new Map<string, SdkworkIamUserPickerUser>();
    for (const user of [...defaultSelectedUsers, ...retryUsers]) {
      seed.set(user.id, user);
    }
    setSelectedUsers(seed);
    void loadPage(1, "");
    // `defaultSelectedUsers`/`outcome` are opening snapshots, not live bindings.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const selectedIds = useMemo(() => [...selectedUsers.keys()], [selectedUsers]);

  const handleSelectedIdsChange = useCallback((ids: Key[]) => {
    setConfirmError(undefined);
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

  /**
   * Searches as the operator types, debounced.
   *
   * The list is server-paged, so every keystroke would otherwise be one request.
   * A short debounce keeps browsing responsive without flooding the API, and the
   * submit button stays for operators who expect to press Enter. Paging resets to
   * the first page because a narrower result set usually has fewer pages.
   */
  useEffect(() => {
    if (!open) {
      return;
    }
    const nextQuery = searchInput.trim();
    if (nextQuery === query) {
      return;
    }
    const timer = setTimeout(() => {
      setQuery(nextQuery);
      setPage(1);
      void loadPage(1, nextQuery);
    }, SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(timer);
    // `query` and `loadPage` are read, not re-triggering: only typing re-arms.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [searchInput, open]);

  const changePage = (nextPage: number) => {
    if (nextPage < 1) {
      return;
    }
    setPage(nextPage);
    void loadPage(nextPage, query);
  };

  const confirmSelection = async () => {
    if (selectedUsers.size === 0 || confirming) {
      return;
    }
    setConfirmError(undefined);
    try {
      const result = onConfirm([...selectedUsers.values()]);
      if (result && typeof (result as PromiseLike<void>).then === "function") {
        setConfirming(true);
        await result;
        setConfirming(false);
        onOpenChange(false);
        return;
      }
      onOpenChange(false);
    } catch (error) {
      setConfirming(false);
      const message = error instanceof Error ? error.message.trim() : "";
      setConfirmError(message || copy.errorTitle);
    }
  };

  /** Drops the whole selection without touching the page or the search term. */
  const clearSelection = () => {
    setConfirmError(undefined);
    setSelectedUsers(new Map<string, SdkworkIamUserPickerUser>());
  };

  const openCreate = () => {
    setCreateDraft({ displayName: "", username: "" });
    setCreatePasswordConfirm("");
    setCreateError(undefined);
    setCreateSubmitAttempted(false);
    setIdentityIssue(undefined);
    setIdentityChecking(false);
    setCreateOpen(true);
  };

  const nameMissing = createDraft.displayName.trim().length === 0;
  const usernameMissing = createDraft.username.trim().length === 0;
  const password = createDraft.initialPassword?.trim() ?? "";
  const normalizedUsername = createDraft.username.trim();
  const normalizedEmail = createDraft.email?.trim() ?? "";
  const normalizedPhone = createDraft.phone?.trim() ?? "";
  // The credential only exists when a password is issued, so a passwordless
  // account needs a code-login contact (email or phone) to be able to sign in at
  // all. Blocking that combination is what keeps a created member from becoming
  // an account nobody can log in with.
  const passwordOutOfRange = password.length > 0 && (password.length < 8 || password.length > 64);
  const passwordMismatch = password.length > 0 && createPasswordConfirm !== password;
  const loginCapabilityMissing = password.length === 0
    && !(normalizedEmail || normalizedPhone);

  /**
   * Format checks, evaluated while typing.
   *
   * Without them any string was accepted as any field — an email pasted into the
   * phone box was happily submitted as a phone number, and the account was
   * created unreachable. A username may itself be an email-style identity (this
   * console issues them), so it only requires a sane character set and length.
   */
  const usernameInvalid = normalizedUsername.length > 0
    && !/^[A-Za-z0-9._@+-]{3,64}$/u.test(normalizedUsername);
  const emailInvalid = normalizedEmail.length > 0
    && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/u.test(normalizedEmail);
  const phoneInvalid = normalizedPhone.length > 0
    && !/^\+?\d{6,15}$/u.test(normalizedPhone);

  /**
   * Identity clash, reported by the host.
   *
   * The check runs whenever the identity fields settle, so an operator learns
   * "this email is already used" before submitting instead of receiving a
   * server conflict — and, critically, instead of the previous behaviour where a
   * conflict silently attached the new membership to the *existing* account.
   */
  const [identityIssue, setIdentityIssue] = useState<SdkworkIamUserPickerIdentityIssue>();
  const [identityChecking, setIdentityChecking] = useState(false);
  const createSequenceRef = useRef(0);

  useEffect(() => {
    // Bump the sequence before any early return. Otherwise a request already in
    // flight from the previous inputs keeps matching `createSequenceRef` and
    // writes its verdict back after the field was changed or the form closed —
    // leaving a stale "already taken" that keeps submit disabled for a value that
    // no longer exists in the form.
    const sequence = createSequenceRef.current + 1;
    createSequenceRef.current = sequence;
    if (!createOpen || !checkIdentity) {
      setIdentityIssue(undefined);
      setIdentityChecking(false);
      return;
    }
    if (usernameInvalid || emailInvalid || phoneInvalid || (!normalizedUsername && !normalizedEmail && !normalizedPhone)) {
      setIdentityIssue(undefined);
      setIdentityChecking(false);
      return;
    }
    setIdentityChecking(true);
    const timer = setTimeout(() => {
      void checkIdentity({
        displayName: createDraft.displayName.trim(),
        ...(normalizedEmail ? { email: normalizedEmail } : {}),
        ...(password ? { initialPassword: password } : {}),
        ...(normalizedPhone ? { phone: normalizedPhone } : {}),
        username: normalizedUsername,
      })
        .then((issue) => {
          if (sequence === createSequenceRef.current) setIdentityIssue(issue);
        })
        .catch(() => {
          // A failed pre-check must not block the operator: submission re-checks
          // server-side and reports the real conflict.
          if (sequence === createSequenceRef.current) setIdentityIssue(undefined);
        })
        .finally(() => {
          if (sequence === createSequenceRef.current) setIdentityChecking(false);
        });
    }, IDENTITY_CHECK_DEBOUNCE_MS);
    return () => clearTimeout(timer);
    // Only identity inputs re-arm the check.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [createOpen, checkIdentity, normalizedUsername, normalizedEmail, normalizedPhone]);

  /**
   * Draft problems the form already shows under their own field.
   *
   * These disable the submit action so it never looks like a live button that
   * does nothing. Required-but-empty checks stay on submit: the form should not
   * scold an operator for fields they have not reached yet.
   */
  const createBlocked = usernameInvalid
    || emailInvalid
    || phoneInvalid
    || passwordOutOfRange
    || passwordMismatch
    || identityIssue !== undefined;
  const submitCreate = async () => {
    setCreateSubmitAttempted(true);
    setCreateError(undefined);
    if (
      nameMissing
      || usernameMissing
      || usernameInvalid
      || emailInvalid
      || phoneInvalid
      || passwordOutOfRange
      || passwordMismatch
      || loginCapabilityMissing
      || identityIssue !== undefined
      || !createUser
    ) {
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
      // A server-side conflict is re-attached to its field so the operator sees
      // it in the same place the pre-check reports it.
      const field = resolveIdentityFieldOf(error);
      // The host gets first refusal on the wording so its catalog decides the
      // language; the raw message stays the fallback rather than being discarded.
      const message = describeCreateError?.(error)
        ?? (error instanceof Error ? error.message : copy.createFailed);
      if (field) {
        setIdentityIssue({ field, message });
        setCreateError(undefined);
      } else {
        setCreateError(message);
      }
    } finally {
      setCreating(false);
    }
  };

  const selectedCount = selectedUsers.size;
  const trimmedQuery = query.trim();
  const selectedUserList = [...selectedUsers.values()];
  const failedEntries = outcome?.failed ?? [];

  /**
   * Rows the picker actually renders, honouring the "hide unavailable" toggle.
   *
   * `allUnavailable` is the case the empty state must name: the page *did* have
   * members, every one of them is just already accounted for. Showing the
   * generic "no matches" copy there reads like a failed search.
   */
  const visibleItems = hideUnavailable
    ? items.filter((item) => resolveUnavailableReason(item.id) === undefined)
    : items;
  const allUnavailable = hideUnavailable && items.length > 0 && visibleItems.length === 0;
  const unavailableCount = items.filter((item) => resolveUnavailableReason(item.id) !== undefined).length;

  /** Drops one row from the pending selection. */
  const removeSelected = (id: string) => {
    setSelectedUsers((current) => {
      if (!current.has(id)) {
        return current;
      }
      const next = new Map(current);
      next.delete(id);
      return next;
    });
  };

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
        confirmLabel={selectedCount > 0 && selectionMode === "multiple"
          ? formatUserPickerTemplate(copy.confirmCount, { count: selectedCount })
          : copy.confirm}
        confirmLoading={confirmLoading || confirming}
        description={copy.description}
        emptyDescription={
          allUnavailable
            ? copy.allUnavailableDescription
            : trimmedQuery
              ? copy.noSearchResultsDescription
              : copy.emptyDescription
        }
        emptyKeyword={trimmedQuery || undefined}
        emptyTitle={
          allUnavailable
            ? copy.allUnavailableTitle
            : trimmedQuery
              ? copy.noSearchResultsTitle
              : copy.emptyTitle
        }
        error={loadError}
        errorTitle={copy.errorTitle}
        filters={(
          <form className="flex w-full min-w-0 flex-wrap items-center gap-2" onSubmit={submitSearch} role="search">
            <div className="relative min-w-0 flex-1">
              <Search aria-hidden="true" className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--sdk-color-text-muted)]" />
              <Input
                aria-label={copy.searchLabel}
                className="pl-9 pr-9"
                onChange={(event) => setSearchInput(event.target.value)}
                // Escape clears the box and restores the unfiltered list, which
                // is the same gesture as the reset button without moving the
                // pointer off the field the operator is typing in.
                onKeyDown={(event) => {
                  if (event.key === "Escape" && searchInput.length > 0) {
                    event.stopPropagation();
                    resetSearch();
                  }
                }}
                placeholder={copy.searchPlaceholder}
                value={searchInput}
              />
              {searchInput.length > 0 ? (
                <button
                  aria-label={copy.searchReset}
                  className="absolute right-2 top-1/2 flex h-6 w-6 -translate-y-1/2 items-center justify-center rounded-full text-[var(--sdk-color-text-muted)] hover:bg-[var(--sdk-color-surface-panel-muted)] hover:text-[var(--sdk-color-text-primary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--sdk-color-border-focus)]"
                  onClick={resetSearch}
                  type="button"
                >
                  <X aria-hidden="true" className="h-3.5 w-3.5" />
                </button>
              ) : null}
            </div>
            <Button disabled={loading} size="sm" type="submit" variant="outline">
              {copy.searchAction}
            </Button>
            {unavailableCount > 0 ? (
              <label className="flex items-center gap-1.5 whitespace-nowrap text-xs text-[var(--sdk-color-text-secondary)]">
                <input
                  checked={hideUnavailable}
                  className="h-3.5 w-3.5 accent-[var(--sdk-color-brand-primary)]"
                  onChange={(event) => setHideUnavailable(event.target.checked)}
                  type="checkbox"
                />
                {formatUserPickerTemplate(copy.hideUnavailable, { count: unavailableCount })}
              </label>
            ) : null}
          </form>
        )}
        getItemId={(user) => user.id}
        getItemLabel={(user) => user.displayName}
        items={[...visibleItems]}
        layout="list"
        loading={loading}
        loadingLabel={copy.loadingLabel}
        onConfirm={() => void confirmSelection()}
        onOpenChange={(next) => { if (!confirming) onOpenChange(next); }}
        onSelectedIdsChange={handleSelectedIdsChange}
        open={open}
        renderItem={({ item, selected, toggleSelection }) => {
          const unavailableReason = resolveUnavailableReason(item.id);
          return (
            <UserPickerRow
              unavailableReason={unavailableReason}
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
        // The footer carries the pager, the selection state and the actions in
        // one pinned band. Rendering the pager as the last row of the scrolling
        // body pushed it below the fold on a full page of members, so an
        // operator had to scroll to the end of the list to change pages while
        // the confirm action stayed pinned at the bottom — two different
        // controls for one paged list living in two different regions.
        slotProps={{
          // The kernel sizes the content box for every picker; this surface asks
          // for the taller share it needs (see `PICKER_CONTENT_VIEWPORT_SHARE`).
          // Only height/maxHeight are overridden, so the kernel keeps owning the
          // width share, the border and the background.
          content: { style: PICKER_CONTENT_VIEWPORT_SHARE },
          footer: {
            // The kernel footer is replaced, not decorated: the pager needs its
            // own full-width row above the summary/actions row, and the kernel's
            // own row is a single wrapping flex line that cannot host it.
            children: (
              <div className="flex w-full min-w-0 flex-col gap-2" data-sdk-region="user-picker-footer">
                {/*
                 * Rows the host could not add on the previous confirm. They come
                 * back selected, but the operator must be told why; otherwise a
                 * reopened dialog just looks like it remembered the choice.
                 */}
                {failedEntries.length > 0 ? (
                  <div
                    className="rounded-[var(--sdk-radius-panel)] border border-[var(--sdk-color-state-danger)] bg-[color-mix(in_srgb,var(--sdk-color-state-danger)_10%,transparent)] px-3 py-2"
                    data-sdk-region="user-picker-outcome"
                    role="status"
                  >
                    <p className="text-sm font-medium text-[var(--sdk-color-state-danger)]">
                      {formatUserPickerTemplate(copy.partialFailureTitle, { count: failedEntries.length })}
                    </p>
                    <ul className="mt-1 space-y-0.5">
                      {failedEntries.map((entry) => (
                        <li
                          className="truncate text-xs text-[var(--sdk-color-text-secondary)]"
                          key={entry.user.id}
                          title={`${entry.user.displayName}：${entry.reason}`}
                        >
                          {entry.user.displayName}：{entry.reason}
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}

                {confirmError ? (
                  <div
                    className="rounded-[var(--sdk-radius-panel)] border border-[var(--sdk-color-state-danger)] bg-[color-mix(in_srgb,var(--sdk-color-state-danger)_10%,transparent)] px-3 py-2 text-sm text-[var(--sdk-color-state-danger)]"
                    data-sdk-region="user-picker-confirm-error"
                    role="alert"
                  >
                    {confirmError}
                  </div>
                ) : null}

                {/*
                 * The picked set, listed explicitly. Selection survives paging and
                 * search, so without this an operator cannot see — or undo — a
                 * person they picked three pages ago.
                 */}
                {selectedUserList.length > 0 ? (
                  <section
                    aria-label={formatUserPickerTemplate(copy.selectedListTitle, { count: selectedUserList.length })}
                    className="max-h-24 overflow-y-auto"
                    data-sdk-region="user-picker-selected"
                  >
                    <ul className="flex flex-wrap gap-1.5">
                      {selectedUserList.map((user) => (
                        <li key={user.id}>
                          <button
                            aria-label={formatUserPickerTemplate(copy.removeSelection, { name: user.displayName })}
                            className="inline-flex max-w-[14rem] items-center gap-1 rounded-full border border-[var(--sdk-color-brand-primary)] bg-[var(--sdk-color-brand-primary-soft)] px-2 py-0.5 text-xs text-[var(--sdk-color-brand-primary)] hover:brightness-95 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--sdk-color-border-focus)]"
                            onClick={() => removeSelected(user.id)}
                            type="button"
                          >
                            <span className="truncate">{user.displayName}</span>
                            <X aria-hidden="true" className="h-3 w-3 shrink-0" />
                          </button>
                        </li>
                      ))}
                    </ul>
                  </section>
                ) : null}

                <div className="min-w-0" data-sdk-region="user-picker-footer-pager">
                  <CatalogPagination
                    busy={loading}
                    copy={copy.pagination}
                    onPageChange={changePage}
                    pageInfo={pageInfo}
                  />
                </div>
                <PickerSelectionFooter
                  cancelLabel={copy.cancel}
                  clearLabel={copy.clear}
                  confirmDisabled={selectedCount === 0 || confirming}
                  confirmLabel={selectedCount > 0 && selectionMode === "multiple"
                    ? formatUserPickerTemplate(copy.confirmCount, { count: selectedCount })
                    : copy.confirm}
                  confirmLoading={confirmLoading || confirming}
                  onCancel={() => { if (!confirming) onOpenChange(false); }}
                  onClear={clearSelection}
                  onConfirm={() => void confirmSelection()}
                  showClear={selectedCount > 0}
                  summary={selectedCount > 0
                    ? formatUserPickerTemplate(copy.selectedSummary, { count: selectedCount })
                    : copy.noneSelected}
                />
              </div>
            ),
          },
        }}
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
                error={
                  (createSubmitAttempted || createDraft.username.length > 0) && usernameMissing
                    ? copy.createUsernameRequired
                    : usernameInvalid
                      ? copy.usernameInvalid
                      : identityIssue?.field === "username"
                        ? identityIssue.message
                        : identityChecking && createDraft.username.trim().length > 0
                          ? copy.identityChecking
                          : undefined
                }
                label={copy.createUsername}
                onChange={(username) => setCreateDraft((current) => ({ ...current, username }))}
                required
                value={createDraft.username}
              />
              <PickerTextField
                error={
                  emailInvalid
                    ? copy.emailInvalid
                    : identityIssue?.field === "email"
                      ? identityIssue.message
                      : undefined
                }
                label={copy.createEmail}
                onChange={(email) => setCreateDraft((current) => ({ ...current, email }))}
                value={createDraft.email ?? ""}
              />
              <PickerTextField
                error={
                  phoneInvalid
                    ? copy.phoneInvalid
                    : identityIssue?.field === "phone"
                      ? identityIssue.message
                      : undefined
                }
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
            <Button
              // A definite error is already spelled out under its field, so the
              // action is disabled to match: an enabled button that silently
              // refuses to submit reads as a broken form.
              disabled={creating || createBlocked}
              loading={creating}
              onClick={() => void submitCreate()}
              type="button"
            >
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
  unavailableReason,
  item,
  onToggle,
  selected,
  selectionMode,
}: {
  /** Host explanation for why this row cannot be picked; `undefined` means it can. */
  unavailableReason?: string;
  item: SdkworkIamUserPickerUser;
  onToggle: () => void;
  selected: boolean;
  selectionMode: SdkworkIamUserPickerSelectionMode;
}) {
  const secondary = [item.username ? `@${item.username}` : undefined, item.email ?? item.phone ?? item.userId]
    .filter((value): value is string => Boolean(value))
    .join(" · ");
  const initials = item.displayName.trim().slice(0, 1).toUpperCase() || "?";
  const disabled = unavailableReason !== undefined;

  return (
    <div
      aria-checked={selected}
      aria-disabled={disabled || undefined}
      // The reason is part of the row's accessible name: a screen-reader user
      // must learn why the row is inert, which `aria-disabled` alone never says.
      aria-label={[item.displayName, unavailableReason].filter(Boolean).join("，")}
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
        <span
          // A badge, not bare grey text: on an inert row the reason is the only
          // thing that explains the row, so it has to read as a label rather than
          // as de-emphasised metadata that operators skip over.
          className="shrink-0 whitespace-nowrap rounded-full border border-[var(--sdk-color-border-default)] bg-[var(--sdk-color-surface-panel-muted)] px-2 py-0.5 text-xs text-[var(--sdk-color-text-secondary)]"
          data-sdk-region="user-picker-row-reason"
        >
          {unavailableReason}
        </span>
      ) : null}
    </div>
  );
}

/**
 * Reads the identity field a create error is about, when the host tagged it.
 *
 * The host attaches `field` to a duplicate-identity error so the picker can put
 * the message under the right input instead of in a generic banner above the
 * form, where the operator has to guess which value was rejected.
 */
function resolveIdentityFieldOf(error: unknown): SdkworkIamUserPickerIdentityField | undefined {
  if (!error || typeof error !== "object") {
    return undefined;
  }
  const field = (error as { field?: unknown }).field;
  return field === "username" || field === "email" || field === "phone" ? field : undefined;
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
