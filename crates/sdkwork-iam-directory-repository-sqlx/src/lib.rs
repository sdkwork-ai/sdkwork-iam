pub mod organization_directory;
mod organization_management_scope;

pub use organization_directory::{
    IamDepartmentMemberRecord, IamDirectoryError, IamDirectoryFuture,
    IamOrganizationDepartmentRecord, IamOrganizationDirectory, IamOrganizationMemberQuery,
    IamOrganizationMemberRecord, IamOrganizationRecord, SqlxIamOrganizationDirectory,
    organization_capability, organization_role_allows,
};
pub use organization_management_scope::{
    IamScopedOrganizationDepartment, IamScopedOrganizationMember,
};
pub use sdkwork_iam_context_service::{ManagementScope, ManagementScopeDecision};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IamTables;

impl IamTables {
    pub const TENANT: &'static str = "iam_tenant";
    pub const TENANT_MEMBER: &'static str = "iam_tenant_member";
    pub const TENANT_SIGNING_KEY: &'static str = "iam_tenant_signing_key";
    pub const ORGANIZATION: &'static str = "iam_organization";
    pub const ORGANIZATION_CLOSURE: &'static str = "iam_organization_closure";
    pub const ORGANIZATION_MEMBERSHIP: &'static str = "iam_organization_membership";
    pub const DEPARTMENT: &'static str = "iam_department";
    pub const DEPARTMENT_CLOSURE: &'static str = "iam_department_closure";
    pub const DEPARTMENT_ASSIGNMENT: &'static str = "iam_department_assignment";
    pub const POSITION: &'static str = "iam_position";
    pub const POSITION_ASSIGNMENT: &'static str = "iam_position_assignment";
    pub const USER: &'static str = "iam_user";
    pub const USER_IDENTITY: &'static str = "iam_user_identity";
    pub const USER_PERSONA: &'static str = "iam_user_persona";
    pub const PERSONA_ROLE: &'static str = "iam_persona_role";
    pub const PERSONA_INTEREST: &'static str = "iam_persona_interest";
    pub const CREDENTIAL: &'static str = "iam_credential";
    pub const PASSWORD_HISTORY: &'static str = "iam_password_history";
    pub const SESSION: &'static str = "iam_session";
    pub const MFA_FACTOR: &'static str = "iam_mfa_factor";
    pub const DEVICE: &'static str = "iam_device";
    pub const ROLE: &'static str = "iam_role";
    pub const ROLE_TRANSLATION: &'static str = "iam_role_translation";
    pub const ROLE_MENU_POLICY: &'static str = "iam_role_menu_policy";
    pub const ROLE_BINDING: &'static str = "iam_role_binding";
    pub const PERMISSION: &'static str = "iam_permission";
    pub const PERMISSION_TRANSLATION: &'static str = "iam_permission_translation";
    pub const PERMISSION_RESOURCE: &'static str = "iam_permission_resource";
    pub const PERMISSION_RESOURCE_TRANSLATION: &'static str = "iam_permission_resource_translation";
    pub const PERMISSION_GROUP: &'static str = "iam_permission_group";
    pub const PERMISSION_GROUP_TRANSLATION: &'static str = "iam_permission_group_translation";
    pub const POLICY: &'static str = "iam_policy";
    pub const LOGIN_BINDING_REQUIREMENT: &'static str = "iam_login_binding_requirement";
    pub const ROLE_PERMISSION: &'static str = "iam_role_permission";
    pub const API_KEY: &'static str = "iam_api_key";
    pub const SECURITY_EVENT: &'static str = "iam_security_event";
    pub const AUDIT_EVENT: &'static str = "iam_audit_event";
    pub const AUTHZ_EPOCH: &'static str = "iam_authz_epoch";
    pub const OAUTH_PROVIDER_CATALOG: &'static str = "iam_oauth_provider_catalog";
    pub const OAUTH_INTEGRATION: &'static str = "iam_oauth_integration";
    pub const OAUTH_CLIENT: &'static str = "iam_oauth_client";
    pub const OAUTH_SECRET: &'static str = "iam_oauth_secret";
    pub const OAUTH_SURFACE: &'static str = "iam_oauth_surface";
    pub const OAUTH_FLOW_CONFIG: &'static str = "iam_oauth_flow_config";
    pub const OAUTH_SCOPE_PROFILE: &'static str = "iam_oauth_scope_profile";
    pub const OAUTH_CLAIM_MAPPING: &'static str = "iam_oauth_claim_mapping";
    pub const OAUTH_POLICY: &'static str = "iam_oauth_policy";
    pub const OAUTH_TENANT_BINDING: &'static str = "iam_oauth_tenant_binding";
    pub const OAUTH_OPERATOR_PLATFORM: &'static str = "iam_oauth_operator_platform";
    pub const OAUTH_RESOURCE_ACCOUNT: &'static str = "iam_oauth_resource_account";
    pub const OAUTH_RESOURCE_AUTHORIZATION: &'static str = "iam_oauth_resource_authorization";
    pub const OAUTH_WEBHOOK_CONFIG: &'static str = "iam_oauth_webhook_config";
    pub const OAUTH_OPERATIONAL_RESOURCE: &'static str = "iam_oauth_operational_resource";
    pub const OAUTH_AUTHORIZATION_STATE: &'static str = "iam_oauth_authorization_state";
    pub const OAUTH_ACCOUNT_LINK: &'static str = "iam_oauth_account_link";
    pub const OAUTH_GRANT: &'static str = "iam_oauth_grant";
    pub const OAUTH_CALLBACK_EVENT: &'static str = "iam_oauth_callback_event";
    pub const OAUTH_AUTHORIZER_INBOX: &'static str = "iam_oauth_authorizer_inbox";
    pub const OAUTH_CHANNEL_CALLBACK_EVENT: &'static str = "iam_oauth_channel_callback_event";
    pub const OAUTH_DIAGNOSTIC_RUN: &'static str = "iam_oauth_diagnostic_run";
    pub const OAUTH_SCAN_LOGIN_CONFIG: &'static str = "iam_oauth_scan_login_config";
    pub const EPHEMERAL_ARTIFACT: &'static str = "iam_ephemeral_artifact";
    pub const APPLICATION_INSTALLATION: &'static str = "iam_application_installation";
    pub const APPLICATION_INSTALLATION_ENVIRONMENT: &'static str =
        "iam_application_installation_environment";
    pub const APPLICATION_INSTALLATION_CREDENTIAL: &'static str =
        "iam_application_installation_credential";
    pub const MODULE_REGISTRY_ENTRY: &'static str = "iam_module_registry_entry";
    pub const MODULE_REGISTRY_SNAPSHOT: &'static str = "iam_module_registry_snapshot";
    pub const CATALOG_MATERIALIZATION: &'static str = "iam_catalog_materialization";
    pub const GROUP: &'static str = "iam_group";
    pub const GROUP_MEMBER: &'static str = "iam_group_member";
    pub const SERVICE_ACCOUNT: &'static str = "iam_service_account";
    pub const SERVICE_ACCOUNT_CREDENTIAL: &'static str = "iam_service_account_credential";
    pub const PROVIDER_ACCOUNT: &'static str = "iam_provider_account";
    pub const PROVIDER_CREDENTIAL: &'static str = "iam_provider_credential";
    pub const ROLE_EXCLUSION: &'static str = "iam_role_exclusion";
    pub const APPLICATION_ENTERPRISE_ORDER: &'static str = "iam_application_enterprise_order";
    pub const APPLICATION_ENTERPRISE_ORDER_LINK: &'static str =
        "iam_application_enterprise_order_link";
    pub const APPLICATION_ENTERPRISE_SEAT: &'static str = "iam_application_enterprise_seat";
    pub const APPLICATION_ENTERPRISE_ORDER_EVENT: &'static str =
        "iam_application_enterprise_order_event";
    pub const APPLICATION_ENTERPRISE_SEAT_POLICY: &'static str =
        "iam_application_enterprise_seat_policy";
    pub const APPLICATION_ENTERPRISE_SEAT_BLACKLIST: &'static str =
        "iam_application_enterprise_seat_blacklist";
    pub const ENTERPRISE_CERTIFICATION: &'static str = "iam_enterprise_certification";
    pub const ENTERPRISE_CERTIFICATION_EVIDENCE: &'static str =
        "iam_enterprise_certification_evidence";
    pub const ORGANIZATION_REPRESENTATIVE: &'static str = "iam_organization_representative";
    pub const INVITE_POLICY: &'static str = "iam_invite_policy";
    pub const INVITE_CODE: &'static str = "iam_invite_code";
    pub const INVITE_BINDING: &'static str = "iam_invite_binding";
    pub const INVITE_CAMPAIGN: &'static str = "iam_invite_campaign";
    pub const INVITE_REWARD_RULE: &'static str = "iam_invite_reward_rule";
    pub const INVITE_REWARD_GRANT: &'static str = "iam_invite_reward_grant";
    pub const OFFICIAL_ACCOUNT_MESSAGE: &'static str = "iam_official_account_message";
    pub const APPLICATION_LOGIN_POLICY: &'static str = "iam_application_login_policy";
    pub const APPLICATION_SSO_LOGIN_POLICY: &'static str = "iam_application_sso_login_policy";
    pub const INDUSTRY: &'static str = "iam_industry";
    pub const DEPARTMENT_TEMPLATE: &'static str = "iam_department_template";
    pub const DEPARTMENT_TEMPLATE_NODE: &'static str = "iam_department_template_node";
    pub const ROLE_TEMPLATE: &'static str = "iam_role_template";
    pub const ROLE_TEMPLATE_ITEM: &'static str = "iam_role_template_item";
}

pub fn iam_database_tables() -> Vec<&'static str> {
    vec![
        IamTables::TENANT,
        IamTables::TENANT_MEMBER,
        IamTables::TENANT_SIGNING_KEY,
        IamTables::ORGANIZATION,
        IamTables::ORGANIZATION_CLOSURE,
        IamTables::ORGANIZATION_MEMBERSHIP,
        IamTables::DEPARTMENT,
        IamTables::DEPARTMENT_CLOSURE,
        IamTables::DEPARTMENT_ASSIGNMENT,
        IamTables::POSITION,
        IamTables::POSITION_ASSIGNMENT,
        IamTables::USER,
        IamTables::USER_IDENTITY,
        IamTables::CREDENTIAL,
        IamTables::PASSWORD_HISTORY,
        IamTables::SESSION,
        IamTables::MFA_FACTOR,
        IamTables::DEVICE,
        IamTables::ROLE,
        IamTables::ROLE_TRANSLATION,
        IamTables::ROLE_MENU_POLICY,
        IamTables::ROLE_BINDING,
        IamTables::PERMISSION,
        IamTables::PERMISSION_TRANSLATION,
        IamTables::PERMISSION_RESOURCE,
        IamTables::PERMISSION_RESOURCE_TRANSLATION,
        IamTables::PERMISSION_GROUP,
        IamTables::PERMISSION_GROUP_TRANSLATION,
        IamTables::POLICY,
        IamTables::LOGIN_BINDING_REQUIREMENT,
        IamTables::ROLE_PERMISSION,
        IamTables::API_KEY,
        IamTables::SECURITY_EVENT,
        IamTables::AUDIT_EVENT,
        IamTables::AUTHZ_EPOCH,
        IamTables::OAUTH_PROVIDER_CATALOG,
        IamTables::OAUTH_INTEGRATION,
        IamTables::OAUTH_CLIENT,
        IamTables::OAUTH_SECRET,
        IamTables::OAUTH_SURFACE,
        IamTables::OAUTH_FLOW_CONFIG,
        IamTables::OAUTH_SCOPE_PROFILE,
        IamTables::OAUTH_CLAIM_MAPPING,
        IamTables::OAUTH_POLICY,
        IamTables::OAUTH_TENANT_BINDING,
        IamTables::OAUTH_OPERATOR_PLATFORM,
        IamTables::OAUTH_RESOURCE_ACCOUNT,
        IamTables::OAUTH_RESOURCE_AUTHORIZATION,
        IamTables::OAUTH_WEBHOOK_CONFIG,
        IamTables::OAUTH_OPERATIONAL_RESOURCE,
        IamTables::OAUTH_AUTHORIZATION_STATE,
        IamTables::OAUTH_ACCOUNT_LINK,
        IamTables::OAUTH_GRANT,
        IamTables::OAUTH_CALLBACK_EVENT,
        IamTables::OAUTH_DIAGNOSTIC_RUN,
        IamTables::OAUTH_SCAN_LOGIN_CONFIG,
        IamTables::OAUTH_AUTHORIZER_INBOX,
        IamTables::OAUTH_CHANNEL_CALLBACK_EVENT,
        IamTables::EPHEMERAL_ARTIFACT,
        IamTables::APPLICATION_INSTALLATION,
        IamTables::APPLICATION_INSTALLATION_ENVIRONMENT,
        IamTables::APPLICATION_INSTALLATION_CREDENTIAL,
        IamTables::MODULE_REGISTRY_ENTRY,
        IamTables::MODULE_REGISTRY_SNAPSHOT,
        IamTables::CATALOG_MATERIALIZATION,
        IamTables::GROUP,
        IamTables::GROUP_MEMBER,
        IamTables::SERVICE_ACCOUNT,
        IamTables::SERVICE_ACCOUNT_CREDENTIAL,
        IamTables::PROVIDER_ACCOUNT,
        IamTables::PROVIDER_CREDENTIAL,
        IamTables::ROLE_EXCLUSION,
        IamTables::APPLICATION_ENTERPRISE_ORDER,
        IamTables::APPLICATION_ENTERPRISE_ORDER_LINK,
        IamTables::APPLICATION_ENTERPRISE_SEAT,
        IamTables::APPLICATION_ENTERPRISE_ORDER_EVENT,
        IamTables::APPLICATION_ENTERPRISE_SEAT_POLICY,
        IamTables::APPLICATION_ENTERPRISE_SEAT_BLACKLIST,
        IamTables::USER_PERSONA,
        IamTables::PERSONA_ROLE,
        IamTables::PERSONA_INTEREST,
        IamTables::ENTERPRISE_CERTIFICATION,
        IamTables::ENTERPRISE_CERTIFICATION_EVIDENCE,
        IamTables::ORGANIZATION_REPRESENTATIVE,
        IamTables::INVITE_POLICY,
        IamTables::INVITE_CODE,
        IamTables::INVITE_BINDING,
        IamTables::INVITE_CAMPAIGN,
        IamTables::INVITE_REWARD_RULE,
        IamTables::INVITE_REWARD_GRANT,
        IamTables::OFFICIAL_ACCOUNT_MESSAGE,
        IamTables::APPLICATION_LOGIN_POLICY,
        IamTables::APPLICATION_SSO_LOGIN_POLICY,
        IamTables::INDUSTRY,
        IamTables::DEPARTMENT_TEMPLATE,
        IamTables::DEPARTMENT_TEMPLATE_NODE,
        IamTables::ROLE_TEMPLATE,
        IamTables::ROLE_TEMPLATE_ITEM,
    ]
}

/// Authoritative IAM PostgreSQL baseline DDL from application-root `database/ddl/baseline/postgres/`.
pub fn iam_database_baseline_sql() -> &'static str {
    include_str!("../../../database/ddl/baseline/postgres/0001_iam_baseline.sql")
}
