-- sdkwork:migration
-- id: 0059_iam_role_principal_integrity
-- engine: postgres
-- module: sdkwork-iam
-- reversible: true
-- rollback: down-migration
-- transactional: true
-- lock: table
-- lock_timeout: 5s
-- statement_timeout: 120s
-- contract_version: 1.1.0
-- rewrite_expectation: none; trigger, function, and constraint DDL only
-- replication_impact: WAL records the removed integrity objects
-- backfill_plan: none
-- observability: migration history records duration and rollback outcome
-- cancellation_point: any failure rolls back the complete transaction
-- recovery_command: reapply 0059 after correcting the failing object

BEGIN;

DROP TRIGGER IF EXISTS trg_iam_role_binding_principal_integrity ON iam_role_binding;
DROP TRIGGER IF EXISTS trg_iam_user_role_binding_lifecycle ON iam_user;
DROP TRIGGER IF EXISTS trg_iam_group_role_binding_lifecycle ON iam_group;
DROP TRIGGER IF EXISTS trg_iam_service_account_role_binding_lifecycle ON iam_service_account;
DROP TRIGGER IF EXISTS trg_iam_membership_role_binding_lifecycle ON iam_organization_membership;
DROP TRIGGER IF EXISTS trg_iam_organization_role_binding_lifecycle ON iam_organization;
DROP TRIGGER IF EXISTS trg_iam_department_role_binding_lifecycle ON iam_department;
DROP TRIGGER IF EXISTS trg_iam_group_member_authz_epoch ON iam_group_member;
DROP TRIGGER IF EXISTS trg_iam_group_metadata_authz_epoch ON iam_group;
DROP FUNCTION IF EXISTS sdkwork_iam_enforce_role_binding_principal_reference();
DROP FUNCTION IF EXISTS sdkwork_iam_revoke_membership_role_bindings();
DROP FUNCTION IF EXISTS sdkwork_iam_revoke_scope_role_bindings();
DROP FUNCTION IF EXISTS sdkwork_iam_revoke_department_role_bindings(TEXT, TEXT);
DROP FUNCTION IF EXISTS sdkwork_iam_revoke_organization_role_bindings(TEXT, TEXT);
DROP FUNCTION IF EXISTS sdkwork_iam_revoke_direct_principal_role_bindings();
DROP FUNCTION IF EXISTS sdkwork_iam_revoke_user_role_bindings();
DROP FUNCTION IF EXISTS sdkwork_iam_revoke_principal_role_bindings(TEXT, TEXT, TEXT, TEXT);
DROP FUNCTION IF EXISTS sdkwork_iam_role_binding_principal_reference_valid(
    TEXT, TEXT, TEXT, TEXT, TEXT, TEXT, TEXT
);

ALTER TABLE iam_role_exclusion
    DROP CONSTRAINT IF EXISTS fk_iam_role_exclusion_excludes_role,
    DROP CONSTRAINT IF EXISTS fk_iam_role_exclusion_role;

COMMIT;
