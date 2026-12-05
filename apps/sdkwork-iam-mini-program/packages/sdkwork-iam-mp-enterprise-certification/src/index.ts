/**
 * `@sdkwork/iam-mp-enterprise-certification`
 *
 * WeChat/Alipay mini-program bindings for the shared enterprise certification
 * flow. The page data shape and the handlers map onto `Page({ data, ... })`
 * directly; the business rules, validation, and copy come from
 * `@sdkwork/iam-enterprise-certification-core` unchanged.
 *
 * A page definition looks like:
 *
 * ```js
 * Page({
 *   data: initialSdkworkIamMpEnterpriseCertificationPageData(),
 *   onLoad(options) { void this.openCertification(options.organizationId); },
 *   ...createSdkworkIamMpEnterpriseCertificationPageBindings(controller, setData),
 * });
 * ```
 */

import type {
  SdkworkEnterpriseCertificationController,
  SdkworkEnterpriseEvidenceKind,
  SdkworkEnterpriseEvidenceMimeType,
} from '@sdkwork/iam-enterprise-certification-core';

import {
  createSdkworkIamMpEnterpriseCertificationPageActions,
  toSdkworkIamMpPageData,
  type SdkworkIamMpEnterpriseCertificationPageActions,
  type SdkworkIamMpEnterpriseCertificationPageData,
} from './services/mp-certification-page.js';

export {
  MP_REQUEST_TIMEOUT_MS,
  MP_UPLOAD_TIMEOUT_MS,
  createSdkworkMpEnterpriseCertificationController,
  createSdkworkMpEnterpriseCertificationGateway,
  readSdkworkMpEvidenceFile,
  type SdkworkIamMpCertificationApiPort,
  type SdkworkIamMpFileSystemPort,
} from './services/mp-certification-gateway.js';
export {
  createSdkworkIamMpEnterpriseCertificationPageActions,
  toSdkworkIamMpPageData,
  type SdkworkIamMpEnterpriseCertificationPageActions,
  type SdkworkIamMpEnterpriseCertificationPageData,
} from './services/mp-certification-page.js';

/**
 * The empty page data a `Page()` definition starts with.
 *
 * Declared as a function (not a shared constant) so two page instances cannot
 * alias one mutable `data` object, which is how a mini-program page leaks the
 * previous applicant's answers into the next one.
 */
export function initialSdkworkIamMpEnterpriseCertificationPageData(): SdkworkIamMpEnterpriseCertificationPageData {
  return {
    busy: false,
    canSubmit: false,
    draft: {
      entityType: '',
      jurisdiction: null,
      legalName: '',
      licenseEvidence: null,
      registeredAddress: '',
      registrationCountry: 'CN',
      representatives: {
        business_administrator: {
          attestationAccepted: false,
          email: '',
          fullName: '',
          idDocumentCountry: '',
          idDocumentNumber: '',
          idDocumentType: '',
          phone: '',
          phoneCountryCode: '86',
          role: 'business_administrator',
        },
        legal_representative: {
          attestationAccepted: false,
          email: '',
          fullName: '',
          idDocumentCountry: '',
          idDocumentNumber: '',
          idDocumentType: 'ID_CARD',
          phone: '',
          phoneCountryCode: '86',
          role: 'legal_representative',
        },
      },
      subjectId: '',
      subjectIdType: '',
      supportingEvidence: [],
      taxId: '',
      tradingName: '',
    },
    errorMessageKey: '',
    fieldErrors: [],
    profiles: [],
    rejectionReason: '',
    step: 'loading',
    verificationStatus: 'unverified',
  };
}

/** Handler names a `Page()` definition binds onto its own object. */
export interface SdkworkIamMpEnterpriseCertificationPageBindings {
  readonly openCertification: (organizationId: string) => Promise<void>;
  readonly onBackStep: () => void;
  readonly onDraftFieldInput: (
    field: Parameters<SdkworkIamMpEnterpriseCertificationPageActions['updateField']>[0],
    value: string,
  ) => void;
  readonly onEntityTypeChange: (value: string) => void;
  readonly onJurisdictionTap: (jurisdiction: 'CN' | 'OVERSEAS') => void;
  readonly onNextStep: () => boolean;
  readonly onRepresentativeFieldInput: (
    role: Parameters<SdkworkIamMpEnterpriseCertificationPageActions['updateRepresentative']>[0],
    field: Parameters<SdkworkIamMpEnterpriseCertificationPageActions['updateRepresentative']>[1],
    value: string,
  ) => void;
  readonly onRequestRefresh: () => Promise<void>;
  readonly onSetAttestation: (
    role: Parameters<SdkworkIamMpEnterpriseCertificationPageActions['setAttestation']>[0],
    value: boolean,
  ) => void;
  readonly onSubmitCertification: () => Promise<void>;
}

/**
 * Builds the page handlers, pushing each controller state into the page data.
 *
 * @param controller - the mini-program controller.
 * @param setData - the page's `setData` (bound by the caller, not `this`).
 * @returns the handlers and the unsubscribe function.
 */
export function createSdkworkIamMpEnterpriseCertificationPageBindings(
  controller: SdkworkEnterpriseCertificationController,
  setData: (data: Partial<SdkworkIamMpEnterpriseCertificationPageData>) => void,
): { readonly bindings: SdkworkIamMpEnterpriseCertificationPageBindings; readonly dispose: () => void } {
  const actions = createSdkworkIamMpEnterpriseCertificationPageActions(controller);
  const publish = (): void => {
    setData(toSdkworkIamMpPageData(controller.getState()));
  };
  const dispose = controller.subscribe(publish);

  return {
    bindings: {
      onBackStep: () => {
        actions.back();
      },
      onDraftFieldInput: (field, value) => {
        actions.updateField(field, value);
      },
      onEntityTypeChange: (value) => {
        actions.selectEntityType(value);
      },
      onJurisdictionTap: (jurisdiction) => {
        actions.selectJurisdiction(jurisdiction);
      },
      onNextStep: () => actions.next(),
      onRepresentativeFieldInput: (role, field, value) => {
        actions.updateRepresentative(role, field, value);
      },
      onRequestRefresh: () => actions.refresh(),
      onSetAttestation: (role, value) => {
        actions.setAttestation(role, value);
      },
      onSubmitCertification: () => actions.submit(),
      openCertification: (organizationId: string) => actions.open(organizationId),
    },
    // The page must call this from `onUnload`: a controller whose listener
    // outlives the page keeps writing into a destroyed `setData`.
    dispose,
  };
}

export type {
  SdkworkEnterpriseCertificationController,
  SdkworkEnterpriseEvidenceKind,
  SdkworkEnterpriseEvidenceMimeType,
};
