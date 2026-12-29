-- en-US display copy for the authorization role catalog (en-US seed locale).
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
SELECT r.id, 'en-US', v.label, v.description, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
FROM (VALUES
  ('app_user', 'App User', 'Uses the organization applications with baseline permissions'),
  ('org_admin', 'Organization Admin', 'Manages organization members, roles, and authorization'),
  ('org_assistant', 'Organization Assistant', 'Supports day-to-day organization operations and member services'),
  ('org_auditor', 'Organization Auditor', 'Reviews organization activity and security records'),
  ('org_finance', 'Organization Finance', 'Manages organization billing, invoices, and settlement'),
  ('org_operations', 'Organization Operations', 'Runs organization content, campaigns, and operational data'),
  ('org_seat_admin', 'Seat Administrator', 'Assigns and releases enterprise seats inside the department management scope'),
  ('org_team_seat_admin', 'Team Seat Administrator', 'Manages commercial membership team seats inside the management scope'),
  ('platform_system_admin', 'Platform System Admin', 'Maintains platform configuration, modules, and runtime state'),
  ('platform_super_admin', 'Platform Super Admin', 'Holds every platform permission'),
  ('platform_developer', 'System Developer', 'Operates every application and bootstrap capability of the tenant'),
  ('open_platform_developer', 'Open Platform Developer', 'Operates only applications associated with this developer account'),
  ('platform_ops', 'System Operations', 'Runs runtime, audit, deployment, and system operation capabilities'),
  ('platform_finance', 'Finance Operator', 'Manages finance, settlement, payment, invoice, and revenue operations'),
  ('platform_content_operator', 'Content Operator', 'Enters and maintains content, catalog, and application metadata'),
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
  ('platform_data_analyst', 'Platform Data Analyst', 'Read-only analysis of platform operations, content, traffic, commerce, and resource usage data'),
  ('course_learner', 'Course Learner', 'Studies course content and completes exercises'),
  ('course_instructor', 'Course Instructor', 'Teaches courses, prepares material, and answers questions'),
  ('course_assistant', 'Course Teaching Assistant', 'Supports instructors with courses and learners'),
  ('course_reviewer', 'Course Catalog Reviewer', 'Reviews course catalog content before publication'),
  ('apps_employee', 'Apps Employee', 'Uses enterprise applications for daily work'),
  ('apps_partner', 'Apps Partner', 'Uses and co-builds applications as a channel partner'),
  ('apps_guest', 'Apps Guest', 'Temporary user with limited application access'),
  ('ops_support_agent', 'Ops Support Agent', 'Handles and follows up on user support requests'),
  ('ops_content_moderator', 'Ops Content Moderator', 'Reviews community and content compliance'),
  ('skills_admin_operator', 'Skills Admin Operator', 'Maintains the skill catalog and publishing policy'),
  ('skills_marketplace_user', 'Skills Marketplace User', 'Browses, installs, and uses skills'),
  ('mcp_admin_operator', 'MCP Admin Operator', 'Maintains MCP services and connection configuration'),
  ('mcp_workspace_user', 'MCP Workspace User', 'Uses MCP services inside a workspace'),
  ('appstore_admin_operator', 'App Store Admin Operator', 'Reviews applications and runs the store'),
  ('appstore_publisher', 'App Store Publisher', 'Publishes and maintains listed applications'),
  ('app_publisher', 'App Publisher', 'Publishes application releases and download-catalog data')
) AS v(code, label, description)
JOIN iam_role r ON r.code = v.code AND r.standard = 1
ON CONFLICT (role_id, locale) DO UPDATE SET
  label = EXCLUDED.label,
  description = EXCLUDED.description,
  updated_at = CURRENT_TIMESTAMP;
