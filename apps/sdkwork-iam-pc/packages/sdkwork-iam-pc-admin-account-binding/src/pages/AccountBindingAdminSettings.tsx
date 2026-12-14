import { useEffect, useState } from "react";
import {
  Button,
  Input,
  Label,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  SettingsSection,
  StatusNotice,
  Switch,
} from "@sdkwork/ui-pc-react";

import { useSdkworkIamAccountBindingAdminMessages } from "../i18n";
import type {
  SdkworkIamAccountBindingSettingsProps,
  SdkworkIamContactBindingPolicy,
  SdkworkIamOauthBindingPolicy,
  SdkworkIamOauthLoginAccountAssociationPolicy,
  SdkworkIamOauthLoginPolicy,
} from "../types/account-binding-admin-types";

export function SdkworkIamAccountBindingSettings({
  controller,
  canUpdate = true,
}: SdkworkIamAccountBindingSettingsProps) {
  const messages = useSdkworkIamAccountBindingAdminMessages();
  const [draft, setDraft] = useState(controller.getState().policy);
  const [status, setStatus] = useState(controller.getState().status);
  const [error, setError] = useState<string | undefined>(controller.getState().lastError);

  useEffect(() => {
    void controller.load().then((policy) => {
      setDraft(policy);
      setStatus(controller.getState().status);
      setError(controller.getState().lastError);
    }).catch((loadError) => {
      setStatus(controller.getState().status);
      setError(toErrorMessage(loadError, messages.common.loadError));
    });
  }, [controller]);

  const updateContact = (patch: Partial<SdkworkIamContactBindingPolicy>) => {
    setDraft((current) => ({
      ...current,
      contactBinding: {
        ...current.contactBinding,
        ...patch,
      },
    }));
  };

  const updateOauthLogin = (patch: Partial<SdkworkIamOauthLoginPolicy>) => {
    setDraft((current) => ({
      ...current,
      oauthLogin: {
        ...current.oauthLogin,
        ...patch,
      },
    }));
  };

  const updateAccountAssociation = (
    patch: Partial<SdkworkIamOauthLoginAccountAssociationPolicy>,
  ) => {
    setDraft((current) => ({
      ...current,
      oauthLogin: {
        ...current.oauthLogin,
        accountAssociation: {
          ...current.oauthLogin.accountAssociation,
          ...patch,
        },
      },
    }));
  };

  const updateOauth = (patch: Partial<SdkworkIamOauthBindingPolicy>) => {
    setDraft((current) => ({
      ...current,
      oauthBinding: {
        ...current.oauthBinding,
        ...patch,
      },
    }));
  };

  const setLoginBindingRequired = (phase: string, channel: string, required: boolean) => {
    setDraft((current) => {
      const remaining = current.loginBinding.rules.filter(
        (rule) => !(rule.phase === phase && rule.channel === channel),
      );
      return {
        ...current,
        loginBinding: {
          rules: required ? [...remaining, { phase, channel }] : remaining,
        },
      };
    });
  };

  const isLoginBindingRequired = (phase: string, channel: string) =>
    draft.loginBinding.rules.some(
      (rule) => rule.phase === phase && rule.channel === channel,
    );

  const customOauthChannels = (phase: string) =>
    draft.loginBinding.rules
      .filter((rule) => rule.phase === phase && rule.channel.startsWith("oauth:"))
      .map((rule) => rule.channel.slice("oauth:".length))
      .join(", ");

  const setCustomOauthChannels = (phase: string, rawValue: string) => {
    const channels = Array.from(new Set(
      rawValue
        .split(/[\s,;]+/u)
        .map((value) => value.trim().toLowerCase().replace(/^oauth:/u, ""))
        .filter(Boolean),
    ));
    setDraft((current) => {
      const remaining = current.loginBinding.rules.filter(
        (rule) => !(rule.phase === phase && rule.channel.startsWith("oauth:")),
      );
      return {
        ...current,
        loginBinding: {
          rules: [
            ...remaining,
            ...channels.map((channel) => ({ phase, channel: `oauth:${channel}` })),
          ],
        },
      };
    });
  };

  const wechatBindingAvailable = draft.oauthLogin.enabled
    && draft.oauthLogin.wechatOfficialAccountEnabled
    && (
      draft.oauthLogin.allowedProviders.length === 0
      || draft.oauthLogin.allowedProviders.some((provider) =>
        ["wechat", "wechat_mini_program", "wechat_open"].includes(
          provider.trim().toLowerCase(),
        ))
    );
  const phoneBindingAvailable = draft.contactBinding.enabled && draft.contactBinding.phoneEnabled;
  const emailBindingAvailable = draft.contactBinding.enabled && draft.contactBinding.emailEnabled;

  return (
    <div className="space-y-6">
      <SettingsSection
        description={messages.contactBinding.description}
        title={messages.contactBinding.title}
      >
        {error ? <StatusNotice tone="danger">{error}</StatusNotice> : null}
        <div className="space-y-4">
          <PolicyToggle
            checked={draft.contactBinding.enabled}
            label={messages.contactBinding.enableContactBinding}
            onCheckedChange={(enabled) => updateContact({ enabled })}
          />
          <PolicyToggle
            checked={draft.contactBinding.emailEnabled}
            disabled={!draft.contactBinding.enabled}
            label={messages.contactBinding.allowEmailBinding}
            onCheckedChange={(emailEnabled) => updateContact({ emailEnabled })}
          />
          <PolicyToggle
            checked={draft.contactBinding.phoneEnabled}
            disabled={!draft.contactBinding.enabled}
            label={messages.contactBinding.allowPhoneBinding}
            onCheckedChange={(phoneEnabled) => updateContact({ phoneEnabled })}
          />
          <PolicyToggle
            checked={draft.contactBinding.emailChangeEnabled}
            disabled={!draft.contactBinding.enabled || !draft.contactBinding.emailEnabled}
            label={messages.contactBinding.allowEmailChange}
            onCheckedChange={(emailChangeEnabled) => updateContact({ emailChangeEnabled })}
          />
          <PolicyToggle
            checked={draft.contactBinding.phoneChangeEnabled}
            disabled={!draft.contactBinding.enabled || !draft.contactBinding.phoneEnabled}
            label={messages.contactBinding.allowPhoneChange}
            onCheckedChange={(phoneChangeEnabled) => updateContact({ phoneChangeEnabled })}
          />
          <PolicyToggle
            checked={draft.contactBinding.emailUnbindEnabled}
            disabled={!draft.contactBinding.enabled || !draft.contactBinding.emailEnabled}
            label={messages.contactBinding.allowEmailUnbind}
            onCheckedChange={(emailUnbindEnabled) => updateContact({ emailUnbindEnabled })}
          />
          <PolicyToggle
            checked={draft.contactBinding.phoneUnbindEnabled}
            disabled={!draft.contactBinding.enabled || !draft.contactBinding.phoneEnabled}
            label={messages.contactBinding.allowPhoneUnbind}
            onCheckedChange={(phoneUnbindEnabled) => updateContact({ phoneUnbindEnabled })}
          />
          <PolicyToggle
            checked={draft.contactBinding.requireVerification}
            disabled={!draft.contactBinding.enabled}
            label={messages.contactBinding.requireVerification}
            onCheckedChange={(requireVerification) => updateContact({ requireVerification })}
          />
        </div>
      </SettingsSection>

      <SettingsSection
        description={messages.loginBinding.description}
        title={messages.loginBinding.title}
      >
        {(["login", "register"] as const).map((phase) => (
          <div className="space-y-4" key={phase}>
            <div className="space-y-1">
              <Label>
                {phase === "login"
                  ? messages.loginBinding.loginTitle
                  : messages.loginBinding.registerTitle}
              </Label>
              <p className="text-sm text-[var(--sdk-color-text-secondary)]">
                {phase === "login"
                  ? messages.loginBinding.loginHint
                  : messages.loginBinding.registerHint}
              </p>
            </div>
            <PolicyToggle
              checked={isLoginBindingRequired(phase, "phone")}
              disabled={
                !isLoginBindingRequired(phase, "phone") && !phoneBindingAvailable
              }
              label={messages.loginBinding.phone}
              onCheckedChange={(checked) =>
                setLoginBindingRequired(phase, "phone", checked)}
            />
            <PolicyToggle
              checked={isLoginBindingRequired(phase, "email")}
              disabled={
                !isLoginBindingRequired(phase, "email") && !emailBindingAvailable
              }
              label={messages.loginBinding.email}
              onCheckedChange={(checked) =>
                setLoginBindingRequired(phase, "email", checked)}
            />
            <PolicyToggle
              checked={isLoginBindingRequired(phase, "wechat")}
              disabled={
                !isLoginBindingRequired(phase, "wechat") && !wechatBindingAvailable
              }
              label={messages.loginBinding.wechat}
              onCheckedChange={(checked) =>
                setLoginBindingRequired(phase, "wechat", checked)}
            />
            <div className="space-y-2">
              <Label htmlFor={`login-binding-custom-${phase}`}>
                {messages.loginBinding.customOauthLabel}
              </Label>
              <Input
                disabled={!draft.oauthLogin.enabled}
                id={`login-binding-custom-${phase}`}
                onChange={(event) =>
                  setCustomOauthChannels(phase, event.target.value)}
                placeholder={messages.loginBinding.customOauthPlaceholder}
                value={customOauthChannels(phase)}
              />
              <p className="text-xs text-[var(--sdk-color-text-secondary)]">
                {messages.loginBinding.customOauthHint}
              </p>
            </div>
          </div>
        ))}
      </SettingsSection>

      <SettingsSection
        description={messages.oauthLogin.description}
        title={messages.oauthLogin.title}
      >
        <div className="space-y-4">
          <PolicyToggle
            checked={draft.oauthLogin.enabled}
            label={messages.oauthLogin.enableOauthLogin}
            onCheckedChange={(enabled) => updateOauthLogin({ enabled })}
          />
          <PolicyToggle
            checked={draft.oauthLogin.wechatOfficialAccountEnabled}
            disabled={!draft.oauthLogin.enabled}
            label={messages.oauthLogin.enableWechatOfficialAccountLogin}
            onCheckedChange={(wechatOfficialAccountEnabled) =>
              updateOauthLogin({ wechatOfficialAccountEnabled })}
          />
          <PolicyToggle
            checked={draft.oauthLogin.autoRegistrationEnabled}
            disabled={!draft.oauthLogin.enabled}
            label={messages.oauthLogin.allowAutoRegistration}
            onCheckedChange={(autoRegistrationEnabled) => updateOauthLogin({ autoRegistrationEnabled })}
          />
          <div className="space-y-2">
            <Label htmlFor="oauth-login-providers">{messages.oauthLogin.allowedProvidersLabel}</Label>
            <Input
              disabled={!draft.oauthLogin.enabled}
              id="oauth-login-providers"
              onChange={(event) => updateOauthLogin({
                allowedProviders: event.target.value
                  .split(/[,\s;]+/)
                  .map((value) => value.trim())
                  .filter(Boolean),
              })}
              placeholder={messages.oauthLogin.allowedProvidersPlaceholder}
              value={draft.oauthLogin.allowedProviders.join(", ")}
            />
          </div>
        </div>
      </SettingsSection>

      <SettingsSection
        description={messages.oauthLogin.accountAssociation.description}
        title={messages.oauthLogin.accountAssociation.title}
      >
        <div className="space-y-4">
          <PolicyToggle
            checked={draft.oauthLogin.accountAssociation.enabled}
            disabled={!draft.oauthLogin.enabled}
            label={messages.oauthLogin.accountAssociation.enableAssociation}
            onCheckedChange={(enabled) => updateAccountAssociation({ enabled })}
          />
          <div className="space-y-2">
            <Label htmlFor="oauth-login-association-channel">
              {messages.oauthLogin.accountAssociation.channelLabel}
            </Label>
            <Select
              disabled={!draft.oauthLogin.enabled || !draft.oauthLogin.accountAssociation.enabled}
              onValueChange={(channel) => updateAccountAssociation({
                channel: channel === "email" ? "email" : "phone",
              })}
              value={draft.oauthLogin.accountAssociation.channel}
            >
              <SelectTrigger id="oauth-login-association-channel">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="phone">
                  {messages.oauthLogin.accountAssociation.channelPhone}
                </SelectItem>
                <SelectItem value="email">
                  {messages.oauthLogin.accountAssociation.channelEmail}
                </SelectItem>
              </SelectContent>
            </Select>
          </div>
          <PolicyToggle
            checked={draft.oauthLogin.accountAssociation.autoLinkVerifiedContact}
            disabled={
              !draft.oauthLogin.enabled || !draft.oauthLogin.accountAssociation.enabled
            }
            label={messages.oauthLogin.accountAssociation.autoLinkVerifiedContact}
            onCheckedChange={(autoLinkVerifiedContact) =>
              updateAccountAssociation({ autoLinkVerifiedContact })}
          />
          <PolicyToggle
            checked={draft.oauthLogin.accountAssociation.requireContactBinding}
            disabled={
              !draft.oauthLogin.enabled || !draft.oauthLogin.accountAssociation.enabled
            }
            label={messages.oauthLogin.accountAssociation.requireContactBinding}
            onCheckedChange={(requireContactBinding) =>
              updateAccountAssociation({ requireContactBinding })}
          />
        </div>
      </SettingsSection>

      <SettingsSection
        description={messages.oauthBinding.description}
        title={messages.oauthBinding.title}
      >
        <div className="space-y-4">
          <PolicyToggle
            checked={draft.oauthBinding.enabled}
            label={messages.oauthBinding.enableOauthBinding}
            onCheckedChange={(enabled) => updateOauth({ enabled })}
          />
          <PolicyToggle
            checked={draft.oauthBinding.selfServiceLinkEnabled}
            disabled={!draft.oauthBinding.enabled}
            label={messages.oauthBinding.allowSelfServiceLink}
            onCheckedChange={(selfServiceLinkEnabled) => updateOauth({ selfServiceLinkEnabled })}
          />
          <PolicyToggle
            checked={draft.oauthBinding.selfServiceUnlinkEnabled}
            disabled={!draft.oauthBinding.enabled}
            label={messages.oauthBinding.allowSelfServiceUnlink}
            onCheckedChange={(selfServiceUnlinkEnabled) => updateOauth({ selfServiceUnlinkEnabled })}
          />
          <div className="space-y-2">
            <Label htmlFor="allowed-providers">{messages.oauthBinding.allowedProvidersLabel}</Label>
            <Input
              disabled={!draft.oauthBinding.enabled}
              id="allowed-providers"
              onChange={(event) => updateOauth({
                allowedProviders: event.target.value
                  .split(/[,\s;]+/)
                  .map((value) => value.trim())
                  .filter(Boolean),
              })}
              placeholder={messages.oauthBinding.allowedProvidersPlaceholder}
              value={draft.oauthBinding.allowedProviders.join(", ")}
            />
          </div>
        </div>
      </SettingsSection>

      <Button
        disabled={!canUpdate || status === "loading" || status === "saving"}
        loading={status === "saving"}
        onClick={() => {
          void controller.save(draft).then((saved) => {
            setDraft(saved);
            setStatus(controller.getState().status);
            setError(controller.getState().lastError);
          }).catch((saveError) => {
            setStatus(controller.getState().status);
            setError(toErrorMessage(saveError, messages.common.saveError));
          });
        }}
        type="button"
      >
        {messages.common.savePolicy}
      </Button>
    </div>
  );
}

function PolicyToggle({
  checked,
  disabled,
  label,
  onCheckedChange,
}: {
  checked: boolean;
  disabled?: boolean;
  label: string;
  onCheckedChange(checked: boolean): void;
}) {
  return (
    <div className="flex items-center justify-between gap-4">
      <Label>{label}</Label>
      <Switch checked={checked} disabled={disabled} onCheckedChange={onCheckedChange} />
    </div>
  );
}

function toErrorMessage(error: unknown, fallback: string) {
  return error instanceof Error ? error.message : fallback;
}
