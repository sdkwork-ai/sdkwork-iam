-- sdkwork:migration
-- id: 0066_iam_oauth_provider_catalog_deactivate_unsupported
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Re-activate the three provider rows the forward migration
--   deactivated. Only rows that are still inactive are touched, so a row an
--   operator re-enabled after the forward migration is left untouched.
-- reversible: false
-- rollback: forward-fix
-- transactional: true
-- lock: row-level on iam_oauth_provider_catalog (three named rows)
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; only status changes for the three named provider rows

BEGIN;

UPDATE iam_oauth_provider_catalog
SET status = 'active',
    updated_at = CURRENT_TIMESTAMP
WHERE owner_tenant_id = '0'
  AND provider_code IN ('instagram', 'snapchat', 'xiaomi')
  AND status = 'inactive';

COMMIT;
