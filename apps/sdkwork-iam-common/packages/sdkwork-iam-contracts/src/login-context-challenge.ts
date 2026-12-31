import { isBlank, trim } from '@sdkwork/utils';
import {
  isLoginEligibleOrganizationId,
  PLATFORM_ORGANIZATION_ID,
} from './login-context.ts';

export type IamLoginContextSelectionChallengeType =
  | 'LOGIN_CONTEXT_SELECTION'
  | 'ORGANIZATION_SELECTION';

export interface IamLoginContextSelectionOption {
  displayName?: string;
  loginScope: 'TENANT' | 'ORGANIZATION';
  organizationId?: string;
  requiresOrganizationSelection?: boolean;
}

export interface IamLoginContextOrganizationChoice {
  displayName?: string;
  membershipKind?: string;
  name?: string;
  organizationId: string;
  tenantId?: string;
  verificationStatus?: string;
  [key: string]: unknown;
}

export interface IamLoginContextSelectionChallenge {
  challengeType: IamLoginContextSelectionChallengeType;
  continuationToken: string;
  expiresAt?: number | string;
  options?: IamLoginContextSelectionOption[];
  organizations: IamLoginContextOrganizationChoice[];
  [key: string]: unknown;
}

function optionalString(value: unknown): string | undefined {
  const normalized = typeof value === 'string' ? trim(value) : '';
  return isBlank(normalized) ? undefined : normalized;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value);
}

function normalizeLoginContextSelectionOption(
  value: unknown,
): IamLoginContextSelectionOption | undefined {
  if (!isRecord(value)) {
    return undefined;
  }

  const loginScope = optionalString(value.loginScope) || optionalString(value.login_scope);
  if (loginScope !== 'TENANT' && loginScope !== 'ORGANIZATION') {
    return undefined;
  }

  const displayName = optionalString(value.displayName) || optionalString(value.display_name);
  const organizationId = optionalString(value.organizationId) || optionalString(value.organization_id);

  return {
    loginScope,
    ...(displayName ? { displayName } : {}),
    ...(organizationId ? { organizationId } : {}),
    ...(value.requiresOrganizationSelection === true
      || value.requires_organization_selection === true
      ? { requiresOrganizationSelection: true }
      : {}),
  };
}

function normalizeLoginContextOrganizationChoice(
  value: unknown,
): IamLoginContextOrganizationChoice | undefined {
  if (!isRecord(value)) {
    return undefined;
  }

  const organizationId =
    optionalString(value.organizationId)
    || optionalString(value.organization_id)
    || optionalString(value.id);
  if (!organizationId || !isLoginEligibleOrganizationId(organizationId)) {
    return undefined;
  }

  const displayName = optionalString(value.displayName) || optionalString(value.display_name);
  const membershipKind = optionalString(value.membershipKind) || optionalString(value.membership_kind);
  const name = optionalString(value.name);
  const tenantId = optionalString(value.tenantId) || optionalString(value.tenant_id);
  const verificationStatus =
    optionalString(value.verificationStatus) || optionalString(value.verification_status);

  return {
    organizationId,
    ...(displayName ? { displayName } : {}),
    ...(membershipKind ? { membershipKind } : {}),
    ...(name ? { name } : {}),
    ...(tenantId ? { tenantId } : {}),
    ...(verificationStatus ? { verificationStatus } : {}),
  };
}

export function normalizeIamLoginContextSelectionChallenge(
  value: unknown,
): IamLoginContextSelectionChallenge | undefined {
  if (!isRecord(value)) {
    return undefined;
  }

  const challengeType = optionalString(value.challengeType) || optionalString(value.challenge_type);
  if (challengeType !== 'LOGIN_CONTEXT_SELECTION' && challengeType !== 'ORGANIZATION_SELECTION') {
    return undefined;
  }

  const continuationToken =
    optionalString(value.continuationToken) || optionalString(value.continuation_token);
  if (!continuationToken) {
    return undefined;
  }

  const organizations = Array.isArray(value.organizations)
    ? value.organizations
        .map(normalizeLoginContextOrganizationChoice)
        .filter((organization): organization is IamLoginContextOrganizationChoice => Boolean(organization))
    : [];

  const options = Array.isArray(value.options)
    ? value.options
        .map(normalizeLoginContextSelectionOption)
        .filter((option): option is IamLoginContextSelectionOption => Boolean(option))
    : undefined;

  const expiresAt =
    typeof value.expiresAt === 'number' || typeof value.expiresAt === 'string'
      ? value.expiresAt
      : optionalString(value.expiresAt);

  return {
    challengeType,
    continuationToken,
    organizations,
    ...(expiresAt !== undefined ? { expiresAt } : {}),
    ...(options && options.length > 0 ? { options } : {}),
  };
}

export function isIamLoginContextSelectionChallenge(
  value: unknown,
): value is IamLoginContextSelectionChallenge {
  return normalizeIamLoginContextSelectionChallenge(value) !== undefined;
}

export function buildPersonalLoginContextSelectionBody(
  continuationToken: string,
): Record<string, string> {
  return {
    continuationToken: trim(continuationToken),
    loginScope: 'TENANT',
    organizationId: PLATFORM_ORGANIZATION_ID,
  };
}

export function buildOrganizationLoginContextSelectionBody(
  continuationToken: string,
  organizationId: string,
): Record<string, string> {
  const normalizedOrganizationId = trim(organizationId);
  if (!isLoginEligibleOrganizationId(normalizedOrganizationId)) {
    throw new Error('organization id is required for organization login');
  }

  return {
    continuationToken: trim(continuationToken),
    loginScope: 'ORGANIZATION',
    organizationId: normalizedOrganizationId,
  };
}

/**
 * Builds the organization continuation body from a full login-context
 * challenge and a caller-supplied organization id.
 *
 * Login surfaces render `challenge.organizations` but some keep the chosen id
 * on a local selection state that is still empty when the click handler runs.
 * Passing the challenge here lets the helper fall back to the challenge's
 * organization options (which always carry a real id) instead of submitting an
 * empty `organizationId` that the server rejects with
 * `iam_organization_required`.
 */
export function buildChallengeOrganizationLoginContextSelectionBody(
  continuationToken: string,
  organizationId: string | null | undefined,
  challenge: Pick<IamLoginContextSelectionChallenge, 'organizations' | 'options'> | null | undefined,
): Record<string, string> {
  const selected = trim(organizationId ?? '');
  if (isLoginEligibleOrganizationId(selected)) {
    return buildOrganizationLoginContextSelectionBody(continuationToken, selected);
  }

  const optionOrganizationIds = (challenge?.options ?? [])
    .filter((option) => option.loginScope === 'ORGANIZATION')
    .map((option) => trim(option.organizationId ?? ''))
    .filter((candidate) => isLoginEligibleOrganizationId(candidate));
  const organizationIds = (challenge?.organizations ?? [])
    .map((organization) => trim(organization.organizationId))
    .filter((candidate) => isLoginEligibleOrganizationId(candidate));
  const fallback = optionOrganizationIds.length === 1
    ? optionOrganizationIds[0]
    : organizationIds.length === 1
      ? organizationIds[0]
      : undefined;
  if (!fallback) {
    throw new Error('organization id is required for organization login');
  }

  return buildOrganizationLoginContextSelectionBody(continuationToken, fallback);
}

export function buildTenantCurrentSessionUpdateBody(): Record<string, string> {
  return {
    loginScope: 'TENANT',
    organizationId: PLATFORM_ORGANIZATION_ID,
  };
}
