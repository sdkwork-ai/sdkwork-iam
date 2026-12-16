-- sdkwork:migration
-- id: 0080_iam_permission_group_epoch_guards
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Close the authorization-epoch gaps introduced with the permission
--   group catalog (0079). Session permission snapshots are derived from the
--   current catalog; a group lifecycle change or an installation group-link
--   change must invalidate them without waiting for a TTL.
--
--   * `iam_permission` already bumps `iam_authz_epoch` on every insert/update/
--     delete, so adding or removing membership through `iam_permission.group_code`
--     advances the epoch. `iam_permission_group` status/kind/replacement changes
--     did not: this migration adds a statement-level trigger for that catalog.
--   * An installation's `access_permission_groups_json` is the deploy
--     application's live group association. Changing it changes the effective
--     access set used by token issuance and must advance the same epoch, but
--     unrelated installation updates (display name, runtime config) should not.
--     The row-level trigger compares only that column.
--   * Translation rows are display data and deliberately do not advance the
--     authorization epoch.
-- reversible: false
-- rollback: forward-fix (dropping these triggers would silently restore stale
--   permission snapshots after catalog/group-link changes; the fix-forward
--   replacement is a later CREATE OR REPLACE trigger that keeps the same
--   invalidation contract)
-- transactional: true
-- lock: access-exclusive metadata-only CREATE OR REPLACE FUNCTION / CREATE TRIGGER
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; existing rows are evaluated on the next catalog or
--   installation group write

BEGIN;

DROP TRIGGER IF EXISTS trg_iam_permission_group_authz_epoch ON iam_permission_group;
CREATE TRIGGER trg_iam_permission_group_authz_epoch
  AFTER INSERT OR UPDATE OR DELETE ON iam_permission_group
  FOR EACH STATEMENT EXECUTE FUNCTION iam_bump_authz_epoch();

CREATE OR REPLACE FUNCTION iam_bump_authz_epoch_on_installation_access_groups()
RETURNS trigger AS $$
BEGIN
  IF OLD.access_permission_groups_json IS DISTINCT FROM NEW.access_permission_groups_json THEN
    UPDATE iam_authz_epoch
       SET epoch = epoch + 1,
           updated_at = CURRENT_TIMESTAMP
     WHERE id = 1;
  END IF;
  RETURN NULL;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_iam_installation_access_groups_authz_epoch
  ON iam_application_installation;
CREATE TRIGGER trg_iam_installation_access_groups_authz_epoch
  AFTER UPDATE OF access_permission_groups_json ON iam_application_installation
  FOR EACH ROW EXECUTE FUNCTION iam_bump_authz_epoch_on_installation_access_groups();

COMMIT;
