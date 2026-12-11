-- sdkwork:migration
-- id: 0069_iam_role_menu_policy
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Per-role console menu visibility policy.
--
--   Role permission grants already decide which console pages a member may
--   open. This table records the administrator-configured presentation of
--   those pages in the enterprise admin console navigation: for each role,
--   visibility overrides per navigation target (`default` / `group` /
--   `page`) with value `locked` (entry stays visible but denies access) or
--   `hidden` (entry is not rendered). Target identifiers are the frontend
--   console's page/group ids and are stored opaquely; IAM validates shape
--   only. The effective policy merged across a member's roles is resolved
--   at session creation and carried in the session context
--   (`menuVisibility`) next to `permissionScope`; it never grants access.
--
--   * Tenant-owned like `iam_role` itself (no organization_id): a role is a
--     tenant-scoped template, and organization-scoped bindings decide which
--     members receive it.
--   * One row per (role, target); absent rows mean "no override" and the
--     console default (locked-visible) applies.
-- reversible: false
-- rollback: forward-fix (dropping the table would discard administrator
--   saved menu policies that cannot be reconstructed;
--   DATABASE_FRAMEWORK_SPEC.md section 7.1 forbids a lossy .down.sql)
-- transactional: true
-- lock: access-exclusive metadata-only CREATE TABLE on a new table
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; existing roles simply have no policy rows and
--   resolve to the console default

BEGIN;

CREATE TABLE IF NOT EXISTS iam_role_menu_policy (
  id TEXT PRIMARY KEY,
  tenant_id TEXT NOT NULL,
  role_id TEXT NOT NULL,
  target_kind TEXT NOT NULL,
  target_id TEXT NOT NULL,
  visibility TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (tenant_id, role_id, target_kind, target_id),
  CONSTRAINT fk_iam_role_menu_policy_role FOREIGN KEY (tenant_id, role_id)
    REFERENCES iam_role (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT ck_iam_role_menu_policy_target_kind
    CHECK (target_kind IN ('default', 'group', 'page')),
  CONSTRAINT ck_iam_role_menu_policy_visibility
    CHECK (visibility IN ('locked', 'hidden'))
);

CREATE INDEX IF NOT EXISTS idx_iam_role_menu_policy_tenant_role
  ON iam_role_menu_policy (tenant_id, role_id);

COMMIT;
