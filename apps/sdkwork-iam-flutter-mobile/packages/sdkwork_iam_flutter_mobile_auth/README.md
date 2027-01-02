# sdkwork_iam_flutter_mobile_auth

Flutter mobile authentication capability for `sdkwork-iam-flutter-mobile`.

- Package pattern: `sdkwork_<application>_flutter_mobile_<capability>` per `FLUTTER_APP_MOBILE_ARCHITECTURE_SPEC.md`
- Login context selection: personal login uses `loginScope=TENANT` with `organizationId=0`; organization login uses `loginScope=ORGANIZATION` with a non-zero organization id returned by appbase
- Exports: `IamFlutterMobileAuthSessionController`, `IamLoginContextSelectionChallenge`, `IamFlutterMobileAuthRoutes`
- Host apps inject generated Dart app SDK session calls through the controller callbacks, including optional `createLoginContextSelection`, `createOAuthSession`, and `createMiniProgramSession`
- WeChat Mini Program hosts obtain `jsCode` through the platform API and pass it to `loginWithMiniProgram`; AppSecret and `session_key` remain server-side
- First-party SDKWork OAuth uses `createIamFlutterOAuthRedirect` / `completeIamFlutterOAuthRedirect` (or `beginSdkworkOAuth` / `completeSdkworkOAuth` on the controller) with PKCE S256, durable `IamFlutterOAuthFlowStore`, and the unified `oauth.sessionExchanges.create` exchange (`surface` `h5`/`ios`/`android`). Hosts pass the callback deep link and a `createSdkworkOAuthSession` callback backed by the generated app SDK.

## Reusable minimal auth components

The package exports a complete minimal, responsive authentication UI kit that
any Flutter host can integrate over the same IAM controller:

- `IamMinimalAuthFlow`: one-widget integration that owns sign-in, registration,
  password recovery and personal/enterprise context selection. The host injects
  `IamFlutterMobileAuthController`, optional runtime policy/loader, product
  branding and receives the authenticated session through `onSignedIn`.
- `IamMinimalLoginScreen` / `IamMinimalLoginView`: password, email-code and
  phone-code sign-in methods, with personal/enterprise scope selection and
  optional alternative OAuth/passkey actions.
- `IamMinimalRegisterScreen` / `IamMinimalRegisterView`: personal and
  enterprise organization registration with username, email and phone channels.
- `IamMinimalForgotPasswordScreen` / `IamMinimalForgotPasswordView` and
  `IamMinimalContextSelectionScreen` / `IamMinimalContextSelectionView` for
  hosts that navigate each stage themselves.
- `IamMinimalAuthShell`, `IamMinimalSegmentedControl`, `IamMinimalCodeField`,
  `IamMinimalPasswordField`, `IamMinimalErrorBanner` and
  `IamAuthMinimalBranding` for custom compositions.

```dart
IamMinimalAuthFlow(
  controller: IamFlutterMobileAuthController(service: service),
  runtimeConfig: runtimeConfig,
  branding: const IamAuthMinimalBranding(
    appName: 'My App',
    logoIcon: Icons.forum_rounded,
  ),
  onSignedIn: (session) => openWorkspace(session),
)
```

The components resolve localized English / Simplified Chinese copy from the
host `Locale` and accept per-app branding (name, tagline, logo, accent and
surface colors) without redefining global `ThemeData`.

## Verification

```bash
flutter test apps/sdkwork-iam-flutter-mobile/packages/sdkwork_iam_flutter_mobile_auth
flutter analyze apps/sdkwork-iam-flutter-mobile/packages/sdkwork_iam_flutter_mobile_auth
```
