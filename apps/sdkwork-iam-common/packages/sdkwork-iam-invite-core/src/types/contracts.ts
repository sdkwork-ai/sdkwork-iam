/**
 * Invite program wire contracts.
 *
 * These describe exactly what the IAM App API returns for the invite center.
 * They are duplicated rather than imported from the generated SDK because the
 * host injects its own client shape through {@link SdkworkIamInviteGateway}:
 * the PC app, the H5 bundle, the mini program, and an embedded desktop shell all
 * share one vocabulary, and none of them is the type that owns it.
 */

/** Closed set of stable rejection tokens the App API returns. */
export type SdkworkIamInviteRejectReason =
  | 'invite_code_required'
  | 'invite_code_malformed'
  | 'invite_code_not_found'
  | 'invite_code_inactive'
  | 'invite_self_invitation'
  | 'invite_already_bound'
  | 'invite_bound_to_another_inviter'
  | 'invite_campaign_not_active'
  | 'invite_issuer_not_allowed'
  | 'invite_issuer_code_limit_reached'
  | 'invite_usage_limit_reached'
  | 'invite_rate_limited'
  | 'invite_program_disabled'
  | 'invite_reward_rule_invalid'
  | 'invite_reward_dispatch_failed'
  | 'invite_feature_unavailable'
  | 'invite_unavailable';

/** Lifecycle of an invite code. */
export type SdkworkIamInviteCodeStatus = 'active' | 'disabled' | 'revoked';

/** Lifecycle of a reward grant. */
export type SdkworkIamInviteGrantStatus =
  | 'pending'
  | 'processing'
  | 'settled'
  | 'held'
  | 'failed'
  | 'reversed';

/** Entry surface an acceptance came from. */
export type SdkworkIamInviteChannel =
  | 'pc'
  | 'h5'
  | 'mini_program'
  | 'manual'
  | 'oauth'
  | 'unknown';

/** Which side of a binding a reward credits. */
export type SdkworkIamInviteRewardTarget = 'inviter' | 'invitee' | 'both';

/** Resolved invite policy for the caller tenant. */
export interface SdkworkIamInvitePolicy {
  readonly enabled: boolean;
  readonly codeRequired: boolean;
  readonly selfServiceCodes: boolean;
  readonly rewardsEnabled: boolean;
}

/** Result of validating a code without binding it. */
export interface SdkworkIamInviteValidation {
  readonly valid: boolean;
  readonly normalizedCode: string;
  readonly reason: string;
  readonly remainingUses?: number | null;
  readonly campaignId?: string | null;
}

/** The caller's personal invite code. */
export interface SdkworkIamMyInviteCode {
  readonly inviteCode: string;
  readonly status: SdkworkIamInviteCodeStatus;
  readonly maxUses: number;
  readonly usedCount: number;
  readonly remainingUses?: number | null;
  readonly expiresAt?: string | null;
}

/** One reward credited by an acceptance. */
export interface SdkworkIamInviteRewardSummary {
  readonly grantId: string;
  readonly rewardType: string;
  readonly amount: string;
  readonly target: SdkworkIamInviteRewardTarget;
  readonly status: SdkworkIamInviteGrantStatus;
}

/** Result of binding the caller to an inviter. */
export interface SdkworkIamInviteClaimResult {
  readonly bound: boolean;
  readonly alreadyBound: boolean;
  readonly grants: readonly SdkworkIamInviteRewardSummary[];
}

/** Inviter aggregation counters. */
export interface SdkworkIamInviterStatistics {
  readonly invitedCount: number;
  readonly grantCount: number;
  readonly settledGrantCount: number;
}

/** One row of the inviter's roster. */
export interface SdkworkIamInviteRecord {
  readonly bindingId: string;
  readonly inviteeUserId: string;
  readonly channel: SdkworkIamInviteChannel;
  readonly status: 'bound' | 'suspended' | 'revoked';
  readonly boundAt: string;
}

/** One row of the caller's reward history. */
export interface SdkworkIamInviteReward {
  readonly grantId: string;
  readonly rewardType: string;
  readonly amount: string;
  readonly status: SdkworkIamInviteGrantStatus;
  readonly createdAt: string;
  readonly settledAt?: string | null;
}

/** Constructor options the host hands to the controller. */
export interface SdkworkIamInviteControllerOptions {
  /** Absolute invitation landing-page URL, without the `code` parameter. */
  readonly inviteLandingUrl: string;
  /** Campaign attribution appended to the share link, when the host has one. */
  readonly campaign?: string;
  /** Preferred entry channel; fills the share link's `channel` parameter. */
  readonly channel?: SdkworkIamInviteChannel;
  /** Page size for the roster and reward history. Defaults to 20. */
  readonly pageSize?: number;
}

/** Share-link pieces the host renders. */
export interface SdkworkIamInviteShareLink {
  /** Fully composed, copyable invitation URL. */
  readonly url: string;
  /** Canonical code that the link carries. */
  readonly inviteCode: string;
}

/** Error shape every surface renders identically. */
export class SdkworkIamInviteError extends Error {
  readonly reason: SdkworkIamInviteRejectReason;

  constructor(reason: SdkworkIamInviteRejectReason, message?: string) {
    super(message ?? reason);
    this.name = 'SdkworkIamInviteError';
    this.reason = reason;
  }
}

/** True when retrying the identical request can never succeed. */
export function isTerminalInviteReason(reason: SdkworkIamInviteRejectReason): boolean {
  switch (reason) {
    case 'invite_code_malformed':
    case 'invite_code_not_found':
    case 'invite_code_inactive':
    case 'invite_self_invitation':
    case 'invite_already_bound':
    case 'invite_bound_to_another_inviter':
    case 'invite_campaign_not_active':
    case 'invite_issuer_not_allowed':
    case 'invite_usage_limit_reached':
    case 'invite_program_disabled':
    case 'invite_reward_rule_invalid':
      return true;
    case 'invite_code_required':
    case 'invite_issuer_code_limit_reached':
    case 'invite_rate_limited':
    case 'invite_reward_dispatch_failed':
    case 'invite_feature_unavailable':
    case 'invite_unavailable':
      return false;
    default:
      return false;
  }
}
