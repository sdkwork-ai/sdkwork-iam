import type { SdkWorkPageInfo } from "@sdkwork/iam-contracts";

import type { CatalogPaginationCopy } from "../CatalogPagination";

/** Single- or multi-select behaviour of the user picker. */
export type SdkworkIamUserPickerSelectionMode = "single" | "multiple";

/**
 * One selectable person.
 *
 * The picker only relies on `id` (the identity it echoes back on confirm) plus
 * the display fields. A caller whose rows are organization memberships sets
 * `id` to the membership id and keeps `userId` alongside, so the confirmed
 * selection can be replayed against the assignments API.
 */
export interface SdkworkIamUserPickerUser {
  /** Stable identity the picker selects and echoes back on confirm. */
  id: string;
  /** Display name; falls back to the account identifier when absent. */
  displayName: string;
  /** Account id behind the row, when it differs from `id`. */
  userId?: string;
  /**
   * Organization that owns the row, when `id` is an organization membership.
   *
   * The picker never reads it; it travels with the row so the caller can replay
   * the confirmed selection against an organization-scoped API without
   * re-deriving the organization from another read.
   */
  organizationId?: string;
  username?: string;
  email?: string;
  phone?: string;
  /** Raw status string of the underlying record, rendered as-is. */
  status?: string;
}

/**
 * Why a candidate row cannot be added, as resolved by the host.
 *
 * The host owns the meaning (already assigned here, already assigned elsewhere,
 * inactive account, …) and the copy for each case; the picker only renders it and
 * refuses the toggle. Modelling the reason instead of a bare `disabled` flag is
 * what lets the row say *why* it is unavailable, which is the difference between
 * an operator understanding the list and re-clicking a dead row.
 */
export type SdkworkIamUserPickerUnavailableReason = string;

/**
 * Batch result reported back into the picker after the host persisted a
 * selection.
 *
 * `failed` rows stay selected with their reason attached, so the operator can
 * retry exactly those instead of re-picking the whole set from scratch.
 */
export interface SdkworkIamUserPickerOutcome {
  /** Rows the host persisted successfully. */
  added: readonly SdkworkIamUserPickerUser[];
  /** Rows that were not persisted, each with the host's reason. */
  failed: readonly { readonly user: SdkworkIamUserPickerUser; readonly reason: string }[];
}

/** One page request issued to the injected loader. */
export interface SdkworkIamUserPickerQuery {
  page: number;
  pageSize: number;
  /** Trimmed free-text search; empty string means "no filter". */
  q: string;
}

/** One page of selectable people plus its paging metadata. */
export interface SdkworkIamUserPickerPage {
  items: readonly SdkworkIamUserPickerUser[];
  pageInfo?: SdkWorkPageInfo;
}

/** Draft submitted by the picker's inline "add person" form. */
export interface SdkworkIamUserPickerCreateDraft {
  displayName: string;
  username: string;
  email?: string;
  /**
   * Operator-issued login password (8-64 characters).
   *
   * Forwarded as `initialPassword`; omitting it means the host must guarantee a
   * code-login path (email or phone) or the person cannot sign in.
   */
  initialPassword?: string;
  phone?: string;
}

/** Identity field that made a create draft unacceptable. */
export type SdkworkIamUserPickerIdentityField = "username" | "email" | "phone";

/**
 * A rejected identity, ready to render.
 *
 * `message` is already resolved by the host (which owns the i18n catalog), so
 * the picker never has to know whether the clash is a username, an email, or a
 * phone number.
 */
export interface SdkworkIamUserPickerIdentityIssue {
  field: SdkworkIamUserPickerIdentityField;
  message: string;
}

/**
 * Every string the dialog renders.
 *
 * The picker kernel owns no i18n source: a capability package injects its own
 * catalog so the same dialog can be mounted by several admin surfaces with
 * their own copy and locales.
 */
export interface SdkworkIamUserPickerCopy {
  title: string;
  description?: string;
  searchLabel: string;
  searchPlaceholder: string;
  searchAction: string;
  searchReset: string;
  loadingLabel: string;
  errorTitle: string;
  emptyTitle: string;
  emptyDescription: string;
  noSearchResultsTitle: string;
  noSearchResultsDescription: string;
  resultsSummary: string;
  selectedSummary: string;
  noneSelected: string;
  clear: string;
  cancel: string;
  confirm: string;
  confirmCount: string;
  alreadySelected: string;
  /** Heading of the "already picked" summary above the results. */
  selectedListTitle: string;
  /** Removes one row from the picked summary. */
  removeSelection: string;
  /** Shown when the host reports that some of the picked rows were not added. */
  partialFailureTitle: string;
  /** Row reason: the underlying account is not active. */
  unavailableDisabledUser: string;
  /** Toggle that hides rows the host cannot add. */
  hideUnavailable: string;
  /** Shown when every result on the page is already unavailable. */
  allUnavailableTitle: string;
  allUnavailableDescription: string;
  create: string;
  createTitle: string;
  createDescription: string;
  createSubmit: string;
  createCancel: string;
  /** Hint above the create form naming its required markers. */
  requiredHint: string;
  createName: string;
  createUsername: string;
  createEmail: string;
  createPhone: string;
  createPassword: string;
  createPasswordConfirm: string;
  createPasswordHint: string;
  loginCapabilityRequired: string;
  passwordMismatch: string;
  passwordOutOfRange: string;
  createNameRequired: string;
  createUsernameRequired: string;
  /** Malformed identities, reported while typing rather than on submit. */
  usernameInvalid: string;
  emailInvalid: string;
  phoneInvalid: string;
  /** An identity that already belongs to an account in this tenant. */
  usernameTaken: string;
  emailTaken: string;
  phoneTaken: string;
  /** Shown under the field while the host is checking an identity. */
  identityChecking: string;
  createFailed: string;
  pagination: CatalogPaginationCopy;
}

/** Copy templates receive their values pre-formatted so the kernel stays dumb. */
export function formatUserPickerTemplate(template: string, values: Record<string, string | number>): string {
  return Object.entries(values).reduce(
    (result, [key, value]) => result.replaceAll(`{${key}}`, String(value)),
    template,
  );
}
