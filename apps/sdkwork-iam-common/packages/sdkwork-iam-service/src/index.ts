import { isBlank, isSdkWorkSuccessCode, trim } from "@sdkwork/utils";
import { assertIamSessionLoginScope, createIamAppContext, type IamAppContext, type IamLoginScope, extractSdkWorkTreeNodes, resolveSdkWorkListQuery } from "@sdkwork/iam-contracts";
import {
  buildTenantCurrentSessionUpdateBody,
  isIamLoginContextSelectionChallenge,
  type IamLoginContextSelectionChallenge,
} from "@sdkwork/iam-contracts";
import type { IamAppSdkClient, IamBackendIamResourceClient, IamBackendSdkClient, IamMessagingClient, IamSdkResourceClient } from "@sdkwork/iam-sdk-ports";
import { createIamBackendOauthService, type IamBackendOauthService } from "./iam-backend-oauth-service.ts";

export type { IamBackendOauthService } from "./iam-backend-oauth-service.ts";
import {
  readSdkworkMediaResource,
  type SdkworkMediaResource,
} from "@sdkwork/runtime-bootstrap";

function iamListQuery(params?: Record<string, unknown>): Record<string, string | number> {
  const query = resolveSdkWorkListQuery(params);
  // The generated SDK `list` methods read the camelCase `pageSize` and map it to
  // the wire `page_size` query name themselves (`PAGINATION_SPEC.md` section 3),
  // so handing them the wire spelling loses the page size silently.
  const { page_size: pageSize, ...domainFilters } = query;
  return pageSize === undefined ? domainFilters : { ...domainFilters, pageSize };
}

/**
 * List query for the app-api fallback of a directory read.
 *
 * app-api rejects a client-supplied current-organization selector with `40001`
 * before the handler runs (`API_SPEC` section 10), and the app handler binds the
 * organization from the access token anyway. Dropping the selector therefore
 * changes no result on that surface while keeping the request valid.
 */
function appDirectoryQuery(
  params?: Record<string, unknown>,
): Record<string, string | number> | undefined {
  if (!params) {
    return undefined;
  }
  const filtered: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(params)) {
    const normalized = key.replace(/[_-]/g, "").toLowerCase();
    if (normalized === "organizationid" || normalized === "orgid") {
      continue;
    }
    filtered[key] = value;
  }
  return iamListQuery(filtered);
}

export interface IamUser {
  avatar?: SdkworkMediaResource;
  displayName: string;
  email?: string;
  id?: string;
  username?: string;
}

export interface IamSession {
  accessToken: string;
  authToken: string;
  context?: IamAppContext;
  expiresAt?: number | string;
  refreshToken?: string;
  sessionId?: string;
  user?: IamUser;
  [key: string]: unknown;
}

export type { IamLoginContextSelectionChallenge } from "@sdkwork/iam-contracts";

/**
 * A credential continuation challenge returned instead of a session: login
 * context selection, `LOGIN_BINDING_REQUIRED`, or OAuth contact association
 * (`OAUTH_PHONE_BINDING_REQUIRED` / `OAUTH_EMAIL_BINDING_REQUIRED`). The client
 * completes the challenge with its single-use continuation token.
 */
export interface IamCredentialChallenge {
  challengeType: string;
  continuationToken: string;
  [key: string]: unknown;
}

export type IamSessionResult =
  | IamSession
  | IamLoginContextSelectionChallenge
  | IamCredentialChallenge;
export {
  buildOrganizationLoginContextSelectionBody,
  buildPersonalLoginContextSelectionBody,
  buildTenantCurrentSessionUpdateBody,
  isIamLoginContextSelectionChallenge,
  normalizeIamLoginContextSelectionChallenge,
} from "@sdkwork/iam-contracts";

export interface IamStoredSession {
  accessToken?: string;
  authToken?: string;
  expiresAt?: number | string;
  refreshToken?: string;
}

export interface IamSessionCommitOptions {
  preserveRefreshToken?: boolean;
}

export interface IamCreateSessionInput {
  /** Opaque client device identity. Sessions are replaced per application per
   * device, so re-signing in on the same device revokes only its own previous
   * session instead of every session of the application. */
  deviceId?: string;
  password?: string;
  username?: string;
  [key: string]: unknown;
}

export interface IamRefreshSessionInput {
  refreshToken?: string;
}

/** Surface values accepted by the unified first-party OAuth session exchange. */
export type IamOAuthSessionSurface = "web" | "h5" | "desktop" | "ios" | "android";

/** Unified exchange of a browser/native OAuth authorization code for an IAM session. */
export interface IamOAuthSessionExchangeInput {
  clientId: string;
  authorizationCode: string;
  redirectUri: string;
  codeVerifier?: string;
  clientSecret?: string;
  surface?: IamOAuthSessionSurface;
  deviceId?: string;
  [key: string]: unknown;
}

export interface IamWechatMiniProgramSessionCreateInput {
  jsCode: string;
  /** `getPhoneNumber` grant code. WeChat verified the SIM, so the resulting
   * phone may associate the WeChat identity with an existing account. */
  phoneCode?: string;
  providerCode?: "wechat_mini_program";
  surfaceCode?: string;
  deviceId?: string;
}

/** Requests the ownership-proof code for a pending OAuth account association. */
export interface IamOauthPhoneBindingVerificationCodeRequestInput {
  continuationToken: string;
  /** Contact channel configured by the application; omitted means `phone`. */
  channel?: "email" | "phone";
  phone?: string;
  email?: string;
}

/** Completes a pending OAuth account association after the ownership proof. */
export interface IamOauthPhoneBindingSessionCreateInput {
  continuationToken: string;
  /** Contact channel configured by the application; omitted means `phone`. */
  channel?: "email" | "phone";
  deviceId?: string;
  phone?: string;
  email?: string;
  verificationCode: string;
  surfaceCode?: string;
}

export interface IamCreateRegistrationInput {
  password: string;
  username: string;
  verificationCode?: string;
  [key: string]: unknown;
}

export interface CreateSdkworkIamServiceInput {
  appbaseAppClient: IamAppSdkClient;
  appbaseBackendClient?: IamBackendSdkClient;
  clearSession?: () => Promise<unknown> | unknown;
  commitSession?: (session: IamSession, options?: IamSessionCommitOptions) => Promise<unknown> | unknown;
  /**
   * Current signed-in user id, when the host can read it from its session store.
   *
   * The OAuth exchange resolves the provider subject to an IAM user on the
   * server. If that user differs from the one already signed in, the host must
   * keep the current session: silently replacing it would let a WeChat account
   * bound to another person take over the browser session.
   */
  readSessionUserId?: () => string | undefined;
  messagingClient?: IamMessagingClient;
  requiredLoginScope?: IamLoginScope;
}

export interface SdkworkIamService {
  messaging?: IamMessagingClient;
  auth: {
    passwordResetRequests: {
      create(body: Record<string, unknown>): Promise<unknown>;
    };
    verificationCodeRequests: {
      create(body: Record<string, unknown>): Promise<unknown>;
    };
    bindingSessions?: {
      create(body: Record<string, unknown>): Promise<IamSessionResult>;
      verificationCodeRequests: {
        create(body: Record<string, unknown>): Promise<unknown>;
      };
    };
    passwordResets: {
      create(body: Record<string, unknown>): Promise<unknown>;
    };
    registrations: {
      create(body: IamCreateRegistrationInput): Promise<IamSessionResult>;
    };
    sessions: {
      create(body: IamCreateSessionInput): Promise<IamSessionResult>;
      loginContextSelection: {
        create(body: Record<string, unknown>): Promise<IamSessionResult>;
      };
      organizationSelection: {
        create(body: Record<string, unknown>): Promise<IamSessionResult>;
      };
      current: {
        delete(): Promise<void>;
        logout(body: { refreshToken: string }): Promise<void>;
        retrieve(): Promise<IamSession>;
        update(body?: Record<string, unknown>): Promise<IamSession>;
      };
      refresh(body: IamRefreshSessionInput): Promise<IamSession>;
    };
  };
  oauth: {
    providers: {
      list(params?: Record<string, unknown>): Promise<unknown>;
    };
    authorizationUrls: {
      create(params?: Record<string, unknown>): Promise<unknown>;
    };
    deviceAuthorizations: {
      create(body: Record<string, unknown>): Promise<unknown>;
      retrieve(deviceAuthorizationId: string): Promise<unknown>;
      scans: {
        create(deviceAuthorizationId: string, body?: Record<string, unknown>): Promise<unknown>;
      };
      passwordCompletions: {
        create(deviceAuthorizationId: string, body: Record<string, unknown>): Promise<unknown>;
      };
      sessionCompletions: {
        create(deviceAuthorizationId: string, body: Record<string, unknown>): Promise<unknown>;
      };
      sessionExchanges: {
        create(deviceAuthorizationId: string, body: Record<string, unknown>): Promise<unknown>;
      };
    };
    scanLoginModes: {
      list(params?: Record<string, unknown>): Promise<unknown>;
    };
    loginFollowQr: {
      retrieve(): Promise<unknown>;
    };
    callbacks: {
      create(body?: Record<string, unknown>): Promise<unknown>;
      retrieve(params?: Record<string, unknown>): Promise<unknown>;
    };
    miniProgramSessions: {
      create(body: IamWechatMiniProgramSessionCreateInput): Promise<IamSessionResult>;
    };
    phoneBindingSessions: {
      create(body: IamOauthPhoneBindingSessionCreateInput): Promise<IamSessionResult>;
      verificationCodeRequests: {
        create(body: IamOauthPhoneBindingVerificationCodeRequestInput): Promise<unknown>;
      };
    };
    authorizations: {
      create(body: Record<string, unknown>): Promise<unknown>;
      completions: {
        create(authorizationStateId: string, body?: Record<string, unknown>): Promise<unknown>;
      };
    };
    sessions: {
      create(body: Record<string, unknown>): Promise<IamSessionResult>;
    };
    sessionExchanges: {
      create(body: IamOAuthSessionExchangeInput): Promise<IamSession>;
    };
    accountLinks: {
      delete(accountLinkId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
    };
    grants: {
      delete(grantId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
    };
  };
  system: {
    iam: {
      runtime: {
        retrieve(params?: Record<string, unknown>): Promise<unknown>;
      };
      verificationPolicy: {
        retrieve(): Promise<unknown>;
      };
      accountBindingPolicy: {
        retrieve(): Promise<unknown>;
      };
    };
  };
  iam: {
    apiKeys: {
      list(params?: Record<string, unknown>): Promise<unknown>;
      revoke(apiKeyId: string): Promise<unknown>;
    };
    auditEvents: {
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(auditEventId: string): Promise<unknown>;
    };
    organizations: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(organizationId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(organizationId: string): Promise<unknown>;
      tree: {
        retrieve(params?: Record<string, unknown>): Promise<unknown>;
      };
      update(organizationId: string, body: Record<string, unknown>): Promise<unknown>;
      /**
       * Idempotently initializes the organization's own role resources
       * (standard-role copies with grants, menu policies, and exclusions).
       */
      initializeResources(organizationId: string, body?: Record<string, unknown>): Promise<unknown>;
      /**
       * Organization super administrator. Setting it promotes the person to the
       * organization's single `owner` membership and binds the standard
       * `org_admin` role at organization scope, which is what makes their
       * `login_scope = "ORGANIZATION"` session an enterprise-console session.
       */
      superAdmin: {
        retrieve(organizationId: string): Promise<unknown>;
        update(organizationId: string, body: Record<string, unknown>): Promise<unknown>;
      };
    };
    organizationMemberships: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(membershipId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      update(membershipId: string, body: Record<string, unknown>): Promise<unknown>;
      /** Personnel management: replace the member's department set atomically. */
      departments: {
        update(membershipId: string, body: Record<string, unknown>): Promise<unknown>;
      };
      /** Personnel management: members joined with departments, positions, roles. */
      roster: {
        list(params?: Record<string, unknown>): Promise<unknown>;
      };
    };
    departments: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(departmentId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(departmentId: string): Promise<unknown>;
      tree: {
        retrieve(params?: Record<string, unknown>): Promise<unknown>;
      };
      update(departmentId: string, body: Record<string, unknown>): Promise<unknown>;
    };
    /**
     * Industry department templates (platform catalog content). Reads serve the
     * organization console's department initialization; mutations require the
     * platform catalog tenant.
     */
    departmentTemplates: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(templateId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(templateId: string): Promise<unknown>;
      update(templateId: string, body: Record<string, unknown>): Promise<unknown>;
    };
    departmentAssignments: {
      create(body: Record<string, unknown>): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      update(assignmentId: string, body: Record<string, unknown>): Promise<unknown>;
    };
    permissions: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(permissionId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(permissionId: string): Promise<unknown>;
      update(permissionId: string, body: Record<string, unknown>): Promise<unknown>;
    };
    positions: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(positionId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      update(positionId: string, body: Record<string, unknown>): Promise<unknown>;
    };
    positionAssignments: {
      create(body: Record<string, unknown>): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      update(assignmentId: string, body: Record<string, unknown>): Promise<unknown>;
    };
    providerAccounts: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(providerAccountId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      resolve: { retrieve(params: Record<string, unknown>): Promise<unknown> };
      retrieve(providerAccountId: string): Promise<unknown>;
      default(providerAccountId: string, body: Record<string, unknown>): Promise<unknown>;
      update(providerAccountId: string, body: Record<string, unknown>): Promise<unknown>;
      credentials: {
        create(providerAccountId: string, body: Record<string, unknown>): Promise<unknown>;
        list(providerAccountId: string, params?: Record<string, unknown>): Promise<unknown>;
        reveal?(providerAccountId: string): Promise<unknown>;
      };
    };
    providerCredentials: {
      revoke(credentialId: string): Promise<unknown>;
    };
    policies: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(policyId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(policyId: string): Promise<unknown>;
      update(policyId: string, body: Record<string, unknown>): Promise<unknown>;
    };
    accountBindingPolicy: {
      retrieve(): Promise<unknown>;
      update(body: Record<string, unknown>): Promise<unknown>;
    };
    oauth: IamBackendOauthService;
    roles: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(roleId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(roleId: string): Promise<unknown>;
      update(roleId: string, body: Record<string, unknown>): Promise<unknown>;
      permissions: {
        create(roleId: string, permissionId: string): Promise<unknown>;
        delete(roleId: string, permissionId: string): Promise<unknown>;
        list(roleId: string, params?: Record<string, unknown>): Promise<unknown>;
      };
    };
    /**
     * Industry role templates. `apply` creates the template roles inside the
     * caller's resolved organization scope with their permission grants.
     */
    roleTemplates: {
      apply(templateId: string, body?: Record<string, unknown>): Promise<unknown>;
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(templateId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(templateId: string): Promise<unknown>;
      update(templateId: string, body: Record<string, unknown>): Promise<unknown>;
    };
    roleBindings: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(roleBindingId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
    };
    securityEvents: {
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(securityEventId: string): Promise<unknown>;
    };
    accessCredentials: {
      create(body: Record<string, unknown>): Promise<unknown>;
    };
    installations: {
      enable(installationId: string, body?: Record<string, unknown>): Promise<unknown>;
      list(tenantId: string, params?: Record<string, unknown>): Promise<unknown>;
      create(body: Record<string, unknown>): Promise<unknown>;
      retrieve(installationId: string): Promise<unknown>;
      update(installationId: string, body?: Record<string, unknown>): Promise<unknown>;
      management: {
        disable(tenantId: string, installationId: string): Promise<unknown>;
        enable(tenantId: string, installationId: string): Promise<unknown>;
        create(tenantId: string, body: Record<string, unknown>): Promise<unknown>;
        update(tenantId: string, installationId: string, body?: Record<string, unknown>): Promise<unknown>;
      };
      summary: {
        retrieve(tenantId: string): Promise<unknown>;
      };
    };
    tenants: {
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(tenantId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(tenantId: string): Promise<unknown>;
      update(tenantId: string, body: Record<string, unknown>): Promise<unknown>;
      members: {
        create(tenantId: string, body: Record<string, unknown>): Promise<unknown>;
        delete(tenantId: string, userId: string): Promise<unknown>;
        list(tenantId: string, params?: Record<string, unknown>): Promise<unknown>;
        update(tenantId: string, userId: string, body: Record<string, unknown>): Promise<unknown>;
      };
    };
    users: {
      current: {
        retrieve(): Promise<IamUser>;
        update(body: Record<string, unknown>): Promise<IamUser>;
        emailBindings: {
          create(body: Record<string, unknown>): Promise<IamUser>;
          delete(body: Record<string, unknown>): Promise<IamUser>;
        };
        phoneBindings: {
          create(body: Record<string, unknown>): Promise<IamUser>;
          delete(body: Record<string, unknown>): Promise<IamUser>;
        };
        password: {
          update(body: Record<string, unknown>): Promise<void>;
        };
      };
      create(body: Record<string, unknown>): Promise<unknown>;
      delete(userId: string): Promise<unknown>;
      list(params?: Record<string, unknown>): Promise<unknown>;
      retrieve(userId: string): Promise<IamUser>;
      update(userId: string, body: Record<string, unknown>): Promise<unknown>;
      ban(userId: string): Promise<unknown>;
      unban(userId: string): Promise<unknown>;
    };
  };
}

interface Envelope<T> {
  code?: number | string;
  data?: T;
  detail?: string;
  message?: string;
  msg?: string;
  title?: string;
  traceId?: string;
}

interface RemoteSession {
  accessToken?: string;
  authToken?: string;
  context?: IamAppContext;
  expiresAt?: string;
  refreshToken?: string;
  sessionId?: string;
  user?: unknown;
}

interface RemoteUser {
  avatar?: unknown;
  displayName?: string;
  email?: string;
  id?: string;
  name?: string;
  nickname?: string;
  userId?: string;
  username?: string;
}

export function createSdkworkIamService(input: CreateSdkworkIamServiceInput): SdkworkIamService {
  const appSessions = input.appbaseAppClient.auth?.sessions;
  const appOauth = input.appbaseAppClient.oauth;
  const appSystem = input.appbaseAppClient.system;
  const backendIam = input.appbaseBackendClient?.iam;
  const backendOauth = input.appbaseBackendClient?.iamOauth?.iam?.oauth;
  const appIam = input.appbaseAppClient.iam;

  // Organization administration reads prefer backend-api: the managed
  // organization is a resource identifier there (`API_SPEC` section 10), which
  // is what lets an administrator switch organizations. A host that only wires
  // the app client (H5, mini-program) keeps the previous app-api behaviour, with
  // the forbidden current-organization selector removed.
  const readDirectory = (
    selectBackend: () => object | undefined,
    selectApp: () => object | undefined,
    key: string,
    backendName: string,
    appName: string,
    params?: Record<string, unknown>,
  ): Promise<unknown> =>
    backendIam
      ? callRaw(selectBackend(), key, backendName, iamListQuery(params))
      : callRaw(selectApp(), key, appName, appDirectoryQuery(params));

  return {
    ...(input.messagingClient ? { messaging: input.messagingClient } : {}),
    auth: {
      passwordResetRequests: {
        create: (body) => callRaw(input.appbaseAppClient.auth?.passwordResetRequests, "create", "appbaseAppClient.auth.passwordResetRequests.create", body),
      },
      verificationCodeRequests: {
        create: (body) => callRaw(input.appbaseAppClient.auth?.verificationCodeRequests, "create", "appbaseAppClient.auth.verificationCodeRequests.create", body),
      },
      bindingSessions: {
        create: async (body) => {
          await input.clearSession?.();
          return handleAuthSession(
            await callResourceMethod(
              input.appbaseAppClient.auth?.bindingSessions,
              "create",
              "appbaseAppClient.auth.bindingSessions.create",
              body,
            ),
            input,
          );
        },
        verificationCodeRequests: {
          create: (body) => callRaw(
            input.appbaseAppClient.auth?.bindingSessions?.verificationCodeRequests,
            "create",
            "appbaseAppClient.auth.bindingSessions.verificationCodeRequests.create",
            body,
          ),
        },
      },
      passwordResets: {
        create: (body) => callRaw(input.appbaseAppClient.auth?.passwordResets, "create", "appbaseAppClient.auth.passwordResets.create", body),
      },
      registrations: {
        create: async (body) => {
          await input.clearSession?.();
          return handleAuthSession(
            await callResourceMethod(
              input.appbaseAppClient.auth?.registrations,
              "create",
              "appbaseAppClient.auth.registrations.create",
              body,
            ),
            input,
          );
        },
      },
      sessions: {
        create: async (body) => {
          await input.clearSession?.();
          return handleAuthSession(
            await callResourceMethod(appSessions, "create", "appbaseAppClient.auth.sessions.create", body),
            input,
          );
        },
        loginContextSelection: {
          create: async (body) => {
            await input.clearSession?.();
            return handleAuthSession(
              await callResourceMethod(
                appSessions?.loginContextSelection,
                "create",
                "appbaseAppClient.auth.sessions.loginContextSelection.create",
                body,
              ),
              input,
            );
          },
        },
        organizationSelection: {
          create: async (body) => {
            await input.clearSession?.();
            return handleAuthSession(
              await callResourceMethod(
                appSessions?.organizationSelection,
                "create",
                "appbaseAppClient.auth.sessions.organizationSelection.create",
                body,
              ),
              input,
            );
          },
        },
        current: {
          delete: async () => {
            try {
              await callRaw(appSessions?.current, "delete", "appbaseAppClient.auth.sessions.current.delete");
            } finally {
              await input.clearSession?.();
            }
          },
          // Refresh-token revocation works after the access token expired,
          // when the dual-token delete can no longer authenticate.
          logout: async (body) => {
            try {
              await callRaw(
                appSessions?.current,
                "logout",
                "appbaseAppClient.auth.sessions.current.logout",
                body,
              );
            } finally {
              await input.clearSession?.();
            }
          },
          retrieve: async () => handleSession(
            await callResourceMethod(appSessions?.current, "retrieve", "appbaseAppClient.auth.sessions.current.retrieve"),
            input,
            { preserveRefreshToken: true },
          ),
          update: async (body) => handleSession(
            await callResourceMethod(
              appSessions?.current,
              "update",
              "appbaseAppClient.auth.sessions.current.update",
              normalizeCurrentSessionUpdateBody(body),
            ),
            input,
            { preserveRefreshToken: true },
          ),
        },
        refresh: async (body) => handleSession(
          await callResourceMethod(appSessions, "refresh", "appbaseAppClient.auth.sessions.refresh", body),
          input,
          { preserveRefreshToken: true },
        ),
      },
    },
    oauth: {
      providers: {
        list: (params) => callRaw(appOauth?.providers, "list", "appbaseAppClient.oauth.providers.list", iamListQuery(params)),
      },
      authorizationUrls: {
        create: (params) =>
          callOAuthAuthorizationUrlCreate(
            appOauth?.authorizationUrls,
            "appbaseAppClient.oauth.authorizationUrls.create",
            params,
          ),
      },
      deviceAuthorizations: {
        create: (body) => callRaw(appOauth?.deviceAuthorizations, "create", "appbaseAppClient.oauth.deviceAuthorizations.create", body),
        retrieve: (deviceAuthorizationId) => callRaw(
          appOauth?.deviceAuthorizations,
          "retrieve",
          "appbaseAppClient.oauth.deviceAuthorizations.retrieve",
          deviceAuthorizationId,
        ),
        scans: {
          create: (deviceAuthorizationId, body) => callRaw(
            appOauth?.deviceAuthorizations?.scans,
            "create",
            "appbaseAppClient.oauth.deviceAuthorizations.scans.create",
            deviceAuthorizationId,
            body,
          ),
        },
        passwordCompletions: {
          create: (deviceAuthorizationId, body) => callRaw(
            appOauth?.deviceAuthorizations?.passwordCompletions,
            "create",
            "appbaseAppClient.oauth.deviceAuthorizations.passwordCompletions.create",
            deviceAuthorizationId,
            body,
          ),
        },
        sessionCompletions: {
          create: (deviceAuthorizationId, body) => callRaw(
            appOauth?.deviceAuthorizations?.sessionCompletions,
            "create",
            "appbaseAppClient.oauth.deviceAuthorizations.sessionCompletions.create",
            deviceAuthorizationId,
            body,
          ),
        },
        sessionExchanges: {
          create: (deviceAuthorizationId, body) => callRaw(
            appOauth?.deviceAuthorizations?.sessionExchanges,
            "create",
            "appbaseAppClient.oauth.deviceAuthorizations.sessionExchanges.create",
            deviceAuthorizationId,
            body,
          ),
        },
      },
      scanLoginModes: {
        list: (params) => callRaw(appOauth?.scanLoginModes, "list", "appbaseAppClient.oauth.scanLoginModes.list", iamListQuery(params)),
      },
      loginFollowQr: {
        retrieve: () => callRaw(appOauth?.loginFollowQr, "retrieve", "appbaseAppClient.oauth.loginFollowQr.retrieve"),
      },
      callbacks: {
        retrieve: (params) => callRaw(appOauth?.callbacks, "retrieve", "appbaseAppClient.oauth.callbacks.retrieve", params),
        create: (body) => callRaw(appOauth?.callbacks, "create", "appbaseAppClient.oauth.callbacks.create", body),
      },
      miniProgramSessions: {
        create: async (body) => {
          await input.clearSession?.();
          return handleAuthSession(
            await callResourceMethod(
              appOauth?.miniProgramSessions,
              "create",
              "appbaseAppClient.oauth.miniProgramSessions.create",
              body,
            ),
            input,
          );
        },
      },
      phoneBindingSessions: {
        create: async (body) => {
          await input.clearSession?.();
          return handleAuthSession(
            await callResourceMethod(
              appOauth?.phoneBindingSessions,
              "create",
              "appbaseAppClient.oauth.phoneBindingSessions.create",
              body,
            ),
            input,
          );
        },
        verificationCodeRequests: {
          create: (body) => callRaw(
            appOauth?.phoneBindingSessions?.verificationCodeRequests,
            "create",
            "appbaseAppClient.oauth.phoneBindingSessions.verificationCodeRequests.create",
            body,
          ),
        },
      },
      authorizations: {
        create: (body) => callRaw(
          appOauth?.authorizations,
          "create",
          "appbaseAppClient.oauth.authorizations.create",
          body,
        ),
        completions: {
          create: (authorizationStateId, body) => callRaw(
            appOauth?.authorizations?.completions,
            "create",
            "appbaseAppClient.oauth.authorizations.completions.create",
            authorizationStateId,
            body,
          ),
        },
      },
      sessions: {
        create: async (body) => {
          const value = unwrap<unknown>(
            await callResourceMethod(
              appOauth?.sessions,
              "create",
              "appbaseAppClient.oauth.sessions.create",
              body,
            ),
            "iam.session",
          );
          if (isAuthContinuationChallenge(value)) {
            return value;
          }
          const resolvedSession = toSession(value);
          const previousUserId = input.readSessionUserId?.();
          const resolvedUserId = resolvedSession.context?.userId;
          if (previousUserId && resolvedUserId && previousUserId !== resolvedUserId) {
            // Keep the current session and tokens: the caller is signed in as
            // one account and authorized a provider account bound to another.
            throw new IamOauthAccountConflictError();
          }
          await input.clearSession?.();
          return handleSession(value, input);
        },
      },
      sessionExchanges: {
        create: async (body) => {
          await input.clearSession?.();
          return handleSession(
            await callResourceMethod(
              appOauth?.sessionExchanges,
              "create",
              "appbaseAppClient.oauth.sessionExchanges.create",
              body,
            ),
            input,
          );
        },
      },
      accountLinks: {
        delete: (accountLinkId) => callRaw(appOauth?.accountLinks, "delete", "appbaseAppClient.oauth.accountLinks.delete", accountLinkId),
        list: (params) => callRaw(appOauth?.accountLinks, "list", "appbaseAppClient.oauth.accountLinks.list", iamListQuery(params)),
      },
      grants: {
        delete: (grantId) => callRaw(appOauth?.grants, "delete", "appbaseAppClient.oauth.grants.delete", grantId),
        list: (params) => callRaw(appOauth?.grants, "list", "appbaseAppClient.oauth.grants.list", iamListQuery(params)),
      },
    },
    system: {
      iam: {
        runtime: {
          retrieve: (params) => callRaw(appSystem?.iam?.runtime, "retrieve", "appbaseAppClient.system.iam.runtime.retrieve", params),
        },
        verificationPolicy: {
          retrieve: () => callRaw(appSystem?.iam?.verificationPolicy, "retrieve", "appbaseAppClient.system.iam.verificationPolicy.retrieve"),
        },
        accountBindingPolicy: {
          retrieve: () => callRaw(appSystem?.iam?.accountBindingPolicy, "retrieve", "appbaseAppClient.system.iam.accountBindingPolicy.retrieve"),
        },
      },
    },
    iam: {
      apiKeys: {
        list: (params) => callBackendIam(backendIam, (iam) => iam.apiKeys, "list", "iam.apiKeys.list", iamListQuery(params)),
        revoke: (apiKeyId) => callBackendIam(backendIam, (iam) => iam.apiKeys, "revoke", "iam.apiKeys.revoke", apiKeyId),
      },
      auditEvents: {
        list: (params) => callBackendIam(backendIam, (iam) => iam.auditEvents, "list", "iam.auditEvents.list", iamListQuery(params)),
        retrieve: (auditEventId) => callBackendIam(backendIam, (iam) => iam.auditEvents, "retrieve", "iam.auditEvents.retrieve", auditEventId),
      },
      organizations: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.organizations, "create", "iam.organizations.create", body),
        delete: (organizationId) => callBackendIam(backendIam, (iam) => iam.organizations, "delete", "iam.organizations.delete", organizationId),
        list: (params) => callRaw(appIam?.organizations, "list", "appbaseAppClient.iam.organizations.list", iamListQuery(params)),
        retrieve: (organizationId) => callBackendIam(backendIam, (iam) => iam.organizations, "retrieve", "iam.organizations.retrieve", organizationId),
        tree: {
          retrieve: async (params) =>
            extractSdkWorkTreeNodes(
              await callRaw(
                appIam?.organizations?.tree,
                "retrieve",
                "appbaseAppClient.iam.organizations.tree.retrieve",
                params,
              ),
            ),
        },
        update: (organizationId, body) => callBackendIam(backendIam, (iam) => iam.organizations, "update", "iam.organizations.update", organizationId, body),
        initializeResources: (organizationId, body) => callBackendIam(backendIam, (iam) => iam.organizations, "initializeResources", "iam.organizations.initializeResources", organizationId, body ?? {}),
        superAdmin: {
          retrieve: (organizationId) => callBackendIam(backendIam, (iam) => iam.organizations?.superAdmin, "retrieve", "iam.organizations.superAdmin.retrieve", organizationId),
          update: (organizationId, body) => callBackendIam(backendIam, (iam) => iam.organizations?.superAdmin, "update", "iam.organizations.superAdmin.update", organizationId, body),
        },
      },
      organizationMemberships: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.organizationMemberships, "create", "iam.organizationMemberships.create", body),
        delete: (membershipId) => callBackendIam(backendIam, (iam) => iam.organizationMemberships, "delete", "iam.organizationMemberships.delete", membershipId),
        list: (params) =>
          readDirectory(
            () => backendIam?.organizationMemberships,
            () => appIam?.organizationMemberships,
            "list",
            "iam.organizationMemberships.list",
            "appbaseAppClient.iam.organizationMemberships.list",
            params,
          ),
        update: (membershipId, body) => callBackendIam(backendIam, (iam) => iam.organizationMemberships, "update", "iam.organizationMemberships.update", membershipId, body),
        departments: {
          update: (membershipId, body) => callBackendIam(backendIam, (iam) => iam.organizationMemberships?.departments, "update", "iam.organizationMemberships.departments.update", membershipId, body),
        },
        roster: {
          // app-api has no member roster endpoint: the joined personnel view is a
          // backend-api administration resource, so there is nothing to fall back to.
          list: (params) => callBackendIam(backendIam, (iam) => iam.organizationMemberships?.roster, "list", "iam.organizationMemberships.roster.list", iamListQuery(params)),
        },
      },
      departments: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.departments, "create", "iam.departments.create", body),
        delete: (departmentId) => callBackendIam(backendIam, (iam) => iam.departments, "delete", "iam.departments.delete", departmentId),
        list: (params) =>
          readDirectory(
            () => backendIam?.departments,
            () => appIam?.departments,
            "list",
            "iam.departments.list",
            "appbaseAppClient.iam.departments.list",
            params,
          ),
        retrieve: (departmentId) => callBackendIam(backendIam, (iam) => iam.departments, "retrieve", "iam.departments.retrieve", departmentId),
        tree: {
          retrieve: async (params) =>
            extractSdkWorkTreeNodes(
              await readDirectory(
                () => backendIam?.departments?.tree,
                () => appIam?.departments?.tree,
                "retrieve",
                "iam.departments.tree.retrieve",
                "appbaseAppClient.iam.departments.tree.retrieve",
                params,
              ),
            ),
        },
        update: (departmentId, body) => callBackendIam(backendIam, (iam) => iam.departments, "update", "iam.departments.update", departmentId, body),
      },
      departmentTemplates: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.departmentTemplates, "create", "iam.departmentTemplates.create", body),
        delete: (templateId) => callBackendIam(backendIam, (iam) => iam.departmentTemplates, "delete", "iam.departmentTemplates.delete", templateId),
        list: (params) => callBackendIam(backendIam, (iam) => iam.departmentTemplates, "list", "iam.departmentTemplates.list", iamListQuery(params)),
        retrieve: (templateId) => callBackendIam(backendIam, (iam) => iam.departmentTemplates, "retrieve", "iam.departmentTemplates.retrieve", templateId),
        update: (templateId, body) => callBackendIam(backendIam, (iam) => iam.departmentTemplates, "update", "iam.departmentTemplates.update", templateId, body),
      },
      departmentAssignments: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.departmentAssignments, "create", "iam.departmentAssignments.create", body),
        list: (params) =>
          readDirectory(
            () => backendIam?.departmentAssignments,
            () => appIam?.departmentAssignments,
            "list",
            "iam.departmentAssignments.list",
            "appbaseAppClient.iam.departmentAssignments.list",
            params,
          ),
        update: (assignmentId, body) => callBackendIam(backendIam, (iam) => iam.departmentAssignments, "update", "iam.departmentAssignments.update", assignmentId, body),
      },
      permissions: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.permissions, "create", "iam.permissions.create", body),
        delete: (permissionId) => callBackendIam(backendIam, (iam) => iam.permissions, "delete", "iam.permissions.delete", permissionId),
        list: (params) => callBackendIam(backendIam, (iam) => iam.permissions, "list", "iam.permissions.list", iamListQuery(params)),
        retrieve: (permissionId) => callBackendIam(backendIam, (iam) => iam.permissions, "retrieve", "iam.permissions.retrieve", permissionId),
        update: (permissionId, body) => callBackendIam(backendIam, (iam) => iam.permissions, "update", "iam.permissions.update", permissionId, body),
      },
      positions: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.positions, "create", "iam.positions.create", body),
        delete: (positionId) => callBackendIam(backendIam, (iam) => iam.positions, "delete", "iam.positions.delete", positionId),
        list: (params) =>
          readDirectory(
            () => backendIam?.positions,
            () => appIam?.positions,
            "list",
            "iam.positions.list",
            "appbaseAppClient.iam.positions.list",
            params,
          ),
        update: (positionId, body) => callBackendIam(backendIam, (iam) => iam.positions, "update", "iam.positions.update", positionId, body),
      },
      positionAssignments: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.positionAssignments, "create", "iam.positionAssignments.create", body),
        list: (params) =>
          readDirectory(
            () => backendIam?.positionAssignments,
            () => appIam?.positionAssignments,
            "list",
            "iam.positionAssignments.list",
            "appbaseAppClient.iam.positionAssignments.list",
            params,
          ),
        update: (assignmentId, body) => callBackendIam(backendIam, (iam) => iam.positionAssignments, "update", "iam.positionAssignments.update", assignmentId, body),
      },
      providerAccounts: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.providerAccounts, "create", "iam.providerAccounts.create", body),
        delete: (providerAccountId) => callBackendIam(backendIam, (iam) => iam.providerAccounts, "delete", "iam.providerAccounts.delete", providerAccountId),
        list: (params) => callBackendIam(backendIam, (iam) => iam.providerAccounts, "list", "iam.providerAccounts.list", iamListQuery(params)),
        resolve: { retrieve: (params) => callBackendIam(backendIam, (iam) => iam.providerAccounts?.resolve, "retrieve", "iam.providerAccounts.resolve.retrieve", params) },
        retrieve: (providerAccountId) => callBackendIam(backendIam, (iam) => iam.providerAccounts, "retrieve", "iam.providerAccounts.retrieve", providerAccountId),
        default: (providerAccountId, body) => callBackendIam(backendIam, (iam) => iam.providerAccounts, "default", "iam.providerAccounts.default", providerAccountId, body),
        update: (providerAccountId, body) => callBackendIam(backendIam, (iam) => iam.providerAccounts, "update", "iam.providerAccounts.update", providerAccountId, body),
        credentials: {
          create: (providerAccountId, body) => callBackendIam(backendIam, (iam) => iam.providerAccounts?.credentials, "create", "iam.providerAccounts.credentials.create", providerAccountId, body),
          list: (providerAccountId, params) => callBackendIam(backendIam, (iam) => iam.providerAccounts?.credentials, "list", "iam.providerAccounts.credentials.list", providerAccountId, iamListQuery(params)),
          // `credentials.reveal` is optional in the SDK port contract: only surface
          // it when the generated backend client actually carries the method, so
          // the facade surface equals the canonical port surface.
          ...(typeof (backendIam?.providerAccounts?.credentials?.reveal as Record<string, unknown> | undefined)?.retrieve === "function"
            ? {
                reveal: (providerAccountId: string) => callBackendIam(backendIam, (iam) => iam.providerAccounts?.credentials?.reveal, "retrieve", "iam.providerAccounts.credentials.reveal.retrieve", providerAccountId),
              }
            : {}),
        },
      },
      providerCredentials: {
        revoke: (credentialId) => callBackendIam(backendIam, (iam) => iam.providerCredentials, "revoke", "iam.providerCredentials.revoke", credentialId, {}),
      },
      policies: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.policies, "create", "iam.policies.create", body),
        delete: (policyId) => callBackendIam(backendIam, (iam) => iam.policies, "delete", "iam.policies.delete", policyId),
        list: (params) => callBackendIam(backendIam, (iam) => iam.policies, "list", "iam.policies.list", iamListQuery(params)),
        retrieve: (policyId) => callBackendIam(backendIam, (iam) => iam.policies, "retrieve", "iam.policies.retrieve", policyId),
        update: (policyId, body) => callBackendIam(backendIam, (iam) => iam.policies, "update", "iam.policies.update", policyId, body),
      },
      accountBindingPolicy: {
        retrieve: () => callBackendIam(backendIam, (iam) => iam.accountBindingPolicy, "retrieve", "iam.accountBindingPolicy.retrieve"),
        update: (body) => callBackendIam(backendIam, (iam) => iam.accountBindingPolicy, "update", "iam.accountBindingPolicy.update", body),
      },
      oauth: createIamBackendOauthService(backendOauth),
      roles: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.roles, "create", "iam.roles.create", body),
        delete: (roleId) => callBackendIam(backendIam, (iam) => iam.roles, "delete", "iam.roles.delete", roleId),
        list: (params) => callBackendIam(backendIam, (iam) => iam.roles, "list", "iam.roles.list", iamListQuery(params)),
        retrieve: (roleId) => callBackendIam(backendIam, (iam) => iam.roles, "retrieve", "iam.roles.retrieve", roleId),
        update: (roleId, body) => callBackendIam(backendIam, (iam) => iam.roles, "update", "iam.roles.update", roleId, body),
        permissions: {
          create: (roleId, permissionId) => callBackendIam(backendIam, (iam) => iam.roles?.permissions, "create", "iam.roles.permissions.create", roleId, permissionId),
          delete: (roleId, permissionId) => callBackendIam(backendIam, (iam) => iam.roles?.permissions, "delete", "iam.roles.permissions.delete", roleId, permissionId),
          list: (roleId, params) => callBackendIam(backendIam, (iam) => iam.roles?.permissions, "list", "iam.roles.permissions.list", roleId, iamListQuery(params)),
        },
      },
      roleTemplates: {
        apply: (templateId, body) => callBackendIam(backendIam, (iam) => iam.roleTemplates, "apply", "iam.roleTemplates.apply", templateId, body ?? {}),
        create: (body) => callBackendIam(backendIam, (iam) => iam.roleTemplates, "create", "iam.roleTemplates.create", body),
        delete: (templateId) => callBackendIam(backendIam, (iam) => iam.roleTemplates, "delete", "iam.roleTemplates.delete", templateId),
        list: (params) => callBackendIam(backendIam, (iam) => iam.roleTemplates, "list", "iam.roleTemplates.list", iamListQuery(params)),
        retrieve: (templateId) => callBackendIam(backendIam, (iam) => iam.roleTemplates, "retrieve", "iam.roleTemplates.retrieve", templateId),
        update: (templateId, body) => callBackendIam(backendIam, (iam) => iam.roleTemplates, "update", "iam.roleTemplates.update", templateId, body),
      },
      roleBindings: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.roleBindings, "create", "iam.roleBindings.create", body),
        delete: (roleBindingId) => callBackendIam(backendIam, (iam) => iam.roleBindings, "delete", "iam.roleBindings.delete", roleBindingId),
        list: (params) => callRaw(appIam?.roleBindings, "list", "appbaseAppClient.iam.roleBindings.list", iamListQuery(params)),
      },
      securityEvents: {
        list: (params) => callBackendIam(backendIam, (iam) => iam.securityEvents, "list", "iam.securityEvents.list", iamListQuery(params)),
        retrieve: (securityEventId) => callBackendIam(backendIam, (iam) => iam.securityEvents, "retrieve", "iam.securityEvents.retrieve", securityEventId),
      },
      accessCredentials: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.accessCredentials, "create", "iam.accessCredentials.create", body),
      },
      installations: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.installations, "create", "iam.installations.create", body),
        list: (tenantId, params) => callBackendIam(backendIam, (iam) => iam.installations, "list", "iam.installations.list", tenantId, iamListQuery(params)),
        retrieve: (installationId) => callBackendIam(backendIam, (iam) => iam.installations, "retrieve", "iam.installations.retrieve", installationId),
        update: (installationId, body) => callBackendIam(backendIam, (iam) => iam.installations, "update", "iam.installations.update", installationId, body),
        enable: (installationId, body) => callBackendIam(backendIam, (iam) => iam.installations, "enable", "iam.installations.enable", installationId, body),
        management: {
          disable: (tenantId, installationId) => callBackendIam(backendIam, (iam) => iam.installations?.management, "disable", "iam.installations.management.disable", tenantId, installationId, {}),
          enable: (tenantId, installationId) => callBackendIam(backendIam, (iam) => iam.installations?.management, "enable", "iam.installations.management.enable", tenantId, installationId, {}),
          create: (tenantId, body) => callBackendIam(backendIam, (iam) => iam.installations?.management, "create", "iam.installations.management.create", tenantId, body),
          update: (tenantId, installationId, body) => callBackendIam(backendIam, (iam) => iam.installations?.management, "update", "iam.installations.management.update", tenantId, installationId, body),
        },
        summary: {
          retrieve: (tenantId) => callBackendIam(backendIam, (iam) => iam.installations?.summary, "retrieve", "iam.installations.summary.retrieve", tenantId),
        },
      },
      tenants: {
        create: (body) => callBackendIam(backendIam, (iam) => iam.tenants, "create", "iam.tenants.create", body),
        delete: (tenantId) => callBackendIam(backendIam, (iam) => iam.tenants, "delete", "iam.tenants.delete", tenantId),
        list: (params) => callBackendIam(backendIam, (iam) => iam.tenants, "list", "iam.tenants.list", iamListQuery(params)),
        retrieve: (tenantId) => callBackendIam(backendIam, (iam) => iam.tenants, "retrieve", "iam.tenants.retrieve", tenantId),
        update: (tenantId, body) => callBackendIam(backendIam, (iam) => iam.tenants, "update", "iam.tenants.update", tenantId, body),
        members: {
          create: (tenantId, body) => callBackendIam(backendIam, (iam) => iam.tenants?.members, "create", "iam.tenants.members.create", tenantId, body),
          delete: (tenantId, userId) => callBackendIam(backendIam, (iam) => iam.tenants?.members, "delete", "iam.tenants.members.delete", tenantId, userId),
          list: (tenantId, params) => callBackendIam(backendIam, (iam) => iam.tenants?.members, "list", "iam.tenants.members.list", tenantId, iamListQuery(params)),
          update: (tenantId, userId, body) => callBackendIam(backendIam, (iam) => iam.tenants?.members, "update", "iam.tenants.members.update", tenantId, userId, body),
        },
      },
      users: {
        current: {
          retrieve: async () => toUser(unwrap(await callResourceMethod(appIam?.users?.current, "retrieve", "appbaseAppClient.iam.users.current.retrieve"), "appbaseAppClient.iam.users.current.retrieve")),
          update: async (body) => toUser(unwrap(await callResourceMethod(appIam?.users?.current, "update", "appbaseAppClient.iam.users.current.update", body), "appbaseAppClient.iam.users.current.update")),
          emailBindings: {
            create: async (body) => toUser(unwrap(await callRaw(appIam?.users?.current?.emailBindings, "create", "appbaseAppClient.iam.users.current.emailBindings.create", body), "appbaseAppClient.iam.users.current.emailBindings.create")),
            delete: async (body) => toUser(unwrap(await callRaw(appIam?.users?.current?.emailBindings, "delete", "appbaseAppClient.iam.users.current.emailBindings.delete", body), "appbaseAppClient.iam.users.current.emailBindings.delete")),
          },
          phoneBindings: {
            create: async (body) => toUser(unwrap(await callRaw(appIam?.users?.current?.phoneBindings, "create", "appbaseAppClient.iam.users.current.phoneBindings.create", body), "appbaseAppClient.iam.users.current.phoneBindings.create")),
            delete: async (body) => toUser(unwrap(await callRaw(appIam?.users?.current?.phoneBindings, "delete", "appbaseAppClient.iam.users.current.phoneBindings.delete", body), "appbaseAppClient.iam.users.current.phoneBindings.delete")),
          },
          password: {
            update: async (body) => {
              await callRaw(appIam?.users?.current?.password, "update", "appbaseAppClient.iam.users.current.password.update", body);
            },
          },
        },
        create: (body) => callBackendIam(backendIam, (iam) => iam.users, "create", "iam.users.create", body),
        delete: (userId) => callBackendIam(backendIam, (iam) => iam.users, "delete", "iam.users.delete", userId),
        list: (params) => callBackendIam(backendIam, (iam) => iam.users, "list", "iam.users.list", iamListQuery(params)),
        retrieve: async (userId) => toUser(unwrap(await callBackendIam(backendIam, (iam) => iam.users, "retrieve", "iam.users.retrieve", userId), "iam.users.retrieve")),
        update: (userId, body) => callBackendIam(backendIam, (iam) => iam.users, "update", "iam.users.update", userId, body),
        ban: (userId) => callBackendIam(backendIam, (iam) => iam.users, "ban", "iam.users.ban", userId, {}),
        unban: (userId) => callBackendIam(backendIam, (iam) => iam.users, "unban", "iam.users.unban", userId, {}),
      },
    },
  };
}

/**
 * The provider account authorized by a signed-in user is linked to another IAM
 * account. The exchange succeeded server-side, but adopting that session would
 * silently switch the browser to a different person; the host keeps the current
 * session and asks the user to use the linked account explicitly.
 */
export class IamOauthAccountConflictError extends Error {
  readonly code = "iam_oauth_account_link_conflict";

  constructor() {
    super(
      "This WeChat account is already linked to another account. "
      + "Sign out or sign in with that account instead.",
    );
    this.name = "IamOauthAccountConflictError";
  }
}

async function handleSession(
  value: unknown,
  input: CreateSdkworkIamServiceInput,
  options?: IamSessionCommitOptions,
): Promise<IamSession> {
  const session = toSession(unwrap<RemoteSession>(value, "iam.session"));
  assertIamSessionLoginScope(session.context, input.requiredLoginScope);
  if (options) {
    await input.commitSession?.(session, options);
  } else {
    await input.commitSession?.(session);
  }
  return session;
}

async function handleAuthSession(
  value: unknown,
  input: CreateSdkworkIamServiceInput,
  options?: IamSessionCommitOptions,
): Promise<IamSessionResult> {
  const payload = unwrap<unknown>(value, "iam.session");
  if (isAuthContinuationChallenge(payload)) {
    return payload;
  }

  return handleSession(value, input, options);
}

const AUTH_CONTINUATION_CHALLENGE_TYPES = new Set([
  "LOGIN_CONTEXT_SELECTION",
  "ORGANIZATION_SELECTION",
  "LOGIN_BINDING_REQUIRED",
  "OAUTH_PHONE_BINDING_REQUIRED",
  "OAUTH_EMAIL_BINDING_REQUIRED",
]);

/**
 * Recognizes every credential continuation challenge that is returned in
 * place of a session. Any client surface (H5 auth, PC runtime) inspects the
 * challenge type to render the matching next step, so the shared service must
 * pass the payload through instead of rejecting it as a token-less session.
 */
export function isAuthContinuationChallenge(value: unknown): value is IamCredentialChallenge {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return false;
  }
  if (isIamLoginContextSelectionChallenge(value)) {
    return true;
  }
  const record = value as Record<string, unknown>;
  const challengeType = optionalString(record.challengeType)
    ?? optionalString(record.challenge_type);
  if (!challengeType || !AUTH_CONTINUATION_CHALLENGE_TYPES.has(challengeType)) {
    return false;
  }
  return Boolean(
    optionalString(record.continuationToken) ?? optionalString(record.continuation_token),
  );
}

async function callRaw(
  resource: object | undefined,
  key: string,
  name: string,
  ...args: unknown[]
): Promise<unknown> {
  return unwrap(await callResourceMethod(resource, key, name, ...args), name);
}

async function callOAuthAuthorizationUrlCreate(
  resource: NonNullable<NonNullable<IamAppSdkClient["oauth"]>["authorizationUrls"]> | undefined,
  name: string,
  params?: Record<string, unknown>,
): Promise<unknown> {
  const create = requireResourceMethod(resource, "create", name);
  if (create.length > 1) {
    return unwrap(
      await create.call(
        resource,
        params?.provider,
        params?.redirectUri,
        params?.state,
        params?.scope,
      ),
      name,
    );
  }

  return unwrap(await create.call(resource, params), name);
}

async function callBackendIam(
  backendIam: IamBackendIamResourceClient | undefined,
  selectResource: (iam: IamBackendIamResourceClient) => object | undefined,
  key: string,
  name: string,
  ...args: unknown[]
): Promise<unknown> {
  return callRaw(backendIam ? selectResource(backendIam) : undefined, key, name, ...args);
}

async function callResourceMethod(
  resource: object | undefined,
  key: string,
  name: string,
  ...args: unknown[]
): Promise<unknown> {
  return requireResourceMethod(resource, key, name).call(resource, ...args);
}

function requireResourceMethod(
  resource: object | undefined,
  key: string,
  name: string,
): (...args: unknown[]) => Promise<unknown> {
  const method = resource && (resource as Record<string, unknown>)[key];
  if (typeof method !== "function") {
    return (async () => {
      throw new Error(`Missing SDKWork IAM SDK resource: ${name}`);
    }) as (...args: unknown[]) => Promise<unknown>;
  }

  return method as (...args: unknown[]) => Promise<unknown>;
}

function unwrap<T>(value: unknown, name: string): T {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return value as T;
  }

  const record = value as Record<string, unknown>;
  if (!isEnvelopeRecord(record)) {
    return value as T;
  }

  const envelope = record as Envelope<T>;
  if (!isSuccessCode(envelope.code)) {
    throw new Error(readEnvelopeMessage(envelope) ?? `${name} failed`);
  }

  return envelope.data as T;
}

/**
 * Whether a decoded payload is an SDKWork wire envelope instead of a domain DTO.
 *
 * Every IAM directory row owns a business `code` (`iam_organization.code`,
 * `iam_department.code`), and the portal's IAM service re-checks the payload
 * after the generated SDK already unwrapped `data`. Treating any object that
 * merely carries a `code` key as an envelope therefore rejected a perfectly
 * successful `organizations.retrieve` with
 * `iam.organizations.retrieve failed`: the organization's business code
 * (`"HQ"`) was parsed as if it were a numeric result code.
 *
 * An envelope is only recognized structurally (API_SPEC.md §15.1): a numeric
 * result code (`code` is a number, or a decimal string) plus envelope markers —
 * `data` for a success body, or `detail`/`title`/`traceId`/`message`/`msg` for a
 * legacy error body and a `ProblemDetail`.
 */
function isEnvelopeRecord(record: Record<string, unknown>): boolean {
  const codeIsNumeric = isNumericEnvelopeCode(record.code);
  if ("data" in record) {
    // A success envelope always carries `data`; the numeric guard keeps a DTO
    // that happens to expose both `data` and a business `code` intact.
    return !("code" in record) || codeIsNumeric;
  }

  if (!codeIsNumeric) {
    return false;
  }

  return "detail" in record
    || "message" in record
    || "msg" in record
    || "title" in record
    || "traceId" in record;
}

function isNumericEnvelopeCode(code: unknown): boolean {
  if (typeof code === "number") {
    return Number.isFinite(code);
  }
  if (typeof code === "string") {
    return /^-?\d+$/.test(code.trim());
  }
  return false;
}

function readEnvelopeMessage(envelope: Envelope<unknown>): string | undefined {
  for (const candidate of [envelope.message, envelope.msg, envelope.detail, envelope.title]) {
    if (typeof candidate === "string" && candidate.trim().length > 0) {
      return candidate.trim();
    }
  }

  return undefined;
}

function isSuccessCode(code: number | string | undefined): boolean {
  if (code === undefined || code === null) {
    return true;
  }

  const parsed = Number(trim(String(code)));
  return Number.isFinite(parsed) && isSdkWorkSuccessCode(parsed);
}

function toSession(value: unknown): IamSession {
  const remote = value && typeof value === "object" ? value as RemoteSession : {};
  const accessToken = optionalString(remote.accessToken);
  const authToken = optionalString(remote.authToken);

  if (!accessToken) {
    throw new Error("SDKWork IAM session is missing accessToken");
  }

  if (!authToken) {
    throw new Error("SDKWork IAM session is missing authToken");
  }

  const expiresAt = optionalString(remote.expiresAt);
  const refreshToken = optionalString(remote.refreshToken);
  const sessionId = optionalString(remote.sessionId);

  return {
    accessToken,
    authToken,
    ...(remote.context ? { context: createIamAppContext(remote.context) } : {}),
    ...(expiresAt !== undefined ? { expiresAt } : {}),
    ...(refreshToken !== undefined ? { refreshToken } : {}),
    ...(sessionId !== undefined ? { sessionId } : {}),
    ...(remote.user ? { user: toUser(remote.user) } : {}),
  };
}

function toUser(value: unknown): IamUser {
  const remote = value && typeof value === "object" ? value as RemoteUser : {};
  const displayName =
    optionalString(remote.displayName)
    || optionalString(remote.nickname)
    || optionalString(remote.name)
    || optionalString(remote.username)
    || optionalString(remote.email)
    || "SDKWork User";

  const avatar = readSdkworkMediaResource(remote.avatar);
  const email = optionalString(remote.email);
  const id = optionalString(remote.userId) || optionalString(remote.id);
  const username = optionalString(remote.username);

  return {
    displayName,
    ...(avatar !== undefined ? { avatar } : {}),
    ...(email !== undefined ? { email } : {}),
    ...(id !== undefined ? { id } : {}),
    ...(username !== undefined ? { username } : {}),
  };
}

function optionalString(value: unknown): string | undefined {
  const normalized = typeof value === "string" ? trim(value) : "";
  return isBlank(normalized) ? undefined : normalized;
}

function normalizeCurrentSessionUpdateBody(
  body?: Record<string, unknown>,
): Record<string, unknown> | undefined {
  if (!body) {
    return body;
  }

  const loginScope = optionalString(body.loginScope)?.toUpperCase();
  if (loginScope === "TENANT") {
    return {
      ...body,
      ...buildTenantCurrentSessionUpdateBody(),
    };
  }

  return body;
}

export type { IamAppSdkClient, IamBackendSdkClient, IamSdkResourceClient };
