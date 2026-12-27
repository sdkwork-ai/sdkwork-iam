//! OAuth admin handlers for backend-api (`iam.oauth.*` operations).

use std::collections::HashMap;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post},
    Json, Router,
};
use chrono::Utc;
use sdkwork_web_core::WebRequestContext;
use serde_json::{json, Value};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::backend_audit::{
    directory_create_with_audit, execute_conditional_mutation_with_audit,
    record_backend_mutation_audit_tx,
};
use crate::backend_sql::{
    internal_handler_error, list_page_params_or_error, list_search_pattern, list_search_sql_clause,
    list_tenant_rows, list_tenant_rows_in_organization, page_json_from_rows,
    patch_tenant_row_in_organization_tx, patch_tenant_row_tx, read_i32_field, read_string_field,
    retrieve_tenant_row, retrieve_tenant_row_in_organization, row_to_json_with_aliases, PatchValue,
    LIST_TOTAL_COLUMN,
};
use crate::handlers::{
    appbase_error, appbase_ok, organization_id_from_context, postgres_pool_or_error,
    resolved_organization_scope_from_context, tenant_id_from_context, BackendIamState,
};

struct TenantResourceSpec {
    columns: &'static [&'static str],
    create_error: &'static str,
    id_aliases: &'static [(&'static str, &'static str)],
    list_error: &'static str,
    list_order: &'static str,
    list_select: &'static str,
    retrieve_error: &'static str,
    table: &'static str,
}

const INTEGRATIONS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_integration",
    list_select: "id, tenant_id, organization_id, app_id, environment, deployment_mode, provider_code, provider_catalog_id, integration_code, display_name, protocol_family, status, enabled, health_status, created_at, updated_at",
    list_order: "display_name, id",
    list_error: "iam_oauth_integrations_list_failed",
    create_error: "iam_oauth_integrations_create_failed",
    retrieve_error: "iam_oauth_integration_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "organization_id",
        "app_id",
        "environment",
        "deployment_mode",
        "provider_code",
        "provider_catalog_id",
        "integration_code",
        "display_name",
        "protocol_family",
        "status",
        "enabled",
        "health_status",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("integrationId", "id")],
};

const CLIENTS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_client",
    list_select: "id, tenant_id, integration_id, provider_code, client_code, display_name, provider_client_id, provider_app_id, provider_tenant_id, provider_account_id, secret_config_status, status, enabled, created_at, updated_at",
    list_order: "display_name, id",
    list_error: "iam_oauth_clients_list_failed",
    create_error: "iam_oauth_clients_create_failed",
    retrieve_error: "iam_oauth_clients_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "provider_code",
        "client_code",
        "display_name",
        "provider_client_id",
        "provider_app_id",
        "provider_tenant_id",
        "provider_account_id",
        "secret_config_status",
        "status",
        "enabled",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("oauthClientId", "id")],
};

const SECRETS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_secret",
    list_select: "id, tenant_id, secret_owner_kind, secret_owner_id, oauth_client_id, secret_kind, status, active_from, active_until, created_at, updated_at",
    list_order: "created_at DESC, id",
    list_error: "iam_oauth_secrets_list_failed",
    create_error: "iam_oauth_secrets_create_failed",
    retrieve_error: "iam_oauth_secrets_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "secret_owner_kind",
        "secret_owner_id",
        "oauth_client_id",
        "secret_kind",
        "status",
        "active_from",
        "active_until",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("secretId", "id")],
};

const SURFACES: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_surface",
    list_select: "id, tenant_id, integration_id, oauth_client_id, surface_kind, surface_code, display_name, redirect_uri, callback_path, web_domain, mini_program_app_id, mini_program_original_id, mini_program_environment, mini_program_release_channel, status, enabled, created_at, updated_at",
    list_order: "display_name, id",
    list_error: "iam_oauth_surfaces_list_failed",
    create_error: "iam_oauth_surfaces_create_failed",
    retrieve_error: "iam_oauth_surfaces_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "oauth_client_id",
        "surface_kind",
        "surface_code",
        "display_name",
        "redirect_uri",
        "callback_path",
        "web_domain",
        "mini_program_app_id",
        "mini_program_original_id",
        "mini_program_environment",
        "mini_program_release_channel",
        "status",
        "enabled",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("surfaceId", "id")],
};

const FLOW_CONFIGS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_flow_config",
    list_select: "id, tenant_id, integration_id, oauth_client_id, flow_kind, flow_purpose, status, enabled, created_at, updated_at",
    list_order: "flow_kind, id",
    list_error: "iam_oauth_flow_configs_list_failed",
    create_error: "iam_oauth_flow_configs_create_failed",
    retrieve_error: "iam_oauth_flow_configs_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "oauth_client_id",
        "flow_kind",
        "flow_purpose",
        "status",
        "enabled",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("flowConfigId", "id")],
};

const SCOPE_PROFILES: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_scope_profile",
    list_select: "id, tenant_id, integration_id, provider_code, scope_profile_code, display_name, status, created_at, updated_at",
    list_order: "display_name, id",
    list_error: "iam_oauth_scope_profiles_list_failed",
    create_error: "iam_oauth_scope_profiles_create_failed",
    retrieve_error: "iam_oauth_scope_profiles_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "provider_code",
        "scope_profile_code",
        "display_name",
        "status",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("scopeProfileId", "id")],
};

const CLAIM_MAPPINGS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_claim_mapping",
    list_select: "id, tenant_id, integration_id, provider_code, external_claim, target_kind, target_field, status, created_at, updated_at",
    list_order: "external_claim, id",
    list_error: "iam_oauth_claim_mappings_list_failed",
    create_error: "iam_oauth_claim_mappings_create_failed",
    retrieve_error: "iam_oauth_claim_mappings_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "provider_code",
        "external_claim",
        "target_kind",
        "target_field",
        "status",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("mappingId", "id")],
};

const OAUTH_POLICIES: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_policy",
    list_select:
        "id, tenant_id, integration_id, policy_code, display_name, status, created_at, updated_at",
    list_order: "display_name, id",
    list_error: "iam_oauth_policies_list_failed",
    create_error: "iam_oauth_policies_create_failed",
    retrieve_error: "iam_oauth_policies_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "policy_code",
        "display_name",
        "status",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("policyId", "id")],
};

const TENANT_BINDINGS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_tenant_binding",
    list_select: "id, tenant_id, provider_code, integration_id, binding_kind, external_tenant_id, status, created_at, updated_at",
    list_order: "created_at DESC, id",
    list_error: "iam_oauth_tenant_bindings_list_failed",
    create_error: "iam_oauth_tenant_bindings_create_failed",
    retrieve_error: "iam_oauth_tenant_bindings_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "provider_code",
        "integration_id",
        "binding_kind",
        "external_tenant_id",
        "status",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("bindingId", "id")],
};

const OPERATOR_PLATFORMS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_operator_platform",
    list_select: "id, tenant_id, integration_id, provider_code, platform_code, display_name, authorization_status, status, enabled, created_at, updated_at",
    list_order: "display_name, id",
    list_error: "iam_oauth_operator_platforms_list_failed",
    create_error: "iam_oauth_operator_platforms_create_failed",
    retrieve_error: "iam_oauth_operator_platforms_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "provider_code",
        "platform_code",
        "display_name",
        "authorization_status",
        "status",
        "enabled",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("operatorPlatformId", "id")],
};

const RESOURCE_ACCOUNTS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_resource_account",
    // `organization_id`, `access_mode`, and `maintainer_user_id` are part of the
    // admin projection: the list groups accounts per organization and shows who
    // maintains each channel, and a caller-maintained (self-service) channel is
    // listed like any other and labelled from these fields instead of being
    // inferred. The owner display labels are attached by the list enrichment.
    list_select: "id, tenant_id, organization_id, integration_id, oauth_client_id, provider_code, resource_account_code, resource_account_kind, access_mode, maintainer_user_id, display_name, provider_account_id, provider_account_type, provider_account_original_id, provider_union_scope_id, verification_status, authorization_status, domain_verify_status, webhook_verify_status, last_verified_at, provider_config_json, qr_default_enabled, status, enabled, created_at, updated_at",
    list_order: "display_name, id",
    list_error: "iam_oauth_resource_accounts_list_failed",
    create_error: "iam_oauth_resource_accounts_create_failed",
    retrieve_error: "iam_oauth_resource_accounts_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "organization_id",
        "integration_id",
        "oauth_client_id",
        "provider_code",
        "resource_account_code",
        "resource_account_kind",
        "access_mode",
        "maintainer_user_id",
        "display_name",
        "provider_account_id",
        "provider_account_type",
        "provider_account_original_id",
        "provider_union_scope_id",
        "verification_status",
        "authorization_status",
        "domain_verify_status",
        "webhook_verify_status",
        "last_verified_at",
        "qr_default_enabled",
        "provider_config_json",
        "status",
        "enabled",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("resourceAccountId", "id")],
};

const RESOURCE_AUTHORIZATIONS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_resource_authorization",
    list_select: "id, tenant_id, integration_id, resource_account_id, provider_code, authorization_mode, status, created_at, updated_at",
    list_order: "created_at DESC, id",
    list_error: "iam_oauth_resource_authorizations_list_failed",
    create_error: "iam_oauth_resource_authorizations_create_failed",
    retrieve_error: "iam_oauth_resource_authorizations_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "resource_account_id",
        "provider_code",
        "authorization_mode",
        "status",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("authorizationId", "id")],
};

const WEBHOOK_CONFIGS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_webhook_config",
    list_select: "id, tenant_id, integration_id, resource_account_id, provider_code, webhook_code, webhook_kind, callback_url, display_name, status, enabled, created_at, updated_at",
    list_order: "display_name, id",
    list_error: "iam_oauth_webhook_configs_list_failed",
    create_error: "iam_oauth_webhook_configs_create_failed",
    retrieve_error: "iam_oauth_webhook_configs_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "resource_account_id",
        "provider_code",
        "webhook_code",
        "webhook_kind",
        "callback_url",
        "display_name",
        "status",
        "enabled",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("webhookConfigId", "id")],
};

const CALLBACK_EVENTS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_callback_event",
    list_select: "id, tenant_id, provider_code, integration_id, flow_kind, outcome, created_at",
    list_order: "created_at DESC, id",
    list_error: "iam_oauth_callback_events_list_failed",
    create_error: "iam_oauth_callback_events_create_failed",
    retrieve_error: "iam_oauth_callback_events_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "provider_code",
        "integration_id",
        "flow_kind",
        "outcome",
        "created_at",
    ],
    id_aliases: &[],
};

const OPERATIONAL_RESOURCES: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_operational_resource",
    list_select: "id, tenant_id, integration_id, provider_code, resource_code, resource_kind, display_name, publish_status, status, created_at, updated_at",
    list_order: "display_name, id",
    list_error: "iam_oauth_operational_resources_list_failed",
    create_error: "iam_oauth_operational_resources_create_failed",
    retrieve_error: "iam_oauth_operational_resources_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "integration_id",
        "provider_code",
        "resource_code",
        "resource_kind",
        "display_name",
        "publish_status",
        "status",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("resourceId", "id")],
};

const ACCOUNT_LINKS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_account_link",
    list_select: "id, tenant_id, user_id, provider_code, integration_id, link_source, status, linked_at, created_at, updated_at",
    list_order: "linked_at DESC, id",
    list_error: "iam_oauth_account_links_list_failed",
    create_error: "iam_oauth_account_links_create_failed",
    retrieve_error: "iam_oauth_account_links_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "user_id",
        "provider_code",
        "integration_id",
        "link_source",
        "status",
        "linked_at",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("accountLinkId", "id")],
};

const GRANTS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_grant",
    list_select: "id, tenant_id, provider_code, integration_id, grant_owner_kind, flow_kind, status, issued_at, created_at, updated_at",
    list_order: "created_at DESC, id",
    list_error: "iam_oauth_grants_list_failed",
    create_error: "iam_oauth_grants_create_failed",
    retrieve_error: "iam_oauth_grants_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "provider_code",
        "integration_id",
        "grant_owner_kind",
        "flow_kind",
        "status",
        "issued_at",
        "created_at",
        "updated_at",
    ],
    id_aliases: &[("grantId", "id")],
};

const DIAGNOSTIC_RUNS: TenantResourceSpec = TenantResourceSpec {
    table: "iam_oauth_diagnostic_run",
    list_select: "id, tenant_id, provider_code, integration_id, run_kind, status, result_code, result_summary, created_at",
    list_order: "created_at DESC, id",
    list_error: "iam_oauth_diagnostic_runs_list_failed",
    create_error: "iam_oauth_diagnostic_runs_create_failed",
    retrieve_error: "iam_oauth_diagnostic_runs_retrieve_failed",
    columns: &[
        "id",
        "tenant_id",
        "provider_code",
        "integration_id",
        "run_kind",
        "status",
        "result_code",
        "result_summary",
        "created_at",
    ],
    id_aliases: &[("diagnosticRunId", "id")],
};

pub fn apply_oauth_routes(router: Router<BackendIamState>) -> Router<BackendIamState> {
    router
        .route(
            "/backend/v3/api/iam/oauth/provider_catalog",
            get(list_provider_catalog).post(create_provider_catalog),
        )
        .route(
            "/backend/v3/api/iam/oauth/provider_catalog/{providerCatalogId}",
            get(retrieve_provider_catalog).patch(update_provider_catalog),
        )
        .route(
            "/backend/v3/api/iam/oauth/integrations",
            get(list_integrations).post(create_integration),
        )
        .route(
            "/backend/v3/api/iam/oauth/integrations/{integrationId}",
            get(retrieve_integration)
                .patch(update_integration)
                .delete(delete_integration),
        )
        .route(
            "/backend/v3/api/iam/oauth/clients",
            get(list_clients).post(create_client),
        )
        .route(
            "/backend/v3/api/iam/oauth/clients/{oauthClientId}",
            get(retrieve_client)
                .patch(update_client)
                .delete(delete_client),
        )
        .route(
            "/backend/v3/api/iam/oauth/secrets",
            get(list_secrets).post(create_secret),
        )
        .route(
            "/backend/v3/api/iam/oauth/secrets/{secretId}",
            delete(delete_secret),
        )
        .route(
            "/backend/v3/api/iam/oauth/surfaces",
            get(list_surfaces).post(create_surface),
        )
        .route(
            "/backend/v3/api/iam/oauth/surfaces/{surfaceId}",
            patch(update_surface).delete(delete_surface),
        )
        .route(
            "/backend/v3/api/iam/oauth/flow_configs",
            get(list_flow_configs).post(create_flow_config),
        )
        .route(
            "/backend/v3/api/iam/oauth/flow_configs/{flowConfigId}",
            patch(update_flow_config),
        )
        .route(
            "/backend/v3/api/iam/oauth/scope_profiles",
            get(list_scope_profiles).post(create_scope_profile),
        )
        .route(
            "/backend/v3/api/iam/oauth/scope_profiles/{scopeProfileId}",
            patch(update_scope_profile),
        )
        .route(
            "/backend/v3/api/iam/oauth/claim_mappings",
            get(list_claim_mappings).post(create_claim_mapping),
        )
        .route(
            "/backend/v3/api/iam/oauth/claim_mappings/{mappingId}",
            patch(update_claim_mapping),
        )
        .route(
            "/backend/v3/api/iam/oauth/policies",
            get(list_oauth_policies).post(create_oauth_policy),
        )
        .route(
            "/backend/v3/api/iam/oauth/policies/{policyId}",
            patch(update_oauth_policy),
        )
        .route(
            "/backend/v3/api/iam/oauth/tenant_bindings",
            get(list_tenant_bindings).post(create_tenant_binding),
        )
        .route(
            "/backend/v3/api/iam/oauth/tenant_bindings/{bindingId}",
            patch(update_tenant_binding),
        )
        .route(
            "/backend/v3/api/iam/oauth/operator_platforms",
            get(list_operator_platforms).post(create_operator_platform),
        )
        .route(
            "/backend/v3/api/iam/oauth/operator_platforms/{operatorPlatformId}",
            patch(update_operator_platform),
        )
        .route(
            "/backend/v3/api/iam/oauth/operator_platforms/{operatorPlatformId}/pre_authorizations",
            post(create_pre_authorization),
        )
        .route(
            "/backend/v3/api/iam/oauth/operator_platforms/{operatorPlatformId}/component_credentials",
            post(create_operator_platform_component_credentials),
        )
        .route(
            "/backend/v3/api/iam/oauth/operator_platforms/{operatorPlatformId}/connectivity_checks",
            post(create_operator_platform_connectivity_check),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts",
            get(list_resource_accounts).post(create_resource_account),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}",
            patch(update_resource_account).delete(delete_resource_account),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/custom_menus",
            get(retrieve_resource_account_custom_menu).patch(update_resource_account_custom_menu),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/custom_menus/publish",
            post(publish_resource_account_custom_menu),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/custom_menus/sync",
            post(sync_resource_account_custom_menu),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/custom_menus/rollback",
            post(rollback_resource_account_custom_menu),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/verifications",
            post(create_resource_account_verification),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/follow_qr_codes",
            post(create_resource_account_follow_qr_code),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/mini_program_login_checks",
            post(create_mini_program_login_check),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/authorization_refreshes",
            post(create_authorization_refresh),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_authorizations",
            get(list_resource_authorizations).post(create_resource_authorization),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_authorizations/{authorizationId}",
            patch(update_resource_authorization),
        )
        .route(
            "/backend/v3/api/iam/oauth/resource_authorizations/{authorizationId}/capability_invocations",
            post(create_resource_authorization_capability_invocation),
        )
        .route(
            "/backend/v3/api/iam/oauth/webhook_configs",
            get(list_webhook_configs).post(create_webhook_config),
        )
        .route(
            "/backend/v3/api/iam/oauth/webhook_configs/{webhookConfigId}",
            patch(update_webhook_config).delete(delete_webhook_config),
        )
        .route(
            "/backend/v3/api/iam/oauth/webhook_configs/{webhookConfigId}/verifications",
            post(create_webhook_verification),
        )
        .route(
            "/backend/v3/api/iam/oauth/operational_resources",
            get(list_operational_resources).post(create_operational_resource),
        )
        .route(
            "/backend/v3/api/iam/oauth/operational_resources/{resourceId}",
            patch(update_operational_resource).delete(delete_operational_resource),
        )
        .route(
            "/backend/v3/api/iam/oauth/operational_resources/{resourceId}/publishes",
            post(create_operational_resource_publish),
        )
        .route(
            "/backend/v3/api/iam/oauth/account_links",
            get(list_account_links),
        )
        .route(
            "/backend/v3/api/iam/oauth/account_links/{accountLinkId}",
            patch(update_account_link),
        )
        .route(
            "/backend/v3/api/iam/oauth/grants",
            get(list_grants),
        )
        .route(
            "/backend/v3/api/iam/oauth/grants/{grantId}",
            delete(delete_grant),
        )
        .route(
            "/backend/v3/api/iam/oauth/callback_events",
            get(list_callback_events),
        )
        .route(
            "/backend/v3/api/iam/oauth/diagnostic_runs",
            get(list_diagnostic_runs).post(create_diagnostic_run),
        )
        .route(
            "/backend/v3/api/iam/oauth/diagnostic_runs/{diagnosticRunId}",
            get(retrieve_diagnostic_run),
        )
        .route(
            "/backend/v3/api/iam/oauth/scan_login_settings",
            get(retrieve_scan_login_settings).patch(update_scan_login_settings),
        )
        .route(
            "/backend/v3/api/iam/oauth/login_follow_qr",
            get(retrieve_login_follow_qr_settings).patch(update_login_follow_qr_settings),
        )
        .route(
            "/backend/v3/api/iam/oauth/scan_login_previews",
            post(create_scan_login_preview),
        )
}

include!("oauth_handlers.impl.rs");
