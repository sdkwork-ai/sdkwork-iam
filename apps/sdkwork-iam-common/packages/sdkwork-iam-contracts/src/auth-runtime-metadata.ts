import { normalizeIamLoginScope, type IamLoginScope } from './login-context.ts';

export type SdkworkAuthLoginMethod = "emailCode" | "password" | "phoneCode" | "sessionBridge";
export type SdkworkAuthRegisterMethod = "email" | "phone" | "username";
export type SdkworkAuthRecoveryMethod = "email" | "phone";
export type SdkworkAuthOAuthProviderRegion = "mainland" | "overseas";
export type SdkworkAuthLoginEntryState = "LOCAL" | "SSO" | "UNAVAILABLE";

/**
 * The server-resolved login entry for the current application and environment.
 *
 * `LOCAL` uses the application's integrated SDKWork IAM login. `SSO` redirects
 * the login entry to the trusted authority origin before any local credential
 * form is rendered. `UNAVAILABLE` forbids both entries until the policy or
 * authority binding is repaired. The server remains the enforcement authority;
 * this value is the client routing and rendering contract.
 */
export interface SdkworkAuthLoginEntry {
  state: SdkworkAuthLoginEntryState;
  policyRevision?: string;
  ssoAuthorityId?: string;
  ssoAuthorityRevision?: string;
  ssoLoginOrigin?: string;
}

/**
 * The two account types the authentication surface can offer.
 *
 * `personal` is the platform (tenant-level) account. `enterprise` is an
 * organization-scoped account: the person signs in as a member of a verified
 * organization.
 */
export type SdkworkAuthAccountType = "personal" | "enterprise";

/**
 * Which account types this deployment offers for login and registration.
 *
 * A product runtime supplies this from its saved authentication settings. All
 * fields are optional in the source metadata so a product that never configured
 * the policy keeps the historical behavior (every channel open).
 */
export interface SdkworkAuthAccountScopePolicyConfig {
  personalLoginEnabled?: boolean;
  enterpriseLoginEnabled?: boolean;
  personalRegistrationEnabled?: boolean;
  enterpriseRegistrationEnabled?: boolean;
}

/** The resolved, always-present account-type policy. */
export interface SdkworkAuthResolvedAccountScopePolicy
  extends Required<SdkworkAuthAccountScopePolicyConfig> {}

export interface SdkworkAuthVerificationPolicyConfig {
  emailCodeLoginEnabled?: boolean;
  emailRegistrationVerificationRequired?: boolean;
  phoneCodeLoginEnabled?: boolean;
  phoneRegistrationVerificationRequired?: boolean;
  oauthLoginEnabled?: boolean;
}

export interface SdkworkAuthRuntimeConfig {
  accountScopePolicy?: SdkworkAuthResolvedAccountScopePolicy;
  loginEntry?: SdkworkAuthLoginEntry;
  loginMethods?: SdkworkAuthLoginMethod[];
  oauthLoginEnabled?: boolean;
  oauthProviderRegion?: SdkworkAuthOAuthProviderRegion;
  oauthProviders?: string[];
  sdkworkOAuthProviderEnabled?: boolean;
  qrLoginEnabled?: boolean;
  recoveryMethods?: SdkworkAuthRecoveryMethod[];
  registerMethods?: SdkworkAuthRegisterMethod[];
  requiredLoginScope?: IamLoginScope;
  verificationPolicy?: SdkworkAuthVerificationPolicyConfig;
}

export interface SdkworkCanonicalAuthMetadataLike {
  accountScopePolicy?: SdkworkAuthAccountScopePolicyConfig;
  emailCodeLoginEnabled?: boolean;
  emailRegistrationVerificationRequired?: boolean;
  loginMethods?: readonly (string | undefined)[];
  loginEntry?: SdkworkAuthLoginEntry;
  oauthLoginEnabled?: boolean;
  oauthProviderRegion?: SdkworkAuthOAuthProviderRegion;
  oauthProviders?: readonly string[];
  phoneCodeLoginEnabled?: boolean;
  phoneRegistrationVerificationRequired?: boolean;
  providerKey?: string;
  qrLoginEnabled?: boolean;
  recoveryMethods?: readonly (string | undefined)[];
  registerMethods?: readonly (string | undefined)[];
  requiredLoginScope?: string;
  supportsLocalCredentials?: boolean;
  supportsSessionExchange?: boolean;
  sdkworkOAuthProviderEnabled?: boolean;
  verificationPolicy?: SdkworkAuthVerificationPolicyConfig;
}

export function isSdkworkAuthLoginMethod(value: string | undefined): value is SdkworkAuthLoginMethod {
  return value === "password"
    || value === "phoneCode"
    || value === "emailCode"
    || value === "sessionBridge";
}

export function isSdkworkAuthRegisterMethod(value: string | undefined): value is SdkworkAuthRegisterMethod {
  return value === "email" || value === "phone" || value === "username";
}

export function isSdkworkAuthRecoveryMethod(value: string | undefined): value is SdkworkAuthRecoveryMethod {
  return value === "email" || value === "phone";
}

export function isSdkworkAuthOAuthProviderRegion(
  value: string | undefined,
): value is SdkworkAuthOAuthProviderRegion {
  return value === "mainland" || value === "overseas";
}

export function resolveSdkworkAuthRuntimeConfigFromMetadata<
  TMetadata extends SdkworkCanonicalAuthMetadataLike,
>(
  authConfig?: TMetadata | null,
): SdkworkAuthRuntimeConfig {
  const verificationPolicy = resolveMetadataVerificationPolicy(authConfig);
  const loginMethods: NonNullable<SdkworkAuthRuntimeConfig["loginMethods"]> =
    authConfig?.loginMethods?.length
      ? authConfig.loginMethods
          .filter(isSdkworkAuthLoginMethod)
          .filter((method) => {
            if (method === "emailCode" && verificationPolicy.emailCodeLoginEnabled === false) {
              return false;
            }

            if (method === "phoneCode" && verificationPolicy.phoneCodeLoginEnabled === false) {
              return false;
            }

            return true;
          })
      : (() => {
          const resolvedLoginMethods: NonNullable<SdkworkAuthRuntimeConfig["loginMethods"]> = [];

          if (authConfig?.supportsLocalCredentials ?? true) {
            resolvedLoginMethods.push("password");
          }

          if (authConfig?.supportsSessionExchange) {
            resolvedLoginMethods.push("sessionBridge");
          }

          if (verificationPolicy.emailCodeLoginEnabled) {
            resolvedLoginMethods.push("emailCode");
          }

          if (verificationPolicy.phoneCodeLoginEnabled) {
            resolvedLoginMethods.push("phoneCode");
          }

          return resolvedLoginMethods.length > 0 ? resolvedLoginMethods : ["password"];
        })();
  const configuredRegisterMethods = authConfig?.registerMethods
    ?.filter(isSdkworkAuthRegisterMethod);
  // An explicit empty list disables registration; only an absent field falls
  // back to the legacy local-credentials default.
  const registerMethods: NonNullable<SdkworkAuthRuntimeConfig["registerMethods"]> =
    configuredRegisterMethods !== undefined
      ? configuredRegisterMethods
      : ((authConfig?.supportsLocalCredentials ?? true) ? ["email"] : []);
  const recoveryMethods: NonNullable<SdkworkAuthRuntimeConfig["recoveryMethods"]> =
    authConfig?.recoveryMethods?.filter(isSdkworkAuthRecoveryMethod) ?? [];

  const requiredLoginScope = normalizeIamLoginScope(authConfig?.requiredLoginScope);

  return {
    // Only a product that actually saved a policy gets one here: the presence of
    // the field is what makes the login page render the personal/enterprise
    // selector, and an unconfigured product must keep its historical surface.
    ...(authConfig?.accountScopePolicy
      ? { accountScopePolicy: resolveMetadataAccountScopePolicy(authConfig) }
      : {}),
    ...(isSdkworkAuthLoginEntry(authConfig?.loginEntry)
      ? { loginEntry: authConfig.loginEntry }
      : {}),
    loginMethods,
    ...(requiredLoginScope ? { requiredLoginScope } : {}),
    oauthLoginEnabled: authConfig?.oauthLoginEnabled ?? false,
    ...(authConfig?.oauthProviderRegion
      ? { oauthProviderRegion: authConfig.oauthProviderRegion }
      : {}),
    oauthProviders: authConfig?.oauthProviders ? [...authConfig.oauthProviders] : [],
    ...(typeof authConfig?.sdkworkOAuthProviderEnabled === "boolean"
      ? { sdkworkOAuthProviderEnabled: authConfig.sdkworkOAuthProviderEnabled }
      : {}),
    ...(typeof authConfig?.qrLoginEnabled === "boolean"
      ? { qrLoginEnabled: authConfig.qrLoginEnabled }
      : {}),
    recoveryMethods,
    registerMethods,
    ...(Object.keys(verificationPolicy).length > 0 ? { verificationPolicy } : {}),
  };
}

export function isSdkworkAuthLoginEntry(
  value: unknown,
): value is SdkworkAuthLoginEntry {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const state = (value as { state?: unknown }).state;
  return state === "LOCAL" || state === "SSO" || state === "UNAVAILABLE";
}

const DEFAULT_ACCOUNT_SCOPE_POLICY: SdkworkAuthResolvedAccountScopePolicy = {
  personalLoginEnabled: true,
  enterpriseLoginEnabled: true,
  personalRegistrationEnabled: true,
  enterpriseRegistrationEnabled: true,
};

/**
 * Resolves the account-type policy from canonical auth metadata.
 *
 * A missing or partially-specified policy falls back to "enabled" per field.
 * The one invalid combination — every login channel disabled — is preserved
 * as an explicit both-disabled result. Callers must render an unavailable
 * state; enabling a channel the operator disabled would hide a configuration
 * defect and can grant a login path the application policy forbids.
 *
 * Registration channels are effective only when their matching login channel
 * is enabled. This keeps the resolved policy self-consistent for every
 * renderer without letting a registration switch reopen a disabled channel.
 */
export function resolveSdkworkAuthAccountScopePolicy(
  value?: SdkworkAuthAccountScopePolicyConfig | null,
): SdkworkAuthResolvedAccountScopePolicy {
  const resolved: SdkworkAuthResolvedAccountScopePolicy = {
    personalLoginEnabled:
      value?.personalLoginEnabled ?? DEFAULT_ACCOUNT_SCOPE_POLICY.personalLoginEnabled,
    enterpriseLoginEnabled:
      value?.enterpriseLoginEnabled ?? DEFAULT_ACCOUNT_SCOPE_POLICY.enterpriseLoginEnabled,
    personalRegistrationEnabled:
      value?.personalRegistrationEnabled ?? DEFAULT_ACCOUNT_SCOPE_POLICY.personalRegistrationEnabled,
    enterpriseRegistrationEnabled:
      value?.enterpriseRegistrationEnabled
      ?? DEFAULT_ACCOUNT_SCOPE_POLICY.enterpriseRegistrationEnabled,
  };
  if (!resolved.personalLoginEnabled) {
    resolved.personalRegistrationEnabled = false;
  }
  if (!resolved.enterpriseLoginEnabled) {
    resolved.enterpriseRegistrationEnabled = false;
  }
  return resolved;
}

function resolveMetadataAccountScopePolicy<TMetadata extends SdkworkCanonicalAuthMetadataLike>(
  authConfig?: TMetadata | null,
): SdkworkAuthResolvedAccountScopePolicy {
  return resolveSdkworkAuthAccountScopePolicy(authConfig?.accountScopePolicy ?? null);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readOptionalBoolean(
  value: Record<string, unknown>,
  key: keyof SdkworkAuthAccountScopePolicyConfig,
): boolean | undefined {
  return typeof value[key] === "boolean" ? value[key] : undefined;
}

/**
 * Extracts the account-scope policy from a runtime metadata payload.
 *
 * The IAM runtime document carries `accountScopePolicy` at its root and under
 * `auth` for compatibility. A caller that already unwrapped the SDK envelope
 * passes that document here. Returns `undefined` when the document carries no
 * policy object, so a surface can distinguish "legacy/unconfigured" from an
 * explicitly both-disabled policy.
 */
export function resolveSdkworkAuthAccountScopePolicyFromRuntimeMetadata(
  value: unknown,
): SdkworkAuthResolvedAccountScopePolicy | undefined {
  if (!isRecord(value)) {
    return undefined;
  }
  const auth = isRecord(value.auth) ? value.auth : undefined;
  const policySource = isRecord(value.accountScopePolicy)
    ? value.accountScopePolicy
    : auth && isRecord(auth.accountScopePolicy)
      ? auth.accountScopePolicy
      : undefined;
  if (!policySource) {
    return undefined;
  }
  const personalLoginEnabled = readOptionalBoolean(policySource, "personalLoginEnabled");
  const enterpriseLoginEnabled = readOptionalBoolean(policySource, "enterpriseLoginEnabled");
  const personalRegistrationEnabled = readOptionalBoolean(policySource, "personalRegistrationEnabled");
  const enterpriseRegistrationEnabled = readOptionalBoolean(policySource, "enterpriseRegistrationEnabled");
  return resolveSdkworkAuthAccountScopePolicy({
    ...(personalLoginEnabled === undefined ? {} : { personalLoginEnabled }),
    ...(enterpriseLoginEnabled === undefined ? {} : { enterpriseLoginEnabled }),
    ...(personalRegistrationEnabled === undefined ? {} : { personalRegistrationEnabled }),
    ...(enterpriseRegistrationEnabled === undefined ? {} : { enterpriseRegistrationEnabled }),
  });
}

function resolveMetadataVerificationPolicy<TMetadata extends SdkworkCanonicalAuthMetadataLike>(
  authConfig?: TMetadata | null,
): SdkworkAuthVerificationPolicyConfig {
  return {
    ...(typeof authConfig?.verificationPolicy?.emailCodeLoginEnabled === "boolean"
      ? { emailCodeLoginEnabled: authConfig.verificationPolicy.emailCodeLoginEnabled }
      : typeof authConfig?.emailCodeLoginEnabled === "boolean"
        ? { emailCodeLoginEnabled: authConfig.emailCodeLoginEnabled }
        : {}),
    ...(typeof authConfig?.verificationPolicy?.emailRegistrationVerificationRequired === "boolean"
      ? { emailRegistrationVerificationRequired: authConfig.verificationPolicy.emailRegistrationVerificationRequired }
      : typeof authConfig?.emailRegistrationVerificationRequired === "boolean"
        ? { emailRegistrationVerificationRequired: authConfig.emailRegistrationVerificationRequired }
        : {}),
    ...(typeof authConfig?.verificationPolicy?.phoneCodeLoginEnabled === "boolean"
      ? { phoneCodeLoginEnabled: authConfig.verificationPolicy.phoneCodeLoginEnabled }
      : typeof authConfig?.phoneCodeLoginEnabled === "boolean"
        ? { phoneCodeLoginEnabled: authConfig.phoneCodeLoginEnabled }
        : {}),
    ...(typeof authConfig?.verificationPolicy?.phoneRegistrationVerificationRequired === "boolean"
      ? { phoneRegistrationVerificationRequired: authConfig.verificationPolicy.phoneRegistrationVerificationRequired }
      : typeof authConfig?.phoneRegistrationVerificationRequired === "boolean"
        ? { phoneRegistrationVerificationRequired: authConfig.phoneRegistrationVerificationRequired }
        : {}),
  };
}
