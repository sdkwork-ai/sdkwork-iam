-- sdkwork:migration
-- id: 0060_iam_permission_id_canonicalization
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Restores the historical `iam-permission-iam-tenant-applications-*`
--   ids for the installation permission family that 0047 renamed, re-pointing
--   grants first so the referencing constraint is never violated.
-- reversible: true
-- rollback: forward-fix
-- transactional: true
-- lock: exclusive
-- lock_timeout: 5s
-- statement_timeout: 120s

BEGIN;

ALTER TABLE iam_role_permission
    DROP CONSTRAINT IF EXISTS fk_iam_role_permission_permission;

UPDATE iam_permission
SET id = replace(id, 'iam-permission-iam-installations-', 'iam-permission-iam-tenant-applications-')
WHERE code LIKE 'iam.installations.%'
  AND id = 'iam-permission-' || regexp_replace(code, '[^a-z0-9]', '-', 'g');

UPDATE iam_role_permission AS grant_row
SET permission_id = permission.id
FROM iam_permission AS permission
WHERE permission.code LIKE 'iam.installations.%'
  AND grant_row.permission_id = 'iam-permission-' || regexp_replace(permission.code, '[^a-z0-9]', '-', 'g');

ALTER TABLE iam_role_permission
    ADD CONSTRAINT fk_iam_role_permission_permission
    FOREIGN KEY (permission_id) REFERENCES iam_permission(id) ON DELETE RESTRICT;

COMMIT;
