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
-- (`role_class = 'tenant_custom'`) roles keep their operator-entered `name` and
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
