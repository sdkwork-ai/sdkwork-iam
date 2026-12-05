// SDKWORK-IAM-FLUTTER-ENTERPRISE-CERTIFICATION: authored controller layer.
/**
 * The Flutter certification controller.
 *
 * Same state machine as the TypeScript core: the same data-entry steps, the same
 * landing rules for a decided state, the same submission payload. A Flutter app
 * presents it through a `ChangeNotifier`, so a widget listens to the flow with the
 * framework's own idiom instead of a foreign listener shape.
 *
 * Every network call is bounded by [requestTimeoutMs]. A mobile radio loses a
 * connection more often than a desktop cable does, and a surface that waits
 * forever on a socket is indistinguishable from a frozen app.
 */

import 'dart:async';

import 'package:flutter/foundation.dart';

import '../models/certification_models.dart';
import '../services/certification_validation.dart';

/// Ordered data-entry steps.
enum IamFlutterMobileCertificationStep {
  /// Choose the jurisdiction profile.
  jurisdiction,

  /// Company identity: entity type, legal name, address.
  entity,

  /// Registration identifier.
  subject,

  /// Certificate of record.
  evidence,

  /// Legal representative and business administrator.
  representatives,

  /// Read-back before submission.
  review,

  /// Submitting.
  submitting,

  /// Submitted and awaiting review.
  submitted,

  /// Approved.
  verified,

  /// Declined.
  rejected,

  /// Validity window closed.
  expired,

  /// The caller may not certify this organization.
  forbidden,

  /// The state could not be read.
  loadFailed,

  /// Not opened yet.
  loading,
}

/// Default ceiling for one gateway call.
const Duration _defaultRequestTimeout = Duration(seconds: 15);

/// The view state one widget renders.
class IamFlutterMobileCertificationViewState {
  const IamFlutterMobileCertificationViewState({
    required this.step,
    required this.profiles,
    required this.profile,
    required this.draft,
    required this.fieldErrors,
    required this.busy,
    required this.canSubmit,
    required this.canResubmit,
    this.error,
    this.organizationId = '',
    this.verificationStatus = IamFlutterMobileCertificationStatus.unverified,
    this.rejectionReason,
    this.validUntil,
  });

  /// Current step.
  final IamFlutterMobileCertificationStep step;

  /// Every profile the installation serves.
  final List<IamFlutterMobileCertificationProfile> profiles;

  /// The profile selected by `draft.jurisdiction`.
  final IamFlutterMobileCertificationProfile? profile;

  /// Everything the applicant entered.
  final IamFlutterMobileCertificationDraft draft;

  /// Field errors for the step currently shown.
  final List<IamFlutterMobileCertificationFieldError> fieldErrors;

  /// Whether any gateway call is in flight.
  final bool busy;

  /// Whether the caller may submit a new attempt.
  final bool canSubmit;

  /// Whether the caller may resubmit.
  final bool canResubmit;

  /// Normalized failure of the last action.
  final IamFlutterMobileCertificationException? error;

  /// The organization being certified.
  final String organizationId;

  /// Coarse status of the organization.
  final IamFlutterMobileCertificationStatus verificationStatus;

  /// Reason the reviewer gave, when rejected.
  final String? rejectionReason;

  /// Validity end, when verified.
  final String? validUntil;
}

/// Builds the controller.
class IamFlutterMobileEnterpriseCertificationController extends ChangeNotifier {
  /// Creates the controller over a host gateway.
  IamFlutterMobileEnterpriseCertificationController({
    required IamFlutterMobileEnterpriseCertificationGateway gateway,
    Duration requestTimeout = _defaultRequestTimeout,
    IamFlutterMobileCertificationJurisdiction? initialJurisdiction,
  })  : _gateway = gateway,
        _requestTimeout = requestTimeout,
        _initialJurisdiction = initialJurisdiction;

  final IamFlutterMobileEnterpriseCertificationGateway _gateway;
  final Duration _requestTimeout;
  final IamFlutterMobileCertificationJurisdiction? _initialJurisdiction;

  IamFlutterMobileCertificationStep _step = IamFlutterMobileCertificationStep.loading;
  List<IamFlutterMobileCertificationProfile> _profiles =
      const <IamFlutterMobileCertificationProfile>[];
  IamFlutterMobileCertificationProfile? _profile;
  late IamFlutterMobileCertificationDraft _draft =
      createCertificationDraft(_initialJurisdiction);
  List<IamFlutterMobileCertificationFieldError> _fieldErrors =
      const <IamFlutterMobileCertificationFieldError>[];
  bool _busy = false;
  IamFlutterMobileCertificationException? _error;
  String _organizationId = '';
  IamFlutterMobileCertificationStatus _status =
      IamFlutterMobileCertificationStatus.unverified;
  bool _canSubmit = false;
  bool _canResubmit = false;
  String? _rejectionReason;
  String? _validUntil;
  bool _resubmitPending = false;
  bool _disposed = false;

  /// Current state snapshot.
  IamFlutterMobileCertificationViewState get state {
    return IamFlutterMobileCertificationViewState(
      step: _step,
      profiles: _profiles,
      profile: _profile,
      draft: _draft,
      fieldErrors: _fieldErrors,
      busy: _busy,
      canSubmit: _canSubmit,
      canResubmit: _canResubmit,
      organizationId: _organizationId,
      verificationStatus: _status,
      rejectionReason: _rejectionReason,
      validUntil: _validUntil,
      error: _error,
    );
  }

  void _publish(VoidCallback change) {
    if (_disposed) {
      return;
    }
    change();
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  /// Reads the profiles and the organization state, then selects a step.
  Future<void> open(String organizationId, {bool resubmit = false}) async {
    _resubmitPending = resubmit;
    _publish(() {
      _organizationId = organizationId;
      _busy = true;
      _error = null;
      _step = IamFlutterMobileCertificationStep.loading;
    });
    try {
      final List<IamFlutterMobileCertificationProfile> profiles =
          await _gateway.listProfiles().timeout(_requestTimeout);
      final IamFlutterMobileCertificationState remote =
          await _gateway.retrieveState(organizationId).timeout(_requestTimeout);
      _publish(() {
        _profiles = profiles;
        _status = remote.verificationStatus;
        _canSubmit = remote.canSubmit;
        _canResubmit = remote.canResubmit;
        _rejectionReason = remote.rejectionReason;
        _validUntil = remote.validUntil;
        _profile = _resolveProfile(_draft.jurisdiction);
        _busy = false;
        _step = _resolveLandingStep();
      });
    } on Object catch (error) {
      _publish(() {
        _busy = false;
        _error = _normalize(error);
        _step = _error?.reason == IamFlutterMobileCertificationErrorReason.forbidden
            ? IamFlutterMobileCertificationStep.forbidden
            : IamFlutterMobileCertificationStep.loadFailed;
      });
    }
  }

  /// Re-reads the organization state.
  Future<void> refresh() {
    if (_organizationId.isEmpty) {
      return Future<void>.value();
    }
    return open(_organizationId, resubmit: _resubmitPending);
  }

  /// Selects the jurisdiction and resets jurisdiction-specific answers.
  void selectJurisdiction(IamFlutterMobileCertificationJurisdiction jurisdiction) {
    _publish(() {
      _draft = createCertificationDraft(jurisdiction).copyWith(
        tradingName: _draft.tradingName,
        representatives: <IamFlutterMobileRepresentativeRole,
            IamFlutterMobileRepresentativeDraft>{
          for (final role in IamFlutterMobileRepresentativeRole.all)
            role: _draft.representative(role).copyWith(
                  phoneCountryCode:
                      jurisdiction == IamFlutterMobileCertificationJurisdiction.overseas
                          ? ''
                          : '86',
                ),
        },
      );
      _profile = _resolveProfile(jurisdiction);
      _fieldErrors = const <IamFlutterMobileCertificationFieldError>[];
      _step = IamFlutterMobileCertificationStep.entity;
    });
  }

  /// Replaces the whole draft.
  void updateDraft(IamFlutterMobileCertificationDraft draft) {
    _publish(() {
      _draft = draft;
      _fieldErrors = const <IamFlutterMobileCertificationFieldError>[];
    });
  }

  /// Applies one representative patch.
  void updateRepresentative(
    IamFlutterMobileRepresentativeRole role,
    IamFlutterMobileRepresentativeDraft patch,
  ) {
    _publish(() {
      _draft = _draft.copyWith(
        representatives: <IamFlutterMobileRepresentativeRole,
            IamFlutterMobileRepresentativeDraft>{
          ..._draft.representatives,
          role: patch,
        },
      );
      _fieldErrors = const <IamFlutterMobileCertificationFieldError>[];
    });
  }

  /// Uploads and attaches the certificate of record.
  Future<void> attachLicenseEvidence(IamFlutterMobileEvidenceFile file) async {
    final IamFlutterMobileCertificationProfile? profile = _profile;
    if (profile == null) {
      return;
    }
    await _uploadEvidence(file, profile.primaryEvidenceKind, (evidence) {
      _draft = _draft.copyWith(licenseEvidence: evidence);
    });
  }

  /// Uploads and attaches one supporting document.
  Future<void> attachSupportingEvidence(IamFlutterMobileEvidenceFile file) async {
    await _uploadEvidence(file, 'other', (evidence) {
      _draft = _draft.copyWith(
        supportingEvidence: <IamFlutterMobileEvidenceDraft>[
          ..._draft.supportingEvidence,
          evidence,
        ],
      );
    });
  }

  /// Advances one step after validating.
  bool next() {
    final List<IamFlutterMobileCertificationFieldError> errors = switch (_step) {
      IamFlutterMobileCertificationStep.entity ||
      IamFlutterMobileCertificationStep.subject =>
        validateIdentityStep(_draft, _profile),
      IamFlutterMobileCertificationStep.evidence => validateEvidenceStep(_draft, _profile),
      IamFlutterMobileCertificationStep.representatives =>
        validateRepresentativesStep(_draft),
      IamFlutterMobileCertificationStep.jurisdiction =>
        _draft.jurisdiction == null
            ? validateIdentityStep(_draft, null)
            : const <IamFlutterMobileCertificationFieldError>[],
      _ => const <IamFlutterMobileCertificationFieldError>[],
    };
    if (_step == IamFlutterMobileCertificationStep.jurisdiction &&
        errors.isEmpty &&
        _draft.jurisdiction != null) {
      _publish(() {
        _fieldErrors = const <IamFlutterMobileCertificationFieldError>[];
        _step = IamFlutterMobileCertificationStep.entity;
      });
      return true;
    }
    if (errors.isNotEmpty) {
      _publish(() {
        _fieldErrors = errors;
      });
      return false;
    }
    final List<IamFlutterMobileCertificationStep> order =
        _dataSteps;
    final int index = order.indexOf(_step);
    if (index < 0 || index + 1 >= order.length) {
      return false;
    }
    _publish(() {
      _fieldErrors = const <IamFlutterMobileCertificationFieldError>[];
      _step = order[index + 1];
    });
    return true;
  }

  /// Returns to the previous data step.
  void back() {
    final int index = _dataSteps.indexOf(_step);
    if (index <= 0) {
      return;
    }
    _publish(() {
      _fieldErrors = const <IamFlutterMobileCertificationFieldError>[];
      _step = _dataSteps[index - 1];
    });
  }

  /// Validates the whole draft and submits (or resubmits).
  Future<void> submit() async {
    final List<IamFlutterMobileCertificationFieldError> errors =
        validateCertificationDraft(_draft, _profile);
    if (errors.isNotEmpty) {
      final String firstField = errors.first.field;
      _publish(() {
        _fieldErrors = errors;
        _step = firstField.startsWith('representatives')
            ? IamFlutterMobileCertificationStep.representatives
            : firstField == 'licenseEvidence' || firstField == 'supportingEvidence'
                ? IamFlutterMobileCertificationStep.evidence
                : IamFlutterMobileCertificationStep.subject;
      });
      return;
    }
    final IamFlutterMobileCertificationSubmission? submission = _buildSubmission();
    if (submission == null) {
      return;
    }
    _publish(() {
      _busy = true;
      _error = null;
      _step = IamFlutterMobileCertificationStep.submitting;
    });
    try {
      if (_resubmitPending) {
        await _gateway.resubmit(submission).timeout(_requestTimeout);
      } else {
        await _gateway.submit(submission).timeout(_requestTimeout);
      }
      await open(_organizationId, resubmit: _resubmitPending);
    } on Object catch (error) {
      _publish(() {
        _busy = false;
        _error = _normalize(error);
        _step = IamFlutterMobileCertificationStep.review;
      });
    }
  }

  /// Clears the banner error.
  void dismissError() {
    _publish(() {
      _error = null;
    });
  }

  static const List<IamFlutterMobileCertificationStep> _dataSteps =
      <IamFlutterMobileCertificationStep>[
    IamFlutterMobileCertificationStep.jurisdiction,
    IamFlutterMobileCertificationStep.entity,
    IamFlutterMobileCertificationStep.subject,
    IamFlutterMobileCertificationStep.evidence,
    IamFlutterMobileCertificationStep.representatives,
    IamFlutterMobileCertificationStep.review,
  ];

  IamFlutterMobileCertificationProfile? _resolveProfile(
    IamFlutterMobileCertificationJurisdiction? jurisdiction,
  ) {
    if (jurisdiction == null) {
      return null;
    }
    for (final profile in _profiles) {
      if (profile.jurisdiction == jurisdiction) {
        return profile;
      }
    }
    return null;
  }

  IamFlutterMobileCertificationStep _resolveLandingStep() {
    switch (_status) {
      case IamFlutterMobileCertificationStatus.verified:
        return IamFlutterMobileCertificationStep.verified;
      case IamFlutterMobileCertificationStatus.pending:
        return IamFlutterMobileCertificationStep.submitted;
      case IamFlutterMobileCertificationStatus.rejected:
        if (!_canSubmit && !_canResubmit) {
          return IamFlutterMobileCertificationStep.forbidden;
        }
        return _resubmitPending
            ? IamFlutterMobileCertificationStep.jurisdiction
            : IamFlutterMobileCertificationStep.rejected;
      case IamFlutterMobileCertificationStatus.expired:
        if (!_canSubmit && !_canResubmit) {
          return IamFlutterMobileCertificationStep.forbidden;
        }
        return _resubmitPending
            ? IamFlutterMobileCertificationStep.jurisdiction
            : IamFlutterMobileCertificationStep.expired;
      case IamFlutterMobileCertificationStatus.revoked:
      case IamFlutterMobileCertificationStatus.unverified:
        if (!_canSubmit) {
          return IamFlutterMobileCertificationStep.forbidden;
        }
        return _draft.jurisdiction == null
            ? IamFlutterMobileCertificationStep.jurisdiction
            : IamFlutterMobileCertificationStep.entity;
    }
  }

  Future<void> _uploadEvidence(
    IamFlutterMobileEvidenceFile file,
    String evidenceKind,
    void Function(IamFlutterMobileEvidenceDraft evidence) apply,
  ) async {
    _publish(() {
      _busy = true;
      _error = null;
    });
    try {
      final String contentBase64 = await file.readBase64();
      final IamFlutterMobileEvidenceDraft evidence =
          await _gateway
              .uploadEvidence(
                organizationId: _organizationId,
                evidenceKind: evidenceKind,
                contentType: file.mimeType,
                fileName: file.fileName,
                contentBase64: contentBase64,
              )
              .timeout(_requestTimeout * 4);
      _publish(() {
        apply(evidence);
        _busy = false;
      });
    } on Object catch (error) {
      final IamFlutterMobileCertificationException normalized = _normalize(error);
      _publish(() {
        _busy = false;
        _error = IamFlutterMobileCertificationException(
          IamFlutterMobileCertificationErrorReason.evidenceUploadFailed,
          normalized.message,
        );
      });
    }
  }

  IamFlutterMobileCertificationSubmission? _buildSubmission() {
    final IamFlutterMobileCertificationJurisdiction? jurisdiction = _draft.jurisdiction;
    final IamFlutterMobileEvidenceDraft? license = _draft.licenseEvidence;
    if (jurisdiction == null || license == null) {
      return null;
    }
    String? optional(String value) => value.trim().isEmpty ? null : value.trim();
    return IamFlutterMobileCertificationSubmission(
      organizationId: _organizationId,
      jurisdiction: jurisdiction,
      entityType: _draft.entityType,
      subjectIdType: _draft.subjectIdType,
      subjectId: _draft.subjectId.trim().toUpperCase(),
      legalName: _draft.legalName.trim(),
      licenseEvidenceId: license.evidenceId,
      supportingEvidenceIds: _draft.supportingEvidence
          .map((IamFlutterMobileEvidenceDraft entry) => entry.evidenceId)
          .toList(),
      representatives: <IamFlutterMobileRepresentativeSubmission>[
        for (final role in IamFlutterMobileRepresentativeRole.all)
          IamFlutterMobileRepresentativeSubmission(
            role: role,
            fullName: _draft.representative(role).fullName.trim(),
            phone: normalizeE164Phone(
                  _draft.representative(role).phoneCountryCode,
                  _draft.representative(role).phone,
                ) ??
                '',
            attestationAccepted: _draft.representative(role).attestationAccepted,
            phoneCountryCode: optional(_draft.representative(role).phoneCountryCode),
            email: optional(_draft.representative(role).email),
            idDocumentNumber: optional(_draft.representative(role).idDocumentNumber),
          ),
      ],
      registrationCountry:
          jurisdiction == IamFlutterMobileCertificationJurisdiction.overseas
              ? optional(_draft.registrationCountry)?.toUpperCase()
              : null,
      taxId: optional(_draft.taxId),
      tradingName: optional(_draft.tradingName),
      registeredAddress: optional(_draft.registeredAddress),
    );
  }

  IamFlutterMobileCertificationException _normalize(Object error) {
    if (error is IamFlutterMobileCertificationException) {
      return error;
    }
    if (error is TimeoutException) {
      return const IamFlutterMobileCertificationException(
        IamFlutterMobileCertificationErrorReason.aborted,
        'The request timed out.',
      );
    }
    return IamFlutterMobileCertificationException(
      IamFlutterMobileCertificationErrorReason.unknown,
      error.toString(),
    );
  }
}
