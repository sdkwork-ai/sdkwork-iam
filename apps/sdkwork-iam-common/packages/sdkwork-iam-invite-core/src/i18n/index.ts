/**
 * Invite program copy.
 *
 * Message keys live here so every renderer resolves the same key to the same
 * sentence. A renderer supplies its own translation function; this module only
 * owns the key vocabulary and the zh-CN / en-US defaults.
 */

import type { SdkworkIamInviteRejectReason } from '../types/contracts.ts';

/** Every copy key the invite surfaces may render. */
export const SDKWORK_IAM_INVITE_MESSAGE_KEYS = [
  'invite.title',
  'invite.subtitle',
  'invite.loading',
  'invite.disabled.title',
  'invite.disabled.body',
  'invite.restricted.title',
  'invite.restricted.body',
  'invite.code.label',
  'invite.code.copy',
  'invite.code.copied',
  'invite.code.remaining.unlimited',
  'invite.code.remaining',
  'invite.code.expires',
  'invite.share.title',
  'invite.share.body',
  'invite.share.copyLink',
  'invite.share.copied',
  'invite.stats.invited',
  'invite.stats.rewards',
  'invite.stats.settled',
  'invite.records.title',
  'invite.records.empty',
  'invite.rewards.title',
  'invite.rewards.empty',
  'invite.rewards.status.pending',
  'invite.rewards.status.processing',
  'invite.rewards.status.settled',
  'invite.rewards.status.held',
  'invite.rewards.status.failed',
  'invite.rewards.status.reversed',
  'invite.entry.title',
  'invite.entry.body',
  'invite.enter.title',
  'invite.enter.body',
  'invite.enter.placeholder',
  'invite.enter.submit',
  'invite.enter.checking',
  'invite.enter.continue',
  'invite.errors.invite_code_required',
  'invite.errors.invite_code_malformed',
  'invite.errors.invite_code_not_found',
  'invite.errors.invite_code_inactive',
  'invite.errors.invite_self_invitation',
  'invite.errors.invite_already_bound',
  'invite.errors.invite_bound_to_another_inviter',
  'invite.errors.invite_campaign_not_active',
  'invite.errors.invite_issuer_not_allowed',
  'invite.errors.invite_issuer_code_limit_reached',
  'invite.errors.invite_usage_limit_reached',
  'invite.errors.invite_rate_limited',
  'invite.errors.invite_program_disabled',
  'invite.errors.invite_reward_rule_invalid',
  'invite.errors.invite_reward_dispatch_failed',
  'invite.errors.invite_feature_unavailable',
  'invite.errors.invite_unavailable',
] as const;

/** One copy key. */
export type SdkworkIamInviteMessageKey = (typeof SDKWORK_IAM_INVITE_MESSAGE_KEYS)[number];

/** Copy key for a rejection reason. */
export function inviteRejectMessageKey(
  reason: SdkworkIamInviteRejectReason,
): SdkworkIamInviteMessageKey {
  return `invite.errors.${reason}`;
}

const ZH_CN: Readonly<Record<SdkworkIamInviteMessageKey, string>> = {
  'invite.title': '邀请好友',
  'invite.subtitle': '分享你的专属邀请码，好友注册后即可成为你的邀请记录。',
  'invite.loading': '正在加载邀请信息…',
  'invite.disabled.title': '邀请功能未开启',
  'invite.disabled.body': '当前租户未启用邀请功能，如需使用请联系管理员。',
  'invite.restricted.title': '暂不可自建邀请码',
  'invite.restricted.body': '当前策略未向你开放自助邀请码，请向管理员申请。',
  'invite.code.label': '我的邀请码',
  'invite.code.copy': '复制邀请码',
  'invite.code.copied': '邀请码已复制',
  'invite.code.remaining.unlimited': '不限次数',
  'invite.code.remaining': '剩余 {{count}} 次',
  'invite.code.expires': '有效期至 {{date}}',
  'invite.share.title': '邀请链接',
  'invite.share.body': '把链接发给好友，好友打开后会自动带上你的邀请码。',
  'invite.share.copyLink': '复制邀请链接',
  'invite.share.copied': '邀请链接已复制',
  'invite.stats.invited': '已邀请',
  'invite.stats.rewards': '获得奖励',
  'invite.stats.settled': '已到账奖励',
  'invite.records.title': '邀请记录',
  'invite.records.empty': '还没有邀请记录，去分享你的邀请码吧。',
  'invite.rewards.title': '奖励记录',
  'invite.rewards.empty': '暂无奖励记录。',
  'invite.rewards.status.pending': '待发放',
  'invite.rewards.status.processing': '发放中',
  'invite.rewards.status.settled': '已到账',
  'invite.rewards.status.held': '已暂缓',
  'invite.rewards.status.failed': '发放失败',
  'invite.rewards.status.reversed': '已撤销',
  'invite.entry.title': '需要邀请码',
  'invite.entry.body': '当前为邀请制注册，请输入好友分享给你的邀请码。',
  'invite.enter.title': '请输入邀请码',
  'invite.enter.body': '注册需要邀请码，请输入收到邀请码后继续。',
  'invite.enter.placeholder': '邀请码',
  'invite.enter.submit': '验证',
  'invite.enter.checking': '验证中…',
  'invite.enter.continue': '继续',
  'invite.errors.invite_code_required': '请输入邀请码。',
  'invite.errors.invite_code_malformed': '邀请码格式不正确，请检查后重试。',
  'invite.errors.invite_code_not_found': '邀请码不存在，请确认后重试。',
  'invite.errors.invite_code_inactive': '该邀请码已停用或已过期。',
  'invite.errors.invite_self_invitation': '不能使用自己的邀请码。',
  'invite.errors.invite_already_bound': '你已经绑定过邀请人，无需重复绑定。',
  'invite.errors.invite_bound_to_another_inviter': '你已绑定其他邀请人，无法再次绑定。',
  'invite.errors.invite_campaign_not_active': '该邀请活动当前不在进行中。',
  'invite.errors.invite_issuer_not_allowed': '邀请发起方没有邀请权限。',
  'invite.errors.invite_issuer_code_limit_reached': '已达到可创建的邀请码上限。',
  'invite.errors.invite_usage_limit_reached': '该邀请码已达使用上限。',
  'invite.errors.invite_rate_limited': '操作过于频繁，请稍后再试。',
  'invite.errors.invite_program_disabled': '邀请功能当前未启用。',
  'invite.errors.invite_reward_rule_invalid': '奖励规则配置有误，请联系管理员。',
  'invite.errors.invite_reward_dispatch_failed': '奖励发放失败，我们会稍后重试。',
  'invite.errors.invite_feature_unavailable': '当前部署未开放该功能。',
  'invite.errors.invite_unavailable': '邀请服务暂时不可用，请稍后再试。',
};

const EN_US: Readonly<Record<SdkworkIamInviteMessageKey, string>> = {
  'invite.title': 'Invite friends',
  'invite.subtitle': 'Share your personal invite code. Anyone who signs up becomes part of your invite history.',
  'invite.loading': 'Loading invite details…',
  'invite.disabled.title': 'Invitations are turned off',
  'invite.disabled.body': 'The invite program is not enabled for this tenant. Ask an administrator to turn it on.',
  'invite.restricted.title': 'Self-service codes are unavailable',
  'invite.restricted.body': 'The current policy does not let you create your own invite code. Request one from an administrator.',
  'invite.code.label': 'My invite code',
  'invite.code.copy': 'Copy code',
  'invite.code.copied': 'Invite code copied',
  'invite.code.remaining.unlimited': 'Unlimited uses',
  'invite.code.remaining': '{{count}} uses left',
  'invite.code.expires': 'Valid until {{date}}',
  'invite.share.title': 'Invite link',
  'invite.share.body': 'Send the link to a friend. It opens the sign-up page with your code already filled in.',
  'invite.share.copyLink': 'Copy invite link',
  'invite.share.copied': 'Invite link copied',
  'invite.stats.invited': 'Invited',
  'invite.stats.rewards': 'Rewards earned',
  'invite.stats.settled': 'Rewards settled',
  'invite.records.title': 'Invite history',
  'invite.records.empty': 'No invitations yet. Share your invite code to get started.',
  'invite.rewards.title': 'Rewards',
  'invite.rewards.empty': 'No rewards yet.',
  'invite.rewards.status.pending': 'Pending',
  'invite.rewards.status.processing': 'Processing',
  'invite.rewards.status.settled': 'Settled',
  'invite.rewards.status.held': 'On hold',
  'invite.rewards.status.failed': 'Failed',
  'invite.rewards.status.reversed': 'Reversed',
  'invite.entry.title': 'Invite code required',
  'invite.entry.body':
    'Registration is by invitation only. Enter the invite code a friend shared with you.',
  'invite.enter.title': 'Enter an invite code',
  'invite.enter.body': 'Registration requires an invite code. Enter the code you received to continue.',
  'invite.enter.placeholder': 'Invite code',
  'invite.enter.submit': 'Verify',
  'invite.enter.checking': 'Checking…',
  'invite.enter.continue': 'Continue',
  'invite.errors.invite_code_required': 'Please enter an invite code.',
  'invite.errors.invite_code_malformed': 'That invite code is not formatted correctly. Check it and try again.',
  'invite.errors.invite_code_not_found': 'That invite code does not exist.',
  'invite.errors.invite_code_inactive': 'That invite code is disabled or has expired.',
  'invite.errors.invite_self_invitation': 'You cannot use your own invite code.',
  'invite.errors.invite_already_bound': 'You are already bound to an inviter.',
  'invite.errors.invite_bound_to_another_inviter': 'You are already bound to a different inviter.',
  'invite.errors.invite_campaign_not_active': 'That invite campaign is not running right now.',
  'invite.errors.invite_issuer_not_allowed': 'This invite code was issued by an account that may not invite.',
  'invite.errors.invite_issuer_code_limit_reached': 'You already hold the maximum number of invite codes.',
  'invite.errors.invite_usage_limit_reached': 'That invite code has reached its usage limit.',
  'invite.errors.invite_rate_limited': 'Too many attempts. Please wait a moment and try again.',
  'invite.errors.invite_program_disabled': 'The invite program is not enabled.',
  'invite.errors.invite_reward_rule_invalid': 'The reward rule is misconfigured. Contact an administrator.',
  'invite.errors.invite_reward_dispatch_failed': 'The reward could not be delivered. We will retry shortly.',
  'invite.errors.invite_feature_unavailable': 'This feature is not available in this deployment.',
  'invite.errors.invite_unavailable': 'The invite service is temporarily unavailable. Please try again later.',
};

/** zh-CN defaults. */
export const sdkworkIamInviteZhCnMessages = ZH_CN;
/** en-US defaults. */
export const sdkworkIamInviteEnUsMessages = EN_US;

/**
 * Resolves a copy key with `{{placeholder}}` interpolation.
 *
 * A missing key returns the key itself, which makes a gap visible in review
 * instead of rendering an empty control.
 */
export function formatSdkworkIamInviteMessage(
  key: SdkworkIamInviteMessageKey,
  messages: Readonly<Partial<Record<SdkworkIamInviteMessageKey, string>>>,
  values?: Readonly<Record<string, string | number>>,
): string {
  const template = messages[key] ?? ZH_CN[key] ?? key;
  if (values === undefined) {
    return template;
  }
  return template.replace(/\{\{\s*(\w+)\s*\}\}/gu, (match, name: string) => {
    const value = values[name];
    return value === undefined ? match : String(value);
  });
}
