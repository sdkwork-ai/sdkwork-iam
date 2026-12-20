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

/// Operations administrator subject: the backend operations account that is neither the
/// platform super admin (`admin`) nor the organization manager (`manager`).
pub const DEFAULT_BOOTSTRAP_OPERATOR_USER_ID: &str = "3";
pub const DEFAULT_BOOTSTRAP_OPERATOR_USERNAME: &str = "operator";
pub const DEFAULT_BOOTSTRAP_OPERATOR_DISPLAY_NAME: &str = "Operations Administrator";
pub const DEFAULT_BOOTSTRAP_OPERATOR_EMAIL: &str = "operator@sdkwork.com";

/// Application publisher subject: the canonical release-workflow account that publishes
/// application download-catalog data through the Deployments backend.
pub const DEFAULT_BOOTSTRAP_PUBLISHER_USER_ID: &str = "4";
pub const DEFAULT_BOOTSTRAP_PUBLISHER_USERNAME: &str = "publisher";
pub const DEFAULT_BOOTSTRAP_PUBLISHER_DISPLAY_NAME: &str = "App Publisher";
pub const DEFAULT_BOOTSTRAP_PUBLISHER_EMAIL: &str = "publisher@sdkwork.com";
