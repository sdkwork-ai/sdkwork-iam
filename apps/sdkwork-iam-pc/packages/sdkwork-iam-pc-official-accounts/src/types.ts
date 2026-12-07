/**
 * Public contract of the shared official-account surface.
 *
 * One "official account" is a `wechat` row of the unified IAM OAuth aggregate
 * (`iam_oauth_resource_account`, `resource_account_kind = 'official_account'`).
 * It is administered either by an operator (`operator_authorized_account`,
 * backend-admin / console hosts) or by the account's own maintainer
 * (`self_managed_account`, app hosts); the administration mode travels in the
 * existing `access_mode` column and is never a second state machine.
 *
 * Everything in this module is transport-agnostic: a host injects an
 * {@link OfficialAccountsTransport} built from its own SDK slice through
 * `createOperatorTransport` / `createSelfServiceTransport` (or a host-specific
 * adapter), so the package never performs raw HTTP, never assembles
 * authentication headers, and never imports a host SDK.
 */

/** WeChat message-push encryption mode (`明文` / `兼容` / `安全`). */
export type OfficialAccountsEncryptMode = "plaintext" | "compatible" | "safe"

/** How the account is administered, mirroring `iam_oauth_resource_account.access_mode`. */
export type OfficialAccountsAccessMode =
  | "self_managed_account"
  | "operator_authorized_account"

/** Channel kind of the unified resource account. */
export type OfficialAccountsResourceAccountKind = "official_account" | "mini_program"

/** Re-export of the host-agnostic agent directory the panel consumes. */
export type { AgentSelectorDirectory as OfficialAccountsAgentDirectory } from "@sdkwork/agents-pc-agent-selector"

/** Agent bound to an official account's message flow. */
export interface OfficialAccountsMessageAgentBinding {
  /** SDKWork agent id (`AgentRecord.agentId`). */
  agentId: string
  /** Display name captured at association time. */
  displayName?: string
  /** Agent code captured at association time. */
  code?: string
  /** Whether unmatched messages are forwarded to the agent. */
  enabled: boolean
  /** Whether the answer is delivered through WeChat customer service. */
  replyViaCustomerService: boolean
  /** Per-request timeout in seconds (5–120). */
  responseTimeoutSeconds: number
  /** Text sent when the agent fails or times out. */
  fallbackText: string
}

/** How a keyword rule compares the incoming text. */
export type OfficialAccountsKeywordMatchMode = "exact" | "contains" | "prefix"

/** One keyword reply rule. */
export interface OfficialAccountsKeywordReplyRule {
  /** Stable rule id; echoed in the server ledger. */
  id: string
  /** Whether the rule participates in matching. */
  enabled: boolean
  /** Comparison mode. */
  matchMode: OfficialAccountsKeywordMatchMode
  /** Trigger keywords; any match wins. */
  keywords: string[]
  /** Immediate reply text. */
  replyText: string
  /** Optional agent id that handles the message instead of replying directly. */
  replyAgentId?: string
}

/** Welcome, keyword, and default reply policy. */
export interface OfficialAccountsMessageReplyPolicy {
  /** Whether the subscribe welcome message is enabled. */
  welcomeEnabled: boolean
  /** Welcome text sent on subscribe. */
  welcomeText: string
  /** Whether the fallback default reply is enabled. */
  defaultEnabled: boolean
  /** Fallback text sent when no keyword and no agent apply. */
  defaultText: string
  /** Keyword rules, evaluated in order. */
  keywordRules: OfficialAccountsKeywordReplyRule[]
}

/**
 * The complete `messageAutomation` policy document stored inside
 * `provider_config_json` and evaluated by the IAM callback workflow.
 */
export interface OfficialAccountsMessageAutomation {
  /** Master switch; when off the callback is acknowledged only. */
  enabled: boolean
  /** Bound agent, when any. */
  agent?: OfficialAccountsMessageAgentBinding
  /** Welcome, keyword, and default replies. */
  reply: OfficialAccountsMessageReplyPolicy
}

/** What a verification run checks. */
export type OfficialAccountsVerificationKind = "domain" | "webhook" | "authorization"

/** What a custom-menu button does when tapped. */
export type OfficialAccountsMenuActionKind = "click" | "view" | "miniprogram"

/** One custom-menu button (WeChat `button` / `sub_button` shape). */
export interface OfficialAccountsMenuButton {
  /**
   * Stable editor id so selection and React keys survive renames and reorders.
   * It is not the WeChat event key; `click` uses {@link message}.
   */
  key?: string
  /** Button label as displayed in the WeChat official-account menu. */
  name: string
  /** Tap action; omitted for a parent button that only opens sub-buttons. */
  type?: OfficialAccountsMenuActionKind
  /** Target URL for `view`, and the fallback URL for `miniprogram`. */
  url?: string
  /** `miniprogram`: target mini-program AppID. */
  appId?: string
  /** `miniprogram`: required path inside the target mini program. */
  pagePath?: string
  /** `click`: provider EventKey pushed to the server callback. */
  message?: string
  /** Imported WeChat action this editor cannot publish losslessly yet. */
  unsupportedType?: string
  /** Original provider payload retained until the operator converts it. */
  providerAction?: Record<string, unknown>
  /** Second-level buttons; a parent button with sub-buttons has no type. */
  subButtons?: OfficialAccountsMenuButton[]
}

/** One stored revision of a custom-menu draft, kept for rollback. */
export interface OfficialAccountsMenuVersion {
  /** Monotonic version number; the live draft carries the highest one. */
  version: number
  /** The top-level buttons of that revision. */
  buttons: OfficialAccountsMenuButton[]
  /** When the revision was saved locally. */
  savedAt?: string
  /** When the revision was published to the WeChat console. */
  publishedAt?: string
  /** Whether the revision came from the local draft or the WeChat console. */
  source?: "database" | "wechat"
}

/** The editable custom-menu draft. */
export interface OfficialAccountsMenu {
  buttons: OfficialAccountsMenuButton[]
  /** Monotonic version of this draft; absent for legacy documents (treated as 0). */
  version?: number
  /** Timestamp of the stored draft, when reported. */
  updatedAt?: string
  /** Timestamp of the last successful WeChat publication, when reported. */
  publishedAt?: string
  /** Whether the live draft came from the local store or the WeChat console. */
  source?: "database" | "wechat"
  /** Older revisions kept for conflict resolution and rollback (newest first). */
  history?: OfficialAccountsMenuVersion[]
}

/**
 * Strongly typed view of the `provider_config_json` subdocument
 * (`D5`): domain sets, menu draft, logo, notification and the verification
 * file. Hosts that carry extra provider keys may keep them; this package only
 * reads the documented members.
 */
export interface OfficialAccountsProviderConfig {
  /** Logo reference (`drive://…`) or a legacy delivery URL. */
  logoUrl?: string
  /** OAuth callback URL the WeChat console expects for this account. */
  redirectUri?: string
  /** WeChat JS interface security domains (parent domains cover subdomains). */
  jsSecureDomains?: readonly string[]
  /** WeChat web-authorization callback domains. */
  webAuthDomains?: readonly string[]
  /** WeChat business domains. */
  businessDomains?: readonly string[]
  /** Custom-menu draft. */
  customMenu?: OfficialAccountsMenu
  /** The account-level WeChat `MP_verify_*.txt` document. */
  verifyFile?: { fileName?: string; content?: string }
  /** Message-push server configuration. */
  notify?: {
    url?: string
    token?: string
    encodingAesKey?: string
    encryptMode?: string
    dataFormat?: string
  }
  /**
   * Official-account message automation policy: the bound agent, the
   * welcome/keyword/default replies, and whether the agent answers through
   * customer service. Owned by the account, evaluated by the callback workflow.
   */
  messageAutomation?: OfficialAccountsMessageAutomation
  /** Provider-owned keys this package does not interpret. */
  [key: string]: unknown
}

/** One official account as the panel renders it. Secrets are never present. */
export interface OfficialAccount {
  /** Stable account id used by retrieve/update/delete (`D3`: never rewritten). */
  id: string
  /** WeChat 公众号 AppID. */
  appId: string
  /** Account display name. */
  displayName: string
  /** WeChat account type (`service` / `subscription`), when recorded. */
  accountType?: string
  /** WeChat account original id, when recorded. */
  originalId?: string
  /** Logo URL (a Drive `drive://` reference or a legacy delivery URL). */
  logoUrl?: string
  /** Whether an AppSecret is stored (the value itself is write-only). */
  hasAppSecret: boolean
  /** Message-push endpoint, when configured. */
  notifyUrl?: string
  /** Whether a message-push verification token is stored. */
  hasNotifyToken: boolean
  /** Whether a message-push EncodingAESKey is stored. */
  hasEncodingAesKey: boolean
  /** Message-push encryption mode. */
  notifyEncryptMode: OfficialAccountsEncryptMode
  /** WeChat JS interface security domains (parent domains cover subdomains). */
  jsSecureDomains: readonly string[]
  /** WeChat web-authorization callback domains. */
  webAuthDomains: readonly string[]
  /** Effective provider callback URL of the account's login surface, when set. */
  redirectUri?: string
  /** WeChat business domains. */
  businessDomains: readonly string[]
  /** Current custom-menu draft. */
  customMenu: OfficialAccountsMenu
  /** Whether the account is enabled for publishing. */
  enabled: boolean
  /** Lifecycle status reported by the API (`active`). */
  status: string
  /** Creation timestamp, when reported. */
  createdAt?: string
  /** Last update timestamp, when reported. */
  updatedAt?: string
  /** Administration mode (`D1`); operator lists annotate `self_managed_account`. */
  accessMode?: OfficialAccountsAccessMode
  /** Organization the account belongs to (`'0'` is the platform sentinel). */
  organizationId?: string
  /** Resolved organization name, when the directory reports one. */
  organizationName?: string
  /** Maintainer of a self-managed account (`D2`), when reported. */
  maintainerUserId?: string
  /** Resolved maintainer display name, when the directory reports one. */
  maintainerDisplayName?: string
  /** Resolved maintainer username, when the directory reports one. */
  maintainerUsername?: string
  /** Whether the account is the scan-login default (operator accounts only, `D4`). */
  qrDefaultEnabled?: boolean
  /** Channel kind of the unified resource account. */
  resourceAccountKind?: OfficialAccountsResourceAccountKind
  /** Operator-side authorization state (`authorized` / `pending`). */
  authorizationStatus?: string
  /** Operator-side provider configuration subdocument (`D5`), when reported. */
  providerConfig?: OfficialAccountsProviderConfig
}

/** Write payload of create. Empty secrets keep the stored value. */
export interface OfficialAccountDraft {
  /** WeChat 公众号 AppID; required on create, immutable on update. */
  appId?: string
  /** Account display name. */
  displayName: string
  /** WeChat account type. */
  accountType?: string
  /** WeChat original id. */
  originalId?: string
  /** Logo URL (a Drive `drive://` reference or a legacy delivery URL). */
  logoUrl?: string
  /** AppSecret, write-only. */
  appSecret?: string
  /** Message-push endpoint. */
  notifyUrl?: string
  /** Message-push verification token, write-only. */
  notifyToken?: string
  /** Message-push EncodingAESKey, write-only. */
  notifyEncodingAesKey?: string
  /** Message-push encryption mode. */
  notifyEncryptMode?: OfficialAccountsEncryptMode
  /** WeChat JS interface security domains. */
  jsSecureDomains?: readonly string[]
  /** WeChat web-authorization callback domains. */
  webAuthDomains?: readonly string[]
  /** WeChat business domains. */
  businessDomains?: readonly string[]
  /** Custom-menu draft. */
  customMenu?: OfficialAccountsMenu
  /** Whether the account is enabled. */
  enabled?: boolean
  /** Whether the account is the scan-login default (operator hosts only). */
  qrDefaultEnabled?: boolean
  /** Operator create: the provider configuration document to persist. */
  config?: OfficialAccountsProviderConfig
  /** Operator create: OAuth callback URL the login integration should use. */
  redirectUri?: string
  /** Operator create: channel kind, defaulting to `official_account`. */
  resourceAccountKind?: OfficialAccountsResourceAccountKind
  /** Operator create: reuse this integration instead of matching by AppID. */
  integrationId?: string
}

/** Profile fields of an operator patch. */
export interface OfficialAccountsProfilePatch {
  displayName?: string
  accountType?: string
  originalId?: string
}

/** Credential fields of an operator patch (empty secret keeps the stored one). */
export interface OfficialAccountsCredentialsPatch {
  appId?: string
  appSecret?: string
}

/**
 * Update payload.
 *
 * Hosts may send the panel-shaped fields directly, or group them for an
 * operator transport that persists each group through its own action:
 * `profile` → display name / type / original id, `credentials` → AppID /
 * AppSecret, `config` → the `provider_config_json` document, `enabled` → the
 * enable switch. A grouped patch is applied in that dependency order so a
 * partial failure never stores half an edit.
 */
export type OfficialAccountsPatch = Partial<OfficialAccountDraft> & {
  profile?: OfficialAccountsProfilePatch
  credentials?: OfficialAccountsCredentialsPatch
  config?: OfficialAccountsProviderConfig
}

/** List query the panel issues. */
export interface OfficialAccountsQuery {
  /** One-based page number. */
  page?: number
  /** Page size. */
  pageSize?: number
  /** Case-insensitive search over display name, AppID, and original id. */
  q?: string
  /** Operator-side account-type filter. */
  accountType?: string
  /** Operator-side authorization filter (`authorized` / `pending`). */
  authorizationStatus?: string
  /** Operator-side enabled filter (`"0"` / `"1"`). */
  enabled?: string
  /** Operator-side channel filter. */
  resourceAccountKind?: OfficialAccountsResourceAccountKind
}

/** One page of official accounts. */
export interface OfficialAccountsPage {
  /** Accounts on this page. */
  items: readonly OfficialAccount[]
  /** Total accounts matching the query. */
  totalItems: number
  /** One-based page number. */
  page: number
  /** Page size. */
  pageSize: number
}

/** The custom-menu draft of one account, as the menu actions return it. */
export interface OfficialAccountsCustomMenuContext {
  /** Account the draft belongs to. */
  accountId: string
  /** The stored draft. */
  menu: OfficialAccountsMenu
  /** Display name the editor header shows, when the surface knows it. */
  displayName?: string
  /** Logo the editor preview shows, when the surface knows it. */
  logoUrl?: string
  /** Whether the live draft came from the local store or the WeChat console. */
  source?: "database" | "wechat" | "empty"
  /** The live draft version, repeated for callers that ignore the menu body. */
  version?: number
}

/** Result of pushing a menu draft to the WeChat console. */
export interface OfficialAccountsCustomMenuPublishResult {
  /** Account the draft was published for. */
  accountId: string
  /** Whether the channel accepted the draft. */
  published: boolean
  /** Whether the draft was persisted before publishing. */
  saved?: boolean
  /** Why publication did not happen, when it did not. */
  reason?: "backend_unavailable" | "publish_failed"
  /** Provider error text for `publish_failed`. */
  errorMessage?: string
  /** The draft as stored after the operation. */
  context?: OfficialAccountsCustomMenuContext
  /** Publication timestamp, when reported. */
  publishedAt?: string
}

/** One WeChat follow (parameterized) QR code. */
export interface OfficialAccountsFollowQrCode {
  /** Image URL the channel returned. */
  qrCode: string
  /** Content encoded in the QR, when reported. */
  qrContent?: string
  /** Scene value, when reported. */
  scene?: string
  /** Ticket the channel issued, when reported. */
  ticket?: string
  /** Whether the QR never expires. */
  permanent?: boolean
  /** Lifetime in seconds (`0` for permanent QRs). */
  expireSeconds?: number
  /** Channel the QR belongs to. */
  qrMode?: string
}

/**
 * Transport port the controller and panel consume.
 *
 * The IAM backend SDK (`iam.oauth.resourceAccounts.*`), the IAM app SDK
 * (`iam.oauth.officialAccounts.*`), and any product host implement this narrow
 * face, so the package never creates an HTTP client or reads auth headers.
 * Members marked optional are capabilities a host may not expose; the
 * controller refuses the matching action with a typed error instead of
 * pretending it happened.
 */
export interface OfficialAccountsTransport {
  /** @param query - page, page size, search text, and operator filters. */
  list(query?: OfficialAccountsQuery): Promise<OfficialAccountsPage>
  /** @param draft - the new account; AppID is required. */
  create(draft: OfficialAccountDraft): Promise<OfficialAccount>
  /** @param id - account id. @param patch - fields (or field groups) to change. */
  update(id: string, patch: OfficialAccountsPatch): Promise<OfficialAccount>
  /** @param id - account id. */
  delete(id: string): Promise<void>
  /** @param id - account id. @param config - the provider configuration document. */
  updateConfig(id: string, config: OfficialAccountsProviderConfig): Promise<OfficialAccount>
  /** @param id - account id. */
  loadCustomMenu(id: string): Promise<OfficialAccountsCustomMenuContext>
  /** @param id - account id. @param draft - the complete menu draft. */
  saveCustomMenu(
    id: string,
    draft: OfficialAccountsMenu,
  ): Promise<OfficialAccountsCustomMenuContext>
  /** @param id - account id. @param draft - the draft to push to the channel. */
  publishCustomMenu?(
    id: string,
    draft: OfficialAccountsMenu,
  ): Promise<OfficialAccountsCustomMenuPublishResult>
  /**
   * Pull the live WeChat menu into the stored draft (a new version).
   * @param id - account id.
   * @param baseVersion - the version the caller last saw, for conflict checks.
   */
  syncCustomMenu?(id: string, baseVersion?: number): Promise<OfficialAccountsCustomMenuContext>
  /**
   * Restore a stored revision as the new live draft (and publish it, when the
   * host supports publishing).
   * @param id - account id.
   * @param version - the revision to restore.
   * @param baseVersion - the version the caller last saw, for conflict checks.
   */
  rollbackCustomMenu?(
    id: string,
    version: number,
    baseVersion?: number,
  ): Promise<OfficialAccountsCustomMenuContext>
  /** @param id - account id. @param enabled - target value. */
  setEnabled(id: string, enabled: boolean): Promise<void>
  /** @param id - account id. @param enabled - whether it is the scan-login default. */
  setQrLogin?(id: string, enabled: boolean): Promise<void>
  /** @param id - account id. */
  createFollowQrCode?(id: string): Promise<OfficialAccountsFollowQrCode>
  /** @param id - account id. @param kind - what to verify. */
  runVerification?(id: string, kind: OfficialAccountsVerificationKind): Promise<void>
}

/**
 * What the host allows in the current surface.
 *
 * `mode` selects the administration posture (`D1`); each flag switches one
 * section or action off without forking the implementation.
 */
export interface OfficialAccountsCapabilities {
  /** Administration posture of the host surface. */
  mode: "operator" | "self-service"
  /** Operator may edit AppID / AppSecret; self-service users fill their own. */
  editCredentials: boolean
  /** Only operator surfaces may push a menu draft to the WeChat console. */
  publishMenu: boolean
  /** Operator may manage scan-login (QR) settings of the account. */
  manageQrLogin: boolean
  /** The three WeChat protected-domain sets are editable. */
  manageDomains: boolean
  /** The message-push (notify) server configuration is editable. */
  manageNotify: boolean
  /** The account may be deleted from this surface. */
  deleteAccount: boolean
  /**
   * Follow (parameterized) QR generation is available. Requires a transport
   * that implements `createFollowQrCode`; the operator adapter does, while the
   * self-service app transport does not, so it defaults off there.
   */
  manageFollowQrCode: boolean
  /**
   * The live WeChat menu may be pulled into the draft. Requires a transport
   * that implements `syncCustomMenu` and the provider credentials.
   */
  refreshMenu?: boolean
  /**
   * Older menu revisions may be restored and published. Requires a transport
   * that implements `rollbackCustomMenu`.
   */
  rollbackMenu?: boolean
  /**
   * The message automation editor (welcome/keyword/default replies and agent
   * forwarding) is available. Defaults on; a read-only host sets it false.
   */
  manageMessageAutomation?: boolean
  /**
   * The account's agent may be associated. Defaults on; the action additionally
   * requires the host to inject an agent directory.
   */
  manageAgentBinding?: boolean
}

/** Panel/controller state. */
export interface OfficialAccountsState {
  /** Load phase. */
  status: "idle" | "loading" | "ready" | "error"
  /** Loaded accounts. */
  accounts: readonly OfficialAccount[]
  /** Total accounts matching the query. */
  totalItems: number
  /** One-based page number. */
  page: number
  /** Page size. */
  pageSize: number
  /** Active search text. */
  query: string
  /** Latest failure message, cleared by the next successful load. */
  error?: string
}
