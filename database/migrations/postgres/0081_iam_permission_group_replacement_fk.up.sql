-- sdkwork:migration
-- id: 0081_iam_permission_group_replacement_fk
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Enforce the permission-group deprecation replacement reference at
--   the database boundary. PERMISSION_GROUP_SPEC.md requires a deprecated group
--   to name an existing replacementGroup; until now only the Rust/JS validators
--   checked it, so a manual or future writer could leave a dangling replacement.
--
--   The constraint is DEFERRABLE INITIALLY DEFERRED so the catalog materializer
--   can insert a replacement group after its deprecation source inside one
--   transaction while still validating the final closed catalog at commit.
-- reversible: false
-- rollback: forward-fix (dropping the constraint would re-allow dangling
--   replacement references; a later CREATE/ALTER migration can replace it
--   without rewriting history)
-- transactional: true
-- lock: access-exclusive metadata-only ADD CONSTRAINT on a catalog table
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; existing deprecated groups were validated by the
--   materializer and the active workspace catalog has no replacement references
--   to repair here

BEGIN;

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'fk_iam_permission_group_replacement'
  ) THEN
    ALTER TABLE iam_permission_group
      ADD CONSTRAINT fk_iam_permission_group_replacement
        FOREIGN KEY (replacement_group)
        REFERENCES iam_permission_group (code)
        ON DELETE RESTRICT
        DEFERRABLE INITIALLY DEFERRED;
  END IF;
END $$;

COMMIT;
