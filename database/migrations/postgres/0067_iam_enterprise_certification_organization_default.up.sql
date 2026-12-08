-- sdkwork:migration
-- id: 0067_iam_enterprise_certification_organization_default
-- engine: postgres
-- module: sdkwork-iam
-- purpose: DATABASE_SPEC DB089 requires every `organization_id` column to be
--   `NOT NULL DEFAULT '0'`, so a tenant-scope predicate may omit the column and
--   a tenant-wide row is explicit. The enterprise certification tables created
--   by 0063 declared the column without a default; the baseline now declares
--   it, and this migration aligns databases initialized before that fix.
-- reversible: true
-- rollback: down-migration (drops the three defaults again; no data changes)
-- transactional: true
-- lock: access-exclusive metadata-only ALTER COLUMN on three tables
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; DEFAULT applies to future inserts only, and existing
--   rows keep the organization they already reference

BEGIN;

ALTER TABLE iam_enterprise_certification
    ALTER COLUMN organization_id SET DEFAULT '0';

ALTER TABLE iam_organization_representative
    ALTER COLUMN organization_id SET DEFAULT '0';

ALTER TABLE iam_enterprise_certification_evidence
    ALTER COLUMN organization_id SET DEFAULT '0';

COMMIT;
