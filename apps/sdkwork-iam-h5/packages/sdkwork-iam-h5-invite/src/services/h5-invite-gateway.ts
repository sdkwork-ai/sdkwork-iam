/**
 * The H5 transport adapter for the shared invite port.
 *
 * The App API is identical across surfaces, so this adapter is deliberately a
 * near-copy of the PC one: what differs is the share mechanism (a native share
 * sheet instead of a clipboard), not the requests. Keeping the adapter per
 * surface rather than sharing a package boundary means a Capacitor build can swap
 * a single file without dragging the PC bundle along.
 */

import {
  SdkworkIamInviteError,
  type SdkworkIamInviteClaimResult,
  type SdkworkIamInviteGateway,
  type SdkworkIamInvitePolicy,
  type SdkworkIamInviteRecord,
  type SdkworkIamInviteRejectReason,
  type SdkworkIamInviteReward,
  type SdkworkIamInviteValidation,
  type SdkworkIamInviterStatistics,
  type SdkworkIamMyInviteCode,
} from '@sdkwork/iam-invite-core';

/** The slice of the generated IAM App SDK an H5 host hands in. */
export interface SdkworkIamH5InviteApiPort {
  readonly iam: {
    readonly invite: {
      readonly policy: {
        retrieve(signal?: AbortSignal): Promise<unknown>;
      };
    };
    readonly invites: {
      readonly validate: {
        create(body: { readonly inviteCode: string }, signal?: AbortSignal): Promise<unknown>;
      };
      readonly me: {
        retrieve(signal?: AbortSignal): Promise<unknown>;
      };
      readonly claim: {
        create(body: { readonly inviteCode: string }, signal?: AbortSignal): Promise<unknown>;
      };
      readonly statistics: {
        retrieve(signal?: AbortSignal): Promise<unknown>;
      };
      readonly records: {
        list(
          params: { readonly page: number; readonly page_size: number },
          signal?: AbortSignal,
        ): Promise<unknown>;
      };
      readonly rewards: {
        list(
          params: { readonly page: number; readonly page_size: number },
          signal?: AbortSignal,
        ): Promise<unknown>;
      };
    };
  };
}

const KNOWN_REASONS: readonly SdkworkIamInviteRejectReason[] = [
  'invite_code_required',
  'invite_code_malformed',
  'invite_code_not_found',
  'invite_code_inactive',
  'invite_self_invitation',
  'invite_already_bound',
  'invite_bound_to_another_inviter',
  'invite_campaign_not_active',
  'invite_issuer_not_allowed',
  'invite_issuer_code_limit_reached',
  'invite_usage_limit_reached',
  'invite_rate_limited',
  'invite_program_disabled',
  'invite_reward_rule_invalid',
  'invite_reward_dispatch_failed',
  'invite_feature_unavailable',
  'invite_unavailable',
];

function asRecord(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === 'object' ? (value as Record<string, unknown>) : {};
}

function readString(record: Record<string, unknown>, key: string, fallback = ''): string {
  const value = record[key];
  return typeof value === 'string' ? value : fallback;
}

function readBoolean(record: Record<string, unknown>, key: string): boolean {
  return record[key] === true;
}

function readNumber(record: Record<string, unknown>, key: string, fallback = 0): number {
  const value = record[key];
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback;
}

function readNullableNumber(record: Record<string, unknown>, key: string): number | null {
  const value = record[key];
  return typeof value === 'number' && Number.isFinite(value) ? value : null;
}

function readNullableString(record: Record<string, unknown>, key: string): string | null {
  const value = record[key];
  return typeof value === 'string' ? value : null;
}

function toInviteError(error: unknown): SdkworkIamInviteError {
  if (error instanceof SdkworkIamInviteError) {
    return error;
  }
  const record = asRecord(error);
  const problem = asRecord(record.problemDetail ?? record.problem ?? record.body ?? record);
  const token =
    readString(problem, 'i18nKey') || readString(problem, 'code') || readString(record, 'code');
  const match = KNOWN_REASONS.find((candidate) => token.includes(candidate));
  return new SdkworkIamInviteError(match ?? 'invite_unavailable');
}

/**
 * Builds the H5 gateway over an SDK client.
 *
 * Requests carry an `AbortSignal` so a page that navigates away mid-load cancels
 * the pending calls instead of applying their results to a torn-down tree.
 */
export function createSdkworkIamH5InviteGateway(
  client: SdkworkIamH5InviteApiPort,
): SdkworkIamInviteGateway {
  return {
    async fetchPolicy(signal) {
      try {
        const record = asRecord(await client.iam.invite.policy.retrieve(signal));
        return {
          enabled: readBoolean(record, 'enabled'),
          codeRequired: readBoolean(record, 'codeRequired'),
          selfServiceCodes: readBoolean(record, 'selfServiceCodes'),
          rewardsEnabled: readBoolean(record, 'rewardsEnabled'),
        } satisfies SdkworkIamInvitePolicy;
      } catch (error) {
        throw toInviteError(error);
      }
    },

    async validateCode(inviteCode, signal) {
      try {
        const record = asRecord(await client.iam.invites.validate.create({ inviteCode }, signal));
        return {
          valid: readBoolean(record, 'valid'),
          normalizedCode: readString(record, 'normalizedCode'),
          reason: readString(record, 'reason'),
          remainingUses: readNullableNumber(record, 'remainingUses'),
          campaignId: readNullableString(record, 'campaignId'),
        } satisfies SdkworkIamInviteValidation;
      } catch (error) {
        throw toInviteError(error);
      }
    },

    async fetchMyInviteCode(signal) {
      try {
        const record = asRecord(await client.iam.invites.me.retrieve(signal));
        const status = readString(record, 'status', 'active');
        return {
          inviteCode: readString(record, 'inviteCode'),
          status: status === 'disabled' || status === 'revoked' ? status : ('active' as const),
          maxUses: readNumber(record, 'maxUses'),
          usedCount: readNumber(record, 'usedCount'),
          remainingUses: readNullableNumber(record, 'remainingUses'),
          expiresAt: readNullableString(record, 'expiresAt'),
        } satisfies SdkworkIamMyInviteCode;
      } catch (error) {
        throw toInviteError(error);
      }
    },

    async claimInvite(inviteCode, signal) {
      try {
        const record = asRecord(await client.iam.invites.claim.create({ inviteCode }, signal));
        const grants = Array.isArray(record.grants) ? record.grants : [];
        return {
          bound: readBoolean(record, 'bound'),
          alreadyBound: readBoolean(record, 'alreadyBound'),
          grants: grants.map((grant) => {
            const item = asRecord(grant);
            const target = readString(item, 'target', 'inviter');
            return {
              grantId: readString(item, 'grantId'),
              rewardType: readString(item, 'rewardType'),
              amount: readString(item, 'amount'),
              target: target === 'invitee' || target === 'both' ? target : ('inviter' as const),
              status: readString(item, 'status', 'pending') as SdkworkIamInviteReward['status'],
            };
          }),
        } satisfies SdkworkIamInviteClaimResult;
      } catch (error) {
        throw toInviteError(error);
      }
    },

    async fetchStatistics(signal) {
      try {
        const record = asRecord(await client.iam.invites.statistics.retrieve(signal));
        return {
          invitedCount: readNumber(record, 'invitedCount'),
          grantCount: readNumber(record, 'grantCount'),
          settledGrantCount: readNumber(record, 'settledGrantCount'),
        } satisfies SdkworkIamInviterStatistics;
      } catch (error) {
        throw toInviteError(error);
      }
    },

    async listInviteRecords(page, pageSize, signal) {
      try {
        const record = asRecord(
          await client.iam.invites.records.list({ page, page_size: pageSize }, signal),
        );
        const items = Array.isArray(record.items) ? record.items : [];
        return {
          items: items.map((entry) => {
            const item = asRecord(entry);
            return {
              bindingId: readString(item, 'bindingId'),
              inviteeUserId: readString(item, 'inviteeUserId'),
              channel: readString(item, 'channel', 'unknown') as SdkworkIamInviteRecord['channel'],
              status: readString(item, 'status', 'bound') as SdkworkIamInviteRecord['status'],
              boundAt: readString(item, 'boundAt'),
            };
          }),
          total: readNumber(record, 'total', items.length),
        };
      } catch (error) {
        throw toInviteError(error);
      }
    },

    async listRewards(page, pageSize, signal) {
      try {
        const record = asRecord(
          await client.iam.invites.rewards.list({ page, page_size: pageSize }, signal),
        );
        const items = Array.isArray(record.items) ? record.items : [];
        return {
          items: items.map((entry) => {
            const item = asRecord(entry);
            return {
              grantId: readString(item, 'grantId'),
              rewardType: readString(item, 'rewardType'),
              amount: readString(item, 'amount'),
              status: readString(item, 'status', 'pending') as SdkworkIamInviteReward['status'],
              createdAt: readString(item, 'createdAt'),
              settledAt: readNullableString(item, 'settledAt'),
            };
          }),
          total: readNumber(record, 'total', items.length),
        };
      } catch (error) {
        throw toInviteError(error);
      }
    },
  };
}
