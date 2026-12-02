import { describe, expect, it } from 'vitest';

import {
  buildChallengeOrganizationLoginContextSelectionBody,
  buildOrganizationLoginContextSelectionBody,
  buildPersonalLoginContextSelectionBody,
  normalizeIamLoginContextSelectionChallenge,
  // Authored source, not the stale gitignored `login-context-challenge.js`
  // left next to it by an older `tsc` run: that artifact shadows the module and
  // silently drops every helper added after it was generated.
} from '../src/login-context-challenge.ts';

describe('iam login context challenge helpers', () => {
  it('normalizes login context selection challenge and filters platform organization choices', () => {
    const challenge = normalizeIamLoginContextSelectionChallenge({
      challengeType: 'LOGIN_CONTEXT_SELECTION',
      continuationToken: 'continue-1',
      options: [{ loginScope: 'TENANT', organizationId: '0', displayName: 'Personal account' }],
      organizations: [
        { organizationId: '0', displayName: 'Root Organization' },
        { organizationId: 'org-1', displayName: 'Org One' },
      ],
    });

    expect(challenge).toMatchObject({
      challengeType: 'LOGIN_CONTEXT_SELECTION',
      continuationToken: 'continue-1',
      organizations: [{ organizationId: 'org-1', displayName: 'Org One' }],
    });
  });

  it('builds personal and organization continuation bodies', () => {
    expect(buildPersonalLoginContextSelectionBody(' continue-1 ')).toEqual({
      continuationToken: 'continue-1',
      loginScope: 'TENANT',
      organizationId: '0',
    });
    expect(buildOrganizationLoginContextSelectionBody('continue-1', 'org-1')).toEqual({
      continuationToken: 'continue-1',
      loginScope: 'ORGANIZATION',
      organizationId: 'org-1',
    });
    expect(() => buildOrganizationLoginContextSelectionBody('continue-1', '0')).toThrow(
      'organization id is required for organization login',
    );
  });

  it('falls back to the single organization on the challenge when the selection is empty', () => {
    const challenge = normalizeIamLoginContextSelectionChallenge({
      challengeType: 'LOGIN_CONTEXT_SELECTION',
      continuationToken: 'continue-1',
      options: [
        { loginScope: 'TENANT', organizationId: '0', displayName: 'Personal account' },
        { loginScope: 'ORGANIZATION', organizationId: 'org-1', displayName: 'Org One' },
      ],
      organizations: [{ organizationId: 'org-1', displayName: 'Org One' }],
    });

    expect(
      buildChallengeOrganizationLoginContextSelectionBody('continue-1', '', challenge),
    ).toEqual({
      continuationToken: 'continue-1',
      loginScope: 'ORGANIZATION',
      organizationId: 'org-1',
    });
    expect(
      buildChallengeOrganizationLoginContextSelectionBody('continue-1', 'org-9', challenge),
    ).toEqual({
      continuationToken: 'continue-1',
      loginScope: 'ORGANIZATION',
      organizationId: 'org-9',
    });
  });

  it('still refuses an ambiguous organization fallback', () => {
    const challenge = normalizeIamLoginContextSelectionChallenge({
      challengeType: 'LOGIN_CONTEXT_SELECTION',
      continuationToken: 'continue-1',
      organizations: [
        { organizationId: 'org-1', displayName: 'Org One' },
        { organizationId: 'org-2', displayName: 'Org Two' },
      ],
    });

    expect(() =>
      buildChallengeOrganizationLoginContextSelectionBody('continue-1', '', challenge),
    ).toThrow('organization id is required for organization login');
  });
});
