import type { AgentSelectorLabels } from "@sdkwork/agents-pc-agent-selector";

/**
 * Copy of the official-account message automation surface.
 *
 * The block lives in its own module so the keyword/welcome/default editor and
 * the agent association dialog stay one cohesive unit; hosts that render the
 * shared panel get the bilingual catalog through
 * {@link OfficialAccountsMessages.automation}.
 */
export interface OfficialAccountsAutomationMessages {
  /** Title of the association dialog. */
  agentTitle: string;
  /** Description of the association dialog. */
  agentDescription: string;
  /** Row action that opens the association dialog. */
  agentAction: string;
  /** Shown when no agent is bound. */
  agentNone: string;
  /** Label of the currently bound agent. */
  agentBound: string;
  /** Footer save action. */
  agentSave: string;
  /** Footer save-in-progress label. */
  agentSaving: string;
  /** Unbind action. */
  agentUnbind: string;
  /** Unbind confirmation title. */
  agentUnbindTitle: string;
  /** Unbind confirmation body. */
  agentUnbindDescription: string;
  /** Failure of the association write. */
  agentSaveFailed: string;
  /** Row action that opens the message settings dialog. */
  settingsAction: string;
  /** Message settings dialog title. */
  settingsTitle: string;
  /** Message settings dialog description. */
  settingsDescription: string;
  /** Master switch label. */
  enabled: string;
  /** Master switch hint. */
  enabledHint: string;
  /** Agent section heading. */
  sectionAgent: string;
  /** Agent section hint. */
  sectionAgentHint: string;
  /** Forwarding switch label. */
  forwardEnabled: string;
  /** Forwarding switch hint. */
  forwardEnabledHint: string;
  /** Customer-service reply switch label. */
  customerServiceEnabled: string;
  /** Customer-service reply hint. */
  customerServiceEnabledHint: string;
  /** Agent timeout label. */
  timeout: string;
  /** Agent timeout hint. */
  timeoutHint: string;
  /** Agent fallback text label. */
  fallbackText: string;
  /** Agent fallback placeholder. */
  fallbackPlaceholder: string;
  /** Welcome section heading. */
  sectionWelcome: string;
  /** Welcome switch label. */
  welcomeEnabled: string;
  /** Welcome text label. */
  welcomeText: string;
  /** Welcome text placeholder. */
  welcomePlaceholder: string;
  /** Default reply section heading. */
  sectionDefault: string;
  /** Default reply switch label. */
  defaultEnabled: string;
  /** Default reply text label. */
  defaultText: string;
  /** Default reply placeholder. */
  defaultPlaceholder: string;
  /** Keyword section heading. */
  sectionKeywords: string;
  /** Keyword section hint. */
  keywordsHint: string;
  /** Add-rule action. */
  addRule: string;
  /** Remove-rule action. */
  removeRule: string;
  /** Rule enabled label. */
  ruleEnabled: string;
  /** Rule match-mode label. */
  ruleMatchMode: string;
  /** Rule keywords label. */
  ruleKeywords: string;
  /** Rule keywords placeholder. */
  ruleKeywordsPlaceholder: string;
  /** Rule reply label. */
  ruleReply: string;
  /** Rule reply placeholder. */
  ruleReplyPlaceholder: string;
  /** Exact match option. */
  matchExact: string;
  /** Contains match option. */
  matchContains: string;
  /** Prefix match option. */
  matchPrefix: string;
  /** Empty keyword list. */
  emptyRules: string;
  /** Save action. */
  save: string;
  /** Saving label. */
  saving: string;
  /** Save failure. */
  saveFailed: string;
  /** Cancel action. */
  cancel: string;
  /** Keywords-required validation. */
  validationKeywords: string;
  /** Reply-required validation. */
  validationReply: string;
  /** Timeout validation. */
  validationTimeout: string;
  /** Agent-required validation. */
  validationAgent: string;
  /** Customer-service delivery must stay on while forwarding is enabled. */
  validationCustomerService: string;
  /** Selector copy. */
  selector: AgentSelectorLabels;
}

/** Chinese copy of the message automation surface. */
export const OFFICIAL_ACCOUNTS_AUTOMATION_MESSAGES_ZH_CN: OfficialAccountsAutomationMessages = {
  agentTitle: "关联智能体",
  agentDescription: "选择处理该公众号消息的智能体。留空并保存即可解除关联。",
  agentAction: "关联智能体",
  agentNone: "未关联智能体",
  agentBound: "已关联",
  agentSave: "保存关联",
  agentSaving: "保存中…",
  agentUnbind: "解除关联",
  agentUnbindTitle: "解除智能体关联",
  agentUnbindDescription: "解除后，该公众号将不再把消息转发给此智能体。",
  agentSaveFailed: "智能体关联保存失败。",
  settingsAction: "消息设置",
  settingsTitle: "公众号消息设置",
  settingsDescription: "配置欢迎语、关键词回复、默认回复，以及是否转发给智能体并通过客服消息回复。",
  enabled: "启用消息自动处理",
  enabledHint: "关闭后仅完成微信回调校验，不自动回复也不转发智能体。",
  sectionAgent: "智能体处理",
  sectionAgentHint: "大模型响应较慢，未命中关键词的消息会先立即回应，再由智能体通过客服消息补充回答。",
  forwardEnabled: "转发给智能体",
  forwardEnabledHint: "未命中关键词的消息交给已关联的智能体处理。",
  customerServiceEnabled: "通过客服消息回复",
  customerServiceEnabledHint: "智能体回答后以公众号客服消息发送给用户；需要公众号具备客服消息权限。",
  timeout: "智能体超时（秒）",
  timeoutHint: "5–120 秒。超时后发送兜底话术。",
  fallbackText: "兜底话术",
  fallbackPlaceholder: "例如：抱歉，智能助手暂时无法回答，请稍后再试。",
  sectionWelcome: "关注欢迎语",
  welcomeEnabled: "启用关注欢迎语",
  welcomeText: "欢迎语内容",
  welcomePlaceholder: "例如：欢迎关注，回复“价格”查看套餐。",
  sectionDefault: "默认回复",
  defaultEnabled: "启用默认回复",
  defaultText: "默认回复内容",
  defaultPlaceholder: "未命中关键词时立即回复的内容。",
  sectionKeywords: "关键词回复",
  keywordsHint: "按顺序匹配，命中第一条即生效。关键词不区分大小写。",
  addRule: "添加关键词规则",
  removeRule: "删除",
  ruleEnabled: "启用",
  ruleMatchMode: "匹配方式",
  ruleKeywords: "关键词",
  ruleKeywordsPlaceholder: "多个关键词用逗号分隔，例如：价格, 套餐",
  ruleReply: "回复内容",
  ruleReplyPlaceholder: "命中关键词后立即回复的内容。",
  matchExact: "完全匹配",
  matchContains: "包含关键词",
  matchPrefix: "前缀匹配",
  emptyRules: "还没有关键词规则。",
  save: "保存设置",
  saving: "保存中…",
  saveFailed: "消息设置保存失败。",
  cancel: "取消",
  validationKeywords: "请至少填写一个关键词。",
  validationReply: "请填写回复内容。",
  validationTimeout: "超时时间需在 5–120 秒之间。",
  validationAgent: "请先关联智能体。",
  validationCustomerService: "启用智能体转发时必须开启客服消息回复，否则回答无法送达。",
  selector: {
    title: "选择智能体",
    searchPlaceholder: "搜索名称、编码或描述",
    searchAction: "搜索",
    clearSearch: "清除搜索",
    empty: "暂无可关联的智能体。",
    emptyForQuery: "没有匹配的智能体。",
    loading: "正在加载智能体…",
    error: "智能体列表加载失败。",
    retry: "重试",
    loadMore: "加载更多",
    loadingMore: "加载中…",
    selected: "已选择",
    clear: "清除选择",
    scopeHint: "仅显示当前身份可用的智能体。",
    listLabel: "可关联的智能体",
    resultsSummary: "共 {count} 个智能体",
    statusLabels: {
      active: "已启用",
      draft: "草稿",
      disabled: "已停用",
      archived: "已归档",
    },
  },
};

/** English copy of the message automation surface. */
export const OFFICIAL_ACCOUNTS_AUTOMATION_MESSAGES_EN_US: OfficialAccountsAutomationMessages = {
  agentTitle: "Associate agent",
  agentDescription: "Choose the agent that handles this official account's messages. Clear the selection and save to unbind.",
  agentAction: "Associate agent",
  agentNone: "No agent associated",
  agentBound: "Associated",
  agentSave: "Save association",
  agentSaving: "Saving…",
  agentUnbind: "Unbind",
  agentUnbindTitle: "Unbind agent",
  agentUnbindDescription: "This official account will stop forwarding messages to the agent.",
  agentSaveFailed: "The agent association could not be saved.",
  settingsAction: "Message settings",
  settingsTitle: "Official account message settings",
  settingsDescription: "Configure the welcome message, keyword replies, the default reply, and whether messages are forwarded to an agent and answered through customer service.",
  enabled: "Enable message automation",
  enabledHint: "When off, the WeChat callback is verified only; nothing is replied or forwarded.",
  sectionAgent: "Agent handling",
  sectionAgentHint: "Large-model answers are slow, so messages that match no keyword are acknowledged first and completed by the agent through a customer-service message.",
  forwardEnabled: "Forward to the agent",
  forwardEnabledHint: "Messages that match no keyword are handed to the associated agent.",
  customerServiceEnabled: "Reply through customer service",
  customerServiceEnabledHint: "The agent's answer is delivered as a customer-service message; the account must have that permission.",
  timeout: "Agent timeout (seconds)",
  timeoutHint: "5–120 seconds. The fallback text is sent after a timeout.",
  fallbackText: "Fallback text",
  fallbackPlaceholder: "For example: Sorry, the assistant cannot answer right now. Please try again later.",
  sectionWelcome: "Follow welcome message",
  welcomeEnabled: "Enable the welcome message",
  welcomeText: "Welcome text",
  welcomePlaceholder: "For example: Welcome! Reply “price” to see the plans.",
  sectionDefault: "Default reply",
  defaultEnabled: "Enable the default reply",
  defaultText: "Default reply text",
  defaultPlaceholder: "Sent immediately when no keyword matches.",
  sectionKeywords: "Keyword replies",
  keywordsHint: "Rules are evaluated in order and the first match wins. Keywords are case-insensitive.",
  addRule: "Add keyword rule",
  removeRule: "Remove",
  ruleEnabled: "Enabled",
  ruleMatchMode: "Match mode",
  ruleKeywords: "Keywords",
  ruleKeywordsPlaceholder: "Comma-separated, for example: price, plans",
  ruleReply: "Reply text",
  ruleReplyPlaceholder: "Sent immediately when the keyword matches.",
  matchExact: "Exact",
  matchContains: "Contains",
  matchPrefix: "Prefix",
  emptyRules: "No keyword rules yet.",
  save: "Save settings",
  saving: "Saving…",
  saveFailed: "The message settings could not be saved.",
  cancel: "Cancel",
  validationKeywords: "Enter at least one keyword.",
  validationReply: "Enter the reply text.",
  validationTimeout: "The timeout must be between 5 and 120 seconds.",
  validationAgent: "Associate an agent first.",
  validationCustomerService: "Customer-service replies must stay on while agent forwarding is enabled, otherwise the answer cannot be delivered.",
  selector: {
    title: "Select an agent",
    searchPlaceholder: "Search name, code, or description",
    searchAction: "Search",
    clearSearch: "Clear search",
    empty: "No agent is available.",
    emptyForQuery: "No agent matches the search.",
    loading: "Loading agents…",
    error: "The agent list could not be loaded.",
    retry: "Retry",
    loadMore: "Load more",
    loadingMore: "Loading…",
    selected: "Selected",
    clear: "Clear selection",
    scopeHint: "Only agents available to the current identity are shown.",
    listLabel: "Available agents",
    resultsSummary: "{count} agent(s)",
    statusLabels: {
      active: "Active",
      draft: "Draft",
      disabled: "Disabled",
      archived: "Archived",
    },
  },
};
