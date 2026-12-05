/**
 * `@sdkwork/iam-h5-enterprise-certification`
 *
 * The phone rendering of the enterprise certification flow.
 *
 * The flow itself — steps, validation, submission payload, evidence rules —
 * belongs to `@sdkwork/iam-enterprise-certification-core` and is identical to
 * PC. This package only re-lays it out for a narrow screen: one question group
 * per screen, a sticky action bar, and camera capture for the certificate,
 * which is how the document is actually obtained on a phone.
 */

export {
  SdkworkIamH5EnterpriseCertificationScreen,
  type SdkworkIamH5EnterpriseCertificationScreenProps,
} from './screens/EnterpriseCertificationScreen.js';
export {
  SdkworkIamH5EnterpriseCertificationStatusCard,
  type SdkworkIamH5EnterpriseCertificationStatusCardProps,
} from './components/EnterpriseCertificationStatusCard.js';
export {
  createSdkworkIamH5EnterpriseCertificationGateway,
  readSdkworkIamH5EvidenceFile,
  type SdkworkIamH5CertificationApiPort,
} from './services/h5-certification-gateway.js';
