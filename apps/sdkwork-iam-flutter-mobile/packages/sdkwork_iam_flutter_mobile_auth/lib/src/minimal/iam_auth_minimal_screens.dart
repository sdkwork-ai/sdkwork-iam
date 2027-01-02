// SDKWORK-IAM-FLUTTER-AUTH: authored minimal auth screens.
import 'dart:async';

import 'package:flutter/material.dart';

import '../controllers/auth_controller.dart';
import '../login_context.dart';
import '../models/auth_runtime_config.dart';
import '../services/auth_service.dart';
import '../state/auth_state.dart';
import 'iam_auth_minimal_copy.dart';
import 'iam_auth_minimal_theme.dart';
import 'iam_auth_minimal_widgets.dart';

final RegExp _emailPattern = RegExp(r'^[^@\s]+@[^@\s]+\.[^@\s]+$');

bool _looksLikeEmail(String value) => _emailPattern.hasMatch(value.trim());

String _methodLabel(IamAuthMinimalCopy copy, String method) {
  switch (method) {
    case 'emailCode':
      return copy.methodEmailCode;
    case 'phoneCode':
      return copy.methodPhoneCode;
    default:
      return copy.methodPassword;
  }
}

IconData _methodIcon(String method) {
  switch (method) {
    case 'emailCode':
      return Icons.mark_email_unread_outlined;
    case 'phoneCode':
      return Icons.sms_outlined;
    default:
      return Icons.password_rounded;
  }
}

String _registerMethodLabel(IamAuthMinimalCopy copy, String method) {
  switch (method) {
    case 'email':
      return copy.methodEmail;
    case 'phone':
      return copy.methodPhone;
    default:
      return copy.methodUsername;
  }
}

IconData _registerMethodIcon(String method) {
  switch (method) {
    case 'email':
      return Icons.alternate_email_rounded;
    case 'phone':
      return Icons.phone_iphone_rounded;
    default:
      return Icons.badge_outlined;
  }
}

class _IamCodeCooldown {
  Timer? _timer;
  int remaining = 0;
  void Function()? _onTick;

  void start(void Function() onTick) {
    _onTick = onTick;
    _timer?.cancel();
    remaining = 60;
    _timer = Timer.periodic(const Duration(seconds: 1), (Timer timer) {
      if (remaining <= 1) {
        remaining = 0;
        timer.cancel();
      } else {
        remaining -= 1;
      }
      _onTick?.call();
    });
  }

  void dispose() {
    _timer?.cancel();
    _onTick = null;
  }
}

// ---------------------------------------------------------------------------
// Sign in
// ---------------------------------------------------------------------------

/// Content of the minimal sign-in screen. Hosts that own their own page shell
/// embed this view; most apps use [IamMinimalLoginScreen] or
/// `IamMinimalAuthFlow` directly.
class IamMinimalLoginView extends StatefulWidget {
  const IamMinimalLoginView({
    super.key,
    required this.controller,
    required this.runtimeConfig,
    this.onSignedIn,
    this.onContextSelectionRequired,
    this.onOpenRegister,
    this.onOpenForgotPassword,
    this.fixedAccountType,
    this.initialMethod,
    this.alternativeActions = const <IamMinimalAlternativeAuthAction>[],
    this.branding = const IamAuthMinimalBranding(),
  });

  final IamFlutterMobileAuthController controller;
  final IamFlutterMobileAuthRuntimeConfig runtimeConfig;
  final ValueChanged<IamFlutterMobileAuthSession>? onSignedIn;
  final ValueChanged<IamLoginContextSelectionChallenge>?
      onContextSelectionRequired;
  final VoidCallback? onOpenRegister;
  final VoidCallback? onOpenForgotPassword;

  /// Locks the account scope to `personal` or `enterprise`.
  final String? fixedAccountType;

  /// Initial credential method: `password`, `emailCode` or `phoneCode`.
  final String? initialMethod;

  final List<IamMinimalAlternativeAuthAction> alternativeActions;
  final IamAuthMinimalBranding branding;

  @override
  State<IamMinimalLoginView> createState() => _IamMinimalLoginViewState();
}

class _IamMinimalLoginViewState extends State<IamMinimalLoginView> {
  final TextEditingController _account = TextEditingController();
  final TextEditingController _password = TextEditingController();
  final TextEditingController _code = TextEditingController();
  final _IamCodeCooldown _cooldown = _IamCodeCooldown();

  late IamFlutterMobileAuthState _state;
  late void Function() _unsubscribe;
  String? _selectedMethod;
  String? _selectedAccountType;
  bool _touched = false;
  bool _codeRequested = false;
  String? _localError;

  @override
  void initState() {
    super.initState();
    _state = widget.controller.state;
    _unsubscribe = widget.controller.addListener(_handleState);
  }

  @override
  void didUpdateWidget(covariant IamMinimalLoginView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      _unsubscribe();
      _state = widget.controller.state;
      _unsubscribe = widget.controller.addListener(_handleState);
    }
  }

  void _handleState(IamFlutterMobileAuthState next) {
    if (!mounted) return;
    setState(() => _state = next);
  }

  @override
  void dispose() {
    _unsubscribe();
    _cooldown.dispose();
    _account.dispose();
    _password.dispose();
    _code.dispose();
    super.dispose();
  }

  IamFlutterMobileAuthRuntimeConfig get _config => widget.runtimeConfig;

  List<String> get _availableMethods {
    final methods = <String>[];
    if (_config.passwordLoginEnabled) methods.add('password');
    if (_config.emailCodeLoginEnabled) methods.add('emailCode');
    if (_config.phoneCodeLoginEnabled) methods.add('phoneCode');
    return methods;
  }

  String get _effectiveMethod {
    final methods = _availableMethods;
    if (methods.isEmpty) return 'password';
    final preferred = _selectedMethod ?? widget.initialMethod;
    if (preferred != null && methods.contains(preferred)) return preferred;
    return methods.first;
  }

  List<String> get _accountTypes => _config.loginAccountTypes
      .where((String type) =>
          widget.fixedAccountType == null || widget.fixedAccountType == type)
      .toList(growable: false);

  String get _effectiveAccountType {
    final types = _accountTypes;
    if (types.isEmpty) return 'personal';
    if (_selectedAccountType != null && types.contains(_selectedAccountType)) {
      return _selectedAccountType!;
    }
    if (widget.fixedAccountType != null &&
        types.contains(widget.fixedAccountType)) {
      return widget.fixedAccountType!;
    }
    return types.first;
  }

  String? get _requestAccountType {
    final types = _accountTypes;
    if (types.isEmpty) return null;
    if (_config.hasLoginAccountScopePolicy || widget.fixedAccountType != null) {
      return _effectiveAccountType;
    }
    return null;
  }

  void _clearProblem() {
    if (_localError == null && !_touched) return;
    setState(() {
      _localError = null;
      _touched = false;
    });
  }

  void _switchMethod(String method) {
    setState(() {
      _selectedMethod = method;
      _localError = null;
      _touched = false;
      _codeRequested = false;
      _code.clear();
    });
  }

  void _switchAccountType(String type) {
    setState(() {
      _selectedAccountType = type;
      _localError = null;
      _touched = false;
    });
  }

  String? _validateAccount(IamAuthMinimalCopy copy, String method) {
    final account = _account.text.trim();
    switch (method) {
      case 'emailCode':
        if (account.isEmpty) return copy.emailRequired;
        if (!_looksLikeEmail(account)) return copy.emailInvalid;
        return null;
      case 'phoneCode':
        if (account.isEmpty) return copy.phoneRequired;
        if (!looksLikeIamFlutterMobileAuthPhone(account)) {
          return copy.phoneInvalid;
        }
        return null;
      default:
        if (account.isEmpty) return copy.accountRequired;
        return null;
    }
  }

  Future<void> _sendCode() async {
    final copy = IamAuthMinimalCopy.of(context);
    final method = _effectiveMethod;
    final error = _validateAccount(copy, method);
    if (error != null) {
      setState(() {
        _touched = true;
        _localError = error;
      });
      return;
    }
    final account = _account.text.trim();
    setState(() {
      _touched = true;
      _localError = null;
      _codeRequested = false;
    });
    final ok = await widget.controller.requestVerificationCode(
      account: account,
      scene: IamFlutterMobileVerificationScene.login,
    );
    if (!mounted) return;
    if (ok) {
      setState(() => _codeRequested = true);
      _cooldown.start(() {
        if (mounted) setState(() {});
      });
    }
  }

  Future<void> _submit() async {
    final copy = IamAuthMinimalCopy.of(context);
    final method = _effectiveMethod;
    final accountError = _validateAccount(copy, method);
    if (accountError != null) {
      setState(() {
        _touched = true;
        _localError = accountError;
      });
      return;
    }
    if (method == 'password') {
      if (_password.text.isEmpty) {
        setState(() {
          _touched = true;
          _localError = copy.passwordRequired;
        });
        return;
      }
    } else if (_code.text.trim().isEmpty) {
      setState(() {
        _touched = true;
        _localError = copy.codeRequired;
      });
      return;
    }
    setState(() {
      _touched = true;
      _localError = null;
    });
    final account = _account.text.trim();
    if (method == 'password') {
      await widget.controller.signIn(
        username: account,
        password: _password.text,
        accountType: _requestAccountType,
      );
    } else {
      await widget.controller.signInWithCode(
        account: account,
        code: _code.text.trim(),
        accountType: _requestAccountType,
      );
    }
    if (!mounted) return;
    final state = widget.controller.state;
    if (state.authenticated && state.session != null) {
      widget.onSignedIn?.call(state.session!);
    } else if (state.status == IamFlutterMobileAuthStatus.selectingContext &&
        state.challenge != null) {
      widget.onContextSelectionRequired?.call(state.challenge!);
    }
  }

  @override
  Widget build(BuildContext context) {
    final copy = IamAuthMinimalCopy.of(context);
    final palette = IamAuthMinimalPalette.of(context, widget.branding);
    final theme = Theme.of(context);
    final methods = _availableMethods;
    final accountTypes = _accountTypes;
    final method = _effectiveMethod;
    final unavailable =
        _config.loginUnavailable || accountTypes.isEmpty || methods.isEmpty;

    if (unavailable) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _IamViewHeader(
            title: copy.signInTitle,
            subtitle: copy.signInSubtitle,
            palette: palette,
          ),
          const SizedBox(height: 20),
          IamMinimalErrorBanner(message: copy.loginUnavailable),
        ],
      );
    }

    final error = _localError ?? (_touched ? _state.errorMessage : null);
    final showForgot =
        _config.recoveryEnabled && widget.onOpenForgotPassword != null;
    final showRegister =
        _config.registerEnabled && widget.onOpenRegister != null;
    final isCodeMethod = method != 'password';
    final accountLabel = switch (method) {
      'emailCode' => copy.emailLabel,
      'phoneCode' => copy.phoneLabel,
      _ => copy.accountLabel,
    };
    final accountIcon = switch (method) {
      'emailCode' => Icons.mail_outline_rounded,
      'phoneCode' => Icons.phone_iphone_rounded,
      _ => Icons.alternate_email_rounded,
    };
    final accountKeyboard = switch (method) {
      'emailCode' => TextInputType.emailAddress,
      'phoneCode' => TextInputType.phone,
      _ => TextInputType.text,
    };
    final accountAutofill = switch (method) {
      'emailCode' => const <String>[AutofillHints.email],
      'phoneCode' => const <String>[AutofillHints.telephoneNumber],
      _ => const <String>[
          AutofillHints.username,
          AutofillHints.email,
          AutofillHints.telephoneNumber,
        ],
    };

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _IamViewHeader(
          title: copy.signInTitle,
          subtitle: copy.signInSubtitle,
          palette: palette,
        ),
        const SizedBox(height: 20),
        if (accountTypes.length > 1 &&
            _config.hasLoginAccountScopePolicy) ...<Widget>[
          IamMinimalSegmentedControl<String>(
            segments: <IamMinimalSegment<String>>[
              for (final type in accountTypes)
                IamMinimalSegment<String>(
                  value: type,
                  label: type == 'enterprise' ? copy.enterprise : copy.personal,
                  icon: type == 'enterprise'
                      ? Icons.apartment_rounded
                      : Icons.person_outline_rounded,
                  key: type == 'enterprise'
                      ? IamAuthMinimalKeys.loginEnterprise
                      : IamAuthMinimalKeys.loginPersonal,
                ),
            ],
            selected: _effectiveAccountType,
            enabled: !_state.submitting,
            onChanged: _switchAccountType,
          ),
          const SizedBox(height: 14),
        ],
        if (methods.length > 1) ...<Widget>[
          IamMinimalSegmentedControl<String>(
            segments: <IamMinimalSegment<String>>[
              for (final value in methods)
                IamMinimalSegment<String>(
                  value: value,
                  label: _methodLabel(copy, value),
                  icon: _methodIcon(value),
                  key: switch (value) {
                    'emailCode' => IamAuthMinimalKeys.loginMethodEmailCode,
                    'phoneCode' => IamAuthMinimalKeys.loginMethodPhoneCode,
                    _ => IamAuthMinimalKeys.loginMethodPassword,
                  },
                ),
            ],
            selected: method,
            enabled: !_state.submitting,
            onChanged: _switchMethod,
          ),
          const SizedBox(height: 14),
        ],
        TextField(
          key: IamAuthMinimalKeys.loginAccount,
          controller: _account,
          enabled: !_state.submitting,
          autocorrect: false,
          enableSuggestions: false,
          autofillHints: accountAutofill,
          keyboardType: accountKeyboard,
          textInputAction: TextInputAction.next,
          style: TextStyle(color: palette.text, fontSize: 15),
          cursorColor: palette.accent,
          onChanged: (_) {
            if (_codeRequested) setState(() => _codeRequested = false);
            _clearProblem();
          },
          decoration: iamAuthMinimalInputDecoration(
            context,
            label: accountLabel,
            palette: palette,
            prefixIcon: accountIcon,
          ),
        ),
        const SizedBox(height: 14),
        if (isCodeMethod) ...<Widget>[
          IamMinimalCodeField(
            fieldKey: IamAuthMinimalKeys.loginCode,
            sendButtonKey: IamAuthMinimalKeys.loginSendCode,
            controller: _code,
            enabled: !_state.submitting,
            sending: _state.sendingCode,
            cooldownSeconds: _cooldown.remaining,
            textInputAction: TextInputAction.done,
            onChanged: (_) => _clearProblem(),
            onSubmitted: (_) => _submit(),
            onSend: _sendCode,
          ),
        ] else ...<Widget>[
          IamMinimalPasswordField(
            fieldKey: IamAuthMinimalKeys.loginPassword,
            controller: _password,
            label: copy.passwordLabel,
            enabled: !_state.submitting,
            textInputAction: TextInputAction.done,
            onChanged: (_) => _clearProblem(),
            onSubmitted: (_) => _submit(),
          ),
        ],
        if (_codeRequested &&
            _state.notice == 'code-sent' &&
            error == null) ...<Widget>[
          const SizedBox(height: 12),
          IamMinimalNoticeBanner(message: copy.codeSent),
        ],
        if (error != null) ...<Widget>[
          const SizedBox(height: 14),
          IamMinimalErrorBanner(message: error),
        ],
        const SizedBox(height: 22),
        IamMinimalPrimaryButton(
          buttonKey: IamAuthMinimalKeys.loginSubmit,
          label: copy.signInAction,
          busy: _state.submitting,
          onPressed: _submit,
          branding: widget.branding,
        ),
        if (showForgot) ...<Widget>[
          const SizedBox(height: 4),
          Align(
            alignment: Alignment.centerRight,
            child: TextButton(
              key: IamAuthMinimalKeys.openForgotPassword,
              style: TextButton.styleFrom(
                foregroundColor: palette.accent,
                visualDensity: VisualDensity.compact,
              ),
              onPressed: _state.submitting ? null : widget.onOpenForgotPassword,
              child: Text(
                copy.forgotPassword,
                style: const TextStyle(fontSize: 13),
              ),
            ),
          ),
        ],
        if (showRegister) ...<Widget>[
          SizedBox(height: showForgot ? 4 : 12),
          Wrap(
            alignment: WrapAlignment.center,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: <Widget>[
              Text(
                copy.noAccount,
                style: TextStyle(fontSize: 13, color: palette.muted),
              ),
              TextButton(
                key: IamAuthMinimalKeys.openRegister,
                style: TextButton.styleFrom(
                  foregroundColor: palette.accent,
                  visualDensity: VisualDensity.compact,
                ),
                onPressed: _state.submitting ? null : widget.onOpenRegister,
                child: Text(
                  copy.createAccountAction,
                  style: theme.textTheme.bodyMedium?.copyWith(
                    fontSize: 13,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
            ],
          ),
        ],
        IamMinimalAlternativeActions(actions: widget.alternativeActions),
      ],
    );
  }
}

/// Full-screen minimal sign-in screen.
class IamMinimalLoginScreen extends StatelessWidget {
  const IamMinimalLoginScreen({
    super.key,
    required this.controller,
    required this.runtimeConfig,
    this.onSignedIn,
    this.onContextSelectionRequired,
    this.onOpenRegister,
    this.onOpenForgotPassword,
    this.fixedAccountType,
    this.initialMethod,
    this.alternativeActions = const <IamMinimalAlternativeAuthAction>[],
    this.branding = const IamAuthMinimalBranding(),
  });

  final IamFlutterMobileAuthController controller;
  final IamFlutterMobileAuthRuntimeConfig runtimeConfig;
  final ValueChanged<IamFlutterMobileAuthSession>? onSignedIn;
  final ValueChanged<IamLoginContextSelectionChallenge>?
      onContextSelectionRequired;
  final VoidCallback? onOpenRegister;
  final VoidCallback? onOpenForgotPassword;
  final String? fixedAccountType;
  final String? initialMethod;
  final List<IamMinimalAlternativeAuthAction> alternativeActions;
  final IamAuthMinimalBranding branding;

  @override
  Widget build(BuildContext context) {
    return IamMinimalAuthShell(
      branding: branding,
      child: IamMinimalLoginView(
        controller: controller,
        runtimeConfig: runtimeConfig,
        onSignedIn: onSignedIn,
        onContextSelectionRequired: onContextSelectionRequired,
        onOpenRegister: onOpenRegister,
        onOpenForgotPassword: onOpenForgotPassword,
        fixedAccountType: fixedAccountType,
        initialMethod: initialMethod,
        alternativeActions: alternativeActions,
        branding: branding,
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Register
// ---------------------------------------------------------------------------

/// Content of the minimal registration screen with personal and enterprise
/// account types and explicit username / email / phone channels.
class IamMinimalRegisterView extends StatefulWidget {
  const IamMinimalRegisterView({
    super.key,
    required this.controller,
    required this.runtimeConfig,
    this.onSignedIn,
    this.onContextSelectionRequired,
    this.onBackToLogin,
    this.fixedAccountType,
    this.initialMethod,
    this.branding = const IamAuthMinimalBranding(),
  });

  final IamFlutterMobileAuthController controller;
  final IamFlutterMobileAuthRuntimeConfig runtimeConfig;
  final ValueChanged<IamFlutterMobileAuthSession>? onSignedIn;
  final ValueChanged<IamLoginContextSelectionChallenge>?
      onContextSelectionRequired;
  final VoidCallback? onBackToLogin;
  final String? fixedAccountType;
  final String? initialMethod;
  final IamAuthMinimalBranding branding;

  @override
  State<IamMinimalRegisterView> createState() => _IamMinimalRegisterViewState();
}

class _IamMinimalRegisterViewState extends State<IamMinimalRegisterView> {
  final TextEditingController _account = TextEditingController();
  final TextEditingController _organization = TextEditingController();
  final TextEditingController _code = TextEditingController();
  final TextEditingController _password = TextEditingController();
  final TextEditingController _confirmPassword = TextEditingController();
  final _IamCodeCooldown _cooldown = _IamCodeCooldown();

  late IamFlutterMobileAuthState _state;
  late void Function() _unsubscribe;
  String? _selectedMethod;
  String? _selectedAccountType;
  bool _touched = false;
  bool _codeRequested = false;
  String? _localError;

  @override
  void initState() {
    super.initState();
    _state = widget.controller.state;
    _unsubscribe = widget.controller.addListener(_handleState);
  }

  @override
  void didUpdateWidget(covariant IamMinimalRegisterView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      _unsubscribe();
      _state = widget.controller.state;
      _unsubscribe = widget.controller.addListener(_handleState);
    }
  }

  void _handleState(IamFlutterMobileAuthState next) {
    if (!mounted) return;
    setState(() => _state = next);
  }

  @override
  void dispose() {
    _unsubscribe();
    _cooldown.dispose();
    _account.dispose();
    _organization.dispose();
    _code.dispose();
    _password.dispose();
    _confirmPassword.dispose();
    super.dispose();
  }

  IamFlutterMobileAuthRuntimeConfig get _config => widget.runtimeConfig;

  static const Set<String> _knownRegisterMethods = <String>{
    'username',
    'email',
    'phone',
  };

  List<String> get _availableMethods {
    final declared = _config.registerMethods ?? const <String>[];
    final result = <String>[];
    for (final method in declared) {
      if (_knownRegisterMethods.contains(method) && !result.contains(method)) {
        result.add(method);
      }
    }
    return result;
  }

  String get _effectiveMethod {
    final methods = _availableMethods;
    if (methods.isEmpty) return 'username';
    final preferred = _selectedMethod ?? widget.initialMethod;
    if (preferred != null && methods.contains(preferred)) return preferred;
    return methods.first;
  }

  List<String> get _accountTypes => _config.registerAccountTypes
      .where((String type) =>
          widget.fixedAccountType == null || widget.fixedAccountType == type)
      .toList(growable: false);

  String get _effectiveAccountType {
    final types = _accountTypes;
    if (types.isEmpty) return 'personal';
    if (_selectedAccountType != null && types.contains(_selectedAccountType)) {
      return _selectedAccountType!;
    }
    if (widget.fixedAccountType != null &&
        types.contains(widget.fixedAccountType)) {
      return widget.fixedAccountType!;
    }
    return types.first;
  }

  bool get _verificationRequired {
    final policy = _config.verificationPolicy;
    switch (_effectiveMethod) {
      case 'email':
        return policy?.emailRegistrationVerificationRequired ?? false;
      case 'phone':
        return policy?.phoneRegistrationVerificationRequired ?? false;
      default:
        return false;
    }
  }

  void _clearProblem() {
    if (_localError == null && !_touched) return;
    setState(() {
      _localError = null;
      _touched = false;
    });
  }

  void _switchMethod(String method) {
    setState(() {
      _selectedMethod = method;
      _localError = null;
      _touched = false;
      _codeRequested = false;
      _code.clear();
    });
  }

  void _switchAccountType(String type) {
    setState(() {
      _selectedAccountType = type;
      _localError = null;
      _touched = false;
    });
  }

  String? _validateAccount(IamAuthMinimalCopy copy) {
    final account = _account.text.trim();
    if (account.isEmpty) return copy.accountRequired;
    switch (_effectiveMethod) {
      case 'email':
        if (!_looksLikeEmail(account)) return copy.emailInvalid;
        return null;
      case 'phone':
        if (!looksLikeIamFlutterMobileAuthPhone(account)) {
          return copy.phoneInvalid;
        }
        return null;
      default:
        if (account.contains('@')) return copy.usernameInvalid;
        return null;
    }
  }

  Future<void> _sendCode() async {
    final copy = IamAuthMinimalCopy.of(context);
    final error = _validateAccount(copy);
    if (error != null) {
      setState(() {
        _touched = true;
        _localError = error;
      });
      return;
    }
    final account = _account.text.trim();
    setState(() {
      _touched = true;
      _localError = null;
      _codeRequested = false;
    });
    final ok = await widget.controller.requestVerificationCode(
      account: account,
      scene: IamFlutterMobileVerificationScene.register,
    );
    if (!mounted) return;
    if (ok) {
      setState(() => _codeRequested = true);
      _cooldown.start(() {
        if (mounted) setState(() {});
      });
    }
  }

  Future<void> _submit() async {
    final copy = IamAuthMinimalCopy.of(context);
    final accountError = _validateAccount(copy);
    String? error = accountError;
    if (error == null &&
        _effectiveAccountType == 'enterprise' &&
        _organization.text.trim().isEmpty) {
      error = copy.orgNameRequired;
    }
    if (error == null &&
        _password.text.length < iamFlutterMobileAuthMinPasswordLength) {
      error = copy.passwordTooShort;
    }
    if (error == null && _password.text != _confirmPassword.text) {
      error = copy.confirmMismatch;
    }
    if (error == null && _verificationRequired && _code.text.trim().isEmpty) {
      error = copy.codeRequired;
    }
    if (error != null) {
      setState(() {
        _touched = true;
        _localError = error;
      });
      return;
    }
    setState(() {
      _touched = true;
      _localError = null;
    });
    final draft = IamFlutterMobileRegisterDraft(
      account: _account.text.trim(),
      accountType: _effectiveAccountType,
      channel: _effectiveMethod,
      code: _code.text.trim(),
      confirmPassword: _confirmPassword.text,
      organizationName: _organization.text.trim(),
      password: _password.text,
    );
    await widget.controller.register(
      draft,
      verificationRequired: _verificationRequired,
    );
    if (!mounted) return;
    final state = widget.controller.state;
    if (state.authenticated && state.session != null) {
      widget.onSignedIn?.call(state.session!);
    } else if (state.status == IamFlutterMobileAuthStatus.selectingContext &&
        state.challenge != null) {
      widget.onContextSelectionRequired?.call(state.challenge!);
    }
  }

  @override
  Widget build(BuildContext context) {
    final copy = IamAuthMinimalCopy.of(context);
    final palette = IamAuthMinimalPalette.of(context, widget.branding);
    final theme = Theme.of(context);
    final accountTypes = _accountTypes;
    final methods = _availableMethods;
    final method = _effectiveMethod;
    final unavailable =
        accountTypes.isEmpty || methods.isEmpty || !_config.registerEnabled;

    if (unavailable) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _IamViewHeader(
            title: copy.registerTitle,
            subtitle: copy.registerSubtitle,
            palette: palette,
          ),
          const SizedBox(height: 20),
          IamMinimalErrorBanner(message: copy.registerUnavailable),
          const SizedBox(height: 18),
          OutlinedButton(
            key: IamAuthMinimalKeys.registerBack,
            style: OutlinedButton.styleFrom(
              minimumSize: const Size.fromHeight(48),
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(14),
              ),
            ),
            onPressed: widget.onBackToLogin,
            child: Text(copy.backToSignIn),
          ),
        ],
      );
    }

    final error = _localError ?? (_touched ? _state.errorMessage : null);
    final isEnterprise = _effectiveAccountType == 'enterprise';
    final accountLabel = switch (method) {
      'email' => copy.emailLabel,
      'phone' => copy.phoneLabel,
      _ => copy.usernameLabel,
    };
    final accountIcon = switch (method) {
      'email' => Icons.mail_outline_rounded,
      'phone' => Icons.phone_iphone_rounded,
      _ => Icons.badge_outlined,
    };
    final accountKeyboard = switch (method) {
      'email' => TextInputType.emailAddress,
      'phone' => TextInputType.phone,
      _ => TextInputType.text,
    };
    final accountAutofill = switch (method) {
      'email' => const <String>[AutofillHints.email],
      'phone' => const <String>[AutofillHints.telephoneNumber],
      _ => const <String>[AutofillHints.newUsername],
    };

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _IamViewHeader(
          title: copy.registerTitle,
          subtitle: copy.registerSubtitle,
          palette: palette,
        ),
        const SizedBox(height: 20),
        if (accountTypes.length > 1) ...<Widget>[
          IamMinimalSegmentedControl<String>(
            segments: <IamMinimalSegment<String>>[
              for (final type in accountTypes)
                IamMinimalSegment<String>(
                  value: type,
                  label: type == 'enterprise' ? copy.enterprise : copy.personal,
                  icon: type == 'enterprise'
                      ? Icons.apartment_rounded
                      : Icons.person_outline_rounded,
                  key: type == 'enterprise'
                      ? IamAuthMinimalKeys.registerEnterprise
                      : IamAuthMinimalKeys.registerPersonal,
                ),
            ],
            selected: _effectiveAccountType,
            enabled: !_state.submitting,
            onChanged: _switchAccountType,
          ),
          const SizedBox(height: 14),
        ],
        if (isEnterprise) ...<Widget>[
          TextField(
            key: IamAuthMinimalKeys.registerOrg,
            controller: _organization,
            enabled: !_state.submitting,
            textInputAction: TextInputAction.next,
            style: TextStyle(color: palette.text, fontSize: 15),
            cursorColor: palette.accent,
            onChanged: (_) => _clearProblem(),
            decoration: iamAuthMinimalInputDecoration(
              context,
              label: copy.orgNameLabel,
              palette: palette,
              prefixIcon: Icons.apartment_rounded,
            ),
          ),
          const SizedBox(height: 14),
        ],
        if (methods.length > 1) ...<Widget>[
          IamMinimalSegmentedControl<String>(
            segments: <IamMinimalSegment<String>>[
              for (final value in methods)
                IamMinimalSegment<String>(
                  value: value,
                  label: _registerMethodLabel(copy, value),
                  icon: _registerMethodIcon(value),
                  key: switch (value) {
                    'email' => IamAuthMinimalKeys.registerMethodEmail,
                    'phone' => IamAuthMinimalKeys.registerMethodPhone,
                    _ => IamAuthMinimalKeys.registerMethodUsername,
                  },
                ),
            ],
            selected: method,
            enabled: !_state.submitting,
            onChanged: _switchMethod,
          ),
          const SizedBox(height: 14),
        ],
        TextField(
          key: IamAuthMinimalKeys.registerAccount,
          controller: _account,
          enabled: !_state.submitting,
          autocorrect: false,
          enableSuggestions: false,
          autofillHints: accountAutofill,
          keyboardType: accountKeyboard,
          textInputAction: TextInputAction.next,
          style: TextStyle(color: palette.text, fontSize: 15),
          cursorColor: palette.accent,
          onChanged: (_) {
            if (_codeRequested) setState(() => _codeRequested = false);
            _clearProblem();
          },
          decoration: iamAuthMinimalInputDecoration(
            context,
            label: accountLabel,
            palette: palette,
            prefixIcon: accountIcon,
          ),
        ),
        const SizedBox(height: 14),
        if (_verificationRequired) ...<Widget>[
          IamMinimalCodeField(
            fieldKey: IamAuthMinimalKeys.registerCode,
            sendButtonKey: IamAuthMinimalKeys.registerSendCode,
            controller: _code,
            enabled: !_state.submitting,
            sending: _state.sendingCode,
            cooldownSeconds: _cooldown.remaining,
            textInputAction: TextInputAction.next,
            onChanged: (_) => _clearProblem(),
            onSend: _sendCode,
          ),
          const SizedBox(height: 14),
        ],
        IamMinimalPasswordField(
          fieldKey: IamAuthMinimalKeys.registerPassword,
          controller: _password,
          label: copy.passwordLabel,
          enabled: !_state.submitting,
          textInputAction: TextInputAction.next,
          autofillHints: const <String>[AutofillHints.newPassword],
          onChanged: (_) => _clearProblem(),
        ),
        const SizedBox(height: 14),
        IamMinimalPasswordField(
          fieldKey: IamAuthMinimalKeys.registerConfirm,
          controller: _confirmPassword,
          label: copy.confirmPasswordLabel,
          enabled: !_state.submitting,
          textInputAction: TextInputAction.done,
          autofillHints: const <String>[AutofillHints.newPassword],
          prefixIcon: Icons.lock_reset_rounded,
          onChanged: (_) => _clearProblem(),
          onSubmitted: (_) => _submit(),
        ),
        if (_codeRequested &&
            _state.notice == 'code-sent' &&
            error == null) ...<Widget>[
          const SizedBox(height: 12),
          IamMinimalNoticeBanner(message: copy.codeSent),
        ],
        if (error != null) ...<Widget>[
          const SizedBox(height: 14),
          IamMinimalErrorBanner(message: error),
        ],
        const SizedBox(height: 22),
        IamMinimalPrimaryButton(
          buttonKey: IamAuthMinimalKeys.registerSubmit,
          label: copy.createAccountAction,
          busy: _state.submitting,
          onPressed: _submit,
          branding: widget.branding,
        ),
        const SizedBox(height: 10),
        Wrap(
          alignment: WrapAlignment.center,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: <Widget>[
            Text(
              copy.haveAccount,
              style: TextStyle(fontSize: 13, color: palette.muted),
            ),
            TextButton(
              key: IamAuthMinimalKeys.registerBack,
              style: TextButton.styleFrom(
                foregroundColor: palette.accent,
                visualDensity: VisualDensity.compact,
              ),
              onPressed: _state.submitting ? null : widget.onBackToLogin,
              child: Text(
                copy.backToSignIn,
                style: theme.textTheme.bodyMedium?.copyWith(
                  fontSize: 13,
                  fontWeight: FontWeight.w700,
                ),
              ),
            ),
          ],
        ),
      ],
    );
  }
}

/// Full-screen minimal registration screen.
class IamMinimalRegisterScreen extends StatelessWidget {
  const IamMinimalRegisterScreen({
    super.key,
    required this.controller,
    required this.runtimeConfig,
    this.onSignedIn,
    this.onContextSelectionRequired,
    this.onBackToLogin,
    this.fixedAccountType,
    this.initialMethod,
    this.branding = const IamAuthMinimalBranding(),
  });

  final IamFlutterMobileAuthController controller;
  final IamFlutterMobileAuthRuntimeConfig runtimeConfig;
  final ValueChanged<IamFlutterMobileAuthSession>? onSignedIn;
  final ValueChanged<IamLoginContextSelectionChallenge>?
      onContextSelectionRequired;
  final VoidCallback? onBackToLogin;
  final String? fixedAccountType;
  final String? initialMethod;
  final IamAuthMinimalBranding branding;

  @override
  Widget build(BuildContext context) {
    return IamMinimalAuthShell(
      branding: branding,
      child: IamMinimalRegisterView(
        controller: controller,
        runtimeConfig: runtimeConfig,
        onSignedIn: onSignedIn,
        onContextSelectionRequired: onContextSelectionRequired,
        onBackToLogin: onBackToLogin,
        fixedAccountType: fixedAccountType,
        initialMethod: initialMethod,
        branding: branding,
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Forgot password
// ---------------------------------------------------------------------------

/// Content of the minimal password-recovery screen.
class IamMinimalForgotPasswordView extends StatefulWidget {
  const IamMinimalForgotPasswordView({
    super.key,
    required this.controller,
    required this.runtimeConfig,
    this.onResetComplete,
    this.onBackToLogin,
    this.branding = const IamAuthMinimalBranding(),
  });

  final IamFlutterMobileAuthController controller;
  final IamFlutterMobileAuthRuntimeConfig runtimeConfig;
  final VoidCallback? onResetComplete;
  final VoidCallback? onBackToLogin;
  final IamAuthMinimalBranding branding;

  @override
  State<IamMinimalForgotPasswordView> createState() =>
      _IamMinimalForgotPasswordViewState();
}

class _IamMinimalForgotPasswordViewState
    extends State<IamMinimalForgotPasswordView> {
  final TextEditingController _account = TextEditingController();
  final TextEditingController _code = TextEditingController();
  final TextEditingController _newPassword = TextEditingController();
  final TextEditingController _confirmPassword = TextEditingController();
  final _IamCodeCooldown _cooldown = _IamCodeCooldown();

  late IamFlutterMobileAuthState _state;
  late void Function() _unsubscribe;
  bool _touched = false;
  bool _codeRequested = false;
  String? _localError;

  @override
  void initState() {
    super.initState();
    _state = widget.controller.state;
    _unsubscribe = widget.controller.addListener(_handleState);
  }

  @override
  void didUpdateWidget(covariant IamMinimalForgotPasswordView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      _unsubscribe();
      _state = widget.controller.state;
      _unsubscribe = widget.controller.addListener(_handleState);
    }
  }

  void _handleState(IamFlutterMobileAuthState next) {
    if (!mounted) return;
    setState(() => _state = next);
  }

  @override
  void dispose() {
    _unsubscribe();
    _cooldown.dispose();
    _account.dispose();
    _code.dispose();
    _newPassword.dispose();
    _confirmPassword.dispose();
    super.dispose();
  }

  IamFlutterMobileAuthRuntimeConfig get _config => widget.runtimeConfig;

  void _clearProblem() {
    if (_localError == null && !_touched) return;
    setState(() {
      _localError = null;
      _touched = false;
    });
  }

  Future<void> _sendCode() async {
    final copy = IamAuthMinimalCopy.of(context);
    final account = _account.text.trim();
    if (account.isEmpty) {
      setState(() {
        _touched = true;
        _localError = copy.accountRequired;
      });
      return;
    }
    setState(() {
      _touched = true;
      _localError = null;
      _codeRequested = false;
    });
    final ok = await widget.controller.requestResetCode(account);
    if (!mounted) return;
    if (ok) {
      setState(() => _codeRequested = true);
      _cooldown.start(() {
        if (mounted) setState(() {});
      });
    }
  }

  Future<void> _submit() async {
    final copy = IamAuthMinimalCopy.of(context);
    String? error;
    if (_account.text.trim().isEmpty) {
      error = copy.accountRequired;
    } else if (_code.text.trim().isEmpty) {
      error = copy.codeRequired;
    } else if (_newPassword.text.length <
        iamFlutterMobileAuthMinPasswordLength) {
      error = copy.passwordTooShort;
    } else if (_newPassword.text != _confirmPassword.text) {
      error = copy.confirmMismatch;
    }
    if (error != null) {
      setState(() {
        _touched = true;
        _localError = error;
      });
      return;
    }
    setState(() {
      _touched = true;
      _localError = null;
    });
    final ok = await widget.controller.resetPassword(
      IamFlutterMobileAuthResetDraft(
        account: _account.text.trim(),
        code: _code.text.trim(),
        newPassword: _newPassword.text,
        confirmPassword: _confirmPassword.text,
      ),
    );
    if (!mounted || !ok) return;
    _code.clear();
    _newPassword.clear();
    _confirmPassword.clear();
    ScaffoldMessenger.maybeOf(context)?.showSnackBar(
      SnackBar(content: Text(copy.passwordUpdated)),
    );
    final callback = widget.onResetComplete ?? widget.onBackToLogin;
    callback?.call();
  }

  @override
  Widget build(BuildContext context) {
    final copy = IamAuthMinimalCopy.of(context);
    final palette = IamAuthMinimalPalette.of(context, widget.branding);
    final error = _localError ?? (_touched ? _state.errorMessage : null);
    final unavailable = !_config.recoveryEnabled;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _IamViewHeader(
          title: copy.forgotTitle,
          subtitle: copy.forgotSubtitle,
          palette: palette,
        ),
        const SizedBox(height: 20),
        if (unavailable)
          IamMinimalErrorBanner(message: copy.recoveryUnavailable)
        else ...<Widget>[
          TextField(
            key: IamAuthMinimalKeys.forgotAccount,
            controller: _account,
            enabled: !_state.sendingCode && !_state.resetting,
            autocorrect: false,
            enableSuggestions: false,
            autofillHints: const <String>[
              AutofillHints.email,
              AutofillHints.telephoneNumber,
            ],
            keyboardType: TextInputType.emailAddress,
            textInputAction: TextInputAction.next,
            style: TextStyle(color: palette.text, fontSize: 15),
            cursorColor: palette.accent,
            onChanged: (_) {
              if (_codeRequested) setState(() => _codeRequested = false);
              _clearProblem();
            },
            decoration: iamAuthMinimalInputDecoration(
              context,
              label: copy.recoveryAccountLabel,
              palette: palette,
              prefixIcon: Icons.alternate_email_rounded,
            ),
          ),
          const SizedBox(height: 14),
          IamMinimalCodeField(
            fieldKey: IamAuthMinimalKeys.forgotCode,
            sendButtonKey: IamAuthMinimalKeys.forgotSendCode,
            controller: _code,
            enabled: !_state.resetting,
            sending: _state.sendingCode,
            cooldownSeconds: _cooldown.remaining,
            textInputAction: TextInputAction.next,
            onChanged: (_) => _clearProblem(),
            onSend: _sendCode,
          ),
          const SizedBox(height: 14),
          IamMinimalPasswordField(
            fieldKey: IamAuthMinimalKeys.forgotNewPassword,
            controller: _newPassword,
            label: copy.newPasswordLabel,
            enabled: !_state.resetting,
            textInputAction: TextInputAction.next,
            autofillHints: const <String>[AutofillHints.newPassword],
            onChanged: (_) => _clearProblem(),
          ),
          const SizedBox(height: 14),
          IamMinimalPasswordField(
            fieldKey: IamAuthMinimalKeys.forgotConfirm,
            controller: _confirmPassword,
            label: copy.repeatNewPasswordLabel,
            enabled: !_state.resetting,
            textInputAction: TextInputAction.done,
            autofillHints: const <String>[AutofillHints.newPassword],
            prefixIcon: Icons.lock_reset_rounded,
            onChanged: (_) => _clearProblem(),
            onSubmitted: (_) => _submit(),
          ),
          if (_codeRequested &&
              _state.notice == 'code-sent' &&
              error == null) ...<Widget>[
            const SizedBox(height: 12),
            IamMinimalNoticeBanner(message: copy.codeSent),
          ],
          if (error != null) ...<Widget>[
            const SizedBox(height: 14),
            IamMinimalErrorBanner(message: error),
          ],
          const SizedBox(height: 22),
          IamMinimalPrimaryButton(
            buttonKey: IamAuthMinimalKeys.forgotSubmit,
            label: copy.updatePasswordAction,
            busy: _state.resetting,
            onPressed: _state.sendingCode ? null : _submit,
            branding: widget.branding,
          ),
        ],
        const SizedBox(height: 10),
        TextButton(
          key: IamAuthMinimalKeys.forgotBack,
          style: TextButton.styleFrom(foregroundColor: palette.accent),
          onPressed: _state.sendingCode || _state.resetting
              ? null
              : widget.onBackToLogin,
          child: Text(copy.backToSignIn),
        ),
      ],
    );
  }
}

/// Full-screen minimal password-recovery screen.
class IamMinimalForgotPasswordScreen extends StatelessWidget {
  const IamMinimalForgotPasswordScreen({
    super.key,
    required this.controller,
    required this.runtimeConfig,
    this.onResetComplete,
    this.onBackToLogin,
    this.branding = const IamAuthMinimalBranding(),
  });

  final IamFlutterMobileAuthController controller;
  final IamFlutterMobileAuthRuntimeConfig runtimeConfig;
  final VoidCallback? onResetComplete;
  final VoidCallback? onBackToLogin;
  final IamAuthMinimalBranding branding;

  @override
  Widget build(BuildContext context) {
    return IamMinimalAuthShell(
      branding: branding,
      child: IamMinimalForgotPasswordView(
        controller: controller,
        runtimeConfig: runtimeConfig,
        onResetComplete: onResetComplete,
        onBackToLogin: onBackToLogin,
        branding: branding,
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Context selection
// ---------------------------------------------------------------------------

/// Content of the explicit personal / organization login-context chooser.
class IamMinimalContextSelectionView extends StatefulWidget {
  const IamMinimalContextSelectionView({
    super.key,
    required this.controller,
    this.onBack,
    this.branding = const IamAuthMinimalBranding(),
  });

  final IamFlutterMobileAuthController controller;
  final VoidCallback? onBack;
  final IamAuthMinimalBranding branding;

  @override
  State<IamMinimalContextSelectionView> createState() =>
      _IamMinimalContextSelectionViewState();
}

class _IamMinimalContextSelectionViewState
    extends State<IamMinimalContextSelectionView> {
  late IamFlutterMobileAuthState _state;
  late void Function() _unsubscribe;

  @override
  void initState() {
    super.initState();
    _state = widget.controller.state;
    _unsubscribe = widget.controller.addListener(_handleState);
  }

  @override
  void didUpdateWidget(covariant IamMinimalContextSelectionView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      _unsubscribe();
      _state = widget.controller.state;
      _unsubscribe = widget.controller.addListener(_handleState);
    }
  }

  void _handleState(IamFlutterMobileAuthState next) {
    if (!mounted) return;
    setState(() => _state = next);
  }

  @override
  void dispose() {
    _unsubscribe();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final copy = IamAuthMinimalCopy.of(context);
    final palette = IamAuthMinimalPalette.of(context, widget.branding);
    final challenge = _state.challenge;
    final error = _state.errorMessage;
    final submitting = _state.submitting;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _IamViewHeader(
          title: copy.contextTitle,
          subtitle: copy.contextSubtitle,
          palette: palette,
        ),
        const SizedBox(height: 20),
        if (challenge == null)
          IamMinimalErrorBanner(message: copy.contextExpired)
        else ...<Widget>[
          if (challenge.challengeType == 'LOGIN_CONTEXT_SELECTION') ...<Widget>[
            _IamContextOptionTile(
              key: IamAuthMinimalKeys.contextPersonal,
              icon: Icons.person_outline_rounded,
              title: challenge.personalDisplayName ?? copy.personalAccount,
              subtitle: copy.personalAccount,
              palette: palette,
              enabled: !submitting,
              onTap: () {
                unawaited(widget.controller.selectPersonalContext());
              },
            ),
            const SizedBox(height: 10),
          ],
          for (final choice in challenge.organizations) ...<Widget>[
            _IamContextOptionTile(
              key: IamAuthMinimalKeys.contextOrganization(
                choice.organizationId,
              ),
              icon: Icons.apartment_rounded,
              title: choice.displayName ?? choice.name ?? choice.organizationId,
              subtitle: <String>[
                if ((choice.membershipKind ?? '').isNotEmpty)
                  choice.membershipKind!,
                if (choice.verificationStatus == 'verified') copy.certified,
              ].join(' · '),
              badge: choice.verificationStatus == 'verified'
                  ? copy.certified
                  : null,
              palette: palette,
              enabled: !submitting,
              onTap: () {
                unawaited(
                  widget.controller
                      .selectOrganizationContext(choice.organizationId),
                );
              },
            ),
            const SizedBox(height: 10),
          ],
        ],
        if (error != null && challenge != null) ...<Widget>[
          const SizedBox(height: 4),
          IamMinimalErrorBanner(message: error),
        ],
        const SizedBox(height: 10),
        OutlinedButton(
          key: IamAuthMinimalKeys.contextBack,
          style: OutlinedButton.styleFrom(
            minimumSize: const Size.fromHeight(48),
            foregroundColor: palette.text,
            side: BorderSide(color: palette.border),
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(14),
            ),
          ),
          onPressed: submitting ? null : widget.onBack,
          child: Text(copy.back),
        ),
      ],
    );
  }
}

/// Full-screen minimal login-context chooser.
class IamMinimalContextSelectionScreen extends StatelessWidget {
  const IamMinimalContextSelectionScreen({
    super.key,
    required this.controller,
    this.onBack,
    this.branding = const IamAuthMinimalBranding(),
  });

  final IamFlutterMobileAuthController controller;
  final VoidCallback? onBack;
  final IamAuthMinimalBranding branding;

  @override
  Widget build(BuildContext context) {
    return IamMinimalAuthShell(
      branding: branding,
      child: IamMinimalContextSelectionView(
        controller: controller,
        onBack: onBack,
        branding: branding,
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Shared internal pieces
// ---------------------------------------------------------------------------

class _IamViewHeader extends StatelessWidget {
  const _IamViewHeader({
    required this.title,
    required this.subtitle,
    required this.palette,
  });

  final String title;
  final String subtitle;
  final IamAuthMinimalPalette palette;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Text(
          title,
          style: theme.textTheme.headlineSmall?.copyWith(
            fontSize: 24,
            fontWeight: FontWeight.w800,
            letterSpacing: -0.4,
            color: palette.text,
          ),
        ),
        const SizedBox(height: 6),
        Text(
          subtitle,
          style: theme.textTheme.bodyMedium?.copyWith(
            fontSize: 14,
            color: palette.muted,
            height: 1.45,
          ),
        ),
      ],
    );
  }
}

class _IamContextOptionTile extends StatelessWidget {
  const _IamContextOptionTile({
    super.key,
    required this.icon,
    required this.title,
    required this.subtitle,
    required this.palette,
    required this.enabled,
    required this.onTap,
    this.badge,
  });

  final IconData icon;
  final String title;
  final String subtitle;
  final IamAuthMinimalPalette palette;
  final bool enabled;
  final VoidCallback onTap;
  final String? badge;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Material(
      color: palette.fieldFill,
      borderRadius: BorderRadius.circular(16),
      child: InkWell(
        borderRadius: BorderRadius.circular(16),
        onTap: enabled ? onTap : null,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 13, vertical: 13),
          child: Row(
            children: <Widget>[
              Container(
                width: 40,
                height: 40,
                alignment: Alignment.center,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: palette.accent.withValues(alpha: 0.12),
                ),
                child: Icon(icon, size: 20, color: palette.accent),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        Flexible(
                          child: Text(
                            title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: theme.textTheme.bodyLarge?.copyWith(
                              fontSize: 15,
                              fontWeight: FontWeight.w700,
                              color: palette.text,
                            ),
                          ),
                        ),
                        if (badge != null) ...<Widget>[
                          const SizedBox(width: 6),
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 7,
                              vertical: 2,
                            ),
                            decoration: BoxDecoration(
                              color: palette.success.withValues(alpha: 0.13),
                              borderRadius: BorderRadius.circular(999),
                            ),
                            child: Text(
                              badge!,
                              style: TextStyle(
                                fontSize: 10,
                                fontWeight: FontWeight.w700,
                                color: palette.success,
                              ),
                            ),
                          ),
                        ],
                      ],
                    ),
                    if (subtitle.isNotEmpty) ...<Widget>[
                      const SizedBox(height: 2),
                      Text(
                        subtitle,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12,
                          color: palette.muted,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
              const SizedBox(width: 6),
              Icon(
                Icons.chevron_right_rounded,
                size: 20,
                color: palette.muted,
              ),
            ],
          ),
        ),
      ),
    );
  }
}
