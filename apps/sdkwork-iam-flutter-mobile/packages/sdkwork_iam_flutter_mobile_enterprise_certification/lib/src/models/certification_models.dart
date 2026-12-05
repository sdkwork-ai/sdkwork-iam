// SDKWORK-IAM-FLUTTER-ENTERPRISE-CERTIFICATION: authored model layer.
/**
 * Wire models and the transport port of the enterprise certification flow.
 *
 * The web surfaces share one headless controller written in TypeScript; a Flutter
 * app cannot run that code. This package therefore restates the same contract in
 * Dart — the same state machine, the same validation rules, the same evidence
 * admission — over the port declared here, so a Flutter client reaches the same
 * backend with the same semantics instead of a second, drifting implementation
 * of "what a valid application looks like".
 *
 * The port is the only seam: [IamFlutterMobileEnterpriseCertificationGateway] is
 * implemented by the generated Dart SDK adapter the bootstrap injects, and this
 * package never constructs a client or composes an HTTP request.
 */

/// Jurisdiction profile; the same state machine runs both.
enum IamFlutterMobileCertificationJurisdiction {
  /// Mainland China: business license plus unified social credit code.
  cn('CN'),

  /// Outside mainland China: certificate of incorporation plus registration
  /// number.
  overseas('OVERSEAS');

  const IamFlutterMobileCertificationJurisdiction(this.wireValue);

  /// Value the backend expects on the wire.
  final String wireValue;

  /// Parses a wire value; unknown values fall back to `cn` because that is the
  /// audience this surface was introduced for.
  static IamFlutterMobileCertificationJurisdiction fromWire(String? value) {
    return switch (value) {
      'OVERSEAS' => IamFlutterMobileCertificationJurisdiction.overseas,
      _ => IamFlutterMobileCertificationJurisdiction.cn,
    };
  }
}

/// Coarse verification state, owned by IAM.
enum IamFlutterMobileCertificationStatus {
  /// Never submitted.
  unverified('unverified'),

  /// Awaiting operator review.
  pending('pending'),

  /// Approved and within its validity window.
  verified('verified'),

  /// Review declined; the applicant may resubmit.
  rejected('rejected'),

  /// The validity window closed.
  expired('expired'),

  /// An operator revoked the certification.
  revoked('revoked');

  const IamFlutterMobileCertificationStatus(this.wireValue);

  /// Value the backend sends.
  final String wireValue;

  /// Parses a wire value; unknown values read as [unverified] so the surface
  /// offers the form instead of dead-ending.
  static IamFlutterMobileCertificationStatus fromWire(String? value) {
    for (final status in IamFlutterMobileCertificationStatus.values) {
      if (status.wireValue == value) {
        return status;
      }
    }
    return IamFlutterMobileCertificationStatus.unverified;
  }
}

/// Role of one person the certification collects.
enum IamFlutterMobileRepresentativeRole {
  /// 法定代表人 / director.
  legalRepresentative('legal_representative'),

  /// The person who operates the account day to day.
  businessAdministrator('business_administrator');

  const IamFlutterMobileRepresentativeRole(this.wireValue);

  /// Value the backend expects.
  final String wireValue;

  /// All roles, in the order the form presents them.
  static const List<IamFlutterMobileRepresentativeRole> all =
      <IamFlutterMobileRepresentativeRole>[
    IamFlutterMobileRepresentativeRole.legalRepresentative,
    IamFlutterMobileRepresentativeRole.businessAdministrator,
  ];
}

/// One jurisdiction profile as the backend publishes it.
class IamFlutterMobileCertificationProfile {
  const IamFlutterMobileCertificationProfile({
    required this.jurisdiction,
    required this.entityTypes,
    required this.subjectIdTypes,
    required this.primaryEvidenceKind,
    required this.acceptedEvidenceMimeTypes,
    required this.maxEvidenceBytes,
    required this.maxSupportingEvidence,
    required this.requiresRegistrationCountry,
    required this.requiresRegisteredAddress,
    required this.requiresLegalRepresentativeId,
    required this.requiresTradingName,
  });

  /// Which profile this is.
  final IamFlutterMobileCertificationJurisdiction jurisdiction;

  /// Accepted legal entity type codes.
  final List<String> entityTypes;

  /// Accepted registration identifier type codes.
  final List<String> subjectIdTypes;

  /// Evidence kind that carries the certificate of record.
  final String primaryEvidenceKind;

  /// MIME types the evidence upload accepts.
  final List<String> acceptedEvidenceMimeTypes;

  /// Largest accepted evidence file, in bytes.
  final int maxEvidenceBytes;

  /// Largest number of supporting documents.
  final int maxSupportingEvidence;

  /// Whether the overseas registration country is collected.
  final bool requiresRegistrationCountry;

  /// Whether the registered address is collected.
  final bool requiresRegisteredAddress;

  /// Whether the legal representative identity number is collected.
  final bool requiresLegalRepresentativeId;

  /// Whether the trading name is collected.
  final bool requiresTradingName;
}

/// One representative as the applicant fills it in.
class IamFlutterMobileRepresentativeDraft {
  const IamFlutterMobileRepresentativeDraft({
    required this.role,
    this.fullName = '',
    this.phone = '',
    this.phoneCountryCode = '86',
    this.email = '',
    this.idDocumentNumber = '',
    this.attestationAccepted = false,
  });

  /// Slot this draft fills.
  final IamFlutterMobileRepresentativeRole role;

  /// Full name as printed on the identity document.
  final String fullName;

  /// National or international number as typed.
  final String phone;

  /// Dial code without `+`.
  final String phoneCountryCode;

  /// Contact email.
  final String email;

  /// Resident identity number (CN legal representative only).
  final String idDocumentNumber;

  /// Whether the person confirmed their appointment.
  final bool attestationAccepted;

  /// Returns a copy with the supplied fields replaced.
  IamFlutterMobileRepresentativeDraft copyWith({
    String? fullName,
    String? phone,
    String? phoneCountryCode,
    String? email,
    String? idDocumentNumber,
    bool? attestationAccepted,
  }) {
    return IamFlutterMobileRepresentativeDraft(
      role: role,
      fullName: fullName ?? this.fullName,
      phone: phone ?? this.phone,
      phoneCountryCode: phoneCountryCode ?? this.phoneCountryCode,
      email: email ?? this.email,
      idDocumentNumber: idDocumentNumber ?? this.idDocumentNumber,
      attestationAccepted: attestationAccepted ?? this.attestationAccepted,
    );
  }
}

/// One uploaded evidence reference.
class IamFlutterMobileEvidenceDraft {
  const IamFlutterMobileEvidenceDraft({
    required this.evidenceId,
    required this.evidenceKind,
    required this.fileName,
    required this.mimeType,
    required this.byteSize,
  });

  /// Opaque id the upload returned.
  final String evidenceId;

  /// Kind the upload declared.
  final String evidenceKind;

  /// Original file name, shown to the applicant.
  final String fileName;

  /// Sniffed MIME type.
  final String mimeType;

  /// Stored size in bytes.
  final int byteSize;
}

/// Everything the applicant has entered so far.
class IamFlutterMobileCertificationDraft {
  const IamFlutterMobileCertificationDraft({
    this.jurisdiction,
    this.entityType = '',
    this.subjectIdType = '',
    this.subjectId = '',
    this.registrationCountry = 'CN',
    this.taxId = '',
    this.legalName = '',
    this.tradingName = '',
    this.registeredAddress = '',
    this.licenseEvidence,
    this.supportingEvidence = const <IamFlutterMobileEvidenceDraft>[],
    this.representatives = const <IamFlutterMobileRepresentativeRole,
        IamFlutterMobileRepresentativeDraft>{},
  });

  /// Selected profile.
  final IamFlutterMobileCertificationJurisdiction? jurisdiction;

  /// Selected entity type code.
  final String entityType;

  /// Selected identifier type code.
  final String subjectIdType;

  /// Registration identifier.
  final String subjectId;

  /// ISO 3166-1 alpha-2 registration country (overseas).
  final String registrationCountry;

  /// Tax identifier (overseas).
  final String taxId;

  /// Registered legal name.
  final String legalName;

  /// Trading name.
  final String tradingName;

  /// Registered address (overseas).
  final String registeredAddress;

  /// The certificate of record.
  final IamFlutterMobileEvidenceDraft? licenseEvidence;

  /// Additional documents.
  final List<IamFlutterMobileEvidenceDraft> supportingEvidence;

  /// Representative drafts keyed by role.
  final Map<IamFlutterMobileRepresentativeRole, IamFlutterMobileRepresentativeDraft>
      representatives;

  /// Reads one representative slot, creating an empty draft when absent.
  IamFlutterMobileRepresentativeDraft representative(
    IamFlutterMobileRepresentativeRole role,
  ) {
    return representatives[role] ??
        IamFlutterMobileRepresentativeDraft(role: role);
  }

  /// Returns a copy with the supplied fields replaced.
  IamFlutterMobileCertificationDraft copyWith({
    IamFlutterMobileCertificationJurisdiction? jurisdiction,
    String? entityType,
    String? subjectIdType,
    String? subjectId,
    String? registrationCountry,
    String? taxId,
    String? legalName,
    String? tradingName,
    String? registeredAddress,
    IamFlutterMobileEvidenceDraft? licenseEvidence,
    List<IamFlutterMobileEvidenceDraft>? supportingEvidence,
    Map<IamFlutterMobileRepresentativeRole, IamFlutterMobileRepresentativeDraft>?
        representatives,
  }) {
    return IamFlutterMobileCertificationDraft(
      jurisdiction: jurisdiction ?? this.jurisdiction,
      entityType: entityType ?? this.entityType,
      subjectIdType: subjectIdType ?? this.subjectIdType,
      subjectId: subjectId ?? this.subjectId,
      registrationCountry: registrationCountry ?? this.registrationCountry,
      taxId: taxId ?? this.taxId,
      legalName: legalName ?? this.legalName,
      tradingName: tradingName ?? this.tradingName,
      registeredAddress: registeredAddress ?? this.registeredAddress,
      licenseEvidence: licenseEvidence ?? this.licenseEvidence,
      supportingEvidence: supportingEvidence ?? this.supportingEvidence,
      representatives: representatives ?? this.representatives,
    );
  }
}

/// One field-level validation failure.
class IamFlutterMobileCertificationFieldError {
  const IamFlutterMobileCertificationFieldError({
    required this.field,
    required this.reason,
    required this.messageKey,
  });

  /// Draft field path, e.g. `subjectId`.
  final String field;

  /// Stable machine reason.
  final String reason;

  /// Message key the surface resolves.
  final String messageKey;
}

/// Machine-readable failure classification.
enum IamFlutterMobileCertificationErrorReason {
  /// The session is gone.
  unauthenticated,

  /// The caller may not certify this organization.
  forbidden,

  /// The organization or a record does not exist.
  notFound,

  /// An attempt is already under review.
  alreadyPending,

  /// The organization is already certified.
  alreadyVerified,

  /// The status does not allow a resubmission.
  notResubmittable,

  /// Another organization certified this registration number.
  duplicateSubject,

  /// A field was rejected.
  invalid,

  /// The agent could not store the uploaded file.
  evidenceUploadFailed,

  /// The service is unavailable.
  unavailable,

  /// The caller aborted.
  aborted,

  /// Anything else.
  unknown,
}

/// Normalized certification failure.
class IamFlutterMobileCertificationException implements Exception {
  const IamFlutterMobileCertificationException(
    this.reason,
    this.message, {
    this.field,
    this.httpStatus,
  });

  /// Machine reason the surface switches on.
  final IamFlutterMobileCertificationErrorReason reason;

  /// Human-readable server detail.
  final String message;

  /// Field the backend rejected, when it named one.
  final String? field;

  /// HTTP status, when the failure came from the wire.
  final int? httpStatus;

  @override
  String toString() => 'IamFlutterMobileCertificationException($reason): $message';
}

/// One file the surface handed to the flow, before upload.
class IamFlutterMobileEvidenceFile {
  const IamFlutterMobileEvidenceFile({
    required this.fileName,
    required this.mimeType,
    required this.byteSize,
    required this.readBase64,
  });

  /// Original file name.
  final String fileName;

  /// MIME type the picker reported.
  final String mimeType;

  /// Size in bytes.
  final int byteSize;

  /// Resolves the base64 payload; the read is a platform concern the caller owns.
  final Future<String> Function() readBase64;
}

/// The read-back state of one organization's certification.
class IamFlutterMobileCertificationState {
  const IamFlutterMobileCertificationState({
    required this.organizationId,
    required this.verificationStatus,
    required this.canSubmit,
    required this.canResubmit,
    this.rejectionReason,
    this.validUntil,
  });

  /// The organization this state describes.
  final String organizationId;

  /// Coarse status.
  final IamFlutterMobileCertificationStatus verificationStatus;

  /// Whether the caller may submit a new attempt.
  final bool canSubmit;

  /// Whether the caller may resubmit after a rejection or expiry.
  final bool canResubmit;

  /// Reason the reviewer gave, when rejected.
  final String? rejectionReason;

  /// Validity end, when verified.
  final String? validUntil;
}

/// The wire submission the gateway sends.
class IamFlutterMobileCertificationSubmission {
  const IamFlutterMobileCertificationSubmission({
    required this.organizationId,
    required this.jurisdiction,
    required this.entityType,
    required this.subjectIdType,
    required this.subjectId,
    required this.legalName,
    required this.licenseEvidenceId,
    required this.supportingEvidenceIds,
    required this.representatives,
    this.registrationCountry,
    this.taxId,
    this.tradingName,
    this.registeredAddress,
  });

  /// The organization being certified.
  final String organizationId;

  /// Selected profile.
  final IamFlutterMobileCertificationJurisdiction jurisdiction;

  /// Entity type code.
  final String entityType;

  /// Identifier type code.
  final String subjectIdType;

  /// Registration identifier, normalized to upper case.
  final String subjectId;

  /// Registered legal name.
  final String legalName;

  /// Certificate of record id.
  final String licenseEvidenceId;

  /// Additional document ids.
  final List<String> supportingEvidenceIds;

  /// One entry per representative role.
  final List<IamFlutterMobileRepresentativeSubmission> representatives;

  /// Overseas registration country.
  final String? registrationCountry;

  /// Overseas tax identifier.
  final String? taxId;

  /// Trading name.
  final String? tradingName;

  /// Overseas registered address.
  final String? registeredAddress;

  /// Serializes the body the app-api accepts.
  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'entityType': entityType,
      'jurisdiction': jurisdiction.wireValue,
      'legalName': legalName,
      'licenseEvidenceId': licenseEvidenceId,
      'representatives': representatives
          .map((IamFlutterMobileRepresentativeSubmission entry) => entry.toJson())
          .toList(),
      'subjectId': subjectId,
      'subjectIdType': subjectIdType,
      'supportingEvidenceIds': supportingEvidenceIds,
      'verificationMethod': 'manual',
      if (registrationCountry != null && registrationCountry!.isNotEmpty)
        'registrationCountry': registrationCountry,
      if (taxId != null && taxId!.isNotEmpty) 'taxId': taxId,
      if (tradingName != null && tradingName!.isNotEmpty) 'tradingName': tradingName,
      if (registeredAddress != null && registeredAddress!.isNotEmpty)
        'registeredAddress': registeredAddress,
    };
  }
}

/// One representative inside the wire submission.
class IamFlutterMobileRepresentativeSubmission {
  const IamFlutterMobileRepresentativeSubmission({
    required this.role,
    required this.fullName,
    required this.phone,
    required this.attestationAccepted,
    this.phoneCountryCode,
    this.email,
    this.idDocumentNumber,
  });

  /// Slot this representative fills.
  final IamFlutterMobileRepresentativeRole role;

  /// Full name.
  final String fullName;

  /// E.164 phone.
  final String phone;

  /// Whether the person confirmed their appointment.
  final bool attestationAccepted;

  /// Dial code.
  final String? phoneCountryCode;

  /// Contact email.
  final String? email;

  /// Resident identity number.
  final String? idDocumentNumber;

  /// Serializes this representative.
  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'attestationAccepted': attestationAccepted,
      'fullName': fullName,
      'phone': phone,
      'role': role.wireValue,
      if (phoneCountryCode != null && phoneCountryCode!.isNotEmpty)
        'phoneCountryCode': phoneCountryCode,
      if (email != null && email!.isNotEmpty) 'email': email,
      if (idDocumentNumber != null && idDocumentNumber!.isNotEmpty)
        'idDocumentNumber': idDocumentNumber,
    };
  }
}

/// Transport port the Flutter host implements with its generated SDK adapter.
abstract class IamFlutterMobileEnterpriseCertificationGateway {
  /// Reads the jurisdiction profiles.
  Future<List<IamFlutterMobileCertificationProfile>> listProfiles();

  /// Reads the certification state of one organization.
  Future<IamFlutterMobileCertificationState> retrieveState(String organizationId);

  /// Uploads one evidence file and resolves its opaque id.
  Future<IamFlutterMobileEvidenceDraft> uploadEvidence({
    required String organizationId,
    required String evidenceKind,
    required String contentType,
    required String fileName,
    required String contentBase64,
  });

  /// Creates the review attempt.
  Future<void> submit(IamFlutterMobileCertificationSubmission submission);

  /// Creates a new attempt after a rejection or an expiry.
  Future<void> resubmit(IamFlutterMobileCertificationSubmission submission);
}
