//! Official-account message notification workflow.
//!
//! WeChat pushes an official-account message, event, or menu click to the
//! account's standard notify URL. The callback must answer within five seconds,
//! which is shorter than any useful large-model round trip. This module therefore
//! separates *receipt* from *reply*:
//!
//! 1. [`load_official_account_message_context`] resolves the tenant-scoped
//!    account, its callback secrets, and its `messageAutomation` policy from
//!    `provider_config_json`.
//! 2. [`OfficialAccountNotificationReceiver`] is the multi-tenant, channel-neutral
//!    receive port. Its WeChat implementation records the delivery, evaluates the
//!    welcome/keyword/default rules, and either returns a passive reply in the
//!    callback response or acknowledges the callback and schedules an
//!    asynchronous agent/customer-service reply.
//! 3. Slow work is a separate stage: an [`OfficialAccountAgentReplyClient`] asks
//!    the bound agent for an answer, and an
//!    [`OfficialAccountCustomerServiceSender`] delivers it through WeChat's
//!    customer-service message API. Neither port is tied to a specific agent
//!    runtime or transport, so a host can replace either one without touching
//!    the rule engine or the callback verifier.
//!
//! The policy document lives under `messageAutomation` in
//! `iam_oauth_resource_account.provider_config_json`, which already preserves
//! unknown keys. No second state machine and no second account table is
//! introduced; the association, the reply rules, and the forwarding switch are
//! one policy document owned by the account.
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{PgPool, Row};
use std::sync::Arc;
use std::time::Duration;

use crate::official_account_notify::{
    channel_from_resource_account_kind, normalize_encrypt_mode, WechatNotification,
    WechatNotifyChannel, WechatNotifyHttpResponse,
};

/// Root key of the policy document inside `provider_config_json`.
pub const MESSAGE_AUTOMATION_CONFIG_KEY: &str = "messageAutomation";

/// Upper bound for a keyword reply body (WeChat text limit is 2048 bytes).
const MAX_REPLY_BYTES: usize = 2048;
/// Upper bound for a keyword or welcome reply configured by an operator.
const MAX_CONFIGURED_TEXT_BYTES: usize = 2000;
/// Default agent reply timeout when the policy does not set one.
const DEFAULT_AGENT_TIMEOUT_SECONDS: u32 = 30;
/// WeChat customer-service text limit.
const MAX_CUSTOMER_SERVICE_BYTES: usize = 2000;

/// Rule identifier reserved for the subscribe welcome message.
pub const WELCOME_RULE_ID: &str = "welcome";
/// Rule identifier reserved for the fallback default reply.
pub const DEFAULT_RULE_ID: &str = "default";

/// How a keyword rule compares the incoming text with its keyword list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeywordMatchMode {
    /// The complete, trimmed message equals the keyword.
    Exact,
    /// The message contains the keyword (default, case-insensitive).
    #[default]
    Contains,
    /// The message starts with the keyword (case-insensitive).
    Prefix,
}

impl KeywordMatchMode {
    fn matches(self, message: &str, keyword: &str) -> bool {
        let keyword = keyword.trim();
        if keyword.is_empty() {
            return false;
        }
        match self {
            Self::Exact => message.eq_ignore_ascii_case(keyword),
            Self::Contains => message.to_lowercase().contains(&keyword.to_lowercase()),
            Self::Prefix => message.to_lowercase().starts_with(&keyword.to_lowercase()),
        }
    }
}

/// One keyword reply rule.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KeywordReplyRule {
    /// Stable rule id; echoed in the message ledger.
    pub id: String,
    /// Whether the rule participates in matching.
    pub enabled: bool,
    /// Comparison mode.
    pub match_mode: KeywordMatchMode,
    /// Keywords that trigger the rule; any match wins.
    pub keywords: Vec<String>,
    /// Passive reply text. Empty forwards to `reply_agent_id` instead.
    pub reply_text: String,
    /// Optional agent id that handles the message instead of replying directly.
    pub reply_agent_id: Option<String>,
}

impl KeywordReplyRule {
    /// Whether the rule matches one text message.
    /// @param message - the trimmed message content.
    /// @returns true when any configured keyword matches.
    pub fn matches(&self, message: &str) -> bool {
        self.enabled
            && !message.trim().is_empty()
            && self
                .keywords
                .iter()
                .any(|keyword| self.match_mode.matches(message.trim(), keyword))
    }
}

/// Reply policy of one official account.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialAccountReplyPolicy {
    /// Whether the subscribe welcome reply is enabled.
    pub welcome_enabled: bool,
    /// Welcome text sent on `subscribe`.
    pub welcome_text: String,
    /// Whether the fallback default reply is enabled.
    pub default_enabled: bool,
    /// Fallback text sent when no keyword and no agent apply.
    pub default_text: String,
    /// Keyword rules, evaluated in order.
    pub keyword_rules: Vec<KeywordReplyRule>,
}

/// The agent bound to an official account.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialAccountAgentBinding {
    /// SDKWork agent id (`AgentRecord.agentId`).
    pub agent_id: String,
    /// Display name captured at association time.
    pub display_name: Option<String>,
    /// Agent code captured at association time.
    pub code: Option<String>,
    /// Whether unmatched messages are forwarded to this agent.
    pub enabled: bool,
    /// Whether the agent answer is delivered as a WeChat customer-service
    /// message (the only way to answer after the five-second callback window).
    pub reply_via_customer_service: bool,
    /// Per-request timeout for an agent answer.
    pub response_timeout_seconds: u32,
    /// Text sent when the agent fails or times out.
    pub fallback_text: String,
}

/// The complete `messageAutomation` policy document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialAccountMessageAutomation {
    /// Master switch. Disabled means the callback is acknowledged only.
    pub enabled: bool,
    /// Bound agent, if any.
    pub agent: Option<OfficialAccountAgentBinding>,
    /// Welcome, keyword, and default replies.
    pub reply: OfficialAccountReplyPolicy,
}

impl OfficialAccountMessageAutomation {
    /// Reads the policy out of a `provider_config_json` document.
    /// @param config - the stored provider configuration.
    /// @returns the parsed policy, or the disabled default.
    pub fn from_provider_config(config: &Value) -> Self {
        config
            .get(MESSAGE_AUTOMATION_CONFIG_KEY)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }

    /// Whether a usable agent is bound and forwarding is enabled.
    pub fn forwards_to_agent(&self) -> bool {
        self.enabled
            && self
                .agent
                .as_ref()
                .is_some_and(|agent| agent.enabled && !agent.agent_id.trim().is_empty())
    }
}

/// What the workflow should do with one delivery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OfficialAccountMessageDecision {
    /// Reply in the callback response, synchronously.
    ReplyText {
        /// Reply body.
        text: String,
        /// Rule that produced it (`welcome`, `default`, or a rule id).
        rule_id: String,
    },
    /// Acknowledge now and ask the bound agent for a reply.
    ForwardToAgent {
        /// The bound agent.
        agent: OfficialAccountAgentBinding,
        /// Immediate acknowledgement sent in the callback response, when any.
        ack_text: Option<String>,
        /// Rule that selected forwarding.
        rule_id: String,
    },
    /// Acknowledge without replying.
    Ignore {
        /// Machine-readable reason for diagnostics.
        reason: &'static str,
    },
}

impl OfficialAccountMessageDecision {
    /// Stable reply mode recorded in the message ledger.
    pub fn reply_mode(&self) -> &'static str {
        match self {
            Self::ReplyText { .. } => "passive_reply",
            Self::ForwardToAgent { .. } => "agent_forward",
            Self::Ignore { .. } => "acknowledge",
        }
    }

    /// Rule id recorded in the message ledger, when one applied.
    pub fn rule_id(&self) -> Option<&str> {
        match self {
            Self::ReplyText { rule_id, .. } | Self::ForwardToAgent { rule_id, .. } => {
                Some(rule_id.as_str())
            }
            Self::Ignore { .. } => None,
        }
    }
}

/// Evaluates the account policy against one verified notification.
///
/// Priority is stable and explainable: subscribe welcome, first matching
/// keyword rule, agent forwarding, fallback default reply. A keyword rule that
/// carries `reply_agent_id` forwards instead of replying, and its `reply_text`
/// (when present) becomes the immediate acknowledgement.
/// @param notification - the verified, normalized delivery.
/// @param automation - the account policy.
/// @returns the decision the workflow must execute.
pub fn decide_official_account_message(
    notification: &WechatNotification,
    automation: &OfficialAccountMessageAutomation,
) -> OfficialAccountMessageDecision {
    if !automation.enabled {
        return OfficialAccountMessageDecision::Ignore {
            reason: "automation_disabled",
        };
    }
    if notification.duplicate {
        return OfficialAccountMessageDecision::Ignore {
            reason: "duplicate_delivery",
        };
    }

    let reply = &automation.reply;
    let is_subscribe = notification
        .event
        .as_deref()
        .is_some_and(|event| event.eq_ignore_ascii_case("subscribe"));
    if is_subscribe {
        let text = reply.welcome_text.trim();
        if reply.welcome_enabled && !text.is_empty() {
            return OfficialAccountMessageDecision::ReplyText {
                text: truncate_bytes(text, MAX_CONFIGURED_TEXT_BYTES),
                rule_id: WELCOME_RULE_ID.to_string(),
            };
        }
    }

    let is_text = notification.msg_type.eq_ignore_ascii_case("text");
    let content = notification
        .content
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if is_text {
        if let Some(content) = content {
            if let Some(rule) = reply
                .keyword_rules
                .iter()
                .find(|rule| rule.matches(content))
            {
                let rule_id = if rule.id.trim().is_empty() {
                    "keyword".to_string()
                } else {
                    rule.id.clone()
                };
                if let Some(agent_id) = rule
                    .reply_agent_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    let base = automation.agent.clone().unwrap_or_default();
                    let has_global_binding = automation.agent.is_some();
                    let agent = OfficialAccountAgentBinding {
                        agent_id: agent_id.to_string(),
                        enabled: true,
                        // A keyword-level agent with no global binding still needs a
                        // delivery channel; customer service is the only way to
                        // answer after the callback returned.
                        reply_via_customer_service: base.reply_via_customer_service
                            || !has_global_binding,
                        response_timeout_seconds: if base.response_timeout_seconds == 0 {
                            DEFAULT_AGENT_TIMEOUT_SECONDS
                        } else {
                            base.response_timeout_seconds
                        },
                        ..base
                    };
                    let ack_text = Some(rule.reply_text.trim())
                        .filter(|value| !value.is_empty())
                        .map(|value| truncate_bytes(value, MAX_CONFIGURED_TEXT_BYTES));
                    return OfficialAccountMessageDecision::ForwardToAgent {
                        agent,
                        ack_text,
                        rule_id,
                    };
                }
                if !rule.reply_text.trim().is_empty() {
                    return OfficialAccountMessageDecision::ReplyText {
                        text: truncate_bytes(rule.reply_text.trim(), MAX_CONFIGURED_TEXT_BYTES),
                        rule_id,
                    };
                }
            }
        }
    }

    if is_text && automation.forwards_to_agent() {
        let agent = automation
            .agent
            .clone()
            .expect("forwards_to_agent checked the binding");
        let ack_text = if reply.default_enabled && !reply.default_text.trim().is_empty() {
            Some(truncate_bytes(
                reply.default_text.trim(),
                MAX_CONFIGURED_TEXT_BYTES,
            ))
        } else {
            None
        };
        return OfficialAccountMessageDecision::ForwardToAgent {
            agent,
            ack_text,
            rule_id: DEFAULT_RULE_ID.to_string(),
        };
    }

    if is_text && reply.default_enabled && !reply.default_text.trim().is_empty() {
        return OfficialAccountMessageDecision::ReplyText {
            text: truncate_bytes(reply.default_text.trim(), MAX_CONFIGURED_TEXT_BYTES),
            rule_id: DEFAULT_RULE_ID.to_string(),
        };
    }

    OfficialAccountMessageDecision::Ignore {
        reason: "no_matching_rule",
    }
}

/// The decision stage of the message workflow.
///
/// The default [`RuleBasedMessagePolicy`] implements the documented priority.
/// A host may replace it (for example with a tenant-level policy service, an
/// experiment router, or a human-handoff policy) without touching callback
/// verification, persistence, passive-reply construction, or the asynchronous
/// agent/customer-service legs.
pub trait OfficialAccountMessagePolicy: Send + Sync {
    /// Decides what to do with one verified delivery.
    fn decide(
        &self,
        notification: &WechatNotification,
        automation: &OfficialAccountMessageAutomation,
    ) -> OfficialAccountMessageDecision;
}

/// The default rule-based policy: welcome, keyword, agent forwarding, default.
#[derive(Clone, Copy, Debug, Default)]
pub struct RuleBasedMessagePolicy;

impl OfficialAccountMessagePolicy for RuleBasedMessagePolicy {
    fn decide(
        &self,
        notification: &WechatNotification,
        automation: &OfficialAccountMessageAutomation,
    ) -> OfficialAccountMessageDecision {
        decide_official_account_message(notification, automation)
    }
}

/// The resolved tenant-scoped context of one account callback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfficialAccountMessageContext {
    /// Tenant that owns the account (the multi-tenant routing key).
    pub tenant_id: String,
    /// Organization that owns the account (`'0'` is the platform sentinel).
    pub organization_id: String,
    /// Verified callback configuration.
    pub notify_config: crate::official_account_notify::OfficialAccountNotifyConfig,
    /// Decoded AppSecret, used for customer-service access tokens.
    pub app_secret: String,
    /// OAuth integration that owns the official account, used to resolve the
    /// scanned WeChat identity into an IAM login.
    pub integration_id: String,
    /// OAuth provider code of the integration (defaults to `wechat`).
    pub provider_code: String,
    /// Runtime application id pinned on the integration, when configured.
    pub integration_app_id: Option<String>,
    /// Parsed message policy.
    pub automation: OfficialAccountMessageAutomation,
}

/// Loads the tenant-scoped message context of one account.
/// @param pool - the IAM PostgreSQL pool.
/// @param account_id - the account id embedded in the notify URL.
/// @returns the resolved context, or a stable failure string.
pub async fn load_official_account_message_context(
    pool: &PgPool,
    account_id: &str,
) -> Result<OfficialAccountMessageContext, String> {
    let row = sqlx::query(
        "SELECT ra.tenant_id, ra.organization_id, ra.provider_account_id, \
                ra.resource_account_kind, ra.enabled, ra.provider_config_json, \
                COALESCE(NULLIF(wc.integration_id, ''), ra.integration_id) AS integration_id, \
                COALESCE(NULLIF(wc.provider_code, ''), ra.provider_code, 'wechat') AS provider_code, \
                i.app_id AS integration_app_id, \
                wc.encryption_mode, \
                app_secret.secret_ref AS app_secret_ref, \
                notify_token.secret_ref AS notify_token_ref, \
                encoding_aes_key.secret_ref AS notify_encoding_aes_key_ref \
         FROM iam_oauth_resource_account ra \
         LEFT JOIN LATERAL ( \
           SELECT w.id, w.integration_id, w.provider_code, w.encryption_mode \
           FROM iam_oauth_webhook_config w \
           WHERE w.tenant_id = ra.tenant_id AND w.resource_account_id = ra.id \
             AND w.webhook_kind = 'message_push' AND w.status = 'active' \
           ORDER BY w.created_at DESC, w.id DESC \
           LIMIT 1 \
         ) wc ON TRUE \
         LEFT JOIN iam_oauth_integration i \
           ON i.id = COALESCE(NULLIF(wc.integration_id, ''), ra.integration_id) \
         LEFT JOIN LATERAL ( \
           SELECT s.secret_ref \
           FROM iam_oauth_secret s \
           WHERE s.tenant_id = ra.tenant_id AND s.secret_owner_kind = 'resource_account' \
             AND s.secret_owner_id = ra.id AND s.secret_kind = 'app_secret' \
             AND s.status = 'active' \
           ORDER BY s.active_from DESC, s.id DESC \
           LIMIT 1 \
         ) app_secret ON TRUE \
         LEFT JOIN LATERAL ( \
           SELECT s.secret_ref \
           FROM iam_oauth_secret s \
           WHERE s.tenant_id = ra.tenant_id AND s.secret_owner_kind = 'webhook_config' \
             AND s.secret_owner_id = wc.id AND s.secret_kind = 'verification_token' \
             AND s.status = 'active' \
           ORDER BY s.active_from DESC, s.id DESC \
           LIMIT 1 \
         ) notify_token ON TRUE \
         LEFT JOIN LATERAL ( \
           SELECT s.secret_ref \
           FROM iam_oauth_secret s \
           WHERE s.tenant_id = ra.tenant_id AND s.secret_owner_kind = 'webhook_config' \
             AND s.secret_owner_id = wc.id AND s.secret_kind = 'encoding_aes_key' \
             AND s.status = 'active' \
           ORDER BY s.active_from DESC, s.id DESC \
           LIMIT 1 \
         ) encoding_aes_key ON TRUE \
         WHERE ra.id = $1",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| format!("load official account message context failed: {error}"))?
    .ok_or_else(|| "official account not found".to_string())?;

    let decode = |secret_ref: Option<String>, label: &str| -> Result<String, String> {
        match secret_ref {
            Some(secret_ref) if !secret_ref.trim().is_empty() => {
                let bytes = sdkwork_iam_bootstrap::decode_signing_secret_ref(&secret_ref)
                    .map_err(|error| format!("{label} could not be decoded: {error}"))?;
                String::from_utf8(bytes).map_err(|_| format!("{label} is not UTF-8"))
            }
            _ => Ok(String::new()),
        }
    };

    let resource_account_kind: String = row.get("resource_account_kind");
    let Some(channel) = channel_from_resource_account_kind(&resource_account_kind) else {
        return Err(format!(
            "resource account {account_id} is not a WeChat message-push account"
        ));
    };
    let provider_config_json: String = row.get("provider_config_json");
    let provider_config: Value = serde_json::from_str(&provider_config_json)
        .unwrap_or_else(|_| Value::Object(Default::default()));
    let notify_config = crate::official_account_notify::OfficialAccountNotifyConfig {
        channel,
        app_id: row.get("provider_account_id"),
        token: decode(row.get("notify_token_ref"), "notify token")?,
        encoding_aes_key: decode(row.get("notify_encoding_aes_key_ref"), "EncodingAESKey")?,
        encrypt_mode: normalize_encrypt_mode(
            row.get::<Option<String>, _>("encryption_mode").as_deref(),
        ),
        enabled: row.get::<i32, _>("enabled") != 0,
    };
    // A corrupt AppSecret must not break keyword/welcome replies: the
    // customer-service leg fails closed and the ledger records the reason.
    let app_secret = decode(row.get("app_secret_ref"), "AppSecret").unwrap_or_else(|error| {
        tracing::warn!(
            target: "sdkwork_iam_official_account_message",
            account_id,
            error = %error,
            "official-account AppSecret is unusable; customer-service replies are disabled"
        );
        String::new()
    });
    Ok(OfficialAccountMessageContext {
        tenant_id: row.get("tenant_id"),
        organization_id: row.get("organization_id"),
        notify_config,
        app_secret,
        integration_id: row
            .get::<Option<String>, _>("integration_id")
            .unwrap_or_default(),
        provider_code: row
            .get::<Option<String>, _>("provider_code")
            .unwrap_or_else(|| "wechat".to_string()),
        integration_app_id: row
            .get::<Option<String>, _>("integration_app_id")
            .filter(|value| !value.trim().is_empty()),
        automation: OfficialAccountMessageAutomation::from_provider_config(&provider_config),
    })
}

/// One inbound delivery handed to the workflow, already tenant-resolved.
#[derive(Clone, Debug)]
pub struct OfficialAccountNotificationEnvelope {
    /// Tenant that owns the account.
    pub tenant_id: String,
    /// Organization that owns the account.
    pub organization_id: String,
    /// Resolved account context.
    pub context: OfficialAccountMessageContext,
    /// Verified callback delivery.
    pub notification: WechatNotification,
}

/// The workflow outcome, including the raw callback response.
#[derive(Clone, Debug)]
pub struct OfficialAccountNotifyOutcome {
    /// The raw body WeChat receives.
    pub response: WechatNotifyHttpResponse,
    /// Executed decision, for diagnostics and tests.
    pub decision: OfficialAccountMessageDecision,
    /// Ledger row id, when the delivery was persisted.
    pub message_id: Option<i64>,
}

/// The unified, multi-tenant notification receive port.
///
/// A host implements this port once and can route any channel into it: the
/// envelope carries the tenant and organization, the account context, and a
/// channel-neutral notification. The port returns the raw callback response so
/// the wire protocol stays outside the workflow.
#[async_trait]
pub trait OfficialAccountNotificationReceiver: Send + Sync {
    /// Processes one verified delivery.
    /// @param envelope - the tenant-resolved delivery.
    /// @returns the callback response and the executed decision.
    async fn receive(
        &self,
        envelope: OfficialAccountNotificationEnvelope,
    ) -> Result<OfficialAccountNotifyOutcome, String>;
}

/// Request payload sent to an agent runtime for one official-account message.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OfficialAccountAgentRequest {
    /// Tenant of the account.
    pub tenant_id: String,
    /// Organization of the account.
    pub organization_id: String,
    /// Account id.
    pub account_id: String,
    /// Bound agent id.
    pub agent_id: String,
    /// Conversation key: the WeChat openid, so one follower keeps one thread.
    pub conversation_id: String,
    /// Message type (`text`, `event`, ...).
    pub message_type: String,
    /// Text content, when present.
    pub content: Option<String>,
    /// Event name, when present.
    pub event: Option<String>,
    /// Event key, when present.
    pub event_key: Option<String>,
    /// Provider message id, when present.
    pub message_id: Option<String>,
    /// Provider creation time (epoch seconds).
    pub create_time: i64,
}

/// One agent answer.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OfficialAccountAgentReply {
    /// Answer text delivered through customer service.
    pub reply_text: Option<String>,
    /// Optional rule/trace id returned by the agent runtime.
    pub trace_id: Option<String>,
}

/// Port to an agent runtime.
#[async_trait]
pub trait OfficialAccountAgentReplyClient: Send + Sync {
    /// Asks the bound agent for one answer.
    async fn request_reply(
        &self,
        request: OfficialAccountAgentRequest,
        timeout: Duration,
    ) -> Result<OfficialAccountAgentReply, String>;
}

/// Port that delivers an asynchronous answer through WeChat customer service.
#[async_trait]
pub trait OfficialAccountCustomerServiceSender: Send + Sync {
    /// Sends one text message to one follower.
    async fn send_text(
        &self,
        app_id: &str,
        app_secret: &str,
        open_id: &str,
        text: &str,
    ) -> Result<(), String>;
}

/// Agent client used when no runtime is configured: every forward fails closed
/// with a stable message so the fallback text is delivered instead.
#[derive(Clone, Debug, Default)]
pub struct UnconfiguredOfficialAccountAgentReplyClient;

#[async_trait]
impl OfficialAccountAgentReplyClient for UnconfiguredOfficialAccountAgentReplyClient {
    async fn request_reply(
        &self,
        _request: OfficialAccountAgentRequest,
        _timeout: Duration,
    ) -> Result<OfficialAccountAgentReply, String> {
        Err("official-account agent reply endpoint is not configured".to_string())
    }
}

/// HTTP agent client.
///
/// The endpoint is deployment configuration
/// (`SDKWORK_IAM_OFFICIAL_ACCOUNT_AGENT_REPLY_URL`), with optional bearer
/// authentication (`SDKWORK_IAM_OFFICIAL_ACCOUNT_AGENT_REPLY_TOKEN`). The request
/// body is [`OfficialAccountAgentRequest`]; the expected response is
/// [`OfficialAccountAgentReply`]. This keeps the IAM callback independent of a
/// specific agent transport while still giving a deployment a concrete,
/// standard envelope to plug an agent gateway into.
#[derive(Clone, Debug)]
pub struct HttpOfficialAccountAgentReplyClient {
    endpoint: String,
    token: String,
    client: reqwest::Client,
}

impl HttpOfficialAccountAgentReplyClient {
    /// Builds the client from environment configuration.
    /// @returns the client, or `None` when no endpoint is configured.
    pub fn from_env() -> Option<Self> {
        let endpoint = std::env::var("SDKWORK_IAM_OFFICIAL_ACCOUNT_AGENT_REPLY_URL")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())?;
        let token = std::env::var("SDKWORK_IAM_OFFICIAL_ACCOUNT_AGENT_REPLY_TOKEN")
            .ok()
            .map(|value| value.trim().to_string())
            .unwrap_or_default();
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .ok()?;
        Some(Self {
            endpoint,
            token,
            client,
        })
    }
}

#[async_trait]
impl OfficialAccountAgentReplyClient for HttpOfficialAccountAgentReplyClient {
    async fn request_reply(
        &self,
        request: OfficialAccountAgentRequest,
        timeout: Duration,
    ) -> Result<OfficialAccountAgentReply, String> {
        let mut builder = self
            .client
            .post(&self.endpoint)
            .timeout(timeout)
            .json(&request);
        if !self.token.is_empty() {
            builder = builder.bearer_auth(&self.token);
        }
        let response = builder
            .send()
            .await
            .map_err(|error| format!("agent reply request failed: {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "agent reply request returned HTTP {}",
                response.status().as_u16()
            ));
        }
        let body = response
            .text()
            .await
            .map_err(|error| format!("agent reply body could not be read: {error}"))?;
        parse_agent_reply(&body)
    }
}

/// Parses one agent answer body, accepting the SDKWork envelope as well as a
/// bare `{ replyText }` document.
/// @param body - raw response text.
/// @returns the parsed reply.
pub fn parse_agent_reply(body: &str) -> Result<OfficialAccountAgentReply, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|error| format!("agent reply is not JSON: {error}"))?;
    let data = value.get("data").unwrap_or(&value);
    let reply = OfficialAccountAgentReply {
        reply_text: data
            .get("replyText")
            .or_else(|| data.get("reply_text"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        trace_id: data
            .get("traceId")
            .or_else(|| data.get("trace_id"))
            .and_then(Value::as_str)
            .map(str::to_string),
    };
    if reply.reply_text.is_none() {
        return Err("agent reply did not contain replyText".to_string());
    }
    Ok(reply)
}

/// WeChat customer-service text sender.
#[derive(Clone, Debug)]
pub struct WechatMpCustomerServiceSender {
    pool: Arc<PgPool>,
    client: reqwest::Client,
}

impl WechatMpCustomerServiceSender {
    /// Binds the sender to the IAM pool used for access-token caching.
    pub fn new(pool: Arc<PgPool>) -> Self {
        Self {
            pool,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .build()
                .unwrap_or_default(),
        }
    }
}

#[async_trait]
impl OfficialAccountCustomerServiceSender for WechatMpCustomerServiceSender {
    async fn send_text(
        &self,
        app_id: &str,
        app_secret: &str,
        open_id: &str,
        text: &str,
    ) -> Result<(), String> {
        if app_secret.trim().is_empty() {
            return Err("official account AppSecret is not configured".to_string());
        }
        let text = truncate_bytes(text.trim(), MAX_CUSTOMER_SERVICE_BYTES);
        if text.is_empty() {
            return Err("customer-service reply text is empty".to_string());
        }
        let access_token =
            crate::fetch_wechat_mp_access_token(&self.pool, app_id, app_secret).await?;
        let response = self
            .client
            .post(format!(
                "{}/cgi-bin/message/custom/send",
                crate::wechat_mp_api_base()
            ))
            .query(&[("access_token", access_token.as_str())])
            .json(&json!({
                "touser": open_id,
                "msgtype": "text",
                "text": { "content": text },
            }))
            .send()
            .await
            .map_err(|error| format!("customer-service send failed: {error}"))?;
        let body = response
            .text()
            .await
            .map_err(|error| format!("customer-service response could not be read: {error}"))?;
        let value: Value = serde_json::from_str(&body)
            .map_err(|error| format!("customer-service response is not JSON: {error}"))?;
        match value.get("errcode").and_then(Value::as_i64).unwrap_or(0) {
            0 => Ok(()),
            code => Err(format!(
                "customer-service send was rejected (errcode {code}): {}",
                value
                    .get("errmsg")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown error")
            )),
        }
    }
}

/// The WeChat implementation of the unified receiver.
pub struct WechatOfficialAccountNotificationReceiver {
    pool: Arc<PgPool>,
    policy: Arc<dyn OfficialAccountMessagePolicy>,
    agent_client: Arc<dyn OfficialAccountAgentReplyClient>,
    customer_service: Arc<dyn OfficialAccountCustomerServiceSender>,
}

impl WechatOfficialAccountNotificationReceiver {
    /// Builds the receiver shipped by the IAM deployment.
    /// @param pool - IAM PostgreSQL pool.
    pub fn from_env(pool: Arc<PgPool>) -> Self {
        let agent_client: Arc<dyn OfficialAccountAgentReplyClient> =
            match HttpOfficialAccountAgentReplyClient::from_env() {
                Some(client) => Arc::new(client),
                None => Arc::new(UnconfiguredOfficialAccountAgentReplyClient),
            };
        Self {
            customer_service: Arc::new(WechatMpCustomerServiceSender::new(pool.clone())),
            pool,
            policy: Arc::new(RuleBasedMessagePolicy),
            agent_client,
        }
    }

    /// Builds a receiver with explicit ports (tests and custom hosts).
    pub fn with_ports(
        pool: Arc<PgPool>,
        agent_client: Arc<dyn OfficialAccountAgentReplyClient>,
        customer_service: Arc<dyn OfficialAccountCustomerServiceSender>,
    ) -> Self {
        Self {
            pool,
            policy: Arc::new(RuleBasedMessagePolicy),
            agent_client,
            customer_service,
        }
    }

    /// Replaces the decision stage while keeping the built-in ports.
    /// @param policy - the policy implementation to use.
    pub fn with_policy(mut self, policy: Arc<dyn OfficialAccountMessagePolicy>) -> Self {
        self.policy = policy;
        self
    }

    /// Writes an official-account follow/SCAN confirmation into the matching
    /// QR login session so the desktop poll can complete the login.
    ///
    /// QR login dispatch is independent of `messageAutomation`: an operator who
    /// disabled welcome replies must still be able to sign in by scanning.
    /// A dispatch failure is logged and never changes the callback
    /// acknowledgement, because WeChat only retries failed acknowledgements and
    /// the QR session can be retried by scanning again.
    async fn dispatch_follow_login_confirmation(
        &self,
        envelope: &OfficialAccountNotificationEnvelope,
        message_id: Option<i64>,
    ) {
        let Some(payload) = follow_login_event_payload(&envelope.notification) else {
            return;
        };
        if envelope.context.integration_id.trim().is_empty() {
            let error = "account has no OAuth integration";
            tracing::error!(
                target: "sdkwork_iam_official_account_message",
                tenant_id = %envelope.tenant_id,
                account_id = %envelope.notification.account_id,
                event = ?envelope.notification.event,
                error = %error,
                "official-account scan login skipped: account has no OAuth integration"
            );
            if let Some(message_id) = message_id {
                let _ = mark_follow_login_dispatch_error(&self.pool, message_id, error).await;
            }
            return;
        }
        match crate::wechat_mp::record_oauth_follow_login_confirmation(
            &self.pool,
            &envelope.tenant_id,
            &envelope.context.integration_id,
            &envelope.context.provider_code,
            envelope.context.integration_app_id.as_deref(),
            &payload,
        )
        .await
        {
            Ok(Some(confirmation)) => {
                tracing::info!(
                    target: "sdkwork_iam_official_account_message",
                    tenant_id = %confirmation.tenant_id,
                    account_id = %envelope.notification.account_id,
                    scene = %confirmation.scene,
                    provider = %confirmation.provider_code,
                    "official-account follow login confirmation recorded"
                );
            }
            Ok(None) => {
                tracing::debug!(
                    target: "sdkwork_iam_official_account_message",
                    tenant_id = %envelope.tenant_id,
                    account_id = %envelope.notification.account_id,
                    "official-account follow event did not match a live QR login session"
                );
            }
            Err(error) => {
                tracing::error!(
                    target: "sdkwork_iam_official_account_message",
                    tenant_id = %envelope.tenant_id,
                    account_id = %envelope.notification.account_id,
                    event = ?envelope.notification.event,
                    error = %error,
                    "official-account follow login dispatch failed"
                );
                if let Some(message_id) = message_id {
                    let _ = mark_follow_login_dispatch_error(&self.pool, message_id, &error).await;
                }
            }
        }
    }

    fn schedule_agent_reply(
        &self,
        envelope: &OfficialAccountNotificationEnvelope,
        agent: OfficialAccountAgentBinding,
        message_id: Option<i64>,
    ) {
        let pool = self.pool.clone();
        let agent_client = self.agent_client.clone();
        let customer_service = self.customer_service.clone();
        let notification = envelope.notification.clone();
        let context = envelope.context.clone();
        let request = OfficialAccountAgentRequest {
            tenant_id: envelope.tenant_id.clone(),
            organization_id: envelope.organization_id.clone(),
            account_id: envelope.notification.account_id.clone(),
            agent_id: agent.agent_id.clone(),
            conversation_id: notification.from_user.clone(),
            message_type: notification.msg_type.clone(),
            content: notification.content.clone(),
            event: notification.event.clone(),
            event_key: notification.event_key.clone(),
            message_id: notification.msg_id.clone(),
            create_time: notification.create_time,
        };
        let timeout_seconds = if agent.response_timeout_seconds == 0 {
            DEFAULT_AGENT_TIMEOUT_SECONDS
        } else {
            agent.response_timeout_seconds.min(120)
        };
        tokio::spawn(async move {
            let result = agent_client
                .request_reply(request, Duration::from_secs(timeout_seconds as u64))
                .await;
            let (reply_text, status, error) = match result {
                Ok(reply) => match reply.reply_text {
                    Some(text) if !text.trim().is_empty() => (text, "replied", None),
                    _ => (
                        fallback_text(&agent),
                        "fallback",
                        Some("agent returned an empty reply".to_string()),
                    ),
                },
                Err(error) => (fallback_text(&agent), "fallback", Some(error)),
            };
            let delivery = if agent.reply_via_customer_service {
                customer_service
                    .send_text(
                        &context.notify_config.app_id,
                        &context.app_secret,
                        &notification.from_user,
                        &reply_text,
                    )
                    .await
            } else {
                Err("customer-service reply is disabled for this binding".to_string())
            };
            let final_status = if delivery.is_ok() { status } else { "failed" };
            let final_error = delivery.err().or(error);
            if let Some(message_id) = message_id {
                if let Err(mark_error) =
                    mark_agent_result(&pool, message_id, final_status, final_error.as_deref()).await
                {
                    tracing::warn!(
                        target: "sdkwork_iam_official_account_message",
                        message_id,
                        error = %mark_error,
                        "could not record the agent reply result"
                    );
                }
            }
            if let Some(error) = final_error {
                tracing::warn!(
                    target: "sdkwork_iam_official_account_message",
                    message_id = ?message_id,
                    status = final_status,
                    error = %error,
                    "official-account agent reply did not complete"
                );
            }
        });
    }
}

#[async_trait]
impl OfficialAccountNotificationReceiver for WechatOfficialAccountNotificationReceiver {
    async fn receive(
        &self,
        envelope: OfficialAccountNotificationEnvelope,
    ) -> Result<OfficialAccountNotifyOutcome, String> {
        let decision = self
            .policy
            .decide(&envelope.notification, &envelope.context.automation);
        let recorded = record_official_account_message(
            &self.pool,
            &envelope.tenant_id,
            &envelope.organization_id,
            &envelope.notification,
        )
        .await
        .map_err(|error| {
            tracing::warn!(
                target: "sdkwork_iam_official_account_message",
                error = %error,
                "could not persist the official-account delivery"
            );
            error
        });
        let message_id = recorded.as_ref().ok().map(|record| record.id);
        // A duplicate is acknowledged without a second reply. The in-memory
        // replay guard already caught same-process retries; the ledger catches
        // retries after a restart.
        if recorded.as_ref().is_ok_and(|record| record.duplicate) {
            tracing::info!(
                target: "sdkwork_iam_official_account_message",
                tenant_id = %envelope.tenant_id,
                account_id = %envelope.notification.account_id,
                message_id = ?message_id,
                "official-account duplicate delivery acknowledged"
            );
            return Ok(OfficialAccountNotifyOutcome {
                response: success_response(),
                decision: OfficialAccountMessageDecision::Ignore {
                    reason: "duplicate_delivery",
                },
                message_id,
            });
        }
        self.dispatch_follow_login_confirmation(&envelope, message_id)
            .await;
        let outcome = match &decision {
            OfficialAccountMessageDecision::ReplyText { text, rule_id } => {
                let response = passive_text_response(&envelope, text);
                if let Some(message_id) = message_id {
                    let _ = mark_replied(
                        &self.pool,
                        message_id,
                        "passive_reply",
                        Some(rule_id),
                        Some(text),
                    )
                    .await;
                }
                response
            }
            OfficialAccountMessageDecision::ForwardToAgent {
                agent, ack_text, ..
            } => {
                if let Some(message_id) = message_id {
                    let _ = mark_forwarded(&self.pool, message_id, agent).await;
                }
                self.schedule_agent_reply(&envelope, agent.clone(), message_id);
                match ack_text {
                    Some(text) => passive_text_response(&envelope, text),
                    None => success_response(),
                }
            }
            OfficialAccountMessageDecision::Ignore { .. } => success_response(),
        };
        Ok(OfficialAccountNotifyOutcome {
            response: outcome,
            decision,
            message_id,
        })
    }
}

/// Builds the provider-event payload accepted by
/// [`crate::wechat_mp::record_oauth_follow_login_confirmation`] from a verified
/// channel-neutral notification.
fn follow_login_event_payload(notification: &WechatNotification) -> Option<Value> {
    if notification.channel != WechatNotifyChannel::OfficialAccount {
        return None;
    }
    let event = notification.event.as_deref()?.trim();
    if !event.eq_ignore_ascii_case("subscribe") && !event.eq_ignore_ascii_case("SCAN") {
        return None;
    }
    let event_key = notification.event_key.as_deref()?.trim();
    if event_key.is_empty() {
        return None;
    }
    // Only scan-login QR sessions use the generated `sdkwork-qr-` key prefix.
    // Other parameterized follow QRs (for example `follow:<accountId>`) must not
    // be mistaken for a login confirmation.
    let login_scene = event_key
        .strip_prefix(crate::wechat_mp::OAUTH_QR_SCENE_EVENT_KEY_PREFIX)
        .unwrap_or(event_key)
        .trim();
    if !login_scene.starts_with("sdkwork-qr-") {
        return None;
    }
    Some(json!({
        "MsgType": notification.msg_type,
        "Event": notification.event,
        "EventKey": notification.event_key,
        "FromUserName": notification.from_user,
        "UnionId": notification.union_id,
        "AccountId": notification.account_id,
    }))
}

fn fallback_text(agent: &OfficialAccountAgentBinding) -> String {
    let text = agent.fallback_text.trim();
    if text.is_empty() {
        "抱歉，智能助手暂时无法回答，请稍后再试。".to_string()
    } else {
        truncate_bytes(text, MAX_CONFIGURED_TEXT_BYTES)
    }
}

fn success_response() -> WechatNotifyHttpResponse {
    WechatNotifyHttpResponse {
        content_type: "text/plain; charset=utf-8",
        body: "success".to_string(),
    }
}

/// Builds the passive reply body for one delivery.
///
/// Safe and compatible mode replies are encrypted with the account
/// EncodingAESKey; a plaintext reply is returned when no key is configured.
fn passive_text_response(
    envelope: &OfficialAccountNotificationEnvelope,
    text: &str,
) -> WechatNotifyHttpResponse {
    let plain = build_passive_text_reply(&envelope.notification, text);
    let config = &envelope.context.notify_config;
    if config.encrypt_mode != "plaintext" && !config.encoding_aes_key.is_empty() {
        let timestamp = now_epoch_seconds();
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        match crate::encrypt_reply_envelope(
            &config.encoding_aes_key,
            &config.token,
            &config.app_id,
            &plain,
            timestamp,
            &nonce[..16.min(nonce.len())],
        ) {
            Ok(body) => {
                return WechatNotifyHttpResponse {
                    content_type: "application/xml; charset=utf-8",
                    body,
                }
            }
            Err(error) => {
                tracing::warn!(
                    target: "sdkwork_iam_official_account_message",
                    error = %error,
                    "could not encrypt the passive reply; sending plaintext"
                );
            }
        }
    }
    WechatNotifyHttpResponse {
        content_type: "application/xml; charset=utf-8",
        body: plain,
    }
}

/// Builds a plaintext text reply for one official-account message.
/// @param notification - the verified delivery.
/// @param content - reply text.
/// @returns the XML body WeChat expects.
pub fn build_passive_text_reply(notification: &WechatNotification, content: &str) -> String {
    format!(
        "<xml><ToUserName><![CDATA[{to}]]></ToUserName>\
         <FromUserName><![CDATA[{from}]]></FromUserName>\
         <CreateTime>{created}</CreateTime>\
         <MsgType><![CDATA[text]]></MsgType>\
         <Content><![CDATA[{content}]]></Content></xml>",
        to = escape_cdata(&notification.from_user),
        from = escape_cdata(&notification.to_user),
        created = now_epoch_seconds(),
        content = escape_cdata(&truncate_bytes(content, MAX_REPLY_BYTES)),
    )
}

fn escape_cdata(value: &str) -> String {
    // A literal `]]>` would terminate the CDATA section early.
    value.replace("]]>", "]]]]><![CDATA[>")
}

fn truncate_bytes(value: &str, limit: usize) -> String {
    if value.len() <= limit {
        return value.to_string();
    }
    let mut end = limit;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_string()
}

fn now_epoch_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// Stable dedupe key of one delivery, scoped to the account.
pub fn official_account_message_dedupe_key(notification: &WechatNotification) -> String {
    match notification
        .msg_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(msg_id) => format!("{}:msg:{msg_id}", notification.account_id),
        None => format!(
            "{}:event:{}:{}:{}:{}",
            notification.account_id,
            notification.event.as_deref().unwrap_or("-"),
            notification.from_user,
            notification.event_key.as_deref().unwrap_or("-"),
            notification.create_time,
        ),
    }
}

/// One persisted delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordedOfficialAccountMessage {
    /// Ledger row id.
    pub id: i64,
    /// Whether the same delivery was already recorded.
    pub duplicate: bool,
}

/// Inserts one delivery into the ledger, idempotently.
pub async fn record_official_account_message(
    pool: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    notification: &WechatNotification,
) -> Result<RecordedOfficialAccountMessage, String> {
    let dedupe_key = official_account_message_dedupe_key(notification);
    let inserted: Option<i64> = sqlx::query_scalar(
        "INSERT INTO iam_official_account_message \
           (tenant_id, organization_id, account_id, channel, from_user, to_user, msg_type, \
            event, event_key, content, msg_id, create_time, dedupe_key, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 'received') \
         ON CONFLICT (tenant_id, dedupe_key) DO NOTHING \
         RETURNING id",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(&notification.account_id)
    .bind(notification.channel.as_str())
    .bind(&notification.from_user)
    .bind(&notification.to_user)
    .bind(&notification.msg_type)
    .bind(notification.event.as_deref())
    .bind(notification.event_key.as_deref())
    .bind(notification.content.as_deref())
    .bind(notification.msg_id.as_deref())
    .bind(notification.create_time)
    .bind(&dedupe_key)
    .fetch_optional(pool)
    .await
    .map_err(|error| format!("record official-account message failed: {error}"))?;
    match inserted {
        Some(id) => Ok(RecordedOfficialAccountMessage {
            id,
            duplicate: false,
        }),
        None => {
            let id: i64 = sqlx::query_scalar(
                "SELECT id FROM iam_official_account_message \
                 WHERE tenant_id = $1 AND dedupe_key = $2",
            )
            .bind(tenant_id)
            .bind(&dedupe_key)
            .fetch_one(pool)
            .await
            .map_err(|error| format!("load duplicate official-account message failed: {error}"))?;
            Ok(RecordedOfficialAccountMessage {
                id,
                duplicate: true,
            })
        }
    }
}

async fn mark_replied(
    pool: &PgPool,
    message_id: i64,
    reply_mode: &str,
    rule_id: Option<&str>,
    reply_text: Option<&str>,
) -> Result<(), String> {
    sqlx::query(
        "UPDATE iam_official_account_message \
         SET status = 'replied', reply_mode = $2, matched_rule_id = $3, reply_text = $4, \
             updated_at = NOW() \
         WHERE id = $1",
    )
    .bind(message_id)
    .bind(reply_mode)
    .bind(rule_id)
    .bind(reply_text)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| format!("mark official-account message replied failed: {error}"))
}

async fn mark_forwarded(
    pool: &PgPool,
    message_id: i64,
    agent: &OfficialAccountAgentBinding,
) -> Result<(), String> {
    sqlx::query(
        "UPDATE iam_official_account_message \
         SET status = 'forwarded', reply_mode = 'agent_forward', agent_id = $2, \
             agent_status = 'pending', updated_at = NOW() \
         WHERE id = $1",
    )
    .bind(message_id)
    .bind(&agent.agent_id)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| format!("mark official-account message forwarded failed: {error}"))
}

async fn mark_agent_result(
    pool: &PgPool,
    message_id: i64,
    status: &str,
    error: Option<&str>,
) -> Result<(), String> {
    sqlx::query(
        "UPDATE iam_official_account_message \
         SET status = $2, agent_status = $2, error = $3, updated_at = NOW() \
         WHERE id = $1",
    )
    .bind(message_id)
    .bind(status)
    .bind(error)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| format!("mark official-account agent result failed: {error}"))
}

/// Persists a scan-login dispatch failure against the verified delivery so it
/// can be investigated without relying on process logs alone.
async fn mark_follow_login_dispatch_error(
    pool: &PgPool,
    message_id: i64,
    error: &str,
) -> Result<(), String> {
    sqlx::query(
        "UPDATE iam_official_account_message \
         SET error = $2, updated_at = NOW() \
         WHERE id = $1",
    )
    .bind(message_id)
    .bind(error)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| format!("mark official-account follow login error failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::official_account_notify::WechatNotifyChannel;

    fn notification(content: Option<&str>, event: Option<&str>) -> WechatNotification {
        WechatNotification {
            channel: WechatNotifyChannel::OfficialAccount,
            account_id: "acc-1".to_string(),
            app_id: "wx1".to_string(),
            msg_type: if event.is_some() {
                "event".to_string()
            } else {
                "text".to_string()
            },
            from_user: "openid-1".to_string(),
            to_user: "gh_1".to_string(),
            create_time: 1_700_000_000,
            msg_id: Some("1001".to_string()),
            event: event.map(str::to_string),
            event_key: None,
            content: content.map(str::to_string),
            union_id: None,
            duplicate: false,
        }
    }

    fn automation() -> OfficialAccountMessageAutomation {
        OfficialAccountMessageAutomation {
            enabled: true,
            agent: Some(OfficialAccountAgentBinding {
                agent_id: "agent-1".to_string(),
                display_name: Some("客服智能体".to_string()),
                code: None,
                enabled: true,
                reply_via_customer_service: true,
                response_timeout_seconds: 20,
                fallback_text: "稍后回复".to_string(),
            }),
            reply: OfficialAccountReplyPolicy {
                welcome_enabled: true,
                welcome_text: "欢迎关注".to_string(),
                default_enabled: true,
                default_text: "正在处理".to_string(),
                keyword_rules: vec![
                    KeywordReplyRule {
                        id: "price".to_string(),
                        enabled: true,
                        match_mode: KeywordMatchMode::Contains,
                        keywords: vec!["价格".to_string()],
                        reply_text: "价格表在官网".to_string(),
                        reply_agent_id: None,
                    },
                    KeywordReplyRule {
                        id: "human".to_string(),
                        enabled: true,
                        match_mode: KeywordMatchMode::Exact,
                        keywords: vec!["人工".to_string()],
                        reply_text: "正在转接".to_string(),
                        reply_agent_id: Some("agent-9".to_string()),
                    },
                ],
            },
        }
    }

    #[test]
    fn parses_the_policy_from_provider_config() {
        let config = json!({
            "messageAutomation": {
                "enabled": true,
                "agent": { "agentId": "a1", "enabled": true },
                "reply": {
                    "welcomeEnabled": true,
                    "welcomeText": "hi",
                    "keywordRules": [
                        { "id": "r1", "enabled": true, "matchMode": "prefix",
                          "keywords": ["价格"], "replyText": "..." }
                    ]
                }
            }
        });
        let automation = OfficialAccountMessageAutomation::from_provider_config(&config);
        assert!(automation.enabled);
        assert_eq!(automation.agent.as_ref().unwrap().agent_id, "a1");
        assert_eq!(automation.reply.keyword_rules.len(), 1);
        assert_eq!(
            automation.reply.keyword_rules[0].match_mode,
            KeywordMatchMode::Prefix
        );
    }

    #[test]
    fn invalid_policy_falls_back_to_disabled() {
        let automation =
            OfficialAccountMessageAutomation::from_provider_config(&json!({ "other": true }));
        assert!(!automation.enabled);
        assert!(!automation.forwards_to_agent());
    }

    #[test]
    fn keyword_modes_match_case_insensitively() {
        let rule = KeywordReplyRule {
            enabled: true,
            match_mode: KeywordMatchMode::Contains,
            keywords: vec!["Price".to_string()],
            ..Default::default()
        };
        assert!(rule.matches("the PRICE list"));
        assert!(!rule.matches("nothing"));
        let exact = KeywordReplyRule {
            match_mode: KeywordMatchMode::Exact,
            ..rule.clone()
        };
        assert!(exact.matches(" price "));
        assert!(!exact.matches("price list"));
        let disabled = KeywordReplyRule {
            enabled: false,
            ..rule
        };
        assert!(!disabled.matches("price"));
    }

    #[test]
    fn welcome_has_the_highest_priority() {
        let decision =
            decide_official_account_message(&notification(None, Some("subscribe")), &automation());
        assert_eq!(
            decision,
            OfficialAccountMessageDecision::ReplyText {
                text: "欢迎关注".to_string(),
                rule_id: WELCOME_RULE_ID.to_string(),
            }
        );
    }

    #[test]
    fn keyword_reply_wins_over_agent_forwarding() {
        let decision =
            decide_official_account_message(&notification(Some("价格多少"), None), &automation());
        assert_eq!(
            decision,
            OfficialAccountMessageDecision::ReplyText {
                text: "价格表在官网".to_string(),
                rule_id: "price".to_string(),
            }
        );
    }

    #[test]
    fn a_keyword_rule_can_forward_to_another_agent() {
        let decision =
            decide_official_account_message(&notification(Some("人工"), None), &automation());
        match decision {
            OfficialAccountMessageDecision::ForwardToAgent {
                agent,
                ack_text,
                rule_id,
            } => {
                assert_eq!(agent.agent_id, "agent-9");
                assert_eq!(ack_text.as_deref(), Some("正在转接"));
                assert_eq!(rule_id, "human");
            }
            other => panic!("unexpected decision: {other:?}"),
        }
    }

    #[test]
    fn a_keyword_agent_without_a_global_binding_still_replies_through_customer_service() {
        let mut policy = automation();
        policy.agent = None;
        let decision = decide_official_account_message(&notification(Some("人工"), None), &policy);
        match decision {
            OfficialAccountMessageDecision::ForwardToAgent { agent, .. } => {
                assert_eq!(agent.agent_id, "agent-9");
                assert!(agent.reply_via_customer_service);
                assert_eq!(
                    agent.response_timeout_seconds,
                    DEFAULT_AGENT_TIMEOUT_SECONDS
                );
            }
            other => panic!("unexpected decision: {other:?}"),
        }
    }

    #[test]
    fn unmatched_messages_forward_with_the_default_as_acknowledgement() {
        let decision =
            decide_official_account_message(&notification(Some("随便问问"), None), &automation());
        match decision {
            OfficialAccountMessageDecision::ForwardToAgent {
                agent, ack_text, ..
            } => {
                assert_eq!(agent.agent_id, "agent-1");
                assert_eq!(ack_text.as_deref(), Some("正在处理"));
            }
            other => panic!("unexpected decision: {other:?}"),
        }
    }

    #[test]
    fn disabling_the_agent_falls_back_to_the_default_reply() {
        let mut policy = automation();
        policy.agent.as_mut().unwrap().enabled = false;
        let decision =
            decide_official_account_message(&notification(Some("随便问问"), None), &policy);
        assert_eq!(
            decision,
            OfficialAccountMessageDecision::ReplyText {
                text: "正在处理".to_string(),
                rule_id: DEFAULT_RULE_ID.to_string(),
            }
        );
    }

    #[test]
    fn a_duplicate_is_acknowledged_without_replying() {
        let mut duplicate = notification(Some("价格"), None);
        duplicate.duplicate = true;
        let decision = decide_official_account_message(&duplicate, &automation());
        assert_eq!(
            decision,
            OfficialAccountMessageDecision::Ignore {
                reason: "duplicate_delivery"
            }
        );
    }

    #[test]
    fn non_text_events_are_not_forwarded_to_the_agent() {
        let mut unsubscribe = notification(None, Some("unsubscribe"));
        unsubscribe.msg_type = "event".to_string();
        let decision = decide_official_account_message(&unsubscribe, &automation());
        assert_eq!(
            decision,
            OfficialAccountMessageDecision::Ignore {
                reason: "no_matching_rule"
            }
        );
    }

    #[test]
    fn builds_a_escaped_text_reply() {
        let message = notification(Some("hi"), None);
        let reply = build_passive_text_reply(&message, "a]]>b");
        assert!(reply.contains("openid-1"));
        assert!(reply.contains("gh_1"));
        assert!(reply.contains("]]]]><![CDATA[>"));
    }

    #[test]
    fn dedupe_keys_are_scoped_to_the_account() {
        let mut other = notification(Some("hi"), None);
        other.account_id = "acc-2".to_string();
        assert_ne!(
            official_account_message_dedupe_key(&notification(Some("hi"), None)),
            official_account_message_dedupe_key(&other)
        );
    }

    #[test]
    fn parses_an_agent_reply_from_an_envelope_or_bare_document() {
        let envelope =
            parse_agent_reply(r#"{"code":0,"data":{"replyText":"hello"}}"#).expect("envelope");
        assert_eq!(envelope.reply_text.as_deref(), Some("hello"));
        let bare = parse_agent_reply(r#"{"replyText":"world"}"#).expect("bare");
        assert_eq!(bare.reply_text.as_deref(), Some("world"));
        assert!(parse_agent_reply(r#"{"data":{}}"#).is_err());
    }

    #[test]
    fn extracts_a_subscribe_follow_login_payload_for_the_qr_session() {
        let mut subscribe = notification(None, Some("subscribe"));
        subscribe.event_key = Some("qrscene_sdkwork-qr-abc123".to_string());
        let payload = follow_login_event_payload(&subscribe).expect("follow payload");
        assert_eq!(
            crate::wechat_mp::parse_oauth_follow_login_scene(&payload).as_deref(),
            Some("sdkwork-qr-abc123")
        );
    }

    #[test]
    fn extracts_a_scan_follow_login_payload_for_an_existing_follower() {
        let mut scan = notification(None, Some("SCAN"));
        scan.event_key = Some("sdkwork-qr-abc123".to_string());
        let payload = follow_login_event_payload(&scan).expect("follow payload");
        assert_eq!(
            crate::wechat_mp::parse_oauth_follow_login_scene(&payload).as_deref(),
            Some("sdkwork-qr-abc123")
        );
    }

    #[test]
    fn ignores_non_login_official_account_events() {
        let mut text = notification(Some("hello"), None);
        text.event_key = Some("sdkwork-qr-abc123".to_string());
        assert!(follow_login_event_payload(&text).is_none());

        let mut unsubscribe = notification(None, Some("unsubscribe"));
        unsubscribe.event_key = Some("sdkwork-qr-abc123".to_string());
        assert!(follow_login_event_payload(&unsubscribe).is_none());

        let mut no_key = notification(None, Some("subscribe"));
        no_key.event_key = None;
        assert!(follow_login_event_payload(&no_key).is_none());

        let mut mini_program = notification(None, Some("subscribe"));
        mini_program.channel = WechatNotifyChannel::MiniProgram;
        mini_program.event_key = Some("sdkwork-qr-abc123".to_string());
        assert!(follow_login_event_payload(&mini_program).is_none());

        // A marketing follow QR (`follow:<accountId>`) is not a login QR.
        let mut marketing = notification(None, Some("subscribe"));
        marketing.event_key = Some("qrscene_follow:acct-1".to_string());
        assert!(follow_login_event_payload(&marketing).is_none());
    }
}
