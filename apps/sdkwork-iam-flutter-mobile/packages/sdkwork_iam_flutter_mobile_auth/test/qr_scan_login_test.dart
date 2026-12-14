import 'package:flutter_test/flutter_test.dart';
import 'package:sdkwork_iam_flutter_mobile_auth/sdkwork_iam_flutter_mobile_auth.dart';

class _FakeQrAuthDataSource
    implements IamFlutterMobileAuthDataSource, IamFlutterMobileAuthQrDataSource {
  final List<Map<String, String?>> completions = <Map<String, String?>>[];

  @override
  IamFlutterMobileAuthSession? get currentSession =>
      const IamFlutterMobileAuthSession(
        accessToken: 'access',
        authToken: 'auth',
        tenantId: 't',
        userId: 'u',
      );

  @override
  Future<void> completeQrLogin({
    required String sessionKey,
    String? scanToken,
    String? pollSecret,
  }) async {
    completions.add(<String, String?>{
      'sessionKey': sessionKey,
      'scanToken': scanToken,
      'pollSecret': pollSecret,
    });
  }

  @override
  Future<IamFlutterMobileLoginResult> signInWithPassword({
    required String password,
    required String username,
    String? accountType,
  }) {
    throw UnimplementedError();
  }

  @override
  Future<IamFlutterMobileAuthSession> selectLoginContext(
    Map<String, String> body,
  ) {
    throw UnimplementedError();
  }

  @override
  Future<void> requestPasswordResetCode(String account) {
    throw UnimplementedError();
  }

  @override
  Future<void> resetPassword(IamFlutterMobileAuthResetDraft draft) {
    throw UnimplementedError();
  }

  @override
  Future<void> signOut() async {}
}

void main() {
  test('parses the custom-scheme app QR content', () {
    final IamFlutterMobileQrScanPayload? payload =
        IamFlutterMobileQrScanPayload.tryParse(
      'sdkwork-auth://auth/qr?session_key=sdkwork-qr-abc&purpose=login&scan_source=app&scan_token=qrs-token',
    );
    expect(payload, isNotNull);
    expect(payload!.sessionKey, 'sdkwork-qr-abc');
    expect(payload.scanToken, 'qrs-token');
    expect(payload.purpose, 'login');
    expect(payload.source, 'app');
    expect(payload.isRegistration, isFalse);
  });

  test('parses the HTTPS deep-link QR content with session key in path', () {
    final IamFlutterMobileQrScanPayload? payload =
        IamFlutterMobileQrScanPayload.tryParse(
      'https://router.example.com/auth/qr/sdkwork-qr-path?purpose=register&scan_token=qrs-https',
    );
    expect(payload, isNotNull);
    expect(payload!.sessionKey, 'sdkwork-qr-path');
    expect(payload.scanToken, 'qrs-https');
    expect(payload.isRegistration, isTrue);
    expect(payload.source, 'deeplink');
  });

  test('parses an H5 URL with fragment credentials', () {
    final IamFlutterMobileQrScanPayload? payload =
        IamFlutterMobileQrScanPayload.tryParse(
      'https://router.example.com/auth/login?session_key=sdkwork-qr-h5&purpose=login&scan_source=qr#poll_secret=poll-1&scan_token=scan-1',
    );
    expect(payload, isNotNull);
    expect(payload!.sessionKey, 'sdkwork-qr-h5');
    expect(payload.pollSecret, 'poll-1');
    expect(payload.scanToken, 'scan-1');
  });

  test('rejects unrelated QR content', () {
    expect(IamFlutterMobileQrScanPayload.tryParse('https://example.com/'), isNull);
    expect(IamFlutterMobileQrScanPayload.tryParse('hello'), isNull);
    expect(
      IamFlutterMobileQrScanPayload.tryParse('https://router.example.com/auth/login'),
      isNull,
    );
  });

  test('parses a route-only deep link delivered by the mobile host', () {
    final IamFlutterMobileQrScanPayload? payload =
        IamFlutterMobileQrScanPayload.tryParse(
      '/qr?session_key=sdkwork-qr-route&scan_token=qrs-route&purpose=login',
    );
    expect(payload, isNotNull);
    expect(payload!.sessionKey, 'sdkwork-qr-route');
    expect(payload.scanToken, 'qrs-route');
  });

  test('normalizes a host route without a leading slash', () {
    final IamFlutterMobileQrScanPayload? payload =
        IamFlutterMobileQrScanPayload.tryParse(
      'auth/qr/sdkwork-qr-ios?scan_token=qrs-ios',
    );
    expect(payload, isNotNull);
    expect(payload!.sessionKey, 'sdkwork-qr-ios');
    expect(payload.scanToken, 'qrs-ios');
  });

  test('service parses scanned content and completes the QR session', () async {
    final _FakeQrAuthDataSource dataSource = _FakeQrAuthDataSource();
    final IamFlutterMobileAuthService service =
        IamFlutterMobileAuthService(dataSource: dataSource);
    await service.completeQrLoginFromContent(
      'sdkwork-auth://auth/qr?session_key=sdkwork-qr-svc&scan_token=qrs-svc&purpose=login',
    );
    expect(dataSource.completions, <Map<String, String?>>[
      <String, String?>{
        'sessionKey': 'sdkwork-qr-svc',
        'scanToken': 'qrs-svc',
        'pollSecret': null,
      },
    ]);
  });

  test('service rejects unrelated scanned content before calling transport', () {
    final _FakeQrAuthDataSource dataSource = _FakeQrAuthDataSource();
    final IamFlutterMobileAuthService service =
        IamFlutterMobileAuthService(dataSource: dataSource);
    expect(
      () => service.completeQrLoginFromContent('https://example.com/'),
      throwsFormatException,
    );
    expect(dataSource.completions, isEmpty);
  });
}
