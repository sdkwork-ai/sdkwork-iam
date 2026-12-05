import { describe, expect, it } from 'vitest';

import {
  buildSdkworkIamInviteShareLink,
  isTerminalInviteReason,
  normalizeSdkworkIamInviteCode,
  parseSdkworkIamInviteCode,
  presentSdkworkIamInviteCode,
  readSdkworkIamInviteChannelFromUrl,
  readSdkworkIamInviteCodeFromUrl,
  SDKWORK_IAM_INVITE_CODE_ALPHABET,
} from '../src/index.ts';

/** Computes a valid code for a payload, mirroring the server checksum. */
function codeFor(payload: string): string {
  let accumulator = 0;
  for (let index = 0; index < payload.length; index += 1) {
    accumulator = (accumulator + (index + 1) * (payload.charCodeAt(index) % 32)) % 32;
  }
  return payload + SDKWORK_IAM_INVITE_CODE_ALPHABET[accumulator];
}

describe('invite code alphabet', () => {
  it('is 32 unique symbols with the ambiguous letters excluded', () => {
    expect(SDKWORK_IAM_INVITE_CODE_ALPHABET).toHaveLength(32);
    expect(new Set(SDKWORK_IAM_INVITE_CODE_ALPHABET).size).toBe(32);
    for (const banned of ['0', 'O', '1', 'I']) {
      expect(SDKWORK_IAM_INVITE_CODE_ALPHABET).not.toContain(banned);
    }
  });

  it('keeps L because it is a real symbol', () => {
    expect(SDKWORK_IAM_INVITE_CODE_ALPHABET).toContain('L');
  });
});

describe('normalizeSdkworkIamInviteCode', () => {
  it('folds case and strips grouping separators', () => {
    expect(normalizeSdkworkIamInviteCode(' abcd-efgh_LM ')).toBe('ABCDEFGHLM');
    expect(normalizeSdkworkIamInviteCode('ABCD.EFGH/LM')).toBe('ABCDEFGHLM');
    expect(normalizeSdkworkIamInviteCode('ABCD\u200BEFGHLM')).toBe('ABCDEFGHLM');
  });

  it('does not remap a real alphabet symbol', () => {
    // `L` exists in the alphabet, so folding it onto another symbol would
    // silently corrupt a valid code.
    expect(normalizeSdkworkIamInviteCode('l')).toBe('L');
  });

  it('leaves excluded ambiguous characters untouched for the parser', () => {
    expect(normalizeSdkworkIamInviteCode('0oi1')).toBe('0OI1');
  });
});

describe('parseSdkworkIamInviteCode', () => {
  it('accepts a well-formed code regardless of presentation', () => {
    const canonical = codeFor('ABCDEFGL');
    expect(parseSdkworkIamInviteCode(canonical)).toEqual({ ok: true, canonical });
    expect(parseSdkworkIamInviteCode(presentSdkworkIamInviteCode(canonical).toLowerCase())).toEqual({
      ok: true,
      canonical,
    });
  });

  it('rejects an empty value', () => {
    expect(parseSdkworkIamInviteCode('   ')).toEqual({ ok: false, format: 'empty' });
    expect(parseSdkworkIamInviteCode('---')).toEqual({ ok: false, format: 'empty' });
  });

  it('rejects excluded ambiguous characters', () => {
    for (const value of ['ABCDOEFG2Q', 'ABCD0EFG2Q', 'ABCDIEFG2Q', 'ABCD1EFG2Q']) {
      expect(parseSdkworkIamInviteCode(value)).toEqual({
        ok: false,
        format: 'non_alphabet_symbol',
      });
    }
  });

  it('rejects values outside the supported length', () => {
    expect(parseSdkworkIamInviteCode('ABCD')).toEqual({ ok: false, format: 'too_short' });
    expect(parseSdkworkIamInviteCode('A'.repeat(26))).toEqual({ ok: false, format: 'too_long' });
  });

  it('detects a single-character typo via the checksum', () => {
    const canonical = codeFor('ABCDEFGL');
    const typo = `${canonical[0] === 'A' ? 'B' : 'A'}${canonical.slice(1)}`;
    expect(parseSdkworkIamInviteCode(typo)).toEqual({ ok: false, format: 'checksum_mismatch' });
  });

  it('detects an adjacent transposition via the positional checksum', () => {
    const canonical = codeFor('ABCDEFGL');
    if (canonical[0] !== canonical[1]) {
      const swapped = `${canonical[1]}${canonical[0]}${canonical.slice(2)}`;
      expect(parseSdkworkIamInviteCode(swapped)).toEqual({
        ok: false,
        format: 'checksum_mismatch',
      });
    }
  });
});

describe('presentSdkworkIamInviteCode', () => {
  it('groups every four symbols', () => {
    expect(presentSdkworkIamInviteCode('ABCDEFGHIJ')).toBe('ABCD-EFGH-IJ');
  });

  it('round-trips through normalization', () => {
    const canonical = codeFor('ABCDEFGL');
    expect(normalizeSdkworkIamInviteCode(presentSdkworkIamInviteCode(canonical))).toBe(canonical);
  });
});

describe('buildSdkworkIamInviteShareLink', () => {
  it('carries the canonical code, channel, and campaign', () => {
    const link = buildSdkworkIamInviteShareLink({
      inviteLandingUrl: 'https://iam.example.com/invite',
      canonicalCode: 'ABCDEFGQ',
      channel: 'h5',
      campaign: 'spring',
    });
    const parsed = new URL(link);
    expect(parsed.pathname).toBe('/invite');
    expect(parsed.searchParams.get('invite')).toBe('ABCDEFGQ');
    expect(parsed.searchParams.get('channel')).toBe('h5');
    expect(parsed.searchParams.get('campaign')).toBe('spring');
  });

  it('preserves an existing query and replaces duplicate invite parameters', () => {
    const link = buildSdkworkIamInviteShareLink({
      inviteLandingUrl: 'https://iam.example.com/invite?locale=zh-CN&invite=STALE',
      canonicalCode: 'ABCDEFGQ',
    });
    const parsed = new URL(link);
    expect(parsed.searchParams.get('locale')).toBe('zh-CN');
    expect(parsed.searchParams.getAll('invite')).toEqual(['ABCDEFGQ']);
  });

  it('omits an unknown channel and a blank campaign', () => {
    const link = buildSdkworkIamInviteShareLink({
      inviteLandingUrl: 'https://iam.example.com/invite',
      canonicalCode: 'ABCDEFGQ',
      channel: 'unknown',
      campaign: '   ',
    });
    const parsed = new URL(link);
    expect(parsed.searchParams.has('channel')).toBe(false);
    expect(parsed.searchParams.has('campaign')).toBe(false);
  });

  it('rejects a relative landing URL', () => {
    expect(() =>
      buildSdkworkIamInviteShareLink({
        inviteLandingUrl: '/invite',
        canonicalCode: 'ABCDEFGQ',
      }),
    ).toThrow(/absolute http\(s\)/u);
  });

  it('rejects a non-http scheme', () => {
    expect(() =>
      buildSdkworkIamInviteShareLink({
        inviteLandingUrl: 'javascript:alert(1)',
        canonicalCode: 'ABCDEFGQ',
      }),
    ).toThrow(/absolute http\(s\)/u);
  });
});

describe('reading a landing URL', () => {
  it('reads both parameter spellings', () => {
    expect(readSdkworkIamInviteCodeFromUrl('https://x.test/i?invite=ABC')).toBe('ABC');
    expect(readSdkworkIamInviteCodeFromUrl('https://x.test/i?inviteCode=ABC')).toBe('ABC');
  });

  it('returns null for a missing or unparsable URL', () => {
    expect(readSdkworkIamInviteCodeFromUrl('https://x.test/i')).toBeNull();
    expect(readSdkworkIamInviteCodeFromUrl('not a url')).toBeNull();
  });

  it('maps an unknown channel onto unknown', () => {
    expect(readSdkworkIamInviteChannelFromUrl('https://x.test/i?channel=mini_program')).toBe(
      'mini_program',
    );
    expect(readSdkworkIamInviteChannelFromUrl('https://x.test/i?channel=carrier-pigeon')).toBe(
      'unknown',
    );
    expect(readSdkworkIamInviteChannelFromUrl('bogus')).toBe('unknown');
  });
});

describe('isTerminalInviteReason', () => {
  it('classifies retryable and terminal reasons', () => {
    expect(isTerminalInviteReason('invite_code_not_found')).toBe(true);
    expect(isTerminalInviteReason('invite_bound_to_another_inviter')).toBe(true);
    expect(isTerminalInviteReason('invite_rate_limited')).toBe(false);
    expect(isTerminalInviteReason('invite_reward_dispatch_failed')).toBe(false);
  });
});
