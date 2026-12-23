/**
 * Operator transport wiring for the unified official-account aggregate.
 *
 * The CRUD implementation lives in `@sdkwork/iam-pc-official-accounts`; this
 * module only maps the backend-admin controller's own resource-account actions
 * onto the shared operator operations. Every action keeps its existing wire
 * shape:
 *
 * - `createAccountSetup` still performs the one-click setup
 *   (integration → client → resource account) for the requested channel kind;
 * - profile, credentials, provider configuration, and the enable switch stay
 *   separate writes, so the drawer's dependency order and dirty checks keep
 *   working unchanged;
 * - the enable switch still updates the account and its login integration.
 */
/**
 * Operator transport wiring for the unified official-account aggregate.
 *
 * The CRUD implementation lives in `@sdkwork/iam-pc-official-accounts`; this
 * module only maps the backend-admin controller's own resource-account actions
 * onto the shared operator operations. Every action keeps its existing wire
 * shape:
 *
 * - `createAccountSetup` still performs the one-click setup
 *   (integration -> client -> resource account) for the requested channel kind;
 * - a panel save prefers the batched `updateAccount` action when the host
 *   controller exposes it, so one edit issues at most one account PATCH and
 *   one integration sync PATCH instead of replaying every field group;
 * - hosts without the batched action keep the legacy per-group actions;
 * - the enable switch still updates the account and its login integration.
 */
import {
  DEFAULT_OPERATOR_CAPABILITIES,
  createOfficialAccountsController,
  createOperatorTransport,
  toOfficialAccount,
} from "@sdkwork/iam-pc-official-accounts";
import type {
  OfficialAccountsEncryptMode,
  OfficialAccountsOperatorOperations,
  OfficialAccountsOperatorUpdateGroups,
  OfficialAccountsPage,
  OfficialAccountsProviderConfig,
  OfficialAccount,
  OfficialAccountsController,
  OfficialAccountDraft,
} from "@sdkwork/iam-pc-official-accounts";

import type {
  SdkworkIamOauthAccountConfig,
  SdkworkIamOauthAccountUpdateDraft,
  SdkworkIamOauthAdminController,
} from "../types/oauth-admin-types";
import { readAccountIntegrationId, readDisplayName, readResourceAccountId, readResourceAccountKind } from "../utils/oauth-admin-utils";

/** Default page size when a caller does not ask for one. */
const DEFAULT_PAGE_SIZE = 20;

/** Structural equality for domain lists (order is meaningful in the drawer). */
function sameStringList(
  left: readonly string[] | undefined,
  right: readonly string[] | undefined,
): boolean {
  const a = left ?? [];
  const b = right ?? [];
  return a.length === b.length && a.every((value, index) => value === b[index]);
}

/** Deep structural equality for the JSON documents inside provider config. */
function sameDocument(left: unknown, right: unknown): boolean {
  if (left === right) return true;
  if (
    left === null
    || right === null
    || typeof left !== "object"
    || typeof right !== "object"
  ) {
    return false;
  }
  if (Array.isArray(left) || Array.isArray(right)) {
    if (!Array.isArray(left) || !Array.isArray(right) || left.length !== right.length) {
      return false;
    }
    return left.every((value, index) => sameDocument(value, right[index]));
  }
  const leftRecord = left as Record<string, unknown>;
  const rightRecord = right as Record<string, unknown>;
  const leftKeys = Object.keys(leftRecord).filter((key) => leftRecord[key] !== undefined);
  const rightKeys = Object.keys(rightRecord).filter((key) => rightRecord[key] !== undefined);
  if (leftKeys.length !== rightKeys.length) return false;
  return leftKeys.every(
    (key) => Object.prototype.hasOwnProperty.call(rightRecord, key)
      && sameDocument(leftRecord[key], rightRecord[key]),
  );
}

/** Normalizes the two wire spellings of the plaintext push mode for comparison. */
function normalizedEncryptMode(value: unknown): OfficialAccountsEncryptMode {
  return value === "compatible" || value === "safe" ? value : "plaintext";
}

function recordOfValue(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {};
}

/**
 * Merges a submitted provider-configuration patch onto the stored document.
 *
 * Blank push secrets mean "keep the stored value" (the panel never echoes a
 * stored token or EncodingAESKey); clearing them is not a supported operation.
 */
function mergeProviderConfig(
  stored: OfficialAccountsProviderConfig | undefined,
  incoming: OfficialAccountsProviderConfig,
): SdkworkIamOauthAccountConfig {
  const storedRecord = recordOfValue(stored);
  const incomingRecord = recordOfValue(incoming);
  const merged: Record<string, unknown> = { ...storedRecord, ...incomingRecord };
  if (incoming.notify !== undefined) {
    const storedNotify = recordOfValue(storedRecord.notify);
    const nextNotify: Record<string, unknown> = { ...storedNotify, ...incoming.notify };
    const token = incoming.notify.token?.trim() ?? "";
    if (token === "") {
      if (typeof storedNotify.token === "string" && storedNotify.token.trim() !== "") {
        nextNotify.token = storedNotify.token;
      } else {
        delete nextNotify.token;
      }
    } else {
      nextNotify.token = token;
    }
    const encodingAesKey = incoming.notify.encodingAesKey?.trim() ?? "";
    if (encodingAesKey === "") {
      if (
        typeof storedNotify.encodingAesKey === "string"
        && storedNotify.encodingAesKey.trim() !== ""
      ) {
        nextNotify.encodingAesKey = storedNotify.encodingAesKey;
      } else {
        delete nextNotify.encodingAesKey;
      }
    } else {
      nextNotify.encodingAesKey = encodingAesKey;
    }
    if (incoming.notify.encryptMode !== undefined) {
      // The shared panel spells the plaintext mode `plaintext`; the stored
      // provider document spells it `plain`.
      nextNotify.encryptMode = incoming.notify.encryptMode === "plaintext"
        ? "plain"
        : incoming.notify.encryptMode;
    }
    merged.notify = nextNotify;
  }
  if (incoming.messageAutomation !== undefined) {
    merged.messageAutomation = incoming.messageAutomation;
  }
  return merged as unknown as SdkworkIamOauthAccountConfig;
}

/** Whether a submitted configuration group differs from the stored account. */
function providerConfigChanged(
  account: OfficialAccount,
  stored: OfficialAccountsProviderConfig | undefined,
  incoming: OfficialAccountsProviderConfig,
): boolean {
  if (
    incoming.logoUrl !== undefined
    && (incoming.logoUrl ?? "").trim() !== (account.logoUrl ?? "").trim()
  ) {
    return true;
  }
  if (
    incoming.jsSecureDomains !== undefined
    && !sameStringList(incoming.jsSecureDomains, account.jsSecureDomains)
  ) {
    return true;
  }
  if (
    incoming.webAuthDomains !== undefined
    && !sameStringList(incoming.webAuthDomains, account.webAuthDomains)
  ) {
    return true;
  }
  if (
    incoming.businessDomains !== undefined
    && !sameStringList(incoming.businessDomains, account.businessDomains)
  ) {
    return true;
  }
  if (
    incoming.redirectUri !== undefined
    && (incoming.redirectUri ?? "").trim() !== (account.redirectUri ?? "").trim()
  ) {
    return true;
  }
  if (
    incoming.customMenu !== undefined
    && !sameDocument(incoming.customMenu, account.customMenu)
  ) {
    return true;
  }
  if (incoming.notify !== undefined) {
    const storedNotify = recordOfValue(stored?.notify);
    if (
      incoming.notify.url !== undefined
      && (incoming.notify.url ?? "").trim()
        !== (typeof storedNotify.url === "string" ? storedNotify.url.trim() : "")
    ) {
      return true;
    }
    if ((incoming.notify.token?.trim() ?? "") !== "") return true;
    if ((incoming.notify.encodingAesKey?.trim() ?? "") !== "") return true;
    if (
      incoming.notify.encryptMode !== undefined
      && normalizedEncryptMode(incoming.notify.encryptMode)
        !== normalizedEncryptMode(storedNotify.encryptMode)
    ) {
      return true;
    }
    if (
      incoming.notify.dataFormat !== undefined
      && incoming.notify.dataFormat !== storedNotify.dataFormat
    ) {
      return true;
    }
  }
  const handled = new Set([
    "logoUrl",
    "jsSecureDomains",
    "webAuthDomains",
    "businessDomains",
    "redirectUri",
    "customMenu",
    "notify",
  ]);
  const storedRecord = recordOfValue(stored);
  for (const [key, value] of Object.entries(recordOfValue(incoming))) {
    if (handled.has(key)) continue;
    if (!sameDocument(value, storedRecord[key])) return true;
  }
  return false;
}

/**
 * Normalizes one backend record, tolerating a record this package cannot read.
 * @param record - the controller's resource-account record.
 * @returns the shared account model, when readable.
 */
function toAccount(record: unknown): OfficialAccount | undefined {
  try {
    return toOfficialAccount(record as Record<string, unknown>);
  } catch {
    return undefined;
  }
}

/**
 * Maps the backend-admin controller onto the shared operator operations.
 * @param controller - the OAuth admin controller that owns the backend SDK.
 * @returns the operations `createOperatorTransport` consumes.
 */
export function createOfficialAccountOperatorOperations(
  controller: SdkworkIamOauthAdminController,
): OfficialAccountsOperatorOperations {
  /**
   * Resolves the login integration behind a resource account. The shared
   * transport addresses accounts by id; the backend actions that also touch the
   * integration still need its id.
   * @param resourceAccountId - the resource account id.
   * @returns the linked integration id, or an empty string when unlinked.
   */
  const integrationIdOf = (resourceAccountId: string): string => {
    const record = controller.getState().resourceAccounts.find(
      (candidate) => readResourceAccountId(candidate) === resourceAccountId,
    );
    return readAccountIntegrationId(record);
  };

  /**
   * Reads the stored record of one resource account.
   * @param resourceAccountId - the resource account id.
   * @returns the raw record, when the snapshot holds it.
   */
  const recordOf = (resourceAccountId: string): unknown => controller.getState().resourceAccounts.find(
    (candidate) => readResourceAccountId(candidate) === resourceAccountId,
  );

  const updateAccountSetup = controller.updateAccountSetup;

  return {
    ...(updateAccountSetup === undefined
      ? {}
      : {
        async updateAccount(
          id: string,
          groups: OfficialAccountsOperatorUpdateGroups,
        ): Promise<unknown> {
          const record = recordOf(id);
          const account = record === undefined ? undefined : toAccount(record);
          const storedConfig = account?.providerConfig;
          const body: SdkworkIamOauthAccountUpdateDraft = {};
          let changed = false;

          if (groups.profile !== undefined) {
            const displayName = (groups.profile.displayName ?? readDisplayName(record)).trim();
            if (displayName !== "") {
              if (account === undefined || displayName !== account.displayName) {
                body.displayName = displayName;
                changed = true;
              }
              if (groups.profile.accountType !== undefined) {
                const next = groups.profile.accountType.trim();
                const current = account?.accountType ?? "service";
                if (account === undefined || next !== current) {
                  body.accountType = next;
                  changed = true;
                }
              }
              if (groups.profile.originalId !== undefined) {
                const next = groups.profile.originalId.trim();
                const current = account?.originalId ?? "";
                if (account === undefined || next !== current) {
                  body.originalId = next;
                  changed = true;
                }
              }
            }
          }

          if (groups.credentials !== undefined) {
            const appId = groups.credentials.appId?.trim() ?? "";
            if (
              appId !== ""
              && (account === undefined || appId !== (account.appId ?? "").trim())
            ) {
              body.appId = appId;
              changed = true;
            }
            const appSecret = groups.credentials.appSecret?.trim() ?? "";
            if (appSecret !== "") {
              // A non-empty secret always rotates; a blank field keeps the stored one.
              body.appSecret = appSecret;
              changed = true;
            }
          }

          if (groups.config !== undefined) {
            if (
              account === undefined
              || providerConfigChanged(account, storedConfig, groups.config)
            ) {
              body.config = mergeProviderConfig(storedConfig, groups.config);
              changed = true;
            }
          }

          if (
            groups.enabled !== undefined
            && (account === undefined || groups.enabled !== account.enabled)
          ) {
            body.enabled = groups.enabled;
            changed = true;
          }

          if (
            groups.qrDefaultEnabled !== undefined
            && (account === undefined
              || groups.qrDefaultEnabled !== (account.qrDefaultEnabled ?? false))
          ) {
            body.qrDefaultEnabled = groups.qrDefaultEnabled;
            changed = true;
          }

          if (!changed) {
            // Nothing differs from the stored row (the paged list still
            // refreshes once through the shared controller's post-save load).
            return record ?? { resourceAccountId: id };
          }
          return updateAccountSetup.call(controller, id, body);
        },
      }),
    async list(query): Promise<OfficialAccountsPage> {
      const page = query.page ?? 1;
      const pageSize = query.pageSize ?? DEFAULT_PAGE_SIZE;
      const params: Record<string, unknown> = { page, page_size: pageSize };
      if (query.q !== undefined && query.q.trim() !== "") params.q = query.q.trim();
      if (query.accountType !== undefined && query.accountType !== "") {
        params.accountType = query.accountType;
      }
      if (query.authorizationStatus !== undefined && query.authorizationStatus !== "") {
        params.authorizationStatus = query.authorizationStatus;
      }
      if (query.enabled !== undefined && query.enabled !== "") params.enabled = query.enabled;
      // The shared controller refreshes its list after a mutation. The visible
      // list of this page owns its own paged session, so the transport reads a
      // page without disturbing that session's page, filters, or status.
      const readPage = controller.listResourceAccountPage;
      if (typeof readPage !== "function") {
        return { items: [], totalItems: 0, page, pageSize };
      }
      const listPage = await readPage.call(controller, params);
      const pageInfo = listPage.pageInfo;
      return {
        items: listPage.items
          .filter((item) => readResourceAccountKind(item) === "official_account")
          .map(toAccount)
          .filter((account): account is OfficialAccount => account !== undefined),
        totalItems: Number(pageInfo?.totalItems ?? listPage.items.length),
        page: pageInfo?.page ?? page,
        pageSize: pageInfo?.pageSize ?? pageSize,
      };
    },
    async create(draft: OfficialAccountDraft) {
      const kind = draft.resourceAccountKind ?? "official_account";
      // The shared panel hands over its flat draft; the backend one-click setup
      // takes the developer-configuration document. Fold the panel fields into
      // that document so a create never drops the domains, notification, logo,
      // or menu draft the operator entered.
      // The shared draft model and the backend document describe the same
      // provider configuration; their menu arrays differ only in mutability.
      const config = {
        ...((draft.config ?? {}) as unknown as SdkworkIamOauthAccountConfig),
        ...(draft.logoUrl === undefined ? {} : { logoUrl: draft.logoUrl }),
        ...(draft.jsSecureDomains === undefined
          ? {}
          : { jsSecureDomains: [...draft.jsSecureDomains] }),
        ...(draft.webAuthDomains === undefined
          ? {}
          : { webAuthDomains: [...draft.webAuthDomains] }),
        ...(draft.businessDomains === undefined
          ? {}
          : { businessDomains: [...draft.businessDomains] }),
        ...(draft.customMenu === undefined ? {} : { customMenu: draft.customMenu }),
        ...(draft.redirectUri === undefined ? {} : { redirectUri: draft.redirectUri }),
        ...(draft.notifyUrl === undefined
          && draft.notifyToken === undefined
          && draft.notifyEncodingAesKey === undefined
          && draft.notifyEncryptMode === undefined
          ? {}
          : {
            notify: {
              ...(draft.notifyUrl === undefined ? {} : { url: draft.notifyUrl }),
              ...(draft.notifyToken === undefined ? {} : { token: draft.notifyToken }),
              ...(draft.notifyEncodingAesKey === undefined
                ? {}
                : { encodingAesKey: draft.notifyEncodingAesKey }),
              ...(draft.notifyEncryptMode === undefined
                ? {}
                : {
                  // The shared panel spells the plaintext mode `plaintext`;
                  // the backend account document spells it `plain`.
                  encryptMode: draft.notifyEncryptMode === "plaintext"
                    ? "plain"
                    : draft.notifyEncryptMode,
                }),
            },
          }),
      } as unknown as SdkworkIamOauthAccountConfig;
      return controller.createAccountSetup(kind, {
        ...(draft.accountType === undefined ? {} : { accountType: draft.accountType }),
        appId: draft.appId ?? "",
        appSecret: draft.appSecret ?? "",
        config,
        displayName: draft.displayName,
        enabled: draft.enabled ?? true,
        ...(draft.originalId === undefined ? {} : { originalId: draft.originalId }),
        redirectUri: draft.redirectUri ?? config.redirectUri ?? "",
      });
    },
    async updateProfile(id, profile) {
      // The backend profile action addresses the row by its display name as
      // well, so a group that omits it inherits the stored one.
      const displayName = profile.displayName ?? readDisplayName(recordOf(id));
      if (displayName === "") {
        return;
      }
      await controller.updateAccountProfile(id, integrationIdOf(id), {
        displayName,
        ...(profile.accountType === undefined ? {} : { accountType: profile.accountType }),
        ...(profile.originalId === undefined ? {} : { originalId: profile.originalId }),
      });
    },
    async updateCredentials(id, credentials) {
      await controller.updateAccountCredentials(id, credentials);
    },
    async updateConfig(id, config) {
      // Both models describe the same `provider_config_json` document; the
      // shared model keeps provider-owned keys open, the backend model names
      // the ones it interprets.
      // The backend replaces `provider_config_json` wholesale, so a partial
      // group (for example only `customMenu`) must be merged onto the stored
      // document or it would erase the domains, notify secrets, and the
      // message-automation policy (agent binding + reply rules).
      const stored = toAccount(recordOf(id))?.providerConfig ?? {};
      const merged = {
        ...stored,
        ...config,
        ...(config.notify === undefined
          ? {}
          : { notify: { ...(stored.notify ?? {}), ...config.notify } }),
        ...(config.messageAutomation === undefined
          ? {}
          : { messageAutomation: config.messageAutomation }),
      };
      await controller.updateAccountConfig(
        id,
        merged as unknown as SdkworkIamOauthAccountConfig,
      );
    },
    async remove(id) {
      await controller.deleteResourceAccount(id);
    },
    async setEnabled(id, enabled) {
      await controller.setResourceAccountEnabled(id, integrationIdOf(id), enabled);
    },
    async setQrLogin(id, enabled) {
      await controller.setResourceAccountQrLogin(id, enabled);
    },
    async createFollowQrCode(id) {
      const qr = await controller.createAccountFollowQrCode(id);
      return {
        qrCode: qr.qrCode,
        qrContent: qr.qrContent,
        scene: qr.scene,
        ticket: qr.ticket,
        permanent: qr.permanent,
        expireSeconds: qr.expireSeconds,
        qrMode: qr.qrMode,
      };
    },
    async runVerification(id) {
      await controller.runResourceAccountVerification(id);
    },
    toAccount,
  };
}

/**
 * Builds the operator-mode official-account controller over a backend-admin
 * controller.
 *
 * @param controller - the OAuth admin controller that owns the backend SDK.
 * @returns the shared controller with the operator capability set.
 */
export function createIamOauthOfficialAccountController(
  controller: SdkworkIamOauthAdminController,
): OfficialAccountsController {
  return createOfficialAccountsController(
    createOperatorTransport(createOfficialAccountOperatorOperations(controller)),
    DEFAULT_OPERATOR_CAPABILITIES,
  );
}
