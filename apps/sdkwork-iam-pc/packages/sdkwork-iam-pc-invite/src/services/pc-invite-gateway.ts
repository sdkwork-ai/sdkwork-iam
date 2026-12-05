/**
 * The PC transport adapter for the shared invite port.
 *
 * This is the only file in the package that knows a transport exists. It adapts
 * the generated IAM App SDK surface onto `SdkworkIamInviteGateway` and maps every
 * wire failure into the closed `SdkworkIamInviteError` vocabulary the core
 * renders, so the PC screen contains no request code at all.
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

/**
 * The slice of the generated IAM App SDK this adapter needs.
 *
 * Declared structurally rather than imported from the generated client so the PC
 * bundle, a desktop WebView build, and a test double all satisfy it with the same
 * object shape.
 */
export interface SdkworkIamPcInviteApiPort {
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

function asRecord(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === 'object' ? (value as Record<string, unknown>) : {};
}

function readString(record: Record<string, unknown>, key: string, fallback = ''): string {
  const value = record[key];
  return typeof value === 'string' ? value : fallback;
}

function readBoolean(record: Record<string, unknown>, key: string, fallback = false): boolean {
  const value = record[key];
  return typeof value === 'boolean' ? value : fallback;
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

/**
 * Maps a wire failure onto the shared error.
 *
 * The generated SDK surfaces the platform `ProblemDetail`; its stable
 * machine-readable token is the only part a renderer may branch on, so it is read
 * from the problem payload and coerced, with anything unrecognized becoming
 * `invite_unavailable`.
 */
function toInviteError(error: unknown): SdkworkIamInviteError {
  if (error instanceof SdkworkIamInviteError) {
    return error;
  }
  const record = asRecord(error);
  const problem = asRecord(record.problemDetail ?? record.problem ?? record.body ?? record);
  const reason =
    readString(problem, 'i18nKey') ||
    readString(problem, 'code') ||
    readString(record, 'i18nKey') ||
    readString(record, 'code');
  const known: readonly SdkworkIamInviteRejectReason[] = [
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
  const match = known.find((candidate) => reason.includes(candidate));
  return new SdkworkIamInviteError(match ?? 'invite_unavailable');
}

async function guard<T>(operation: () => Promise<T>): Promise<T> {
  try {
    return await operation();
  } catch (error) {
    throw toInviteError(error);
  }
}

/**
 * Builds the PC gateway over an SDK client.
 *
 * The caller passes the generated client (or any object with the same shape); the
 * adapter never constructs one, so credentials and base URLs stay owned by the
 * hosting application.
 */
export function createSdkworkIamPcInviteGateway(
  client: SdkworkIamPcInviteApiPort,
): SdkworkIamInviteGateway {
  return {
    async fetchPolicy(signal) {
      const body = await guard(() => client.iam.invite.policy.retrieve(signal));
      const record = asRecord(body);
      return {
        enabled: readBoolean(record, 'enabled'),
        codeRequired: readBoolean(record, 'codeRequired'),
        selfServiceCodes: readBoolean(record, 'selfServiceCodes'),
        rewardsEnabled: readBoolean(record, 'rewardsEnabled'),
      } satisfies SdkworkIamInvitePolicy;
    },

    async validateCode(inviteCode, signal) {
      const body = await guard(() => client.iam.invites.validate.create({ inviteCode }, signal));
      const record = asRecord(body);
      return {
        valid: readBoolean(record, 'valid'),
        normalizedCode: readString(record, 'normalizedCode'),
        reason: readString(record, 'reason'),
        remainingUses: readNullableNumber(record, 'remainingUses'),
        campaignId: readNullableString(record, 'campaignId'),
      } satisfies SdkworkIamInviteValidation;
    },

    async fetchMyInviteCode(signal) {
      const body = await guard(() => client.iam.invites.me.retrieve(signal));
      const record = asRecord(body);
      const status = readString(record, 'status', 'active');
      return {
        inviteCode: readString(record, 'inviteCode'),
        status:
          status === 'disabled' || status === 'revoked' ? status : ('active' as const),
        maxUses: readNumber(record, 'maxUses'),
        usedCount: readNumber(record, 'usedCount'),
        remainingUses: readNullableNumber(record, 'remainingUses'),
        expiresAt: readNullableString(record, 'expiresAt'),
      } satisfies SdkworkIamMyInviteCode;
    },

    async claimInvite(inviteCode, signal) {
      const body = await guard(() => client.iam.invites.claim.create({ inviteCode }, signal));
      const record = asRecord(body);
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
            target:
              target === 'invitee' || target === 'both' ? target : ('inviter' as const),
            status: readString(item, 'status', 'pending') as SdkworkIamInviteReward['status'],
          };
        }),
      } satisfies SdkworkIamInviteClaimResult;
    },

    async fetchStatistics(signal) {
      const body = await guard(() => client.iam.invites.statistics.retrieve(signal));
      const record = asRecord(body);
      return {
        invitedCount: readNumber(record, 'invitedCount'),
        grantCount: readNumber(record, 'grantCount'),
        settledGrantCount: readNumber(record, 'settledGrantCount'),
      } satisfies SdkworkIamInviterStatistics;
    },

    async listInviteRecords(page, pageSize, signal) {
      const body = await guard(() =>
        client.iam.invites.records.list({ page, page_size: pageSize }, signal),
      );
      const record = asRecord(body);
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
    },

    async listRewards(page, pageSize, signal) {
      const body = await guard(() =>
        client.iam.invites.rewards.list({ page, page_size: pageSize }, signal),
      );
      const record = asRecord(body);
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
    },
  };
}
