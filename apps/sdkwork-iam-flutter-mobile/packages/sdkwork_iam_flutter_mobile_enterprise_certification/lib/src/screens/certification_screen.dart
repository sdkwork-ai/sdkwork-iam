// SDKWORK-IAM-FLUTTER-ENTERPRISE-CERTIFICATION: authored screen layer.
/**
 * The Flutter certification screen.
 *
 * A `StatefulWidget` over the controller's `ChangeNotifier`: `build` stays pure
 * (it reads the current state and renders it) and every async action is started
 * from a callback, so no IO runs during a rebuild.
 */

import 'package:flutter/material.dart';

import '../controllers/certification_controller.dart';
import '../i18n/certification_copy.dart';
import '../models/certification_models.dart';

/// The applicant-facing certification screen.
class IamFlutterMobileEnterpriseCertificationScreen extends StatefulWidget {
  /// Creates the screen.
  const IamFlutterMobileEnterpriseCertificationScreen({
    required this.organizationId,
    required this.controller,
    super.key,
    this.onFinish,
    this.resubmit = false,
  });

  /// The organization being certified.
  final String organizationId;

  /// The flow controller.
  final IamFlutterMobileEnterpriseCertificationController controller;

  /// Called after a successful submission.
  final VoidCallback? onFinish;

  /// Whether the screen opens for a resubmission.
  final bool resubmit;

  @override
  State<IamFlutterMobileEnterpriseCertificationScreen> createState() =>
      _IamFlutterMobileEnterpriseCertificationScreenState();
}

class _IamFlutterMobileEnterpriseCertificationScreenState
    extends State<IamFlutterMobileEnterpriseCertificationScreen> {
  @override
  void initState() {
    super.initState();
    // Deferred to the next frame: `open` notifies listeners, and notifying
    // during the first build would mark the tree dirty while it is being built.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) {
        return;
      }
      widget.controller.open(widget.organizationId, resubmit: widget.resubmit);
    });
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.controller,
      builder: (BuildContext context, Widget? _) {
        final IamFlutterMobileCertificationViewState state = widget.controller.state;
        final Locale locale = Localizations.localeOf(context);
        String copy(String key) => certificationCopy(key, locale);
        return Scaffold(
          appBar: AppBar(title: Text(copy(certificationStepTitleKey(state.step)))),
          body: SafeArea(
            child: switch (state.step) {
              IamFlutterMobileCertificationStep.loading => Center(
                  child: Text(copy('enterprise_certification.loading')),
                ),
              IamFlutterMobileCertificationStep.loadFailed => _MessageView(
                  message: copy('enterprise_certification.error.load_failed'),
                  actionLabel: copy('enterprise_certification.action.retry'),
                  onAction: widget.controller.refresh,
                ),
              IamFlutterMobileCertificationStep.forbidden => _MessageView(
                  message: copy('enterprise_certification.status.forbidden_description'),
                  title: copy('enterprise_certification.status.forbidden_title'),
                ),
              IamFlutterMobileCertificationStep.verified ||
              IamFlutterMobileCertificationStep.submitted ||
              IamFlutterMobileCertificationStep.rejected ||
              IamFlutterMobileCertificationStep.expired =>
                _OutcomeView(
                  state: state,
                  locale: locale,
                  onRefresh: widget.controller.refresh,
                  onResubmit: () => widget.controller.open(
                    widget.organizationId,
                    resubmit: true,
                  ),
                ),
              _ => _StepForm(
                  state: state,
                  locale: locale,
                  controller: widget.controller,
                  onFinish: widget.onFinish,
                ),
            },
          ),
        );
      },
    );
  }
}

class _StepForm extends StatelessWidget {
  const _StepForm({
    required this.state,
    required this.locale,
    required this.controller,
    this.onFinish,
  });

  final IamFlutterMobileCertificationViewState state;
  final Locale locale;
  final IamFlutterMobileEnterpriseCertificationController controller;
  final VoidCallback? onFinish;

  @override
  Widget build(BuildContext context) {
    String copy(String key) => certificationCopy(key, locale);
    final bool isDataStep = const <IamFlutterMobileCertificationStep>[
      IamFlutterMobileCertificationStep.jurisdiction,
      IamFlutterMobileCertificationStep.entity,
      IamFlutterMobileCertificationStep.subject,
      IamFlutterMobileCertificationStep.evidence,
      IamFlutterMobileCertificationStep.representatives,
      IamFlutterMobileCertificationStep.review,
    ].contains(state.step);

    return Column(
      children: <Widget>[
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(16),
            children: <Widget>[
              if (state.error != null)
                Card(
                  color: Theme.of(context).colorScheme.errorContainer,
                  child: Padding(
                    padding: const EdgeInsets.all(12),
                    child: Text(
                      copy('enterprise_certification.error.unknown'),
                      style: TextStyle(color: Theme.of(context).colorScheme.onErrorContainer),
                    ),
                  ),
                ),
              if (state.step == IamFlutterMobileCertificationStep.jurisdiction)
                ...state.profiles.map(
                  (IamFlutterMobileCertificationProfile profile) => ListTile(
                    title: Text(
                      copy(profile.jurisdiction == IamFlutterMobileCertificationJurisdiction.cn
                          ? 'enterprise_certification.jurisdiction.cn'
                          : 'enterprise_certification.jurisdiction.overseas'),
                    ),
                    trailing: const Icon(Icons.chevron_right),
                    onTap: () => controller.selectJurisdiction(profile.jurisdiction),
                  ),
                ),
              if (state.step == IamFlutterMobileCertificationStep.entity)
                ...<Widget>[
                  TextField(
                    decoration: InputDecoration(
                      labelText: copy('enterprise_certification.field.legal_name'),
                    ),
                    controller: TextEditingController(text: state.draft.legalName),
                    onChanged: (String value) => controller.updateDraft(
                      state.draft.copyWith(legalName: value),
                    ),
                  ),
                  if (state.profile?.requiresRegistrationCountry ?? false)
                    TextField(
                      decoration: InputDecoration(
                        labelText: copy('enterprise_certification.field.registered_address'),
                      ),
                      controller: TextEditingController(text: state.draft.registeredAddress),
                      onChanged: (String value) => controller.updateDraft(
                        state.draft.copyWith(registeredAddress: value),
                      ),
                    ),
                ],
              if (state.step == IamFlutterMobileCertificationStep.subject)
                TextField(
                  decoration: InputDecoration(
                    labelText: copy('enterprise_certification.field.subject_id'),
                  ),
                  controller: TextEditingController(text: state.draft.subjectId),
                  onChanged: (String value) => controller.updateDraft(
                    state.draft.copyWith(subjectId: value.toUpperCase()),
                  ),
                ),
              if (state.step == IamFlutterMobileCertificationStep.representatives)
                ...IamFlutterMobileRepresentativeRole.all.map(
                  (IamFlutterMobileRepresentativeRole role) => ListTile(
                    title: Text(
                      copy('enterprise_certification.representative_role.${role.wireValue}'),
                    ),
                    subtitle: Text(state.draft.representative(role).fullName),
                    trailing: Switch(
                      value: state.draft.representative(role).attestationAccepted,
                      onChanged: (bool value) => controller.updateRepresentative(
                        role,
                        state.draft.representative(role).copyWith(attestationAccepted: value),
                      ),
                    ),
                  ),
                ),
              if (state.step == IamFlutterMobileCertificationStep.review)
                Text(copy('enterprise_certification.step.review_hint')),
              if (state.fieldErrors.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(top: 12),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: state.fieldErrors
                        .map(
                          (IamFlutterMobileCertificationFieldError error) => Text(
                            copy(error.messageKey),
                            style: TextStyle(color: Theme.of(context).colorScheme.error),
                          ),
                        )
                        .toList(),
                  ),
                ),
            ],
          ),
        ),
        if (isDataStep)
          Padding(
            padding: const EdgeInsets.all(16),
            child: Row(
              children: <Widget>[
                OutlinedButton(
                  onPressed:
                      state.step == IamFlutterMobileCertificationStep.jurisdiction
                          ? null
                          : controller.back,
                  child: Text(copy('enterprise_certification.action.back')),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: FilledButton(
                    onPressed: state.busy
                        ? null
                        : () {
                            if (state.step == IamFlutterMobileCertificationStep.review) {
                              controller.submit();
                              return;
                            }
                            controller.next();
                          },
                    child: Text(
                      copy(state.step == IamFlutterMobileCertificationStep.review
                          ? 'enterprise_certification.action.submit'
                          : 'enterprise_certification.action.continue'),
                    ),
                  ),
                ),
              ],
            ),
          ),
      ],
    );
  }
}

class _OutcomeView extends StatelessWidget {
  const _OutcomeView({
    required this.state,
    required this.locale,
    required this.onRefresh,
    required this.onResubmit,
  });

  final IamFlutterMobileCertificationViewState state;
  final Locale locale;
  final Future<void> Function() onRefresh;
  final VoidCallback onResubmit;

  @override
  Widget build(BuildContext context) {
    String copy(String key) => certificationCopy(key, locale);
    final bool canResubmit = state.step == IamFlutterMobileCertificationStep.rejected ||
        state.step == IamFlutterMobileCertificationStep.expired;
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Icon(
              state.step == IamFlutterMobileCertificationStep.verified
                  ? Icons.verified_user_outlined
                  : Icons.hourglass_empty,
              size: 48,
            ),
            const SizedBox(height: 12),
            Text(
              copy(certificationStepTitleKey(state.step)),
              style: Theme.of(context).textTheme.titleMedium,
              textAlign: TextAlign.center,
            ),
            if (state.rejectionReason != null) ...<Widget>[
              const SizedBox(height: 8),
              Text(state.rejectionReason!, textAlign: TextAlign.center),
            ],
            const SizedBox(height: 16),
            if (canResubmit)
              FilledButton(
                onPressed: onResubmit,
                child: Text(copy('enterprise_certification.action.resubmit')),
              )
            else
              OutlinedButton(
                onPressed: onRefresh,
                child: Text(copy('enterprise_certification.action.refresh')),
              ),
          ],
        ),
      ),
    );
  }
}

class _MessageView extends StatelessWidget {
  const _MessageView({
    required this.message,
    this.title,
    this.actionLabel,
    this.onAction,
  });

  final String message;
  final String? title;
  final String? actionLabel;
  final Future<void> Function()? onAction;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            if (title != null) ...<Widget>[
              Text(title!, style: Theme.of(context).textTheme.titleMedium),
              const SizedBox(height: 8),
            ],
            Text(message, textAlign: TextAlign.center),
            if (actionLabel != null && onAction != null) ...<Widget>[
              const SizedBox(height: 16),
              FilledButton(
                onPressed: () => onAction!(),
                child: Text(actionLabel!),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
