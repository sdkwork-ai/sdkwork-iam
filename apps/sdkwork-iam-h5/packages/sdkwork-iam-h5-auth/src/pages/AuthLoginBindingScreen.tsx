import { useCallback, useEffect, useState } from "react";

import { useSdkworkIamH5AuthMessages } from "../i18n";
import type {
  SdkworkIamH5AuthController,
  SdkworkIamH5LoginBindingChallenge,
  SdkworkIamH5LoginResult,
} from "../types/auth-h5-types";

const CODE_COUNTDOWN_SECONDS = 60;

function channelLabel(
  channel: string,
  messages: ReturnType<typeof useSdkworkIamH5AuthMessages>,
): string {
  if (channel === "phone") {
    return messages.oauth.loginBindingPhone;
  }
  if (channel === "email") {
    return messages.oauth.loginBindingEmail;
  }
  if (channel === "wechat") {
    return messages.oauth.loginBindingWechat;
  }
  return channel.startsWith("oauth:") ? channel.slice("oauth:".length) : channel;
}

function providerForChannel(channel: string): string | undefined {
  if (channel === "wechat") {
    return "wechat";
  }
  return channel.startsWith("oauth:") ? channel.slice("oauth:".length) : undefined;
}

/**
 * Completes the required bindings of a `LOGIN_BINDING_REQUIRED` challenge.
 *
 * Phone and email are proven with a verification code; WeChat and any
 * `oauth:<provider>` channel are proven by an authorization round trip whose
 * OAuth state carries the same single-use continuation ticket.
 */
export function SdkworkIamH5AuthLoginBindingScreen({
  challenge,
  controller,
  oauthCallbackPath,
  onBack,
  onResolved,
}: {
  challenge: SdkworkIamH5LoginBindingChallenge;
  controller: SdkworkIamH5AuthController;
  oauthCallbackPath: string;
  onBack?: () => void;
  onResolved: (result: SdkworkIamH5LoginResult) => void;
}) {
  const messages = useSdkworkIamH5AuthMessages();
  const channels = challenge.missingChannels.length > 0
    ? challenge.missingChannels
    : challenge.requiredChannels;
  const [activeChannel, setActiveChannel] = useState(channels[0] ?? "");
  const active = channels.includes(activeChannel) ? activeChannel : channels[0] ?? "";
  const provider = providerForChannel(active);
  const isContact = active === "phone" || active === "email";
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

  const label = channelLabel(active, messages);

  const sendCode = useCallback(async () => {
    if (!isContact) {
      return;
    }
    if (!target.trim()) {
      setError(template(messages.oauth.loginBindingMissingTarget, label));
      return;
    }
    setSending(true);
    setError(undefined);
    try {
      const result = await controller.requestLoginBindingCode({
        channel: active === "email" ? "email" : "phone",
        continuationToken: challenge.continuationToken,
        target: target.trim(),
      });
      if (result.devCode) {
        setCode(String(result.devCode));
      }
      setCountdown(CODE_COUNTDOWN_SECONDS);
      setError(messages.oauth.loginBindingCodeSent);
    } catch (sendError) {
      setError(bindingErrorMessage(sendError, messages, messages.oauth.loginBindingFailed));
    } finally {
      setSending(false);
    }
  }, [active, challenge.continuationToken, controller, isContact, label, messages, target]);

  const submitContact = useCallback(async () => {
    if (!isContact) {
      return;
    }
    if (!target.trim()) {
      setError(template(messages.oauth.loginBindingMissingTarget, label));
      return;
    }
    if (!code.trim()) {
      setError(messages.oauth.loginBindingMissingCode);
      return;
    }
    setSubmitting(true);
    setError(undefined);
    try {
      const result = await controller.completeLoginBinding({
        channel: active === "email" ? "email" : "phone",
        continuationToken: challenge.continuationToken,
        target: target.trim(),
        verificationCode: code.trim(),
      });
      onResolved(result);
    } catch (submitError) {
      setError(bindingErrorMessage(submitError, messages, messages.oauth.loginBindingFailed));
    } finally {
      setSubmitting(false);
    }
  }, [active, challenge.continuationToken, code, controller, isContact, label, messages, onResolved, target]);

  const startOAuth = useCallback(async () => {
    if (!provider) {
      setError(messages.oauth.loginBindingUnsupported);
      return;
    }
    setSubmitting(true);
    setError(undefined);
    try {
      const redirectUri = `${window.location.origin}${oauthCallbackPath}`;
      const authUrl = await controller.startLoginBindingOAuth({
        continuationToken: challenge.continuationToken,
        provider,
        redirectUri,
      });
      window.location.assign(authUrl);
    } catch (oauthError) {
      setError(bindingErrorMessage(oauthError, messages, messages.oauth.loginBindingFailed));
      setSubmitting(false);
    }
  }, [challenge.continuationToken, controller, messages, oauthCallbackPath, provider]);

  return (
    <section className="mx-auto flex w-full max-w-md flex-col gap-5 p-4">
      <header className="space-y-2 text-center">
        <h1 className="text-lg font-semibold">{messages.oauth.loginBindingTitle}</h1>
        <p className="text-sm text-zinc-600">
          {messages.oauth.loginBindingDescription}
        </p>
      </header>

      <div className="flex flex-wrap gap-2">
        {channels.map((channel) => (
          <button
            className={
              channel === active
                ? "rounded-full bg-[var(--iam-h5-auth-green, #07c160)] px-3 py-1.5 text-sm font-medium text-white"
                : "rounded-full border border-zinc-300 px-3 py-1.5 text-sm text-zinc-700"
            }
            key={channel}
            onClick={() => {
              setActiveChannel(channel);
              setTarget("");
              setCode("");
              setError(undefined);
            }}
            type="button"
          >
            {channelLabel(channel, messages)}
          </button>
        ))}
      </div>

      {isContact ? (
        <>
          <label className="space-y-1 text-sm">
            <span className="text-zinc-700">{label}</span>
            <input
              autoComplete={active === "email" ? "email" : "tel"}
              className="h-12 w-full rounded-lg border border-zinc-300 px-3 text-base outline-none focus:border-[var(--iam-h5-auth-green, #07c160)]"
              inputMode={active === "email" ? "email" : "tel"}
              onChange={(event) => setTarget(event.target.value)}
              placeholder={template(messages.oauth.loginBindingMissingTarget, label)}
              type={active === "email" ? "email" : "tel"}
              value={target}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span className="text-zinc-700">{messages.common.codeLabel}</span>
            <div className="flex gap-2">
              <input
                autoComplete="one-time-code"
                className="h-12 min-w-0 flex-1 rounded-lg border border-zinc-300 px-3 text-base outline-none focus:border-[var(--iam-h5-auth-green, #07c160)]"
                inputMode="numeric"
                onChange={(event) => setCode(event.target.value)}
                placeholder={messages.common.codePlaceholder}
                value={code}
              />
              <button
                className="h-12 shrink-0 rounded-lg border border-[var(--iam-h5-auth-green, #07c160)] px-3 text-sm font-medium text-[var(--iam-h5-auth-green, #07c160)] disabled:opacity-50"
                disabled={sending || countdown > 0}
                onClick={() => void sendCode()}
                type="button"
              >
                {countdown > 0
                  ? `${messages.oauth.loginBindingResendCode} (${countdown})`
                  : messages.oauth.loginBindingSendCode}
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
            onClick={() => void submitContact()}
            type="button"
          >
            {submitting ? messages.toasts.loggingIn : messages.oauth.loginBindingSubmit}
          </button>
        </>
      ) : provider ? (
        <>
          <p className="text-sm text-zinc-600">
            {active === "wechat"
              ? messages.oauth.loginBindingWechatHint
              : template(messages.oauth.loginBindingOauthAction, provider)}
          </p>
          <button
            className="h-12 w-full rounded-lg bg-[var(--iam-h5-auth-green, #07c160)] text-[17px] font-medium text-white transition-all active:scale-[0.98] disabled:opacity-50"
            disabled={submitting}
            onClick={() => void startOAuth()}
            type="button"
          >
            {active === "wechat"
              ? messages.oauth.loginBindingWechatAction
              : template(messages.oauth.loginBindingOauthAction, provider)}
          </button>
          {error ? (
            <p aria-live="polite" className="text-sm text-red-600">
              {error}
            </p>
          ) : null}
        </>
      ) : (
        <p aria-live="polite" className="text-sm text-red-600">
          {messages.oauth.loginBindingUnsupported}
        </p>
      )}

      {onBack ? (
        <button
          className="text-sm text-zinc-500 underline-offset-2 hover:underline"
          onClick={onBack}
          type="button"
        >
          {messages.oauth.loginBindingBack}
        </button>
      ) : null}
    </section>
  );
}

function template(value: string, channel: string): string {
  return value.replaceAll("{channel}", channel).replaceAll("{provider}", channel);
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
