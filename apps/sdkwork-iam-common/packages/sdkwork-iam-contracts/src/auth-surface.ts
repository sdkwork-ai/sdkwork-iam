import type {
  SdkworkAuthAccountScopePolicyConfig,
  SdkworkAuthAccountType,
  SdkworkAuthResolvedAccountScopePolicy,
} from "./auth-runtime-metadata.ts";
import { resolveSdkworkAuthAccountScopePolicy } from "./auth-runtime-metadata.ts";

/**
 * The login mode derived from the server-resolved account-scope policy.
 *
 * `UNAVAILABLE` is a first-class outcome: an explicitly both-disabled policy
 * must never be "repaired" into a personal login form on the client.
 */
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
): SdkworkAuthAccountType[] {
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
