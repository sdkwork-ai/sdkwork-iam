use serde::{Deserialize, Serialize};

/// One role binding. Tenant and organization identity come from the authenticated context; roleId is immutable after creation and delete revokes rather than removes the row.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct IamRoleBinding {
    pub id: String,

    #[serde(rename = "tenantId")]
    pub tenant_id: String,

    #[serde(rename = "organizationId")]
    pub organization_id: String,

    #[serde(rename = "roleId")]
    pub role_id: String,

    #[serde(rename = "roleCode")]
    pub role_code: String,

    #[serde(rename = "principalKind")]
    pub principal_kind: String,

    #[serde(rename = "principalId")]
    pub principal_id: String,

    /// Resolved user display name for this binding page, or null when unavailable.
    #[serde(rename = "principalDisplayName")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_display_name: Option<String>,

    /// Resolved user login name for this binding page, or null when unavailable.
    #[serde(rename = "principalUsername")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_username: Option<String>,

    #[serde(rename = "scopeKind")]
    pub scope_kind: String,

    #[serde(rename = "scopeId")]
    pub scope_id: String,

    pub effect: String,

    pub status: String,

    #[serde(rename = "dataScopeKind")]
    pub data_scope_kind: String,

    /// Inclusive RFC3339 start instant, or null for no lower bound.
    #[serde(rename = "effectiveFrom")]
    pub effective_from: String,

    /// Exclusive RFC3339 end instant, or null for no upper bound.
    #[serde(rename = "effectiveTo")]
    pub effective_to: String,
}
