/**
 * Mini-program invite page bindings.
 *
 * A mini program has no React tree: a page declares `data`, mutates it, and calls
 * `setData`. These helpers keep that binding thin by delegating every decision to
 * the shared invite core and returning plain data the page can `setData` directly.
 */

import {
  createSdkworkIamInviteController,
  formatSdkworkIamInviteMessage,
  inviteRejectMessageKey,
  sdkworkIamInviteZhCnMessages,
  type SdkworkIamInviteController,
  type SdkworkIamInviteGateway,
  type SdkworkIamInviteMessageKey,
  type SdkworkIamInviteViewState,
} from '@sdkwork/iam-invite-core';

/** Data a mini-program page renders for the invite centre. */
export interface SdkworkIamMpInvitePageData {
  readonly stage: SdkworkIamInviteViewState['stage'];
  readonly title: string;
  readonly subtitle: string;
  readonly code: string;
  readonly remainingText: string;
  readonly shareButtonText: string;
  readonly invitedCount: number;
  readonly rewardCount: number;
  readonly records: readonly { readonly id: string; readonly boundAt: string }[];
  readonly rewards: readonly {
    readonly id: string;
    readonly label: string;
    readonly statusText: string;
  }[];
  readonly errorText: string;
}

/** The page-facing facade over one controller. */
export interface SdkworkIamMpInvitePage {
  /** Loads and returns the data to `setData`. */
  load(): Promise<SdkworkIamMpInvitePageData>;
  /** Current data without a request. */
  data(): SdkworkIamMpInvitePageData;
  /** The last loaded share path, for `onShareAppMessage`. */
  sharePath(): string | null;
}

function toPageData(
  state: SdkworkIamInviteViewState,
  sharePath: string | null,
  messages: Readonly<Partial<Record<SdkworkIamInviteMessageKey, string>>>,
): SdkworkIamMpInvitePageData {
  const t = (key: SdkworkIamInviteMessageKey, values?: Record<string, string | number>) =>
    formatSdkworkIamInviteMessage(key, messages ?? sdkworkIamInviteZhCnMessages, values);
  return {
    stage: state.stage,
    title:
      state.stage === 'disabled'
        ? t('invite.disabled.title')
        : state.stage === 'restricted'
          ? t('invite.restricted.title')
          : t('invite.title'),
    subtitle:
      state.stage === 'disabled'
        ? t('invite.disabled.body')
        : state.stage === 'restricted'
          ? t('invite.restricted.body')
          : t('invite.subtitle'),
    code: state.displayCode ?? '',
    remainingText:
      state.remainingUses === null
        ? t('invite.code.remaining.unlimited')
        : t('invite.code.remaining', { count: state.remainingUses }),
    shareButtonText: sharePath === null ? t('invite.share.copyLink') : t('invite.share.title'),
    invitedCount: state.statistics?.invitedCount ?? 0,
    rewardCount: state.statistics?.grantCount ?? 0,
    records: state.records.map((record) => ({
      id: record.bindingId,
      boundAt: record.boundAt,
    })),
    rewards: state.rewards.map((reward) => ({
      id: reward.grantId,
      label: `${reward.rewardType} ${reward.amount}`,
      statusText: t(`invite.rewards.status.${reward.status}`),
    })),
    errorText:
      state.error === null ? '' : t(inviteRejectMessageKey(state.error)),
  };
}

/** Builds the page facade for a mini-program invite page. */
export function createSdkworkIamMpInvitePage(input: {
  readonly gateway: SdkworkIamInviteGateway;
  readonly inviteLandingUrl: string;
  readonly campaign?: string;
  readonly messages?: Readonly<Partial<Record<SdkworkIamInviteMessageKey, string>>>;
}): SdkworkIamMpInvitePage {
  const controller: SdkworkIamInviteController = createSdkworkIamInviteController({
    gateway: input.gateway,
    options: {
      inviteLandingUrl: input.inviteLandingUrl,
      channel: 'mini_program',
      campaign: input.campaign,
    },
  });
  let sharePath: string | null = null;

  return {
    async load() {
      const state = await controller.load();
      sharePath = controller.shareLink();
      return toPageData(state, sharePath, input.messages ?? {});
    },
    data() {
      return toPageData(controller.getState(), sharePath, input.messages ?? {});
    },
    sharePath() {
      return sharePath;
    },
  };
}
