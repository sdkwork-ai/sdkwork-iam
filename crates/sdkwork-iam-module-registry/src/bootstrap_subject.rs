//! Canonical default IAM tenant and organization identifiers for database bootstrap.

pub const DEFAULT_IAM_TENANT_ID: &str = "100001";
pub const DEFAULT_IAM_TENANT_SQL_ID: i64 = 100_001;
pub const DEFAULT_IAM_TENANT_CODE: &str = "SDKWORK";
pub const DEFAULT_IAM_TENANT_NAME: &str = "SDKWork";
pub const DEFAULT_IAM_ORGANIZATION_ID: &str = "0";
pub const DEFAULT_IAM_ORGANIZATION_SQL_ID: i64 = 0;
pub const DEFAULT_IAM_ORGANIZATION_CODE: &str = "root";
pub const DEFAULT_IAM_ORGANIZATION_NAME: &str = "Root Organization";
pub const DEFAULT_IAM_ORGANIZATION_PATH: &str = "/0";
pub const DEFAULT_IAM_ORGANIZATION_KIND: &str = "team";
pub const DEFAULT_IAM_ORGANIZATION_TENANT_BOUNDARY_KIND: &str = "exclusive";
pub const DEFAULT_IAM_ORGANIZATION_DATA_BOUNDARY_KIND: &str = "tenant";
pub const DEFAULT_IAM_ORGANIZATION_VERIFICATION_STATUS: &str = "verified";
pub const DEFAULT_BOOTSTRAP_ADMIN_USER_ID: &str = "1";
pub const DEFAULT_BOOTSTRAP_ADMIN_USERNAME: &str = "admin";
pub const DEFAULT_BOOTSTRAP_ADMIN_DISPLAY_NAME: &str = "Administrator";
pub const DEFAULT_BOOTSTRAP_ADMIN_EMAIL: &str = "admin@sdkwork.com";
pub const DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_ID: &str = "100002";
pub const DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_CODE: &str = "administration";
pub const DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_NAME: &str = "SDKWork Administration";
pub const DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_PATH: &str = "/0/100002";
pub const DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_MEMBERSHIP_ID: &str = "100003";
pub const DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_ROOT_CLOSURE_ID: &str = "100004";
pub const DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_SELF_CLOSURE_ID: &str = "100005";

pub const DEFAULT_BOOTSTRAP_MANAGER_USER_ID: &str = "2";
pub const DEFAULT_BOOTSTRAP_MANAGER_USERNAME: &str = "manager";
pub const DEFAULT_BOOTSTRAP_MANAGER_DISPLAY_NAME: &str = "Manager";
pub const DEFAULT_BOOTSTRAP_MANAGER_EMAIL: &str = "manager@sdkwork.com";
pub const DEFAULT_BOOTSTRAP_MANAGER_ORGANIZATION_MEMBERSHIP_ID: &str = "100006";

/// Built-in system developer subject: the platform engineering account that
/// operates every application and bootstrap capability. Historical `operator`
/// deployments converge to this identity; it is never the generic runtime user.
pub const DEFAULT_BOOTSTRAP_DEVELOPER_USER_ID: &str = "3";
pub const DEFAULT_BOOTSTRAP_DEVELOPER_USERNAME: &str = "developer";
pub const DEFAULT_BOOTSTRAP_DEVELOPER_DISPLAY_NAME: &str = "System Developer";
pub const DEFAULT_BOOTSTRAP_DEVELOPER_EMAIL: &str = "developer@sdkwork.com";

/// Open-platform developer subject: may operate only applications owned by this
/// account and never tenant-wide applications.
pub const DEFAULT_BOOTSTRAP_OPEN_DEVELOPER_USER_ID: &str = "5";
pub const DEFAULT_BOOTSTRAP_OPEN_DEVELOPER_USERNAME: &str = "open_developer";
pub const DEFAULT_BOOTSTRAP_OPEN_DEVELOPER_DISPLAY_NAME: &str = "Open Platform Developer";
pub const DEFAULT_BOOTSTRAP_OPEN_DEVELOPER_EMAIL: &str = "open_developer@sdkwork.com";

/// Application publisher subject: the canonical release-workflow account that publishes
/// application download-catalog data through the Deployments backend.
pub const DEFAULT_BOOTSTRAP_PUBLISHER_USER_ID: &str = "4";
pub const DEFAULT_BOOTSTRAP_PUBLISHER_USERNAME: &str = "publisher";
pub const DEFAULT_BOOTSTRAP_PUBLISHER_DISPLAY_NAME: &str = "App Publisher";
pub const DEFAULT_BOOTSTRAP_PUBLISHER_EMAIL: &str = "publisher@sdkwork.com";

/// System operations subject: maintains runtime, audit and deployment operations.
pub const DEFAULT_BOOTSTRAP_OPS_USER_ID: &str = "6";
pub const DEFAULT_BOOTSTRAP_OPS_USERNAME: &str = "ops";
pub const DEFAULT_BOOTSTRAP_OPS_DISPLAY_NAME: &str = "System Operations";
pub const DEFAULT_BOOTSTRAP_OPS_EMAIL: &str = "ops@sdkwork.com";

/// Finance operator subject: manages finance, order settlement, payment channels
/// and invoices without platform administration rights.
pub const DEFAULT_BOOTSTRAP_FINANCE_USER_ID: &str = "7";
pub const DEFAULT_BOOTSTRAP_FINANCE_USERNAME: &str = "finance";
pub const DEFAULT_BOOTSTRAP_FINANCE_DISPLAY_NAME: &str = "Finance Operator";
pub const DEFAULT_BOOTSTRAP_FINANCE_EMAIL: &str = "finance@sdkwork.com";

/// Content operator subject: enters and edits content, catalog and app metadata.
pub const DEFAULT_BOOTSTRAP_CONTENT_OPERATOR_USER_ID: &str = "8";
pub const DEFAULT_BOOTSTRAP_CONTENT_OPERATOR_USERNAME: &str = "content_operator";
pub const DEFAULT_BOOTSTRAP_CONTENT_OPERATOR_DISPLAY_NAME: &str = "Content Operator";
pub const DEFAULT_BOOTSTRAP_CONTENT_OPERATOR_EMAIL: &str = "content_operator@sdkwork.com";
