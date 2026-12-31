import { coalesce } from '@sdkwork/utils';
import type { AuthTokenManager } from '@sdkwork/sdk-common';

import {
  SDKWORK_ACCESS_TOKEN_ENV_KEY,
  SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY,
} from './constants.ts';

type ProcessEnvHost = typeof globalThis & {
  process?: { env?: Record<string, string | undefined> };
};

type CredentialEntryBootstrapHost = typeof globalThis & {
  [SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY]?: unknown;
};

function readInjectedCredentialEntryBootstrapAccessToken(): string | undefined {
  const value = (globalThis as CredentialEntryBootstrapHost)[
    SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY
  ];
  return typeof value === 'string' ? coalesce(value) : undefined;
}

export function readBootstrapAccessTokenFromProcessEnv(
  env: Record<string, string | undefined> | undefined = (globalThis as ProcessEnvHost).process?.env,
): string | undefined {
  return readInjectedCredentialEntryBootstrapAccessToken()
    ?? coalesce(env?.[SDKWORK_ACCESS_TOKEN_ENV_KEY]);
}

export function initializeCredentialEntryTokenManager(
  tokenManager: AuthTokenManager,
  readBootstrapToken: () => string | undefined = readBootstrapAccessTokenFromProcessEnv,
): void {
  const bootstrapAccessToken = readBootstrapToken();
  if (!bootstrapAccessToken) {
    return;
  }

  // Credential-entry requests are pre-session operations: they must carry the
  // selected OEM build's public application Access-Token and never a stale
  // session pair retained in the shared TokenManager.
  tokenManager.setTokens({ accessToken: bootstrapAccessToken });
}

/** @deprecated Initialize the application TokenManager once during runtime bootstrap. */
export const prepareCredentialEntryTokens = initializeCredentialEntryTokenManager;
