/**
 * Pure account-scope policy kernel.
 *
 * This module has no dependency on runtime utilities or SDK metadata so it can
 * be loaded by browser, mini-program, and Node test runtimes without pulling in
 * the rest of the IAM contracts package.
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

export type SdkworkAuthLoginMode =
  | "PERSONAL_ONLY"
  | "ENTERPRISE_ONLY"
  | "BOTH"
  | "UNAVAILABLE";

export type SdkworkAuthSurfaceAction = "login" | "register";

/**
 * Surface-level projection of the account-scope policy.
 *
 * The four boolean switches remain available for wire compatibility. The
 * derived `loginMode` and per-action channel lists are the only values a host
 * composer should use to decide which channel modules to mount.
 */
export interface SdkworkAuthSurfacePolicy extends SdkworkAuthResolvedAccountScopePolicy {
  readonly loginMode: SdkworkAuthLoginMode;
  readonly available: boolean;
}

export function resolveSdkworkAuthLoginMode(
  policy?: SdkworkAuthAccountScopePolicyConfig | null,
): SdkworkAuthLoginMode {
  const resolved = resolveSdkworkAuthAccountScopePolicy(policy);
  if (!resolved.personalLoginEnabled && !resolved.enterpriseLoginEnabled) {
    return "UNAVAILABLE";
  }
  if (resolved.personalLoginEnabled && resolved.enterpriseLoginEnabled) {
    return "BOTH";
  }
  return resolved.personalLoginEnabled ? "PERSONAL_ONLY" : "ENTERPRISE_ONLY";
}

/**
 * Resolves the channels a surface may offer. Unknown/absent fields retain the
 * historical all-channels-open default for compatibility; an explicit false is
 * honored. Registration channels are effective only behind an enabled login
 * channel, so a mismatched registration switch can never render a dead form.
 */
export function resolveSdkworkAuthSurfacePolicy(
  policy?: SdkworkAuthAccountScopePolicyConfig | null,
): SdkworkAuthSurfacePolicy {
  const resolved = resolveSdkworkAuthAccountScopePolicy(policy);
  const loginMode = resolveSdkworkAuthLoginMode(resolved);
  return {
    ...resolved,
    loginMode,
    available: loginMode !== "UNAVAILABLE",
  };
}

export function resolveSdkworkAuthAccountTypesForAction(
  policy: SdkworkAuthAccountScopePolicyConfig | SdkworkAuthResolvedAccountScopePolicy | null | undefined,
  action: SdkworkAuthSurfaceAction,
): Array<"personal" | "enterprise"> {
  const resolved = resolveSdkworkAuthAccountScopePolicy(policy);
  if (action === "login") {
    return [
      ...(resolved.personalLoginEnabled ? ["personal" as const] : []),
      ...(resolved.enterpriseLoginEnabled ? ["enterprise" as const] : []),
    ];
  }
  return [
    ...(resolved.personalRegistrationEnabled && resolved.personalLoginEnabled
      ? ["personal" as const]
      : []),
    ...(resolved.enterpriseRegistrationEnabled && resolved.enterpriseLoginEnabled
      ? ["enterprise" as const]
      : []),
  ];
}
