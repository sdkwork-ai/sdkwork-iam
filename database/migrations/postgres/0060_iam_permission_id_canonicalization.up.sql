-- sdkwork:migration
-- id: 0060_iam_permission_id_canonicalization
-- engine: postgres
-- module: sdkwork-iam
-- purpose: 0047 renamed the installation permission codes from
--   `iam.tenant_applications.*` to `iam.installations.*` but left the primary
--   key untouched, so those rows still carry the historical
--   `iam-permission-iam-tenant-applications-*` ids. The module catalog
--   materializer derives every id as `iam-permission-` plus the code with each
--   character outside [a-z0-9] replaced by `-`, and its permission upsert is
--   ON CONFLICT(code) -- it can never rewrite an existing primary key. The grant
--   it then writes points at the canonical id that does not exist yet, so
--   iam_role_permission rejected the insert with
--   fk_iam_role_permission_permission and IAM bootstrap crashed on every start.
--   This migration canonicalizes such ids and re-points grants in one
--   transaction. The single referencing constraint is dropped for the rewrite
--   and restored afterwards, so referential integrity is unchanged.
-- reversible: true
-- rollback: down-migration
-- transactional: true
-- lock: exclusive
-- lock_timeout: 5s
-- statement_timeout: 120s

BEGIN;

ALTER TABLE iam_role_permission
    DROP CONSTRAINT IF EXISTS fk_iam_role_permission_permission;

-- 1. Partial-migration guard: when a code has both a legacy-id row and a
--    canonical-id row, move grants onto the canonical row and delete the
--    duplicate legacy row so the code stays unique.
UPDATE iam_role_permission AS grant_row
SET permission_id = canonical.id
FROM iam_permission AS legacy
JOIN iam_permission AS canonical
  ON canonical.code = legacy.code
 AND canonical.id = 'iam-permission-' || regexp_replace(legacy.code, '[^a-z0-9]', '-', 'g')
WHERE grant_row.permission_id = legacy.id
  AND legacy.id <> canonical.id;

DELETE FROM iam_permission AS legacy
USING iam_permission AS canonical
WHERE canonical.code = legacy.code
  AND canonical.id = 'iam-permission-' || regexp_replace(legacy.code, '[^a-z0-9]', '-', 'g')
  AND legacy.id <> canonical.id;

-- 2. Re-point every remaining grant at the canonical id of its permission.
UPDATE iam_role_permission AS grant_row
SET permission_id = 'iam-permission-' || regexp_replace(permission.code, '[^a-z0-9]', '-', 'g')
FROM iam_permission AS permission
WHERE grant_row.permission_id = permission.id
  AND permission.id <> 'iam-permission-' || regexp_replace(permission.code, '[^a-z0-9]', '-', 'g');

-- 3. Canonicalize the permission primary keys themselves.
UPDATE iam_permission AS permission
SET id = 'iam-permission-' || regexp_replace(permission.code, '[^a-z0-9]', '-', 'g')
WHERE permission.id <> 'iam-permission-' || regexp_replace(permission.code, '[^a-z0-9]', '-', 'g');

ALTER TABLE iam_role_permission
    ADD CONSTRAINT fk_iam_role_permission_permission
    FOREIGN KEY (permission_id) REFERENCES iam_permission(id) ON DELETE RESTRICT;

COMMIT;
