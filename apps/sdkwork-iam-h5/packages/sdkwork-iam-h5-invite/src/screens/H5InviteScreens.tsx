/**
 * The mobile invite center and its landing page.
 *
 * Two screens share the invite core:
 *
 * * {@link SdkworkIamH5InviteScreen} is the signed-in centre: code, share sheet,
 *   roster, rewards.
 * * {@link SdkworkIamH5InviteEntryScreen} is the landing page a share link opens,
 *   which prefills the code from the URL and claims it for the signed-in visitor.
 *
 * Neither reads `window` directly: the host passes the URL in, which keeps the
 * screens renderable in a test and inside a Capacitor WebView whose origin differs
 * from the browser's.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import {
  createSdkworkIamInviteController,
  formatSdkworkIamInviteMessage,
  inviteRejectMessageKey,
  readSdkworkIamInviteChannelFromUrl,
  sdkworkIamInviteZhCnMessages,
  type SdkworkIamInviteController,
  type SdkworkIamInviteGateway,
  type SdkworkIamInviteMessageKey,
  type SdkworkIamInviteRejectReason,
  type SdkworkIamInviteViewState,
} from '@sdkwork/iam-invite-core';

/** Props shared by both H5 invite screens. */
export interface SdkworkIamH5InviteScreenProps {
  /** Invite gateway supplied by the host. */
  readonly gateway: SdkworkIamInviteGateway;
  /** Absolute invitation landing-page URL the share link points at. */
  readonly inviteLandingUrl: string;
  /** Optional campaign attribution appended to the share link. */
  readonly campaign?: string;
  /** Copy overrides; missing keys fall back to the zh-CN defaults. */
  readonly messages?: Readonly<Partial<Record<SdkworkIamInviteMessageKey, string>>>;
  /**
   * Opens the platform share sheet.
   *
   * A phone's share sheet is the real distribution channel; the clipboard is the
   * fallback. The host decides, because only it knows whether the page runs in a
   * WebView with a native bridge.
   */
  readonly share?: (payload: { readonly url: string; readonly title: string }) => Promise<boolean>;
  /** Clipboard fallback. Defaults to `navigator.clipboard`. */
  readonly copyText?: (text: string) => Promise<void>;
}

async function defaultCopyText(text: string): Promise<void> {
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(text);
    return;
  }
  throw new Error('clipboard is unavailable');
}

function useInviteState(
  gateway: SdkworkIamInviteGateway,
  inviteLandingUrl: string,
  channel: ReturnType<typeof readSdkworkIamInviteChannelFromUrl>,
  campaign: string | undefined,
): {
  readonly controller: SdkworkIamInviteController;
  readonly state: SdkworkIamInviteViewState;
  readonly reload: () => void;
} {
  const controller = useMemo(
    () =>
      createSdkworkIamInviteController({
        gateway,
        options: { inviteLandingUrl, channel, campaign },
      }),
    [gateway, inviteLandingUrl, channel, campaign],
  );
  const [state, setState] = useState<SdkworkIamInviteViewState>(() => controller.getState());
  const [nonce, setNonce] = useState(0);
  const abortRef = useRef<AbortController | null>(null);

  useEffect(() => {
    abortRef.current?.abort();
    const abort = new AbortController();
    abortRef.current = abort;
    let active = true;
    controller
      .load(abort.signal)
      .then((next) => {
        if (active) {
          setState(next);
        }
      })
      .catch(() => {
        if (active) {
          setState(controller.getState());
        }
      });
    return () => {
      active = false;
      abort.abort();
    };
  }, [controller, nonce]);

  const reload = useCallback(() => setNonce((value) => value + 1), []);
  return { controller, state, reload };
}

/** The signed-in mobile invite centre. */
export function SdkworkIamH5InviteScreen({
  gateway,
  inviteLandingUrl,
  campaign,
  messages,
  share,
  copyText = defaultCopyText,
}: SdkworkIamH5InviteScreenProps) {
  const { state } = useInviteState(gateway, inviteLandingUrl, 'h5', campaign);
  const [copied, setCopied] = useState(false);

  const t = useCallback(
    (key: SdkworkIamInviteMessageKey, values?: Record<string, string | number>) =>
      formatSdkworkIamInviteMessage(key, messages ?? {}, values),
    [messages],
  );

  useEffect(() => {
    if (!copied) {
      return undefined;
    }
    const timer = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);

  const doShare = useCallback(async () => {
    if (state.shareUrl === null) {
      return;
    }
    const shared = share === undefined
      ? false
      : await share({ url: state.shareUrl, title: t('invite.title') }).catch(() => false);
    if (!shared) {
      setCopied(await copyText(state.shareUrl).then(() => true).catch(() => false));
      return;
    }
    setCopied(true);
  }, [copyText, share, state.shareUrl, t]);

  if (state.stage === 'loading') {
    return (
      <div role="status" aria-live="polite" data-sdkwork-iam-invite="loading">
        {t('invite.loading')}
      </div>
    );
  }
  if (state.stage === 'disabled' || state.stage === 'restricted') {
    return (
      <div data-sdkwork-iam-invite={state.stage}>
        <h1>{t(`invite.${state.stage}.title`)}</h1>
        <p>{t(`invite.${state.stage}.body`)}</p>
      </div>
    );
  }
  if (state.stage === 'error') {
    return (
      <div role="alert" data-sdkwork-iam-invite="error">
        {t(inviteRejectMessageKey(state.error ?? 'invite_unavailable'))}
      </div>
    );
  }

  return (
    <div data-sdkwork-iam-invite="ready">
      <h1>{t('invite.title')}</h1>
      <p>{t('invite.subtitle')}</p>
      {state.displayCode === null ? null : (
        <p data-sdkwork-iam-invite-code-value>{state.displayCode}</p>
      )}
      <p>
        {state.remainingUses === null
          ? t('invite.code.remaining.unlimited')
          : t('invite.code.remaining', { count: state.remainingUses })}
      </p>
      <button type="button" onClick={() => void doShare()}>
        {copied ? t('invite.share.copied') : t('invite.share.copyLink')}
      </button>
      <dl>
        <div>
          <dt>{t('invite.stats.invited')}</dt>
          <dd>{state.statistics?.invitedCount ?? 0}</dd>
        </div>
        <div>
          <dt>{t('invite.stats.rewards')}</dt>
          <dd>{state.statistics?.grantCount ?? 0}</dd>
        </div>
      </dl>
      <h2>{t('invite.records.title')}</h2>
      {state.records.length === 0 ? (
        <p>{t('invite.records.empty')}</p>
      ) : (
        <ul>
          {state.records.map((record) => (
            <li key={record.bindingId}>{record.boundAt}</li>
          ))}
        </ul>
      )}
      <h2>{t('invite.rewards.title')}</h2>
      {state.rewards.length === 0 ? (
        <p>{t('invite.rewards.empty')}</p>
      ) : (
        <ul>
          {state.rewards.map((reward) => (
            <li key={reward.grantId}>
              {reward.rewardType} {reward.amount}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Props for the landing page opened from a share link. */
export interface SdkworkIamH5InviteEntryScreenProps extends SdkworkIamH5InviteScreenProps {
  /** Full URL the landing page was opened with (host reads `location.href`). */
  readonly landingUrl: string;
  /** Called after a successful claim, so the host can route to onboarding. */
  readonly onClaimed?: () => void;
}

/**
 * The invite landing page.
 *
 * The code comes from the URL, never from a hidden field the visitor could edit,
 * and it is claimed only when the visitor is signed in — the host gates the route,
 * because the App API binds to the authenticated caller.
 */
export function SdkworkIamH5InviteEntryScreen({
  gateway,
  inviteLandingUrl,
  landingUrl,
  campaign,
  messages,
  onClaimed,
}: SdkworkIamH5InviteEntryScreenProps) {
  const channel = useMemo(() => readSdkworkIamInviteChannelFromUrl(landingUrl), [landingUrl]);
  const { controller } = useInviteState(gateway, inviteLandingUrl, channel, campaign);
  const [reason, setReason] = useState<SdkworkIamInviteRejectReason | null>(null);
  const [pending, setPending] = useState(false);
  const code = useMemo(() => controller.resolveLandingCode(landingUrl), [controller, landingUrl]);

  const t = useCallback(
    (key: SdkworkIamInviteMessageKey) => formatSdkworkIamInviteMessage(key, messages ?? {}),
    [messages],
  );

  const claim = useCallback(async () => {
    if (code === null) {
      setReason('invite_code_malformed');
      return;
    }
    setPending(true);
    setReason(null);
    try {
      await controller.claim(code);
      onClaimed?.();
    } catch (error) {
      const reason =
        error instanceof Error && 'reason' in error
          ? (error as { reason: SdkworkIamInviteRejectReason }).reason
          : 'invite_unavailable';
      setReason(reason);
    } finally {
      setPending(false);
    }
  }, [code, controller, onClaimed]);

  if (code === null) {
    return (
      <div role="alert" data-sdkwork-iam-invite="invalid-link">
        {t('invite.errors.invite_code_malformed')}
      </div>
    );
  }

  return (
    <div data-sdkwork-iam-invite="entry">
      <h1>{t('invite.entry.title')}</h1>
      <p>{t('invite.entry.body')}</p>
      <p data-sdkwork-iam-invite-code-value>{code}</p>
      {reason === null ? null : (
        <p role="alert">{t(inviteRejectMessageKey(reason))}</p>
      )}
      <button type="button" disabled={pending} onClick={() => void claim()}>
        {pending ? t('invite.enter.checking') : t('invite.enter.continue')}
      </button>
    </div>
  );
}
