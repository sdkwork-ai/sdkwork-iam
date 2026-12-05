/**
 * Mini-program adapter and share payloads for the invite program.
 *
 * A mini program distributes invitations differently from the web: sharing goes
 * through `onShareAppMessage`, which returns a path *inside* the app rather than an
 * absolute URL, and the platform does not accept a raw `?invite=` on an external
 * page. This package therefore supplies three things the web packages do not, and
 * nothing else — the decisions stay the shared core's:
 *
 * 1. {@link createSdkworkIamMpInviteGateway} maps an SDK port onto the core
 *    gateway (no `AbortSignal`; the platform call already has a request ceiling).
 * 2. {@link buildSdkworkIamMpShareMessage} turns a code into the
 *    `onShareAppMessage` payload the app hands back to the platform.
 * 3. {@link readSdkworkIamMpLaunchInviteCode} reads the code a share card launched
 *    the app with, from either the query string or the scene.
 */

import {
  parseSdkworkIamInviteCode,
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

/** The slice of a mini-program SDK client this adapter needs. */
export interface SdkworkIamMpInviteApiPort {
  readonly iam: {
    readonly invite: {
      readonly policy: {
        retrieve(): Promise<unknown>;
      };
    };
    readonly invites: {
      readonly validate: {
        create(body: { readonly inviteCode: string }): Promise<unknown>;
      };
      readonly me: {
        retrieve(): Promise<unknown>;
      };
      readonly claim: {
        create(body: { readonly inviteCode: string }): Promise<unknown>;
      };
      readonly statistics: {
        retrieve(): Promise<unknown>;
      };
      readonly records: {
        list(params: { readonly page: number; readonly page_size: number }): Promise<unknown>;
      };
      readonly rewards: {
        list(params: { readonly page: number; readonly page_size: number }): Promise<unknown>;
      };
    };
  };
}

/** The `onShareAppMessage` payload a page handler returns. */
export interface SdkworkIamMpShareMessage {
  /** Card title shown in the share sheet. */
  readonly title: string;
  /** In-app path the card opens, carrying the invite code. */
  readonly path: string;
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

async function guard<T>(operation: () => Promise<T>): Promise<T> {
  try {
    return await operation();
  } catch (error) {
    throw toInviteError(error);
  }
}

/**
 * Builds the mini-program gateway over an SDK port.
 *
 * No `AbortSignal` parameter exists on these methods: the mini-program runtime
 * cancels a request itself at its own timeout, and threading an unused signal
 * through three surfaces would be a promise the platform cannot keep.
 */
export function createSdkworkIamMpInviteGateway(
  client: SdkworkIamMpInviteApiPort,
): SdkworkIamInviteGateway {
  return {
    async fetchPolicy() {
      const record = asRecord(await guard(() => client.iam.invite.policy.retrieve()));
      return {
        enabled: readBoolean(record, 'enabled'),
        codeRequired: readBoolean(record, 'codeRequired'),
        selfServiceCodes: readBoolean(record, 'selfServiceCodes'),
        rewardsEnabled: readBoolean(record, 'rewardsEnabled'),
      } satisfies SdkworkIamInvitePolicy;
    },

    async validateCode(inviteCode) {
      const record = asRecord(
        await guard(() => client.iam.invites.validate.create({ inviteCode })),
      );
      return {
        valid: readBoolean(record, 'valid'),
        normalizedCode: readString(record, 'normalizedCode'),
        reason: readString(record, 'reason'),
        remainingUses: readNullableNumber(record, 'remainingUses'),
        campaignId: readNullableString(record, 'campaignId'),
      } satisfies SdkworkIamInviteValidation;
    },

    async fetchMyInviteCode() {
      const record = asRecord(await guard(() => client.iam.invites.me.retrieve()));
      const status = readString(record, 'status', 'active');
      return {
        inviteCode: readString(record, 'inviteCode'),
        status: status === 'disabled' || status === 'revoked' ? status : ('active' as const),
        maxUses: readNumber(record, 'maxUses'),
        usedCount: readNumber(record, 'usedCount'),
        remainingUses: readNullableNumber(record, 'remainingUses'),
        expiresAt: readNullableString(record, 'expiresAt'),
      } satisfies SdkworkIamMyInviteCode;
    },

    async claimInvite(inviteCode) {
      const record = asRecord(
        await guard(() => client.iam.invites.claim.create({ inviteCode })),
      );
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
    },

    async fetchStatistics() {
      const record = asRecord(await guard(() => client.iam.invites.statistics.retrieve()));
      return {
        invitedCount: readNumber(record, 'invitedCount'),
        grantCount: readNumber(record, 'grantCount'),
        settledGrantCount: readNumber(record, 'settledGrantCount'),
      } satisfies SdkworkIamInviterStatistics;
    },

    async listInviteRecords(page, pageSize) {
      const record = asRecord(
        await guard(() => client.iam.invites.records.list({ page, page_size: pageSize })),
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
    },

    async listRewards(page, pageSize) {
      const record = asRecord(
        await guard(() => client.iam.invites.rewards.list({ page, page_size: pageSize })),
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
    },
  };
}

/**
 * Builds the `onShareAppMessage` payload for a canonical code.
 *
 * The path is an in-app route (`/pages/invite/join?invite=…&channel=mini_program`),
 * which is what the platform can open; an absolute web URL in a share card would
 * leave the mini program entirely.
 *
 * # Errors
 *
 * Throws when the code is not syntactically complete, because a share card that
 * carries a broken code converts a share into a failed signup.
 */
export function buildSdkworkIamMpShareMessage(input: {
  readonly canonicalCode: string;
  readonly joinPath?: string;
  readonly title: string;
  readonly campaign?: string;
}): SdkworkIamMpShareMessage {
  const parsed = parseSdkworkIamInviteCode(input.canonicalCode);
  if (!parsed.ok) {
    throw new SdkworkIamInviteError('invite_code_malformed', parsed.format);
  }
  const path = input.joinPath ?? '/pages/invite/join';
  const separator = path.includes('?') ? '&' : '?';
  let query = `invite=${parsed.canonical}&channel=mini_program`;
  if (input.campaign !== undefined && input.campaign.trim().length > 0) {
    query += `&campaign=${encodeURIComponent(input.campaign.trim())}`;
  }
  return {
    title: input.title,
    path: `${path}${separator}${query}`,
  };
}

/**
 * Reads the invite code a share card launched the app with.
 *
 * The platform delivers either a query object (`query.invite`) or a scene string;
 * both are accepted, and an unrecognized value yields `null` rather than a code the
 * user would have to fix by hand.
 */
export function readSdkworkIamMpLaunchInviteCode(input: {
  readonly query?: Readonly<Record<string, string | undefined>>;
  readonly scene?: string;
}): string | null {
  const fromQuery =
    input.query?.invite ?? input.query?.inviteCode ?? input.query?.q ?? undefined;
  const candidate = fromQuery ?? decodeScene(input.scene ?? '');
  if (candidate === undefined || candidate.length === 0) {
    return null;
  }
  const parsed = parseSdkworkIamInviteCode(candidate);
  return parsed.ok ? parsed.canonical : null;
}

/**
 * Extracts an invite code out of a scene value.
 *
 * A share card created by this module encodes the code as `invite_<CODE>`, which is
 * the only shape the platform guarantees to return intact; anything else returns an
 * empty string so the caller reports "no code" instead of a corrupt one.
 */
function decodeScene(scene: string): string {
  const prefix = 'invite_';
  if (!scene.startsWith(prefix)) {
    return '';
  }
  return scene.slice(prefix.length);
}
