-- sdkwork:migration
-- id: 0040_installation_deploy_link_and_provisioning_state
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Reverse the installation link and provisioning-state columns.
-- reversible: true
-- rollback: down-migration
-- transactional: true
-- lock: ACCESS EXCLUSIVE on iam_application_installation
-- lock_timeout: 2s
-- statement_timeout: 60s

BEGIN;

DROP INDEX IF EXISTS uk_iam_application_installation_provisioning_key;
DROP INDEX IF EXISTS uk_iam_application_installation_deploy;

ALTER TABLE iam_application_installation
    DROP CONSTRAINT IF EXISTS chk_iam_application_installation_provisioning_status;

ALTER TABLE iam_application_installation
    DROP COLUMN IF EXISTS provisioning_idempotency_key,
    DROP COLUMN IF EXISTS provisioning_status,
    DROP COLUMN IF EXISTS deploy_application_id;

COMMIT;
