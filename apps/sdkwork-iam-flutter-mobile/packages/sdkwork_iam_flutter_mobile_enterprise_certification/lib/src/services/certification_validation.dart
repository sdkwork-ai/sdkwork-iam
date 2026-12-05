// SDKWORK-IAM-FLUTTER-ENTERPRISE-CERTIFICATION: authored validation layer.
/**
 * Draft validation, byte-for-byte the same rules the TypeScript core applies.
 *
 * Duplicating this across languages is a real maintenance cost, and it is the
 * price of a Flutter client that cannot run the shared TypeScript. The rules are
 * therefore kept tiny, total, and pinned by tests on both sides: the CN unified
 * social credit code checksum, the resident identity card checksum, E.164
 * normalization, and the jurisdiction profile requirements. The backend
 * re-validates all of it, so a divergence here shows up as a rejected submission,
 * never as an accepted wrong one.
 */

import '../models/certification_models.dart';

/// Weights of the 18-character unified social credit code (GB 32100-2015).
const List<int> _usccWeights = <int>[
  1, 3, 9, 27, 19, 26, 16, 17, 20, 29, 25, 13, 8, 24, 10, 30, 28,
];

/// Code alphabet of the unified social credit code; index 31 is not issued.
const String _usccAlphabet = '0123456789ABCDEFGHJKLMNPQRTUWXY';

/// Weights of the 18-digit resident identity card check character (GB 11643).
const List<int> _cnIdWeights = <int>[
  7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2,
];

/// Check characters of the resident identity card, by weight sum modulo 11.
const List<String> _cnIdCheck = <String>[
  '1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2',
];

/// Verifies a unified social credit code (统一社会信用代码).
bool isValidUnifiedSocialCreditCode(String code) {
  final String normalized = code.trim().toUpperCase();
  if (normalized.length != 18) {
    return false;
  }
  final int check = _usccAlphabet.indexOf(normalized[17]);
  if (check < 0) {
    return false;
  }
  int sum = 0;
  for (int index = 0; index < 17; index += 1) {
    final int value = _usccAlphabet.indexOf(normalized[index]);
    if (value < 0) {
      return false;
    }
    sum += value * _usccWeights[index];
  }
  final int remainder = sum % 31;
  final int expected = remainder == 0 ? 0 : 31 - remainder;
  return expected == check;
}

/// Verifies an 18-digit resident identity card number (居民身份证号码).
bool isValidCnIdDocument(String value) {
  final String normalized = value.trim().toUpperCase();
  if (!RegExp(r'^\d{17}[0-9X]$').hasMatch(normalized)) {
    return false;
  }
  final String birth = normalized.substring(6, 14);
  final int year = int.tryParse(birth.substring(0, 4)) ?? 0;
  final int month = int.tryParse(birth.substring(4, 6)) ?? 0;
  final int day = int.tryParse(birth.substring(6, 8)) ?? 0;
  if (year < 1900 || year > 2100 || month < 1 || month > 12 || day < 1 || day > 31) {
    return false;
  }
  int sum = 0;
  for (int index = 0; index < 17; index += 1) {
    sum += (int.tryParse(normalized[index]) ?? 0) * _cnIdWeights[index];
  }
  return _cnIdCheck[sum % 11] == normalized[17];
}

/// Normalizes a phone number to E.164.
String? normalizeE164Phone(String countryCode, String raw) {
  final String digits = raw.replaceAll(RegExp(r'\D'), '');
  if (digits.isEmpty) {
    return null;
  }
  final String country = countryCode.replaceAll(RegExp(r'\D'), '');
  final bool isInternational = raw.trimLeft().startsWith('+');
  final String combined;
  if (isInternational) {
    combined = digits;
  } else if (country.isNotEmpty && !digits.startsWith(country)) {
    combined = '$country$digits';
  } else if (country.isNotEmpty) {
    combined = digits;
  } else {
    return null;
  }
  if (combined.length < 7 || combined.length > 15 || combined.startsWith('0')) {
    return null;
  }
  return '+$combined';
}

/// An empty draft for one jurisdiction.
IamFlutterMobileCertificationDraft createCertificationDraft(
  IamFlutterMobileCertificationJurisdiction? jurisdiction,
) {
  return IamFlutterMobileCertificationDraft(
    jurisdiction: jurisdiction,
    registrationCountry:
        jurisdiction == IamFlutterMobileCertificationJurisdiction.overseas ? '' : 'CN',
    representatives: <IamFlutterMobileRepresentativeRole, IamFlutterMobileRepresentativeDraft>{
      for (final role in IamFlutterMobileRepresentativeRole.all)
        role: IamFlutterMobileRepresentativeDraft(role: role),
    },
  );
}

IamFlutterMobileCertificationFieldError _error(
  String field,
  String reason,
  String messageKey,
) {
  return IamFlutterMobileCertificationFieldError(
    field: field,
    reason: reason,
    messageKey: messageKey,
  );
}

/// Validates the identity step.
List<IamFlutterMobileCertificationFieldError> validateIdentityStep(
  IamFlutterMobileCertificationDraft draft,
  IamFlutterMobileCertificationProfile? profile,
) {
  final List<IamFlutterMobileCertificationFieldError> errors =
      <IamFlutterMobileCertificationFieldError>[];
  if (draft.jurisdiction == null) {
    errors.add(_error(
      'jurisdiction',
      'required',
      'enterprise_certification.error.jurisdiction_required',
    ));
    return errors;
  }
  if (profile != null && draft.entityType.isEmpty) {
    errors.add(_error(
      'entityType',
      'required',
      'enterprise_certification.error.entity_type_required',
    ));
  }
  final String subjectId = draft.subjectId.trim().toUpperCase().replaceAll(RegExp(r'\s'), '');
  if (subjectId.isEmpty) {
    errors.add(_error(
      'subjectId',
      'required',
      'enterprise_certification.error.subject_id_required',
    ));
  } else if (subjectId.length > 64) {
    errors.add(_error(
      'subjectId',
      'too_long',
      'enterprise_certification.error.subject_id_too_long',
    ));
  } else if (draft.jurisdiction == IamFlutterMobileCertificationJurisdiction.cn &&
      !isValidUnifiedSocialCreditCode(subjectId)) {
    errors.add(_error(
      'subjectId',
      'checksum_failed',
      'enterprise_certification.error.subject_id_checksum',
    ));
  } else if (draft.jurisdiction == IamFlutterMobileCertificationJurisdiction.overseas &&
      !RegExp(r'^[A-Z0-9]+$').hasMatch(subjectId)) {
    errors.add(_error(
      'subjectId',
      'format',
      'enterprise_certification.error.subject_id_format',
    ));
  }
  if (draft.legalName.trim().isEmpty) {
    errors.add(_error(
      'legalName',
      'required',
      'enterprise_certification.error.legal_name_required',
    ));
  }
  if (draft.jurisdiction == IamFlutterMobileCertificationJurisdiction.overseas) {
    final String country = draft.registrationCountry.trim().toUpperCase();
    if (country.isEmpty) {
      errors.add(_error(
        'registrationCountry',
        'required',
        'enterprise_certification.error.registration_country_required',
      ));
    } else if (!RegExp(r'^[A-Z]{2}$').hasMatch(country)) {
      errors.add(_error(
        'registrationCountry',
        'format',
        'enterprise_certification.error.registration_country_format',
      ));
    }
    if (draft.registeredAddress.trim().isEmpty) {
      errors.add(_error(
        'registeredAddress',
        'required',
        'enterprise_certification.error.registered_address_required',
      ));
    }
  }
  return errors;
}

/// Validates the evidence step.
List<IamFlutterMobileCertificationFieldError> validateEvidenceStep(
  IamFlutterMobileCertificationDraft draft,
  IamFlutterMobileCertificationProfile? profile,
) {
  if (draft.licenseEvidence == null) {
    return <IamFlutterMobileCertificationFieldError>[
      _error(
        'licenseEvidence',
        'required',
        'enterprise_certification.error.license_required',
      ),
    ];
  }
  if (profile != null && draft.supportingEvidence.length > profile.maxSupportingEvidence) {
    return <IamFlutterMobileCertificationFieldError>[
      _error(
        'supportingEvidence',
        'too_many',
        'enterprise_certification.error.supporting_evidence_too_many',
      ),
    ];
  }
  return const <IamFlutterMobileCertificationFieldError>[];
}

/// Validates one representative slot.
List<IamFlutterMobileCertificationFieldError> validateRepresentative(
  IamFlutterMobileCertificationDraft draft,
  IamFlutterMobileRepresentativeRole role,
) {
  final IamFlutterMobileRepresentativeDraft representative = draft.representative(role);
  final List<IamFlutterMobileCertificationFieldError> errors =
      <IamFlutterMobileCertificationFieldError>[];
  final String prefix = 'representatives.${role.wireValue}';
  if (representative.fullName.trim().isEmpty) {
    errors.add(_error(
      '$prefix.fullName',
      'required',
      'enterprise_certification.error.representative_name_required',
    ));
  }
  if (normalizeE164Phone(representative.phoneCountryCode, representative.phone) == null) {
    errors.add(_error(
      '$prefix.phone',
      'invalid',
      'enterprise_certification.error.representative_phone_invalid',
    ));
  }
  final String email = representative.email.trim();
  if (email.isNotEmpty &&
      (!email.contains('@') || !email.contains('.') || email.contains(' '))) {
    errors.add(_error(
      '$prefix.email',
      'invalid',
      'enterprise_certification.error.representative_email_invalid',
    ));
  }
  final bool isCnLegalRepresentative =
      draft.jurisdiction == IamFlutterMobileCertificationJurisdiction.cn &&
          role == IamFlutterMobileRepresentativeRole.legalRepresentative;
  if (isCnLegalRepresentative) {
    if (representative.idDocumentNumber.trim().isEmpty) {
      errors.add(_error(
        '$prefix.idDocumentNumber',
        'required',
        'enterprise_certification.error.legal_representative_id_required',
      ));
    } else if (!isValidCnIdDocument(representative.idDocumentNumber)) {
      errors.add(_error(
        '$prefix.idDocumentNumber',
        'checksum_failed',
        'enterprise_certification.error.legal_representative_id_checksum',
      ));
    }
  }
  if (!representative.attestationAccepted) {
    errors.add(_error(
      '$prefix.attestationAccepted',
      'required',
      'enterprise_certification.error.representative_attestation_required',
    ));
  }
  return errors;
}

/// Validates the representatives step.
List<IamFlutterMobileCertificationFieldError> validateRepresentativesStep(
  IamFlutterMobileCertificationDraft draft,
) {
  return <IamFlutterMobileCertificationFieldError>[
    for (final role in IamFlutterMobileRepresentativeRole.all)
      ...validateRepresentative(draft, role),
  ];
}

/// Validates the whole draft, in step order.
List<IamFlutterMobileCertificationFieldError> validateCertificationDraft(
  IamFlutterMobileCertificationDraft draft,
  IamFlutterMobileCertificationProfile? profile,
) {
  return <IamFlutterMobileCertificationFieldError>[
    ...validateIdentityStep(draft, profile),
    ...validateEvidenceStep(draft, profile),
    ...validateRepresentativesStep(draft),
  ];
}
