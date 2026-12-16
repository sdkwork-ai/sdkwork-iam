-- sdkwork:migration
-- id: 0077_iam_role_bilingual_name_uniqueness
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Role display names are unique per (tenant, organization), in both
--   the canonical English name and every localized label.
--
--   `iam_role.code` was already unique per (tenant, organization) since
--   0070, but two roles in the same scope could carry the same display
--   name, which makes member pickers and audit trails ambiguous. The
--   console now authors tenant roles with an English name and a Chinese
--   name (both required), so the invariants are enforced where they can
--   never be bypassed:
--
--     * `iam_role.name` (the canonical English label) is unique per
--       (tenant_id, organization_id), compared case-insensitively on the
--       trimmed value so `Department Admin` and `department admin` clash.
--     * Each `iam_role_translation.label` is unique per
--       (tenant_id, organization_id, locale), with the same comparison.
--       The translation table is keyed by role_id alone, so the owning
--       tenant/organization is denormalized onto each translation row
--       (`tenant_id` / `organization_id`) to make the label index local
--       instead of a join; a trigger keeps the denormalization in sync
--       with `iam_role` on insert and on role scope changes, so no writer
--       (API, seed, or catalog materializer) can persist a stale scope.
--
--   Existing duplicates abort the migration with an explicit count
--   instead of failing on a bare index build: resolve them first, then
--   re-run. Tenant-level roles (`organization_id = '0'`) and
--   organization roles stay independent scopes, exactly like code
--   uniqueness.
-- reversible: false
-- rollback: forward-fix (dropping the indexes would silently re-admit the
--   duplicate display names this migration forbids, and dropping the
--   denormalized scope columns would discard tenancy copies writers now
--   maintain; DATABASE_FRAMEWORK_SPEC.md section 7.1 keeps this
--   forward-only)
-- transactional: true
-- lock: access-exclusive metadata-only column adds on iam_role_translation
--   plus two unique indexes over catalog-sized tables
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: in-migration; translation scope columns are copied from
--   iam_role, then locked NOT NULL under the sync trigger

BEGIN;

DO $$
DECLARE
    v_duplicate_name_groups BIGINT;
    v_duplicate_label_groups BIGINT;
BEGIN
    SELECT COUNT(*) INTO v_duplicate_name_groups
    FROM (
        SELECT 1
        FROM iam_role
        GROUP BY tenant_id, organization_id, LOWER(BTRIM(name))
        HAVING COUNT(*) > 1
    ) duplicate_names;
    IF v_duplicate_name_groups > 0 THEN
        RAISE EXCEPTION
            'iam_role holds % duplicate (tenant_id, organization_id, name) group(s); resolve the duplicates before enforcing role name uniqueness',
            v_duplicate_name_groups;
    END IF;

    SELECT COUNT(*) INTO v_duplicate_label_groups
    FROM (
        SELECT 1
        FROM iam_role_translation t
        JOIN iam_role r ON r.id = t.role_id
        GROUP BY r.tenant_id, r.organization_id, t.locale, LOWER(BTRIM(t.label))
        HAVING COUNT(DISTINCT t.role_id) > 1
    ) duplicate_labels;
    IF v_duplicate_label_groups > 0 THEN
        RAISE EXCEPTION
            'iam_role_translation holds % duplicate (tenant_id, organization_id, locale, label) group(s); resolve the duplicates before enforcing role label uniqueness',
            v_duplicate_label_groups;
    END IF;
END $$;

CREATE UNIQUE INDEX IF NOT EXISTS uk_iam_role_tenant_org_name
    ON iam_role (tenant_id, organization_id, (LOWER(BTRIM(name))));

ALTER TABLE iam_role_translation
    ADD COLUMN IF NOT EXISTS tenant_id TEXT,
    ADD COLUMN IF NOT EXISTS organization_id TEXT NOT NULL DEFAULT '0';

UPDATE iam_role_translation t
SET tenant_id = r.tenant_id,
    organization_id = r.organization_id
FROM iam_role r
WHERE r.id = t.role_id
  AND (t.tenant_id IS DISTINCT FROM r.tenant_id
       OR t.organization_id IS DISTINCT FROM r.organization_id);

CREATE OR REPLACE FUNCTION iam_sync_role_translation_scope()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_tenant_id TEXT;
    v_organization_id TEXT;
BEGIN
    SELECT tenant_id, organization_id
      INTO v_tenant_id, v_organization_id
      FROM iam_role
     WHERE id = NEW.role_id;
    IF FOUND THEN
        NEW.tenant_id := v_tenant_id;
        NEW.organization_id := v_organization_id;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS trg_iam_role_translation_sync_scope ON iam_role_translation;
CREATE TRIGGER trg_iam_role_translation_sync_scope
    BEFORE INSERT OR UPDATE OF role_id ON iam_role_translation
    FOR EACH ROW EXECUTE FUNCTION iam_sync_role_translation_scope();

CREATE OR REPLACE FUNCTION iam_sync_role_translation_scope_on_role_change()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    UPDATE iam_role_translation
       SET tenant_id = NEW.tenant_id,
           organization_id = NEW.organization_id
     WHERE role_id = NEW.id
       AND (tenant_id IS DISTINCT FROM NEW.tenant_id
            OR organization_id IS DISTINCT FROM NEW.organization_id);
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS trg_iam_role_sync_translation_scope ON iam_role;
CREATE TRIGGER trg_iam_role_sync_translation_scope
    AFTER UPDATE OF tenant_id, organization_id ON iam_role
    FOR EACH ROW EXECUTE FUNCTION iam_sync_role_translation_scope_on_role_change();

ALTER TABLE iam_role_translation
    ALTER COLUMN tenant_id SET NOT NULL,
    ALTER COLUMN organization_id SET NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS uk_iam_role_translation_tenant_org_locale_label
    ON iam_role_translation (tenant_id, organization_id, locale, (LOWER(BTRIM(label))));

COMMIT;
