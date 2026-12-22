import 'package:flutter/widgets.dart';

import '../controllers/auth_controller.dart';
import '../login_context.dart';
import '../models/auth_runtime_config.dart';
import '../screens/auth_forgot_password_screen.dart';
import '../screens/auth_register_screen.dart';
import '../screens/auth_screen.dart';

/// Fixed personal-channel login entrypoint.
class IamFlutterMobilePersonalLoginScreen extends StatelessWidget {
  const IamFlutterMobilePersonalLoginScreen({
    super.key,
    required this.messages,
    this.controller,
    this.onSignedIn,
    this.onOpenForgotPassword,
    this.onOpenRegister,
    this.onContextSelectionRequired,
    this.runtimeConfig,
  });

  final Map<String, String> messages;
  final IamFlutterMobileAuthController? controller;
  final VoidCallback? onSignedIn;
  final VoidCallback? onOpenForgotPassword;
  final VoidCallback? onOpenRegister;
  final ValueChanged<IamLoginContextSelectionChallenge>?
      onContextSelectionRequired;
  final IamFlutterMobileAuthRuntimeConfig? runtimeConfig;

  @override
  Widget build(BuildContext context) => IamFlutterMobileAuthScreen(
        messages: messages,
        controller: controller,
        onSignedIn: onSignedIn,
        onOpenForgotPassword: onOpenForgotPassword,
        onOpenRegister: onOpenRegister,
        onContextSelectionRequired: onContextSelectionRequired,
        runtimeConfig: runtimeConfig,
        fixedAccountType: 'personal',
      );
}

/// Fixed enterprise-channel login entrypoint.
class IamFlutterMobileEnterpriseLoginScreen extends StatelessWidget {
  const IamFlutterMobileEnterpriseLoginScreen({
    super.key,
    required this.messages,
    this.controller,
    this.onSignedIn,
    this.onOpenForgotPassword,
    this.onOpenRegister,
    this.onContextSelectionRequired,
    this.runtimeConfig,
  });

  final Map<String, String> messages;
  final IamFlutterMobileAuthController? controller;
  final VoidCallback? onSignedIn;
  final VoidCallback? onOpenForgotPassword;
  final VoidCallback? onOpenRegister;
  final ValueChanged<IamLoginContextSelectionChallenge>?
      onContextSelectionRequired;
  final IamFlutterMobileAuthRuntimeConfig? runtimeConfig;

  @override
  Widget build(BuildContext context) => IamFlutterMobileAuthScreen(
        messages: messages,
        controller: controller,
        onSignedIn: onSignedIn,
        onOpenForgotPassword: onOpenForgotPassword,
        onOpenRegister: onOpenRegister,
        onContextSelectionRequired: onContextSelectionRequired,
        runtimeConfig: runtimeConfig,
        fixedAccountType: 'enterprise',
      );
}

/// Fixed personal-channel registration entrypoint.
class IamFlutterMobilePersonalRegisterScreen extends StatelessWidget {
  const IamFlutterMobilePersonalRegisterScreen({
    super.key,
    required this.messages,
    this.controller,
    this.onBackToLogin,
    this.onContextSelectionRequired,
    this.onSignedIn,
    this.runtimeConfig,
  });

  final Map<String, String> messages;
  final IamFlutterMobileAuthController? controller;
  final VoidCallback? onBackToLogin;
  final ValueChanged<IamLoginContextSelectionChallenge>?
      onContextSelectionRequired;
  final VoidCallback? onSignedIn;
  final IamFlutterMobileAuthRuntimeConfig? runtimeConfig;

  @override
  Widget build(BuildContext context) => IamFlutterMobileAuthRegisterScreen(
        messages: messages,
        controller: controller,
        onBackToLogin: onBackToLogin,
        onContextSelectionRequired: onContextSelectionRequired,
        onSignedIn: onSignedIn,
        runtimeConfig: runtimeConfig,
        fixedAccountType: 'personal',
      );
}

/// Fixed enterprise-channel registration entrypoint.
class IamFlutterMobileEnterpriseRegisterScreen extends StatelessWidget {
  const IamFlutterMobileEnterpriseRegisterScreen({
    super.key,
    required this.messages,
    this.controller,
    this.onBackToLogin,
    this.onContextSelectionRequired,
    this.onSignedIn,
    this.runtimeConfig,
  });

  final Map<String, String> messages;
  final IamFlutterMobileAuthController? controller;
  final VoidCallback? onBackToLogin;
  final ValueChanged<IamLoginContextSelectionChallenge>?
      onContextSelectionRequired;
  final VoidCallback? onSignedIn;
  final IamFlutterMobileAuthRuntimeConfig? runtimeConfig;

  @override
  Widget build(BuildContext context) => IamFlutterMobileAuthRegisterScreen(
        messages: messages,
        controller: controller,
        onBackToLogin: onBackToLogin,
        onContextSelectionRequired: onContextSelectionRequired,
        onSignedIn: onSignedIn,
        runtimeConfig: runtimeConfig,
        fixedAccountType: 'enterprise',
      );
}

/// Shared identity-level password-recovery entrypoint.
class IamFlutterMobileRecoveryScreen extends StatelessWidget {
  const IamFlutterMobileRecoveryScreen({
    super.key,
    required this.messages,
    this.controller,
    this.onReset,
  });

  final Map<String, String> messages;
  final IamFlutterMobileAuthController? controller;
  final VoidCallback? onReset;

  @override
  Widget build(BuildContext context) => IamFlutterMobileAuthForgotPasswordScreen(
        messages: messages,
        controller: controller,
        onReset: onReset,
      );
}
