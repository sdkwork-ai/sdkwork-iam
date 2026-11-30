-- sdkwork:migration
-- id: 0005_installation_application_type
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Revert the product-semantic application_type column added to
--   iam_application_installation.
-- reversible: true
-- rollback: down-migration
-- transactional: true
-- lock: lightweight
-- lock_timeout: 2s
-- statement_timeout: 30s

BEGIN;

ALTER TABLE iam_application_installation DROP COLUMN IF EXISTS application_type;

COMMIT;
