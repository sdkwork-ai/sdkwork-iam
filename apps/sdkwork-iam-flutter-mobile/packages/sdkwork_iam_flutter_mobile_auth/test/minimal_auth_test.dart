import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:sdkwork_iam_flutter_mobile_auth/sdkwork_iam_flutter_mobile_auth.dart';

class _FakeAuthDataSource
    implements
        IamFlutterMobileAuthDataSource,
        IamFlutterMobileAuthExtendedDataSource {
  IamFlutterMobileLoginResult? nextPasswordResult;
  IamFlutterMobileLoginResult? nextCodeResult;
  IamFlutterMobileLoginResult? nextRegisterResult;
  IamFlutterMobileAuthSession? session;
  final List<Map<String, Object?>> calls = <Map<String, Object?>>[];

  @override
  IamFlutterMobileAuthSession? get currentSession => session;

  @override
  Future<IamFlutterMobileLoginResult> signInWithPassword({
    required String password,
    required String username,
    String? accountType,
  }) async {
    calls.add(<String, Object?>{
      'action': 'password',
      'username': username,
      'password': password,
      'accountType': accountType,
    });
    final result = nextPasswordResult;
    if (result != null) {
      if (result is IamFlutterMobileLoginSessionResult) {
        session = result.session;
      }
      return result;
    }
    final created = _session();
    session = created;
    return IamFlutterMobileLoginSessionResult(created);
  }

  @override
  Future<IamFlutterMobileLoginResult> signInWithCode({
    required String account,
    required String code,
    String? accountType,
  }) async {
    calls.add(<String, Object?>{
      'action': 'code',
      'account': account,
      'code': code,
      'accountType': accountType,
    });
    final result = nextCodeResult;
    if (result != null) return result;
    final created = _session();
    session = created;
    return IamFlutterMobileLoginSessionResult(created);
  }

  @override
  Future<IamFlutterMobileLoginResult> register(
    IamFlutterMobileRegisterDraft draft,
  ) async {
    calls.add(<String, Object?>{
      'action': 'register',
      'account': draft.account,
      'accountType': draft.accountType,
      'channel': draft.channel,
      'organizationName': draft.organizationName,
      'code': draft.code,
    });
    final result = nextRegisterResult;
    if (result != null) return result;
    final created = _session();
    session = created;
    return IamFlutterMobileLoginSessionResult(created);
  }

  @override
  Future<void> requestVerificationCode({
    required String account,
    required IamFlutterMobileVerificationScene scene,
  }) async {
    calls.add(<String, Object?>{
      'action': 'sendCode',
      'account': account,
      'scene': scene.wireName,
    });
  }

  @override
  Future<IamFlutterMobileAuthSession> selectLoginContext(
    Map<String, String> body,
  ) async {
    calls.add(<String, Object?>{'action': 'selectContext', ...body});
    final created = _session(organizationId: body['organizationId']);
    session = created;
    return created;
  }

  @override
  Future<void> requestPasswordResetCode(String account) async {
    calls.add(<String, Object?>{'action': 'resetCode', 'account': account});
  }

  @override
  Future<void> resetPassword(IamFlutterMobileAuthResetDraft draft) async {
    calls.add(
        <String, Object?>{'action': 'resetPassword', 'account': draft.account});
  }

  @override
  Future<void> signOut() async {
    calls.add(<String, Object?>{'action': 'signOut'});
    session = null;
  }

  IamFlutterMobileAuthSession _session({String? organizationId}) {
    return IamFlutterMobileAuthSession(
      accessToken: 'access',
      authToken: 'auth',
      refreshToken: 'refresh',
      sessionId: 'session-1',
      userId: 'user-1',
      tenantId: '100001',
      organizationId: organizationId,
      loginScope: organizationId == null ? 'TENANT' : 'ORGANIZATION',
    );
  }
}

IamFlutterMobileAuthRuntimeConfig _config({
  bool emailVerificationRequired = true,
}) {
  return IamFlutterMobileAuthRuntimeConfig(
    loginMethods: const <String>['password', 'emailCode', 'phoneCode'],
    registerMethods: const <String>['username', 'email', 'phone'],
    recoveryMethods: const <String>['email', 'phone'],
    personalLoginEnabled: true,
    enterpriseLoginEnabled: true,
    personalRegistrationEnabled: true,
    enterpriseRegistrationEnabled: true,
    verificationPolicy: IamFlutterMobileAuthVerificationPolicy(
      emailCodeLoginEnabled: true,
      phoneCodeLoginEnabled: true,
      emailRegistrationVerificationRequired: emailVerificationRequired,
      phoneRegistrationVerificationRequired: false,
    ),
  );
}

IamFlutterMobileAuthController _controller(_FakeAuthDataSource fake) {
  return IamFlutterMobileAuthController(
    service: IamFlutterMobileAuthService(dataSource: fake),
  );
}

void main() {
  testWidgets('login exposes every configured method and account scope',
      (WidgetTester tester) async {
    final fake = _FakeAuthDataSource();
    await tester.pumpWidget(
      MaterialApp(
        home: IamMinimalLoginScreen(
          controller: _controller(fake),
          runtimeConfig: _config(),
          alternativeActions: <IamMinimalAlternativeAuthAction>[
            IamMinimalAlternativeAuthAction(
              label: 'Continue with SDKWork',
              icon: Icons.account_circle_outlined,
              onPressed: () {},
            ),
          ],
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(IamAuthMinimalKeys.loginAccount), findsOneWidget);
    expect(find.byKey(IamAuthMinimalKeys.loginPassword), findsOneWidget);
    expect(find.byKey(IamAuthMinimalKeys.loginPersonal), findsOneWidget);
    expect(find.byKey(IamAuthMinimalKeys.loginEnterprise), findsOneWidget);
    expect(find.byKey(IamAuthMinimalKeys.loginMethodPassword), findsOneWidget);
    expect(find.byKey(IamAuthMinimalKeys.loginMethodEmailCode), findsOneWidget);
    expect(find.byKey(IamAuthMinimalKeys.loginMethodPhoneCode), findsOneWidget);
    expect(find.text('Continue with SDKWork'), findsOneWidget);
  });

  testWidgets('hidden account scope policy keeps the historical selector off',
      (WidgetTester tester) async {
    final fake = _FakeAuthDataSource();
    await tester.pumpWidget(
      MaterialApp(
        home: IamMinimalLoginScreen(
          controller: _controller(fake),
          runtimeConfig: const IamFlutterMobileAuthRuntimeConfig(),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byKey(IamAuthMinimalKeys.loginPersonal), findsNothing);
    expect(find.byKey(IamAuthMinimalKeys.loginEnterprise), findsNothing);
  });

  testWidgets('login sends enterprise scope with phone code method',
      (WidgetTester tester) async {
    final fake = _FakeAuthDataSource();
    IamFlutterMobileAuthSession? signedIn;
    await tester.pumpWidget(
      MaterialApp(
        home: IamMinimalLoginScreen(
          controller: _controller(fake),
          runtimeConfig: _config(),
          onSignedIn: (IamFlutterMobileAuthSession session) {
            signedIn = session;
          },
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(IamAuthMinimalKeys.loginEnterprise));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(IamAuthMinimalKeys.loginMethodPhoneCode));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(IamAuthMinimalKeys.loginAccount),
      '13800138000',
    );
    await tester.tap(find.byKey(IamAuthMinimalKeys.loginSendCode));
    await tester.pumpAndSettle();
    expect(fake.calls.last['action'], 'sendCode');
    expect(fake.calls.last['account'], '13800138000');

    await tester.enterText(
      find.byKey(IamAuthMinimalKeys.loginCode),
      '123456',
    );
    await tester.ensureVisible(find.byKey(IamAuthMinimalKeys.loginSubmit));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(IamAuthMinimalKeys.loginSubmit));
    await tester.pumpAndSettle();

    final call = fake.calls.last;
    expect(call['action'], 'code');
    expect(call['account'], '13800138000');
    expect(call['accountType'], 'enterprise');
    expect(signedIn?.userId, 'user-1');
  });

  testWidgets('register supports enterprise organization and email channel',
      (WidgetTester tester) async {
    final fake = _FakeAuthDataSource();
    await tester.pumpWidget(
      MaterialApp(
        home: IamMinimalRegisterScreen(
          controller: _controller(fake),
          runtimeConfig: _config(),
          onBackToLogin: () {},
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(IamAuthMinimalKeys.registerEnterprise));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(IamAuthMinimalKeys.registerOrg),
      'Acme Corp',
    );
    await tester.tap(find.byKey(IamAuthMinimalKeys.registerMethodEmail));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(IamAuthMinimalKeys.registerAccount),
      'owner@acme.example',
    );
    await tester.ensureVisible(
      find.byKey(IamAuthMinimalKeys.registerSendCode),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(IamAuthMinimalKeys.registerSendCode));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(IamAuthMinimalKeys.registerCode),
      '654321',
    );
    await tester.enterText(
      find.byKey(IamAuthMinimalKeys.registerPassword),
      'secret-123',
    );
    await tester.enterText(
      find.byKey(IamAuthMinimalKeys.registerConfirm),
      'secret-123',
    );
    await tester.ensureVisible(find.byKey(IamAuthMinimalKeys.registerSubmit));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(IamAuthMinimalKeys.registerSubmit));
    await tester.pumpAndSettle();

    final call = fake.calls.last;
    expect(call['action'], 'register');
    expect(call['account'], 'owner@acme.example');
    expect(call['accountType'], 'enterprise');
    expect(call['channel'], 'email');
    expect(call['organizationName'], 'Acme Corp');
    expect(call['code'], '654321');
  });

  testWidgets('flow navigates registration and resolves organization challenge',
      (WidgetTester tester) async {
    final fake = _FakeAuthDataSource();
    IamFlutterMobileAuthSession? signedIn;
    fake.nextPasswordResult =
        const IamFlutterMobileLoginContextSelectionRequiredResult(
      IamLoginContextSelectionChallenge(
        challengeType: 'LOGIN_CONTEXT_SELECTION',
        continuationToken: 'continuation-token',
        personalDisplayName: 'Alice',
        organizations: <IamLoginContextOrganizationChoice>[
          IamLoginContextOrganizationChoice(
            organizationId: '42',
            name: 'Acme Corp',
            membershipKind: 'owner',
            verificationStatus: 'verified',
          ),
        ],
      ),
    );
    await tester.pumpWidget(
      MaterialApp(
        home: IamMinimalAuthFlow(
          controller: _controller(fake),
          runtimeConfig: _config(),
          branding: const IamAuthMinimalBranding(appName: 'Demo App'),
          onSignedIn: (IamFlutterMobileAuthSession session) {
            signedIn = session;
          },
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('Demo App'), findsOneWidget);
    await tester.ensureVisible(find.byKey(IamAuthMinimalKeys.openRegister));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(IamAuthMinimalKeys.openRegister));
    await tester.pumpAndSettle();
    expect(find.byKey(IamAuthMinimalKeys.registerAccount), findsOneWidget);
    await tester.ensureVisible(find.byKey(IamAuthMinimalKeys.registerBack));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(IamAuthMinimalKeys.registerBack));
    await tester.pumpAndSettle();

    await tester.enterText(
      find.byKey(IamAuthMinimalKeys.loginAccount),
      'alice',
    );
    await tester.enterText(
      find.byKey(IamAuthMinimalKeys.loginPassword),
      'secret',
    );
    await tester.ensureVisible(find.byKey(IamAuthMinimalKeys.loginSubmit));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(IamAuthMinimalKeys.loginSubmit));
    await tester.pumpAndSettle();

    expect(find.text('Choose how to continue'), findsOneWidget);
    await tester.ensureVisible(
      find.byKey(IamAuthMinimalKeys.contextOrganization('42')),
    );
    await tester.pumpAndSettle();
    await tester.tap(
      find.byKey(IamAuthMinimalKeys.contextOrganization('42')),
    );
    // The flow shows a signing-in indicator while the host swaps surfaces.
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));

    final call = fake.calls.last;
    expect(call['action'], 'selectContext');
    expect(call['loginScope'], 'ORGANIZATION');
    expect(call['organizationId'], '42');
    expect(signedIn?.organizationId, '42');
  });

  testWidgets('compact phone layout keeps every login method usable',
      (WidgetTester tester) async {
    tester.view.physicalSize = const Size(320, 640);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final fake = _FakeAuthDataSource();
    await tester.pumpWidget(
      MaterialApp(
        home: IamMinimalLoginScreen(
          controller: _controller(fake),
          runtimeConfig: _config(),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.byKey(IamAuthMinimalKeys.loginAccount), findsOneWidget);
    expect(find.byKey(IamAuthMinimalKeys.loginMethodPhoneCode), findsOneWidget);
  });

  testWidgets('minimal copy follows the host locale',
      (WidgetTester tester) async {
    final fake = _FakeAuthDataSource();
    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('zh'),
        supportedLocales: const <Locale>[Locale('zh'), Locale('en')],
        localizationsDelegates: const <LocalizationsDelegate<dynamic>>[
          GlobalMaterialLocalizations.delegate,
          GlobalWidgetsLocalizations.delegate,
          GlobalCupertinoLocalizations.delegate,
        ],
        home: IamMinimalLoginScreen(
          controller: _controller(fake),
          runtimeConfig: _config(),
          branding: const IamAuthMinimalBranding(appName: '测试应用'),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('测试应用'), findsOneWidget);
    expect(find.text('欢迎回来'), findsOneWidget);
    expect(find.text('密码登录'), findsOneWidget);
    expect(find.text('企业'), findsOneWidget);
  });
}
