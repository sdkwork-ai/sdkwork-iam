mod access_token_issue;
mod account_binding_policy;
mod active_enterprise_seat;
mod alipay_signature;
mod api_key_lookup;
mod app_manifest;
mod app_token_exchange;
mod apple_client_secret;
mod application_access_token;
mod application_enterprise_order;
mod application_enterprise_seat_admin;
mod application_registry;
mod application_scope;
mod authorization_policy;
mod authorization_scope;
mod deploy_app_audience;
mod dev_runtime;
mod email_delivery;
mod embedded_bootstrap;
mod ephemeral_rate_limit;
mod framework_events;
mod http_responses;
mod iam_audit;
mod iam_database_env;
mod iam_session;
mod installation_lifecycle;
mod installation_readiness;
mod installation_scope_cache;
mod messaging_verification;
mod oauth_application_login;
mod oauth_authorization_server;
mod oauth_integration_exchange;
mod oauth_login_local;
mod oauth_provider_callback;
mod oauth_provider_catalog;
mod oauth_redirect;
mod oauth_relying_party_registration;
mod oauth_token_lookup;
mod oidc_jwks;
mod production_runtime;
mod resolver;
mod runtime_auth_metadata;
mod service_account_credentials;
mod session_scope_cache;
mod signing_secrets;
mod super_admin_auth;
mod tenant_signing_key_store;
mod viewer_roles;
mod wechat_component;
mod wechat_component_api;
mod wechat_component_authorization;
mod wechat_component_authorizer;
mod wechat_component_callback;
mod wechat_component_capability;
mod wechat_component_grant;
mod wechat_component_message;
mod wechat_component_ticket;
mod wechat_component_ticket_pg;
mod wechat_component_token;
mod wechat_component_token_pg;
mod wechat_mp;

pub(crate) use sdkwork_utils_rust::is_blank;

use sdkwork_iam_context_service::IamAppContext;
use sdkwork_web_core::{
    HttpRouteManifest, SecurityPolicy, WebAuthLevel, WebDeploymentMode, WebEnvironment,
    WebRequestContext, WebRequestContextProfile, WebRequestPrincipal,
};

pub use access_token_issue::{
    issue_delegated_access_credential, issue_delegated_access_credential_for_environment,
    issue_standalone_bootstrap_access_credential, issued_access_credential_to_json,
    parse_access_credential_create_request, principal_has_permission,
    resolve_deployment_bootstrap_access_token, resolve_installation_for_access_credential,
    AccessCredentialCreateRequest, IssuedAccessCredential,
    IAM_ACCESS_CREDENTIALS_CREATE_PERMISSION,
};
pub use account_binding_policy::{
    account_binding_policy_to_json, contact_binding_allowed, decide_oauth_account_association,
    decide_oauth_phone_association, default_account_binding_policy, load_account_binding_policy,
    login_binding_channel_satisfied, merge_account_binding_policy, normalize_login_binding_channel,
    normalize_login_binding_policy, normalize_login_binding_rule,
    oauth_account_association_channel, oauth_account_association_enabled, oauth_binding_allowed,
    oauth_contact_binding_required, oauth_login_allowed, oauth_phone_association_enabled,
    oauth_phone_binding_required, parse_account_binding_policy, parse_login_binding_policy,
    required_login_binding_channels, save_account_binding_policy, AccountBindingPolicyDocument,
    AccountBindingPolicyOverrides, ContactBindingActionKind, ContactBindingPolicy,
    LoginBindingPolicy, LoginBindingRule, OauthAccountAssociationOutcome, OauthAssociationChannel,
    OauthBindingActionKind, OauthBindingPolicy, OauthLoginAccountAssociationPolicy,
    OauthLoginPhoneAssociationPolicy, OauthLoginPolicy, OauthPhoneAssociationOutcome,
    IAM_ACCOUNT_BINDING_POLICY_CODE,
};
pub use active_enterprise_seat::PostgresActiveEnterpriseSeatResolver;
pub use alipay_signature::{
    build_signed_request, canonical_sign_content, load_alipay_private_key,
    parse_oauth_token_response, sign_request, AlipayOAuthToken, ALIPAY_GATEWAY,
};
pub use api_key_lookup::{hash_api_key_secret, IamApiKeyLookupService};
pub use app_manifest::{
    load_manifest_from_app_root, load_manifest_from_path, manifest_runtime_bindings,
    manifest_to_ensure_command, manifest_to_ensure_commands, normalize_bootstrap_environment,
    resolve_manifest_runtime_app_bindings, validate_manifest_for_embedded_bootstrap,
    EmbeddedApplicationBootstrapOptions, EmbeddedApplicationRuntimeBinding, ManifestAppSection,
    ManifestBackendSection, ManifestReleaseNote, ManifestReleaseSection, SdkworkAppManifest,
};
pub use app_token_exchange::{
    ensure_actor_may_issue, issue_application_access_credential,
    issue_user_application_access_credential, resolve_installation_environment,
    resolve_scope_declaration, AppTokenExchangeError, UserApplicationTokenRequest,
    IAM_APP_TOKENS_ADMIN_PERMISSION, IAM_APP_TOKENS_AUDIT_ACTION, IAM_APP_TOKENS_CREATE_PERMISSION,
};
pub use apple_client_secret::{
    generate_apple_client_secret, is_apple_private_key, AppleClientSecretConfig,
};
pub use application_access_token::{
    parse_public_application_access_token, resolve_application_access_token_context,
    try_resolve_application_access_token_context, validate_public_application_access_token,
    PublicApplicationAccessTokenClaims, APPLICATION_ACCESS_TOKEN_NO_EXPIRY,
};
pub use application_enterprise_order::{
    assign_enterprise_seat, authorize_enterprise_order, cancel_enterprise_order,
    cancel_enterprise_order_with_command, classify_enterprise_order_error,
    confirm_enterprise_order_termination, create_enterprise_order, ensure_enterprise_order_scope,
    ensure_user_enterprise_authorization, ensure_user_enterprise_authorization_on_login,
    enterprise_order_error_detail, enterprise_order_to_json, enterprise_order_with_link_to_json,
    expire_all_due_enterprise_orders, expire_due_enterprise_orders,
    expire_stale_pending_terminations, invalidate_enterprise_reconcile_gate,
    invalidate_enterprise_reconcile_gate_for_tenant, list_enterprise_application_options,
    list_enterprise_order_events, list_enterprise_orders, list_enterprise_orders_for_enterprise,
    list_enterprise_seats, load_enterprise_order_for_scope,
    normalize_enterprise_order_cancel_reason, parse_enterprise_order_cancel_command,
    parse_enterprise_order_create_command, parse_enterprise_order_subscribe_command,
    parse_enterprise_order_terminate_command, parse_enterprise_seat_assign_command,
    release_enterprise_seat, request_enterprise_order_termination,
    resolve_enterprise_management_scope, retrieve_enterprise_order, subscribe_enterprise_order,
    sweep_enterprise_orders, EnterpriseApplicationOption, EnterpriseManagementScope,
    EnterpriseOrder, EnterpriseOrderCancelCommand, EnterpriseOrderErrorKind,
    EnterpriseOrderSubscribeCommand, EnterpriseOrderUpdateCommand, EnterpriseSeatAssignCommand,
    MAX_CANCEL_REASON_CHARS,
};
pub use application_enterprise_seat_admin::{
    bulk_release_enterprise_seats, create_enterprise_seat_blacklist, create_enterprise_seat_policy,
    delete_enterprise_seat_blacklist, delete_enterprise_seat_policy, export_enterprise_seats,
    list_enterprise_seat_blacklist, list_enterprise_seat_policies,
    reconcile_enterprise_authorization_seats, retrieve_enterprise_seat_policy,
    update_enterprise_order, update_enterprise_seat_policy, EnterpriseSeatBlacklistCommand,
    EnterpriseSeatBlacklistEntry, EnterpriseSeatBulkReleaseCommand,
    EnterpriseSeatBulkReleaseResult, EnterpriseSeatExportCommand, EnterpriseSeatExportResult,
    EnterpriseSeatPolicy, EnterpriseSeatPolicyCommand, EnterpriseSeatPolicyDisposition,
    EnterpriseSeatPolicyUpdateCommand,
};
pub use application_registry::{
    bind_tenant_application_deploy_application_id, configured_deploy_application_id,
    derive_tenant_application_primary_domain_candidate, disable_tenant_application,
    disable_tenant_application_by_deploy_application_id, effective_installation_access_permissions,
    enable_tenant_application, ensure_access_permission_groups_resolvable,
    ensure_platform_tenant_application, ensure_platform_tenant_application_with_deploy_application,
    ensure_tenant_application_runtime, expand_installation_access_permission_groups,
    intersect_permission_scopes, is_provision_attribute_error,
    parse_tenant_application_provision_command, parse_tenant_application_update_command,
    platform_deploy_application_id_for_tenant, platform_runtime_app_id_for_tenant,
    provision_tenant_application, relink_tenant_application_deploy_application_id,
    resolve_access_token_app_id, resolve_installation_ownership_scope, resolve_tenant_application,
    resolve_tenant_application_by_deploy_application_id, tenant_application_instance_key,
    tenant_application_row_id, tenant_application_to_json, update_tenant_application,
    validate_access_permission_group_shape, validate_enabled_tenant_runtime_app,
    EnsureTenantApplicationCommand, TenantApplication, TenantApplicationProvisionCommand,
    TenantApplicationUpdateCommand, DEPLOY_APPLICATION_ID_ENV,
    IAM_INSTALLATIONS_DISABLE_PERMISSION, IAM_INSTALLATIONS_ENABLE_PERMISSION,
    IAM_INSTALLATIONS_PROVISION_PERMISSION, IAM_INSTALLATIONS_RECONCILE_PERMISSION,
    IAM_INSTALLATIONS_UPDATE_PERMISSION, PLATFORM_INSTALLATION_ANCHOR,
};
pub use application_scope::{
    ensure_public_token_subject_is_installation_owner, ensure_requested_scope_matches_installation,
    ensure_subject_is_installation_owner, is_valid_user_id_claim, resolve_installation_scope,
    ApplicationIsolationKey, ApplicationOwnershipScope, ResolvedInstallationScope,
};
pub use authorization_policy::IamAuthorizationPolicy;
pub use authorization_scope::{
    iam_authorization_scope_provider_from_env, IamSessionAuthorizationScopeSource,
};
pub use deploy_app_audience::{
    validated_deploy_credential, IamDeployPairValidator, VerifiedDeployCredential,
};
pub use dev_runtime::allows_dev_authentication_fallback;
pub use email_delivery::{
    build_smtp_message, encode_email_header, postmark_mail_payload, resend_mail_payload,
    send_email_http_api, send_email_smtp, sendgrid_mail_payload, validate_email_address,
    SmtpDeliveryConfig, SmtpEncryption,
};
pub use embedded_bootstrap::{
    connect_iam_postgres_bootstrap_pool, discover_application_manifest_roots,
    ensure_installations_from_app_root_on_pool, ensure_installations_on_pool,
    ensure_tenant_application_from_app_root, ensure_tenant_application_from_app_root_if_configured,
    ensure_tenant_application_from_app_root_with_env,
    ensure_tenant_application_from_app_root_with_env_and_fallback,
    postgres_iam_foundation_schema_ready, resolve_application_app_root,
    resolve_application_app_root_with_fallback, resolve_bootstrap_environment,
};
pub use ephemeral_rate_limit::check_rate_limit;
#[cfg(feature = "sqlite")]
pub use ephemeral_rate_limit::check_rate_limit_sqlite;
pub use framework_events::{IamAuditEmitter, IamSecurityEventEmitter};
pub use http_responses::{iam_api_created, iam_api_error, iam_api_success, iam_wire_result_code};
pub use iam_audit::{
    backend_environment_from_context, hash_session_id, record_audit_event, record_audit_event_tx,
    record_security_event,
};
pub use iam_database_env::{
    install_iam_database_pool_for_process, install_iam_postgres_pool_for_process,
    installed_iam_database_pool_for_process, installed_iam_postgres_pool_for_process,
    resolve_iam_database_pool_from_env, resolve_iam_postgres_pool_from_env,
};
pub use iam_session::{
    reconcile_session_authorization, resolve_iam_app_context_from_access_token,
    resolve_iam_app_context_from_access_token_pool, resolve_iam_app_context_from_auth_token,
    resolve_iam_app_context_from_dual_tokens, resolve_iam_app_context_from_dual_tokens_pool,
    resolve_iam_app_context_from_oauth_bearer, resolve_iam_app_context_from_oauth_bearer_pool,
};
pub use installation_lifecycle::{
    canonical_environment_key, classify_installation_lifecycle_error,
    create_installation_credential, decide_installation_environment_access,
    delete_installation_environment, ensure_deploy_application_environment_active,
    ensure_installation_environment_active, installation_credential_to_json,
    installation_environment_to_json, installation_lifecycle_error_detail,
    list_installation_credentials, list_installation_environments, normalize_environment_key,
    normalize_origin, parse_installation_credential_create_command,
    parse_installation_credential_policy_command, parse_installation_credential_rotate_command,
    parse_installation_environment_upsert_command, revoke_installation_credential,
    rotate_installation_credential, update_installation_credential_policy,
    upsert_installation_environment, InstallationCredential, InstallationCredentialCreateCommand,
    InstallationCredentialPage, InstallationCredentialPolicyCommand,
    InstallationCredentialRotateCommand, InstallationEnvironment, InstallationEnvironmentPage,
    InstallationEnvironmentUpsertCommand, InstallationLifecycleErrorKind, CLIENT_STATUS_DISABLED,
    CLIENT_STATUS_ENABLED, CLIENT_STATUS_PENDING_REVIEW, CLIENT_STATUS_REJECTED,
    INSTALLATION_CREDENTIAL_STATUS_ACTIVE, INSTALLATION_CREDENTIAL_STATUS_RETIRED,
    INSTALLATION_CREDENTIAL_STATUS_ROTATED, INSTALLATION_ENVIRONMENT_STATUS_ACTIVE,
    INSTALLATION_ENVIRONMENT_STATUS_DISABLED, INSTALLATION_ENVIRONMENT_STATUS_PENDING,
};
pub use installation_readiness::{
    assess_installation, installation_readiness_to_json, installation_reconcile_outcome_to_json,
    load_installation_readiness, parse_installation_reconcile_command, reconcile_installation,
    InstallationDefect, InstallationDefectCode, InstallationEnvironmentState,
    InstallationReadiness, InstallationReadinessError, InstallationReconcileCommand,
    InstallationReconcileError, InstallationReconcileOutcome, InstallationReconcileStep,
    InstallationReconcileStepStatus, INSTALLATION_ENVIRONMENT_REPAIR_OPERATION,
    INSTALLATION_RECONCILE_REPAIR_OPERATION, INSTALLATION_UPDATE_REPAIR_OPERATION,
};
pub use installation_scope_cache::invalidate_installation_scope;
pub use messaging_verification::{
    aliyun_percent_encode, aliyun_sms_signed_params, extract_verification_code_from_body,
    generic_http_sms_payload, issue_messaging_verification_challenge,
    mask_messaging_verification_target, messaging_verification_code_hash,
    messaging_verification_enabled, messaging_verification_scope_numeric,
    messaging_verification_table_available, messaging_verification_tables_available,
    messaging_verification_target_hash, messaging_verification_usable,
    render_messaging_verification_text, tencent_sms_headers,
    verify_and_consume_messaging_challenge, IssuedMessagingVerification,
    MessagingVerificationIssueRequest, MessagingVerificationRequest,
    MESSAGING_VERIFICATION_SCENE_BIND_EMAIL, MESSAGING_VERIFICATION_SCENE_BIND_PHONE,
    MESSAGING_VERIFICATION_SCENE_LOGIN, MESSAGING_VERIFICATION_SCENE_OAUTH_PHONE_BINDING,
    MESSAGING_VERIFICATION_SCENE_REGISTER, MESSAGING_VERIFICATION_SCENE_RESET_PASSWORD,
};
pub use oauth_application_login::{
    application_association_channel, apply_official_account_login_config,
    load_official_account_login_config_for_runtime_app, OfficialAccountLoginConfig,
    OfficialAccountLoginScope,
};
pub use oauth_authorization_server::{
    authorize_error_redirect_target, build_oauth_jwks_document,
    build_openid_configuration_document, build_userinfo_claims, classify_redirect_surface_kind,
    complete_authorization_state, create_pending_authorization_state, exchange_authorization_code,
    exchange_refresh_token, introspect_oauth_token, load_oauth_bearer_scopes,
    oauth_issuer_base_url, oauth_login_base_url, parse_relying_party_config,
    redeem_authorization_code_session_context, resolve_relying_party_client, revoke_oauth_token,
    validate_authorize_request, AuthorizationCompletion, AuthorizeRequest,
    RedeemedAuthorizationContext, RelyingPartyConfig, ResolvedRelyingParty,
    AUTHORIZATION_CODE_TTL_SECONDS,
};
pub use oauth_integration_exchange::{
    builtin_authorization_endpoint, builtin_default_scopes, builtin_token_endpoint,
    builtin_userinfo_endpoint, exchange_oauth_authorization_code,
    exchange_wechat_mini_program_code, exchange_wechat_mini_program_phone_number,
    load_oauth_integration_exchange_context, load_oauth_integration_exchange_context_for_app,
    load_oauth_integration_exchange_context_for_client_any_state,
    load_oauth_integration_exchange_context_for_integration,
    load_oauth_integration_exchange_context_for_integration_any_state,
    load_oauth_integration_exchange_context_for_runtime_app,
    load_oauth_resource_account_exchange_context, oauth_integration_exchange_credentials_match,
    probe_wechat_mini_program_configuration, seed_builtin_oauth_provider_catalog,
    OAuthIntegrationExchangeContext,
};
pub use oauth_login_local::{LocalOAuthAuthority, LocalOAuthProviderProfile};
#[path = "official_account_message.rs"]
mod official_account_message;
#[path = "official_account_notify.rs"]
mod official_account_notify;
pub use oauth_provider_callback::{
    handle_provider_callback_get, handle_provider_callback_post, ProviderCallbackHttpResponse,
    ProviderCallbackRequestMeta,
};
pub use oauth_provider_catalog::{
    builtin_oauth_provider_catalog, catalog_entry_for_provider, normalize_oauth_provider_code,
    oauth_provider_allowed, provider_catalog_entry_to_json, OauthProviderCatalogEntry,
    OauthProviderRegionGroup,
};
pub use oauth_redirect::{
    default_oauth_callback_uri, load_oauth_redirect_policy,
    load_runtime_application_redirect_hosts, platform_redirect_base_domains,
    validate_oauth_redirect_uri, validate_oauth_redirect_uri_for_provider,
    validate_oauth_redirect_uri_for_runtime_app,
};
pub use oauth_relying_party_registration::{
    auto_registration_enabled, hash_oauth_client_secret, merge_relying_party_registration,
    normalize_relying_party_registration, oauth_relying_party_summary,
    parse_relying_party_registration, validate_oauth_client_id, validate_redirect_uri,
    RelyingPartyRegistration, OAUTH_AUTO_REGISTRATION_ENABLED_ENV, OAUTH_AUTO_REGISTRATION_ENV,
    OAUTH_SUPPORTED_SCOPES,
};
pub use oauth_token_lookup::IamOAuthTokenLookupService;
pub use official_account_message::{
    build_passive_text_reply, decide_official_account_message,
    load_official_account_message_context, official_account_message_dedupe_key, parse_agent_reply,
    record_official_account_message, HttpOfficialAccountAgentReplyClient, KeywordMatchMode,
    KeywordReplyRule, OfficialAccountAgentBinding, OfficialAccountAgentReply,
    OfficialAccountAgentReplyClient, OfficialAccountAgentRequest,
    OfficialAccountCustomerServiceSender, OfficialAccountMessageAutomation,
    OfficialAccountMessageContext, OfficialAccountMessageDecision, OfficialAccountMessagePolicy,
    OfficialAccountNotificationEnvelope, OfficialAccountNotificationReceiver,
    OfficialAccountNotifyOutcome, OfficialAccountReplyPolicy, RecordedOfficialAccountMessage,
    RuleBasedMessagePolicy, UnconfiguredOfficialAccountAgentReplyClient,
    WechatMpCustomerServiceSender, WechatOfficialAccountNotificationReceiver, DEFAULT_RULE_ID,
    MESSAGE_AUTOMATION_CONFIG_KEY, WELCOME_RULE_ID,
};
pub use official_account_notify::{
    callback_signature, decrypt_wechat_blob, extract_encrypted_payload,
    handle_official_account_notify_get, handle_official_account_notify_post,
    load_official_account_notify_config, parse_notification, verify_callback_signature,
    verify_notify_url, OfficialAccountNotifyConfig, WechatNotification, WechatNotifyChannel,
    WechatNotifyError, WechatNotifyHttpResponse, WechatNotifyReplayGuard,
};
pub use production_runtime::{
    allows_oauth_client_secret_env_override, assert_production_hardening,
    is_explicit_development_iam_deployment, is_production_iam_deployment,
};
pub use sdkwork_iam_bootstrap::{
    canonical_iam_environment, iam_allows_plaintext_secret_refs, IamRuntimeEnvironment,
};
pub use wechat_component::{
    component_full_release_action, component_signature, parse_component_callback,
    verify_component_url, WechatComponentCallbackRequest, WechatComponentError,
    WechatComponentEvent, WechatComponentInfoType, WechatComponentTestAction,
    WechatComponentUrlVerificationRequest, COMPONENT_QUERY_AUTH_CODE_PREFIX, COMPONENT_TEST_TEXT,
    COMPONENT_TEST_TEXT_REPLY, COMPONENT_VERIFY_TICKET_TTL_SECONDS,
};
pub use wechat_component_api::{
    authorization_entry_url, component_token_is_usable, component_token_needs_refresh,
    AuthorizationFuncScope, AuthorizerAccessToken, AuthorizerAuthorization, AuthorizerInfo,
    ComponentAccessToken, PreAuthCode, ReqwestWechatComponentTransport, WechatComponentApi,
    WechatComponentApiError, WechatComponentAuthorizationScope,
    WechatComponentAuthorizationSurface, WechatComponentTransport, AUTHORIZER_TOKEN_PATH,
    COMPONENT_H5_AUTHORIZATION_PAGE, COMPONENT_PC_AUTHORIZATION_PAGE, COMPONENT_TOKEN_PATH,
    COMPONENT_TOKEN_REFRESH_LEAD_SECONDS, COMPONENT_TOKEN_SAFETY_MARGIN_SECONDS,
    CUSTOM_TEXT_MESSAGE_PATH, PRE_AUTH_CODE_PATH, QUERY_AUTH_PATH, START_PUSH_TICKET_PATH,
};
pub use wechat_component_authorization::{
    begin_authorization, validate_platform_for_authorization, AuthorizationEntryRequest,
    ComponentAuthorizationEntry, ComponentPlatformConfig, ComponentPlatformConfigReader,
    PgComponentPlatformConfigReader, WechatComponentAuthorizationError, PLATFORM_TYPE_CUSTOMIZED,
    PLATFORM_TYPE_PLATFORM,
};
pub use wechat_component_authorizer::{
    authorizer_token_is_usable, is_refresh_token_invalid_code, next_authorizer_refresh_at,
    AuthorizerTokenLease, PgAuthorizerTokenService, WechatComponentAuthorizerError,
    AUTHORIZER_REFRESH_BACKOFF_SECONDS, AUTHORIZER_TOKEN_ARTIFACT_KIND,
    AUTHORIZER_TOKEN_SAFETY_MARGIN_SECONDS,
};
pub use wechat_component_callback::{
    callback_dedupe_key, ComponentCallbackConfig, ComponentCallbackConfigError,
    ComponentCallbackConfigReader, PgComponentCallbackConfigReader, SECRET_KIND_CALLBACK_TOKEN,
    SECRET_KIND_ENCODING_AES_KEY,
};
pub use wechat_component_capability::{
    is_supported_capability, AuthorizerTokenProvider, WechatAuthorizerCapabilityService,
    WechatCapabilityError, CAPABILITY_MP_AUDIT_STATUS, CAPABILITY_MP_AUDIT_SUBMIT,
    CAPABILITY_MP_CODE_COMMIT, CAPABILITY_MP_DOMAINS_MODIFY, CAPABILITY_MP_GRAY_RELEASE,
    CAPABILITY_MP_PRIVACY_SET, CAPABILITY_MP_RELEASE, CAPABILITY_MP_ROLLBACK,
    CAPABILITY_OA_MENU_PUBLISH, CAPABILITY_OA_MENU_RETRIEVE,
};
pub use wechat_component_grant::{
    build_authorizer_grant, build_authorizer_grant_with_info, complete_authorization,
    validate_resource_account_kind, AuthorizationCompletionRequest, AuthorizerGrant,
    AuthorizerGrantStore, CompletedAuthorization, PgAuthorizerGrantStore, ResourceAccountKind,
    WechatComponentGrantError, ACCESS_MODE_OPERATOR_AUTHORIZED, AUTHORIZATION_MODE_OPERATOR_CODE,
    AUTHORIZER_TOKEN_REFRESH_LEAD_SECONDS, RESOURCE_ACCOUNT_KIND_MINI_PROGRAM,
    RESOURCE_ACCOUNT_KIND_OFFICIAL_ACCOUNT,
};
pub use wechat_component_message::{
    build_text_reply, decide_message_action, encrypt_reply_envelope, message_dedupe_key,
    parse_authorizer_message, AuthorizerMessage, AuthorizerMessageAction,
    WechatComponentMessageError,
};
pub use wechat_component_ticket::{
    should_replace_ticket, ticket_alert, ticket_validity_seconds, ComponentTicketAcceptance,
    ComponentTicketAlert, ComponentTicketStore, InMemoryComponentTicketStore,
    WechatComponentTicket, WechatComponentTicketError, WechatComponentTicketService,
    TICKET_RESTART_PUSH_SECONDS, TICKET_STALE_ALERT_SECONDS,
};
pub use wechat_component_ticket_pg::PgComponentTicketStore;
pub use wechat_component_token::{
    component_token_cache_key, component_token_cache_ttl_seconds, now_epoch_seconds,
    CachedComponentToken, ComponentTokenCache, InMemoryComponentTokenCache,
    WechatComponentTokenError, WechatComponentTokenService,
};
pub use wechat_component_token_pg::{
    advisory_lock_key, PgComponentTokenCache, COMPONENT_TOKEN_ARTIFACT_KIND,
    COMPONENT_TOKEN_ARTIFACT_SCOPE,
};
pub use wechat_mp::{
    create_wechat_mini_program_code, create_wechat_mini_program_url_link,
    create_wechat_mp_permanent_qr_code, create_wechat_mp_temp_qr_code,
    fetch_wechat_mp_access_token, fetch_wechat_mp_access_token_details,
    fetch_wechat_mp_stable_access_token, generate_wechat_mp_scene, parse_oauth_follow_login_scene,
    record_oauth_follow_login_confirmation, wechat_mp_api_base,
    wechat_mp_stable_access_token_cache_key, OAuthFollowLoginConfirmation, WechatMpAccessToken,
    WechatMpStableAccessToken, WechatMpTempQrCode, OAUTH_QR_FOLLOW_CONFIRMED_STATUS,
    OAUTH_QR_FOLLOW_LOGIN_FIELD, OAUTH_QR_SCENE_EVENT_KEY_PREFIX, OAUTH_QR_SESSION_KIND,
    OAUTH_QR_SESSION_SCOPE,
};

#[cfg(test)]
pub(crate) mod test_env_lock {
    use std::sync::{Mutex, MutexGuard};

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    pub fn lock() -> MutexGuard<'static, ()> {
        ENV_LOCK.lock().expect("env lock poisoned")
    }
}
pub use resolver::{
    web_request_principal_from_iam, IamDatabaseWebRequestContextResolver,
    IamOpenApiWebRequestContextResolver, IamWebRequestContextResolver,
};
pub use runtime_auth_metadata::{
    build_runtime_auth_metadata_json, default_runtime_auth_metadata_json,
    load_runtime_auth_metadata_input, load_tenant_application_runtime_config,
    merge_runtime_auth_metadata_input, parse_runtime_auth_policy, ParsedRuntimeAuthPolicy,
    RuntimeAuthMetadataInput,
};
pub use service_account_credentials::{
    create_service_account_credential, created_service_account_credential_to_json,
    exchange_service_account_credential, issued_service_account_tokens_to_json,
    parse_service_account_credential_create_request, parse_service_account_token_exchange_request,
    revoke_service_account_credential, CreatedServiceAccountCredential, IssuedServiceAccountTokens,
    ServiceAccountCredentialCreateRequest, ServiceAccountTokenExchangeRequest,
    IAM_SERVICE_ACCOUNT_CREDENTIALS_CREATE_PERMISSION,
    IAM_SERVICE_ACCOUNT_CREDENTIALS_REVOKE_PERMISSION,
};
pub use session_scope_cache::{
    get_session_scopes, insert_session_scopes, invalidate_session_scopes, SessionScopes,
};
pub use signing_secrets::{
    decode_signing_secret_ref, encode_signing_secret_ref, ensure_postgres_tenant_signing_key,
    hash_secret_ref, load_postgres_active_tenant_signing_key,
    resolve_postgres_tenant_signing_key_by_kid, tenant_primary_signing_kid,
    try_encode_signing_secret_ref, TenantSigningKeyMaterial,
};
#[cfg(feature = "sqlite")]
pub use signing_secrets::{
    ensure_sqlite_tenant_signing_key, load_sqlite_active_tenant_signing_key,
    resolve_sqlite_tenant_signing_key_by_kid,
};
pub use super_admin_auth::{
    allows_automatic_super_admin_auth, ensure_actor_tenant_scope, ensure_bootstrap_permission,
    ensure_super_admin_sync_actor, resolve_access_token_actor, resolve_bootstrap_actor,
    AccessTokenActor, SDKWORK_IAM_BOOTSTRAP_PASSWORD_ENV, SDKWORK_IAM_BOOTSTRAP_PROFILE_DIR_ENV,
    SDKWORK_IAM_SUPER_ADMIN_PASSWORD_ENV, SDKWORK_SUPER_ADMIN_PROFILE_ENV, SDKWORK_USERS_DIR_ENV,
};
#[cfg(feature = "sqlite")]
pub use tenant_signing_key_store::SqliteTenantSigningKeyStore;
pub use tenant_signing_key_store::{
    tenant_signing_key_store_for_database_config, LegacyGlobalTenantSigningKeyStore,
    PostgresTenantSigningKeyStore, TenantSigningKeyFuture, TenantSigningKeyResolver,
    TenantSigningKeyStore, TenantSigningKeyStoreWebResolver,
};
pub use wechat_mp::{
    normalize_wechat_mp_custom_menu_draft, publish_wechat_mp_custom_menu,
    retrieve_wechat_mp_custom_menu, validate_wechat_mp_custom_menu,
};

pub fn iam_app_context_from_web_request(context: &WebRequestContext) -> Option<IamAppContext> {
    context
        .principal
        .as_ref()
        .map(iam_app_context_from_web_principal)
}

pub fn iam_app_context_from_web_principal(principal: &WebRequestPrincipal) -> IamAppContext {
    use sdkwork_iam_context_service::{AuthLevel, DeploymentMode, Environment};
    let context = IamAppContext::new(
        principal.tenant_id().to_owned(),
        principal.organization_id(),
        principal.user_id().to_owned(),
        principal
            .session_id()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{}:{}", principal.app_id(), principal.user_id())),
        principal.app_id().to_owned(),
        match principal.app.environment {
            WebEnvironment::Dev => Environment::Dev,
            WebEnvironment::Test => Environment::Test,
            WebEnvironment::Prod => Environment::Prod,
        },
        match principal.app.deployment_mode {
            WebDeploymentMode::Saas => DeploymentMode::Saas,
            WebDeploymentMode::Local => DeploymentMode::Local,
            WebDeploymentMode::Private => DeploymentMode::Private,
        },
        match principal.auth.auth_level {
            WebAuthLevel::Anonymous => AuthLevel::Anonymous,
            WebAuthLevel::Password => AuthLevel::Password,
            WebAuthLevel::Mfa => AuthLevel::Mfa,
            WebAuthLevel::System | WebAuthLevel::ApiKey => AuthLevel::System,
        },
        principal.scopes.data_scope.clone(),
        principal.scopes.permission_scope.clone(),
    );
    if principal.subject.subject_type == sdkwork_web_core::WebSubjectType::Service {
        context.as_service_account(principal.user_id().to_owned())
    } else {
        // Round-trip the display-name snapshot already resolved on the
        // principal so domain injectors expose the same profile the session
        // lookup produced (request-log projections read it from extensions).
        let mut context = context;
        if let Some(display_name) = principal.display_name() {
            context.apply_user_profile(display_name.to_owned(), String::new(), false);
        }
        context
    }
}

#[derive(Clone, Default)]
pub struct IamAppContextInjector;

impl sdkwork_web_core::DomainContextInjector for IamAppContextInjector {
    fn inject(&self, request: &mut axum::extract::Request, context: &WebRequestContext) {
        if let Some(iam_context) = iam_app_context_from_web_request(context) {
            request.extensions_mut().insert(iam_context);
        }
    }
}

/// Builds the IAM app-api web framework layer.
///
/// Public routes are resolved from `route_manifest` (`RouteAuth::Public`).
/// `extra_public_path_prefixes` is for product infra paths only (`/health`, system metadata, etc.).
fn resolve_web_environment_from_process_env() -> WebEnvironment {
    // Single canonical authority (sdkwork-iam-bootstrap runtime_environment);
    // staging, unset, and unknown values keep the fail-closed prod posture.
    // Demo is an isolated showcase tier, not production-like: it gets the
    // relaxed showcase posture instead of production assembly validation.
    match sdkwork_iam_bootstrap::canonical_iam_environment() {
        sdkwork_iam_bootstrap::IamRuntimeEnvironment::Development => WebEnvironment::Dev,
        sdkwork_iam_bootstrap::IamRuntimeEnvironment::Test
        | sdkwork_iam_bootstrap::IamRuntimeEnvironment::Demo => WebEnvironment::Test,
        sdkwork_iam_bootstrap::IamRuntimeEnvironment::Production => WebEnvironment::Prod,
    }
}

fn iam_web_security_policy(environment: &WebEnvironment) -> SecurityPolicy {
    let configured_origins =
        sdkwork_web_bootstrap::cors_allowed_origins_from_env(&["SDKWORK_CORS_ALLOWED_ORIGINS"]);
    let cors =
        sdkwork_web_bootstrap::security_policy_for_environment(environment, configured_origins)
            .cors;
    let mut security_policy = if matches!(environment, WebEnvironment::Dev | WebEnvironment::Test) {
        SecurityPolicy::default()
    } else {
        SecurityPolicy::production()
    };
    security_policy.cors = cors;
    if matches!(environment, WebEnvironment::Dev | WebEnvironment::Test) {
        security_policy
            .cross_site
            .reject_untrusted_state_changing_origins = false;
        security_policy.cross_site.reject_cookie_auth_without_origin = false;
    }
    // CORS_SPEC §5/§6 (`Embedded host`): any process that mounts dependency
    // routers and must accept the whole fleet's console origins projects the
    // registered console host pattern into its pipeline policy, not only into
    // its edge layer. The IAM adapter builds the pipeline security policy for
    // the platform gateway and every embedded IAM surface, so the pattern has
    // to be attached here; otherwise the edge admits `http://<label><suffix>.<base>`
    // while the request-path Cors interceptor rejects the very same origin with
    // a 40301 `failedStage: cors` problem. A half-configured pattern is
    // fail-closed at startup per §5.
    let security_policy =
        sdkwork_web_bootstrap::with_registered_console_hosts_from_env(security_policy)
            .unwrap_or_else(|error| {
                panic!("IAM Web Framework CORS configuration is invalid: {error}")
            });
    // CORS_SPEC §5.1 (`Opt-in sub-domain rule`): the same edge/pipeline
    // consistency requirement applies to whole registered base domains. A
    // deployment that trusts every host under `sdkwork.com` (apex, second,
    // third and fourth level) declares it once through
    // `SDKWORK_CORS_SUBDOMAIN_BASE_DOMAINS`; without this projection the edge
    // admits `https://mall.sdkwork.com` while the Cors interceptor rejects the
    // request with 40301 `failedStage: cors`.
    sdkwork_web_bootstrap::with_registered_subdomain_hosts_from_env(security_policy).unwrap_or_else(
        |error| panic!("IAM Web Framework CORS sub-domain configuration is invalid: {error}"),
    )
}

pub fn build_web_framework_layer<R>(
    resolver: R,
    route_manifest: HttpRouteManifest,
    extra_public_path_prefixes: Vec<String>,
) -> sdkwork_web_axum::WebFrameworkLayer<R>
where
    R: sdkwork_web_core::WebRequestContextResolver + Clone,
{
    let environment = resolve_web_environment_from_process_env();
    let security_policy = iam_web_security_policy(&environment);
    let authorization_policy =
        std::sync::Arc::new(IamAuthorizationPolicy::new(route_manifest.clone()));
    sdkwork_web_axum::WebFrameworkLayer::new(resolver)
        .with_profile(WebRequestContextProfile {
            open_api_prefixes: vec![
                "/open/v3/api".to_owned(),
                "/iam/v3/api".to_owned(),
                "/iam/v3/oauth".to_owned(),
            ],
            public_path_prefixes: extra_public_path_prefixes,
            environment,
            ..WebRequestContextProfile::default()
        })
        .with_security_policy(security_policy)
        .with_route_manifest(route_manifest)
        .with_authorization_policy(authorization_policy)
        .with_domain_injector(std::sync::Arc::new(IamAppContextInjector))
}

/// Builds the IAM-configured framework host before a composed API assembly is bound.
///
/// The gateway's own Open API surface prefixes are contributed by the caller so
/// surfaces such as `/knowledge/v3/api` are classified as OpenApi instead of
/// falling through to an unclassified 401.
pub fn build_web_framework_builder_with_open_api_prefixes<R>(
    resolver: R,
    route_manifest: HttpRouteManifest,
    extra_public_path_prefixes: Vec<String>,
    open_api_prefixes: Vec<String>,
) -> sdkwork_web_bootstrap::WebFrameworkBuilder<R>
where
    R: sdkwork_web_core::WebRequestContextResolver + Clone + std::any::Any,
{
    build_web_framework_builder_with_open_api_prefixes_and_external_protocols(
        resolver,
        route_manifest,
        extra_public_path_prefixes,
        open_api_prefixes,
        Vec::new(),
    )
}

/// Builds the IAM-configured framework host, also declaring which prefixes host a
/// vendor-compatibility protocol.
///
/// A prefix listed as an external protocol carries the upstream's own request
/// vocabulary, so its top-level JSON keys are payload rather than SDKWork context
/// selectors. Declaring them here keeps the framework's client-context guard from
/// buffering a prompt body it has no business judging — the guard reads the whole
/// body, and a body it cannot restore is a body the dependent service never sees.
pub fn build_web_framework_builder_with_open_api_prefixes_and_external_protocols<R>(
    resolver: R,
    route_manifest: HttpRouteManifest,
    extra_public_path_prefixes: Vec<String>,
    open_api_prefixes: Vec<String>,
    external_protocol_prefixes: Vec<String>,
) -> sdkwork_web_bootstrap::WebFrameworkBuilder<R>
where
    R: sdkwork_web_core::WebRequestContextResolver + Clone + std::any::Any,
{
    let environment = resolve_web_environment_from_process_env();
    let security_policy = iam_web_security_policy(&environment);
    let authorization_policy =
        std::sync::Arc::new(IamAuthorizationPolicy::new(route_manifest.clone()));
    let gateway_api_prefixes = gateway_api_prefixes_excluding(open_api_prefixes.as_slice());
    let builder = sdkwork_web_bootstrap::WebFramework::builder(resolver);
    let builder = if matches!(environment, WebEnvironment::Prod) {
        builder.production_defaults()
    } else {
        builder
    };
    builder
        .profile(WebRequestContextProfile {
            open_api_prefixes,
            public_path_prefixes: extra_public_path_prefixes,
            gateway_api_prefixes,
            external_protocol_prefixes,
            environment,
            ..WebRequestContextProfile::default()
        })
        .security_policy(security_policy)
        .route_manifest(route_manifest)
        .authorization_policy(authorization_policy)
        .tenant_isolation_policy(std::sync::Arc::new(
            sdkwork_web_core::EnforcePrincipalTenantIsolationPolicy,
        ))
        .domain_injector(std::sync::Arc::new(IamAppContextInjector))
}

fn gateway_api_prefixes_excluding(open_api_prefixes: &[String]) -> Vec<String> {
    WebRequestContextProfile::default()
        .gateway_api_prefixes
        .into_iter()
        .filter(|gateway_prefix| {
            !open_api_prefixes
                .iter()
                .any(|open_prefix| open_prefix == gateway_prefix)
        })
        .collect()
}

#[cfg(test)]
#[test]
fn explicit_open_api_prefixes_override_default_gateway_prefixes() {
    let open_api_prefixes = vec!["/v1".to_owned(), "/knowledge/v3/api".to_owned()];

    assert!(gateway_api_prefixes_excluding(open_api_prefixes.as_slice()).is_empty());
}

/// Builds the IAM-configured framework host with the default IAM Open API prefixes.
pub fn build_web_framework_builder<R>(
    resolver: R,
    route_manifest: HttpRouteManifest,
    extra_public_path_prefixes: Vec<String>,
) -> sdkwork_web_bootstrap::WebFrameworkBuilder<R>
where
    R: sdkwork_web_core::WebRequestContextResolver + Clone + std::any::Any,
{
    build_web_framework_builder_with_open_api_prefixes(
        resolver,
        route_manifest,
        extra_public_path_prefixes,
        vec![
            "/open/v3/api".to_owned(),
            "/iam/v3/api".to_owned(),
            "/iam/v3/oauth".to_owned(),
        ],
    )
}

pub fn build_iam_app_web_framework_layer(
    resolver: IamWebRequestContextResolver,
    route_manifest: HttpRouteManifest,
) -> sdkwork_web_axum::WebFrameworkLayer<IamWebRequestContextResolver> {
    build_web_framework_layer(resolver, route_manifest, Vec::new())
}

pub fn wrap_router_with_iam_app_web_framework(
    router: axum::Router,
    resolver: IamWebRequestContextResolver,
    route_manifest: HttpRouteManifest,
) -> axum::Router {
    wrap_router_with_iam_app_web_framework_resolver(router, resolver, route_manifest)
}

/// Preserves IAM route identity for legacy hosts that dispatch the IAM owner
/// contribution separately. New gateways should bind one combined manifest
/// and one process-wide Web Framework layer.
pub fn wrap_router_with_iam_owner_web_framework(
    router: axum::Router,
    resolver: IamWebRequestContextResolver,
    route_manifest: HttpRouteManifest,
) -> axum::Router {
    wrap_router_with_iam_app_web_framework_resolver(router, resolver, route_manifest)
}

pub fn wrap_router_with_iam_app_web_framework_resolver<R>(
    router: axum::Router,
    resolver: R,
    route_manifest: HttpRouteManifest,
) -> axum::Router
where
    R: sdkwork_web_core::WebRequestContextResolver + Clone + Send + Sync + 'static,
{
    sdkwork_web_axum::with_web_request_context(
        router,
        build_web_framework_layer(resolver, route_manifest, Vec::new()),
    )
}

pub async fn wrap_router_with_iam_backend_web_framework_from_env(
    router: axum::Router,
    route_manifest: HttpRouteManifest,
) -> axum::Router {
    let resolver = iam_web_request_context_resolver_from_env().await;
    wrap_router_with_iam_backend_web_framework(router, resolver, route_manifest)
}

/// Backend-api routes are dual-token protected; no public IAM prefixes on this surface.
pub fn build_iam_backend_web_framework_layer(
    resolver: IamWebRequestContextResolver,
    route_manifest: HttpRouteManifest,
) -> sdkwork_web_axum::WebFrameworkLayer<IamWebRequestContextResolver> {
    build_web_framework_layer(resolver, route_manifest, Vec::new())
}

/// Open-api IAM ingress lives under `/iam/v3/api` with header-driven API key or OAuth bearer auth.
pub fn build_iam_open_api_web_framework_layer(
    resolver: IamWebRequestContextResolver,
    route_manifest: HttpRouteManifest,
) -> sdkwork_web_axum::WebFrameworkLayer<IamWebRequestContextResolver> {
    let environment = resolve_web_environment_from_process_env();
    let security_policy = iam_web_security_policy(&environment);
    let authorization_policy =
        std::sync::Arc::new(IamAuthorizationPolicy::new(route_manifest.clone()));
    sdkwork_web_axum::WebFrameworkLayer::new(resolver)
        .with_profile(WebRequestContextProfile {
            open_api_prefixes: vec!["/iam/v3/api".to_owned(), "/iam/v3/oauth".to_owned()],
            public_path_prefixes: Vec::new(),
            environment,
            ..WebRequestContextProfile::default()
        })
        .with_security_policy(security_policy)
        .with_route_manifest(route_manifest)
        .with_authorization_policy(authorization_policy)
        .with_domain_injector(std::sync::Arc::new(IamAppContextInjector))
}

pub fn wrap_router_with_iam_backend_web_framework(
    router: axum::Router,
    resolver: IamWebRequestContextResolver,
    route_manifest: HttpRouteManifest,
) -> axum::Router {
    sdkwork_web_axum::with_web_request_context(
        router,
        build_iam_backend_web_framework_layer(resolver, route_manifest),
    )
}

pub fn wrap_router_with_iam_open_api_web_framework(
    router: axum::Router,
    resolver: IamWebRequestContextResolver,
    route_manifest: HttpRouteManifest,
) -> axum::Router {
    sdkwork_web_axum::with_web_request_context(
        router,
        build_iam_open_api_web_framework_layer(resolver, route_manifest),
    )
}

pub async fn iam_web_request_context_resolver_from_env() -> IamWebRequestContextResolver {
    // Fail fast at assembly time: this infallible factory is used by the
    // wrap-router helpers, so a production posture with dev shortcuts or a
    // missing/short signing master secret must abort startup rather than
    // silently serving traffic with downgraded authentication.
    if is_production_iam_deployment() {
        assert_production_hardening().expect(
            "IAM production hardening failed; refusing to build the request context resolver",
        );
    }
    let iam_pool = resolve_iam_database_pool_from_env().await;
    if let Some(pg) = iam_pool.as_ref().and_then(|pool| pool.as_postgres()) {
        embedded_bootstrap::try_auto_provision_tenant_application(pg).await;
    }
    let mut resolver = IamWebRequestContextResolver::from_database_pool(iam_pool.clone());
    if matches!(
        resolve_web_environment_from_process_env(),
        WebEnvironment::Prod
    ) && iam_pool
        .as_ref()
        .and_then(|pool| pool.as_postgres())
        .is_some()
    {
        let audiences = resolve_process_iam_allowed_audiences().unwrap_or_else(|message| {
            panic!("IAM production resolver audience configuration failed: {message}")
        });
        let audience_refs = audiences.iter().map(String::as_str).collect::<Vec<_>>();
        resolver = resolver
            .try_with_saas_production_claim_policy_for_audiences(&audience_refs)
            .unwrap_or_else(|message| {
                panic!("IAM production resolver claim policy failed: {message}")
            });
    }
    install_deploy_app_admission_defaults(&resolver, iam_pool.as_ref()).await;
    resolver
}

/// Resolves the production audience allow-list for env-based resolver factories.
///
/// Standalone deployments carry their deploy application anchor in
/// `SDKWORK_DEPLOY_APPLICATION_ID`. An embedded platform gateway hosts many
/// installations in one process and publishes their allowed audiences through
/// `SDKWORK_API_CLOUD_GATEWAY_IAM_ALLOWED_AUDIENCES`; route-level nested
/// pipelines in that host must accept the same set as the gateway itself.
fn resolve_process_iam_allowed_audiences() -> Result<Vec<String>, String> {
    if let Ok(raw) = std::env::var("SDKWORK_IAM_ALLOWED_AUDIENCES") {
        let audiences = raw
            .split(',')
            .map(str::trim)
            .filter(|audience| !audience.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if !audiences.is_empty() {
            return Ok(audiences);
        }
    }
    match application_registry::configured_deploy_application_id() {
        Ok(anchor) => Ok(vec![anchor]),
        Err(deploy_error) => {
            if let Ok(raw) = std::env::var("SDKWORK_API_CLOUD_GATEWAY_IAM_ALLOWED_AUDIENCES") {
                let audiences = raw
                    .split(',')
                    .map(str::trim)
                    .filter(|audience| !audience.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                if !audiences.is_empty() {
                    return Ok(audiences);
                }
            }
            Err(format!(
                "{deploy_error}; or set SDKWORK_API_CLOUD_GATEWAY_IAM_ALLOWED_AUDIENCES for an embedded platform gateway host"
            ))
        }
    }
}

/// Installs the process-wide default deploy application admission policy for
/// any API host that did not define a custom one. Every independently deployed
/// backend application therefore gets the same dual-token deploy anchor and
/// deploy application lifecycle checks, the 15-minute cache refresh, and the
/// owner-change cache invalidation without per-application boilerplate.
async fn install_deploy_app_admission_defaults(
    resolver: &IamWebRequestContextResolver,
    pool: Option<&sdkwork_database_sqlx::DatabasePool>,
) {
    if sdkwork_web_core::process_deploy_admission_defaults().is_some() {
        return;
    }
    let Some(postgres) = pool.and_then(|pool| pool.as_postgres()).cloned() else {
        return;
    };
    let issuers = vec!["sdkwork-iam-local".to_owned()];
    let verifier = IamDeployPairValidator::with_resolver(issuers.clone(), resolver.clone());
    let environment =
        format!("{:?}", resolve_web_environment_from_process_env()).to_ascii_lowercase();
    let _ = sdkwork_web_bootstrap::install_process_postgres_deploy_admission(
        postgres,
        &environment,
        issuers,
        std::sync::Arc::new(verifier),
    )
    .await;
}

/// Synchronous counterpart used by direct IAM resolver constructors that
/// already hold a PostgreSQL pool.
pub(crate) fn install_deploy_app_admission_defaults_sync(
    resolver: &IamWebRequestContextResolver,
    postgres: Option<sqlx::PgPool>,
) {
    if sdkwork_web_core::process_deploy_admission_defaults().is_some() {
        return;
    }
    let Some(postgres) = postgres else {
        return;
    };
    let issuers = vec!["sdkwork-iam-local".to_owned()];
    let verifier = IamDeployPairValidator::with_resolver(issuers.clone(), resolver.clone());
    let environment =
        format!("{:?}", resolve_web_environment_from_process_env()).to_ascii_lowercase();
    let _ = sdkwork_web_bootstrap::install_process_postgres_deploy_admission_sync(
        postgres,
        &environment,
        issuers,
        std::sync::Arc::new(verifier),
    );
}

/// Builds the IAM resolver for one or more application audiences.
///
/// Production uses tenant-bound signing keys, database-backed session revocation,
/// server-side API-key/OAuth lookup, and an explicit issuer/audience policy.
pub async fn iam_web_request_context_resolver_from_env_for_audiences(
    audiences: &[&str],
) -> Result<IamWebRequestContextResolver, String> {
    let iam_pool = resolve_iam_database_pool_from_env().await;
    if let Some(pg) = iam_pool.as_ref().and_then(|pool| pool.as_postgres()) {
        embedded_bootstrap::try_auto_provision_tenant_application(pg).await;
    }
    let resolver = configure_iam_resolver_for_audiences(iam_pool.clone(), audiences)?;
    install_deploy_app_admission_defaults(&resolver, iam_pool.as_ref()).await;
    Ok(resolver)
}

/// Builds an audience-bound IAM resolver from the process-shared application pool.
pub async fn iam_web_request_context_resolver_from_database_pool_for_audiences(
    iam_pool: sdkwork_database_sqlx::DatabasePool,
    audiences: &[&str],
) -> Result<IamWebRequestContextResolver, String> {
    if let Some(pg) = iam_pool.as_postgres() {
        embedded_bootstrap::try_auto_provision_tenant_application(pg).await;
    }
    let resolver = configure_iam_resolver_for_audiences(Some(iam_pool.clone()), audiences)?;
    install_deploy_app_admission_defaults(&resolver, Some(&iam_pool)).await;
    Ok(resolver)
}

/// Same as [`iam_web_request_context_resolver_from_database_pool_for_audiences`]
/// for hosts that install their own deploy application admission policy (for
/// example the platform cloud gateway with its dedicated cache/Redis config).
pub async fn iam_web_request_context_resolver_from_database_pool_for_audiences_without_deploy_admission(
    iam_pool: sdkwork_database_sqlx::DatabasePool,
    audiences: &[&str],
) -> Result<IamWebRequestContextResolver, String> {
    if let Some(pg) = iam_pool.as_postgres() {
        embedded_bootstrap::try_auto_provision_tenant_application(pg).await;
    }
    configure_iam_resolver_for_audiences_without_deploy_admission(Some(iam_pool), audiences)
}

fn configure_iam_resolver_for_audiences(
    iam_pool: Option<sdkwork_database_sqlx::DatabasePool>,
    audiences: &[&str],
) -> Result<IamWebRequestContextResolver, String> {
    configure_iam_resolver_for_audiences_inner(iam_pool, audiences, true)
}

fn configure_iam_resolver_for_audiences_without_deploy_admission(
    iam_pool: Option<sdkwork_database_sqlx::DatabasePool>,
    audiences: &[&str],
) -> Result<IamWebRequestContextResolver, String> {
    configure_iam_resolver_for_audiences_inner(iam_pool, audiences, false)
}

fn configure_iam_resolver_for_audiences_inner(
    iam_pool: Option<sdkwork_database_sqlx::DatabasePool>,
    audiences: &[&str],
    install_deploy_admission: bool,
) -> Result<IamWebRequestContextResolver, String> {
    let resolver = if install_deploy_admission {
        IamWebRequestContextResolver::from_database_pool(iam_pool)
    } else {
        IamWebRequestContextResolver::from_database_pool_without_process_deploy_admission(iam_pool)
    };
    if !matches!(
        resolve_web_environment_from_process_env(),
        WebEnvironment::Prod
    ) {
        return Ok(resolver);
    }

    assert_production_hardening()?;
    resolver.try_with_saas_production_claim_policy_for_audiences(audiences)
}

#[cfg(test)]
mod cors_console_host_tests {
    use super::iam_web_security_policy;
    use sdkwork_web_core::WebEnvironment;

    const KEYS: [&str; 4] = [
        "SDKWORK_CORS_CONSOLE_HOST_LABELS",
        "SDKWORK_CORS_CONSOLE_HOST_SUFFIX",
        "SDKWORK_CORS_CONSOLE_HOST_SCHEMES",
        "SDKWORK_CORS_ALLOWED_ORIGINS",
    ];

    fn clear() {
        for key in KEYS {
            std::env::remove_var(key);
        }
    }

    /// CORS_SPEC §5/§6: an embedded host accepts the whole fleet's console
    /// origins through the registered console host pattern, and never widens
    /// into an arbitrary sub-domain wildcard.
    #[test]
    fn embedded_pipeline_policy_accepts_registered_console_hosts_only() {
        clear();
        std::env::set_var("SDKWORK_CORS_CONSOLE_HOST_LABELS", "im,server,account");
        std::env::set_var("SDKWORK_CORS_CONSOLE_HOST_SUFFIX", "-dev");
        std::env::set_var("SDKWORK_CORS_CONSOLE_HOST_SCHEMES", "http,https");
        std::env::set_var(
            "SDKWORK_CORS_ALLOWED_ORIGINS",
            "http://localhost:3910,http://127.0.0.1:3910",
        );

        let policy = iam_web_security_policy(&WebEnvironment::Dev);
        for allowed in [
            "http://im-dev.sdkwork.com",
            "https://im-dev.sdkwork.com",
            "http://server-dev.sdkwork.com",
        ] {
            policy
                .cors
                .validate_origin_value(allowed)
                .unwrap_or_else(|error| panic!("{allowed} must be allowed: {error}"));
        }
        for rejected in [
            "https://evil.example.com",
            "http://im-dev.sdkwork.com.evil.example.com",
            "http://im-dev.sdkwork.com:8443",
            "http://im.sdkwork.com",
            "http://im-test.sdkwork.com",
        ] {
            assert!(
                policy.cors.validate_origin_value(rejected).is_err(),
                "{rejected} must stay rejected"
            );
        }

        clear();
    }
}
