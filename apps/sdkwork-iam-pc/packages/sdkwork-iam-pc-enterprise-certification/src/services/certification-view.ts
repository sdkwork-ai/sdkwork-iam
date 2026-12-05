/**
 * Framework-agnostic view helpers for the PC certification surface.
 *
 * Everything a renderer needs to decide *what* to show lives here — which step
 * owns a field error, how a status maps to a tone, whether the applicant may
 * advance — so the JSX below stays a switch over prepared data instead of a
 * place where business rules hide.
 */

import type {
  PkgCertificationErrorView,
  PkgCertificationStatusTone,
  PkgCertificationStepView,
} from '../types/enterprise-certification-view-types.js';
import type {
  SdkworkEnterpriseCertificationError,
  SdkworkEnterpriseCertificationFieldError,
  SdkworkEnterpriseCertificationStep,
  SdkworkEnterpriseCertificationViewState,
  SdkworkEnterpriseVerificationStatus,
} from '@sdkwork/iam-enterprise-certification-core';

export {
  SDKWORK_ENTERPRISE_CERTIFICATION_MESSAGE_KEYS as ENTERPRISE_CERTIFICATION_KEYS,
  formatSdkworkEnterpriseCertificationMessage,
} from '@sdkwork/iam-enterprise-certification-core';

/** Titles for the ordered data-entry steps. */
const STEP_COPY: Record<
  PkgCertificationStepView,
  { titleKey: string; hintKey: string; index: number }
> = {
  entity: {
    hintKey: 'enterprise_certification.step.entity_hint',
    index: 1,
    titleKey: 'enterprise_certification.step.entity_title',
  },
  evidence: {
    hintKey: 'enterprise_certification.step.evidence_hint',
    index: 3,
    titleKey: 'enterprise_certification.step.evidence_title',
  },
  jurisdiction: {
    hintKey: 'enterprise_certification.step.jurisdiction_hint',
    index: 0,
    titleKey: 'enterprise_certification.step.jurisdiction_title',
  },
  representatives: {
    hintKey: 'enterprise_certification.step.representatives_hint',
    index: 4,
    titleKey: 'enterprise_certification.step.representatives_title',
  },
  review: {
    hintKey: 'enterprise_certification.step.review_hint',
    index: 5,
    titleKey: 'enterprise_certification.step.review_title',
  },
  subject: {
    hintKey: 'enterprise_certification.step.subject_hint',
    index: 2,
    titleKey: 'enterprise_certification.step.subject_title',
  },
};

/** The step views in presentation order. */
export const ENTERPRISE_CERTIFICATION_STEP_ORDER: readonly PkgCertificationStepView[] = [
  'jurisdiction',
  'entity',
  'subject',
  'evidence',
  'representatives',
  'review',
];

/**
 * Narrows a controller step onto a data-entry step view.
 *
 * @param step - the controller step.
 * @returns the step view, or `null` for an outcome/loading step.
 */
export function toCertificationStepView(
  step: SdkworkEnterpriseCertificationStep,
): PkgCertificationStepView | null {
  return ENTERPRISE_CERTIFICATION_STEP_ORDER.includes(step as PkgCertificationStepView)
    ? (step as PkgCertificationStepView)
    : null;
}

/** Reads the copy for one data-entry step. */
export function readCertificationStepCopy(
  step: PkgCertificationStepView,
): { titleKey: string; hintKey: string; index: number } {
  return STEP_COPY[step];
}

/**
 * Collects the messages for one field.
 *
 * A field can fail more than one rule at once (an empty phone is also an invalid
 * phone); the surface must show every message it can, in order, rather than the
 * first one only.
 *
 * @param errors - the step's field errors.
 * @param field - the field path to filter.
 * @returns the message keys for that field.
 */
export function readFieldErrorKeys(
  errors: readonly SdkworkEnterpriseCertificationFieldError[],
  field: string,
): string[] {
  return errors
    .filter((error) => error.field === field)
    .map((error) => error.messageKey);
}

/** Whether any field error exists. */
export function hasFieldErrors(
  errors: readonly SdkworkEnterpriseCertificationFieldError[],
): boolean {
  return errors.length > 0;
}

/** Maps a verification status onto the notice tone the surface paints. */
export function resolveCertificationStatusTone(
  status: SdkworkEnterpriseVerificationStatus,
): PkgCertificationStatusTone {
  switch (status) {
    case 'verified':
      return 'success';
    case 'pending':
      return 'info';
    case 'rejected':
    case 'revoked':
      return 'danger';
    case 'expired':
      return 'warning';
    default:
      return 'neutral';
  }
}

/**
 * Builds the banner model for a normalized failure.
 *
 * @param error - the controller's current error, when any.
 * @returns the banner model, or `null` when there is nothing to show.
 */
export function toCertificationErrorView(
  error: SdkworkEnterpriseCertificationError | null,
): PkgCertificationErrorView | null {
  if (error === null) {
    return null;
  }
  const key = ERROR_MESSAGE_KEYS[error.reason] ?? 'enterprise_certification.error.unknown';
  return {
    canRetry: error.reason !== 'unauthenticated' && error.reason !== 'forbidden',
    messageKey: key,
    reason: error.reason,
    requiresLogin: error.reason === 'unauthenticated',
  };
}

/** Message key for each normalized failure reason. */
const ERROR_MESSAGE_KEYS: Record<string, string> = {
  aborted: 'enterprise_certification.error.unavailable',
  already_pending: 'enterprise_certification.error.already_pending',
  already_verified: 'enterprise_certification.error.already_verified',
  duplicate_subject: 'enterprise_certification.error.duplicate_subject',
  evidence_upload_failed: 'enterprise_certification.error.evidence_upload_failed',
  forbidden: 'enterprise_certification.error.forbidden',
  invalid: 'enterprise_certification.error.unknown',
  not_found: 'enterprise_certification.error.load_failed',
  not_resubmittable: 'enterprise_certification.error.not_resubmittable',
  unauthenticated: 'enterprise_certification.error.unauthenticated',
  unavailable: 'enterprise_certification.error.unavailable',
  unknown: 'enterprise_certification.error.unknown',
};

/** Display label key for one entity type code. */
export function resolveEntityTypeLabelKey(entityType: string): string {
  return `enterprise_certification.entity_type.${entityType}`;
}

/** Display label key for one evidence kind. */
export function resolveEvidenceKindLabelKey(evidenceKind: string): string {
  return `enterprise_certification.evidence_kind.${evidenceKind}`;
}

/** Display label key for one representative role. */
export function resolveRepresentativeRoleLabelKey(role: string): string {
  return `enterprise_certification.representative_role.${role}`;
}

/**
 * Derives the progress fraction for the step indicator.
 *
 * @param step - the current data-entry step.
 * @returns a value in `[0, 1]` for the progress rule.
 */
export function resolveCertificationProgress(step: PkgCertificationStepView): number {
  const index = STEP_COPY[step].index;
  return Math.round(((index + 1) / ENTERPRISE_CERTIFICATION_STEP_ORDER.length) * 100);
}

/**
 * Formats an ISO timestamp for display in the applicant's locale.
 *
 * The API answers RFC 3339 (`2027-12-05T08:20:00Z`); printing that raw is what
 * users read as a bug. A value that is not a parseable timestamp is returned
 * unchanged rather than replaced with `Invalid Date`, so a server-side format
 * change degrades to an ugly string instead of a broken one.
 *
 * @param value - the ISO timestamp from the API.
 * @param locale - BCP 47 tag used for the date parts.
 * @returns the localized date, or the original value when it cannot be parsed.
 */
export function formatCertificationDate(value: string, locale: string): string {
  const timestamp = Date.parse(value);
  if (Number.isNaN(timestamp)) {
    return value;
  }
  try {
    return new Intl.DateTimeFormat(locale, {
      day: 'numeric',
      month: 'long',
      year: 'numeric',
    }).format(timestamp);
  } catch {
    return value;
  }
}

export type { SdkworkEnterpriseCertificationViewState };
