-- sdkwork:migration
-- id: 0085_iam_reference_indexes
-- engine: postgres
-- module: iam
-- purpose: Add leading supporting indexes for reference/foreign-key columns
--   and tenant-leading indexes for tenant-scoped tables without one
--   (DATABASE_SPEC.md sections 10.1 and 10.2, DB180).
-- reversible: true
-- rollback: down-migration
-- transactional: false
-- lock: share-update-exclusive (concurrent builds; does not block reads/writes)
-- lock_timeout: 5s
-- statement_timeout: 60min
--
-- Run each statement outside a transaction (CREATE INDEX CONCURRENTLY is
-- rejected inside one). An interrupted build may leave an invalid index; drop
-- that exact invalid index and rerun.

SET lock_timeout = '5s';
SET statement_timeout = '60min';

CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_mfa_factor_tenant_scope
    ON iam_mfa_factor (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_role_permission_permission_id
    ON iam_role_permission (permission_id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_client_tenant_scope
    ON iam_oauth_client (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_scope_profile_tenant_scope
    ON iam_oauth_scope_profile (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_claim_mapping_tenant_scope
    ON iam_oauth_claim_mapping (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_policy_tenant_scope
    ON iam_oauth_policy (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_tenant_binding_tenant_scope
    ON iam_oauth_tenant_binding (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_resource_authorization_tenant_scope
    ON iam_oauth_resource_authorization (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_webhook_config_tenant_scope
    ON iam_oauth_webhook_config (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_authorization_state_tenant_scope
    ON iam_oauth_authorization_state (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_grant_tenant_scope
    ON iam_oauth_grant (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_diagnostic_run_tenant_scope
    ON iam_oauth_diagnostic_run (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_service_account_credential_service_account_id
    ON iam_service_account_credential (service_account_id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_service_account_credential_tenant_application_id
    ON iam_service_account_credential (tenant_application_id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_provider_credential_provider_account_id
    ON iam_provider_credential (provider_account_id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_application_installation_credential_installati_6dc79755
    ON iam_application_installation_credential (installation_environment_id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_oauth_channel_callback_event_tenant_scope
    ON iam_oauth_channel_callback_event (tenant_id, id);
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_iam_application_enterprise_order_event_order_id
    ON iam_application_enterprise_order_event (order_id);
