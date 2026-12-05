/**
 * The desktop invite center.
 *
 * A thin renderer over the shared controller: it holds the controller, asks it
 * for a view state, and renders it. Every rule — what a code looks like, when the
 * share link exists, which rejection the user reads — is the core's, so this file
 * contains layout and copy lookup only.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import {
  createSdkworkIamInviteController,
  formatSdkworkIamInviteMessage,
  inviteRejectMessageKey,
  sdkworkIamInviteZhCnMessages,
  type SdkworkIamInviteChannel,
  type SdkworkIamInviteController,
  type SdkworkIamInviteGateway,
  type SdkworkIamInviteMessageKey,
  type SdkworkIamInviteViewState,
} from '@sdkwork/iam-invite-core';

/** Props for {@link SdkworkIamPcInviteCenter}. */
export interface SdkworkIamPcInviteCenterProps {
  /** Invite gateway supplied by the host (see `createSdkworkIamPcInviteGateway`). */
  readonly gateway: SdkworkIamInviteGateway;
  /** Absolute invitation landing-page URL the share link points at. */
  readonly inviteLandingUrl: string;
  /** Entry channel recorded with a claim made from this surface. */
  readonly channel?: SdkworkIamInviteChannel;
  /** Optional campaign attribution appended to the share link. */
  readonly campaign?: string;
  /** Copy overrides; missing keys fall back to the zh-CN defaults. */
  readonly messages?: Readonly<Partial<Record<SdkworkIamInviteMessageKey, string>>>;
  /** Copies text to the clipboard. Defaults to `navigator.clipboard`. */
  readonly copyText?: (text: string) => Promise<void>;
}

/** Copy helper that works on an insecure origin too. */
async function defaultCopyText(text: string): Promise<void> {
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(text);
    return;
  }
  throw new Error('clipboard is unavailable');
}

function rewardStatusKey(status: string): SdkworkIamInviteMessageKey {
  switch (status) {
    case 'processing':
      return 'invite.rewards.status.processing';
    case 'settled':
      return 'invite.rewards.status.settled';
    case 'held':
      return 'invite.rewards.status.held';
    case 'failed':
      return 'invite.rewards.status.failed';
    case 'reversed':
      return 'invite.rewards.status.reversed';
    default:
      return 'invite.rewards.status.pending';
  }
}

/**
 * Renders the invite center.
 *
 * The controller is created once per gateway/landing-URL pair and disposed by
 * cancelling its in-flight requests on unmount, so navigating away cannot apply a
 * late state update to an unmounted tree.
 */
export function SdkworkIamPcInviteCenter({
  gateway,
  inviteLandingUrl,
  channel = 'pc',
  campaign,
  messages,
  copyText = defaultCopyText,
}: SdkworkIamPcInviteCenterProps) {
  const controller = useMemo<SdkworkIamInviteController>(
    () =>
      createSdkworkIamInviteController({
        gateway,
        options: { inviteLandingUrl, channel, campaign },
      }),
    [gateway, inviteLandingUrl, channel, campaign],
  );
  const [state, setState] = useState<SdkworkIamInviteViewState>(() => controller.getState());
  const [copied, setCopied] = useState<'code' | 'link' | null>(null);
  const abortRef = useRef<AbortController | null>(null);

  useEffect(() => {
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
  }, [controller]);

  useEffect(() => {
    if (copied === null) {
      return undefined;
    }
    const timer = setTimeout(() => setCopied(null), 2000);
    return () => clearTimeout(timer);
  }, [copied]);

  const t = useCallback(
    (key: SdkworkIamInviteMessageKey, values?: Record<string, string | number>) =>
      formatSdkworkIamInviteMessage(key, messages ?? {}, values),
    [messages],
  );

  const copy = useCallback(
    async (kind: 'code' | 'link', text: string) => {
      try {
        await copyText(text);
        setCopied(kind);
      } catch {
        setCopied(null);
      }
    },
    [copyText],
  );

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
        <h2>{t(`invite.${state.stage}.title`)}</h2>
        <p>{t(`invite.${state.stage}.body`)}</p>
      </div>
    );
  }

  if (state.stage === 'error' || state.error !== null) {
    return (
      <div role="alert" data-sdkwork-iam-invite="error">
        <p>{t(inviteRejectMessageKey(state.error ?? 'invite_unavailable'))}</p>
      </div>
    );
  }

  return (
    <div data-sdkwork-iam-invite="ready">
      <header>
        <h2>{t('invite.title')}</h2>
        <p>{t('invite.subtitle')}</p>
      </header>

      {state.displayCode === null ? null : (
        <section data-sdkwork-iam-invite-code>
          <h3>{t('invite.code.label')}</h3>
          <p data-sdkwork-iam-invite-code-value>{state.displayCode}</p>
          <p>
            {state.remainingUses === null
              ? t('invite.code.remaining.unlimited')
              : t('invite.code.remaining', { count: state.remainingUses })}
          </p>
          {state.expiresAt === null ? null : (
            <p>{t('invite.code.expires', { date: state.expiresAt })}</p>
          )}
          <button
            type="button"
            onClick={() => {
              if (state.canonicalCode !== null) {
                void copy('code', state.canonicalCode);
              }
            }}
          >
            {copied === 'code' ? t('invite.code.copied') : t('invite.code.copy')}
          </button>
        </section>
      )}

      {state.shareUrl === null ? null : (
        <section data-sdkwork-iam-invite-share>
          <h3>{t('invite.share.title')}</h3>
          <p>{t('invite.share.body')}</p>
          <input readOnly value={state.shareUrl} aria-label={t('invite.share.title')} />
          <button
            type="button"
            onClick={() => {
              void copy('link', state.shareUrl ?? '');
            }}
          >
            {copied === 'link' ? t('invite.share.copied') : t('invite.share.copyLink')}
          </button>
        </section>
      )}

      <section data-sdkwork-iam-invite-stats>
        <dl>
          <div>
            <dt>{t('invite.stats.invited')}</dt>
            <dd>{state.statistics?.invitedCount ?? 0}</dd>
          </div>
          <div>
            <dt>{t('invite.stats.rewards')}</dt>
            <dd>{state.statistics?.grantCount ?? 0}</dd>
          </div>
          <div>
            <dt>{t('invite.stats.settled')}</dt>
            <dd>{state.statistics?.settledGrantCount ?? 0}</dd>
          </div>
        </dl>
      </section>

      <section data-sdkwork-iam-invite-records>
        <h3>{t('invite.records.title')}</h3>
        {state.records.length === 0 ? (
          <p>{t('invite.records.empty')}</p>
        ) : (
          <ul>
            {state.records.map((record) => (
              <li key={record.bindingId}>
                <span>{record.inviteeUserId}</span>
                <span>{record.boundAt}</span>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section data-sdkwork-iam-invite-rewards>
        <h3>{t('invite.rewards.title')}</h3>
        {state.rewards.length === 0 ? (
          <p>{t('invite.rewards.empty')}</p>
        ) : (
          <ul>
            {state.rewards.map((reward) => (
              <li key={reward.grantId}>
                <span>{reward.rewardType}</span>
                <span>{reward.amount}</span>
                <span>{t(rewardStatusKey(reward.status))}</span>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
