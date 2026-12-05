/**
 * Draft validation shared by every surface.
 *
 * The rules live here, once. A PC form, an H5 form, a WeChat mini program, and a
 * Flutter form all call the same functions and therefore show the same message
 * for the same input. The backend re-checks every rule (see
 * `enterprise_certification.rs`); this module exists so the applicant is told
 * before the round trip, not so the server can trust the client.
 *
 * Pure functions only: no I/O, no clock, no locale resource lookup. Each failure
 * carries a message key and the surface resolves it.
 */

import type {
  SdkworkEnterpriseCertificationDraft,
  SdkworkEnterpriseCertificationFieldError,
  SdkworkEnterpriseCertificationJurisdiction,
  SdkworkEnterpriseCertificationProfile,
  SdkworkEnterpriseRepresentativeDraft,
  SdkworkEnterpriseRepresentativeRole,
} from '../types/contracts.ts';

/** Weights of the 18-character unified social credit code (GB 32100-2015). */
const USCC_WEIGHTS = [1, 3, 9, 27, 19, 26, 16, 17, 20, 29, 25, 13, 8, 24, 10, 30, 28] as const;

/** Code alphabet of the unified social credit code; index 31 is not issued. */
const USCC_ALPHABET = '0123456789ABCDEFGHJKLMNPQRTUWXY';

/** Weights of the 18-digit resident identity card check character (GB 11643). */
const CN_ID_WEIGHTS = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2] as const;

/** Check characters of the resident identity card, indexed by weight sum mod 11. */
const CN_ID_CHECK = ['1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2'] as const;

/**
 * Verifies a unified social credit code (统一社会信用代码).
 *
 * The check digit is a modulo-31 weighted sum; the alphabet omits `I`, `O`, `S`,
 * `V`, and `Z` so they cannot be confused with digits. This mirrors the server
 * rule exactly, so the two cannot disagree.
 *
 * @param code - the applicant-supplied code, case insensitive.
 * @returns `true` when the format and the check digit are both valid.
 */
export function isValidUnifiedSocialCreditCode(code: string): boolean {
  const normalized = code.trim().toUpperCase();
  if (normalized.length !== 18) {
    return false;
  }
  const characters = [...normalized];
  const check = USCC_ALPHABET.indexOf(characters[17] ?? '');
  if (check < 0) {
    return false;
  }
  let sum = 0;
  for (let index = 0; index < 17; index += 1) {
    const value = USCC_ALPHABET.indexOf(characters[index] ?? '');
    if (value < 0) {
      return false;
    }
    sum += value * (USCC_WEIGHTS[index] ?? 0);
  }
  const remainder = sum % 31;
  const expected = remainder === 0 ? 0 : 31 - remainder;
  return expected === check;
}

/**
 * Verifies an 18-digit resident identity card number (居民身份证号码).
 *
 * @param value - the upper-cased candidate.
 * @returns `true` when the birth date is plausible and the check character
 *   matches.
 */
export function isValidCnIdDocument(value: string): boolean {
  const normalized = value.trim().toUpperCase();
  if (!/^\d{17}[0-9X]$/u.test(normalized)) {
    return false;
  }
  const birth = normalized.slice(6, 14);
  const year = Number.parseInt(birth.slice(0, 4), 10);
  const month = Number.parseInt(birth.slice(4, 6), 10);
  const day = Number.parseInt(birth.slice(6, 8), 10);
  if (year < 1900 || year > 2100 || month < 1 || month > 12 || day < 1 || day > 31) {
    return false;
  }
  let sum = 0;
  for (let index = 0; index < 17; index += 1) {
    sum += Number.parseInt(normalized[index] ?? '0', 10) * (CN_ID_WEIGHTS[index] ?? 0);
  }
  return CN_ID_CHECK[sum % 11] === normalized[17];
}

/**
 * Normalizes a phone number to E.164.
 *
 * @param countryCode - the dial prefix without `+`, e.g. `86` or `1`.
 * @param raw - the national or international number as typed.
 * @returns the normalized `+<country><number>` value, or `null`.
 */
export function normalizeE164Phone(countryCode: string, raw: string): string | null {
  const digits = raw.replace(/\D/gu, '');
  if (digits.length === 0) {
    return null;
  }
  const country = countryCode.replace(/\D/gu, '');
  const isInternational = raw.trimStart().startsWith('+');
  let combined: string;
  if (isInternational) {
    combined = digits;
  } else if (country.length > 0 && !digits.startsWith(country)) {
    combined = `${country}${digits}`;
  } else if (country.length > 0) {
    combined = digits;
  } else {
    return null;
  }
  if (combined.length < 7 || combined.length > 15 || combined.startsWith('0')) {
    return null;
  }
  return `+${combined}`;
}

/** Trims a value and reports whether it survives the length ceiling. */
function normalizeText(raw: string, maxLength = 512): string | null {
  const trimmed = raw.trim();
  if (trimmed.length === 0 || trimmed.length > maxLength) {
    return null;
  }
  return trimmed;
}

/** Builds one field error. */
function fieldError(
  field: string,
  reason: string,
  messageKey: string,
): SdkworkEnterpriseCertificationFieldError {
  return { field, messageKey, reason };
}

/** Representative roles in the order the form presents them. */
export const SDKWORK_ENTERPRISE_REPRESENTATIVE_ROLE_ORDER: readonly SdkworkEnterpriseRepresentativeRole[] =
  ['legal_representative', 'business_administrator'];

/**
 * Creates an empty draft for one jurisdiction.
 *
 * @param jurisdiction - the chosen profile, or `null` before the choice.
 * @returns a draft with a representative slot for every required role.
 */
export function createSdkworkEnterpriseCertificationDraft(
  jurisdiction: SdkworkEnterpriseCertificationJurisdiction | null,
): SdkworkEnterpriseCertificationDraft {
  return {
    entityType: '',
    jurisdiction,
    legalName: '',
    licenseEvidence: null,
    registeredAddress: '',
    registrationCountry: jurisdiction === 'OVERSEAS' ? '' : 'CN',
    representatives: {
      business_administrator: createRepresentativeDraft('business_administrator'),
      legal_representative: createRepresentativeDraft('legal_representative'),
    },
    subjectId: '',
    subjectIdType: '',
    supportingEvidence: [],
    taxId: '',
    tradingName: '',
  };
}

/** Creates one empty representative draft. */
export function createRepresentativeDraft(
  role: SdkworkEnterpriseRepresentativeRole,
): SdkworkEnterpriseRepresentativeDraft {
  return {
    attestationAccepted: false,
    email: '',
    fullName: '',
    idDocumentCountry: '',
    idDocumentNumber: '',
    idDocumentType: role === 'legal_representative' ? 'ID_CARD' : '',
    phone: '',
    phoneCountryCode: '86',
    role,
  };
}

/**
 * Validates the identity step (jurisdiction + entity + registration identity).
 *
 * @param draft - the current draft.
 * @param profile - the selected profile, when known.
 * @returns every field error, empty when the step may advance.
 */
export function validateSdkworkEnterpriseIdentityStep(
  draft: SdkworkEnterpriseCertificationDraft,
  profile: SdkworkEnterpriseCertificationProfile | null,
): readonly SdkworkEnterpriseCertificationFieldError[] {
  const errors: SdkworkEnterpriseCertificationFieldError[] = [];
  if (draft.jurisdiction === null) {
    errors.push(fieldError('jurisdiction', 'required', 'enterprise_certification.error.jurisdiction_required'));
    return errors;
  }
  if (profile !== null && draft.entityType === '') {
    errors.push(fieldError('entityType', 'required', 'enterprise_certification.error.entity_type_required'));
  } else if (profile !== null && !profile.entityTypes.includes(draft.entityType as never)) {
    errors.push(
      fieldError('entityType', 'unsupported', 'enterprise_certification.error.entity_type_unsupported'),
    );
  }
  if (profile !== null && draft.subjectIdType === '') {
    errors.push(
      fieldError('subjectIdType', 'required', 'enterprise_certification.error.subject_id_type_required'),
    );
  }
  const subjectId = draft.subjectId.trim().toUpperCase().replace(/\s+/gu, '');
  if (subjectId.length === 0) {
    errors.push(fieldError('subjectId', 'required', 'enterprise_certification.error.subject_id_required'));
  } else if (subjectId.length > 64) {
    errors.push(fieldError('subjectId', 'too_long', 'enterprise_certification.error.subject_id_too_long'));
  } else if (draft.jurisdiction === 'CN' && !isValidUnifiedSocialCreditCode(subjectId)) {
    errors.push(
      fieldError(
        'subjectId',
        'checksum_failed',
        'enterprise_certification.error.subject_id_checksum',
      ),
    );
  } else if (draft.jurisdiction === 'OVERSEAS' && !/^[A-Z0-9]+$/u.test(subjectId)) {
    errors.push(
      fieldError('subjectId', 'format', 'enterprise_certification.error.subject_id_format'),
    );
  }
  if (normalizeText(draft.legalName) === null) {
    errors.push(fieldError('legalName', 'required', 'enterprise_certification.error.legal_name_required'));
  }
  if (draft.jurisdiction === 'OVERSEAS') {
    const country = draft.registrationCountry.trim().toUpperCase();
    if (country.length === 0) {
      errors.push(
        fieldError(
          'registrationCountry',
          'required',
          'enterprise_certification.error.registration_country_required',
        ),
      );
    } else if (!/^[A-Z]{2}$/u.test(country)) {
      errors.push(
        fieldError(
          'registrationCountry',
          'format',
          'enterprise_certification.error.registration_country_format',
        ),
      );
    }
    if (normalizeText(draft.registeredAddress) === null) {
      errors.push(
        fieldError(
          'registeredAddress',
          'required',
          'enterprise_certification.error.registered_address_required',
        ),
      );
    }
  }
  return errors;
}

/**
 * Validates the evidence step.
 *
 * @param draft - the current draft.
 * @returns the field errors for a missing or over-large certificate of record.
 */
export function validateSdkworkEnterpriseEvidenceStep(
  draft: SdkworkEnterpriseCertificationDraft,
  profile: SdkworkEnterpriseCertificationProfile | null,
): readonly SdkworkEnterpriseCertificationFieldError[] {
  if (draft.licenseEvidence === null) {
    return [fieldError('licenseEvidence', 'required', 'enterprise_certification.error.license_required')];
  }
  if (profile !== null && draft.supportingEvidence.length > profile.maxSupportingEvidence) {
    return [
      fieldError(
        'supportingEvidence',
        'too_many',
        'enterprise_certification.error.supporting_evidence_too_many',
      ),
    ];
  }
  return [];
}

/**
 * Validates one representative.
 *
 * The legal representative's identity number is required and checksum-verified
 * only for a CN submission, matching the server profile.
 *
 * @param draft - the current draft.
 * @param role - the representative slot to validate.
 * @returns the field errors for that slot, with role-qualified field paths.
 */
export function validateSdkworkEnterpriseRepresentative(
  draft: SdkworkEnterpriseCertificationDraft,
  role: SdkworkEnterpriseRepresentativeRole,
): readonly SdkworkEnterpriseCertificationFieldError[] {
  const representative = draft.representatives[role];
  const errors: SdkworkEnterpriseCertificationFieldError[] = [];
  const prefix = `representatives.${role}`;
  if (normalizeText(representative.fullName) === null) {
    errors.push(
      fieldError(`${prefix}.fullName`, 'required', 'enterprise_certification.error.representative_name_required'),
    );
  }
  if (normalizeE164Phone(representative.phoneCountryCode, representative.phone) === null) {
    errors.push(
      fieldError(`${prefix}.phone`, 'invalid', 'enterprise_certification.error.representative_phone_invalid'),
    );
  }
  const email = representative.email.trim();
  if (email.length > 0 && (!email.includes('@') || !email.includes('.') || email.includes(' '))) {
    errors.push(
      fieldError(`${prefix}.email`, 'invalid', 'enterprise_certification.error.representative_email_invalid'),
    );
  }
  if (draft.jurisdiction === 'CN' && role === 'legal_representative') {
    if (representative.idDocumentNumber.trim().length === 0) {
      errors.push(
        fieldError(
          `${prefix}.idDocumentNumber`,
          'required',
          'enterprise_certification.error.legal_representative_id_required',
        ),
      );
    } else if (!isValidCnIdDocument(representative.idDocumentNumber)) {
      errors.push(
        fieldError(
          `${prefix}.idDocumentNumber`,
          'checksum_failed',
          'enterprise_certification.error.legal_representative_id_checksum',
        ),
      );
    }
  }
  if (!representative.attestationAccepted) {
    errors.push(
      fieldError(
        `${prefix}.attestationAccepted`,
        'required',
        'enterprise_certification.error.representative_attestation_required',
      ),
    );
  }
  return errors;
}

/**
 * Validates the representatives step.
 *
 * @param draft - the current draft.
 * @returns every field error across both required roles.
 */
export function validateSdkworkEnterpriseRepresentativesStep(
  draft: SdkworkEnterpriseCertificationDraft,
): readonly SdkworkEnterpriseCertificationFieldError[] {
  return SDKWORK_ENTERPRISE_REPRESENTATIVE_ROLE_ORDER.flatMap((role) =>
    validateSdkworkEnterpriseRepresentative(draft, role),
  );
}

/**
 * Validates the whole draft, in step order.
 *
 * The submit action calls this so a change made on an earlier step cannot be
 * submitted over a later one that no longer holds.
 *
 * @param draft - the current draft.
 * @param profile - the selected profile.
 * @returns every field error, empty when the draft may be submitted.
 */
export function validateSdkworkEnterpriseCertificationDraft(
  draft: SdkworkEnterpriseCertificationDraft,
  profile: SdkworkEnterpriseCertificationProfile | null,
): readonly SdkworkEnterpriseCertificationFieldError[] {
  return [
    ...validateSdkworkEnterpriseIdentityStep(draft, profile),
    ...validateSdkworkEnterpriseEvidenceStep(draft, profile),
    ...validateSdkworkEnterpriseRepresentativesStep(draft),
  ];
}
