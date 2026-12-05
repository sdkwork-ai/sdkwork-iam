/**
 * Mini-program page state for the enterprise certification flow.
 *
 * A mini program renders through `setData`-style state snapshots rather than a
 * component tree, so the page contract is a plain view model plus a set of
 * action functions. The business rules stay in the shared controller; this module
 * is the thin bridge between the two, and it is what a `Page()` definition binds
 * `onLoad` / `onInput` / `onSubmit` to.
 */

import type {
  SdkworkEnterpriseCertificationController,
  SdkworkEnterpriseCertificationViewState,
  SdkworkEnterpriseEvidenceFile,
} from '@sdkwork/iam-enterprise-certification-core';

/** The data object a mini-program page binds to `this.data`. */
export interface SdkworkIamMpEnterpriseCertificationPageData {
  readonly step: SdkworkEnterpriseCertificationViewState['step'];
  readonly busy: boolean;
  readonly profiles: SdkworkEnterpriseCertificationViewState['profiles'];
  readonly draft: SdkworkEnterpriseCertificationViewState['draft'];
  readonly fieldErrors: SdkworkEnterpriseCertificationViewState['fieldErrors'];
  readonly errorMessageKey: string;
  readonly verificationStatus: string;
  readonly canSubmit: boolean;
  readonly rejectionReason: string;
}

/** Actions the page binds to its WXML/axml handlers. */
export interface SdkworkIamMpEnterpriseCertificationPageActions {
  /** `onLoad`: reads the profiles and the organization state. */
  open(organizationId: string, options?: { resubmit?: boolean }): Promise<void>;
  /** `bindinput` on one draft text field. */
  updateField(field: 'legalName' | 'subjectId' | 'registeredAddress' | 'tradingName' | 'taxId', value: string): void;
  /** `bindchange` on the entity-type picker. */
  selectEntityType(value: string): void;
  /** `bindtap` on a jurisdiction card. */
  selectJurisdiction(jurisdiction: 'CN' | 'OVERSEAS'): void;
  /** `bindinput` on one representative field. */
  updateRepresentative(
    role: 'legal_representative' | 'business_administrator',
    field: 'fullName' | 'phone' | 'email' | 'idDocumentNumber',
    value: string,
  ): void;
  /** `bindchange` on the attestation switch. */
  setAttestation(role: 'legal_representative' | 'business_administrator', value: boolean): void;
  /** `bindtap` on a chosen media item. */
  attachLicense(evidenceFile: SdkworkEnterpriseEvidenceFile): Promise<void>;
  /** `bindtap` on the primary action. */
  next(): boolean;
  /** `bindtap` on the back action. */
  back(): void;
  /** `bindtap` on submit. */
  submit(): Promise<void>;
  /** Same shape as the controller's `refresh`. */
  refresh(): Promise<void>;
}

/** The page-data projection of the controller state. */
export function toSdkworkIamMpPageData(
  state: SdkworkEnterpriseCertificationViewState,
): SdkworkIamMpEnterpriseCertificationPageData {
  return {
    busy: state.busy,
    canSubmit: state.organizationState?.canSubmit === true,
    draft: state.draft,
    errorMessageKey: state.error ? errorKey(state.error.reason) : '',
    fieldErrors: state.fieldErrors,
    profiles: state.profiles,
    rejectionReason: state.organizationState?.certification?.rejectionReason ?? '',
    step: state.step,
    verificationStatus: state.organizationState?.verificationStatus ?? 'unverified',
  };
}

/**
 * Builds the page actions over a host controller.
 *
 * @param controller - the mini-program controller.
 * @returns the handlers a `Page()` definition binds.
 */
export function createSdkworkIamMpEnterpriseCertificationPageActions(
  controller: SdkworkEnterpriseCertificationController,
): SdkworkIamMpEnterpriseCertificationPageActions {
  return {
    attachLicense(evidenceFile) {
      return controller.attachLicenseEvidence(evidenceFile);
    },
    async back() {
      controller.back();
    },
    next() {
      return controller.next();
    },
    async open(organizationId, options) {
      await controller.open(organizationId, options);
    },
    async refresh() {
      await controller.refresh();
    },
    selectEntityType(value) {
      controller.updateDraft({
        entityType: value as SdkworkEnterpriseCertificationViewState['draft']['entityType'],
      });
    },
    selectJurisdiction(jurisdiction) {
      controller.selectJurisdiction(jurisdiction);
    },
    setAttestation(role, value) {
      controller.updateRepresentative(role, { attestationAccepted: value });
    },
    async submit() {
      await controller.submit();
    },
    updateField(field, value) {
      controller.updateDraft({
        [field]: field === 'subjectId' ? value.toUpperCase() : value,
      } as Parameters<typeof controller.updateDraft>[0]);
    },
    updateRepresentative(role, field, value) {
      controller.updateRepresentative(role, {
        [field]: field === 'idDocumentNumber' ? value.toUpperCase() : value,
      } as Parameters<typeof controller.updateRepresentative>[1]);
    },
  };
}

/** Maps a normalized failure onto its message key. */
function errorKey(reason: string): string {
  switch (reason) {
    case 'unauthenticated':
      return 'enterprise_certification.error.unauthenticated';
    case 'forbidden':
      return 'enterprise_certification.error.forbidden';
    case 'already_pending':
      return 'enterprise_certification.error.already_pending';
    case 'already_verified':
      return 'enterprise_certification.error.already_verified';
    case 'duplicate_subject':
      return 'enterprise_certification.error.duplicate_subject';
    case 'evidence_upload_failed':
      return 'enterprise_certification.error.evidence_upload_failed';
    case 'not_resubmittable':
      return 'enterprise_certification.error.not_resubmittable';
    case 'unavailable':
    case 'aborted':
      return 'enterprise_certification.error.unavailable';
    default:
      return 'enterprise_certification.error.unknown';
  }
}
