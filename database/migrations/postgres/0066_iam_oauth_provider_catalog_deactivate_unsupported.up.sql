-- sdkwork:migration
-- id: 0066_iam_oauth_provider_catalog_deactivate_unsupported
-- engine: postgres
-- module: sdkwork-iam
-- purpose: The seeded provider catalog advertised Instagram, Snapchat, and
--   Xiaomi with no authorization, token, or userinfo endpoints, so selecting
--   them in the login selector could only fail. The builtin catalog no longer
--   lists them; this migration deactivates the rows older deployments already
--   seeded so the selector stops offering an unusable provider. No rows are
--   deleted, and the rows can be reactivated once a transport is implemented.
-- reversible: true
-- rollback: down-migration (sets status back to active for the same rows)
-- transactional: true
-- lock: row-level on iam_oauth_provider_catalog (three named rows)
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; only status changes for the three named provider rows

BEGIN;

UPDATE iam_oauth_provider_catalog
SET status = 'inactive',
    updated_at = CURRENT_TIMESTAMP
WHERE owner_tenant_id = '0'
  AND provider_code IN ('instagram', 'snapchat', 'xiaomi')
  AND status = 'active';

COMMIT;
