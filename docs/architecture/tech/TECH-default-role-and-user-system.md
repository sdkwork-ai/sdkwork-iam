# SaaS 智能云默认角色、权限与用户体系蓝图

状态：阶段 1 已落地（34 个平台标准角色、权限展开、SoD 排除、数据库种子与迁移、`iam-account` 扩展目录、企业后台角色界面）；阶段 2–5 按第 7 节继续推进
Owner：SDKWork IAM
范围：SaaS 智能云、内容/多媒体（类似抖音、今日头条）、电商（类似京东、淘宝）三类业务共享一套 IAM 主体、租户、组织与 RBAC/ABAC 权限模型。

## 1. 设计目标

1. **一套用户体系，多业务归属**：同一个自然人账号可以：
   - 作为消费者使用 C 端应用；
   - 作为个人创作者发布内容；
   - 作为商家/企业员工归属于一个或多个组织（店铺、MCN、企业、服务商）；
   - 作为平台内部人员（运维、审核、财务、客服、开发）操作后台。
2. **权限按主体 + 作用域 + 数据范围授予**：角色定义权限，绑定决定作用域与数据范围，不把业务身份硬编码在接口里。
3. **默认内置、可行业化扩展**：核心角色不可删除、不可破坏；行业角色（电商、内容、MCN、SaaS 服务商）通过内置目录或行业模板扩展。
4. **安全与职责分离**：开发/运维、财务、审计、内容生产、内容审核、客服之间默认最小权限并配置互斥关系。
5. **可商业化交付**：角色/权限目录、默认账户、租户隔离、审计、审批、离职回收、API/服务账号都有完整闭环。

## 2. 完整用户体系

### 2.1 主体层次

| 层次 | 实体 | 说明 | 现有归属 |
| --- | --- | --- | --- |
| 隔离根 | `iam_tenant` | SaaS 平台租户或客户租户，所有数据/权限的隔离根 | 已有 |
| 租户成员 | `iam_tenant_member` | 用户是否属于租户，以及 owner/member 身份 | 已有 |
| 业务组织 | `iam_organization` | 商家、店铺、MCN、工作室、企业组织，支持多级组织树 | 已有 |
| 组织成员 | `iam_organization_membership` | 用户在组织中的成员关系：owner/admin/member/employee 等 | 已有 |
| 部门 | `iam_department` + closure | 组织内部门树，支持部门数据范围 | 已有 |
| 岗位/职务 | `iam_position` + assignment | 组织内岗位与任职关系 | 已有 |
| 用户组 | `iam_group` + `iam_group_member` | 跨部门项目组、运营组、客服组 | 已有 |
| 用户 | `iam_user` | 租户内的自然人账号 | 已有 |
| 身份凭据 | `iam_user_identity` / `iam_credential` | 邮箱、手机号、OAuth/SSO 身份、密码、MFA、Passkey | 已有 |
| 会话 | `iam_session` / `iam_device` | 登录会话、设备、刷新令牌、登录上下文 | 已有 |
| 服务主体 | `iam_service_account` | 机器账号、集成账号、自动化任务 | 已有 |
| 应用授权 | `oauth_*` / `app_access_tokens` | 第三方应用、安装实例、应用归属（TENANT/ORGANIZATION/USER） | 已有 |

### 2.2 用户类型（Persona / Account Type）

用户类型是**业务身份与 onboarding 入口**，不是权限本身；权限始终由角色绑定决定。

| 类型 | 标识 | 典型能力 | 默认归属 |
| --- | --- | --- | --- |
| 平台管理员 | `admin` | 平台级治理、租户/组织/用户/权限管理 | 平台租户 |
| 系统开发者 | `developer` | 所有应用、部署、安装、Access Token、引导能力 | 平台租户 |
| 开放平台开发者 | `open_developer` | 仅自身 `USER` 应用、Access Token 与发布 | 平台租户 / 个人开发者 |
| 系统运维 | `ops` | 运行时、部署、监控、审计、安装生命周期 | 平台租户 |
| 安全管理员 | `security_admin` | 账号安全策略、SSO/MFA、安全事件、风控策略 | 平台租户 |
| 合规审计员 | `auditor` | 全平台只读审计与证据导出 | 平台租户 |
| 客服/支持 | `support` | 客服工单、用户/订单只读定位、售后处理 | 平台租户 |
| 财务 | `finance` | 支付、结算、发票、退款、营收、对账 | 平台租户 |
| 内容/目录运营 | `content_operator` | 内容、课程、应用/应用商店元数据维护 | 平台租户 |
| 媒体运营 | `media_operator` | 内容流、短视频、音乐、直播、RTC、搜索运营 | 平台租户 |
| 内容审核 | `moderator` | 社区/评论/媒体/应用审核与举报处置 | 平台租户 |
| AI 平台运营 | `ai_operator` | 模型、Agent、技能、插件、MCP、知识库治理 | 平台租户 |
| 数据分析师 | `analyst` | 只读经营/内容/流量分析 | 平台租户 |
| 发布者 | `publisher` | 应用发布与下载目录维护 | 平台租户 |
| 商家/企业管理员 | `org_admin` / `org_merchant_admin` | 组织、成员、商家/店铺/财务/运营配置 | 组织 |
| 组织员工 | `org_member` 等成员 | 按组织角色获得业务权限 | 组织 |
| 个人创作者 | `app_creator` | 个人内容生产、发布、互动 | 消费者租户 / 个人组织 |
| 消费者 | `app_user` | 浏览、购买、评论、收藏等 C 端行为 | 消费者租户 |

### 2.3 登录上下文与用户面

- `TENANT` 登录：个人/租户上下文，`organization_id = 0`，用于平台后台或消费者应用。
- `ORGANIZATION` 登录：选定某个组织后的上下文，组织权限只在组织上下文或平台授权下生效。
- 一个自然人可以同时属于多个组织，登录时按应用的 `accountScopePolicy` 选择个人或组织上下文。
- 用户注册/登录/邀请/SSO/OAuth/扫码/小程序登录统一回到 IAM 会话；业务端只读服务端投影的 `userSurface`、`loginScope`、`organizationId`、`standardRoleCodes`、`permissionScope`、`menuVisibility`。
- 租户与组织切换必须清理组织相关缓存并重新签发会话。

### 2.4 用户生命周期

1. **注册与认证**：手机号/邮箱/OAuth/企业 SSO；验证码/邮箱验证；MFA/Passkey。
2. **加入组织**：邀请链接/邀请码、管理员添加、企业 SSO 自动加入、组织选择挑战。
3. **业务认证**：
   - 商家：企业/个体户 KYB、法人/经营者认证、结算账户绑定；
   - 创作者：实名认证、创作者认证、领域标签；
   - 开发者：应用归属验证、开发者认证、应用所有权绑定；
   - 企业员工：企业邮箱/SSO、部门与岗位。
4. **授权与变更**：角色分配需经过权限范围、排除规则、数据范围校验；高风险角色要求 MFA/审批/有效期。
5. **离岗/离职**：停用成员关系、撤销会话/API Key/服务账号凭据/设备、转交组织 owner/店铺/应用，保留审计记录。
6. **注销与数据保留**：匿名化/软删除、保留法定审计与交易记录，处理邀请/订单/内容归属。

## 3. 权限模型

### 3.1 授权要素

- **角色 Role**：权限集合，标准角色不可删除；组织可在模板基础上克隆自定义角色。
- **权限码 Permission**：`<domain>.<resource>.<action>`，支持 `*`、`domain.*`、`*.read` 通配。
- **绑定 Scope**：
  - `tenant`：平台/租户级；
  - `organization`：组织级；
  - `department`：部门级；
  - `dataScopeKind`：`scope` / `self` / `department` / `department_and_children` / `organization` / `tenant`。
- **主体 Principal**：`user`、`organization_membership`、`group`、`service_account`。
- **角色排除 roleExclusions**：职责分离（SoD）冲突，创建冲突绑定必须失败。
- **策略条件 policyConditions**：环境、时间、资源标签、登录等级、风险等级等 ABAC 扩展。
- **菜单可见性 policy**：与接口权限分离，只影响前端呈现，后端接口始终强校验。

### 3.2 强制规则

1. **服务端权威**：所有权限判断在服务端完成，前端只做展示与降级提示。
2. **默认拒绝**：无权限码/无会话投影/无有效作用域一律拒绝。
3. **最小权限**：默认账号不互相继承业务权限；浏览器/前端不接收 secret。
4. **作用域不可越权**：目标组织/租户必须等于服务端解析的用户组织/租户；跨租户、跨组织操作仅平台明确能力可做。
5. **高风险操作**：删除、转账/退款、发布/审核、授予超管、导出用户数据需要二次认证/审批/审计。
6. **角色排除**：冲突角色不能同时绑定给同一主体；已有绑定必须在分配前校验。
7. **变更可审计**：所有角色/绑定/权限/账号变更写 `iam_audit_event`，安全事件写 `iam_security_event`，授权缓存通过 `iam_authz_epoch` 失效。

## 4. 默认内置角色定义

### 4.1 现有核心标准角色（保留）

| 角色代码 | 名称 | 层面 | 核心权限/职责 |
| --- | --- | --- | --- |
| `app_user` | 应用用户 | App | `iam:self`、个人资料、个人云账号、基础目录只读、Agent/技能/知识/邮件基础能力 |
| `org_admin` | 组织管理员 | Organization | 组织内 `iam.*`、commerce、courses、ai、messaging、drive、storage 管理；不含平台级跨组织能力 |
| `org_assistant` | 组织助理 | Organization | 用户/成员/部门只读、commerce 目录/订单管理、课程内容维护、消息模板 |
| `org_auditor` | 组织审计员 | Organization | 组织范围 `*.read`、审批/驳回、审计/安全事件只读 |
| `org_finance` | 组织财务 | Organization | `finance.*`、订单/支付/营收只读、成员只读 |
| `org_operations` | 组织运营 | Organization | commerce、courses、apps、messaging、integrations、ai、监控只读 |
| `org_seat_admin` | 席位管理员 | Organization | 席位分配、席位策略、黑名单、导出；不含 IAM 角色/用户写入 |
| `org_team_seat_admin` | 团队席位管理员 | Organization | 商业团队席位读取/管理/导出 |
| `platform_super_admin` | 平台超级管理员 | Platform | `*` 全局能力，仅 break-glass，强制 MFA/审批/短时有效 |
| `platform_system_admin` | 平台系统管理员 | Platform | 历史兼容平台管理角色，逐步由安全/运维/开发者角色拆分 |
| `platform_developer` | 系统开发者 | Platform | 所有应用、部署、安装、Access Token 管理、引导能力；不含 `*` |
| `open_platform_developer` | 开放平台开发者 | Platform | 仅自身 `USER` 应用、应用 token 创建、应用中心与发布读取 |
| `platform_ops` | 系统运维 | Platform | 运行、部署、安装生命周期、审计/安全只读、日志/监控、应用中心只读；不签发 Access Token |
| `platform_finance` | 财务运营 | Platform | 财务、订单、支付、发票、营收、会员订阅只读 |
| `platform_content_operator` | 内容运营 | Platform | 内容/目录/课程/应用元数据/应用商店 listing 维护 |
| `platform_publisher` / `app_publisher` | 发布者 | Platform/Domain | 应用发布与下载目录数据 |

### 4.2 新增内置的平台级角色（已落地）

| 角色代码 | 名称 | 建议权限模式 | 明确限制 |
| --- | --- | --- | --- |
| `platform_security_admin` | 平台安全管理员 | `iam:self`、安全事件/审计/用户/角色/权限/会话/设备只读、安全策略/SSO/MFA/风控配置写权限 | 不授予 `iam.app_tokens.*`、财务、内容、业务数据写权限；不能修改超级管理员 |
| `platform_auditor` | 平台合规审计员 | `iam:self`、`*.read`、`iam.audit_events.read`、`iam.security_events.read`、`system.audit.read`、审计导出 | 纯只读；不得与平台写角色同时绑定（SoD 排除）；导出脱敏并审计 |
| `platform_support` | 平台客服 | `iam:self`、`iam.users.read`、`iam.organizations.read`、`iam.memberships.read`、`customerservice.tickets.read/write`、`commerce.orders.read`、`commerce.memberships.read`、`commerce.afterSales.read`、`agent.business.session.list`（按需脱敏） | 不得修改财务、角色、权限、支付配置；不可查看明文凭证；敏感字段脱敏 |
| `platform_commerce_operator` | 平台电商运营 | `commerce.catalog.*`、`commerce.shops.*`、`commerce.orders.read/manage/fulfill`、`commerce.inventory.*`、`commerce.marketing.*`、`commerce.memberships.read` | 不含支付通道配置、退款审批、发票/结算、IAM、内容审核 |
| `platform_media_operator` | 平台媒体运营 | `feeds.*`、`music.*`（内容运营子集）、`rtc.media_sessions.*`、`rtc.rooms.read`、`rtc.quality.read`、`comments.comments.read`、`community.*`、`search.*`、`memory.*` 只读/运营子集 | 不含 RTC provider credentials 写、IAM、财务、审核决定 |
| `platform_moderator` | 平台内容审核员 | `comments.moderation.*`、`community.moderation.*`、`music.moderation.signals`、`music.contentReports.*`、`appstore.moderation.*`、内容/社区只读 | 不可发布内容/改目录/改 IAM 权限、不可改财务；与内容生产角色 SoD 互斥 |
| `platform_ai_operator` | 平台 AI 运营 | `ai.*`、`agents.*`、`skills.*`、`plugins.*`、`mcp.*`、`knowledge.*`、`documents.*`（无平台 IAM/财务/审核） | 不能修改平台计费/发票；生产模型密钥仅引用不落日志 |
| `platform_data_analyst` | 平台数据分析师 | 分析/日志/内容/交易只读：`log.tenant.read`、`ai.analytics.read`、`ai.agents.read`、`commerce.orders.read`、`commerce.memberships.read`、`commerce.revenue.read`、`courses.catalog.read`、`feeds.items.read`、`community.entries.read`、`comments.comments.read`、`ops.monitor.read`、`appstore.analytics.*` | 只读；不导出明文个人敏感数据；导出需额外审批/脱敏 |

### 4.3 新增内置的组织级角色（已落地）

| 角色代码 | 名称 | 建议权限模式（组织作用域） | 典型使用场景 |
| --- | --- | --- | --- |
| `org_merchant_admin` | 商家管理员 | `commerce.catalog.*`、`commerce.shops.*`、`commerce.orders.*`、`commerce.inventory.*`、`commerce.marketing.*`、`commerce.afterSales.*`、`commerce.memberships.read`、`customerservice.tickets.admin.*` | 店铺/商家主账号或代运营管理员 |
| `org_commerce_operator` | 电商运营 | `commerce.catalog.read/manage`、`commerce.orders.read/manage/fulfill`、`commerce.inventory.*`、`commerce.marketing.read/manage`、`commerce.afterSales.read` | 日常商品、订单、库存、活动运营 |
| `org_marketing_operator` | 营销运营 | `commerce.catalog.read`、`commerce.marketing.*`、`promotion.*`、`feeds.items.read`、`community.recommendations.read` | 活动、优惠券、投放、内容分发 |
| `org_customer_service` | 商家客服 | `customerservice.tickets.read/write`、`commerce.orders.read`、`commerce.afterSales.read`、`commerce.catalog.read`、`commerce.memberships.read`、`iam.users.read`（组织内） | 店铺客服、工单、售后跟进 |
| `org_content_creator` | 内容创作者 | `feeds.items.*`、`feeds.streams.read`、`music.library.*`、`music.generations.create/read`、`music.playback.*`、`rtc.media_sessions.write/credentials.issue`（限定本人会话）、`comments.comments.read/write`、`community.entries.read/write`、`drive.nodes.manage`（本人空间）、`knowledge.documents.read/write` | 短视频、图文、音乐、直播内容生产 |
| `org_live_host` | 主播 | `rtc.media_sessions.read/write/credentials.issue`、`rtc.rooms.read`、`rtc.quality.read`、`feeds.streams.read/write`、`feeds.items.read/write`、`music.playback.read`、`comments.comments.read/write` | 直播间开播、互动、场控基础能力 |
| `org_moderator` | 组织内容审核员 | `comments.comments.moderate`、`comments.moderation.*`、`community.moderation.*`、`music.moderation.signals`、`music.contentReports.*`、`community.entries.read`、`feeds.items.read` | MCN/社区/商家内容审核 |
| `org_ai_operator` | 组织 AI 运营 | `ai.*`、`agents.*`、`skills.*`、`plugins.*`、`mcp.*`、`knowledge.*`、`documents.*` | 企业智能体、知识库、模型配置 |
| `org_data_analyst` | 组织数据分析师 | `ai.analytics.read`、`ai.agents.read`、`commerce.orders.read`、`commerce.memberships.read`、`commerce.revenue.read`、`commerce.afterSales.read`、`courses.catalog.read`、`courses.content.read`、`feeds.items.read`、`comments.comments.read`、`community.entries.read`、`ops.monitor.read`、`log.tenant.read` | 经营分析、内容分析、流量分析只读 |

### 4.4 新增 App 级角色（已落地）

| 角色代码 | 名称 | 建议权限模式 | 说明 |
| --- | --- | --- | --- |
| `app_creator` | 个人创作者 | `feeds.*` 自有内容、`music.*` 创作子集、`comments.*` 自有互动、`community.*` 基础发布、`rtc.*` 个人会话、`drive` 个人空间 | 用于没有组织归属的个人创作者；不可越权操作他人内容/组织数据 |
| `app_guest` | 游客 | 仅公开目录/内容只读 | 未登录或匿名浏览场景，可由应用侧匿名能力映射 |

> 现有模块域角色（`course_learner/course_instructor/course_reviewer`、`appstore_admin_operator`、`appstore_publisher`、`app_publisher`、`skills_*`、`mcp_*`、`agents_admin_operator`、`ops_support_agent`、`ops_content_moderator`、`iot_*`、`notary_*`、`sandbox_instances_user` 等）继续由各自模块 manifest 声明并作为领域角色补充，不重复造一套。

## 5. 角色权限关系

### 5.1 角色层级与默认组合

| 账户类型 | 默认绑定角色（tenant scope） | 说明 |
| --- | --- | --- |
| `admin` | `platform_super_admin`、`org_admin`、`app_user` | break-glass，仅少量固定人员 |
| `manager` | `org_admin`、`app_user` | 组织管理员 |
| `developer` | `platform_developer`、`app_user` | 系统开发者 |
| `open_developer` | `open_platform_developer`、`app_user` | 开放平台开发者 |
| `ops` | `platform_ops`、`app_user` | 系统运维 |
| `finance` | `platform_finance`、`app_user` | 财务运营 |
| `content_operator` | `platform_content_operator`、`app_user` | 内容运营 |
| `publisher` | `app_publisher` | 应用发布 |
| 扩展平台账号（`iam-account` 内置目录，不默认初始化） | `security_admin` → `platform_security_admin`、`auditor` → `platform_auditor`、`support` → `platform_support`、`commerce_operator` → `platform_commerce_operator`、`media_operator` → `platform_media_operator`、`moderator` → `platform_moderator`、`ai_operator` → `platform_ai_operator`、`analyst` → `platform_data_analyst` | 均附加 `app_user` 基础角色（审计/只读角色建议只读组合） |
| 扩展个人创作者账号 | `creator` → `app_creator`、`app_user` | 个人内容生产，不默认初始化 |
| 商家组织 owner/admin | `org_admin`、`org_merchant_admin`、`app_user` | 组织作用域绑定，不能自动获得平台级角色 |
| MCN/媒体组织 owner/admin | `org_admin`、`org_media_admin`（可扩展）或 `org_content_creator` 管理 | 组织作用域 |

### 5.2 职责分离（SoD）建议

以下组合在默认策略中应禁止同主体同时绑定（具体写入 `roles.roleExclusions` 或租户策略）：

- `platform_auditor` × 任意平台写角色：`platform_security_admin`、`platform_developer`、`platform_system_admin`、`platform_ops`、`platform_finance`、`platform_content_operator`、`platform_commerce_operator`、`platform_media_operator`、`platform_moderator`、`platform_ai_operator`、`platform_support`、`platform_super_admin`。
- `platform_moderator` × `platform_content_operator` / `platform_media_operator` / `platform_commerce_operator`（同一个人不能既生产/上架又审核自己的内容）。
- `platform_finance` × `platform_developer` / `platform_system_admin`（商户资金能力与平台超级/开发能力隔离；如确需兼任走例外审批和短时授权）。
- `org_auditor` 沿用现有排除：不能与 `org_admin`、`org_finance` 同时绑定。
- 内容生产者（`org_content_creator` / `org_live_host`）与审核角色（`org_moderator`）默认互斥。
- `open_platform_developer` 只能访问自身 `USER` 应用，不能持有平台管理角色。

### 5.3 作用域与数据范围规则

- 平台角色：`scope_kind = tenant`，`scope_id = 0`（API 语义）/租户真实标识（bootstrap 兼容）；主体 `user` 或 `service_account`。
- 组织角色：`scope_kind = organization`，主体 `organization_membership`，必须存在且有效的组织成员关系；角色定义可以 `organization_id = 0`（平台标准模板）或组织自定义角色。
- 部门/团队数据：在组织范围内叠加 `data_scope_kind = department | department_and_children`；席位类角色可叠加部门管理范围。
- 纯个人能力（`app_user`/`app_creator`）：`data_scope = self` 或后端按 `owner_user_id = current_user` 约束。
- 数据可见性顺序：**服务端验证凭据 → 解析 loginScope/tenant/org → 查有效 role bindings（allow/deny）→ 应用 SoD/排除 → 应用数据范围 → 业务查询约束**。

### 5.4 高风险角色治理

- `platform_super_admin`、`platform_security_admin`、`platform_auditor`、`platform_finance`、`platform_developer`、`org_admin`、`org_finance`、`org_merchant_admin`：分配/变更需 MFA 重新认证，建议记录审批单和有效期（`effective_from` / `effective_to`）。
- 所有内置角色不可删除，平台标准模板不可被组织修改；组织只能复制为自定义角色或通过平台升级。
- 服务账号不可绑定 `platform_super_admin`、`platform_security_admin`、`platform_auditor`、`org_admin` 等人类治理角色；只授予最小 API 权限。
- 退出/转岗/离职必须触发权限回收和会话、API Key、设备撤销。

## 6. 默认账户初始化建议

### 6.1 核心必初始化账户（建议保持默认启用）

`admin`、`manager`、`developer`、`open_developer`、`ops`、`finance`、`content_operator`、`publisher`。

对应密码环境变量与无密码时随机生成 + 受保护日志机制沿用 `IAM_APPLICATION_BOOTSTRAP_SPEC.md` / `IAM_ACCOUNT_OPERATIONS_SPEC.md`：

- 禁止密码进入 argv、源码、seed SQL、提交的 profile；
- 首次初始化写入受保护 credential log 或显式环境变量；
- 重复初始化不改已有密码，重置走显式命令/API；
- 所有账户启用 MFA/首次登录强制改密建议作为生产策略。

### 6.2 行业扩展账户（按行业包启用）

不要让所有租户默认拥有过多高权限账号；扩展账户类型已内置在 `tools/account-operations/iam-account/account-types.json`，通过 `iam-account register --account-type ...` 或部署环境变量显式启用：

- 媒体/内容型：`media_operator`、`moderator`、`creator`
- 电商型：`commerce_operator`、`support`
- 企业/平台型：`security_admin`、`auditor`、`ai_operator`、`analyst`
- 仅通过受控部署流程创建，初始密码按“每账户独立环境变量/受保护随机生成”处理，不共享 `admin` 凭据。

## 7. 商业化落地顺序

1. **阶段 1（IAM 内核，已完成）**：34 个 platform/org/app 标准角色已落入 `permission_standard.rs`、`role_catalog.rs`、`iam-kernel` manifest、role seed/locale、前向迁移 0087 与折叠 baseline；权限 pattern 全部展开到真实 catalog，SoD 排除已写入 manifest 与迁移；`sdkwork-iam-contracts` 与 `sdkwork-enterprise-admin` 已同步并补充验证测试。
2. **阶段 2（账户与 onboarding）**：`iam-account` 内置目录已注册扩展 account-type（`security_admin`、`auditor`、`support`、`commerce_operator`、`media_operator`、`moderator`、`ai_operator`、`analyst`、`creator`），核心 8 个默认初始化账户保持不变；后续为商家/创作者补充资质、KYB/KYC、实名认证状态与审核流程，完善企业邀请、SSO、多组织选择。
3. **阶段 3（业务域权限对齐）**：按 `commerce.*`、`feeds.*`、`music.*`、`rtc.*`、`comments.*`、`community.*`、`agents.*`、`ai.*` 等模块 manifest 持续核对角色权限码，确保所有角色只引用真实活动权限。
4. **阶段 4（平台管理端）**：企业后台/平台后台按角色渲染不同菜单与操作；角色模板、审批、有效期、审计报表、登录/设备/会话管理、服务账号管理上线。
5. **阶段 5（安全与合规）**：MFA/Passkey、SSO、风险控制、敏感字段脱敏、导出审批、数据保留与注销、SOC/等保审计证据。

## 8. 现有 IAM 能力映射

| 能力 | 现有实现/表 | 说明 |
| --- | --- | --- |
| 身份与凭据 | `iam_user`、`iam_user_identity`、`iam_credential`、`iam_mfa_factor`、`iam_device`、`iam_session` | 支持多种身份与 MFA 扩展 |
| 租户/组织 | `iam_tenant`、`iam_tenant_member`、`iam_organization`、`iam_organization_membership`、`iam_organization_closure` | 租户隔离 + 多组织成员 |
| 组织架构 | `iam_department`、`iam_department_closure`、`iam_department_assignment`、`iam_position`、`iam_position_assignment`、`iam_group`、`iam_group_member` | 支持部门树、岗位、用户组 |
| 角色权限 | `iam_role`、`iam_permission`、`iam_role_permission`、`iam_role_binding`、`iam_role_exclusion`、`iam_policy`、`iam_role_menu_policy` | 支持 allow/deny、作用域、数据范围、排除、菜单策略 |
| 应用与开发者 | `iam_application_installation`、`app_access_tokens`、开发者角色校验 | 支持 TENANT/ORGANIZATION/USER 应用归属 |
| 服务账号 | `iam_service_account`、`iam_service_account_credential` | 自动化/集成主体 |
| 审计与安全 | `iam_audit_event`、`iam_security_event`、`iam_authz_epoch` | 变更审计与授权缓存失效 |
| 邀请与绑定 | `iam_invite_*`、`iam_login_binding_requirement`、`iam_user_identity` | 邀请、登录绑定与身份整合 |
| 演示/画像 | `iam_user_persona`、`iam_persona_*` | 用于个人画像/兴趣，不作为授权角色 |

## 9. 验收检查

- 平台/组织/消费者三类主体都能以同一 `iam_user` 存在，并可按登录上下文切换组织；
- 每个默认账户只拥有声明的角色集合，角色绑定作用域、数据范围、组织成员关系全部可审计；
- SoD 冲突绑定被服务端拒绝，权限变化触发 `iam_authz_epoch` 及会话刷新；
- 内容审核与内容生产、财务与审计/开发、平台与组织之间的越权路径均有负向测试；
- 所有默认内置角色均能从角色目录解析为 active role，且每条权限 pattern 都能展开到真实 catalog permission；
- `iam-account`、角色模板、组织后台菜单和接口权限在不同角色下产生可验证的差异。
