// SDKWORK-IAM-FLUTTER-AUTH: authored minimal auth theming and public keys.
import 'package:flutter/material.dart';

/// Product branding injected into the reusable minimal auth components.
///
/// Copy stays localized inside the package; branding controls only the visible
/// product identity and optional palette so different apps can share the same
/// flow without rebuilding screens.
class IamAuthMinimalBranding {
  const IamAuthMinimalBranding({
    this.appName = 'SDKWork',
    this.tagline,
    this.footer,
    this.logoIcon = Icons.fingerprint_rounded,
    this.logo,
    this.accentColor,
    this.backgroundColor,
    this.surfaceColor,
  });

  final String appName;

  /// Optional product tagline. When omitted the localized default is used.
  final String? tagline;

  /// Optional footer line. When omitted the localized IAM footer is used.
  final String? footer;

  final IconData logoIcon;

  /// Optional custom logo widget replacing [logoIcon].
  final Widget? logo;

  final Color? accentColor;
  final Color? backgroundColor;
  final Color? surfaceColor;
}

/// Resolved palette shared by the minimal auth widgets.
class IamAuthMinimalPalette {
  const IamAuthMinimalPalette({
    required this.accent,
    required this.onAccent,
    required this.background,
    required this.surface,
    required this.text,
    required this.muted,
    required this.border,
    required this.fieldFill,
    required this.success,
    required this.dark,
  });

  factory IamAuthMinimalPalette.of(
    BuildContext context, [
    IamAuthMinimalBranding branding = const IamAuthMinimalBranding(),
  ]) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final dark = theme.brightness == Brightness.dark;
    final accent = branding.accentColor ?? scheme.primary;
    final onAccent =
        ThemeData.estimateBrightnessForColor(accent) == Brightness.dark
            ? Colors.white
            : const Color(0xFF0B1220);
    return IamAuthMinimalPalette(
      accent: accent,
      onAccent: onAccent,
      background: branding.backgroundColor ??
          (dark ? const Color(0xFF080B10) : const Color(0xFFF4F6FA)),
      surface: branding.surfaceColor ??
          (dark ? const Color(0xFF10161F) : Colors.white),
      text: dark ? const Color(0xFFF2F5F9) : const Color(0xFF101828),
      muted: dark ? const Color(0xFF98A2B3) : const Color(0xFF667085),
      border: dark
          ? Colors.white.withValues(alpha: 0.08)
          : const Color(0xFF101828).withValues(alpha: 0.08),
      fieldFill: dark
          ? Colors.white.withValues(alpha: 0.045)
          : const Color(0xFFF4F6FA),
      success: dark ? const Color(0xFF5CE0B0) : const Color(0xFF13795B),
      dark: dark,
    );
  }

  final Color accent;
  final Color onAccent;
  final Color background;
  final Color surface;
  final Color text;
  final Color muted;
  final Color border;
  final Color fieldFill;
  final Color success;
  final bool dark;
}

/// Stable widget keys used by integration and widget tests.
class IamAuthMinimalKeys {
  const IamAuthMinimalKeys._();

  static const loginAccount = ValueKey<String>('iam-auth-login-account');
  static const loginPassword = ValueKey<String>('iam-auth-login-password');
  static const loginCode = ValueKey<String>('iam-auth-login-code');
  static const loginSubmit = ValueKey<String>('iam-auth-login-submit');
  static const loginSendCode = ValueKey<String>('iam-auth-login-send-code');
  static const loginPersonal = ValueKey<String>('iam-auth-login-personal');
  static const loginEnterprise = ValueKey<String>('iam-auth-login-enterprise');
  static const loginMethodPassword =
      ValueKey<String>('iam-auth-login-method-password');
  static const loginMethodEmailCode =
      ValueKey<String>('iam-auth-login-method-email-code');
  static const loginMethodPhoneCode =
      ValueKey<String>('iam-auth-login-method-phone-code');
  static const openRegister = ValueKey<String>('iam-auth-open-register');
  static const openForgotPassword =
      ValueKey<String>('iam-auth-open-forgot-password');

  static const registerAccount = ValueKey<String>('iam-auth-register-account');
  static const registerOrg = ValueKey<String>('iam-auth-register-org');
  static const registerCode = ValueKey<String>('iam-auth-register-code');
  static const registerPassword =
      ValueKey<String>('iam-auth-register-password');
  static const registerConfirm = ValueKey<String>('iam-auth-register-confirm');
  static const registerSubmit = ValueKey<String>('iam-auth-register-submit');
  static const registerSendCode =
      ValueKey<String>('iam-auth-register-send-code');
  static const registerPersonal =
      ValueKey<String>('iam-auth-register-personal');
  static const registerEnterprise =
      ValueKey<String>('iam-auth-register-enterprise');
  static const registerMethodUsername =
      ValueKey<String>('iam-auth-register-method-username');
  static const registerMethodEmail =
      ValueKey<String>('iam-auth-register-method-email');
  static const registerMethodPhone =
      ValueKey<String>('iam-auth-register-method-phone');
  static const registerBack = ValueKey<String>('iam-auth-register-back');

  static const forgotAccount = ValueKey<String>('iam-auth-forgot-account');
  static const forgotCode = ValueKey<String>('iam-auth-forgot-code');
  static const forgotNewPassword =
      ValueKey<String>('iam-auth-forgot-new-password');
  static const forgotConfirm = ValueKey<String>('iam-auth-forgot-confirm');
  static const forgotSubmit = ValueKey<String>('iam-auth-forgot-submit');
  static const forgotSendCode = ValueKey<String>('iam-auth-forgot-send-code');
  static const forgotBack = ValueKey<String>('iam-auth-forgot-back');

  static const contextPersonal = ValueKey<String>('iam-auth-context-personal');
  static const contextBack = ValueKey<String>('iam-auth-context-back');

  static ValueKey<String> contextOrganization(String organizationId) =>
      ValueKey<String>('iam-auth-context-organization-$organizationId');
}

/// Shared minimal filled input style.
InputDecoration iamAuthMinimalInputDecoration(
  BuildContext context, {
  required String label,
  required IamAuthMinimalPalette palette,
  IconData? prefixIcon,
  Widget? suffixIcon,
  String? helperText,
}) {
  OutlineInputBorder outline(Color color, [double width = 1]) =>
      OutlineInputBorder(
        borderRadius: BorderRadius.circular(14),
        borderSide: BorderSide(color: color, width: width),
      );
  return InputDecoration(
    labelText: label,
    helperText: helperText,
    helperStyle: TextStyle(color: palette.muted, fontSize: 12),
    labelStyle: TextStyle(color: palette.muted, fontSize: 15),
    floatingLabelStyle: TextStyle(
      color: palette.accent,
      fontSize: 13,
      fontWeight: FontWeight.w600,
    ),
    prefixIcon: prefixIcon == null
        ? null
        : Icon(prefixIcon, size: 20, color: palette.muted),
    suffixIcon: suffixIcon,
    filled: true,
    fillColor: palette.fieldFill,
    isDense: true,
    contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 17),
    border: outline(Colors.transparent),
    enabledBorder: outline(palette.border),
    focusedBorder: outline(palette.accent, 1.6),
    disabledBorder: outline(palette.border.withValues(alpha: 0.5)),
    errorBorder: outline(Theme.of(context).colorScheme.error, 1.2),
    focusedErrorBorder: outline(Theme.of(context).colorScheme.error, 1.6),
    hintStyle: TextStyle(color: palette.muted.withValues(alpha: 0.8)),
  );
}
