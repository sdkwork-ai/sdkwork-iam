import { useState } from "react";

import {
  SdkworkAuthLoginBindingRequiredError,
  SdkworkAuthOrganizationSelectionRequiredError,
  type SdkworkAuthLoginBindingChallenge,
  type SdkworkAuthOrganizationSelectionChallenge,
  type SdkworkAuthService,
  type SdkworkAuthSession,
} from "../../auth-service.ts";
import { useSdkworkAuthIntl } from "../../auth-intl.tsx";
import {
  SDKWORK_AUTH_INPUT_CLASS_NAME,
  SDKWORK_AUTH_OUTLINE_BUTTON_CLASS_NAME,
  SDKWORK_AUTH_PRIMARY_BUTTON_CLASS_NAME,
} from "./form-control-styles.ts";
import { useSdkworkActionCooldown } from "./useActionCooldown.ts";

export interface SdkworkAuthLoginBindingPanelProps {
  challenge: SdkworkAuthLoginBindingChallenge;
  service: SdkworkAuthService;
  /** Builds the provider callback URI for the OAuth binding round trip. */
  oauthRedirectUri: (provider: string) => string;
  onAuthenticated: (session: SdkworkAuthSession) => void | Promise<void>;
  onBindingRequired: (challenge: SdkworkAuthLoginBindingChallenge) => void;
  onOrganizationSelection: (
    challenge: SdkworkAuthOrganizationSelectionChallenge,
  ) => void;
  onCancel?: () => void;
}

function providerForChannel(channel: string): string | undefined {
  if (channel === "wechat") {
    return "wechat";
  }
  return channel.startsWith("oauth:") ? channel.slice("oauth:".length) : undefined;
}

function channelTitle(
  channel: string,
  copy: ReturnType<typeof useSdkworkAuthIntl>["copy"],
): string {
  if (channel === "phone") {
    return copy.common.phoneLabel;
  }
  if (channel === "email") {
    return copy.common.emailLabel;
  }
  if (channel === "wechat") {
    return copy.loginBinding.wechatLabel;
  }
  return channel.startsWith("oauth:") ? channel.slice("oauth:".length) : channel;
}

/**
 * Inline completion surface for the `LOGIN_BINDING_REQUIRED` challenge.
 *
 * The person has already proven their credential. This panel only completes
 * the remaining ownership-proof steps and then hands control back to the page,
 * which handles a resulting session, another binding challenge, or the
 * organization-selection step exactly like a normal login.
 */
export function SdkworkAuthLoginBindingPanel({
  challenge,
  service,
  oauthRedirectUri,
  onAuthenticated,
  onBindingRequired,
  onOrganizationSelection,
  onCancel,
}: SdkworkAuthLoginBindingPanelProps) {
  const { copy } = useSdkworkAuthIntl();
  const channels = challenge.missingChannels.length > 0
    ? challenge.missingChannels
    : challenge.requiredChannels;
  const [activeChannel, setActiveChannel] = useState(channels[0] ?? "");
  const [targets, setTargets] = useState<Record<string, string>>({});
  const [codes, setCodes] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | undefined>();
  const [errorMessage, setErrorMessage] = useState<string | undefined>();
  const cooldown = useSdkworkActionCooldown(60);
  const active = channels.includes(activeChannel) ? activeChannel : channels[0] ?? "";
  const provider = providerForChannel(active);

  const handleFailure = (error: unknown) => {
    if (error instanceof SdkworkAuthLoginBindingRequiredError) {
      onBindingRequired(error.challenge);
      return;
    }
    if (error instanceof SdkworkAuthOrganizationSelectionRequiredError) {
      onOrganizationSelection(error.challenge);
      return;
    }
    const message = error instanceof Error ? error.message : "";
    const normalized = message.toLowerCase();
    if (normalized.includes("already bound")) {
      setErrorMessage(copy.bindingError.contactBound);
      return;
    }
    if (
      normalized.includes("verification code")
      && (normalized.includes("invalid") || normalized.includes("required") || normalized.includes("expired"))
    ) {
      setErrorMessage(copy.bindingError.codeInvalid);
      return;
    }
    if (normalized.includes("not configured") || normalized.includes("unavailable")) {
      setErrorMessage(copy.bindingError.verificationUnavailable);
      return;
    }
    setErrorMessage(message || copy.common.requestFailed);
  };

  const sendCode = async () => {
    if (active !== "phone" && active !== "email") {
      return;
    }
    const target = (targets[active] ?? "").trim();
    if (!target || !service.requestLoginBindingCode) {
      setErrorMessage(copy.loginBinding.unsupported);
      return;
    }
    setBusy(true);
    setErrorMessage(undefined);
    try {
      const result = await service.requestLoginBindingCode({
        continuationToken: challenge.continuationToken,
        channel: active,
        target,
      });
      if (result.devCode) {
        setCodes((current) => ({ ...current, [active]: String(result.devCode) }));
      }
      setStatusMessage(copy.loginBinding.codeSent);
      cooldown.startCooldown();
    } catch (error) {
      handleFailure(error);
    } finally {
      setBusy(false);
    }
  };

  const submitContact = async () => {
    if (active !== "phone" && active !== "email") {
      return;
    }
    const target = (targets[active] ?? "").trim();
    const verificationCode = (codes[active] ?? "").trim();
    if (!target || !verificationCode || !service.completeLoginBinding) {
      setErrorMessage(
        !service.completeLoginBinding
          ? copy.loginBinding.unsupported
          : copy.common.requestFailed,
      );
      return;
    }
    setBusy(true);
    setErrorMessage(undefined);
    try {
      const session = await service.completeLoginBinding({
        continuationToken: challenge.continuationToken,
        channel: active,
        target,
        verificationCode,
      });
      await onAuthenticated(session);
    } catch (error) {
      handleFailure(error);
    } finally {
      setBusy(false);
    }
  };

  const startOAuth = async () => {
    if (!provider || !service.startLoginBindingOAuth) {
      setErrorMessage(copy.loginBinding.unsupported);
      return;
    }
    setBusy(true);
    setErrorMessage(undefined);
    try {
      const authorizationUrl = await service.startLoginBindingOAuth({
        continuationToken: challenge.continuationToken,
        provider,
        redirectUri: oauthRedirectUri(provider),
      });
      window.location.assign(authorizationUrl);
    } catch (error) {
      handleFailure(error);
      setBusy(false);
    }
  };

  return (
    <section aria-live="polite" className="space-y-5">
      <div className="space-y-1">
        <h2 className="text-lg font-semibold">{copy.loginBinding.title}</h2>
        <p className="text-sm text-zinc-600 dark:text-zinc-300">
          {copy.loginBinding.description}
        </p>
        <p className="text-xs font-medium uppercase tracking-wide text-zinc-500">
          {challenge.phase === "register"
            ? copy.loginBinding.phaseRegister
            : copy.loginBinding.phaseLogin}
        </p>
      </div>

      <div className="flex flex-wrap gap-2">
        {channels.map((channel) => (
          <button
            className={
              channel === active
                ? SDKWORK_AUTH_PRIMARY_BUTTON_CLASS_NAME
                : SDKWORK_AUTH_OUTLINE_BUTTON_CLASS_NAME
            }
            key={channel}
            onClick={() => {
              setActiveChannel(channel);
              setErrorMessage(undefined);
              setStatusMessage(undefined);
            }}
            type="button"
          >
            {channelTitle(channel, copy)}
          </button>
        ))}
      </div>

      {active === "phone" || active === "email" ? (
        <div className="space-y-3">
          <label className="block space-y-1">
            <span className="text-sm font-medium">{channelTitle(active, copy)}</span>
            <input
              autoComplete={active === "phone" ? "tel" : "email"}
              className={SDKWORK_AUTH_INPUT_CLASS_NAME}
              onChange={(event) =>
                setTargets((current) => ({
                  ...current,
                  [active]: event.target.value,
                }))}
              placeholder={
                active === "phone"
                  ? copy.common.phonePlaceholder
                  : copy.common.emailPlaceholder
              }
              type={active === "phone" ? "tel" : "email"}
              value={targets[active] ?? ""}
            />
          </label>
          <label className="block space-y-1">
            <span className="text-sm font-medium">
              {copy.common.verificationCodeLabel}
            </span>
            <input
              autoComplete="one-time-code"
              className={SDKWORK_AUTH_INPUT_CLASS_NAME}
              onChange={(event) =>
                setCodes((current) => ({
                  ...current,
                  [active]: event.target.value,
                }))}
              placeholder={copy.common.verificationCodePlaceholder}
              value={codes[active] ?? ""}
            />
          </label>
          <div className="flex flex-wrap gap-2">
            <button
              className={SDKWORK_AUTH_OUTLINE_BUTTON_CLASS_NAME}
              disabled={busy || cooldown.isCoolingDown}
              onClick={() => void sendCode()}
              type="button"
            >
              {cooldown.isCoolingDown
                ? `${copy.common.resendCode} (${cooldown.remainingSeconds})`
                : copy.common.sendCode}
            </button>
            <button
              className={SDKWORK_AUTH_PRIMARY_BUTTON_CLASS_NAME}
              disabled={busy}
              onClick={() => void submitContact()}
              type="button"
            >
              {copy.loginBinding.submit}
            </button>
          </div>
        </div>
      ) : provider ? (
        <div className="space-y-3">
          <p className="text-sm text-zinc-600 dark:text-zinc-300">
            {active === "wechat"
              ? copy.loginBinding.wechatDescription
              : `${channelTitle(active, copy)}: ${copy.loginBinding.wechatDescription}`}
          </p>
          <button
            className={SDKWORK_AUTH_PRIMARY_BUTTON_CLASS_NAME}
            disabled={busy}
            onClick={() => void startOAuth()}
            type="button"
          >
            {active === "wechat"
              ? copy.loginBinding.wechatAction
              : copy.common.sendCode}
          </button>
        </div>
      ) : (
        <p className="text-sm text-red-600" role="alert">
          {copy.loginBinding.unsupported}
        </p>
      )}

      {statusMessage ? (
        <p className="text-sm text-emerald-700 dark:text-emerald-400" role="status">
          {statusMessage}
        </p>
      ) : null}
      {errorMessage ? (
        <p className="text-sm text-red-600" role="alert">
          {errorMessage}
        </p>
      ) : null}

      {onCancel ? (
        <button
          className="text-sm font-medium text-zinc-600 underline-offset-4 hover:underline dark:text-zinc-300"
          disabled={busy}
          onClick={onCancel}
          type="button"
        >
          {copy.organizationSelection.cancel}
        </button>
      ) : null}
    </section>
  );
}
