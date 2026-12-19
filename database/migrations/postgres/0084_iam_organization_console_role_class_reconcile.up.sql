-- sdkwork:migration
-- id: 0084_iam_organization_console_role_class_reconcile
-- engine: postgres
-- module: sdkwork-iam
-- purpose: The organization enterprise console role is a platform-defined
--   system role definition (organization_id = 0, standard = 1) created at
--   runtime. Older inserts omitted role_class, so the default tenant_custom
--   class excluded it from the strict organization-global system-role
--   fallback and organization owners lost the CONSOLE_GRANTS. Reconcile the
--   existing row to platform_standard; the runtime upsert now writes and
--   reconciles this class on every sync.
-- reversible: false
-- rollback: forward-fix (tenant_custom is the defective classification; the
--   system role definition must remain platform_standard)
-- transactional: true
-- lock: updates only the fixed organization enterprise console role
--   definitions identified by code, organization_id and standard
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: update existing iam_role rows for code =
--   'org_enterprise_console_admin' at organization_id = '0' with standard = 1
--   and the omitted role_class default.

BEGIN;

UPDATE iam_role
SET role_class = 'platform_standard',
    updated_at = CURRENT_TIMESTAMP
WHERE code = 'org_enterprise_console_admin'
  AND organization_id = '0'
  AND standard = 1
  AND role_class = 'tenant_custom';

COMMIT;
