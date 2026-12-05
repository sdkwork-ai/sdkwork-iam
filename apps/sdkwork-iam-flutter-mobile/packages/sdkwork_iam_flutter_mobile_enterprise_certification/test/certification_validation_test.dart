import 'package:flutter_test/flutter_test.dart';

import 'package:sdkwork_iam_flutter_mobile_enterprise_certification/sdkwork_iam_flutter_mobile_enterprise_certification.dart';

/// The Dart rules must agree with the TypeScript core and the Rust backend.
/// These vectors are the ones pinned in
/// `sdkwork-iam-common/packages/sdkwork-iam-enterprise-certification-core/tests`
/// and `crates/sdkwork-routes-iam-app-api/src/enterprise_certification.rs`.
void main() {
  group('unified social credit code', () {
    test('accepts a valid code', () {
      expect(isValidUnifiedSocialCreditCode('91440300708461136T'), isTrue);
      expect(isValidUnifiedSocialCreditCode('91440300708461136t'), isTrue);
    });

    test('rejects a wrong check digit', () {
      expect(isValidUnifiedSocialCreditCode('91440300708461136A'), isFalse);
    });

    test('rejects characters outside the issued alphabet', () {
      expect(isValidUnifiedSocialCreditCode('9144O300708461136T'), isFalse);
      expect(isValidUnifiedSocialCreditCode('9144I300708461136T'), isFalse);
    });
  });

  group('resident identity card', () {
    test('accepts a valid number', () {
      expect(isValidCnIdDocument('11010519491231002X'), isTrue);
    });

    test('rejects a bad check character and an implausible birth date', () {
      expect(isValidCnIdDocument('110105194912310021'), isFalse);
      expect(isValidCnIdDocument('11010519401231002X'), isFalse);
    });
  });

  group('phone normalization', () {
    test('prefixes a national number', () {
      expect(normalizeE164Phone('86', '138 0013 8000'), '+8613800138000');
    });

    test('keeps an international number', () {
      expect(normalizeE164Phone('', '+44 7911 123456'), '+447911123456');
    });

    test('rejects a national number without a dial code', () {
      expect(normalizeE164Phone('', '13800138000'), isNull);
    });
  });

  group('validation', () {
    test('a complete CN draft validates', () {
      final IamFlutterMobileCertificationDraft draft =
          createCertificationDraft(IamFlutterMobileCertificationJurisdiction.cn).copyWith(
        entityType: 'enterprise_legal_person',
        legalName: '深圳市示例科技有限公司',
        subjectId: '91440300708461136T',
        subjectIdType: 'unified_social_credit_code',
        licenseEvidence: const IamFlutterMobileEvidenceDraft(
          byteSize: 1,
          evidenceId: 'iamev-1',
          evidenceKind: 'business_license',
          fileName: 'license.png',
          mimeType: 'image/png',
        ),
        representatives: <IamFlutterMobileRepresentativeRole,
            IamFlutterMobileRepresentativeDraft>{
          IamFlutterMobileRepresentativeRole.legalRepresentative:
              const IamFlutterMobileRepresentativeDraft(
            attestationAccepted: true,
            fullName: '张三',
            idDocumentNumber: '11010519491231002X',
            phone: '13800138000',
            role: IamFlutterMobileRepresentativeRole.legalRepresentative,
          ),
          IamFlutterMobileRepresentativeRole.businessAdministrator:
              const IamFlutterMobileRepresentativeDraft(
            attestationAccepted: true,
            email: 'ops@example.com',
            fullName: '李四',
            phone: '13900139000',
            role: IamFlutterMobileRepresentativeRole.businessAdministrator,
          ),
        },
      );
      expect(validateCertificationDraft(draft, null), isEmpty);
    });

    test('a bad credit code is reported on the subject field', () {
      final IamFlutterMobileCertificationDraft draft =
          createCertificationDraft(IamFlutterMobileCertificationJurisdiction.cn)
              .copyWith(entityType: 'enterprise_legal_person', legalName: '示例', subjectId: '91440300708461136A');
      final List<IamFlutterMobileCertificationFieldError> errors =
          validateIdentityStep(draft, null);
      expect(
        errors.where((IamFlutterMobileCertificationFieldError error) => error.field == 'subjectId'),
        hasLength(1),
      );
    });

    test('overseas requires the registration country and address', () {
      final IamFlutterMobileCertificationDraft draft =
          createCertificationDraft(IamFlutterMobileCertificationJurisdiction.overseas).copyWith(
        entityType: 'company',
        legalName: 'Example Holdings Ltd',
        subjectId: '12345678',
      );
      final List<String> fields = validateIdentityStep(draft, null)
          .map((IamFlutterMobileCertificationFieldError error) => error.field)
          .toList();
      expect(fields, containsAll(<String>['registrationCountry', 'registeredAddress']));
    });
  });
}
