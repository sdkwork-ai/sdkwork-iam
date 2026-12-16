-- sdkwork:migration
-- id: 0079_iam_permission_groups
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Introduce the permission-group catalog required by
--   PERMISSION_GROUP_SPEC.md so roles, deployments, and consuming applications
--   can reference a small number of module-owned permission bundles instead of
--   repeating hundreds of atomic permission codes.
--
--   * `iam_permission_group` is the global, module-owned catalog. A group code is
--     the typed two-segment `{domain}.{group}` identifier; membership is not a
--     second list: it is `iam_permission.group_code`, which references this table.
--   * `iam_permission_group_translation` is the normalized display-copy table for
--     group labels. It mirrors `iam_permission_translation` and does not carry
--     authorization meaning, so writing translations never advances the epoch.
--   * `iam_application_installation.access_permission_groups_json` is the deploy
--     application's permission-group association (the installation is 1:1 with
--     `deploy_app`). It is stored separately from `access_permissions_json`; the
--     effective access set is the explicit list unioned with the expansions of
--     these references, resolved server-side against the current catalog.
--   * Groups are global reference data like `iam_permission_resource`, not
--     tenant rows: the module manifest is the write authority and the IAM
--     materializer is the only runtime writer. Tenants reference groups but may
--     not author or mutate them.
--
--   Backfill: no existing rows require rewriting. Existing permissions keep a
--   null `group_code` until their module manifest declares `permissions.groups`
--   (legacy ungrouped catalogs remain valid per PERMISSION_GROUP_SPEC.md section
--   4). Existing installations get an empty group array, so behavior is unchanged
--   until an explicit provisioning/update links a group.
-- reversible: false
-- rollback: forward-fix (dropping these tables or columns would discard the
--   module-owned group catalog and installation group associations; the catalog
--   can be rematerialized from manifests, but operator-chosen installation group
--   links and localized group copy cannot be reconstructed, so
--   DATABASE_FRAMEWORK_SPEC.md section 7.1 keeps this forward-only)
-- transactional: true
-- lock: access-exclusive metadata-only DDL on new tables and nullable/defaulted
--   columns; no existing row is rewritten
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; group rows are materialized from IMF manifests, and
--   existing permissions/installations remain valid with null/empty group refs

BEGIN;

CREATE TABLE IF NOT EXISTS iam_permission_group (
  code TEXT PRIMARY KEY,
  module_id TEXT NOT NULL,
  domain TEXT NOT NULL,
  name TEXT NOT NULL,
  description TEXT,
  kind TEXT NOT NULL DEFAULT 'feature',
  status TEXT NOT NULL DEFAULT 'active',
  since TEXT NOT NULL DEFAULT '1.0.0',
  replacement_group TEXT,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  CONSTRAINT ck_iam_permission_group_code
    CHECK (code ~ '^[a-z][a-z0-9-]*\.[a-z][a-z0-9_]*$'),
  CONSTRAINT ck_iam_permission_group_module
    CHECK (BTRIM(module_id) <> '' AND BTRIM(domain) <> ''),
  CONSTRAINT ck_iam_permission_group_name
    CHECK (BTRIM(name) <> ''),
  CONSTRAINT ck_iam_permission_group_kind
    CHECK (kind IN ('baseline', 'feature', 'platform')),
  CONSTRAINT ck_iam_permission_group_status
    CHECK (status IN ('active', 'deprecated', 'retired')),
  CONSTRAINT ck_iam_permission_group_since
    CHECK (BTRIM(since) <> ''),
  CONSTRAINT ck_iam_permission_group_replacement
    CHECK (replacement_group IS NULL OR BTRIM(replacement_group) <> ''),
  CONSTRAINT ck_iam_permission_group_replacement_shape
    CHECK (replacement_group IS NULL
      OR replacement_group ~ '^[a-z][a-z0-9-]*\.[a-z][a-z0-9_]*$'),
  CONSTRAINT ck_iam_permission_group_replacement_not_self
    CHECK (replacement_group IS NULL OR replacement_group <> code),
  CONSTRAINT ck_iam_permission_group_deprecated_replacement
    CHECK (status <> 'deprecated' OR replacement_group IS NOT NULL),
  CONSTRAINT ck_iam_permission_group_active_replacement
    CHECK (status <> 'active' OR replacement_group IS NULL)
);

CREATE INDEX IF NOT EXISTS idx_iam_permission_group_module_status
  ON iam_permission_group (module_id, status);

CREATE INDEX IF NOT EXISTS idx_iam_permission_group_domain_status
  ON iam_permission_group (domain, status);

CREATE INDEX IF NOT EXISTS idx_iam_permission_group_replacement
  ON iam_permission_group (replacement_group)
  WHERE replacement_group IS NOT NULL;

COMMENT ON TABLE iam_permission_group IS
  'Global module-owned permission-group catalog (PERMISSION_GROUP_SPEC.md); permission membership is iam_permission.group_code.';

CREATE TABLE IF NOT EXISTS iam_permission_group_translation (
  group_code TEXT NOT NULL,
  locale TEXT NOT NULL,
  label TEXT NOT NULL,
  description TEXT,
  version BIGINT NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (group_code, locale),
  CONSTRAINT fk_iam_permission_group_translation_group
    FOREIGN KEY (group_code) REFERENCES iam_permission_group (code) ON DELETE CASCADE,
  CONSTRAINT ck_iam_permission_group_translation_locale
    CHECK (locale ~ '^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$'),
  CONSTRAINT ck_iam_permission_group_translation_label
    CHECK (BTRIM(label) <> ''),
  CONSTRAINT ck_iam_permission_group_translation_version
    CHECK (version >= 0)
);

CREATE INDEX IF NOT EXISTS idx_iam_permission_group_translation_locale
  ON iam_permission_group_translation (locale, group_code);

COMMENT ON TABLE iam_permission_group_translation IS
  'Localized permission-group display copy keyed by (group_code, locale); iam_permission_group.name is the canonical fallback.';

ALTER TABLE iam_permission
  ADD COLUMN IF NOT EXISTS group_code TEXT;

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'fk_iam_permission_group'
  ) THEN
    ALTER TABLE iam_permission
      ADD CONSTRAINT fk_iam_permission_group
        FOREIGN KEY (group_code)
        REFERENCES iam_permission_group (code) ON DELETE RESTRICT;
  END IF;
END $$;

CREATE INDEX IF NOT EXISTS idx_iam_permission_group_code
  ON iam_permission (group_code, code)
  WHERE group_code IS NOT NULL;

ALTER TABLE iam_application_installation
  ADD COLUMN IF NOT EXISTS access_permission_groups_json JSONB NOT NULL DEFAULT '[]'::jsonb;

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'ck_iam_application_installation_access_permission_groups'
  ) THEN
    ALTER TABLE iam_application_installation
      ADD CONSTRAINT ck_iam_application_installation_access_permission_groups
        CHECK (jsonb_typeof(access_permission_groups_json) = 'array');
  END IF;
END $$;

COMMENT ON COLUMN iam_application_installation.access_permission_groups_json IS
  'Deploy-application permission-group association; effective access is access_permissions_json union the expansion of these active non-platform groups (PERMISSION_GROUP_SPEC.md section 7).';

COMMIT;
