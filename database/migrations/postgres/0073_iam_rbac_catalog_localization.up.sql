-- sdkwork:migration
-- id: 0073_iam_rbac_catalog_localization
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Give the authorization catalog one normalized localization model for
--   both roles and resources (permissions and their resource groups), and retire
--   the JSON locale-map columns `iam_role` carried since 0032.
--
--   Why normalized rows instead of JSON maps:
--     * I18N_SPEC.md section 11 prefers "a base table for stable machine fields
--       plus a translation table keyed by stable resource identity, locale,
--       message key or field name, and version". This is that shape, matching the
--       `base_*_translation` precedent in `sdkwork-appbase`.
--     * A translation row is display data, not authorization data. Writing it
--       must not advance `iam_authz_epoch`; the 0032 map columns live on
--       `iam_role`/`iam_permission`, whose statement-level triggers do exactly
--       that, so every locale seed run and every catalog materialization used to
--       invalidate all cached session permission snapshots.
--     * Rows are indexed by `(entity_id, locale)`: one page-level join builds the
--       locale maps without parsing a TEXT JSON blob per row, and `q` search can
--       read a typed label instead of matching raw JSON punctuation.
--     * `version` lets a later seed generation replace one locale's copy without
--       rewriting every other locale, and without a read-modify-write window
--       (`map = map || locale` loses keys when two seed runs overlap).
--
--   Content model (unchanged semantics):
--     * `iam_role.name` / `iam_permission.name` stay the authored canonical
--       label and the last-resort display fallback.
--     * `iam_permission_resource` is the resource-group catalog the backend
--       already derives with `GROUP BY iam_permission.resource`; it now owns the
--       stable resource identity, its owning module/domain, ordering, and its
--       canonical English name, and `iam_permission.resource` references it.
--     * Tenant-created (`role_class = 'tenant_custom'`) roles keep operator
--       entered copy: their labels are written through the same translation
--       table under the operator's locale.
--
--   Backfill: every locale key already present in `iam_role.label_i18n` /
--   `description_i18n` becomes one `iam_role_translation` row; a locale that has
--   a description but no label falls back to `iam_role.name`, so no row is
--   invented with empty copy. Existing permissions get a resource-group row whose
--   canonical name is derived from the resource code until the module catalog
--   materializer refreshes it, so the new foreign key validates immediately.
-- reversible: false
-- rollback: forward-fix (the dropped map columns are fully copied into
--   `iam_role_translation` first, and re-deriving the maps would lose per-locale
--   rows added after this migration; dropping the new tables would discard
--   translated catalog copy that no seed can reconstruct for tenant-authored
--   roles, so DATABASE_FRAMEWORK_SPEC.md section 7.1 keeps this forward-only)
-- transactional: true
-- lock: access-exclusive ADD COLUMN-free DDL, new tables plus one validated
--   foreign key on iam_permission
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: in-migration; iam_role map keys -> iam_role_translation,
--   iam_permission.resource -> iam_permission_resource, then the foreign key is
--   added NOT VALID and validated inside the same transaction. Permission and
--   resource display copy is loaded from `seeds/locales/<locale>/`.

BEGIN;

-- ---------------------------------------------------------------------------
-- 1. Role translations and retirement of the 0032 JSON map columns
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS iam_role_translation (
  role_id TEXT NOT NULL,
  locale TEXT NOT NULL,
  label TEXT NOT NULL,
  description TEXT,
  version BIGINT NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (role_id, locale),
  CONSTRAINT fk_iam_role_translation_role FOREIGN KEY (role_id)
    REFERENCES iam_role (id) ON DELETE CASCADE,
  CONSTRAINT ck_iam_role_translation_locale
    CHECK (locale ~ '^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$'),
  CONSTRAINT ck_iam_role_translation_label
    CHECK (BTRIM(label) <> ''),
  CONSTRAINT ck_iam_role_translation_version
    CHECK (version >= 0)
);

COMMENT ON TABLE iam_role_translation IS
  'Localized role display copy keyed by (role_id, locale); iam_role.name is the canonical fallback.';

INSERT INTO iam_role_translation (
  role_id, locale, label, description, version, created_at, updated_at
)
SELECT
  r.id,
  k.locale,
  COALESCE(NULLIF(BTRIM(r.label_i18n::jsonb ->> k.locale), ''), r.name),
  NULLIF(BTRIM(r.description_i18n::jsonb ->> k.locale), ''),
  0,
  r.updated_at,
  r.updated_at
FROM iam_role r
CROSS JOIN LATERAL (
  SELECT jsonb_object_keys(
           CASE WHEN jsonb_typeof(r.label_i18n::jsonb) = 'object'
                THEN r.label_i18n::jsonb ELSE '{}'::jsonb END
         ) AS locale
  UNION
  SELECT jsonb_object_keys(
           CASE WHEN jsonb_typeof(r.description_i18n::jsonb) = 'object'
                THEN r.description_i18n::jsonb ELSE '{}'::jsonb END
         ) AS locale
) AS k
WHERE COALESCE(r.label_i18n, '{}') <> '{}'
   OR COALESCE(r.description_i18n, '{}') <> '{}'
ON CONFLICT (role_id, locale) DO UPDATE SET
  label = EXCLUDED.label,
  description = COALESCE(EXCLUDED.description, iam_role_translation.description),
  updated_at = EXCLUDED.updated_at;

ALTER TABLE iam_role
  DROP CONSTRAINT IF EXISTS ck_iam_role_label_i18n,
  DROP CONSTRAINT IF EXISTS ck_iam_role_description_i18n;

ALTER TABLE iam_role
  DROP COLUMN IF EXISTS label_i18n,
  DROP COLUMN IF EXISTS description_i18n;

-- The role catalog materializer copies the canonical localized copy onto a
-- newly provisioned tenant's standard roles. That copy used to be one UPDATE
-- of the map columns; it is now a row-level copy in `iam_role_translation`, so
-- this lookup must stay cheap.
CREATE INDEX IF NOT EXISTS idx_iam_role_translation_locale
  ON iam_role_translation (locale, role_id);

-- ---------------------------------------------------------------------------
-- 2. Resource-group catalog for `iam_permission.resource`
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS iam_permission_resource (
  resource_code TEXT PRIMARY KEY,
  module_id TEXT NOT NULL,
  domain TEXT NOT NULL,
  name TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active',
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  CONSTRAINT ck_iam_permission_resource_code
    CHECK (BTRIM(resource_code) <> ''),
  CONSTRAINT ck_iam_permission_resource_name
    CHECK (BTRIM(name) <> ''),
  CONSTRAINT ck_iam_permission_resource_status
    CHECK (status IN ('active', 'retired'))
);

COMMENT ON TABLE iam_permission_resource IS
  'Stable resource-group identity for iam_permission.resource; name is the canonical English label, translations live in iam_permission_resource_translation.';

INSERT INTO iam_permission_resource (
  resource_code, module_id, domain, name, status, sort_order, created_at, updated_at
)
SELECT
  p.resource,
  MIN(p.module_id),
  MIN(p.domain),
  INITCAP(REPLACE(REPLACE(p.resource, '_', ' '), '.', ' ')),
  'active',
  0,
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
FROM iam_permission p
GROUP BY p.resource
ON CONFLICT (resource_code) DO NOTHING;

CREATE TABLE IF NOT EXISTS iam_permission_resource_translation (
  resource_code TEXT NOT NULL,
  locale TEXT NOT NULL,
  label TEXT NOT NULL,
  description TEXT,
  version BIGINT NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (resource_code, locale),
  CONSTRAINT fk_iam_permission_resource_translation_resource
    FOREIGN KEY (resource_code)
    REFERENCES iam_permission_resource (resource_code) ON DELETE CASCADE,
  CONSTRAINT ck_iam_permission_resource_translation_locale
    CHECK (locale ~ '^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$'),
  CONSTRAINT ck_iam_permission_resource_translation_label
    CHECK (BTRIM(label) <> ''),
  CONSTRAINT ck_iam_permission_resource_translation_version
    CHECK (version >= 0)
);

-- ---------------------------------------------------------------------------
-- 3. Permission translations and the resource reference
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS iam_permission_translation (
  permission_id TEXT NOT NULL,
  locale TEXT NOT NULL,
  label TEXT NOT NULL,
  description TEXT,
  version BIGINT NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (permission_id, locale),
  CONSTRAINT fk_iam_permission_translation_permission FOREIGN KEY (permission_id)
    REFERENCES iam_permission (id) ON DELETE CASCADE,
  CONSTRAINT ck_iam_permission_translation_locale
    CHECK (locale ~ '^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$'),
  CONSTRAINT ck_iam_permission_translation_label
    CHECK (BTRIM(label) <> ''),
  CONSTRAINT ck_iam_permission_translation_version
    CHECK (version >= 0)
);

COMMENT ON TABLE iam_permission_translation IS
  'Localized permission display copy keyed by (permission_id, locale); iam_permission.name is the canonical fallback.';

CREATE INDEX IF NOT EXISTS idx_iam_permission_translation_locale
  ON iam_permission_translation (locale, permission_id);

-- A permission always belongs to a resource group. The catalog materializer
-- registers the group before it upserts the permission, but an operator-created
-- permission (`POST /iam/permissions`) and any future writer arrive through this
-- table alone. Registering the group here keeps the foreign key below a real
-- invariant instead of a rule every writer has to remember, and it guarantees a
-- resource page can never count a permission whose group is missing.
CREATE OR REPLACE FUNCTION iam_register_permission_resource()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_name TEXT;
BEGIN
    v_name := CASE
        WHEN NEW.resource = '*' THEN 'All Resources'
        ELSE INITCAP(REPLACE(REPLACE(NEW.resource, '_', ' '), '.', ' '))
    END;
    INSERT INTO iam_permission_resource (
        resource_code, module_id, domain, name, status, sort_order, created_at, updated_at
    )
    VALUES (
        NEW.resource,
        COALESCE(NULLIF(NEW.module_id, ''), 'legacy'),
        COALESCE(NULLIF(NEW.domain, ''), 'unknown'),
        v_name,
        'active',
        0,
        CURRENT_TIMESTAMP,
        CURRENT_TIMESTAMP
    )
    ON CONFLICT (resource_code) DO NOTHING;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS trg_iam_permission_register_resource ON iam_permission;
CREATE TRIGGER trg_iam_permission_register_resource
  BEFORE INSERT OR UPDATE OF resource ON iam_permission
  FOR EACH ROW EXECUTE FUNCTION iam_register_permission_resource();

ALTER TABLE iam_permission
  DROP CONSTRAINT IF EXISTS fk_iam_permission_resource;

ALTER TABLE iam_permission
  ADD CONSTRAINT fk_iam_permission_resource FOREIGN KEY (resource)
    REFERENCES iam_permission_resource (resource_code) ON DELETE RESTRICT NOT VALID;

ALTER TABLE iam_permission
  VALIDATE CONSTRAINT fk_iam_permission_resource;

-- ---------------------------------------------------------------------------
-- 4. Query-path indexes
-- ---------------------------------------------------------------------------

-- Permission list filters by resource and orders by code; the resource page
-- aggregates permission counts per resource.
CREATE INDEX IF NOT EXISTS idx_iam_permission_resource_code
  ON iam_permission (resource, code);

-- The role catalog materializer and the permission list filter by module.
CREATE INDEX IF NOT EXISTS idx_iam_permission_module_status
  ON iam_permission (module_id, status);

-- The backend role list filters by tenant, organization visibility, and status.
CREATE INDEX IF NOT EXISTS idx_iam_role_tenant_organization_status
  ON iam_role (tenant_id, organization_id, status);

COMMIT;
