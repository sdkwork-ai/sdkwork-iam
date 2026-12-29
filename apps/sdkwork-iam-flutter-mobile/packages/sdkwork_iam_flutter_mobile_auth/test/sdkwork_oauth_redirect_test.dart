import 'package:flutter_test/flutter_test.dart';
import 'package:sdkwork_iam_flutter_mobile_auth/sdkwork_iam_flutter_mobile_auth.dart';

const String _redirect = 'https://mobile.example.test/auth/callback';
const Map<String, dynamic> _sessionPayload = <String, dynamic>{
  'accessToken': 'access.1',
  'authToken': 'auth.1',
  'refreshToken': 'refresh.1',
  'context': <String, dynamic>{
    'userId': 'user-1',
    'tenantId': 'tenant-1',
    'organizationId': '0',
    'loginScope': 'TENANT',
    'sessionId': 'session-1',
  },
};

void main() {
  test('creates a PKCE S256 redirect and persists the pending flow', () async {
    final IamFlutterInMemoryOAuthFlowStore store =
        IamFlutterInMemoryOAuthFlowStore();
    final IamFlutterOAuthRedirectRequest request =
        await createIamFlutterOAuthRedirect(
      authorizeBaseUrl: 'https://platform.example.test/',
      clientId: 'birdcoder',
      redirectUri: _redirect,
      surface: 'android',
      flowStore: store,
    );
    final Uri url = Uri.parse(request.authorizeUrl);
    expect(url.origin, 'https://platform.example.test');
    expect(url.path, '/iam/oauth/authorize');
    expect(url.queryParameters['response_type'], 'code');
    expect(url.queryParameters['client_id'], 'birdcoder');
    expect(url.queryParameters['redirect_uri'], _redirect);
    expect(url.queryParameters['code_challenge_method'], 'S256');
    expect(url.queryParameters['state'], request.pending.state);
    expect(request.pending.codeVerifier.length, greaterThanOrEqualTo(43));
    expect((await store.load())?.state, request.pending.state);
  });

  test('redeems the callback with the app surface and clears the flow', () async {
    final IamFlutterInMemoryOAuthFlowStore store =
        IamFlutterInMemoryOAuthFlowStore();
    final IamFlutterOAuthRedirectRequest request =
        await createIamFlutterOAuthRedirect(
      authorizeBaseUrl: 'https://platform.example.test',
      clientId: 'birdcoder',
      redirectUri: _redirect,
      surface: 'ios',
      flowStore: store,
    );
    Map<String, dynamic>? captured;
    final IamFlutterMobileAuthSession session =
        await completeIamFlutterOAuthRedirect(
      href: '$_redirect?code=one-time-code&state=${request.pending.state}',
      flowStore: store,
      deviceId: 'device-1',
      exchange: (Map<String, dynamic> body) async {
        captured = body;
        return _sessionPayload;
      },
    );
    expect(session.accessToken, 'access.1');
    expect(session.authToken, 'auth.1');
    expect(captured, <String, dynamic>{
      'clientId': 'birdcoder',
      'authorizationCode': 'one-time-code',
      'codeVerifier': request.pending.codeVerifier,
      'redirectUri': _redirect,
      'surface': 'ios',
      'deviceId': 'device-1',
    });
    expect(await store.load(), isNull);
  });

  test('keeps the flow on a state mismatch and clears on provider error', () async {
    final IamFlutterInMemoryOAuthFlowStore store =
        IamFlutterInMemoryOAuthFlowStore();
    final IamFlutterOAuthRedirectRequest request =
        await createIamFlutterOAuthRedirect(
      authorizeBaseUrl: 'https://platform.example.test',
      clientId: 'birdcoder',
      redirectUri: _redirect,
      flowStore: store,
    );
    await expectLater(
      completeIamFlutterOAuthRedirect(
        href: '$_redirect?code=c&state=wrong',
        flowStore: store,
        exchange: (Map<String, dynamic> body) async => _sessionPayload,
      ),
      throwsA(isA<StateError>()),
    );
    expect((await store.load())?.state, request.pending.state);

    await expectLater(
      completeIamFlutterOAuthRedirect(
        href:
            '$_redirect?error=access_denied&error_description=denied&state=${request.pending.state}',
        flowStore: store,
        exchange: (Map<String, dynamic> body) async => _sessionPayload,
      ),
      throwsA(
        predicate<StateError>((StateError error) => error.message == 'denied'),
      ),
    );
    expect(await store.load(), isNull);
  });

  test('controller begin/complete methods use the configured flow store', () async {
    final IamFlutterInMemoryOAuthFlowStore store =
        IamFlutterInMemoryOAuthFlowStore();
    final IamFlutterMobileAuthSessionController controller =
        IamFlutterMobileAuthSessionController(
      createSession: (IamFlutterMobileLoginCredentials credentials) async =>
          _sessionPayload,
      logout: () async {},
      createSdkworkOAuthSession: (Map<String, dynamic> body) async {
        return _sessionPayload;
      },
      sdkworkOAuthFlowStore: store,
    );
    final IamFlutterOAuthRedirectRequest request =
        await controller.beginSdkworkOAuth(
      authorizeBaseUrl: 'https://platform.example.test',
      clientId: 'birdcoder',
      redirectUri: _redirect,
      surface: 'ios',
    );
    final IamFlutterMobileAuthSession session =
        await controller.completeSdkworkOAuth(
      href: '$_redirect?code=code-1&state=${request.pending.state}',
    );
    expect(session.accessToken, 'access.1');
    expect(controller.session?.authToken, 'auth.1');
  });
}
