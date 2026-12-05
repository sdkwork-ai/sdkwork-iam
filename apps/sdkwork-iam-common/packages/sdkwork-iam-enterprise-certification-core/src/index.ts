/**
 * `@sdkwork/iam-enterprise-certification-core`
 *
 * Headless enterprise (company) certification: jurisdiction profiles, draft
 * validation, the closed step machine, and the controller every surface binds
 * to. Framework-free by construction — no React, no DOM, no platform global, no
 * SDK client — so the PC app, the H5 app, the WeChat mini program, and the
 * Flutter/Harmony clients share one set of business rules instead of four.
 *
 * A host implements {@link SdkworkEnterpriseCertificationGateway} with its own
 * generated IAM app SDK client, builds the controller, and renders
 * {@link SdkworkEnterpriseCertificationViewState}.
 */

export {
  SdkworkEnterpriseCertificationError,
  type SdkworkEnterpriseCertificationDraft,
  type SdkworkEnterpriseCertificationErrorReason,
  type SdkworkEnterpriseCertificationFieldError,
  type SdkworkEnterpriseCertificationGateway,
  type SdkworkEnterpriseCertificationJurisdiction,
  type SdkworkEnterpriseCertificationProfile,
  type SdkworkEnterpriseCertificationProfileFields,
  type SdkworkEnterpriseCertificationRecord,
  type SdkworkEnterpriseCertificationRepresentative,
  type SdkworkEnterpriseCertificationState,
  type SdkworkEnterpriseCertificationStep,
  type SdkworkEnterpriseCertificationSubmission,
  type SdkworkEnterpriseCertificationSubmissionRepresentative,
  type SdkworkEnterpriseEntityType,
  type SdkworkEnterpriseEvidenceDraft,
  type SdkworkEnterpriseEvidenceFile,
  type SdkworkEnterpriseEvidenceKind,
  type SdkworkEnterpriseEvidenceMimeType,
  type SdkworkEnterpriseEvidenceUploadInput,
  type SdkworkEnterpriseRepresentativeDraft,
  type SdkworkEnterpriseRepresentativeRole,
  type SdkworkEnterpriseVerificationMethod,
  type SdkworkEnterpriseVerificationStatus,
} from './types/contracts.ts';

export {
  SDKWORK_ENTERPRISE_REPRESENTATIVE_ROLE_ORDER,
  createRepresentativeDraft,
  createSdkworkEnterpriseCertificationDraft,
  isValidCnIdDocument,
  isValidUnifiedSocialCreditCode,
  normalizeE164Phone,
  validateSdkworkEnterpriseCertificationDraft,
  validateSdkworkEnterpriseEvidenceStep,
  validateSdkworkEnterpriseIdentityStep,
  validateSdkworkEnterpriseRepresentative,
  validateSdkworkEnterpriseRepresentativesStep,
} from './validation/certification-validation.ts';

export {
  SDKWORK_ENTERPRISE_CERTIFICATION_DATA_STEPS,
  createSdkworkEnterpriseCertificationController,
  normalizeSdkworkEnterpriseCertificationError,
  type CreateSdkworkEnterpriseCertificationControllerInput,
  type SdkworkEnterpriseCertificationController,
  type SdkworkEnterpriseCertificationViewState,
} from './controller/certification-controller.ts';

export {
  SDKWORK_ENTERPRISE_CERTIFICATION_MESSAGE_KEYS,
  formatSdkworkEnterpriseCertificationMessage,
  formatSdkworkEnterpriseCertificationTemplate,
  sdkworkEnterpriseCertificationEnUsMessages,
  sdkworkEnterpriseCertificationMessages,
  sdkworkEnterpriseCertificationZhCnMessages,
  type SdkworkEnterpriseCertificationMessageKey,
} from './i18n/index.ts';
