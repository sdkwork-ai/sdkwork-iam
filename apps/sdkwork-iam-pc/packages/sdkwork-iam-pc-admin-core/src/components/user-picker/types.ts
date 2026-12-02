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
  username?: string;
  email?: string;
  phone?: string;
  /** Raw status string of the underlying record, rendered as-is. */
  status?: string;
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
