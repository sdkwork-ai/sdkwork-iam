import { useCallback, useEffect, useState } from "react";

import { useSdkworkIamH5AuthMessages } from "../i18n";
import type {
  SdkworkIamH5AuthController,
  SdkworkIamH5LoginResult,
  SdkworkIamH5OAuthContactChallenge,
} from "../types/auth-h5-types";

const CODE_COUNTDOWN_SECONDS = 60;

/**
 * Ownership-proof screen for an OAuth identity that must be associated with an
 * existing IAM account.
 *
 * The IAM backend decides the channel (phone or email) from the application's
 * binding and returns a challenge instead of a session, so this screen never
 * chooses a weaker channel than the operator configured. A successful proof
 * either signs the person into the matched account or creates one according to
 * the application's auto-registration policy.
 */
export function SdkworkIamH5AuthOAuthContactBindingScreen({
  challenge,
  controller,
  onBack,
  onResolved,
}: {
  challenge: SdkworkIamH5OAuthContactChallenge;
  controller: SdkworkIamH5AuthController;
  onBack?: () => void;
  onResolved: (result: SdkworkIamH5LoginResult) => void;
}) {
  const messages = useSdkworkIamH5AuthMessages();
  const isEmail = challenge.channel === "email";
  const channelLabel = isEmail ? messages.oauth.contactBindingEmail : messages.oauth.contactBindingPhone;
  const [target, setTarget] = useState("");
  const [code, setCode] = useState("");
  const [countdown, setCountdown] = useState(0);
  const [error, setError] = useState<string | undefined>();
  const [sending, setSending] = useState(false);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (countdown <= 0) {
      return undefined;
    }
    const timer = setInterval(() => setCountdown((value) => Math.max(0, value - 1)), 1000);
    return () => clearInterval(timer);
  }, [countdown]);

  const sendCode = useCallback(async () => {
    if (!target.trim()) {
      setError(template(messages.oauth.contactBindingMissingTarget, channelLabel));
      return;
    }
    setSending(true);
    setError(undefined);
    try {
      const result = await controller.requestOAuthContactBindingCode({
        channel: challenge.channel,
        continuationToken: challenge.continuationToken,
        target: target.trim(),
      });
      if (result?.devCode) {
        setCode(String(result.devCode));
      }
      setCountdown(CODE_COUNTDOWN_SECONDS);
      setError(messages.oauth.contactBindingCodeSent);
    } catch (sendError) {
      setError(bindingErrorMessage(sendError, messages, messages.oauth.contactBindingFailed));
    } finally {
      setSending(false);
    }
  }, [challenge.channel, challenge.continuationToken, channelLabel, controller, messages, target]);

  const submit = useCallback(async () => {
    if (!target.trim()) {
      setError(template(messages.oauth.contactBindingMissingTarget, channelLabel));
      return;
    }
    if (!code.trim()) {
      setError(messages.oauth.contactBindingMissingCode);
      return;
    }
    setSubmitting(true);
    setError(undefined);
    try {
      const result = await controller.completeOAuthContactBinding({
        channel: challenge.channel,
        code: code.trim(),
        continuationToken: challenge.continuationToken,
        target: target.trim(),
      });
      onResolved(result);
    } catch (submitError) {
      setError(bindingErrorMessage(submitError, messages, messages.oauth.contactBindingFailed));
    } finally {
      setSubmitting(false);
    }
  }, [challenge.channel, challenge.continuationToken, channelLabel, code, controller, messages, onResolved, target]);

  return (
    <section className="mx-auto flex w-full max-w-md flex-col gap-5 p-4">
      <header className="space-y-2 text-center">
        <h1 className="text-lg font-semibold">{messages.oauth.contactBindingTitle}</h1>
        <p className="text-sm text-zinc-600">
          {template(messages.oauth.contactBindingDescription, channelLabel)}
        </p>
      </header>

      {challenge.maskedPhone || challenge.maskedEmail ? (
        <p className="rounded-lg bg-zinc-100 px-3 py-2 text-sm text-zinc-700">
          {isEmail ? challenge.maskedEmail : challenge.maskedPhone}
        </p>
      ) : null}

      <label className="space-y-1 text-sm">
        <span className="text-zinc-700">{channelLabel}</span>
        <input
          autoComplete={isEmail ? "email" : "tel"}
          className="h-12 w-full rounded-lg border border-zinc-300 px-3 text-base outline-none focus:border-[var(--iam-h5-auth-green, #07c160)]"
          inputMode={isEmail ? "email" : "tel"}
          onChange={(event) => setTarget(event.target.value)}
          placeholder={template(messages.oauth.contactBindingTargetPlaceholder, channelLabel)}
          type={isEmail ? "email" : "tel"}
          value={target}
        />
      </label>

      <label className="space-y-1 text-sm">
        <span className="text-zinc-700">{messages.oauth.contactBindingCodePlaceholder}</span>
        <div className="flex gap-2">
          <input
            autoComplete="one-time-code"
            className="h-12 min-w-0 flex-1 rounded-lg border border-zinc-300 px-3 text-base outline-none focus:border-[var(--iam-h5-auth-green, #07c160)]"
            inputMode="numeric"
            onChange={(event) => setCode(event.target.value)}
            placeholder={messages.oauth.contactBindingCodePlaceholder}
            value={code}
          />
          <button
            className="h-12 shrink-0 rounded-lg border border-[var(--iam-h5-auth-green, #07c160)] px-3 text-sm font-medium text-[var(--iam-h5-auth-green, #07c160)] disabled:opacity-50"
            disabled={sending || countdown > 0}
            onClick={() => void sendCode()}
            type="button"
          >
            {countdown > 0
              ? `${messages.oauth.contactBindingResendCode} (${countdown})`
              : messages.oauth.contactBindingSendCode}
          </button>
        </div>
      </label>

      {error ? (
        <p aria-live="polite" className="text-sm text-red-600">
          {error}
        </p>
      ) : null}

      <button
        className="h-12 w-full rounded-lg bg-[var(--iam-h5-auth-green, #07c160)] text-[17px] font-medium text-white transition-all active:scale-[0.98] disabled:opacity-50"
        disabled={submitting}
        onClick={() => void submit()}
        type="button"
      >
        {submitting ? messages.toasts.loggingIn : messages.oauth.contactBindingSubmit}
      </button>

      {onBack ? (
        <button
          className="text-sm text-zinc-500 underline-offset-2 hover:underline"
          onClick={onBack}
          type="button"
        >
          {messages.oauth.contactBindingBack}
        </button>
      ) : null}
    </section>
  );
}

function template(value: string, channel: string): string {
  return value.replaceAll("{channel}", channel);
}

function bindingErrorMessage(
  error: unknown,
  messages: ReturnType<typeof useSdkworkIamH5AuthMessages>,
  fallback: string,
): string {
  const message = error instanceof Error ? error.message.trim() : "";
  const normalized = message.toLowerCase();
  if (normalized.includes("already bound")) {
    return messages.oauth.bindingErrorContactBound;
  }
  if (
    normalized.includes("verification code")
    && (normalized.includes("invalid")
      || normalized.includes("required")
      || normalized.includes("expired"))
  ) {
    return messages.oauth.bindingErrorCodeInvalid;
  }
  if (normalized.includes("not configured") || normalized.includes("unavailable")) {
    return messages.oauth.bindingErrorVerificationUnavailable;
  }
  return message || fallback;
}
