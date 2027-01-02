library sdkwork_iam_flutter_mobile_auth;

// The stray `src/auth_route_manifest.dart` declared a second
// `IamFlutterMobileAuthRoutes` class (moduleId + loginPath) next to the one in
// `src/models/auth_view_model.dart` (the full route-id set). Exporting both made
// the package fail to compile with an ambiguous export, so only the canonical
// view-model manifest is exported; the physical path constants live in
// `src/routes/route_manifest.dart`.
export 'src/auth_session_controller.dart';
export 'src/sdkwork_oauth_redirect.dart';
export 'src/login_context.dart';
export 'src/routes/route_manifest.dart';
export 'src/controllers/auth_controller.dart';
export 'src/services/auth_service.dart';
export 'src/qr_scan_login.dart';
export 'src/state/auth_state.dart';
export 'src/models/auth_view_model.dart';
export 'src/models/auth_runtime_config.dart';
export 'src/screens/auth_screen.dart';
export 'src/screens/auth_register_screen.dart';
export 'src/screens/auth_context_selection_screen.dart';
export 'src/screens/auth_forgot_password_screen.dart';
export 'src/channels/auth_channel_screens.dart';
export 'src/i18n/manifest.dart';
export 'src/minimal/iam_auth_minimal_copy.dart';
export 'src/minimal/iam_auth_minimal_flow.dart';
export 'src/minimal/iam_auth_minimal_screens.dart';
export 'src/minimal/iam_auth_minimal_theme.dart';
export 'src/minimal/iam_auth_minimal_widgets.dart';
