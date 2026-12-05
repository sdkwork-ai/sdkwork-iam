/**
 * `@sdkwork/iam-pc-enterprise-certification`
 *
 * The PC rendering of the enterprise certification flow. The rules, the state
 * machine, and the copy live in `@sdkwork/iam-enterprise-certification-core`;
 * this package only decides how each state looks on a desktop screen.
 */

export { SdkworkIamPcEnterpriseCertification } from './components/EnterpriseCertificationWizard.js';
export { SdkworkIamPcEnterpriseCertificationEntry } from './components/EnterpriseCertificationEntry.js';
export { SdkworkIamPcEnterpriseCertificationStatusCard } from './components/EnterpriseCertificationStatusCard.js';
export {
  ENTERPRISE_CERTIFICATION_KEYS,
  ENTERPRISE_CERTIFICATION_STEP_ORDER,
  formatSdkworkEnterpriseCertificationMessage,
  hasFieldErrors,
  readCertificationStepCopy,
  readFieldErrorKeys,
  resolveCertificationProgress,
  resolveCertificationStatusTone,
  resolveEntityTypeLabelKey,
  resolveEvidenceKindLabelKey,
  resolveRepresentativeRoleLabelKey,
  toCertificationErrorView,
  toCertificationStepView,
} from './services/certification-view.js';
export type {
  PkgCertificationErrorView,
  PkgCertificationStatusTone,
  PkgCertificationStepView,
  PkgCertificationTranslate,
  SdkworkIamPcEnterpriseCertificationEntryProps,
  SdkworkIamPcEnterpriseCertificationProps,
  SdkworkIamPcEnterpriseCertificationStatusCardProps,
} from './types/enterprise-certification-view-types.js';
