import { isBlank, trim } from '@sdkwork/utils';

export const PLATFORM_ORGANIZATION_ID = '0' as const;

export type IamLoginScope = 'TENANT' | 'ORGANIZATION';

export function isPlatformOrganizationId(value: unknown): boolean {
  return typeof value === 'string' && trim(value) === PLATFORM_ORGANIZATION_ID;
}

export function normalizeLoginOrganizationClaim(value: unknown): string {
  if (value === null || value === undefined) {
    return PLATFORM_ORGANIZATION_ID;
  }

  const normalized = typeof value === 'string' ? trim(value) : '';
  if (isBlank(normalized) || normalized === PLATFORM_ORGANIZATION_ID) {
    return PLATFORM_ORGANIZATION_ID;
  }

  return normalized;
}

export function isLoginEligibleOrganizationId(value: unknown): boolean {
  return typeof value === 'string' && !isBlank(value) && !isPlatformOrganizationId(value);
}

export function normalizeIamLoginScope(value: unknown): IamLoginScope | undefined {
  const normalized = typeof value === 'string' ? trim(value).toUpperCase() : '';
  return normalized === 'TENANT' || normalized === 'ORGANIZATION' ? normalized : undefined;
}

export function resolveSessionLoginScope(input: {
  loginScope?: unknown;
  organizationId?: unknown;
} | null | undefined): IamLoginScope {
  const loginScope = normalizeIamLoginScope(input?.loginScope);
  return loginScope === 'ORGANIZATION'
    && isLoginEligibleOrganizationId(input?.organizationId)
    ? 'ORGANIZATION'
    : 'TENANT';
}

export const SDKWORK_IAM_ORGANIZATION_LOGIN_REQUIRED_CODE = 'iam_organization_login_required' as const;

/**
 * Backend rejection code for an enterprise login whose account has no active
 * organization membership (`iam_enterprise_membership_required` from the IAM
 * app-api). Frontends map it to the same localized organization-required
 * prompt as the client-side organization gate.
 */
export const SDKWORK_IAM_ENTERPRISE_MEMBERSHIP_REQUIRED_CODE =
  'iam_enterprise_membership_required' as const;

export class SdkworkIamOrganizationLoginRequiredError extends Error {
  readonly code = SDKWORK_IAM_ORGANIZATION_LOGIN_REQUIRED_CODE;

  constructor() {
    super(
      'Signed in with a personal account, but this application requires an organization session. '
      + 'If you belong to an organization, sign in again or contact your administrator. '
      + 'If you do not, ask an administrator to add you to an active organization.',
    );
    this.name = 'SdkworkIamOrganizationLoginRequiredError';
  }
}

export function assertIamSessionLoginScope(
  context: { loginScope?: unknown; organizationId?: unknown } | null | undefined,
  requiredLoginScope?: IamLoginScope,
): void {
  if (requiredLoginScope !== 'ORGANIZATION') {
    return;
  }
  if (resolveSessionLoginScope(context) !== 'ORGANIZATION') {
    throw new SdkworkIamOrganizationLoginRequiredError();
  }
}

export function resolveSessionOrganizationId(input: {
  loginScope?: unknown;
  organizationId?: unknown;
}): string {
  const loginScope = typeof input.loginScope === 'string'
    ? trim(input.loginScope).toUpperCase()
    : '';
  if (loginScope === 'TENANT') {
    return PLATFORM_ORGANIZATION_ID;
  }

  return normalizeLoginOrganizationClaim(input.organizationId);
}
