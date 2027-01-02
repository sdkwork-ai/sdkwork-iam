// SDKWORK-IAM-FLUTTER-AUTH: authored reusable minimal auth widgets.
import 'package:flutter/material.dart';

import 'iam_auth_minimal_copy.dart';
import 'iam_auth_minimal_theme.dart';

/// One option of [IamMinimalSegmentedControl].
class IamMinimalSegment<T> {
  const IamMinimalSegment({
    required this.value,
    required this.label,
    this.icon,
    this.key,
  });

  final T value;
  final String label;
  final IconData? icon;
  final Key? key;
}

/// Compact pill segmented control used for account scope and auth method
/// switches. Selection is exposed through semantics, not color alone.
class IamMinimalSegmentedControl<T> extends StatelessWidget {
  const IamMinimalSegmentedControl({
    super.key,
    required this.segments,
    required this.selected,
    required this.onChanged,
    this.enabled = true,
  });

  final List<IamMinimalSegment<T>> segments;
  final T selected;
  final ValueChanged<T> onChanged;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final palette = IamAuthMinimalPalette.of(context);
    final theme = Theme.of(context);
    return Container(
      padding: const EdgeInsets.all(4),
      decoration: BoxDecoration(
        color: palette.fieldFill,
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: palette.border),
      ),
      child: Row(
        children: <Widget>[
          for (final segment in segments)
            Expanded(
              child: KeyedSubtree(
                key: segment.key,
                child: Semantics(
                  button: true,
                  selected: selected == segment.value,
                  enabled: enabled,
                  label: segment.label,
                  child: Material(
                    color: Colors.transparent,
                    child: InkWell(
                      borderRadius: BorderRadius.circular(10),
                      onTap: enabled && selected != segment.value
                          ? () => onChanged(segment.value)
                          : null,
                      child: AnimatedContainer(
                        duration: const Duration(milliseconds: 160),
                        curve: Curves.easeOutCubic,
                        padding: const EdgeInsets.symmetric(
                          horizontal: 4,
                          vertical: 10,
                        ),
                        decoration: BoxDecoration(
                          color: selected == segment.value
                              ? (palette.dark
                                  ? const Color(0xFF1E2A3A)
                                  : palette.surface)
                              : Colors.transparent,
                          borderRadius: BorderRadius.circular(10),
                          boxShadow: selected == segment.value
                              ? <BoxShadow>[
                                  BoxShadow(
                                    color: Colors.black.withValues(
                                      alpha: palette.dark ? 0.28 : 0.07,
                                    ),
                                    blurRadius: 10,
                                    offset: const Offset(0, 3),
                                  ),
                                ]
                              : null,
                        ),
                        child: Row(
                          mainAxisAlignment: MainAxisAlignment.center,
                          children: <Widget>[
                            if (segment.icon != null) ...<Widget>[
                              Icon(
                                segment.icon,
                                size: 16,
                                color: selected == segment.value
                                    ? palette.accent
                                    : palette.muted,
                              ),
                              const SizedBox(width: 5),
                            ],
                            Flexible(
                              child: Text(
                                segment.label,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: theme.textTheme.bodyMedium?.copyWith(
                                  fontSize: 12.5,
                                  fontWeight: selected == segment.value
                                      ? FontWeight.w700
                                      : FontWeight.w500,
                                  color: selected == segment.value
                                      ? palette.text
                                      : palette.muted,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// Primary filled action button shared by the minimal auth screens.
ButtonStyle iamAuthMinimalPrimaryButtonStyle(
  BuildContext context, {
  IamAuthMinimalBranding branding = const IamAuthMinimalBranding(),
}) {
  final palette = IamAuthMinimalPalette.of(context, branding);
  return FilledButton.styleFrom(
    minimumSize: const Size.fromHeight(52),
    shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14)),
    textStyle: const TextStyle(fontSize: 15.5, fontWeight: FontWeight.w700),
    backgroundColor: palette.accent,
    foregroundColor: palette.onAccent,
    disabledBackgroundColor: palette.accent.withValues(alpha: 0.4),
    disabledForegroundColor: palette.onAccent.withValues(alpha: 0.8),
  );
}

/// Primary action button with a consistent busy spinner.
class IamMinimalPrimaryButton extends StatelessWidget {
  const IamMinimalPrimaryButton({
    super.key,
    this.buttonKey,
    required this.label,
    required this.onPressed,
    this.busy = false,
    this.branding = const IamAuthMinimalBranding(),
  });

  final Key? buttonKey;
  final String label;
  final VoidCallback? onPressed;
  final bool busy;
  final IamAuthMinimalBranding branding;

  @override
  Widget build(BuildContext context) {
    final palette = IamAuthMinimalPalette.of(context, branding);
    return FilledButton(
      key: buttonKey,
      style: iamAuthMinimalPrimaryButtonStyle(context, branding: branding),
      onPressed: busy ? null : onPressed,
      child: busy
          ? SizedBox(
              width: 20,
              height: 20,
              child: CircularProgressIndicator(
                strokeWidth: 2.2,
                color: palette.onAccent,
              ),
            )
          : Text(label),
    );
  }
}

/// Error banner announced to assistive technology.
class IamMinimalErrorBanner extends StatelessWidget {
  const IamMinimalErrorBanner({super.key, required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Semantics(
      liveRegion: true,
      child: Container(
        width: double.infinity,
        padding: const EdgeInsets.symmetric(horizontal: 13, vertical: 11),
        decoration: BoxDecoration(
          color: scheme.error.withValues(alpha: 0.10),
          borderRadius: BorderRadius.circular(12),
          border: Border.all(color: scheme.error.withValues(alpha: 0.24)),
        ),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Icon(Icons.error_outline_rounded, size: 18, color: scheme.error),
            const SizedBox(width: 9),
            Expanded(
              child: Text(
                message,
                style: TextStyle(
                  color: scheme.error,
                  fontSize: 13,
                  height: 1.35,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Positive confirmation banner.
class IamMinimalNoticeBanner extends StatelessWidget {
  const IamMinimalNoticeBanner({super.key, required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    final palette = IamAuthMinimalPalette.of(context);
    return Semantics(
      liveRegion: true,
      child: Container(
        width: double.infinity,
        padding: const EdgeInsets.symmetric(horizontal: 13, vertical: 11),
        decoration: BoxDecoration(
          color: palette.success.withValues(alpha: 0.11),
          borderRadius: BorderRadius.circular(12),
          border: Border.all(
            color: palette.success.withValues(alpha: 0.24),
          ),
        ),
        child: Row(
          children: <Widget>[
            Icon(
              Icons.check_circle_outline_rounded,
              size: 18,
              color: palette.success,
            ),
            const SizedBox(width: 9),
            Expanded(
              child: Text(
                message,
                style: TextStyle(color: palette.success, fontSize: 13),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Password field with accessibility tooltips and shared visual styling.
class IamMinimalPasswordField extends StatefulWidget {
  const IamMinimalPasswordField({
    super.key,
    required this.controller,
    required this.label,
    this.fieldKey,
    this.enabled = true,
    this.textInputAction = TextInputAction.next,
    this.autofillHints = const <String>[AutofillHints.password],
    this.onChanged,
    this.onSubmitted,
    this.prefixIcon = Icons.lock_outline_rounded,
  });

  final TextEditingController controller;
  final String label;
  final Key? fieldKey;
  final bool enabled;
  final TextInputAction textInputAction;
  final Iterable<String> autofillHints;
  final ValueChanged<String>? onChanged;
  final ValueChanged<String>? onSubmitted;
  final IconData prefixIcon;

  @override
  State<IamMinimalPasswordField> createState() =>
      _IamMinimalPasswordFieldState();
}

class _IamMinimalPasswordFieldState extends State<IamMinimalPasswordField> {
  bool _obscure = true;

  @override
  Widget build(BuildContext context) {
    final copy = IamAuthMinimalCopy.of(context);
    final palette = IamAuthMinimalPalette.of(context);
    return TextField(
      key: widget.fieldKey,
      controller: widget.controller,
      enabled: widget.enabled,
      obscureText: _obscure,
      autocorrect: false,
      enableSuggestions: false,
      autofillHints: widget.autofillHints,
      textInputAction: widget.textInputAction,
      onChanged: widget.onChanged,
      onSubmitted: widget.onSubmitted,
      style: TextStyle(color: palette.text, fontSize: 15),
      cursorColor: palette.accent,
      decoration: iamAuthMinimalInputDecoration(
        context,
        label: widget.label,
        palette: palette,
        prefixIcon: widget.prefixIcon,
        suffixIcon: IconButton(
          tooltip: _obscure ? copy.showPassword : copy.hidePassword,
          onPressed: widget.enabled
              ? () => setState(() => _obscure = !_obscure)
              : null,
          icon: Icon(
            _obscure
                ? Icons.visibility_outlined
                : Icons.visibility_off_outlined,
            size: 20,
            color: palette.muted,
          ),
        ),
      ),
    );
  }
}

/// Verification-code field with an integrated send/resend action.
class IamMinimalCodeField extends StatelessWidget {
  const IamMinimalCodeField({
    super.key,
    required this.controller,
    required this.sending,
    required this.cooldownSeconds,
    required this.onSend,
    this.fieldKey,
    this.sendButtonKey,
    this.enabled = true,
    this.textInputAction = TextInputAction.next,
    this.onChanged,
    this.onSubmitted,
  });

  final TextEditingController controller;
  final bool sending;
  final int cooldownSeconds;
  final VoidCallback onSend;
  final Key? fieldKey;
  final Key? sendButtonKey;
  final bool enabled;
  final TextInputAction textInputAction;
  final ValueChanged<String>? onChanged;
  final ValueChanged<String>? onSubmitted;

  @override
  Widget build(BuildContext context) {
    final copy = IamAuthMinimalCopy.of(context);
    final palette = IamAuthMinimalPalette.of(context);
    final canSend = enabled && !sending && cooldownSeconds <= 0;
    return TextField(
      key: fieldKey,
      controller: controller,
      enabled: enabled,
      keyboardType: TextInputType.number,
      textInputAction: textInputAction,
      autofillHints: const <String>[AutofillHints.oneTimeCode],
      onChanged: onChanged,
      onSubmitted: onSubmitted,
      style: TextStyle(color: palette.text, fontSize: 15),
      cursorColor: palette.accent,
      decoration: iamAuthMinimalInputDecoration(
        context,
        label: copy.codeLabel,
        palette: palette,
        prefixIcon: Icons.pin_outlined,
        suffixIcon: Padding(
          padding: const EdgeInsets.only(right: 6),
          child: TextButton(
            key: sendButtonKey,
            style: TextButton.styleFrom(
              foregroundColor: palette.accent,
              disabledForegroundColor: palette.muted,
              padding: const EdgeInsets.symmetric(horizontal: 8),
              minimumSize: const Size(0, 36),
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            ),
            onPressed: canSend ? onSend : null,
            child: sending
                ? SizedBox(
                    width: 16,
                    height: 16,
                    child: CircularProgressIndicator(
                      strokeWidth: 2,
                      color: palette.accent,
                    ),
                  )
                : Text(
                    cooldownSeconds > 0
                        ? copy.resendIn(cooldownSeconds)
                        : copy.sendCode,
                    style: const TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
          ),
        ),
      ),
    );
  }
}

/// Optional third-party / passkey / OAuth action a host can place below the
/// credential form without modifying the package.
class IamMinimalAlternativeAuthAction {
  const IamMinimalAlternativeAuthAction({
    required this.label,
    required this.icon,
    required this.onPressed,
    this.key,
  });

  final String label;
  final IconData icon;
  final VoidCallback? onPressed;
  final Key? key;
}

/// Renders optional alternative sign-in actions with a divider.
class IamMinimalAlternativeActions extends StatelessWidget {
  const IamMinimalAlternativeActions({super.key, required this.actions});

  final List<IamMinimalAlternativeAuthAction> actions;

  @override
  Widget build(BuildContext context) {
    if (actions.isEmpty) return const SizedBox.shrink();
    final copy = IamAuthMinimalCopy.of(context);
    final palette = IamAuthMinimalPalette.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const SizedBox(height: 18),
        Row(
          children: <Widget>[
            Expanded(child: Divider(color: palette.border, height: 1)),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10),
              child: Text(
                copy.alternativeDivider,
                style: TextStyle(fontSize: 12, color: palette.muted),
              ),
            ),
            Expanded(child: Divider(color: palette.border, height: 1)),
          ],
        ),
        const SizedBox(height: 14),
        for (final action in actions) ...<Widget>[
          OutlinedButton.icon(
            key: action.key,
            style: OutlinedButton.styleFrom(
              minimumSize: const Size.fromHeight(48),
              foregroundColor: palette.text,
              side: BorderSide(color: palette.border),
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(14),
              ),
            ),
            onPressed: action.onPressed,
            icon: Icon(action.icon, size: 19),
            label: Text(action.label),
          ),
          if (action != actions.last) const SizedBox(height: 10),
        ],
      ],
    );
  }
}

/// Full-screen minimal auth frame shared by every stage and by hosts that
/// embed a single screen.
class IamMinimalAuthShell extends StatelessWidget {
  const IamMinimalAuthShell({
    super.key,
    required this.child,
    this.branding = const IamAuthMinimalBranding(),
    this.maxWidth = 440,
  });

  final Widget child;
  final IamAuthMinimalBranding branding;
  final double maxWidth;

  @override
  Widget build(BuildContext context) {
    final copy = IamAuthMinimalCopy.of(context);
    final palette = IamAuthMinimalPalette.of(context, branding);
    final theme = Theme.of(context);
    return Scaffold(
      backgroundColor: palette.background,
      body: SafeArea(
        child: LayoutBuilder(
          builder: (BuildContext context, BoxConstraints constraints) {
            final wide = constraints.maxWidth >= 720;
            return Center(
              child: SingleChildScrollView(
                keyboardDismissBehavior:
                    ScrollViewKeyboardDismissBehavior.onDrag,
                padding: EdgeInsets.symmetric(
                  horizontal: wide ? 32 : 20,
                  vertical: wide ? 40 : 28,
                ),
                child: ConstrainedBox(
                  constraints: BoxConstraints(maxWidth: maxWidth),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      Container(
                        width: 48,
                        height: 48,
                        alignment: Alignment.center,
                        decoration: BoxDecoration(
                          color: palette.accent,
                          borderRadius: BorderRadius.circular(15),
                          boxShadow: <BoxShadow>[
                            BoxShadow(
                              color: palette.accent.withValues(alpha: 0.28),
                              blurRadius: 20,
                              offset: const Offset(0, 8),
                            ),
                          ],
                        ),
                        child: branding.logo ??
                            Icon(
                              branding.logoIcon,
                              color: palette.onAccent,
                              size: 25,
                            ),
                      ),
                      const SizedBox(height: 13),
                      Text(
                        branding.appName,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        textAlign: TextAlign.center,
                        style: theme.textTheme.titleLarge?.copyWith(
                          fontSize: 22,
                          fontWeight: FontWeight.w800,
                          letterSpacing: -0.3,
                          color: palette.text,
                        ),
                      ),
                      const SizedBox(height: 4),
                      Text(
                        branding.tagline ?? copy.defaultTagline,
                        textAlign: TextAlign.center,
                        style: theme.textTheme.bodySmall?.copyWith(
                          fontSize: 13,
                          color: palette.muted,
                        ),
                      ),
                      const SizedBox(height: 24),
                      Container(
                        width: double.infinity,
                        padding: EdgeInsets.all(wide ? 28 : 22),
                        decoration: BoxDecoration(
                          color: palette.surface,
                          borderRadius: BorderRadius.circular(24),
                          border: Border.all(color: palette.border),
                          boxShadow: <BoxShadow>[
                            BoxShadow(
                              color: Colors.black.withValues(
                                alpha: palette.dark ? 0.32 : 0.06,
                              ),
                              blurRadius: 32,
                              offset: const Offset(0, 14),
                            ),
                          ],
                        ),
                        child: child,
                      ),
                      const SizedBox(height: 18),
                      Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: <Widget>[
                          Icon(
                            Icons.lock_outline_rounded,
                            size: 14,
                            color: palette.muted,
                          ),
                          const SizedBox(width: 6),
                          Flexible(
                            child: Text(
                              branding.footer ?? copy.defaultFooter,
                              textAlign: TextAlign.center,
                              style: TextStyle(
                                fontSize: 12,
                                color: palette.muted,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),
            );
          },
        ),
      ),
    );
  }
}
