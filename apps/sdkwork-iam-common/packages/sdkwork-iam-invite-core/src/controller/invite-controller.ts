/**
 * The invite-center controller: one state machine, three renderers.
 *
 * The controller owns everything a renderer must not re-decide: when the invite
 * center may show a code, whether a claim is worth attempting, what the share
 * link looks like, and how a rejection is classified. A renderer receives
 * {@link SdkworkIamInviteViewState} and renders it.
 *
 * It never reads a global (window, navigator, storage) and never stores tokens;
 * the host injects the gateway, so the same controller runs in a browser, a
 * Capacitor WebView, and a WeChat mini program.
 */

import {
  buildSdkworkIamInviteShareLink,
  readSdkworkIamInviteCodeFromUrl,
} from '../share/share-link.ts';
import {
  normalizeSdkworkIamInviteCode,
  parseSdkworkIamInviteCode,
  presentSdkworkIamInviteCode,
} from '../validation/invite-code.ts';
import type {
  SdkworkIamInviteChannel,
  SdkworkIamInviteClaimResult,
  SdkworkIamInviteControllerOptions,
  SdkworkIamInviteError,
  SdkworkIamInvitePolicy,
  SdkworkIamInviteRecord,
  SdkworkIamInviteRejectReason,
  SdkworkIamInviteReward,
  SdkworkIamInviterStatistics,
  SdkworkIamMyInviteCode,
} from '../types/contracts.ts';
import { SdkworkIamInviteError as InviteError } from '../types/contracts.ts';
import type { SdkworkIamInviteGateway } from '../port/invite-gateway.ts';

/** What the invite center is currently showing. */
export type SdkworkIamInviteStage =
  /** Loading the policy and the caller's code. */
  | 'loading'
  /** The program is disabled for this tenant. */
  | 'disabled'
  /** Ready: a code and its share link are available. */
  | 'ready'
  /** The program is on but the caller may not mint a code. */
  | 'restricted'
  /** Loading or action failed; `error` on the state carries the reason. */
  | 'error';

/** Renderer-facing state for the invite center. */
export interface SdkworkIamInviteViewState {
  readonly stage: SdkworkIamInviteStage;
  readonly policy: SdkworkIamInvitePolicy | null;
  /** Canonical code, when one is available. */
  readonly canonicalCode: string | null;
  /** Display form (`ABCD-EFGH-…`), when a code is available. */
  readonly displayCode: string | null;
  /** Copyable share link, when a code is available. */
  readonly shareUrl: string | null;
  readonly codeStatus: 'active' | 'disabled' | 'revoked' | null;
  readonly remainingUses: number | null;
  readonly expiresAt: string | null;
  readonly statistics: SdkworkIamInviterStatistics | null;
  readonly records: readonly SdkworkIamInviteRecord[];
  readonly rewards: readonly SdkworkIamInviteReward[];
  readonly loading: boolean;
  readonly error: SdkworkIamInviteRejectReason | null;
}

/** Constructor input for {@link createSdkworkIamInviteController}. */
export interface CreateSdkworkIamInviteControllerInput {
  readonly gateway: SdkworkIamInviteGateway;
  readonly options: SdkworkIamInviteControllerOptions;
}

/** The controller the hosts call. */
export interface SdkworkIamInviteController {
  /** Loads policy, code, statistics, roster, and rewards. */
  load(signal?: AbortSignal): Promise<SdkworkIamInviteViewState>;
  /** Current state without triggering a request. */
  getState(): SdkworkIamInviteViewState;
  /**
   * Validates a code typed into a form.
   *
   * Local syntax is checked first: a code that cannot be valid costs no request,
   * and a truncated paste is reported as a syntax problem rather than "not
   * found".
   */
  validateCode(raw: string, signal?: AbortSignal): Promise<
    | { readonly ok: true; readonly canonical: string }
    | { readonly ok: false; readonly format: string }
    | { readonly ok: false; readonly reason: SdkworkIamInviteRejectReason }
  >;
  /** Binds the caller to the inviter who owns `raw`, then reloads rewards. */
  claim(raw: string, signal?: AbortSignal): Promise<SdkworkIamInviteClaimResult>;
  /** The share link for the current code, or `null` before one is loaded. */
  shareLink(): string | null;
  /** The code a landing URL carries, normalized and checksum-verified. */
  resolveLandingCode(url: string): string | null;
}

const INITIAL_STATE: SdkworkIamInviteViewState = {
  stage: 'loading',
  policy: null,
  canonicalCode: null,
  displayCode: null,
  shareUrl: null,
  codeStatus: null,
  remainingUses: null,
  expiresAt: null,
  statistics: null,
  records: [],
  rewards: [],
  loading: true,
  error: null,
};

/**
 * Maps a rejection token onto the closed reason union.
 *
 * An unknown token collapses to `invite_unavailable` rather than escaping as an
 * arbitrary string, so a renderer's exhaustive copy lookup cannot fall through.
 */
function coerceReason(value: string): SdkworkIamInviteRejectReason {
  switch (value) {
    case 'invite_code_required':
    case 'invite_code_malformed':
    case 'invite_code_not_found':
    case 'invite_code_inactive':
    case 'invite_self_invitation':
    case 'invite_already_bound':
    case 'invite_bound_to_another_inviter':
    case 'invite_campaign_not_active':
    case 'invite_issuer_not_allowed':
    case 'invite_issuer_code_limit_reached':
    case 'invite_usage_limit_reached':
    case 'invite_rate_limited':
    case 'invite_program_disabled':
    case 'invite_reward_rule_invalid':
    case 'invite_reward_dispatch_failed':
    case 'invite_feature_unavailable':
    case 'invite_unavailable':
      return value;
    default:
      return 'invite_unavailable';
  }
}

/** Extracts a reason from whatever a gateway adapter threw. */
export function normalizeSdkworkIamInviteError(error: unknown): SdkworkIamInviteRejectReason {
  if (error instanceof InviteError) {
    return error.reason;
  }
  if (error !== null && typeof error === 'object' && 'reason' in error) {
    const reason = (error as { reason?: unknown }).reason;
    if (typeof reason === 'string') {
      return coerceReason(reason);
    }
  }
  return 'invite_unavailable';
}

/**
 * Builds a controller over an injected gateway.
 *
 * `options.inviteLandingUrl` is required: a share link without an absolute
 * destination cannot be pasted into a chat client, and defaulting to a relative
 * path would produce a link that silently signs the recipient up on whatever host
 * opened the app.
 */
export function createSdkworkIamInviteController(
  input: CreateSdkworkIamInviteControllerInput,
): SdkworkIamInviteController {
  const { gateway, options } = input;
  if (options.inviteLandingUrl.trim().length === 0) {
    throw new Error('inviteLandingUrl is required to build a share link');
  }
  const pageSize = options.pageSize ?? 20;
  let state: SdkworkIamInviteViewState = INITIAL_STATE;

  const composeShareUrl = (canonical: string): string =>
    buildSdkworkIamInviteShareLink({
      inviteLandingUrl: options.inviteLandingUrl,
      canonicalCode: canonical,
      channel: options.channel,
      campaign: options.campaign,
    });

  const applyCode = (
    policy: SdkworkIamInvitePolicy,
    code: SdkworkIamMyInviteCode | null,
  ): SdkworkIamInviteViewState => {
    if (!policy.enabled) {
      return {
        ...INITIAL_STATE,
        stage: 'disabled',
        policy,
        loading: false,
        error: null,
      };
    }
    if (code === null) {
      return {
        ...INITIAL_STATE,
        stage: 'restricted',
        policy,
        loading: false,
        error: null,
      };
    }
    return {
      ...INITIAL_STATE,
      stage: 'ready',
      policy,
      canonicalCode: code.inviteCode,
      displayCode: presentSdkworkIamInviteCode(code.inviteCode),
      shareUrl: composeShareUrl(code.inviteCode),
      codeStatus: code.status,
      remainingUses: code.remainingUses ?? null,
      expiresAt: code.expiresAt ?? null,
      loading: false,
      error: null,
    };
  };

  const failWith = (reason: SdkworkIamInviteRejectReason): SdkworkIamInviteViewState => {
    state = { ...state, stage: 'error', loading: false, error: reason };
    return state;
  };

  const controller: SdkworkIamInviteController = {
    async load(signal) {
      state = { ...INITIAL_STATE, loading: true };
      try {
        const policy = await gateway.fetchPolicy(signal);
        if (!policy.enabled || !policy.selfServiceCodes) {
          state = applyCode(policy, null);
          return state;
        }
        // The code, statistics, and lists are independent reads; running them
        // together keeps the invite center to one round trip of latency.
        const [code, statistics, records, rewards] = await Promise.all([
          gateway.fetchMyInviteCode(signal),
          gateway.fetchStatistics(signal).catch(() => null),
          gateway.listInviteRecords(1, pageSize, signal).catch(() => ({ items: [], total: 0 })),
          gateway.listRewards(1, pageSize, signal).catch(() => ({ items: [], total: 0 })),
        ]);
        state = {
          ...applyCode(policy, code),
          statistics,
          records: records.items,
          rewards: rewards.items,
        };
        return state;
      } catch (error) {
        return failWith(normalizeSdkworkIamInviteError(error));
      }
    },

    getState() {
      return state;
    },

    async validateCode(raw, signal) {
      const parsed = parseSdkworkIamInviteCode(raw);
      if (!parsed.ok) {
        return { ok: false, format: parsed.format };
      }
      try {
        const validation = await gateway.validateCode(parsed.canonical, signal);
        if (validation.valid) {
          return { ok: true, canonical: parsed.canonical };
        }
        return {
          ok: false,
          reason: coerceReason(validation.reason),
        };
      } catch (error) {
        return { ok: false, reason: normalizeSdkworkIamInviteError(error) };
      }
    },

    async claim(raw, signal) {
      const parsed = parseSdkworkIamInviteCode(raw);
      if (!parsed.ok) {
        throw new InviteError('invite_code_malformed', parsed.format);
      }
      try {
        const claimed = await gateway.claimInvite(parsed.canonical, signal);
        // Refresh only the reward history: the roster belongs to the inviter, not
        // to the invitee who just joined.
        const rewards = await gateway
          .listRewards(1, pageSize, signal)
          .catch(() => ({ items: [], total: 0 }));
        state = { ...state, rewards: rewards.items, error: null };
        return claimed;
      } catch (error) {
        const reason = normalizeSdkworkIamInviteError(error);
        state = { ...state, error: reason };
        throw new InviteError(reason);
      }
    },

    shareLink() {
      return state.shareUrl;
    },

    resolveLandingCode(url) {
      const raw = readSdkworkIamInviteCodeFromUrl(url);
      if (raw === null) {
        return null;
      }
      const parsed = parseSdkworkIamInviteCode(raw);
      return parsed.ok ? parsed.canonical : null;
    },
  };

  return controller;
}
