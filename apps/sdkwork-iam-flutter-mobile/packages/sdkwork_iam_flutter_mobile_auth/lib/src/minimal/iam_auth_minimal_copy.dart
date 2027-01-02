// SDKWORK-IAM-FLUTTER-AUTH: authored minimal auth copy.
import 'package:flutter/widgets.dart';

/// Localized copy of the reusable minimal authentication components.
///
/// The components resolve their copy from the host [Locale] so a product only
/// has to supply branding (name, logo, accent) to get a complete sign-in and
/// registration experience in English and Simplified Chinese.
class IamAuthMinimalCopy {
  const IamAuthMinimalCopy._(this.isZh);

  final bool isZh;

  static IamAuthMinimalCopy of(BuildContext context) {
    final code = Localizations.localeOf(context).languageCode.toLowerCase();
    return code == 'zh' ? zh : en;
  }

  static const IamAuthMinimalCopy en = IamAuthMinimalCopy._(false);
  static const IamAuthMinimalCopy zh = IamAuthMinimalCopy._(true);

  String get defaultTagline =>
      isZh ? '一个账号，畅连所有应用' : 'One account for every app';
  String get defaultFooter =>
      isZh ? '由 SDKWork IAM 提供安全登录' : 'Secured by SDKWork IAM';

  String get signInTitle => isZh ? '欢迎回来' : 'Welcome back';
  String get signInSubtitle =>
      isZh ? '登录后继续使用你的工作空间。' : 'Sign in to continue to your workspace.';
  String get registerTitle => isZh ? '创建账号' : 'Create account';
  String get registerSubtitle => isZh
      ? '个人账号即刻创建，企业账号同步创建组织。'
      : 'Create a personal account, or set up an enterprise organization.';
  String get forgotTitle => isZh ? '重置密码' : 'Reset password';
  String get forgotSubtitle => isZh
      ? '验证账号后，设置一个新的登录密码。'
      : 'Verify your account, then choose a new password.';
  String get contextTitle => isZh ? '选择登录身份' : 'Choose how to continue';
  String get contextSubtitle => isZh
      ? '该账号关联了多个身份，请选择本次要进入的身份。'
      : 'This account has more than one context. Choose the one to enter.';

  String get accountLabel => isZh ? '邮箱、手机号或用户名' : 'Email, phone or username';
  String get recoveryAccountLabel => isZh ? '邮箱或手机号' : 'Email or phone number';
  String get emailLabel => isZh ? '邮箱' : 'Email';
  String get phoneLabel => isZh ? '手机号' : 'Phone number';
  String get usernameLabel => isZh ? '用户名' : 'Username';
  String get passwordLabel => isZh ? '密码' : 'Password';
  String get newPasswordLabel => isZh ? '新密码' : 'New password';
  String get confirmPasswordLabel => isZh ? '确认密码' : 'Confirm password';
  String get repeatNewPasswordLabel => isZh ? '再次输入新密码' : 'Repeat new password';
  String get codeLabel => isZh ? '验证码' : 'Verification code';
  String get orgNameLabel => isZh ? '组织名称' : 'Organization name';

  String get personal => isZh ? '个人' : 'Personal';
  String get enterprise => isZh ? '企业' : 'Enterprise';
  String get personalAccount => isZh ? '个人账号' : 'Personal account';
  String get certified => isZh ? '已认证' : 'Certified';

  String get methodPassword => isZh ? '密码登录' : 'Password';
  String get methodEmailCode => isZh ? '邮箱验证码' : 'Email code';
  String get methodPhoneCode => isZh ? '手机验证码' : 'Phone code';
  String get methodUsername => isZh ? '用户名' : 'Username';
  String get methodEmail => isZh ? '邮箱' : 'Email';
  String get methodPhone => isZh ? '手机' : 'Phone';

  String get sendCode => isZh ? '获取验证码' : 'Get code';
  String resendIn(int seconds) =>
      isZh ? '$seconds 秒后重发' : 'Resend in ${seconds}s';

  String get signInAction => isZh ? '登录' : 'Sign in';
  String get createAccountAction => isZh ? '注册账号' : 'Create account';
  String get updatePasswordAction => isZh ? '更新密码' : 'Update password';
  String get backToSignIn => isZh ? '返回登录' : 'Back to sign in';
  String get back => isZh ? '返回' : 'Back';
  String get forgotPassword => isZh ? '忘记密码？' : 'Forgot password?';
  String get noAccount => isZh ? '还没有账号？' : 'New here?';
  String get haveAccount => isZh ? '已有账号？' : 'Already registered?';
  String get alternativeDivider => isZh ? '或使用以下方式' : 'or continue with';
  String get loading => isZh ? '加载中…' : 'Loading…';
  String get signingIn => isZh ? '正在登录…' : 'Signing you in…';

  String get codeSent => isZh ? '验证码已发送。' : 'Verification code sent.';
  String get passwordUpdated => isZh
      ? '密码已更新，请使用新密码登录。'
      : 'Password updated. Sign in with your new password.';

  String get accountRequired => isZh ? '请输入账号。' : 'Enter your account.';
  String get emailRequired => isZh ? '请输入邮箱地址。' : 'Enter your email address.';
  String get emailInvalid =>
      isZh ? '请输入有效的邮箱地址。' : 'Enter a valid email address.';
  String get phoneRequired => isZh ? '请输入手机号。' : 'Enter your phone number.';
  String get phoneInvalid =>
      isZh ? '请输入有效的手机号。' : 'Enter a valid phone number.';
  String get usernameRequired => isZh ? '请输入用户名。' : 'Enter a username.';
  String get usernameInvalid =>
      isZh ? '用户名不能包含 @。' : 'A username cannot contain @.';
  String get passwordRequired => isZh ? '请输入密码。' : 'Enter your password.';
  String get passwordTooShort =>
      isZh ? '密码至少需要 8 个字符。' : 'Use at least 8 characters.';
  String get codeRequired => isZh ? '请输入验证码。' : 'Enter the verification code.';
  String get codeUnavailable => isZh
      ? '当前账号暂不支持验证码登录。'
      : 'Verification code sign-in is not available for this account.';
  String get orgNameRequired =>
      isZh ? '请输入组织名称。' : 'Enter the organization name.';
  String get confirmMismatch =>
      isZh ? '两次输入的密码不一致。' : 'The passwords do not match.';
  String get loginUnavailable =>
      isZh ? '当前应用暂未开放登录方式。' : 'Sign-in is not available for this app yet.';
  String get registerUnavailable =>
      isZh ? '当前应用暂未开放注册。' : 'Registration is not available for this app yet.';
  String get recoveryUnavailable => isZh
      ? '当前应用暂未开放密码找回。'
      : 'Password recovery is not available for this app yet.';
  String get contextExpired => isZh
      ? '登录请求已过期，请重新登录。'
      : 'This login request has expired. Sign in again.';

  String get showPassword => isZh ? '显示密码' : 'Show password';
  String get hidePassword => isZh ? '隐藏密码' : 'Hide password';
}
