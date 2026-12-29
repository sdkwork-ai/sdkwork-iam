//! SDKWork standard role codes, user surface, and permission matching.

use std::collections::BTreeSet;

/// Canonical standard role codes (immutable platform roles).
pub const APP_USER_ROLE_CODE: &str = "app_user";
pub const APP_CREATOR_ROLE_CODE: &str = "app_creator";
pub const APP_GUEST_ROLE_CODE: &str = "app_guest";
pub const ORG_ADMIN_ROLE_CODE: &str = "org_admin";
pub const ORG_ASSISTANT_ROLE_CODE: &str = "org_assistant";
pub const ORG_AUDITOR_ROLE_CODE: &str = "org_auditor";
pub const ORG_FINANCE_ROLE_CODE: &str = "org_finance";
pub const ORG_OPERATIONS_ROLE_CODE: &str = "org_operations";
pub const ORG_SEAT_ADMIN_ROLE_CODE: &str = "org_seat_admin";
pub const ORG_TEAM_SEAT_ADMIN_ROLE_CODE: &str = "org_team_seat_admin";
pub const ORG_MERCHANT_ADMIN_ROLE_CODE: &str = "org_merchant_admin";
pub const ORG_COMMERCE_OPERATOR_ROLE_CODE: &str = "org_commerce_operator";
pub const ORG_MARKETING_OPERATOR_ROLE_CODE: &str = "org_marketing_operator";
pub const ORG_CUSTOMER_SERVICE_ROLE_CODE: &str = "org_customer_service";
pub const ORG_CONTENT_CREATOR_ROLE_CODE: &str = "org_content_creator";
pub const ORG_LIVE_HOST_ROLE_CODE: &str = "org_live_host";
pub const ORG_MODERATOR_ROLE_CODE: &str = "org_moderator";
pub const ORG_AI_OPERATOR_ROLE_CODE: &str = "org_ai_operator";
pub const ORG_DATA_ANALYST_ROLE_CODE: &str = "org_data_analyst";
pub const PLATFORM_SYSTEM_ADMIN_ROLE_CODE: &str = "platform_system_admin";
pub const PLATFORM_SUPER_ADMIN_ROLE_CODE: &str = "platform_super_admin";
pub const PLATFORM_DEVELOPER_ROLE_CODE: &str = "platform_developer";
pub const OPEN_PLATFORM_DEVELOPER_ROLE_CODE: &str = "open_platform_developer";
pub const PLATFORM_OPS_ROLE_CODE: &str = "platform_ops";
pub const PLATFORM_FINANCE_ROLE_CODE: &str = "platform_finance";
pub const PLATFORM_CONTENT_OPERATOR_ROLE_CODE: &str = "platform_content_operator";
pub const PLATFORM_SECURITY_ADMIN_ROLE_CODE: &str = "platform_security_admin";
pub const PLATFORM_AUDITOR_ROLE_CODE: &str = "platform_auditor";
pub const PLATFORM_SUPPORT_ROLE_CODE: &str = "platform_support";
pub const PLATFORM_COMMERCE_OPERATOR_ROLE_CODE: &str = "platform_commerce_operator";
pub const PLATFORM_MEDIA_OPERATOR_ROLE_CODE: &str = "platform_media_operator";
pub const PLATFORM_MODERATOR_ROLE_CODE: &str = "platform_moderator";
pub const PLATFORM_AI_OPERATOR_ROLE_CODE: &str = "platform_ai_operator";
pub const PLATFORM_DATA_ANALYST_ROLE_CODE: &str = "platform_data_analyst";

/// Deprecated alias kept for one migration generation.
pub const LEGACY_OWNER_ROLE_CODE: &str = "owner";

pub const IAM_STANDARD_ROLE_CODES: &[&str] = &[
    APP_USER_ROLE_CODE,
    APP_CREATOR_ROLE_CODE,
    APP_GUEST_ROLE_CODE,
    ORG_ADMIN_ROLE_CODE,
    ORG_ASSISTANT_ROLE_CODE,
    ORG_AUDITOR_ROLE_CODE,
    ORG_FINANCE_ROLE_CODE,
    ORG_OPERATIONS_ROLE_CODE,
    ORG_SEAT_ADMIN_ROLE_CODE,
    ORG_TEAM_SEAT_ADMIN_ROLE_CODE,
    ORG_MERCHANT_ADMIN_ROLE_CODE,
    ORG_COMMERCE_OPERATOR_ROLE_CODE,
    ORG_MARKETING_OPERATOR_ROLE_CODE,
    ORG_CUSTOMER_SERVICE_ROLE_CODE,
    ORG_CONTENT_CREATOR_ROLE_CODE,
    ORG_LIVE_HOST_ROLE_CODE,
    ORG_MODERATOR_ROLE_CODE,
    ORG_AI_OPERATOR_ROLE_CODE,
    ORG_DATA_ANALYST_ROLE_CODE,
    PLATFORM_SYSTEM_ADMIN_ROLE_CODE,
    PLATFORM_SUPER_ADMIN_ROLE_CODE,
    PLATFORM_DEVELOPER_ROLE_CODE,
    OPEN_PLATFORM_DEVELOPER_ROLE_CODE,
    PLATFORM_OPS_ROLE_CODE,
    PLATFORM_FINANCE_ROLE_CODE,
    PLATFORM_CONTENT_OPERATOR_ROLE_CODE,
    PLATFORM_SECURITY_ADMIN_ROLE_CODE,
    PLATFORM_AUDITOR_ROLE_CODE,
    PLATFORM_SUPPORT_ROLE_CODE,
    PLATFORM_COMMERCE_OPERATOR_ROLE_CODE,
    PLATFORM_MEDIA_OPERATOR_ROLE_CODE,
    PLATFORM_MODERATOR_ROLE_CODE,
    PLATFORM_AI_OPERATOR_ROLE_CODE,
    PLATFORM_DATA_ANALYST_ROLE_CODE,
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IamRoleSurface {
    App,
    Organization,
    Platform,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IamStandardRoleDefinition {
    pub code: &'static str,
    pub name: &'static str,
    pub surface: IamRoleSurface,
}

pub const IAM_STANDARD_ROLE_DEFINITIONS: &[IamStandardRoleDefinition] = &[
    IamStandardRoleDefinition {
        code: APP_USER_ROLE_CODE,
        name: "App User",
        surface: IamRoleSurface::App,
    },
    IamStandardRoleDefinition {
        code: APP_CREATOR_ROLE_CODE,
        name: "App Creator",
        surface: IamRoleSurface::App,
    },
    IamStandardRoleDefinition {
        code: APP_GUEST_ROLE_CODE,
        name: "App Guest",
        surface: IamRoleSurface::App,
    },
    IamStandardRoleDefinition {
        code: ORG_ADMIN_ROLE_CODE,
        name: "Organization Admin",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_ASSISTANT_ROLE_CODE,
        name: "Organization Assistant",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_AUDITOR_ROLE_CODE,
        name: "Organization Auditor",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_FINANCE_ROLE_CODE,
        name: "Organization Finance",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_OPERATIONS_ROLE_CODE,
        name: "Organization Operations",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_SEAT_ADMIN_ROLE_CODE,
        name: "Seat Administrator",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_TEAM_SEAT_ADMIN_ROLE_CODE,
        name: "Team Seat Administrator",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_MERCHANT_ADMIN_ROLE_CODE,
        name: "Organization Merchant Admin",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_COMMERCE_OPERATOR_ROLE_CODE,
        name: "Organization Commerce Operator",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_MARKETING_OPERATOR_ROLE_CODE,
        name: "Organization Marketing Operator",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_CUSTOMER_SERVICE_ROLE_CODE,
        name: "Organization Customer Service",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_CONTENT_CREATOR_ROLE_CODE,
        name: "Organization Content Creator",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_LIVE_HOST_ROLE_CODE,
        name: "Organization Live Host",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_MODERATOR_ROLE_CODE,
        name: "Organization Moderator",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_AI_OPERATOR_ROLE_CODE,
        name: "Organization AI Operator",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: ORG_DATA_ANALYST_ROLE_CODE,
        name: "Organization Data Analyst",
        surface: IamRoleSurface::Organization,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_SYSTEM_ADMIN_ROLE_CODE,
        name: "Platform System Admin",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_SUPER_ADMIN_ROLE_CODE,
        name: "Platform Super Admin",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_DEVELOPER_ROLE_CODE,
        name: "System Developer",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: OPEN_PLATFORM_DEVELOPER_ROLE_CODE,
        name: "Open Platform Developer",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_OPS_ROLE_CODE,
        name: "System Operations",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_FINANCE_ROLE_CODE,
        name: "Finance Operator",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_CONTENT_OPERATOR_ROLE_CODE,
        name: "Content Operator",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_SECURITY_ADMIN_ROLE_CODE,
        name: "Platform Security Admin",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_AUDITOR_ROLE_CODE,
        name: "Platform Auditor",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_SUPPORT_ROLE_CODE,
        name: "Platform Support",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_COMMERCE_OPERATOR_ROLE_CODE,
        name: "Platform Commerce Operator",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_MEDIA_OPERATOR_ROLE_CODE,
        name: "Platform Media Operator",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_MODERATOR_ROLE_CODE,
        name: "Platform Moderator",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_AI_OPERATOR_ROLE_CODE,
        name: "Platform AI Operator",
        surface: IamRoleSurface::Platform,
    },
    IamStandardRoleDefinition {
        code: PLATFORM_DATA_ANALYST_ROLE_CODE,
        name: "Platform Data Analyst",
        surface: IamRoleSurface::Platform,
    },
];

/// User surface flags — not roles; derived from tenant/org membership.
#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct IamUserSurface {
    pub app: bool,
    pub organization_member: bool,
}

impl IamUserSurface {
    pub fn authenticated_app_user() -> Self {
        Self {
            app: true,
            organization_member: false,
        }
    }

    pub fn can_access_backend_api(&self) -> bool {
        self.organization_member
    }
}

pub fn is_standard_role_code(code: &str) -> bool {
    let normalized = normalize_code(code);
    IAM_STANDARD_ROLE_CODES
        .iter()
        .any(|candidate| normalize_code(candidate) == normalized)
}

/// Returns true when `granted` authorizes `required` (exact, `*`, `domain.*`, `*.action`).
pub fn permission_matches(granted: &str, required: &str) -> bool {
    let granted = normalize_code(granted);
    let required = normalize_code(required);
    if granted.is_empty() || required.is_empty() {
        return false;
    }
    if granted == "*" || granted == required {
        return true;
    }
    if let Some(prefix) = granted.strip_suffix(".*") {
        let prefix = prefix.trim_end_matches('.');
        return required == prefix || required.starts_with(&format!("{prefix}."));
    }
    if let Some(action) = granted.strip_prefix("*.") {
        let action = action.trim_start_matches('.');
        return required.split('.').next_back() == Some(action);
    }
    false
}

pub fn has_permission_in_scope(granted_codes: &[String], required: &str) -> bool {
    granted_codes
        .iter()
        .any(|granted| permission_matches(granted, required))
}

/// Expand grant patterns against a permission catalog code list.
pub fn expand_permission_patterns(patterns: &[&str], catalog_codes: &[&str]) -> Vec<String> {
    let mut expanded = BTreeSet::new();
    for pattern in patterns {
        let normalized = normalize_code(pattern);
        if normalized.is_empty() {
            continue;
        }
        if normalized == "*" {
            expanded.extend(catalog_codes.iter().map(|code| normalize_code(code)));
            expanded.insert("*".to_string());
            continue;
        }
        if let Some(prefix) = normalized.strip_suffix(".*") {
            let prefix = prefix.trim_end_matches('.');
            for code in catalog_codes {
                let code = normalize_code(code);
                if code == prefix || code.starts_with(&format!("{prefix}.")) {
                    expanded.insert(code);
                }
            }
            continue;
        }
        if let Some(action) = normalized.strip_prefix("*.") {
            let action = action.trim_start_matches('.');
            for code in catalog_codes {
                let code = normalize_code(code);
                if code.split('.').next_back() == Some(action) {
                    expanded.insert(code);
                }
            }
            continue;
        }
        expanded.insert(normalized);
    }
    expanded.into_iter().collect()
}

fn normalize_code(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_domain_grant_matches_nested_permission() {
        assert!(permission_matches("iam.*", "iam.users.read"));
        assert!(!permission_matches("iam.*", "commerce.orders.read"));
    }

    #[test]
    fn action_wildcard_matches_read_permissions() {
        assert!(permission_matches("*.read", "commerce.orders.read"));
        assert!(!permission_matches("*.read", "commerce.orders.manage"));
    }

    #[test]
    fn global_wildcard_matches_everything() {
        assert!(permission_matches("*", "system.settings.manage"));
    }

    #[test]
    fn seat_administrator_is_a_standard_organization_role() {
        assert!(is_standard_role_code(ORG_SEAT_ADMIN_ROLE_CODE));
        let definition = IAM_STANDARD_ROLE_DEFINITIONS
            .iter()
            .find(|definition| definition.code == ORG_SEAT_ADMIN_ROLE_CODE)
            .expect("seat administrator standard role definition");
        assert_eq!(definition.surface, IamRoleSurface::Organization);
        assert_eq!(definition.name, "Seat Administrator");
    }

    #[test]
    fn expand_patterns_resolves_domain_wildcard() {
        let catalog = ["iam.users.read", "commerce.orders.read"];
        let expanded = expand_permission_patterns(&["iam.*"], &catalog);
        assert!(expanded.contains(&"iam.users.read".to_string()));
        assert!(!expanded.contains(&"commerce.orders.read".to_string()));
    }
}
