import { useCallback, useEffect, useMemo, useState } from "react";
import { Globe, HelpCircle, MessageCircle, QrCode, RefreshCw, ShieldCheck } from "lucide-react";
import {
  Button,
  Drawer,
  DrawerBody,
  DrawerContent,
  DrawerDescription,
  DrawerFooter,
  DrawerHeader,
  DrawerTitle,
  Modal,
  ModalBody,
  ModalContent,
  ModalDescription,
  ModalHeader,
  ModalTitle,
  StatusBadge,
  StatusNotice,
  Switch,
} from "@sdkwork/ui-pc-react";

import type {
  SdkworkIamOauthScanLoginPreview,
  SdkworkIamOauthScanLoginSettings,
} from "../types/oauth-admin-types";
import type {
  SdkworkIamOauthAdminPageProps,
  SdkworkIamOauthPagePermissions,
} from "../types/oauth-admin-types";
import { useSdkworkIamOauthAdminMessages } from "../i18n";
import {
  OauthOfficialAccountScanLoginSection,
  OauthScanLoginPreviewContent,
  OauthUrlScanLoginSection,
  type OauthScanLoginNoticeHandler,
  type OauthScanLoginPreviewHandler,
} from "../components/oauth-scan-login-sections";
import { OauthAdminField, OauthAdminSelectField, OauthResourceDrawer } from "../components/oauth-admin-ui";

type ScanLoginModeKind =
  | "official_account"
  | "official_account_oauth"
  | "url"
  | "app"
  | "deeplink"
  | "mini_program_code"
  | "mini_program_url"
  | "provider";

function scanLoginKindFromQrMode(qrMode?: string, mode?: string): ScanLoginModeKind {
  const value = qrMode?.trim() ?? "";
  if (value.startsWith("provider:") || mode === "provider") {
    return "provider";
  }
  if (
    value === "official_account"
    || value === "official_account_oauth"
    || value === "url"
    || value === "app"
    || value === "deeplink"
    || value === "mini_program_code"
    || value === "mini_program_url"
  ) {
    return value;
  }
  if (mode && mode !== "provider") {
    return mode as ScanLoginModeKind;
  }
  return "official_account";
}

/**
 * Scan login configuration surface.
 *
 * A tenant-level master switch turns the whole QR surface on or off. The
 * operator then picks the login mode with a radio choice (official-account
 * service accounts / H5 URL / third-party provider); selecting a mode saves
 * it as the only enabled mode and renders that mode's configuration form.
 * Service accounts can be added right here in a drawer (no navigation to the
 * official-accounts page), and exactly one account powers scan login at a
 * time. Turning the master switch off preserves every mode and account entry
 * while the IAM login/register pages stop rendering QR codes. The selected
 * mode is read back from the backend on every load.
 */
export function SdkworkIamOauthScanLoginSettingsPage({
  accountPermissions,
  controller,
  permissions,
}: SdkworkIamOauthAdminPageProps & {
  /**
   * Scan-login mutations (REQ-2026-0107): `create` maps to
   * `iam.oauth.scanLoginPreviews.create` (QR previews), `update` to
   * `iam.oauth.scanLoginSettings.update` (mode selection, URL origin). Every
   * member defaults to true.
   */
  permissions?: SdkworkIamOauthPagePermissions;
  /**
   * The embedded add-official-account flow creates a resource account, which
   * answers to `iam.oauth.resourceAccounts.create` — a different family from
   * the scan-login codes above. Defaults to true.
   */
  accountPermissions?: SdkworkIamOauthPagePermissions;
}) {
  const canCreate = permissions?.create ?? true;
  const canUpdate = permissions?.update ?? true;
  const messages = useSdkworkIamOauthAdminMessages();
  const copy = messages.scanLogin;
  const [settings, setSettings] = useState<SdkworkIamOauthScanLoginSettings | undefined>();
  const [providerCatalog, setProviderCatalog] = useState<unknown[]>([]);
  const [activeMode, setActiveMode] = useState<ScanLoginModeKind>("official_account");
  const [providerCode, setProviderCode] = useState("");
  const [addDrawerOpen, setAddDrawerOpen] = useState(false);
  const [addDraft, setAddDraft] = useState({ displayName: "", appId: "", appSecret: "", originalId: "" });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | undefined>();
  const [notice, setNotice] = useState<string | undefined>();
  const [preview, setPreview] = useState<SdkworkIamOauthScanLoginPreview | undefined>();
  const [previewHint, setPreviewHint] = useState<string>("");
  const [helpOpen, setHelpOpen] = useState(false);
  const [accountPickerKind, setAccountPickerKind] = useState<"official" | "mini" | null>(null);

  const loadProviderCatalog = useCallback(() => {
    // The provider catalog is static for this screen; changing scan-login
    // modes, QR defaults, or official accounts never changes it, so reloading
    // it on every page refresh is wasted traffic.
    void controller.load(["providerCatalog"])
      .then((snapshot) => setProviderCatalog(snapshot.providerCatalog))
      .catch(() => setProviderCatalog([]));
  }, [controller]);

  const load = useCallback(() => {
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    void controller.loadScanLoginSettings()
      .then((nextSettings) => {
        setSettings(nextSettings);
      })
      .catch((loadError) => {
        setError(loadError instanceof Error ? loadError.message : copy.common.error);
      })
      .finally(() => setBusy(false));
  }, [controller, copy.common.error]);

  useEffect(() => {
    loadProviderCatalog();
  }, [loadProviderCatalog]);

  useEffect(() => {
    load();
  }, [load]);

  // The active mode is read back from the backend on every load: the pinned
  // defaultQrMode wins when it matches an enabled registry mode, otherwise
  // the first enabled mode; official-account scan login is the fallback.
  useEffect(() => {
    if (!settings) {
      return;
    }
    const preferred = settings.defaultQrMode;
    if (preferred !== "auto" && settings.modes.some((mode) => mode.enabled && mode.qrMode === preferred)) {
      const matched = settings.modes.find((mode) => mode.enabled && mode.qrMode === preferred);
      setActiveMode(scanLoginKindFromQrMode(preferred, matched?.mode));
      return;
    }
    const firstEnabled = settings.modes.find((mode) => mode.enabled);
    if (firstEnabled?.mode === "provider") {
      setActiveMode("provider");
      setProviderCode(firstEnabled.providerCode ?? "");
    } else {
      setActiveMode(scanLoginKindFromQrMode(firstEnabled?.qrMode, firstEnabled?.mode));
    }
  }, [settings]);

  const providerOptions = useMemo(() => providerCatalog
    .map((item) => {
      const record = item as Record<string, unknown>;
      return {
        code: String(record.providerCode ?? ""),
        name: String(record.displayName ?? "") || String(record.providerCode ?? ""),
      };
    })
    .filter((option) => Boolean(option.code))
    .sort((left, right) => left.code.localeCompare(right.code)), [providerCatalog]);
  const activeEntry = settings?.modes.find((mode) => (
    activeMode === "provider"
      ? mode.mode === "provider" && mode.providerCode === providerCode
      : mode.mode === activeMode
  ));

  const modeIcon = (mode: ScanLoginModeKind) => {
    if (mode === "official_account") {
      return <MessageCircle aria-hidden="true" className="h-5 w-5" />;
    }
    if (mode === "url") {
      return <Globe aria-hidden="true" className="h-5 w-5" />;
    }
    if (mode === "mini_program_code" || mode === "mini_program_url") {
      return <QrCode aria-hidden="true" className="h-5 w-5" />;
    }
    if (mode === "deeplink") {
      return <Globe aria-hidden="true" className="h-5 w-5" />;
    }
    return <ShieldCheck aria-hidden="true" className="h-5 w-5" />;
  };

  const modeLabel = (mode: ScanLoginModeKind): string => {
    if (mode === "official_account") {
      return copy.modes.addKindOfficialAccount;
    }
    if (mode === "url") {
      return copy.modes.addKindUrl;
    }
    if (mode === "app") {
      return copy.modes.addKindApp;
    }
    if (mode === "deeplink") {
      return copy.modes.addKindDeeplink;
    }
    if (mode === "official_account_oauth") {
      return copy.modes.addKindOfficialAccountOauth;
    }
    if (mode === "mini_program_code") {
      return copy.modes.addKindMiniProgramCode;
    }
    if (mode === "mini_program_url") {
      return copy.modes.addKindMiniProgramUrl;
    }
    return copy.modes.addKindProvider;
  };

  const modeDescription = (mode: ScanLoginModeKind): string => {
    if (mode === "official_account") {
      return copy.modeCardDescriptions.officialAccount;
    }
    if (mode === "url") {
      return copy.modeCardDescriptions.url;
    }
    if (mode === "app") {
      return copy.modeCardDescriptions.app;
    }
    if (mode === "deeplink") {
      return copy.modeCardDescriptions.deeplink;
    }
    if (mode === "official_account_oauth") {
      return copy.modeCardDescriptions.officialAccountOauth;
    }
    if (mode === "mini_program_code") {
      return copy.modeCardDescriptions.miniProgramCode;
    }
    if (mode === "mini_program_url") {
      return copy.modeCardDescriptions.miniProgramUrl;
    }
    return copy.modeCardDescriptions.provider;
  };

  // Selecting a mode saves it as the only enabled scan-login mode; the
  // provider mode is saved once a provider is picked.
  const saveMode = (
    kind: ScanLoginModeKind,
    provider?: string,
    overrides: Record<string, unknown> = {},
  ) => {
    const qrMode = kind === "provider" ? `provider:${provider ?? ""}` : kind;
    const existing = settings?.modes.find((mode) => (
      kind === "provider"
        ? mode.mode === "provider" && mode.providerCode === (provider ?? "")
        : mode.mode === kind
    ));
    const entry = kind === "provider"
      ? {
        ...existing,
        enabled: true,
        mode: "provider",
        providerCode: provider ?? "",
        qrMode,
        sortOrder: existing?.sortOrder ?? 10,
        ...overrides,
      }
      : {
        ...existing,
        enabled: true,
        mode: kind,
        qrMode,
        sortOrder: existing?.sortOrder ?? 10,
        ...overrides,
      };
    setBusy(true);
    const remaining = (settings?.modes ?? []).filter((mode) => (
      kind === "provider"
        ? !(mode.mode === "provider" && mode.providerCode === (provider ?? ""))
        : mode.mode !== kind
    ));
    void controller.updateScanLoginSettings({ modes: [...remaining, entry] })
      .then((updated) => {
        setSettings(updated);
        setError(undefined);
        setNotice(copy.common.saveSuccess);
      })
      .catch((saveError) => {
        setError(saveError instanceof Error ? saveError.message : copy.common.error);
      })
      .finally(() => setBusy(false));
  };

  const removeMode = (kind: ScanLoginModeKind, provider?: string) => {
    const remaining = (settings?.modes ?? []).filter((mode) => (
      kind === "provider"
        ? !(mode.mode === "provider" && mode.providerCode === (provider ?? ""))
        : mode.mode !== kind
    ));
    setBusy(true);
    void controller.updateScanLoginSettings({ modes: remaining })
      .then((updated) => {
        setSettings(updated);
        setError(undefined);
        setNotice(copy.common.saveSuccess);
      })
      .catch((saveError) => {
        setError(saveError instanceof Error ? saveError.message : copy.common.error);
      })
      .finally(() => setBusy(false));
  };

  const selectMode = (mode: ScanLoginModeKind) => {
    setActiveMode(mode);
    if (mode !== "provider") {
      saveMode(mode);
    }
  };

  // The master switch saves on its own: turning scan login off must not clear
  // the mode registry, so re-enabling restores the operator's last setup.
  const toggleEnabled = (enabled: boolean) => {
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    void controller.updateScanLoginSettings({ enabled })
      .then((updated) => {
        setSettings(updated);
        setNotice(copy.common.saveSuccess);
      })
      .catch((saveError) => {
        setError(saveError instanceof Error ? saveError.message : copy.common.error);
      })
      .finally(() => setBusy(false));
  };

  const saveDefaultMode = (defaultQrMode: string) => {
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    void controller.updateScanLoginSettings({ defaultQrMode })
      .then((updated) => {
        setSettings(updated);
        setNotice(copy.common.saveSuccess);
      })
      .catch((saveError) => {
        setError(saveError instanceof Error ? saveError.message : copy.common.error);
      })
      .finally(() => setBusy(false));
  };

  const saveProviderMode = () => {
    if (!providerCode.trim()) {
      return;
    }
    saveMode("provider", providerCode.trim());
  };

  const handlePreview: OauthScanLoginPreviewHandler = useCallback((nextPreview, hint) => {
    setPreview(nextPreview);
    setPreviewHint(hint);
  }, []);

  const handleNotice: OauthScanLoginNoticeHandler = useCallback((message) => {
    setNotice(message);
  }, []);

  const generateProviderPreview = () => {
    if (!providerCode.trim()) {
      return;
    }
    setBusy(true);
    void controller.generateScanLoginPreview(`provider:${providerCode.trim()}`)
      .then((nextPreview) => handlePreview(nextPreview, copy.preview.urlHint))
      .catch((generateError: unknown) => {
        setError(generateError instanceof Error ? generateError.message : copy.common.error);
      })
      .finally(() => setBusy(false));
  };

  const generateActiveModePreview = () => {
    setBusy(true);
    void controller.generateScanLoginPreview(activeMode, activeEntry?.accountId)
      .then((nextPreview) => handlePreview(nextPreview, copy.modeCardDescriptions[
        activeMode === "deeplink"
          ? "deeplink"
          : activeMode === "app"
            ? "app"
            : activeMode === "official_account_oauth"
              ? "officialAccountOauth"
              : activeMode === "mini_program_code"
                ? "miniProgramCode"
                : "miniProgramUrl"
      ]))
      .catch((generateError: unknown) => {
        setError(generateError instanceof Error ? generateError.message : copy.common.error);
      })
      .finally(() => setBusy(false));
  };

  const canSubmitAdd = Boolean(
    addDraft.displayName.trim() && addDraft.appId.trim() && addDraft.appSecret.trim(),
  );

  const saveAddAccount = () => {
    if (!canSubmitAdd) {
      return;
    }
    setBusy(true);
    void controller.createAccountSetup("official_account", {
      accountType: "service",
      appId: addDraft.appId.trim(),
      appSecret: addDraft.appSecret.trim(),
      displayName: addDraft.displayName.trim(),
      enabled: true,
      originalId: addDraft.originalId.trim(),
      redirectUri: "",
    })
      .then(() => {
        setAddDrawerOpen(false);
        setAddDraft({ displayName: "", appId: "", appSecret: "", originalId: "" });
        setError(undefined);
        setNotice(copy.accounts.addSuccess);
        load();
      })
      .catch((addError: unknown) => {
        setError(addError instanceof Error ? addError.message : copy.common.error);
      })
      .finally(() => setBusy(false));
  };

  const modeRadios: ScanLoginModeKind[] = [
    "url",
    "app",
    "deeplink",
    "official_account",
    "official_account_oauth",
    "mini_program_code",
    "mini_program_url",
    "provider",
  ];

  return (
    <div className="flex h-full min-h-0 flex-col gap-6 overflow-y-auto">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold text-[var(--sdk-color-text-primary)]">{copy.title}</h2>
        <div className="flex items-center gap-1">
          <Button onClick={() => setHelpOpen(true)} size="sm" type="button" variant="ghost">
            <HelpCircle aria-hidden="true" className="h-4 w-4" />
            {copy.help.title}
          </Button>
          <Button disabled={busy} onClick={load} size="sm" type="button" variant="outline">
            <RefreshCw aria-hidden="true" className="h-4 w-4" />
            {copy.common.refresh}
          </Button>
        </div>
      </div>
      {error ? <StatusNotice tone="danger">{error}</StatusNotice> : null}
      {notice ? <StatusNotice tone="success">{notice}</StatusNotice> : null}
      {busy && !settings ? (
        <StatusNotice tone="default">{copy.common.loading}</StatusNotice>
      ) : null}
      {settings ? (
        <>
          <div className="flex flex-wrap items-start justify-between gap-3 rounded-lg border border-[var(--sdk-color-border-default)] p-4">
            <div className="min-w-0 space-y-1">
              <p className="text-sm font-medium text-[var(--sdk-color-text-primary)]">
                {copy.masterSwitch.label}
              </p>
              <p className="text-xs text-[var(--sdk-color-text-muted)]">
                {settings.enabled ? copy.masterSwitch.enabledHint : copy.masterSwitch.disabledHint}
              </p>
            </div>
            <label
              className="flex shrink-0 items-center gap-2 text-sm text-[var(--sdk-color-text-secondary)]"
              htmlFor="oauth-scan-login-enabled"
            >
              <Switch
                aria-label={copy.masterSwitch.label}
                checked={settings.enabled}
                disabled={busy || !canUpdate}
                id="oauth-scan-login-enabled"
                onCheckedChange={toggleEnabled}
              />
              {settings.enabled ? copy.masterSwitch.on : copy.masterSwitch.off}
            </label>
          </div>
          {!settings.enabled ? (
            <StatusNotice tone="default">{copy.masterSwitch.disabledNotice}</StatusNotice>
          ) : null}
          <OauthAdminSelectField
            disabled={busy || !canUpdate}
            label={copy.currentModeLabel}
            onChange={saveDefaultMode}
            options={[
              { label: "auto", value: "auto" },
              ...settings.modes
                .filter((mode) => mode.enabled)
                .map((mode) => ({
                  label: mode.displayName || mode.qrMode,
                  value: mode.qrMode,
                })),
            ]}
            value={settings.defaultQrMode}
          />
          <fieldset
            className="min-w-0 space-y-6 disabled:opacity-60"
            disabled={busy || !canUpdate || !settings.enabled}
          >
            <div className="space-y-2">
              <span className="text-sm font-medium text-[var(--sdk-color-text-secondary)]">
                {copy.currentModeLabel}
              </span>
              <div className="space-y-2">
                {modeRadios.map((mode) => {
                  const selected = mode === activeMode;
                  return (
                    <label
                      className={`flex items-start gap-3 rounded-lg border p-3 transition-colors ${
                        selected
                          ? "border-[var(--sdk-color-brand-primary)] bg-[var(--sdk-color-brand-primary-soft)]"
                          : "border-[var(--sdk-color-border-default)] hover:border-[var(--sdk-color-border-strong)]"
                      }`}
                      key={mode}
                    >
                      <input
                        checked={selected}
                        className="mt-1 h-4 w-4 accent-[var(--sdk-color-brand-primary)]"
                        disabled={busy || !canUpdate || !settings.enabled}
                        name="oauth-scan-login-mode"
                        onChange={() => selectMode(mode)}
                        type="radio"
                      />
                      <span
                        className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-full ${
                          selected
                            ? "bg-[var(--sdk-color-brand-primary)] text-white"
                            : "bg-[var(--sdk-color-surface-panel-muted)] text-[var(--sdk-color-text-secondary)]"
                        }`}
                      >
                        {modeIcon(mode)}
                      </span>
                      <span className="min-w-0 flex-1 space-y-1">
                        <span className="flex flex-wrap items-center gap-2">
                          <span className="text-sm font-medium text-[var(--sdk-color-text-primary)]">
                            {modeLabel(mode)}
                          </span>
                          {settings.enabled && selected ? (
                            <StatusBadge label={copy.currentActiveBadge} showIcon status="enabled" />
                          ) : null}
                        </span>
                        <span className="block text-xs text-[var(--sdk-color-text-muted)]">
                          {modeDescription(mode)}
                        </span>
                      </span>
                    </label>
                  );
                })}
              </div>
              {activeEntry ? (
                <Button
                  disabled={busy || !canUpdate || !settings.enabled}
                  onClick={() => removeMode(activeMode, activeMode === "provider" ? providerCode : undefined)}
                  size="sm"
                  type="button"
                  variant="outline"
                >
                  {copy.modes.disable}
                </Button>
              ) : null}
            </div>

            {activeMode === "official_account" ? (
              <OauthOfficialAccountScanLoginSection
                accounts={settings.officialAccounts}
                busy={busy}
                canAddAccount={accountPermissions?.create ?? true}
                canCreate={canCreate}
                canUpdate={canUpdate}
                controller={controller}
                onAddAccount={() => setAddDrawerOpen(true)}
                onChanged={() => {
                  setError(undefined);
                  load();
                }}
                onError={setError}
                onPreview={handlePreview}
              />
            ) : null}
            {activeMode === "url" ? (
              <OauthUrlScanLoginSection
                busy={busy}
                canCreate={canCreate}
                canUpdate={canUpdate}
                controller={controller}
                onChanged={(updated) => {
                  setError(undefined);
                  setSettings(updated);
                }}
                onError={setError}
                onNotice={handleNotice}
                onPreview={handlePreview}
                settings={settings}
              />
            ) : null}
            {activeMode === "provider" ? (
              <div className="flex flex-col gap-3 rounded-lg border border-[var(--sdk-color-border-default)] p-4">
                <div className="flex flex-wrap items-end gap-3">
                  <div className="w-72">
                    <OauthAdminSelectField
                      disabled={busy || !canUpdate}
                      label={copy.providerSelectLabel}
                      onChange={(value) => {
                        setProviderCode(value);
                        if (value) {
                          saveMode("provider", value);
                        }
                      }}
                      options={[
                        { label: copy.providerSelectPlaceholder, value: "" },
                        ...providerOptions.map((option) => ({
                          label: `${option.name} (${option.code})`,
                          value: option.code,
                        })),
                      ]}
                      value={providerCode}
                    />
                  </div>
                  <Button
                    disabled={busy || !canCreate || !providerCode.trim()}
                    loading={busy}
                    onClick={generateProviderPreview}
                    size="sm"
                    type="button"
                  >
                    <QrCode aria-hidden="true" className="h-4 w-4" />
                    {copy.accounts.generateLabel}
                  </Button>
                </div>
                <p className="text-xs text-[var(--sdk-color-text-muted)]">{copy.providerModeHint}</p>
              </div>
            ) : null}
            {activeMode === "app" ? (
              <div className="flex flex-col gap-3 rounded-lg border border-[var(--sdk-color-border-default)] p-4">
                <OauthAdminField
                  disabled={busy || !canUpdate}
                  label={copy.modeConfiguration.appSchemeLabel}
                  onChange={(value) => saveMode("app", undefined, {
                    appScheme: value.trim() || undefined,
                  })}
                  placeholder={copy.modeConfiguration.appSchemePlaceholder}
                  value={activeEntry?.appScheme ?? ""}
                />
                <p className="text-xs text-[var(--sdk-color-text-muted)]">
                  {copy.modeCardDescriptions.app}
                </p>
              </div>
            ) : null}
            {activeMode === "deeplink" ? (
              <div className="rounded-lg border border-[var(--sdk-color-border-default)] p-4">
                <p className="text-xs text-[var(--sdk-color-text-muted)]">
                  {copy.modeCardDescriptions.deeplink}
                </p>
              </div>
            ) : null}
            {activeMode === "official_account_oauth" ? (
              <div className="flex flex-col gap-3 rounded-lg border border-[var(--sdk-color-border-default)] p-4">
                <div className="flex flex-wrap items-center gap-3">
                  <Button
                    disabled={busy || !canUpdate}
                    onClick={() => setAccountPickerKind("official")}
                    size="sm"
                    type="button"
                    variant="outline"
                  >
                    {copy.modeConfiguration.chooseAccount}
                  </Button>
                  <span className="text-sm text-[var(--sdk-color-text-secondary)]">
                    {settings.officialAccounts.find((account) => account.accountId === activeEntry?.accountId)?.displayName
                      || activeEntry?.accountId
                      || copy.modeConfiguration.accountPlaceholder}
                  </span>
                </div>
                <OauthAdminSelectField
                  disabled={busy || !canUpdate}
                  label={copy.modeConfiguration.oauthScopeLabel}
                  onChange={(value) => saveMode("official_account_oauth", undefined, {
                    oauthScope: value,
                  })}
                  options={[
                    { label: copy.modeConfiguration.oauthScopeBase, value: "base" },
                    { label: copy.modeConfiguration.oauthScopeUserinfo, value: "userinfo" },
                  ]}
                  value={activeEntry?.oauthScope || "userinfo"}
                />
                <p className="text-xs text-[var(--sdk-color-text-muted)]">
                  {copy.modeConfiguration.officialAccountOauthHint}
                </p>
              </div>
            ) : null}
            {(activeMode === "mini_program_code" || activeMode === "mini_program_url") ? (
              <div className="flex flex-col gap-3 rounded-lg border border-[var(--sdk-color-border-default)] p-4">
                <div className="flex flex-wrap items-center gap-3">
                  <Button
                    disabled={busy || !canUpdate}
                    onClick={() => setAccountPickerKind("mini")}
                    size="sm"
                    type="button"
                    variant="outline"
                  >
                    {copy.modeConfiguration.chooseAccount}
                  </Button>
                  <span className="text-sm text-[var(--sdk-color-text-secondary)]">
                    {settings.miniPrograms.find((account) => account.accountId === activeEntry?.accountId)?.displayName
                      || activeEntry?.accountId
                      || copy.modeConfiguration.accountPlaceholder}
                  </span>
                </div>
                <OauthAdminField
                  disabled={busy || !canUpdate}
                  label={copy.modeConfiguration.pagePathLabel}
                  onChange={(value) => saveMode(activeMode, undefined, {
                    pagePath: value.trim() || undefined,
                  })}
                  placeholder={copy.modeConfiguration.pagePathPlaceholder}
                  value={activeEntry?.pagePath ?? "pages/login/index"}
                />
                <OauthAdminSelectField
                  disabled={busy || !canUpdate}
                  label={copy.modeConfiguration.envVersionLabel}
                  onChange={(value) => saveMode(activeMode, undefined, {
                    envVersion: value,
                  })}
                  options={[
                    { label: "release", value: "release" },
                    { label: "trial", value: "trial" },
                    { label: "develop", value: "develop" },
                  ]}
                  value={activeEntry?.envVersion || "release"}
                />
                <p className="text-xs text-[var(--sdk-color-text-muted)]">
                  {copy.modeConfiguration.miniProgramHint}
                </p>
              </div>
            ) : null}
            {(activeMode === "app"
              || activeMode === "deeplink"
              || activeMode === "official_account_oauth"
              || activeMode === "mini_program_code"
              || activeMode === "mini_program_url") ? (
              <div>
                <Button
                  disabled={busy || !canCreate}
                  loading={busy}
                  onClick={generateActiveModePreview}
                  size="sm"
                  type="button"
                >
                  <QrCode aria-hidden="true" className="h-4 w-4" />
                  {copy.accounts.generateLabel}
                </Button>
              </div>
            ) : null}
          </fieldset>
        </>
      ) : null}

      <OauthResourceDrawer
        confirmDisabled={busy || !canSubmitAdd}
        confirmLabel={copy.accounts.addServiceAccount}
        confirmLoading={busy}
        description={copy.accounts.addDescription}
        onConfirm={saveAddAccount}
        onOpenChange={(open) => {
          if (!open && !busy) {
            setAddDrawerOpen(false);
          }
        }}
        open={addDrawerOpen}
        triggerLabel={copy.accounts.addServiceAccount}
      >
        <OauthAdminField
          label={copy.quickSetupOfficialAccountFields.displayName}
          onChange={(displayName) => setAddDraft((current) => ({ ...current, displayName }))}
          placeholder={copy.quickSetupOfficialAccountFields.displayNamePlaceholder}
          value={addDraft.displayName}
        />
        <OauthAdminField
          label={copy.quickSetupOfficialAccountFields.appId}
          onChange={(appId) => setAddDraft((current) => ({ ...current, appId }))}
          placeholder={copy.quickSetupOfficialAccountFields.appIdPlaceholder}
          value={addDraft.appId}
        />
        <OauthAdminField
          label={copy.quickSetupOfficialAccountFields.appSecret}
          onChange={(appSecret) => setAddDraft((current) => ({ ...current, appSecret }))}
          placeholder={copy.quickSetupOfficialAccountFields.appSecretPlaceholder}
          type="password"
          value={addDraft.appSecret}
        />
        <OauthAdminField
          label={copy.quickSetupOriginalIdLabel}
          onChange={(originalId) => setAddDraft((current) => ({ ...current, originalId }))}
          placeholder={copy.quickSetupOriginalIdPlaceholder}
          value={addDraft.originalId}
        />
      </OauthResourceDrawer>

      <Modal open={accountPickerKind !== null} onOpenChange={(open) => {
        if (!open) {
          setAccountPickerKind(null);
        }
      }}>
        <ModalContent size="md">
          <ModalHeader>
            <ModalTitle>{copy.modeConfiguration.accountModalTitle}</ModalTitle>
            <ModalDescription>{copy.modeConfiguration.accountModalDescription}</ModalDescription>
          </ModalHeader>
          <ModalBody className="space-y-2">
            {(accountPickerKind === "official" ? settings?.officialAccounts ?? [] : settings?.miniPrograms ?? [])
              .map((account) => (
                <button
                  className="flex w-full items-center justify-between gap-3 rounded-lg border border-[var(--sdk-color-border-default)] px-3 py-2 text-left text-sm hover:border-[var(--sdk-color-border-strong)]"
                  key={account.accountId}
                  onClick={() => {
                    saveMode(activeMode, undefined, { accountId: account.accountId });
                    setAccountPickerKind(null);
                  }}
                  type="button"
                >
                  <span className="min-w-0">
                    <span className="block truncate font-medium text-[var(--sdk-color-text-primary)]">
                      {account.displayName}
                    </span>
                    {account.appId ? (
                      <code className="block truncate text-xs text-[var(--sdk-color-text-muted)]">
                        {account.appId}
                      </code>
                    ) : null}
                  </span>
                  {!account.enabled ? (
                    <StatusBadge label={copy.accounts.stopLogin} showIcon status="disabled" />
                  ) : null}
                </button>
              ))}
            {(accountPickerKind === "official" ? settings?.officialAccounts ?? [] : settings?.miniPrograms ?? []).length === 0 ? (
              <StatusNotice tone="default">{copy.accounts.emptyLabel}</StatusNotice>
            ) : null}
          </ModalBody>
        </ModalContent>
      </Modal>

      <Drawer
        open={Boolean(preview)}
        onOpenChange={(open) => {
          if (!open) {
            setPreview(undefined);
          }
        }}
      >
        <DrawerContent size="md">
          <DrawerHeader>
            <DrawerTitle>{copy.preview.title}</DrawerTitle>
            {previewHint ? <DrawerDescription>{previewHint}</DrawerDescription> : null}
          </DrawerHeader>
          <DrawerBody>
            {preview ? <OauthScanLoginPreviewContent busy={busy} preview={preview} /> : null}
          </DrawerBody>
        </DrawerContent>
      </Drawer>
      <Modal open={helpOpen} onOpenChange={setHelpOpen}>
        <ModalContent size="md">
          <ModalHeader>
            <ModalTitle>{copy.help.title}</ModalTitle>
            <ModalDescription>{copy.help.description}</ModalDescription>
          </ModalHeader>
          <ModalBody className="space-y-4">
            <section className="space-y-1">
              <h3 className="text-sm font-semibold text-[var(--sdk-color-text-primary)]">{copy.accounts.title}</h3>
              <p className="text-sm text-[var(--sdk-color-text-secondary)]">{copy.accounts.enableHint}</p>
              <p className="text-sm text-[var(--sdk-color-text-secondary)]">{copy.accounts.webhookCallbackHint}</p>
            </section>
            <section className="space-y-1">
              <h3 className="text-sm font-semibold text-[var(--sdk-color-text-primary)]">{copy.url.title}</h3>
              <p className="text-sm text-[var(--sdk-color-text-secondary)]">{copy.url.titleHint}</p>
              <p className="text-sm text-[var(--sdk-color-text-secondary)]">{copy.url.h5LoginOriginHint}</p>
            </section>
          </ModalBody>
        </ModalContent>
      </Modal>
    </div>
  );
}
