-- zh-CN display copy for the authorization role catalog (zh-CN seed locale).
--
-- One locale per file (I18N_SPEC.md section 11). Every statement merges this
-- locale's row into `iam_role_translation` and never touches another locale, so
-- re-running replaces the same key and activating a further locale needs no
-- schema change.

-- Target selection is `standard = 1` rather than a tenant literal: the standard
-- catalog is materialized per tenant from the same IAM module manifests, so
-- every tenant that already owns those roles receives the same localized copy
-- without this file pinning a bootstrap tenant id. Tenant-created
-- (`role_class = 'tenant_custom'`) roles keep their developer-entered `name` and
-- no translation row, which is why they are excluded.

-- `name` is left untouched: it stays the canonical fallback label and the last
-- resort for a locale this file does not cover. Role codes come from
-- seeds/common/004_iam_role_catalog_seed.sql. Writing the translation table
-- instead of the retired `iam_role.label_i18n` map keeps localized copy out of
-- the authorization-epoch trigger.

INSERT INTO iam_role_translation
  (role_id, locale, label, description, version, created_at, updated_at)
SELECT r.id, 'zh-CN', v.label, v.description, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
FROM (VALUES
  ('app_user', '应用用户', '以基础权限使用组织应用'),
  ('org_admin', '组织管理员', '管理组织成员、角色与授权'),
  ('org_assistant', '组织助理', '协助组织日常事务与成员服务'),
  ('org_auditor', '组织审计员', '查阅与核对组织操作及安全记录'),
  ('org_finance', '组织财务', '管理组织账单、发票与结算'),
  ('org_operations', '组织运营', '负责组织内容、活动与运营数据'),
  ('org_seat_admin', '席位管理员', '在部门管理范围内分配与释放企业席位'),
  ('org_team_seat_admin', '团队席位管理员', '在管理范围内管理成员关系团队席位'),
  ('platform_system_admin', '平台系统管理员', '维护平台配置、模块与运行状态'),
  ('platform_super_admin', '平台超级管理员', '拥有平台全部权限的最高管理者'),
  ('platform_developer', '系统开发者', '可操作租户内全部应用与引导能力'),
  ('open_platform_developer', '开放平台开发者', '仅可操作与本开发者账号关联的应用'),
  ('platform_ops', '系统运维', '负责运行时、审计、部署与系统运维能力'),
  ('platform_finance', '财务运营', '负责财务、结算、支付、发票与营收运营'),
  ('platform_content_operator', '内容运营', '负责内容、目录与应用元数据的录入与维护'),
  ('app_creator', '个人创作者', '生产与发布个人短视频、图文、音乐、直播和知识内容'),
  ('app_guest', '游客', '匿名或临时访问公开目录、内容与社区只读信息'),
  ('org_merchant_admin', '商家管理员', '管理商家店铺、商品、订单履约、库存、营销、售后与客服配置'),
  ('org_commerce_operator', '电商运营', '负责商家商品、订单、库存、营销活动与履约日常运营'),
  ('org_marketing_operator', '营销运营', '负责营销活动、优惠投放、内容分发与搜索推荐运营'),
  ('org_customer_service', '商家客服', '受理商家工单、订单咨询与售后跟进'),
  ('org_content_creator', '内容创作者', '在组织内生产短视频、图文、音乐、直播与知识内容'),
  ('org_live_host', '主播', '开播、管理直播会话与直播间基础互动'),
  ('org_moderator', '组织内容审核员', '审核组织内社区、评论、媒体与课程内容并处置举报'),
  ('org_ai_operator', '组织 AI 运营', '运营组织智能体、技能、MCP、知识库、文档与模型资源'),
  ('org_data_analyst', '组织数据分析师', '只读分析组织经营、内容、流量与交易数据'),
  ('platform_security_admin', '平台安全管理员', '管理安全策略、SSO/MFA、会话、API 密钥与安全事件'),
  ('platform_auditor', '平台合规审计员', '只读审计与导出平台合规、安全、交易和权限证据'),
  ('platform_support', '平台客服', '处理客服工单、用户与订单只读定位和售后跟进'),
  ('platform_commerce_operator', '平台电商运营', '负责平台商品、店铺、订单、库存、营销、履约与调度运营'),
  ('platform_media_operator', '平台媒体运营', '负责内容流、音视频、直播、社区、搜索与推荐运营'),
  ('platform_moderator', '平台内容审核员', '审核评论、社区、媒体、课程与应用内容并处置举报'),
  ('platform_ai_operator', '平台 AI 运营', '运营模型、智能体、技能、插件、MCP、知识库、记忆与文档能力'),
  ('platform_data_analyst', '平台数据分析师', '只读分析平台经营、内容、流量、交易与资源使用数据'),
  ('course_learner', '课程学员', '学习课程内容并完成练习'),
  ('course_instructor', '课程讲师', '授课、备课与答疑'),
  ('course_assistant', '课程助教', '协助讲师管理课程与学员'),
  ('course_reviewer', '课程审核员', '审核课程目录与上架内容'),
  ('apps_employee', '应用员工', '使用企业应用完成日常工作'),
  ('apps_partner', '应用合作伙伴', '以渠道身份使用与共建应用'),
  ('apps_guest', '应用访客', '受限访问应用的临时用户'),
  ('ops_support_agent', '运营客服', '受理并跟进用户支持请求'),
  ('ops_content_moderator', '运营内容审核', '审核社区与内容合规'),
  ('skills_admin_operator', '技能管理运营', '维护技能目录与上架策略'),
  ('skills_marketplace_user', '技能市场用户', '浏览、安装与使用技能'),
  ('mcp_admin_operator', 'MCP 管理运营', '维护 MCP 服务与接入配置'),
  ('mcp_workspace_user', 'MCP 工作区用户', '在工作区中使用 MCP 服务'),
  ('appstore_admin_operator', '应用商店管理运营', '审核应用并维护商店运营'),
  ('appstore_publisher', '应用商店发布者', '发布与维护上架应用'),
  ('app_publisher', '应用发布者', '发布应用版本与下载目录数据')
) AS v(code, label, description)
JOIN iam_role r ON r.code = v.code AND r.standard = 1
ON CONFLICT (role_id, locale) DO UPDATE SET
  label = EXCLUDED.label,
  description = EXCLUDED.description,
  updated_at = CURRENT_TIMESTAMP;
