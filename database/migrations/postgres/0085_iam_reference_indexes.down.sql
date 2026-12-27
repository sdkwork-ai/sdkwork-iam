-- sdkwork:migration
-- id: 0085_iam_reference_indexes
-- engine: postgres
-- module: iam
-- purpose: Revert the reference/tenant supporting indexes.
-- reversible: true
-- rollback: down-migration
-- transactional: false
-- lock: share-update-exclusive (DROP INDEX CONCURRENTLY does not block reads/writes)
-- lock_timeout: 5s
-- statement_timeout: 60min

SET lock_timeout = '5s';
SET statement_timeout = '60min';

DROP INDEX CONCURRENTLY IF EXISTS idx_iam_mfa_factor_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_role_permission_permission_id;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_client_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_scope_profile_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_claim_mapping_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_policy_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_tenant_binding_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_resource_authorization_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_webhook_config_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_authorization_state_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_grant_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_diagnostic_run_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_service_account_credential_service_account_id;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_service_account_credential_tenant_application_id;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_provider_credential_provider_account_id;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_application_installation_credential_installati_6dc79755;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_oauth_channel_callback_event_tenant_scope;
DROP INDEX CONCURRENTLY IF EXISTS idx_iam_application_enterprise_order_event_order_id;
