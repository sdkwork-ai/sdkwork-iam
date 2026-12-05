/**
 * Public vocabulary and port contracts of the enterprise certification core.
 *
 * These types are the seam between the business rules (this package) and every
 * rendering surface (PC React, H5, mini program, Flutter, Harmony). A surface
 * imports the types and the controller, never the rules; a host imports the
 * ports and implements them with its own generated SDK client.
 *
 * Framework neutrality is a hard rule: nothing here imports React, a DOM API, a
 * platform global (`window`, `uni`, `plus`), or an SDK client.
 */

/** Jurisdiction profile selector; the same state machine runs both. */
export type SdkworkEnterpriseCertificationJurisdiction = 'CN' | 'OVERSEAS';

/** Coarse verification state of the organization, owned by IAM. */
export type SdkworkEnterpriseVerificationStatus =
  | 'unverified'
  | 'pending'
  | 'verified'
  | 'rejected'
  | 'expired'
  | 'revoked';

/** Legal entity type accepted by one jurisdiction profile. */
export type SdkworkEnterpriseEntityType =
  | 'enterprise_legal_person'
  | 'individual_business'
  | 'branch'
  | 'company'
  | 'llp'
  | 'partnership'
  | 'sole_trader'
  | 'non_profit';

/** Registration identifier shape accepted by one jurisdiction profile. */
export type SdkworkEnterpriseSubjectIdType =
  | 'unified_social_credit_code'
  | 'registration_number';

/** Evidence kind a submission may attach. */
export type SdkworkEnterpriseEvidenceKind =
  | 'business_license'
  | 'certificate_of_incorporation'
  | 'authorization_letter'
  | 'legal_representative_id'
  | 'other';

/** Role of one person the certification collects. */
export type SdkworkEnterpriseRepresentativeRole =
  | 'legal_representative'
  | 'business_administrator';

/** Who reviews the attempt. */
export type SdkworkEnterpriseVerificationMethod = 'manual' | 'vendor';

/** MIME types the evidence upload accepts after magic-byte sniffing. */
export type SdkworkEnterpriseEvidenceMimeType =
  | 'image/jpeg'
  | 'image/png'
  | 'image/webp'
  | 'application/pdf';

/**
 * The closed step set of the certification flow.
 *
 * `review` is the read-back step before submission; `submitted`, `verified`,
 * `rejected`, and `expired` are outcome steps that reuse the same shell.
 */
export type SdkworkEnterpriseCertificationStep =
  | 'loading'
  | 'jurisdiction'
  | 'entity'
  | 'subject'
  | 'evidence'
  | 'representatives'
  | 'review'
  | 'submitting'
  | 'submitted'
  | 'verified'
  | 'rejected'
  | 'expired'
  | 'forbidden'
  | 'loadFailed';

/** Field requirement flags one profile publishes. */
export interface SdkworkEnterpriseCertificationProfileFields {
  readonly registrationCountry: boolean;
  readonly taxId: boolean;
  readonly registeredAddress: boolean;
  readonly tradingName: boolean;
  readonly legalRepresentativeIdNumber: boolean;
  readonly legalRepresentativeIdType: boolean;
  readonly email: boolean;
  readonly phone: boolean;
}

/** One jurisdiction profile as served by the profiles endpoint. */
export interface SdkworkEnterpriseCertificationProfile {
  readonly jurisdiction: SdkworkEnterpriseCertificationJurisdiction;
  readonly entityTypes: readonly SdkworkEnterpriseEntityType[];
  readonly subjectIdTypes: readonly SdkworkEnterpriseSubjectIdType[];
  readonly primaryEvidenceKind: SdkworkEnterpriseEvidenceKind;
  readonly evidenceKinds: readonly SdkworkEnterpriseEvidenceKind[];
  readonly acceptedEvidenceMimeTypes: readonly SdkworkEnterpriseEvidenceMimeType[];
  readonly maxEvidenceBytes: number;
  readonly maxSupportingEvidence: number;
  readonly requiredRepresentativeRoles: readonly SdkworkEnterpriseRepresentativeRole[];
  readonly fields: SdkworkEnterpriseCertificationProfileFields;
  readonly verificationMethod: SdkworkEnterpriseVerificationMethod;
}

/** One representative as the applicant fills it in. */
export interface SdkworkEnterpriseRepresentativeDraft {
  readonly role: SdkworkEnterpriseRepresentativeRole;
  readonly fullName: string;
  readonly phone: string;
  readonly phoneCountryCode: string;
  readonly email: string;
  readonly idDocumentType: string;
  readonly idDocumentNumber: string;
  readonly idDocumentCountry: string;
  readonly attestationAccepted: boolean;
}

/** One uploaded evidence reference. */
export interface SdkworkEnterpriseEvidenceDraft {
  readonly evidenceId: string;
  readonly evidenceKind: SdkworkEnterpriseEvidenceKind;
  readonly fileName: string;
  readonly mimeType: SdkworkEnterpriseEvidenceMimeType;
  readonly byteSize: number;
}

/** Everything the applicant has entered so far. */
export interface SdkworkEnterpriseCertificationDraft {
  readonly jurisdiction: SdkworkEnterpriseCertificationJurisdiction | null;
  readonly entityType: SdkworkEnterpriseEntityType | '';
  readonly subjectIdType: SdkworkEnterpriseSubjectIdType | '';
  readonly subjectId: string;
  readonly registrationCountry: string;
  readonly taxId: string;
  readonly legalName: string;
  readonly tradingName: string;
  readonly registeredAddress: string;
  readonly licenseEvidence: SdkworkEnterpriseEvidenceDraft | null;
  readonly supportingEvidence: readonly SdkworkEnterpriseEvidenceDraft[];
  readonly representatives: Readonly<Record<SdkworkEnterpriseRepresentativeRole, SdkworkEnterpriseRepresentativeDraft>>;
}

/** One field-level validation failure. */
export interface SdkworkEnterpriseCertificationFieldError {
  /** Draft field path, e.g. `subjectId` or `representatives.legal_representative.phone`. */
  readonly field: string;
  /** Stable machine reason (`required`, `checksum_failed`, `invalid`, ...). */
  readonly reason: string;
  /** Localized message key the surface resolves. */
  readonly messageKey: string;
}

/** Organization certification state as the read endpoint serves it. */
export interface SdkworkEnterpriseCertificationState {
  readonly organizationId: string;
  readonly verificationStatus: SdkworkEnterpriseVerificationStatus;
  readonly canSubmit: boolean;
  readonly canResubmit: boolean;
  readonly certification: SdkworkEnterpriseCertificationRecord | null;
  readonly requiredActions: readonly string[];
}

/** One stored attempt as the read endpoint serves it. */
export interface SdkworkEnterpriseCertificationRecord {
  readonly certificationId: string;
  readonly jurisdiction: SdkworkEnterpriseCertificationJurisdiction;
  readonly entityType: SdkworkEnterpriseEntityType;
  readonly subjectIdType: SdkworkEnterpriseSubjectIdType;
  readonly subjectId: string;
  readonly registrationCountry?: string | null;
  readonly legalName: string;
  readonly tradingName?: string | null;
  readonly registeredAddress?: string | null;
  readonly licenseEvidenceId?: string | null;
  readonly supportingEvidenceIds: readonly string[];
  readonly verificationMethod: SdkworkEnterpriseVerificationMethod;
  readonly status: SdkworkEnterpriseVerificationStatus;
  readonly submittedAt?: string | null;
  readonly decidedAt?: string | null;
  readonly rejectionReason?: string | null;
  readonly validUntil?: string | null;
  readonly representatives: readonly SdkworkEnterpriseCertificationRepresentative[];
  readonly canResubmit: boolean;
}

/** One representative as the read endpoint serves it (masked). */
export interface SdkworkEnterpriseCertificationRepresentative {
  readonly representativeId: string;
  readonly role: SdkworkEnterpriseRepresentativeRole;
  readonly fullName: string;
  readonly phone: string;
  readonly phoneCountryCode?: string | null;
  readonly email?: string | null;
  readonly idDocumentType?: string | null;
  readonly idDocumentNumberMasked?: string | null;
  readonly idDocumentCountry?: string | null;
  readonly attestedAt?: string | null;
}

/** A file the surface handed to the core, before upload. */
export interface SdkworkEnterpriseEvidenceFile {
  readonly fileName: string;
  readonly mimeType: string;
  readonly byteSize: number;
  /** Resolves to standard base64 without a data-URL prefix. */
  readBase64(): Promise<string>;
}

/**
 * Transport port the host implements with its own generated SDK client.
 *
 * Every method rejects with {@link SdkworkEnterpriseCertificationError} so the
 * controller can render one localized message per machine reason without
 * inspecting a transport envelope.
 */
export interface SdkworkEnterpriseCertificationGateway {
  /** Jurisdiction profiles and accepted vocabulary. */
  listProfiles(signal?: AbortSignal): Promise<readonly SdkworkEnterpriseCertificationProfile[]>;
  /** Current state of one organization's certification. */
  retrieveState(
    organizationId: string,
    signal?: AbortSignal,
  ): Promise<SdkworkEnterpriseCertificationState>;
  /** Uploads one evidence file and resolves its opaque id. */
  uploadEvidence(
    input: SdkworkEnterpriseEvidenceUploadInput,
    signal?: AbortSignal,
  ): Promise<SdkworkEnterpriseEvidenceDraft>;
  /** Creates the review attempt. */
  submit(input: SdkworkEnterpriseCertificationSubmission, signal?: AbortSignal): Promise<void>;
  /** Creates a new attempt after a rejection or an expiry. */
  resubmit(input: SdkworkEnterpriseCertificationSubmission, signal?: AbortSignal): Promise<void>;
}

/** One evidence upload request. */
export interface SdkworkEnterpriseEvidenceUploadInput {
  readonly organizationId: string;
  readonly evidenceKind: SdkworkEnterpriseEvidenceKind;
  readonly contentType: SdkworkEnterpriseEvidenceMimeType;
  readonly fileName: string;
  readonly contentBase64: string;
}

/** The wire submission the gateway sends. */
export interface SdkworkEnterpriseCertificationSubmission {
  readonly organizationId: string;
  readonly jurisdiction: SdkworkEnterpriseCertificationJurisdiction;
  readonly entityType: SdkworkEnterpriseEntityType;
  readonly subjectIdType: SdkworkEnterpriseSubjectIdType;
  readonly subjectId: string;
  readonly registrationCountry?: string;
  readonly taxId?: string;
  readonly legalName: string;
  readonly tradingName?: string;
  readonly registeredAddress?: string;
  readonly licenseEvidenceId: string;
  readonly supportingEvidenceIds: readonly string[];
  readonly representatives: readonly SdkworkEnterpriseCertificationSubmissionRepresentative[];
  readonly verificationMethod: SdkworkEnterpriseVerificationMethod;
}

/** One representative inside the wire submission. */
export interface SdkworkEnterpriseCertificationSubmissionRepresentative {
  readonly role: SdkworkEnterpriseRepresentativeRole;
  readonly fullName: string;
  readonly phone: string;
  readonly phoneCountryCode?: string;
  readonly email?: string;
  readonly idDocumentType?: string;
  readonly idDocumentNumber?: string;
  readonly idDocumentCountry?: string;
  readonly attestationAccepted: boolean;
}

/**
 * Machine-readable failure classification.
 *
 * The vocabulary mirrors what the IAM app-api actually answers; the surface maps
 * a reason onto copy and never renders a raw wire code.
 */
export type SdkworkEnterpriseCertificationErrorReason =
  | 'unauthenticated'
  | 'forbidden'
  | 'not_found'
  | 'already_pending'
  | 'already_verified'
  | 'not_resubmittable'
  | 'duplicate_subject'
  | 'invalid'
  | 'evidence_upload_failed'
  | 'unavailable'
  | 'aborted'
  | 'unknown';

/** Normalized certification failure thrown by a gateway implementation. */
export class SdkworkEnterpriseCertificationError extends Error {
  /** Stable machine reason the surface switches on. */
  readonly reason: SdkworkEnterpriseCertificationErrorReason;
  /** The draft field the backend rejected, when it named one. */
  readonly field: string | undefined;
  /** HTTP status when the failure came from the wire. */
  readonly httpStatus: number | undefined;

  constructor(
    reason: SdkworkEnterpriseCertificationErrorReason,
    message: string,
    options: { field?: string; httpStatus?: number } = {},
  ) {
    super(message);
    this.name = 'SdkworkEnterpriseCertificationError';
    this.reason = reason;
    this.field = options.field;
    this.httpStatus = options.httpStatus;
  }
}
