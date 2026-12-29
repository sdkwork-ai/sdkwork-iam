-- zh-CN display labels for IMF-materialized IAM directory, platform, and domain standard roles.
-- Idempotent updates. Re-applied after catalog materialization in IamDatabaseModule::after_seed.

UPDATE iam_tenant
SET name = 'SDKWork 默认租户', updated_at = CURRENT_TIMESTAMP
WHERE id = '100001';

UPDATE iam_organization
SET name = '根组织', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'root';

UPDATE iam_department
SET name = '综合部', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'general';

UPDATE iam_department
SET name = '商务部', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'commerce';

UPDATE iam_department
SET name = '财务部', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'finance';

UPDATE iam_role SET name = '应用用户', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'app_user';

UPDATE iam_role SET name = '组织管理员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_admin';

UPDATE iam_role SET name = '组织助理', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_assistant';

UPDATE iam_role SET name = '组织审计员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_auditor';

UPDATE iam_role SET name = '组织财务', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_finance';

UPDATE iam_role SET name = '组织运营', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_operations';

UPDATE iam_role SET name = '席位管理员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_seat_admin';

UPDATE iam_role SET name = '团队席位管理员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_team_seat_admin';

UPDATE iam_role SET name = '平台系统管理员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_system_admin';

UPDATE iam_role SET name = '平台超级管理员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_super_admin';

UPDATE iam_role SET name = '系统开发者', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_developer';

UPDATE iam_role SET name = '开放平台开发者', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'open_platform_developer';

UPDATE iam_role SET name = '系统运维', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_ops';

UPDATE iam_role SET name = '财务运营', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_finance';

UPDATE iam_role SET name = '内容运营', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_content_operator';

UPDATE iam_role SET name = '个人创作者', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'app_creator';

UPDATE iam_role SET name = '应用访客', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'app_guest';

UPDATE iam_role SET name = '商家管理员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_merchant_admin';

UPDATE iam_role SET name = '电商运营', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_commerce_operator';

UPDATE iam_role SET name = '营销运营', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_marketing_operator';

UPDATE iam_role SET name = '商家客服', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_customer_service';

UPDATE iam_role SET name = '内容创作者', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_content_creator';

UPDATE iam_role SET name = '主播', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_live_host';

UPDATE iam_role SET name = '组织内容审核员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_moderator';

UPDATE iam_role SET name = '组织 AI 运营', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_ai_operator';

UPDATE iam_role SET name = '组织数据分析师', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'org_data_analyst';

UPDATE iam_role SET name = '平台安全管理员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_security_admin';

UPDATE iam_role SET name = '平台合规审计员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_auditor';

UPDATE iam_role SET name = '平台客服', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_support';

UPDATE iam_role SET name = '平台电商运营', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_commerce_operator';

UPDATE iam_role SET name = '平台媒体运营', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_media_operator';

UPDATE iam_role SET name = '平台内容审核员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_moderator';

UPDATE iam_role SET name = '平台 AI 运营', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_ai_operator';

UPDATE iam_role SET name = '平台数据分析师', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'platform_data_analyst';

-- Domain standard roles declared by iam/modules/<module>/iam.module.manifest.json.
UPDATE iam_role SET name = '学员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'course_learner';

UPDATE iam_role SET name = '课程讲师', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'course_instructor';

UPDATE iam_role SET name = '助教', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'course_assistant';

UPDATE iam_role SET name = '课程审核员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'course_reviewer';

UPDATE iam_role SET name = '员工', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'apps_employee';

UPDATE iam_role SET name = '合作伙伴', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'apps_partner';

UPDATE iam_role SET name = '访客', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'apps_guest';

UPDATE iam_role SET name = '客服专员', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'ops_support_agent';

UPDATE iam_role SET name = '运营内容审核', updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001' AND code = 'ops_content_moderator';
