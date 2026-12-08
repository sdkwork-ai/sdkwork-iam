-- sdkwork:migration
-- id: 0067_iam_enterprise_certification_organization_default
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Restore the pre-migration shape by dropping the three
--   organization_id defaults. Defaults hold no stored data, so this reversal
--   loses nothing; it exists only for a bounded rollback of the forward
--   migration.
-- reversible: false
-- rollback: forward-fix
-- transactional: true
-- lock: access-exclusive metadata-only ALTER COLUMN on three tables
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none

BEGIN;

ALTER TABLE iam_enterprise_certification
    ALTER COLUMN organization_id DROP DEFAULT;

ALTER TABLE iam_organization_representative
    ALTER COLUMN organization_id DROP DEFAULT;

ALTER TABLE iam_enterprise_certification_evidence
    ALTER COLUMN organization_id DROP DEFAULT;

COMMIT;
