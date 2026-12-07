# REQ-2026-0113 公众号消息自动化与智能体关联

## 1. 背景

公众号消息回调（`POST /iam/v3/api/iam/oauth/official_accounts/{accountId}/wechat/notify`）
此前只完成签名校验、解密、重放保护和 `success` 应答，没有任何业务处理能力：

- 运营无法在 admin 中配置欢迎语、关键词回复或默认回复；
- 无法把某个公众号关联到一个智能体；
- 即使关联了智能体，大模型响应通常超过微信要求的 5 秒被动回复窗口；
- 公众号重启或微信重试后没有可查的消息台账，无法证明一条消息是否已处理。

本需求把公众号消息从“仅接收”升级为“可配置、可观测、可扩展”的消息工作流。

## 2. 目标与非目标

### 2.1 目标

1. 公众号列表支持“关联智能体”和“消息设置”。
2. 在 `sdkwork-agents` 提供宿主无关的通用智能体选择组件；admin 可查看全部智能体，
   用户/组织只能查看自身相关智能体。
3. 建立统一、多租户、渠道中立的通知接收接口和工作流。
4. 支持欢迎语、关键词回复、默认回复，并支持是否转发智能体。
5. 智能体回答通过公众号客服消息异步送达，避免 5 秒回调窗口限制。
6. 全部回复策略与关联关系随账号持久化，重启不丢；消息处理有台账可查。

### 2.2 非目标

- 本期不提供独立的消息中心 UI（台账已落库，后续可开放查询页面）。
- 本期不实现图片/语音/视频的智能体多模态回复，非文本消息只做转发或忽略。
- 回复正文为微信文本消息，可直接包含网页链接；图文/图片/语音/视频等富媒体回复
  在后续迭代补齐。
- 客服消息的 48 小时会话窗口由微信平台约束，超出窗口的发送失败会记录在台账中。

## 3. 角色与权限

| 角色 | 智能体目录 | 可执行操作 |
| --- | --- | --- |
| 平台/租户运营（operator） | 通过 agents backend SDK 列出全部受管智能体 | 关联/解除智能体、编辑消息设置 |
| 公众号维护人（self-service） | 通过 agents app SDK 列出本人及组织可见智能体 | 维护本人公众号的关联与消息设置 |
| 只读访问者 | 同一目录，但面板能力位关闭 | 仅查看，不渲染写操作 |

权限仍由 IAM 资源账号权限与 agents 目录权限双重约束；前端隐藏按钮不是授权，
后端对 `provider_config_json` 的写入继续走既有资源账号更新权限。
运营身份还需要具备 agents 后端的 `agent.business.list` 权限，否则选择器会显示
加载失败并提供重试，而不是回退到伪造目录。

## 4. 产品交互

### 4.1 列表

`/admin/iam/oauth/official-accounts` 每一行新增：

- **关联智能体**：打开选择弹窗，显示当前绑定；可搜索、分页、选择或解除。
- **消息设置**：打开配置弹窗，包含总开关、智能体处理、关注欢迎语、默认回复、
  关键词回复。
- 名称旁显示已绑定智能体的名称，便于运营一眼确认。

### 4.2 选择智能体弹窗

- 通用组件位于 `@sdkwork/agents-pc-agent-selector`，宿主只注入目录与文案；
- 支持关键字搜索、加载更多、空态/错误重试、键盘导航与无障碍标签；
- 保存时写入 `provider_config_json.messageAutomation.agent`。

### 4.3 消息设置弹窗

| 分组 | 字段 |
| --- | --- |
| 总开关 | 是否启用消息自动处理 |
| 智能体 | 转发开关、客服消息回复开关、超时（5–120 秒）、兜底话术 |
| 欢迎语 | 开关、文本（`subscribe` 事件） |
| 默认回复 | 开关、文本（未命中关键词且未转发时） |
| 关键词 | 多条规则：启用、匹配方式（完全/包含/前缀）、关键词、回复文本 |

保存通过既有资源账号配置更新写入完整 `provider_config_json`，
不会覆盖域名、消息推送密钥、菜单等其它字段。

## 5. 数据模型

### 5.1 配置：`iam_oauth_resource_account.provider_config_json.messageAutomation`

```json
{
  "enabled": true,
  "agent": {
    "agentId": "agent-123",
    "displayName": "客服智能体",
    "code": "customer-service",
    "enabled": true,
    "replyViaCustomerService": true,
    "responseTimeoutSeconds": 30,
    "fallbackText": "抱歉，智能助手暂时无法回答，请稍后再试。"
  },
  "reply": {
    "welcomeEnabled": true,
    "welcomeText": "欢迎关注",
    "defaultEnabled": true,
    "defaultText": "正在为您处理",
    "keywordRules": [
      {
        "id": "rule-price",
        "enabled": true,
        "matchMode": "contains",
        "keywords": ["价格", "套餐"],
        "replyText": "价格表在官网"
      }
    ]
  }
}
```

未知字段保留，后续新增能力不需要迁移配置表。

### 5.2 台账：`iam_official_account_message`

一次通过校验的微信投递一行，`(tenant_id, dedupe_key)` 唯一，用于重启后的幂等：

- 身份：`tenant_id`、`organization_id`、`account_id`、`channel`
- 消息：`from_user`、`to_user`、`msg_type`、`event`、`event_key`、`content`、`msg_id`、`create_time`
- 处理：`status`、`reply_mode`、`matched_rule_id`、`reply_text`、`agent_id`、`agent_status`、`error`

不存储 AppSecret、access token 或 EncodingAESKey。

## 6. 统一通知接收接口

`sdkwork-iam-web-adapter::official_account_message` 定义：

- `OfficialAccountNotificationEnvelope`：租户、组织、账号上下文、渠道中立消息；
- `OfficialAccountNotificationReceiver`：唯一接收端口，返回原始回调响应；
- `OfficialAccountAgentReplyClient`：智能体回复端口；
- `OfficialAccountCustomerServiceSender`：客服消息发送端口。

微信实现 `WechatOfficialAccountNotificationReceiver` 只是其中一个实现。
新增渠道（例如客服系统工单、内部事件总线、其它平台消息）只需实现 receiver，
不需要修改规则引擎、回复构造或加解密逻辑。

## 7. 处理流程与优先级

1. 标准回调校验（签名、时间戳、重放、AES 解密、AppID 校验）。
2. 解析为 `WechatNotification`；重复投递直接 `success`。
3. 记录台账；重复投递不再处理。
4. 按以下顺序决策：
   1. 总开关关闭 → 仅应答；
   2. `subscribe` 且欢迎语启用 → 被动回复欢迎语；
   3. 命中第一条关键词规则：
      - 有回复文本 → 被动回复；
      - 指定了智能体 → 转发该智能体；
   4. 智能体转发启用 → 先被动回复默认回复（如有），再异步请求智能体；
   5. 默认回复启用 → 被动回复默认回复；
   6. 否则仅应答。
5. 被动回复在 5 秒内返回；智能体在后台按配置超时执行。
6. 智能体返回后通过客服消息发送；失败/超时发送兜底话术并写台账。

## 8. 延迟与可靠性

- 被动回复只依赖数据库配置读取，不调用大模型；
- 智能体调用在 `tokio::spawn` 的后台任务中执行，带超时与兜底；
- 台账记录 `received → replied | forwarded → replied | fallback | failed`；
- 客服消息 token 复用 IAM 现有 `iam_ephemeral_artifact` 缓存；
- 智能体端点由部署配置：
  - `SDKWORK_IAM_OFFICIAL_ACCOUNT_AGENT_REPLY_URL`
  - `SDKWORK_IAM_OFFICIAL_ACCOUNT_AGENT_REPLY_TOKEN`
- 智能体网关必须依据请求中的 `tenantId` / `organizationId` / `agentId` 再次校验该账号
  是否有权调用该智能体；IAM 侧的目录可见性只决定“可选”，不是运行时授权。
- 未配置端点时转发安全失败，发送兜底话术，不会阻塞回调。

## 9. 多租户

- 回调 URL 只携带账号 id；租户/组织在加载账号上下文时由数据库解析；
- 台账与配置均以 `tenant_id` 为第一隔离键，`organization_id = '0'` 为平台哨兵；
- 智能体目录按宿主身份查询：operator 使用 backend SDK，self-service 使用 app SDK
  的 `workspace` + 本人范围合并；
- 客户端不上送租户/组织 id，符合 `API_SPEC.md` §10。

## 10. 验收标准

- [x] 公众号行出现“关联智能体”“消息设置”，无目录或能力关闭时不出现。
- [x] 选择弹窗可搜索、翻页、选择、解除，保存后列表展示绑定名称。
- [x] 消息设置可配置 welcome/keyword/default/agent/customer-service 并持久化。
- [x] 回调命中关键词时直接返回被动回复 XML（安全模式加密）。
- [x] 回调未命中且启用转发时立即应答并异步发送客服消息。
- [x] 重复投递（同进程或重启后）不会二次回复。
- [x] Rust 单元测试覆盖策略解析、匹配优先级、回复构造、agent 响应解析。
- [x] IAM 与 CloudRouter 相关包通过 TypeScript 类型检查。

## 11. 后续演进

- 消息台账查询与重放 UI；
- 富媒体与模板消息回复；
- 智能体目录按组织/角色过滤的显式授权；
- 规则命中统计、A/B 回复与人工接管；
- 将接收端口复用到客服系统、小程序订阅消息等其它渠道。
