-- sdkwork:migration
-- id: 0087_iam_commercial_platform_role_catalog
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Publish the built-in commercial platform, organization, and app
--   standard roles for SaaS intelligent-cloud, media/content, and commerce
--   products, together with localized labels and separation-of-duties rules.
--
--   Role definitions and grant patterns are authored in
--   sdkwork-iam-context-service, iam-kernel manifest, and role_catalog.rs;
--   this forward migration converges already-initialized tenants without
--   requiring a full re-seed or catalog rematerialization.
-- reversible: false
-- rollback: forward-fix (new built-in roles and SoD rules are additive and
--   may already be bound to users or have audit evidence; deleting them would
--   break authorization history, so corrections must be forward-only)
-- transactional: true
-- lock: row-level inserts on iam_role / iam_role_translation /
--   iam_role_exclusion for tenants that already own a standard role catalog
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: insert the missing standard roles idempotently, upsert their
--   en-US and zh-CN translations, and add the SoD exclusion pairs referencing
--   the tenant's own role rows; existing roles, custom roles, and bindings are
--   untouched.

BEGIN;

INSERT INTO iam_role (
  id,
  tenant_id,
  organization_id,
  code,
  name,
  status,
  role_class,
  module_id,
  surface,
  assignable,
  standard,
  binding_principal_kind,
  created_at,
  updated_at
)
SELECT
  'iam-role-' || t.tenant_id || '-' || v.slug,
  t.tenant_id,
  '0',
  v.code,
  v.name,
  'active',
  'platform_standard',
  'iam-kernel',
  v.surface,
  1,
  1,
  'organization_membership',
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
FROM (
  SELECT DISTINCT tenant_id
  FROM iam_role
  WHERE standard = 1
) t
CROSS JOIN (
  VALUES
    ('app_creator', 'app-creator', 'App Creator', 'app'),
    ('app_guest', 'app-guest', 'App Guest', 'app'),
    ('org_merchant_admin', 'org-merchant-admin', 'Organization Merchant Admin', 'organization'),
    ('org_commerce_operator', 'org-commerce-operator', 'Organization Commerce Operator', 'organization'),
    ('org_marketing_operator', 'org-marketing-operator', 'Organization Marketing Operator', 'organization'),
    ('org_customer_service', 'org-customer-service', 'Organization Customer Service', 'organization'),
    ('org_content_creator', 'org-content-creator', 'Organization Content Creator', 'organization'),
    ('org_live_host', 'org-live-host', 'Organization Live Host', 'organization'),
    ('org_moderator', 'org-moderator', 'Organization Moderator', 'organization'),
    ('org_ai_operator', 'org-ai-operator', 'Organization AI Operator', 'organization'),
    ('org_data_analyst', 'org-data-analyst', 'Organization Data Analyst', 'organization'),
    ('platform_security_admin', 'platform-security-admin', 'Platform Security Admin', 'platform'),
    ('platform_auditor', 'platform-auditor', 'Platform Auditor', 'platform'),
    ('platform_support', 'platform-support', 'Platform Support', 'platform'),
    ('platform_commerce_operator', 'platform-commerce-operator', 'Platform Commerce Operator', 'platform'),
    ('platform_media_operator', 'platform-media-operator', 'Platform Media Operator', 'platform'),
    ('platform_moderator', 'platform-moderator', 'Platform Moderator', 'platform'),
    ('platform_ai_operator', 'platform-ai-operator', 'Platform AI Operator', 'platform'),
    ('platform_data_analyst', 'platform-data-analyst', 'Platform Data Analyst', 'platform')
) AS v(code, slug, name, surface)
ON CONFLICT (tenant_id, organization_id, code) DO UPDATE SET
  name = EXCLUDED.name,
  status = EXCLUDED.status,
  role_class = EXCLUDED.role_class,
  module_id = EXCLUDED.module_id,
  surface = EXCLUDED.surface,
  assignable = EXCLUDED.assignable,
  standard = EXCLUDED.standard,
  binding_principal_kind = EXCLUDED.binding_principal_kind,
  updated_at = CURRENT_TIMESTAMP;

INSERT INTO iam_role_translation
  (role_id, locale, label, description, version, created_at, updated_at)
SELECT
  r.id,
  'en-US',
  v.label,
  v.description,
  0,
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
FROM iam_role r
JOIN (
  VALUES
    ('app_creator', 'App Creator', 'Produces and publishes personal short-video, article, music, live-stream, and knowledge content'),
    ('app_guest', 'App Guest', 'Read-only access to public catalog, content, and community information'),
    ('org_merchant_admin', 'Organization Merchant Admin', 'Manages merchant shops, catalog, order fulfillment, inventory, marketing, after-sales, and customer-service configuration'),
    ('org_commerce_operator', 'Organization Commerce Operator', 'Runs daily merchant catalog, order, inventory, marketing, and fulfillment operations'),
    ('org_marketing_operator', 'Organization Marketing Operator', 'Runs marketing campaigns, promotions, content distribution, and search-recommendation operations'),
    ('org_customer_service', 'Organization Customer Service', 'Handles merchant tickets, order inquiries, and after-sales follow-up'),
    ('org_content_creator', 'Organization Content Creator', 'Produces short-video, article, music, live-stream, and knowledge content for the organization'),
    ('org_live_host', 'Organization Live Host', 'Starts live streams and manages live media sessions and room interaction'),
    ('org_moderator', 'Organization Moderator', 'Moderates organization community, comment, media, and course content and resolves reports'),
    ('org_ai_operator', 'Organization AI Operator', 'Operates organization agents, skills, MCP services, knowledge bases, documents, and model resources'),
    ('org_data_analyst', 'Organization Data Analyst', 'Read-only analysis of organization operations, content, traffic, and commerce data'),
    ('platform_security_admin', 'Platform Security Admin', 'Manages security policies, SSO/MFA, sessions, API keys, and security events'),
    ('platform_auditor', 'Platform Auditor', 'Read-only audit of platform compliance, security, commerce, and authorization evidence'),
    ('platform_support', 'Platform Support', 'Handles support tickets, read-only user and order lookup, and after-sales follow-up'),
    ('platform_commerce_operator', 'Platform Commerce Operator', 'Runs platform catalog, shop, order, inventory, marketing, fulfillment, and dispatch operations'),
    ('platform_media_operator', 'Platform Media Operator', 'Runs feeds, music, media, live streaming, community, search, and recommendation operations'),
    ('platform_moderator', 'Platform Moderator', 'Moderates comment, community, media, course, and application content and resolves reports'),
    ('platform_ai_operator', 'Platform AI Operator', 'Operates models, agents, skills, plugins, MCP, knowledge bases, memory, and documents'),
    ('platform_data_analyst', 'Platform Data Analyst', 'Read-only analysis of platform operations, content, traffic, commerce, and resource usage data')
) AS v(code, label, description) ON v.code = r.code
WHERE r.standard = 1
  AND r.organization_id = '0'
  AND r.code IN (
    'app_creator',
    'app_guest',
    'org_merchant_admin',
    'org_commerce_operator',
    'org_marketing_operator',
    'org_customer_service',
    'org_content_creator',
    'org_live_host',
    'org_moderator',
    'org_ai_operator',
    'org_data_analyst',
    'platform_security_admin',
    'platform_auditor',
    'platform_support',
    'platform_commerce_operator',
    'platform_media_operator',
    'platform_moderator',
    'platform_ai_operator',
    'platform_data_analyst'
  )
ON CONFLICT (role_id, locale) DO UPDATE SET
  label = EXCLUDED.label,
  description = EXCLUDED.description,
  updated_at = CURRENT_TIMESTAMP;

INSERT INTO iam_role_translation
  (role_id, locale, label, description, version, created_at, updated_at)
SELECT
  r.id,
  'zh-CN',
  v.label,
  v.description,
  0,
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
FROM iam_role r
JOIN (
  VALUES
    ('app_creator', '个人创作者', '生产与发布个人短视频、图文、音乐、直播和知识内容'),
    ('app_guest', '应用访客', '匿名或临时访问公开目录、内容与社区只读信息'),
    ('org_merchant_admin', '商家管理员', '管理商家店铺、商品、订单履约、库存、营销、售后与客服配置'),
    ('org_commerce_operator', '电商运营', '负责商家商品、订单、库存、营销活动与履约日常运营'),
    ('org_marketing_operator', '营销运营', '负责营销活动、优惠投放、内容分发与搜索推荐运营'),
    ('org_customer_service', '商家客服', '受理商家工单、订单咨询与售后跟进'),
    ('org_content_creator', '内容创作者', '在组织内生产短视频、图文、音乐、直播与知识内容'),
    ('org_live_host', '主播', '开播、管理直播会话与直播间基础互动'),
    ('org_moderator', '内容审核员', '审核组织内社区、评论、媒体与课程内容并处置举报'),
    ('org_ai_operator', '组织 AI 运营', '运营组织智能体、技能、MCP、知识库、文档与模型资源'),
    ('org_data_analyst', '组织数据分析师', '只读分析组织经营、内容、流量与交易数据'),
    ('platform_security_admin', '平台安全管理员', '管理安全策略、SSO/MFA、会话、API 密钥与安全事件'),
    ('platform_auditor', '平台合规审计员', '只读审计与导出平台合规、安全、交易和权限证据'),
    ('platform_support', '平台客服', '处理客服工单、用户与订单只读定位和售后跟进'),
    ('platform_commerce_operator', '平台电商运营', '负责平台商品、店铺、订单、库存、营销、履约与调度运营'),
    ('platform_media_operator', '平台媒体运营', '负责内容流、音视频、直播、社区、搜索与推荐运营'),
    ('platform_moderator', '平台内容审核员', '审核评论、社区、媒体、课程与应用内容并处置举报'),
    ('platform_ai_operator', '平台 AI 运营', '运营模型、智能体、技能、插件、MCP、知识库、记忆与文档能力'),
    ('platform_data_analyst', '平台数据分析师', '只读分析平台经营、内容、流量、交易与资源使用数据')
) AS v(code, label, description) ON v.code = r.code
WHERE r.standard = 1
  AND r.organization_id = '0'
  AND r.code IN (
    'app_creator',
    'app_guest',
    'org_merchant_admin',
    'org_commerce_operator',
    'org_marketing_operator',
    'org_customer_service',
    'org_content_creator',
    'org_live_host',
    'org_moderator',
    'org_ai_operator',
    'org_data_analyst',
    'platform_security_admin',
    'platform_auditor',
    'platform_support',
    'platform_commerce_operator',
    'platform_media_operator',
    'platform_moderator',
    'platform_ai_operator',
    'platform_data_analyst'
  )
ON CONFLICT (role_id, locale) DO UPDATE SET
  label = EXCLUDED.label,
  description = EXCLUDED.description,
  updated_at = CURRENT_TIMESTAMP;

INSERT INTO iam_role_exclusion (
  id,
  tenant_id,
  role_id,
  excludes_role_id,
  reason,
  module_id,
  status,
  created_at,
  updated_at
)
SELECT
  'iam-role-exclusion-' || r1.tenant_id || '-' || v.role_code || '-' || v.excludes_role_code,
  r1.tenant_id,
  r1.id,
  r2.id,
  NULL,
  'iam-kernel',
  'active',
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
FROM (
  VALUES
    ('platform_auditor', 'platform_security_admin'),
    ('platform_auditor', 'platform_developer'),
    ('platform_auditor', 'platform_system_admin'),
    ('platform_auditor', 'platform_ops'),
    ('platform_auditor', 'platform_finance'),
    ('platform_auditor', 'platform_content_operator'),
    ('platform_auditor', 'platform_commerce_operator'),
    ('platform_auditor', 'platform_media_operator'),
    ('platform_auditor', 'platform_moderator'),
    ('platform_auditor', 'platform_ai_operator'),
    ('platform_auditor', 'platform_support'),
    ('platform_auditor', 'platform_super_admin'),
    ('platform_moderator', 'platform_content_operator'),
    ('platform_moderator', 'platform_media_operator'),
    ('platform_moderator', 'platform_commerce_operator'),
    ('platform_finance', 'platform_developer'),
    ('platform_finance', 'platform_system_admin'),
    ('open_platform_developer', 'platform_super_admin'),
    ('open_platform_developer', 'platform_system_admin'),
    ('open_platform_developer', 'platform_developer'),
    ('open_platform_developer', 'platform_security_admin'),
    ('open_platform_developer', 'platform_auditor'),
    ('open_platform_developer', 'platform_ops'),
    ('open_platform_developer', 'platform_finance'),
    ('open_platform_developer', 'platform_content_operator'),
    ('open_platform_developer', 'platform_support'),
    ('open_platform_developer', 'platform_commerce_operator'),
    ('open_platform_developer', 'platform_media_operator'),
    ('open_platform_developer', 'platform_moderator'),
    ('open_platform_developer', 'platform_ai_operator'),
    ('open_platform_developer', 'platform_data_analyst'),
    ('org_moderator', 'org_content_creator'),
    ('org_moderator', 'org_live_host')
) AS v(role_code, excludes_role_code)
JOIN iam_role r1
  ON r1.code = v.role_code
 AND r1.standard = 1
 AND r1.organization_id = '0'
JOIN iam_role r2
  ON r2.tenant_id = r1.tenant_id
 AND r2.code = v.excludes_role_code
 AND r2.standard = 1
 AND r2.organization_id = '0'
ON CONFLICT (tenant_id, role_id, excludes_role_id) DO UPDATE SET
  reason = EXCLUDED.reason,
  module_id = EXCLUDED.module_id,
  status = 'active',
  updated_at = CURRENT_TIMESTAMP;

COMMIT;
