import { describe, expect, it, vi } from 'vitest';

import {
  createSdkworkIamInviteController,
  formatSdkworkIamInviteMessage,
  inviteRejectMessageKey,
  normalizeSdkworkIamInviteError,
  SdkworkIamInviteError,
  sdkworkIamInviteEnUsMessages,
  sdkworkIamInviteZhCnMessages,
  SDKWORK_IAM_INVITE_MESSAGE_KEYS,
  SDKWORK_IAM_INVITE_CODE_ALPHABET,
  type SdkworkIamInviteGateway,
  type SdkworkIamInvitePolicy,
} from '../src/index.ts';

function codeFor(payload: string): string {
  let accumulator = 0;
  for (let index = 0; index < payload.length; index += 1) {
    accumulator = (accumulator + (index + 1) * (payload.charCodeAt(index) % 32)) % 32;
  }
  return payload + SDKWORK_IAM_INVITE_CODE_ALPHABET[accumulator];
}

const CANONICAL = codeFor('ABCDEFGL');

const POLICY_ON: SdkworkIamInvitePolicy = {
  enabled: true,
  codeRequired: true,
  selfServiceCodes: true,
  rewardsEnabled: true,
};

function gateway(overrides: Partial<SdkworkIamInviteGateway> = {}): SdkworkIamInviteGateway {
  return {
    fetchPolicy: vi.fn(async () => POLICY_ON),
    validateCode: vi.fn(async () => ({
      valid: true,
      normalizedCode: CANONICAL,
      reason: '',
    })),
    fetchMyInviteCode: vi.fn(async () => ({
      inviteCode: CANONICAL,
      status: 'active' as const,
      maxUses: 5,
      usedCount: 1,
      remainingUses: 4,
      expiresAt: null,
    })),
    claimInvite: vi.fn(async () => ({ bound: true, alreadyBound: false, grants: [] })),
    fetchStatistics: vi.fn(async () => ({
      invitedCount: 1,
      grantCount: 1,
      settledGrantCount: 1,
    })),
    listInviteRecords: vi.fn(async () => ({
      items: [
        {
          bindingId: 'b1',
          inviteeUserId: 'u9',
          channel: 'h5' as const,
          status: 'bound' as const,
          boundAt: '2026-01-01T00:00:00Z',
        },
      ],
      total: 1,
    })),
    listRewards: vi.fn(async () => ({
      items: [
        {
          grantId: 'g1',
          rewardType: 'points',
          amount: '100',
          status: 'settled' as const,
          createdAt: '2026-01-01T00:00:00Z',
        },
      ],
      total: 1,
    })),
    ...overrides,
  };
}

function controller(port: SdkworkIamInviteGateway) {
  return createSdkworkIamInviteController({
    gateway: port,
    options: {
      inviteLandingUrl: 'https://iam.example.com/invite',
      channel: 'pc',
    },
  });
}

describe('invite controller: construction', () => {
  it('requires an invite landing URL', () => {
    expect(() =>
      createSdkworkIamInviteController({
        gateway: gateway(),
        options: { inviteLandingUrl: '  ' },
      }),
    ).toThrow(/inviteLandingUrl is required/u);
  });

  it('starts in the loading stage', () => {
    expect(controller(gateway()).getState().stage).toBe('loading');
  });
});

describe('invite controller: load', () => {
  it('produces a ready state with a code, share link, and lists', async () => {
    const port = gateway();
    const state = await controller(port).load();
    expect(state.stage).toBe('ready');
    expect(state.canonicalCode).toBe(CANONICAL);
    expect(state.displayCode).toBe(
      CANONICAL.match(/.{1,4}/gu)?.join('-'),
    );
    expect(state.shareUrl).toContain(`invite=${CANONICAL}`);
    expect(state.remainingUses).toBe(4);
    expect(state.records).toHaveLength(1);
    expect(state.rewards).toHaveLength(1);
    expect(state.statistics?.invitedCount).toBe(1);
    expect(state.error).toBeNull();
  });

  it('reports the disabled stage when the program is off', async () => {
    const port = gateway({
      fetchPolicy: vi.fn(async () => ({ ...POLICY_ON, enabled: false })),
    });
    const state = await controller(port).load();
    expect(state.stage).toBe('disabled');
    expect(state.canonicalCode).toBeNull();
    // A disabled program must not spend a code request.
    expect(port.fetchMyInviteCode).not.toHaveBeenCalled();
  });

  it('reports the restricted stage when self-service codes are off', async () => {
    const port = gateway({
      fetchPolicy: vi.fn(async () => ({ ...POLICY_ON, selfServiceCodes: false })),
    });
    const state = await controller(port).load();
    expect(state.stage).toBe('restricted');
    expect(port.fetchMyInviteCode).not.toHaveBeenCalled();
  });

  it('still renders the code when the optional lists fail', async () => {
    const port = gateway({
      fetchStatistics: vi.fn(async () => {
        throw new Error('stats down');
      }),
      listInviteRecords: vi.fn(async () => {
        throw new Error('records down');
      }),
      listRewards: vi.fn(async () => {
        throw new Error('rewards down');
      }),
    });
    const state = await controller(port).load();
    expect(state.stage).toBe('ready');
    expect(state.canonicalCode).toBe(CANONICAL);
    expect(state.records).toEqual([]);
    expect(state.rewards).toEqual([]);
    expect(state.statistics).toBeNull();
  });

  it('surfaces a policy failure as an error state', async () => {
    const port = gateway({
      fetchPolicy: vi.fn(async () => {
        throw new SdkworkIamInviteError('invite_unavailable');
      }),
    });
    const state = await controller(port).load();
    expect(state.stage).toBe('error');
    expect(state.error).toBe('invite_unavailable');
    expect(state.loading).toBe(false);
  });
});

describe('invite controller: validateCode', () => {
  it('rejects a malformed code without a request', async () => {
    const port = gateway();
    const result = await controller(port).validateCode('1234');
    expect(result).toEqual({ ok: false, format: 'non_alphabet_symbol' });
    expect(port.validateCode).not.toHaveBeenCalled();
  });

  it('returns the canonical code when the server accepts it', async () => {
    const result = await controller(gateway()).validateCode(CANONICAL.toLowerCase());
    expect(result).toEqual({ ok: true, canonical: CANONICAL });
  });

  it('passes through a server rejection reason', async () => {
    const port = gateway({
      validateCode: vi.fn(async () => ({
        valid: false,
        normalizedCode: CANONICAL,
        reason: 'invite_code_inactive',
      })),
    });
    const result = await controller(port).validateCode(CANONICAL);
    expect(result).toEqual({ ok: false, reason: 'invite_code_inactive' });
  });

  it('collapses an unknown reason token onto invite_unavailable', async () => {
    const port = gateway({
      validateCode: vi.fn(async () => ({
        valid: false,
        normalizedCode: CANONICAL,
        reason: 'something-new',
      })),
    });
    const result = await controller(port).validateCode(CANONICAL);
    expect(result).toEqual({ ok: false, reason: 'invite_unavailable' });
  });
});

describe('invite controller: claim', () => {
  it('rejects a malformed code before dispatching', async () => {
    const port = gateway();
    await expect(controller(port).claim('ABCD')).rejects.toBeInstanceOf(SdkworkIamInviteError);
    expect(port.claimInvite).not.toHaveBeenCalled();
  });

  it('binds and refreshes the reward history', async () => {
    const port = gateway();
    const result = await controller(port).claim(CANONICAL);
    expect(result.bound).toBe(true);
    expect(port.claimInvite).toHaveBeenCalledWith(CANONICAL, undefined);
    expect(port.listRewards).toHaveBeenCalled();
  });

  it('records the rejection reason on the state and rethrows', async () => {
    const port = gateway({
      claimInvite: vi.fn(async () => {
        throw new SdkworkIamInviteError('invite_bound_to_another_inviter');
      }),
    });
    const subject = controller(port);
    await expect(subject.claim(CANONICAL)).rejects.toMatchObject({
      reason: 'invite_bound_to_another_inviter',
    });
    expect(subject.getState().error).toBe('invite_bound_to_another_inviter');
  });
});

describe('invite controller: landing and share', () => {
  it('resolves a landing code only when it is well formed', async () => {
    const subject = controller(gateway());
    expect(subject.resolveLandingCode(`https://iam.example.com/invite?invite=${CANONICAL}`)).toBe(
      CANONICAL,
    );
    expect(subject.resolveLandingCode('https://iam.example.com/invite?invite=ABCD')).toBeNull();
    expect(subject.resolveLandingCode('https://iam.example.com/invite')).toBeNull();
  });

  it('exposes the share link only after a code is loaded', async () => {
    const subject = controller(gateway());
    expect(subject.shareLink()).toBeNull();
    await subject.load();
    expect(subject.shareLink()).toContain(`invite=${CANONICAL}`);
  });
});

describe('normalizeSdkworkIamInviteError', () => {
  it('reads the reason off a typed error', () => {
    expect(normalizeSdkworkIamInviteError(new SdkworkIamInviteError('invite_rate_limited'))).toBe(
      'invite_rate_limited',
    );
  });

  it('reads the reason off a plain object', () => {
    expect(normalizeSdkworkIamInviteError({ reason: 'invite_code_inactive' })).toBe(
      'invite_code_inactive',
    );
  });

  it('falls back for anything else', () => {
    expect(normalizeSdkworkIamInviteError(new Error('boom'))).toBe('invite_unavailable');
    expect(normalizeSdkworkIamInviteError(null)).toBe('invite_unavailable');
    expect(normalizeSdkworkIamInviteError({ reason: 'unknown-token' })).toBe('invite_unavailable');
  });
});

describe('invite copy', () => {
  it('has a zh-CN and en-US string for every key', () => {
    for (const key of SDKWORK_IAM_INVITE_MESSAGE_KEYS) {
      expect(sdkworkIamInviteZhCnMessages[key]?.length ?? 0).toBeGreaterThan(0);
      expect(sdkworkIamInviteEnUsMessages[key]?.length ?? 0).toBeGreaterThan(0);
    }
  });

  it('exposes an error key for every rejection reason', () => {
    for (const reason of [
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
    ] as const) {
      const key = inviteRejectMessageKey(reason);
      expect(SDKWORK_IAM_INVITE_MESSAGE_KEYS).toContain(key);
      expect(sdkworkIamInviteZhCnMessages[key]).toBeTruthy();
      expect(sdkworkIamInviteEnUsMessages[key]).toBeTruthy();
    }
  });

  it('interpolates placeholders and leaves unknown ones intact', () => {
    expect(
      formatSdkworkIamInviteMessage('invite.code.remaining', sdkworkIamInviteEnUsMessages, {
        count: 3,
      }),
    ).toBe('3 uses left');
    expect(
      formatSdkworkIamInviteMessage('invite.code.remaining', sdkworkIamInviteEnUsMessages, {}),
    ).toBe('{{count}} uses left');
  });

  it('returns the key itself when the copy is missing', () => {
    expect(formatSdkworkIamInviteMessage('invite.title', {})).toBe('邀请好友');
  });
});
