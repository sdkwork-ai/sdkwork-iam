import { useCallback, useEffect, useMemo, useState } from "react";
import { ShieldCheck, UserPlus, UserRound } from "lucide-react";
import {
  SdkworkIamUserPickerDialog,
  type SdkworkIamUserPickerCopy,
  type SdkworkIamUserPickerCreateDraft,
  type SdkworkIamUserPickerPage,
  type SdkworkIamUserPickerQuery,
  type SdkworkIamUserPickerUser,
} from "@sdkwork/iam-pc-admin-core";
import {
  Button,
  Modal,
  ModalBody,
  ModalContent,
  ModalDescription,
  ModalFooter,
  ModalHeader,
  ModalTitle,
  StatusBadge,
  StatusNotice,
} from "@sdkwork/ui-pc-react";

import { useSdkworkIamOrganizationAdminMessages } from "../i18n";
import type { SdkworkIamOrganizationAdminMessages } from "../types/organization-admin-messages";
import type {
  SdkworkIamOrganizationSuperAdmin,
  SdkworkIamOrganizationSuperAdminCandidate,
  SdkworkIamOrganizationSuperAdminUserDraft,
} from "../types/organization-admin-types";

type SuperAdminCopy = SdkworkIamOrganizationAdminMessages["superAdmin"];

export interface OrganizationSuperAdminDialogProps {
  /** Inline user creation requires `iam.users.create` on the host session. */
  createUserAllowed: boolean;
  /** True while the host is still reading the current super administrator. */
  loading?: boolean;
  /** Localized failure of the initial current-super-administrator read. */
  loadError?: string;
  /** The organization the handover targets; already loaded by the workspace. */
  organizationId: string;
  organizationName: string;
  onClose: () => void;
  /** Creates the not-yet-registered account and returns it for selection. */
  onCreateCandidate: (
    draft: SdkworkIamOrganizationSuperAdminUserDraft,
  ) => Promise<SdkworkIamOrganizationSuperAdminCandidate>;
  /** Applies certification for this organization only. */
  onCertificationChange?: (certified: boolean) => Promise<SdkworkIamOrganizationSuperAdmin>;
  /** One server page of selectable users for the child picker dialog. */
  onLoadCandidates: (query: SdkworkIamUserPickerQuery) => Promise<SdkworkIamUserPickerPage>;
  /** Retries the initial current-super-administrator read after a failure. */
  onRetryLoad?: () => void;
  /** Applies the handover; resolves the persisted super administrator. */
  onSave: (userId: string) => Promise<SdkworkIamOrganizationSuperAdmin>;
  open: boolean;
  /** Current super administrator, when the workspace already loaded it. */
  superAdmin?: SdkworkIamOrganizationSuperAdmin;
}

/**
 * Organization super-administrator management dialog.
 *
 * The first dialog presents the current state (current owner or the unset
 * state) and the certification switch. Selecting or replacing the owner opens
 * a separate user-selector dialog; that picker owns search, paging, optional
 * inline user creation and the final save action. Keeping the two layers
 * separate means the operator can read the current owner without the list
 * pushing the certification controls off screen, and can close the selector
 * without leaving the management dialog.
 */
export function OrganizationSuperAdminDialog({
  createUserAllowed,
  loading = false,
  loadError,
  organizationId,
  organizationName,
  onClose,
  onCreateCandidate,
  onCertificationChange,
  onLoadCandidates,
  onRetryLoad,
  onSave,
  open,
  superAdmin,
}: OrganizationSuperAdminDialogProps) {
  const messages = useSdkworkIamOrganizationAdminMessages();
  const copy = messages.superAdmin;
  const [pickerOpen, setPickerOpen] = useState(false);
  const [savedSuperAdmin, setSavedSuperAdmin] = useState<SdkworkIamOrganizationSuperAdmin>();
  // Statuses of the rows the child picker most recently loaded, keyed by user
  // id, so inactive accounts and the current owner can be rendered inert with a
  // reason instead of silently failing after selection.
  const [candidateStatuses, setCandidateStatuses] = useState<Record<string, string | undefined>>({});
  const [changingCertification, setChangingCertification] = useState(false);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();

  const current = savedSuperAdmin ?? superAdmin;
  const currentUserId = current?.assigned ? current.userId ?? undefined : undefined;
  const certified = current?.certified === true;
  const loadingCurrent = loading && !current;
  const failedToLoad = !loading && Boolean(loadError) && !current;

  // Every opening starts from the organization's server snapshot and a closed
  // picker so a previous handover cannot leak into the next organization.
  useEffect(() => {
    setPickerOpen(false);
    setSavedSuperAdmin(undefined);
    setCandidateStatuses({});
    setChangingCertification(false);
    setError(undefined);
    setNotice(undefined);
  }, [open, organizationId]);

  const loadCandidates = useCallback(async (query: SdkworkIamUserPickerQuery) => {
    const page = await onLoadCandidates(query);
    setCandidateStatuses((existing) => {
      let changed = false;
      const next = { ...existing };
      for (const user of page.items) {
        if (next[user.id] !== user.status) {
          next[user.id] = user.status;
          changed = true;
        }
      }
      return changed ? next : existing;
    });
    return page;
  }, [onLoadCandidates]);

  const unavailableReasons = useMemo(() => {
    const reasons: Record<string, string> = {};
    for (const [id, status] of Object.entries(candidateStatuses)) {
      if (id === currentUserId) {
        continue;
      }
      if (!isActiveCandidateStatus(status)) {
        reasons[id] = copy.picker.unavailableDisabledUser;
      }
    }
    if (currentUserId) {
      reasons[currentUserId] = copy.picker.alreadySelected;
    }
    return reasons;
  }, [candidateStatuses, copy.picker, currentUserId]);

  const pickerCopy = useMemo<SdkworkIamUserPickerCopy>(() => ({
    ...copy.picker,
    allUnavailableDescription: formatTemplate(copy.picker.allUnavailableDescription, {
      name: organizationName,
    }),
    description: formatTemplate(copy.picker.description, { name: organizationName }),
    pagination: {
      next: messages.pagination.next,
      pageSize: messages.pagination.pageSize,
      previous: messages.pagination.previous,
      total: messages.pagination.total,
    },
  }), [copy.picker, messages.pagination, organizationName]);

  const openPicker = () => {
    setError(undefined);
    setNotice(undefined);
    setCandidateStatuses({});
    setPickerOpen(true);
  };

  const saveSelection = async (users: readonly SdkworkIamUserPickerUser[]) => {
    const picked = users[0];
    if (!picked) {
      return;
    }
    setError(undefined);
    setNotice(undefined);
    try {
      const assigned = await onSave(picked.id);
      setSavedSuperAdmin(assigned);
      setNotice(formatTemplate(copy.assignedNoticeTemplate, {
        name: assigned.displayName || assigned.username || picked.displayName || picked.username || "",
        username: assigned.username || picked.username || "",
      }));
    } catch (saveError) {
      // The picker catches a rejected confirm promise and renders the message
      // in its own footer, keeping the operator's selection while they retry.
      throw new Error(resolveSaveError(saveError, copy));
    }
  };

  const createCandidate = createUserAllowed
    ? async (draft: SdkworkIamUserPickerCreateDraft) => {
      const created = await onCreateCandidate({
        displayName: draft.displayName,
        email: draft.email,
        initialPassword: draft.initialPassword,
        phone: draft.phone,
        username: draft.username,
      });
      return toPickerUser(created);
    }
    : undefined;

  const describeCreateError = (createError: unknown) => resolveCreateError(createError, copy);

  const changeCertification = async (desired: boolean) => {
    if (
      !onCertificationChange
      || changingCertification
      || certified === desired
      || (!desired && !current?.assigned)
    ) {
      return;
    }
    setChangingCertification(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const updated = await onCertificationChange(desired);
      setSavedSuperAdmin(updated);
      setNotice(
        desired
          ? messages.notices.organizationCertified
          : messages.notices.organizationCertificationRevoked,
      );
    } catch (reason) {
      setError(resolveCertificationError(reason, copy));
    } finally {
      setChangingCertification(false);
    }
  };

  return (
    <>
      <Modal
        onOpenChange={(next) => {
          if (!next && !pickerOpen) {
            onClose();
          }
        }}
        open={open}
      >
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
            {/* Announce the result to assistive technology; the dialog stays
                open so the operator can continue with certification. */}
            {error ? <StatusNotice role="alert" tone="danger">{error}</StatusNotice> : null}
            {notice ? <StatusNotice role="status" tone="success">{notice}</StatusNotice> : null}

            {loadingCurrent ? (
              <section
                aria-busy="true"
                aria-label={copy.currentTitle}
                className="rounded-[var(--sdk-radius-control)] border border-[var(--sdk-color-border-default)] bg-[var(--sdk-color-surface-panel-muted)] p-4"
              >
                <p className="text-sm text-[var(--sdk-color-text-muted)]" role="status">
                  {copy.loadingCurrent}
                </p>
              </section>
            ) : failedToLoad ? (
              <section
                aria-label={copy.currentTitle}
                className="flex flex-col gap-3 rounded-[var(--sdk-radius-control)] border border-[var(--sdk-color-border-default)] p-4"
              >
                <StatusNotice role="alert" tone="danger">{loadError}</StatusNotice>
                {onRetryLoad ? (
                  <div className="flex justify-end">
                    <Button onClick={onRetryLoad} size="sm" type="button" variant="outline">
                      {copy.retry}
                    </Button>
                  </div>
                ) : null}
              </section>
            ) : current?.assigned && currentUserId ? (
              <section
                aria-label={copy.currentTitle}
                className="rounded-[var(--sdk-radius-control)] border border-[var(--sdk-color-border-default)] bg-[var(--sdk-color-surface-panel-muted)] p-4"
              >
                <p className="text-xs font-semibold uppercase tracking-wide text-[var(--sdk-color-text-muted)]">
                  {copy.currentTitle}
                </p>
                <div className="mt-2 flex flex-wrap items-start justify-between gap-3">
                  <div className="flex min-w-0 items-start gap-3">
                    <span
                      aria-hidden="true"
                      className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full border border-[var(--sdk-color-border-default)] bg-[var(--sdk-color-surface-panel)] text-[var(--sdk-color-text-secondary)]"
                    >
                      <UserRound className="h-4 w-4" />
                    </span>
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-sm font-semibold text-[var(--sdk-color-text-primary)]">
                          {current.displayName || current.username || current.userId}
                        </span>
                        <StatusBadge label={copy.currentBadge} showIcon status="active" />
                      </div>
                      <p className="mt-0.5 break-all text-xs text-[var(--sdk-color-text-muted)]">
                        {[current.username, current.email, current.phone].filter(Boolean).join(" · ")}
                      </p>
                    </div>
                  </div>
                  <Button onClick={openPicker} size="sm" type="button" variant="outline">
                    <UserPlus aria-hidden="true" className="h-3.5 w-3.5" />
                    {copy.replaceAction}
                  </Button>
                </div>
                <p className="mt-3 text-sm text-[var(--sdk-color-text-muted)]">{copy.replaceHint}</p>
                <p className="mt-1 text-xs text-[var(--sdk-color-text-muted)]">{copy.handoverWarning}</p>
              </section>
            ) : (
              <section
                aria-label={copy.currentTitle}
                className="rounded-[var(--sdk-radius-control)] border border-dashed border-[var(--sdk-color-border-default)] p-4"
              >
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="flex min-w-0 items-start gap-3">
                    <span
                      aria-hidden="true"
                      className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full border border-[var(--sdk-color-border-default)] bg-[var(--sdk-color-surface-panel-muted)] text-[var(--sdk-color-brand-primary)]"
                    >
                      <UserPlus className="h-4 w-4" />
                    </span>
                    <div className="min-w-0">
                      <p className="text-sm font-semibold text-[var(--sdk-color-text-primary)]">
                        {copy.currentTitle}
                      </p>
                      <p className="mt-1 text-sm text-[var(--sdk-color-text-muted)]">
                        {copy.emptyCurrentNotice}
                      </p>
                    </div>
                  </div>
                  <Button onClick={openPicker} type="button">
                    <UserPlus aria-hidden="true" className="h-4 w-4" />
                    {copy.selectAction}
                  </Button>
                </div>
              </section>
            )}

            {onCertificationChange ? (
              <section
                aria-labelledby="organization-certification-title"
                className="rounded-[var(--sdk-radius-control)] border border-[var(--sdk-color-border-default)] p-4"
              >
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="min-w-0 flex-1">
                    <h3 className="text-sm font-semibold" id="organization-certification-title">
                      {copy.certificationTitle}
                    </h3>
                    <p className="mt-1 text-xs text-[var(--sdk-color-text-muted)]">
                      {copy.certificationDescription}
                    </p>
                  </div>
                  <StatusBadge
                    label={certified ? copy.certifiedBadge : copy.uncertifiedBadge}
                    status={certified ? "active" : "unknown"}
                  />
                </div>
                <p className="mt-2 text-xs text-[var(--sdk-color-text-muted)]">{copy.delegationNotice}</p>
                {!current?.assigned ? (
                  <p className="mt-1 text-xs" role="status">{copy.superAdminRequired}</p>
                ) : null}
                <Button
                  className="mt-3"
                  disabled={!current?.assigned || loading}
                  loading={changingCertification}
                  onClick={() => void changeCertification(!certified)}
                  type="button"
                  variant={certified ? "outline" : "primary"}
                >
                  {changingCertification
                    ? copy.certifying
                    : certified
                      ? copy.revokeCertification
                      : copy.certify}
                </Button>
              </section>
            ) : null}
          </ModalBody>

          <ModalFooter>
            <Button onClick={onClose} type="button" variant="secondary">
              {messages.common.close}
            </Button>
          </ModalFooter>
        </ModalContent>
      </Modal>

      {pickerOpen ? (
        <SdkworkIamUserPickerDialog
          copy={pickerCopy}
          createUser={createCandidate}
          describeCreateError={describeCreateError}
          loadUsers={loadCandidates}
          onConfirm={saveSelection}
          onOpenChange={setPickerOpen}
          open={pickerOpen}
          selectionMode="single"
          unavailableReasons={unavailableReasons}
        />
      ) : null}
    </>
  );
}

/** Maps a loaded candidate onto the shared user-picker row shape. */
function toPickerUser(candidate: SdkworkIamOrganizationSuperAdminCandidate): SdkworkIamUserPickerUser {
  return {
    displayName: candidate.displayName || candidate.username || candidate.id,
    email: candidate.email ?? undefined,
    id: candidate.id,
    phone: candidate.phone ?? undefined,
    status: candidate.status ?? undefined,
    username: candidate.username,
  };
}

function isActiveCandidateStatus(status: string | undefined): boolean {
  const normalized = status?.trim().toLowerCase();
  return normalized === undefined || normalized === "" || normalized === "active" || normalized === "1";
}

function formatTemplate(template: string, values: Record<string, string>): string {
  return Object.entries(values).reduce(
    (result, [key, value]) => result.replaceAll(`{${key}}`, value),
    template,
  );
}

function resolveSaveError(error: unknown, copy: SuperAdminCopy): string {
  const message = error instanceof Error ? error.message.trim() : "";
  if (!message || /internal error|internal server error|50001/iu.test(message)) {
    return copy.saveError;
  }
  if (/not an active user/iu.test(message)) {
    return copy.inactiveUserError;
  }
  if (/must be active and verified/iu.test(message)) {
    return copy.organizationIneligibleError;
  }
  if (/role is not materialized/iu.test(message)) {
    return copy.roleMissingError;
  }
  if (/permission|forbidden|unauthorized/iu.test(message)) {
    return copy.permissionError;
  }
  return message;
}

function resolveCertificationError(error: unknown, copy: SuperAdminCopy): string {
  const message = error instanceof Error ? error.message.trim() : "";
  if (!message || /internal error|internal server error|50001/iu.test(message)) {
    return copy.saveError;
  }
  if (/assign a super administrator/iu.test(message)) {
    return copy.superAdminRequired;
  }
  if (/permission|forbidden|unauthorized/iu.test(message)) {
    return copy.permissionError;
  }
  return message;
}

function resolveCreateError(error: unknown, copy: SuperAdminCopy): string {
  const message = error instanceof Error ? error.message.trim() : "";
  if (!message || /internal error|internal server error|50001/iu.test(message)) {
    return copy.picker.createFailed;
  }
  if (/email/iu.test(message)) {
    return copy.picker.emailTaken;
  }
  if (/phone/iu.test(message)) {
    return copy.picker.phoneTaken;
  }
  if (/username|already exists|conflict/iu.test(message)) {
    return copy.picker.usernameTaken;
  }
  if (/permission|forbidden|unauthorized/iu.test(message)) {
    return copy.permissionError;
  }
  return message;
}

export default OrganizationSuperAdminDialog;
