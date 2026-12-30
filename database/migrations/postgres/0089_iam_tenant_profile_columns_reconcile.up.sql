-- sdkwork:migration
-- id: 0089_iam_tenant_profile_columns_reconcile
-- engine: postgres
-- module: iam
-- purpose: Restore the operator-managed tenant profile columns on databases
--   whose consolidated baseline recorded 0028_iam_tenant_profile as applied
--   without folding its DDL into the baseline. Fresh installs and upgraded
--   databases must both expose logo_resource_snapshot, industry_category,
--   description, contact_phone, contact_email, and address on iam_tenant.
-- reversible: false
-- rollback: forward-fix (dropping the columns would discard operator-entered
--   tenant profile data; the pre-column shape is not restored losslessly, so
--   this migration is irreversible per DATABASE_FRAMEWORK_SPEC.md section 7.1)
-- transactional: true
-- lock: lightweight
-- lock_timeout: 2s
-- statement_timeout: 30s

BEGIN;

ALTER TABLE iam_tenant
  ADD COLUMN IF NOT EXISTS logo_resource_snapshot TEXT,
  ADD COLUMN IF NOT EXISTS industry_category TEXT,
  ADD COLUMN IF NOT EXISTS description TEXT,
  ADD COLUMN IF NOT EXISTS contact_phone TEXT,
  ADD COLUMN IF NOT EXISTS contact_email TEXT,
  ADD COLUMN IF NOT EXISTS address TEXT;

COMMIT;
