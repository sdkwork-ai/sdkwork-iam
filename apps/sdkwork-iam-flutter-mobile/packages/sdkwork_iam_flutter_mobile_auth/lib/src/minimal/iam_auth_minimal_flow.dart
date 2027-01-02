// SDKWORK-IAM-FLUTTER-AUTH: authored one-widget minimal auth flow.
import 'dart:async';

import 'package:flutter/material.dart';

import '../auth_session_controller.dart';
import '../controllers/auth_controller.dart';
import '../login_context.dart';
import '../models/auth_runtime_config.dart';
import '../state/auth_state.dart';
import 'iam_auth_minimal_copy.dart';
import 'iam_auth_minimal_screens.dart';
import 'iam_auth_minimal_theme.dart';
import 'iam_auth_minimal_widgets.dart';

/// Stages of [IamMinimalAuthFlow].
enum IamMinimalAuthStage {
  login,
  register,
  forgotPassword,
  contextSelection,
}

/// One-widget integration of the minimal authentication screens.
///
/// A host app injects its [IamFlutterMobileAuthController] and runtime policy
/// and receives the authenticated session through [onSignedIn]. The flow owns
/// only presentation stage transitions, including the explicit personal /
/// enterprise context selection challenge.
class IamMinimalAuthFlow extends StatefulWidget {
  const IamMinimalAuthFlow({
    super.key,
    required this.controller,
    this.runtimeConfig,
    this.loadRuntimeConfig,
    this.branding = const IamAuthMinimalBranding(),
    this.initialStage = IamMinimalAuthStage.login,
    this.fixedAccountType,
    this.alternativeActions = const <IamMinimalAlternativeAuthAction>[],
    this.onSignedIn,
    this.onStageChanged,
  });

  final IamFlutterMobileAuthController controller;

  /// Host-resolved runtime policy. When omitted, [loadRuntimeConfig] (if
  /// supplied) is awaited once; otherwise the safe password-only policy is used.
  final IamFlutterMobileAuthRuntimeConfig? runtimeConfig;
  final Future<IamFlutterMobileAuthRuntimeConfig> Function()? loadRuntimeConfig;

  final IamAuthMinimalBranding branding;
  final IamMinimalAuthStage initialStage;
  final String? fixedAccountType;
  final List<IamMinimalAlternativeAuthAction> alternativeActions;
  final ValueChanged<IamFlutterMobileAuthSession>? onSignedIn;
  final ValueChanged<IamMinimalAuthStage>? onStageChanged;

  @override
  State<IamMinimalAuthFlow> createState() => _IamMinimalAuthFlowState();
}

class _IamMinimalAuthFlowState extends State<IamMinimalAuthFlow> {
  late IamFlutterMobileAuthState _state;
  late void Function() _unsubscribe;
  late IamMinimalAuthStage _stage;
  IamFlutterMobileAuthRuntimeConfig? _loadedConfig;
  IamLoginContextSelectionChallenge? _lastChallenge;
  bool _loadingConfig = false;
  bool _notifiedSignedIn = false;

  @override
  void initState() {
    super.initState();
    _stage = widget.initialStage;
    _state = widget.controller.state;
    _unsubscribe = widget.controller.addListener(_handleState);
    if (widget.runtimeConfig == null && widget.loadRuntimeConfig != null) {
      unawaited(_loadConfig());
    }
  }

  @override
  void didUpdateWidget(covariant IamMinimalAuthFlow oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      _unsubscribe();
      _state = widget.controller.state;
      _unsubscribe = widget.controller.addListener(_handleState);
    }
  }

  @override
  void dispose() {
    _unsubscribe();
    super.dispose();
  }

  Future<void> _loadConfig() async {
    final loader = widget.loadRuntimeConfig;
    if (loader == null) return;
    setState(() => _loadingConfig = true);
    try {
      final config = await loader();
      if (!mounted) return;
      setState(() {
        _loadedConfig = config;
        _loadingConfig = false;
      });
    } catch (_) {
      // A failed policy read falls back to the safe password-only policy so
      // the sign-in form remains reachable.
      if (!mounted) return;
      setState(() => _loadingConfig = false);
    }
  }

  void _handleState(IamFlutterMobileAuthState next) {
    if (!mounted) return;
    final wasAuthenticated = _state.authenticated;
    final challenge = next.challenge;
    final enteringContext =
        next.status == IamFlutterMobileAuthStatus.selectingContext &&
            challenge != null &&
            !identical(challenge, _lastChallenge) &&
            _stage != IamMinimalAuthStage.contextSelection;
    if (challenge != null) {
      _lastChallenge = challenge;
    }
    if (!next.authenticated) {
      _notifiedSignedIn = false;
    }
    setState(() {
      _state = next;
      if (enteringContext) {
        _stage = IamMinimalAuthStage.contextSelection;
      } else if (wasAuthenticated && !next.authenticated) {
        _stage = IamMinimalAuthStage.login;
      }
    });
    if (enteringContext) {
      widget.onStageChanged?.call(_stage);
    }
    if (next.authenticated && next.session != null && !_notifiedSignedIn) {
      _notifiedSignedIn = true;
      widget.onSignedIn?.call(next.session!);
    }
  }

  void _go(IamMinimalAuthStage stage) {
    if (_state.submitting || _stage == stage) return;
    setState(() => _stage = stage);
    widget.onStageChanged?.call(stage);
  }

  IamFlutterMobileAuthRuntimeConfig get _config =>
      widget.runtimeConfig ??
      _loadedConfig ??
      const IamFlutterMobileAuthRuntimeConfig();

  @override
  Widget build(BuildContext context) {
    return IamMinimalAuthShell(
      branding: widget.branding,
      child: AnimatedSwitcher(
        duration: const Duration(milliseconds: 180),
        switchInCurve: Curves.easeOutCubic,
        switchOutCurve: Curves.easeInCubic,
        child: KeyedSubtree(
          key: ValueKey<String>(
            _state.authenticated ? 'authenticated' : 'stage-${_stage.name}',
          ),
          child: _buildContent(context),
        ),
      ),
    );
  }

  Widget _buildContent(BuildContext context) {
    final copy = IamAuthMinimalCopy.of(context);
    final palette = IamAuthMinimalPalette.of(context, widget.branding);
    if (_state.authenticated) {
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 28),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            SizedBox(
              width: 28,
              height: 28,
              child: CircularProgressIndicator(
                strokeWidth: 2.6,
                color: palette.accent,
              ),
            ),
            const SizedBox(height: 14),
            Text(
              copy.signingIn,
              style: TextStyle(fontSize: 14, color: palette.muted),
            ),
          ],
        ),
      );
    }
    if (_loadingConfig && widget.runtimeConfig == null) {
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 28),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            SizedBox(
              width: 28,
              height: 28,
              child: CircularProgressIndicator(
                strokeWidth: 2.6,
                color: palette.accent,
              ),
            ),
            const SizedBox(height: 14),
            Text(
              copy.loading,
              style: TextStyle(fontSize: 14, color: palette.muted),
            ),
          ],
        ),
      );
    }
    switch (_stage) {
      case IamMinimalAuthStage.register:
        return IamMinimalRegisterView(
          controller: widget.controller,
          runtimeConfig: _config,
          onBackToLogin: () => _go(IamMinimalAuthStage.login),
          fixedAccountType: widget.fixedAccountType,
          branding: widget.branding,
        );
      case IamMinimalAuthStage.forgotPassword:
        return IamMinimalForgotPasswordView(
          controller: widget.controller,
          runtimeConfig: _config,
          onResetComplete: () => _go(IamMinimalAuthStage.login),
          onBackToLogin: () => _go(IamMinimalAuthStage.login),
          branding: widget.branding,
        );
      case IamMinimalAuthStage.contextSelection:
        return IamMinimalContextSelectionView(
          controller: widget.controller,
          onBack: () => _go(IamMinimalAuthStage.login),
          branding: widget.branding,
        );
      case IamMinimalAuthStage.login:
        return IamMinimalLoginView(
          controller: widget.controller,
          runtimeConfig: _config,
          onOpenRegister: () => _go(IamMinimalAuthStage.register),
          onOpenForgotPassword: () => _go(IamMinimalAuthStage.forgotPassword),
          fixedAccountType: widget.fixedAccountType,
          alternativeActions: widget.alternativeActions,
          branding: widget.branding,
        );
    }
  }
}
