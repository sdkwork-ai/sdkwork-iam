import { SDKWORK_ENTERPRISE_CERTIFICATION_MESSAGE_KEYS as K } from './message-keys.ts';

/**
 * Canonical en-US copy for the enterprise certification component.
 *
 * Nouns follow the documents an overseas applicant actually holds (certificate
 * of incorporation, company registration number, director), so the English copy
 * is not a literal translation of the Chinese legal vocabulary.
 */
export const sdkworkEnterpriseCertificationEnUsMessages: Readonly<Record<string, string>> = {
  [K.actionBack]: 'Back',
  [K.actionContinue]: 'Continue',
  [K.actionDismiss]: 'Dismiss',
  [K.actionLogin]: 'Sign in',
  [K.actionRefresh]: 'Refresh status',
  [K.actionResubmit]: 'Resubmit certification',
  [K.actionRetry]: 'Retry',
  [K.actionSubmit]: 'Submit for review',
  [K.actionUpload]: 'Upload file',
  [K.errorAlreadyPending]: 'A certification for this organization is already under review.',
  [K.errorAlreadyVerified]: 'This organization is already certified.',
  [K.errorDuplicateSubject]: 'Another organization has already used this registration number.',
  [K.errorEntityTypeRequired]: 'Select the legal entity type.',
  [K.errorEntityTypeUnsupported]: 'This entity type does not apply to the selected region.',
  [K.errorEvidenceUploadFailed]: 'The file could not be uploaded. Check your connection and retry.',
  [K.errorForbidden]: 'Only an organization owner or administrator can certify the company.',
  [K.errorJurisdictionRequired]: 'Select the registration region.',
  [K.errorLegalNameRequired]: 'Enter the legal name exactly as it appears on the certificate.',
  [K.errorLegalRepresentativeIdChecksum]:
    'The identity number failed its check digit. Verify it and try again.',
  [K.errorLegalRepresentativeIdRequired]: 'Enter the legal representative identity number.',
  [K.errorLicenseRequired]: 'Upload the certificate of incorporation.',
  [K.errorLoadFailed]: 'The certification could not be loaded. Try again later.',
  [K.errorNotResubmittable]: 'The current status does not allow a resubmission.',
  [K.errorRegisteredAddressRequired]: 'Enter the registered address.',
  [K.errorRegistrationCountryFormat]: 'Select a valid registration country.',
  [K.errorRegistrationCountryRequired]: 'Select the registration country.',
  [K.errorRepresentativeAttestationRequired]: 'Confirm that this person is correctly listed.',
  [K.errorRepresentativeEmailInvalid]: 'Enter a valid email address.',
  [K.errorRepresentativeNameRequired]: 'Enter the full name.',
  [K.errorRepresentativePhoneInvalid]: 'Enter a valid phone number.',
  [K.errorSubjectIdChecksum]: 'The unified social credit code failed its check digit.',
  [K.errorSubjectIdFormat]: 'A registration number contains only letters and digits.',
  [K.errorSubjectIdRequired]: 'Enter the company registration number.',
  [K.errorSubjectIdTooLong]: 'The identifier is too long.',
  [K.errorSubjectIdTypeRequired]: 'Select the identifier type.',
  [K.errorSupportingEvidenceTooMany]: 'Too many supporting documents.',
  [K.errorUnavailable]: 'Enterprise certification is temporarily unavailable.',
  [K.errorUnknown]: 'Something went wrong. Try again.',
  [K.errorUnauthenticated]: 'Your session expired. Sign in again.',
  [K.fieldEmail]: 'Email',
  [K.fieldEntityType]: 'Entity type',
  [K.fieldJurisdiction]: 'Registration region',
  [K.fieldLegalName]: 'Legal name',
  [K.fieldLicense]: 'Certificate of incorporation',
  [K.fieldPhone]: 'Phone',
  [K.fieldRegisteredAddress]: 'Registered address',
  [K.fieldRegistrationCountry]: 'Registration country',
  [K.fieldRepresentativeName]: 'Full name',
  [K.fieldSubjectId]: 'Company registration number',
  [K.fieldSupportingEvidence]: 'Supporting documents',
  [K.fieldTaxId]: 'Tax ID',
  [K.fieldTradingName]: 'Trading name',
  [K.stepEntityHint]: 'Enter the registration details exactly as they appear on the certificate.',
  [K.stepEntityTitle]: 'Company details',
  [K.stepEvidenceHint]:
    'Upload a clear photo or scan of the certificate of incorporation. JPG, PNG, WebP, and PDF are accepted.',
  [K.stepEvidenceTitle]: 'Certificate of incorporation',
  [K.stepJurisdictionHint]:
    'Select where the company is registered; the requirements follow that region.',
  [K.stepJurisdictionTitle]: 'Registration region',
  [K.stepRepresentativesHint]:
    'The legal representative and business administrator are used for contracting and billing contact.',
  [K.stepRepresentativesTitle]: 'Legal representative and administrator',
  [K.stepReviewHint]: 'Check the details below. Submission starts a manual review.',
  [K.stepReviewTitle]: 'Review and submit',
  [K.stepSubjectHint]: 'Enter the company registration number from the certificate.',
  [K.stepSubjectTitle]: 'Company identity',
  [K.statusExpiredDescription]:
    'The certification expired. Resubmit to restore the organization entitlements.',
  [K.statusExpiredTitle]: 'Certification expired',
  [K.statusForbiddenDescription]:
    'Only an organization owner or administrator can certify the company. Ask your administrator.',
  [K.statusForbiddenTitle]: 'No permission to submit',
  [K.statusPendingDescription]:
    'Your documents were submitted. Review usually completes within one business day.',
  [K.statusPendingTitle]: 'Under review',
  [K.statusRejectedDescription]:
    'The certification was rejected. Fix the stated reason and resubmit.',
  [K.statusRejectedTitle]: 'Certification rejected',
  [K.statusVerifiedDescription]:
    'The company is certified. You can buy organization plans and bill against the organization.',
  [K.statusVerifiedTitle]: 'Company certified',

  // Surface chrome shared by every renderer; see the zh-CN bundle note.
  'enterprise_certification.title': 'Company certification',
  'enterprise_certification.subtitle':
    'Certify the company to buy organization plans and assign team seats.',
  'enterprise_certification.loading': 'Loading certification details…',
  'enterprise_certification.action.add_supporting': 'Add supporting document',
  'enterprise_certification.action.done': 'Done',
  'enterprise_certification.action.remove_file': 'Remove this file',
  'enterprise_certification.action.replace_file': 'Replace file',
  'enterprise_certification.action.start': 'Start certification',
  'enterprise_certification.action.view_status': 'View certification status',
  'enterprise_certification.entity_type.branch': 'Branch office',
  'enterprise_certification.entity_type.company': 'Limited company',
  'enterprise_certification.entity_type.enterprise_legal_person': 'Legal person enterprise',
  'enterprise_certification.entity_type.individual_business': 'Individual business',
  'enterprise_certification.entity_type.llp': 'Limited liability partnership',
  'enterprise_certification.entity_type.non_profit': 'Non-profit organization',
  'enterprise_certification.entity_type.partnership': 'Partnership',
  'enterprise_certification.entity_type.sole_trader': 'Sole trader',
  'enterprise_certification.entry.description':
    'Certify the company to use organization billing and team seats.',
  'enterprise_certification.entry.description_no_org':
    'Certify the company to buy organization plans. This account has no company organization yet.',
  'enterprise_certification.entry.title': 'Company certification',
  'enterprise_certification.error.fix_fields': 'Fix the highlighted fields first.',
  'enterprise_certification.error.license_too_large':
    'The file exceeds the size limit. Compress it and upload again.',
  'enterprise_certification.evidence_kind.authorization_letter': 'Letter of authorization',
  'enterprise_certification.evidence_kind.business_license': 'Business license',
  'enterprise_certification.evidence_kind.certificate_of_incorporation':
    'Certificate of incorporation',
  'enterprise_certification.evidence_kind.legal_representative_id':
    'Legal representative identity document',
  'enterprise_certification.evidence_kind.other': 'Supporting document',
  'enterprise_certification.field.attestation':
    'I confirm these details are accurate and consent to their processing for company verification.',
  'enterprise_certification.field.entity_type_placeholder': 'Select the entity type',
  'enterprise_certification.field.legal_name_placeholder': 'Legal name exactly as registered',
  'enterprise_certification.field.legal_representative_id':
    'Legal representative identity number',
  'enterprise_certification.field.phone_country_code': 'Country code',
  'enterprise_certification.field.subject_id_hint_cn':
    'The 18-character unified social credit code printed on the business license.',
  'enterprise_certification.field.subject_id_hint_overseas':
    'The registration number on the certificate of incorporation.',
  'enterprise_certification.field.subject_id_type': 'Identifier type',
  'enterprise_certification.field.subject_id_type_placeholder': 'Select the identifier type',
  'enterprise_certification.jurisdiction.cn': 'Mainland China',
  'enterprise_certification.jurisdiction.cn_hint':
    'Requires a business license and the 18-character unified social credit code.',
  'enterprise_certification.jurisdiction.overseas': 'Outside mainland China',
  'enterprise_certification.jurisdiction.overseas_hint':
    'Requires the certificate of incorporation, registration number, and registered address.',
  'enterprise_certification.representative_role.business_administrator': 'Business administrator',
  'enterprise_certification.representative_role.legal_representative': 'Legal representative',
  'enterprise_certification.status.section_title': 'Company certification',
  'enterprise_certification.status.unverified_description':
    'Certify the company to enable organization billing and team seats.',
  'enterprise_certification.status.unverified_title': 'Not certified yet',
  'enterprise_certification.status.valid_until': 'Valid until ',
  'enterprise_certification.subject_id_type.registration_number': 'Company registration number',
  'enterprise_certification.subject_id_type.uscc': 'Unified social credit code',
};
