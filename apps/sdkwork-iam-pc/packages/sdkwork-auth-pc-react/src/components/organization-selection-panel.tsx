import {
  useEffect,
  useId,
  useRef,
} from "react";
import {
  Building2,
  Loader2,
  UserRound,
} from "lucide-react";
import {
  Button,
} from "@sdkwork/ui-pc-react";
import { isLoginEligibleOrganizationId } from "@sdkwork/iam-contracts";
import type {
  SdkworkAuthOrganizationChoice,
  SdkworkAuthOrganizationSelectionChallenge,
} from "../auth-service.ts";

export interface SdkworkOrganizationSelectionPanelCopy {
  /**
   * Tenant-administration entry copy. Its absence only removes that optional
   * entry; personal and organization login never depend on it.
   */
  administration?: SdkworkOrganizationSelectionAdministrationCopy;
  cancel: string;
  certifiedLabel?: string;
  description: string;
  errorTitle: string;
  personalAccount: string;
  personalDescription: string;
  selecting: string;
  tenantLabel: string;
  title: string;
}

/**
 * Tenant-administration entry copy, kept as an optional copy group so existing
 * locale fragments keep their shape and the panel never renders an untranslated
 * string.
 */
export interface SdkworkOrganizationSelectionAdministrationCopy {
  description: string;
  /** Accessible name of the entry; omitted only for the login-context title. */
  label?: string;
}

export interface SdkworkOrganizationSelectionPanelProps {
  challenge: SdkworkAuthOrganizationSelectionChallenge;
  copy: SdkworkOrganizationSelectionPanelCopy;
  errorMessage?: string;
  onCancel(): void;
  onSelectOrganization(organizationId: string): void;
  onSelectPersonal?(): void;
  /**
   * Focus token of the surface that owns the panel. The login page switches
   * the credential form out for this panel inline; when the token changes
   * again (the form comes back) the panel returns focus to its trigger.
   */
  focusReturnKey?: number | string;
  selectedOrganizationId?: string;
  selectingPersonal?: boolean;
  /**
   * Whether the current sign-in may also reach the tenant console.
   *
   * The personal option already issues a tenant-scoped session, so this entry
   * is an explicit, labeled door into the tenant console (organizations,
   * departments, memberships) instead of a "personal" session the operator has
   * to reinterpret. It never renders a tenant id.
   */
  offerTenantAdministration?: boolean;
}

function resolveOrganizationName(organization: SdkworkAuthOrganizationChoice): string {
  return organization.displayName
    || organization.name
    || organization.organizationId;
}

function resolveOrganizationDescription(
  organization: SdkworkAuthOrganizationChoice,
  tenantLabel: string,
  certifiedLabel?: string,
): string {
  // Never surface raw tenant/organization ids as user-facing copy; the
  // membership kind is the meaningful discriminator between options, and
  // a certified organization is badged as such.
  const kindLabel = organization.membershipKind || tenantLabel;
  return organization.verificationStatus === "verified" && certifiedLabel
    ? `${kindLabel} · ${certifiedLabel}`
    : kindLabel;
}

function resolvePersonalDisplayName(
  challenge: SdkworkAuthOrganizationSelectionChallenge,
  fallback: string,
): string {
  const personalOption = challenge.options?.find((option) => option.loginScope === "TENANT");
  return personalOption?.displayName || fallback;
}

const FOCUSABLE_SELECTOR = [
  "button:not(:disabled)",
  "a[href]",
  "input:not(:disabled)",
  "select:not(:disabled)",
  "textarea:not(:disabled)",
  '[tabindex]:not([tabindex="-1"])',
].join(",");

/**
 * Inline login-context selection.
 *
 * The login page renders this group in place of the credential inputs once the
 * verified account belongs to organizations: the surface never moves into a
 * modal, so cancelling one step returns the operator to the very form (account,
 * password, method tab) they were typing in.
 */
export function SdkworkOrganizationSelectionPanel({
  challenge,
  copy,
  errorMessage,
  onCancel,
  onSelectOrganization,
  onSelectPersonal,
  focusReturnKey,
  selectedOrganizationId,
  selectingPersonal = false,
  offerTenantAdministration = false,
}: SdkworkOrganizationSelectionPanelProps) {
  const showPersonalOption = challenge.challengeType === "LOGIN_CONTEXT_SELECTION"
    && typeof onSelectPersonal === "function";
  const administrationCopy = copy.administration;
  const showAdministrationOption = Boolean(offerTenantAdministration && administrationCopy)
    && challenge.challengeType === "LOGIN_CONTEXT_SELECTION";
  const isBusy = Boolean(selectedOrganizationId) || selectingPersonal;
  const titleId = useId();
  const descriptionId = useId();
  const panelRef = useRef<HTMLFieldSetElement>(null);
  const onCancelRef = useRef(onCancel);
  const isBusyRef = useRef(isBusy);

  useEffect(() => {
    onCancelRef.current = onCancel;
    isBusyRef.current = isBusy;
  }, [isBusy, onCancel]);

  useEffect(() => {
    const panel = panelRef.current;
    if (!panel) {
      return;
    }

    // The credential form was just swapped out, so its control no longer holds
    // focus; move focus to the first choice and bring it into view. Esc cancels
    // the step, mirroring the dialog affordance this panel replaces.
    const firstChoice = panel.querySelector<HTMLElement>(FOCUSABLE_SELECTOR);
    (firstChoice ?? panel).focus();
    if (typeof panel.scrollIntoView === "function") {
      panel.scrollIntoView({ block: "nearest" });
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || isBusyRef.current) {
        return;
      }
      const target = event.target;
      if (target instanceof HTMLElement && !panel.contains(target)) {
        return;
      }
      event.preventDefault();
      onCancelRef.current();
    };
    panel.addEventListener("keydown", handleKeyDown);
    return () => {
      panel.removeEventListener("keydown", handleKeyDown);
    };
  }, []);

  useEffect(() => {
    if (focusReturnKey === undefined || focusReturnKey === null) {
      return;
    }
    const panel = panelRef.current;
    if (!panel) {
      return;
    }
    const activeElement = document.activeElement;
    if (!activeElement || activeElement === document.body || panel.contains(activeElement)) {
      // The form came back while the panel owned focus (cancel or Esc); hand
      // focus to the credential input so keyboard users resume typing where
      // they left off instead of landing on the document body.
      const credentialInput = panel.ownerDocument.querySelector<HTMLElement>(
        "input[autocomplete='username']",
      );
      credentialInput?.focus();
    }
  }, [focusReturnKey]);

  const organizationChoices = challenge.organizations.filter((organization) =>
    isLoginEligibleOrganizationId(organization.organizationId),
  );

  return (
    <fieldset
      aria-busy={isBusy}
      aria-describedby={descriptionId}
      aria-labelledby={titleId}
      className="sdkwork-auth-focus-scope m-0 min-w-0 rounded-2xl border border-zinc-200 bg-white p-5 text-left dark:border-zinc-800 dark:bg-zinc-950"
      ref={panelRef}
      tabIndex={-1}
    >
      <legend className="sr-only">{copy.title}</legend>
      <div className="flex items-start gap-3">
        <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-primary-50 text-primary-700 dark:bg-primary-950/40 dark:text-primary-200">
          <Building2 className="h-5 w-5" aria-hidden="true" />
        </div>
        <div className="min-w-0 flex-1">
          <h2
            className="text-base font-semibold text-zinc-950 dark:text-zinc-50"
            id={titleId}
          >
            {copy.title}
          </h2>
          <p className="mt-1 text-sm leading-6 text-zinc-600 dark:text-zinc-300" id={descriptionId}>
            {copy.description}
          </p>
        </div>
      </div>

      {errorMessage ? (
        <div
          className="mt-4 rounded-lg border border-rose-200 bg-rose-50 px-4 py-3 text-sm leading-6 text-rose-700 dark:border-rose-950/60 dark:bg-rose-950/30 dark:text-rose-200"
          role="alert"
        >
          <span className="font-medium">{copy.errorTitle}</span>
          <span className="ml-1">{errorMessage}</span>
        </div>
      ) : null}

      <p aria-live="polite" className="sr-only" role="status">
        {isBusy ? copy.selecting : ""}
      </p>

      <div className="mt-4 grid gap-2">
        {showPersonalOption ? (
          <button
            className="flex w-full items-center gap-3 rounded-lg border border-zinc-200 bg-white px-4 py-3 text-left transition hover:border-primary-300 hover:bg-primary-50 disabled:cursor-wait disabled:opacity-70 dark:border-zinc-800 dark:bg-zinc-900 dark:hover:border-primary-700 dark:hover:bg-primary-950/30"
            disabled={isBusy}
            onClick={onSelectPersonal}
            type="button"
          >
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-md bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-200">
              {selectingPersonal ? (
                <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
              ) : (
                <UserRound className="h-4 w-4" aria-hidden="true" />
              )}
            </span>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm font-medium text-zinc-950 dark:text-zinc-50">
                {resolvePersonalDisplayName(challenge, copy.personalAccount)}
              </span>
              <span className="mt-0.5 block truncate text-xs text-zinc-500 dark:text-zinc-400">
                {selectingPersonal ? copy.selecting : copy.personalDescription}
              </span>
            </span>
          </button>
        ) : null}
        {showAdministrationOption && administrationCopy ? (
          <button
            aria-label={administrationCopy.label || undefined}
            className="flex w-full items-center gap-3 rounded-lg border border-zinc-200 bg-white px-4 py-3 text-left transition hover:border-primary-300 hover:bg-primary-50 disabled:cursor-wait disabled:opacity-70 dark:border-zinc-800 dark:bg-zinc-900 dark:hover:border-primary-700 dark:hover:bg-primary-950/30"
            disabled={isBusy}
            onClick={onSelectPersonal}
            type="button"
          >
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-md bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-200">
              {selectingPersonal ? (
                <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
              ) : (
                <UserRound className="h-4 w-4" aria-hidden="true" />
              )}
            </span>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm font-medium text-zinc-950 dark:text-zinc-50">
                {administrationCopy.label
                  || resolvePersonalDisplayName(challenge, copy.personalAccount)}
              </span>
              <span className="mt-0.5 block truncate text-xs text-zinc-500 dark:text-zinc-400">
                {selectingPersonal ? copy.selecting : administrationCopy.description}
              </span>
            </span>
          </button>
        ) : null}

        {organizationChoices.map((organization) => {
          const isSelecting = selectedOrganizationId === organization.organizationId;
          return (
            <button
              className="flex w-full items-center gap-3 rounded-lg border border-zinc-200 bg-white px-4 py-3 text-left transition hover:border-primary-300 hover:bg-primary-50 disabled:cursor-wait disabled:opacity-70 dark:border-zinc-800 dark:bg-zinc-900 dark:hover:border-primary-700 dark:hover:bg-primary-950/30"
              disabled={isBusy}
              key={organization.organizationId}
              onClick={() => onSelectOrganization(organization.organizationId)}
              type="button"
            >
              <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-md bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-200">
                {isSelecting ? (
                  <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Building2 className="h-4 w-4" aria-hidden="true" />
                )}
              </span>
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm font-medium text-zinc-950 dark:text-zinc-50">
                  {resolveOrganizationName(organization)}
                </span>
                <span className="mt-0.5 block truncate text-xs text-zinc-500 dark:text-zinc-400">
                  {isSelecting
                    ? copy.selecting
                    : resolveOrganizationDescription(
                      organization,
                      copy.tenantLabel,
                      copy.certifiedLabel,
                    )}
                </span>
              </span>
            </button>
          );
        })}
      </div>

      <div className="mt-4 flex justify-end">
        <Button
          disabled={isBusy}
          onClick={onCancel}
          type="button"
          variant="outline"
        >
          {copy.cancel}
        </Button>
      </div>
    </fieldset>
  );
}
