import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { Search, ShieldCheck, UserPlus } from "lucide-react";

import {
  Button,
  Input,
  Modal,
  ModalBody,
  ModalContent,
  ModalDescription,
  ModalFooter,
  ModalHeader,
  ModalTitle,
  SegmentedControl,
  StatusBadge,
  StatusNotice,
} from "@sdkwork/ui-pc-react";

import { useSdkworkIamOrganizationAdminMessages } from "../i18n";
import type {
  SdkworkIamOrganizationSuperAdmin,
  SdkworkIamOrganizationSuperAdminCandidate,
  SdkworkIamOrganizationSuperAdminUserDraft,
} from "../types/organization-admin-types";

/** Debounce before the picker asks the server again. */
const SEARCH_DEBOUNCE_MS = 300;
/// Usernames are the account handle, so the picker keeps them to the same safe
/// shape the organization drawer uses for its business codes.
const USERNAME_PATTERN = /^[A-Za-z0-9][A-Za-z0-9_.@-]{0,63}$/u;
const USERNAME_MAX_LENGTH = 64;
const DISPLAY_NAME_MAX_LENGTH = 64;
const EMAIL_PATTERN = /^[^\s@]+@[^\s@]+\.[^\s@]+$/u;
const PHONE_PATTERN = /^[+()0-9][0-9+()\s-]{3,31}$/u;
const INITIAL_PASSWORD_MIN_LENGTH = 8;

type DialogMode = "select" | "create";

const emptyUserDraft = (): SdkworkIamOrganizationSuperAdminUserDraft => ({
  displayName: "",
  email: "",
  initialPassword: "",
  phone: "",
  username: "",
});

export interface OrganizationSuperAdminDialogProps {
  /** Inline user creation requires `iam.users.create` on the host session. */
  createUserAllowed: boolean;
  /** The organization the handover targets; already loaded by the workspace. */
  organizationName: string;
  organizationId: string;
  onClose: () => void;
  /** Creates the not-yet-registered account and returns it for selection. */
  onCreateCandidate: (
    draft: SdkworkIamOrganizationSuperAdminUserDraft,
  ) => Promise<SdkworkIamOrganizationSuperAdminCandidate>;
  /** Applies the handover; resolves the persisted super administrator. */
  onSave: (userId: string) => Promise<SdkworkIamOrganizationSuperAdmin>;
  /** Applies certification for this organization only. */
  onCertificationChange?: (certified: boolean) => Promise<SdkworkIamOrganizationSuperAdmin>;
  /** Server-side user search used by the picker. */
  onSearchCandidates: (query: string) => Promise<readonly SdkworkIamOrganizationSuperAdminCandidate[]>;
  open: boolean;
  /** Current super administrator, when the workspace already loaded it. */
  superAdmin?: SdkworkIamOrganizationSuperAdmin;
}

/**
 * Organization super-administrator picker.
 *
 * Two paths live in one dialog because they answer the same question ("who runs
 * this organization's enterprise console?"): pick an already registered person,
 * or register the person first and pick them. The create path deliberately
 * creates the account and then hands control back to the select path, so the
 * operator always confirms the final appointment — a failed handover leaves a
 * normal user account behind instead of a half-appointed administrator.
 */
export function OrganizationSuperAdminDialog({
  createUserAllowed,
  organizationId,
  organizationName,
  onClose,
  onCreateCandidate,
  onCertificationChange,
  onSave,
  onSearchCandidates,
  open,
  superAdmin,
}: OrganizationSuperAdminDialogProps) {
  const messages = useSdkworkIamOrganizationAdminMessages();
  const copy = messages.superAdmin;
  const [mode, setMode] = useState<DialogMode>("select");
  const [searchTerm, setSearchTerm] = useState("");
  const [candidates, setCandidates] = useState<readonly SdkworkIamOrganizationSuperAdminCandidate[]>([]);
  const [selectedUserId, setSelectedUserId] = useState<string>();
  const [searching, setSearching] = useState(false);
  const [creating, setCreating] = useState(false);
  const [saving, setSaving] = useState(false);
  const [changingCertification, setChangingCertification] = useState(false);
  const [userDraft, setUserDraft] = useState<SdkworkIamOrganizationSuperAdminUserDraft>(emptyUserDraft);
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  // Reads the latest search callback without restarting the debounce timer when
  // the host re-creates it on every render.
  const searchRef = useRef(onSearchCandidates);
  searchRef.current = onSearchCandidates;

  const currentUserId = superAdmin?.assigned ? superAdmin.userId ?? undefined : undefined;
  const certified = superAdmin?.certified === true;
  const certificationTarget = useRef(superAdmin);
  certificationTarget.current = superAdmin;
  const selectedCandidate = useMemo(
    () => candidates.find((candidate) => candidate.id === selectedUserId),
    [candidates, selectedUserId],
  );
  // Appointing the person who already holds the role is a no-op the backend
  // accepts idempotently; the primary action still reads as "already set".
  const unchanged = Boolean(currentUserId && selectedUserId === currentUserId);

  const runSearch = useCallback(async (query: string) => {
    setSearching(true);
    setError(undefined);
    try {
      setCandidates(await searchRef.current(query));
    } catch {
      setCandidates([]);
      setError(copy.searchError);
    } finally {
      setSearching(false);
    }
  }, [copy.searchError]);

  // Reset per opening so a previous handover's pick cannot leak into the next
  // organization's dialog.
  useEffect(() => {
    if (!open) return;
    setMode("select");
    setSearchTerm("");
    setCandidates([]);
    setSelectedUserId(undefined);
    setUserDraft(emptyUserDraft());
    setSubmitAttempted(false);
    setChangingCertification(false);
    setError(undefined);
    setNotice(undefined);
  }, [open, organizationId]);

  // One debounced server search covers both the first page on open and every
  // keystroke, so the picker never issues a request per character and a
  // superseded term is cancelled with its timer.
  useEffect(() => {
    if (!open) return;
    const handle = setTimeout(() => {
      void runSearch(searchTerm.trim());
    }, SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(handle);
  }, [open, runSearch, searchTerm]);

  useEffect(() => {
    if (!open || selectedUserId || !currentUserId) return;
    setSelectedUserId(currentUserId);
  }, [currentUserId, open, selectedUserId]);

  const usernameError = !userDraft.username.trim()
    ? copy.createUsernameRequired
    : !USERNAME_PATTERN.test(userDraft.username.trim())
      ? copy.createUsernameInvalid
      : undefined;
  const displayNameError = userDraft.displayName.trim() ? undefined : copy.createDisplayNameRequired;
  const emailError = userDraft.email?.trim() && !EMAIL_PATTERN.test(userDraft.email.trim())
    ? copy.createEmailInvalid
    : undefined;
  const phoneError = userDraft.phone?.trim() && !PHONE_PATTERN.test(userDraft.phone.trim())
    ? copy.createPhoneInvalid
    : undefined;
  const passwordError = userDraft.initialPassword && userDraft.initialPassword.length < INITIAL_PASSWORD_MIN_LENGTH
    ? copy.createPasswordTooShort
    : undefined;
  const createFormValid = !usernameError && !displayNameError && !emailError && !phoneError && !passwordError;

  /**
   * Registers the person and lands on the select path with them chosen.
   *
   * The account creation is its own request: if it succeeds the operator keeps
   * the account and can retry the appointment; if it fails nothing is appointed.
   */
  const submitCreateUser = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setSubmitAttempted(true);
    if (!createFormValid) return;
    setCreating(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const created = await onCreateCandidate({
        displayName: userDraft.displayName.trim(),
        email: userDraft.email?.trim() || undefined,
        initialPassword: userDraft.initialPassword || undefined,
        phone: userDraft.phone?.trim() || undefined,
        username: userDraft.username.trim(),
      });
      setCandidates((current) => [
        created,
        ...current.filter((candidate) => candidate.id !== created.id),
      ]);
      setSelectedUserId(created.id);
      setMode("select");
      setSubmitAttempted(false);
      setNotice(copy.createdNoticeTemplate.replace("{name}", created.displayName || created.username));
    } catch (createError) {
      setError(toErrorMessage(createError, copy.createError));
    } finally {
      setCreating(false);
    }
  };

  const submitSelection = async () => {
    if (!selectedUserId) {
      setError(copy.selectRequired);
      return;
    }
    setSaving(true);
    setError(undefined);
    setNotice(undefined);
    try {
      await onSave(selectedUserId);
      onClose();
    } catch (saveError) {
      setError(toErrorMessage(saveError, copy.saveError));
    } finally {
      setSaving(false);
    }
  };

  const changeCertification = async (desired: boolean) => {
    if (!onCertificationChange || changingCertification || saving || certificationTarget.current?.certified === desired || (!desired && !superAdmin?.assigned)) return;
    setChangingCertification(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const updated = await onCertificationChange(desired);
      certificationTarget.current = updated;
    } catch (reason) {
      setError(toErrorMessage(reason, messages.common.operationError));
    } finally {
      setChangingCertification(false);
    }
  };

  const switchMode = (value: string) => {
    if (value !== "select" && value !== "create") return;
    setMode(value);
    setError(undefined);
    if (value === "create" && !userDraft.username && searchTerm.trim()) {
      // Carry the operator's typed search into the create form: they searched
      // for someone who is not registered, so the search term is their handle.
      setUserDraft((current) => ({ ...current, username: searchTerm.trim() }));
    }
  };

  return (
    <Modal onOpenChange={(next) => { if (!next) onClose(); }} open={open}>
      <ModalContent data-sdk-ui="iam-organization-super-admin-dialog" size="md">
        <ModalHeader>
          <div className="flex items-start gap-3">
            <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-[var(--sdk-color-border-default)] bg-[var(--sdk-color-surface-panel-muted)] text-[var(--sdk-color-brand-primary)]">
              <ShieldCheck aria-hidden="true" className="h-5 w-5" />
            </span>
            <div className="flex min-w-0 flex-col gap-1">
              <ModalTitle>{copy.title}</ModalTitle>
              <ModalDescription>
                {copy.descriptionTemplate.replace("{name}", organizationName)}
              </ModalDescription>
            </div>
          </div>
        </ModalHeader>

        <ModalBody className="flex flex-col gap-4">
          {/* Announce the failure to assistive technology; the dialog stays open
              so the operator can correct the pick instead of losing the work. */}
          {error ? <StatusNotice role="alert" tone="danger">{error}</StatusNotice> : null}
          {notice ? <StatusNotice role="status" tone="success">{notice}</StatusNotice> : null}

              {superAdmin?.assigned ? (
            <section
              aria-label={copy.currentTitle}
              className="rounded-[var(--sdk-radius-control)] border border-[var(--sdk-color-border-default)] bg-[var(--sdk-color-surface-panel-muted)] p-3"
            >
              <p className="text-xs font-semibold uppercase tracking-wide text-[var(--sdk-color-text-muted)]">
                {copy.currentTitle}
              </p>
              <div className="mt-1 flex flex-wrap items-center gap-2">
                <span className="text-sm font-semibold text-[var(--sdk-color-text-primary)]">
                  {superAdmin.displayName || superAdmin.username || superAdmin.userId}
                </span>
                {superAdmin.username ? (
                  <span className="text-sm text-[var(--sdk-color-text-muted)]">{superAdmin.username}</span>
                ) : null}
                <StatusBadge label={copy.currentBadge} showIcon status="active" />
              </div>
              {superAdmin.email ? (
                <p className="mt-1 text-sm text-[var(--sdk-color-text-muted)]">{superAdmin.email}</p>
              ) : null}
              <p className="mt-2 text-sm text-[var(--sdk-color-text-muted)]">{copy.replaceHint}</p>
              <p className="mt-1 text-xs text-[var(--sdk-color-text-muted)]">{copy.handoverWarning}</p>
            </section>
          ) : (
            <StatusNotice tone="warning">{copy.emptyCurrentNotice}</StatusNotice>
          )}

          {onCertificationChange ? (
            <section aria-labelledby="organization-certification-title" className="rounded-[var(--sdk-radius-control)] border border-[var(--sdk-color-border-default)] p-3">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <h3 className="text-sm font-semibold" id="organization-certification-title">{copy.certificationTitle}</h3>
                  <p className="mt-1 text-xs text-[var(--sdk-color-text-muted)]">{copy.certificationDescription}</p>
                </div>
                <StatusBadge label={certified ? copy.certifiedBadge : copy.uncertifiedBadge} status={certified ? "active" : "unknown"} />
              </div>
              <p className="mt-2 text-xs text-[var(--sdk-color-text-muted)]">{copy.delegationNotice}</p>
              {!superAdmin?.assigned ? <p className="mt-1 text-xs" role="status">{copy.superAdminRequired}</p> : null}
              <Button
                className="mt-3"
                disabled={!superAdmin?.assigned || saving}
                loading={changingCertification}
                onClick={() => void changeCertification(!certified)}
                type="button"
                variant={certified ? "outline" : "primary"}
              >
                {changingCertification ? copy.certifying : certified ? copy.revokeCertification : copy.certify}
              </Button>
            </section>
          ) : null}

          <SegmentedControl
            aria-label={copy.modeLabel}
            onValueChange={switchMode}
            options={[
              { label: copy.modeSelect, value: "select" },
              ...(createUserAllowed ? [{ label: copy.modeCreate, value: "create" }] : []),
            ]}
            value={mode}
          />

          {mode === "select" ? (
            <div className="flex flex-col gap-3">
              <form
                className="flex items-center gap-2"
                onSubmit={(event) => {
                  event.preventDefault();
                  void runSearch(searchTerm.trim());
                }}
                role="search"
              >
                <label className="relative min-w-0 flex-1">
                  <span className="sr-only">{copy.searchLabel}</span>
                  <Search
                    aria-hidden="true"
                    className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--sdk-color-text-muted)]"
                  />
                  <Input
                    aria-label={copy.searchLabel}
                    className="pl-9"
                    onChange={(event) => setSearchTerm(event.target.value)}
                    placeholder={copy.searchPlaceholder}
                    value={searchTerm}
                  />
                </label>
                <Button disabled={searching} type="submit" variant="outline">
                  {copy.searchAction}
                </Button>
              </form>

              <div
                aria-busy={searching}
                aria-label={copy.candidatesLabel}
                className="max-h-64 overflow-y-auto rounded-[var(--sdk-radius-control)] border border-[var(--sdk-color-border-default)]"
                role="listbox"
              >
                {searching ? (
                  <p className="p-4 text-sm text-[var(--sdk-color-text-muted)]" role="status">
                    {copy.searching}
                  </p>
                ) : candidates.length === 0 ? (
                  <div className="flex flex-col items-start gap-2 p-4">
                    <p className="text-sm text-[var(--sdk-color-text-muted)]">{copy.noCandidates}</p>
                    {createUserAllowed ? (
                      <Button onClick={() => switchMode("create")} size="sm" type="button" variant="outline">
                        <UserPlus className="h-3.5 w-3.5" />
                        {copy.createAction}
                      </Button>
                    ) : null}
                  </div>
                ) : (
                  candidates.map((candidate) => {
                    const selected = candidate.id === selectedUserId;
                    const active = candidate.status === undefined || candidate.status === "active" || candidate.status === "1";
                    return (
                      <button
                        aria-selected={selected}
                        className={`flex w-full flex-col items-start gap-0.5 border-b border-[var(--sdk-color-border-subtle)] px-3 py-2 text-left transition-colors last:border-b-0 ${
                          selected
                            ? "bg-[var(--sdk-color-brand-primary-soft)]"
                            : "hover:bg-[var(--sdk-color-surface-panel-muted)]"
                        }`}
                        disabled={!active}
                        key={candidate.id}
                        onClick={() => setSelectedUserId(candidate.id)}
                        role="option"
                        type="button"
                      >
                        <span className="flex w-full items-center justify-between gap-2">
                          <span className="min-w-0 truncate text-sm font-medium text-[var(--sdk-color-text-primary)]">
                            {candidate.displayName}
                          </span>
                          {active ? null : (
                            <StatusBadge label={copy.inactiveBadge} showIcon status="disabled" />
                          )}
                        </span>
                        <span className="min-w-0 truncate text-xs text-[var(--sdk-color-text-muted)]">
                          {[candidate.username, candidate.email].filter(Boolean).join(" · ")}
                        </span>
                      </button>
                    );
                  })
                )}
              </div>

              {selectedCandidate ? (
                <p className="text-sm text-[var(--sdk-color-text-secondary)]">
                  {copy.selectedTemplate
                    .replace("{name}", selectedCandidate.displayName || selectedCandidate.username)
                    .replace("{username}", selectedCandidate.username)}
                </p>
              ) : (
                <p className="text-sm text-[var(--sdk-color-text-muted)]">{copy.selectRequired}</p>
              )}
            </div>
          ) : (
            <form className="flex flex-col gap-3" onSubmit={submitCreateUser}>
              <div className="grid gap-3 sm:grid-cols-2">
                <label className="flex flex-col gap-1">
                  <span className="text-sm font-medium text-[var(--sdk-color-text-primary)]">{copy.createUsername}</span>
                  <Input
                    aria-invalid={submitAttempted && Boolean(usernameError)}
                    maxLength={USERNAME_MAX_LENGTH}
                    onChange={(event) => setUserDraft((current) => ({ ...current, username: event.target.value }))}
                    placeholder={copy.createUsernamePlaceholder}
                    value={userDraft.username}
                  />
                  {submitAttempted && usernameError ? (
                    <span className="text-xs text-[var(--sdk-color-state-danger)]">{usernameError}</span>
                  ) : null}
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-sm font-medium text-[var(--sdk-color-text-primary)]">{copy.createDisplayName}</span>
                  <Input
                    aria-invalid={submitAttempted && Boolean(displayNameError)}
                    maxLength={DISPLAY_NAME_MAX_LENGTH}
                    onChange={(event) => setUserDraft((current) => ({ ...current, displayName: event.target.value }))}
                    placeholder={copy.createDisplayNamePlaceholder}
                    value={userDraft.displayName}
                  />
                  {submitAttempted && displayNameError ? (
                    <span className="text-xs text-[var(--sdk-color-state-danger)]">{displayNameError}</span>
                  ) : null}
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-sm font-medium text-[var(--sdk-color-text-primary)]">{copy.createEmail}</span>
                  <Input
                    aria-invalid={submitAttempted && Boolean(emailError)}
                    onChange={(event) => setUserDraft((current) => ({ ...current, email: event.target.value }))}
                    placeholder={copy.createEmailPlaceholder}
                    type="email"
                    value={userDraft.email ?? ""}
                  />
                  {submitAttempted && emailError ? (
                    <span className="text-xs text-[var(--sdk-color-state-danger)]">{emailError}</span>
                  ) : null}
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-sm font-medium text-[var(--sdk-color-text-primary)]">{copy.createPhone}</span>
                  <Input
                    aria-invalid={submitAttempted && Boolean(phoneError)}
                    onChange={(event) => setUserDraft((current) => ({ ...current, phone: event.target.value }))}
                    placeholder={copy.createPhonePlaceholder}
                    value={userDraft.phone ?? ""}
                  />
                  {submitAttempted && phoneError ? (
                    <span className="text-xs text-[var(--sdk-color-state-danger)]">{phoneError}</span>
                  ) : null}
                </label>
              </div>
              <label className="flex flex-col gap-1">
                <span className="text-sm font-medium text-[var(--sdk-color-text-primary)]">{copy.createPassword}</span>
                <Input
                  aria-invalid={submitAttempted && Boolean(passwordError)}
                  autoComplete="new-password"
                  onChange={(event) => setUserDraft((current) => ({ ...current, initialPassword: event.target.value }))}
                  placeholder={copy.createPasswordPlaceholder}
                  type="password"
                  value={userDraft.initialPassword ?? ""}
                />
                <span className="text-xs text-[var(--sdk-color-text-muted)]">{copy.createPasswordHint}</span>
                {submitAttempted && passwordError ? (
                  <span className="text-xs text-[var(--sdk-color-state-danger)]">{passwordError}</span>
                ) : null}
              </label>
              <div className="flex justify-end">
                <Button disabled={creating} type="submit" variant="outline">
                  <UserPlus className="h-4 w-4" />
                  {creating ? copy.creating : copy.createSubmit}
                </Button>
              </div>
            </form>
          )}
        </ModalBody>

        <ModalFooter>
          <Button onClick={onClose} type="button" variant="secondary">
            {messages.common.cancel}
          </Button>
          <Button
            disabled={mode !== "select" || !selectedUserId || unchanged}
            loading={saving}
            onClick={() => void submitSelection()}
            type="button"
          >
            <ShieldCheck className="h-4 w-4" />
            {saving ? copy.saving : unchanged ? copy.alreadyAssigned : copy.submit}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  );
}

/** Presents the thrown value, preferring an SDK problem detail over a generic message. */
function toErrorMessage(error: unknown, fallback: string): string {
  const message = error instanceof Error ? error.message.trim() : "";
  return message || fallback;
}

export default OrganizationSuperAdminDialog;
