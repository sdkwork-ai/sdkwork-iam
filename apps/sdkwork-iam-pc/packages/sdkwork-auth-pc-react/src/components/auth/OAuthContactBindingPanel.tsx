import { useState } from "react";

import {
  SdkworkAuthLoginBindingRequiredError,
  SdkworkAuthOAuthContactBindingRequiredError,
  SdkworkAuthOrganizationSelectionRequiredError,
  type SdkworkAuthLoginBindingChallenge,
  type SdkworkAuthOAuthContactChallenge,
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

export interface SdkworkAuthOAuthContactBindingPanelProps {
  challenge: SdkworkAuthOAuthContactChallenge;
  service: SdkworkAuthService;
  onAuthenticated: (session: SdkworkAuthSession) => void | Promise<void>;
  onBindingRequired?: (challenge: SdkworkAuthLoginBindingChallenge) => void;
  onOAuthContactChallenge?: (challenge: SdkworkAuthOAuthContactChallenge) => void;
  onOrganizationSelection?: (challenge: SdkworkAuthOrganizationSelectionChallenge) => void;
  onCancel?: () => void;
}

/**
 * Ownership-proof panel for an OAuth identity that has no linked IAM account.
 *
 * The server chooses the channel (`phone` or `email`) from the application's
 * binding policy and returns `OAUTH_*_BINDING_REQUIRED`. The person proves
 * control of that contact with a verification code; the completion call then
 * associates the provider identity and finishes the pending login or QR scan.
 */
export function SdkworkAuthOAuthContactBindingPanel({
  challenge,
  service,
  onAuthenticated,
  onBindingRequired,
  onOAuthContactChallenge,
  onOrganizationSelection,
  onCancel,
}: SdkworkAuthOAuthContactBindingPanelProps) {
  const { copy } = useSdkworkAuthIntl();
  const isEmail = challenge.channel === "email";
  const channelLabel = isEmail
    ? copy.oauthContactBinding.emailLabel
    : copy.oauthContactBinding.phoneLabel;
  const maskedContact = isEmail ? challenge.maskedEmail : challenge.maskedPhone;
  const [target, setTarget] = useState("");
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | undefined>();
  const [errorMessage, setErrorMessage] = useState<string | undefined>();
  const cooldown = useSdkworkActionCooldown(60);

  const handleFailure = (error: unknown) => {
    if (error instanceof SdkworkAuthLoginBindingRequiredError) {
      onBindingRequired?.(error.challenge);
      return;
    }
    if (error instanceof SdkworkAuthOAuthContactBindingRequiredError) {
      onOAuthContactChallenge?.(error.challenge);
      return;
    }
    if (error instanceof SdkworkAuthOrganizationSelectionRequiredError) {
      onOrganizationSelection?.(error.challenge);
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
    const normalizedTarget = target.trim();
    if (!normalizedTarget || !service.requestOAuthContactBindingCode) {
      setErrorMessage(copy.oauthContactBinding.unsupported);
      return;
    }
    setBusy(true);
    setErrorMessage(undefined);
    try {
      const result = await service.requestOAuthContactBindingCode({
        channel: challenge.channel,
        continuationToken: challenge.continuationToken,
        target: normalizedTarget,
      });
      if (result.devCode) {
        setCode(String(result.devCode));
      }
      setStatusMessage(copy.oauthContactBinding.codeSent);
      cooldown.startCooldown();
    } catch (error) {
      handleFailure(error);
    } finally {
      setBusy(false);
    }
  };

  const submit = async () => {
    const normalizedTarget = target.trim();
    if (!normalizedTarget || !code.trim() || !service.completeOAuthContactBinding) {
      setErrorMessage(
        !service.completeOAuthContactBinding
          ? copy.oauthContactBinding.unsupported
          : copy.common.requestFailed,
      );
      return;
    }
    setBusy(true);
    setErrorMessage(undefined);
    try {
      const session = await service.completeOAuthContactBinding({
        channel: challenge.channel,
        continuationToken: challenge.continuationToken,
        target: normalizedTarget,
        verificationCode: code.trim(),
      });
      await onAuthenticated(session);
    } catch (error) {
      handleFailure(error);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section aria-live="polite" className="space-y-5">
      <div className="space-y-1">
        <h2 className="text-lg font-semibold">{copy.oauthContactBinding.title}</h2>
        <p className="text-sm text-zinc-600 dark:text-zinc-300">
          {copy.oauthContactBinding.description}
        </p>
        {maskedContact ? (
          <p className="text-xs font-medium text-zinc-500">{maskedContact}</p>
        ) : null}
      </div>

      <label className="block space-y-1">
        <span className="text-sm font-medium">{channelLabel}</span>
        <input
          autoComplete={isEmail ? "email" : "tel"}
          className={SDKWORK_AUTH_INPUT_CLASS_NAME}
          inputMode={isEmail ? "email" : "tel"}
          onChange={(event) => setTarget(event.target.value)}
          placeholder={
            isEmail
              ? copy.common.emailPlaceholder
              : copy.common.phonePlaceholder
          }
          type={isEmail ? "email" : "tel"}
          value={target}
        />
      </label>
      <label className="block space-y-1">
        <span className="text-sm font-medium">
          {copy.common.verificationCodeLabel}
        </span>
        <input
          autoComplete="one-time-code"
          className={SDKWORK_AUTH_INPUT_CLASS_NAME}
          onChange={(event) => setCode(event.target.value)}
          placeholder={copy.common.verificationCodePlaceholder}
          value={code}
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
          onClick={() => void submit()}
          type="button"
        >
          {copy.oauthContactBinding.submit}
        </button>
      </div>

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
