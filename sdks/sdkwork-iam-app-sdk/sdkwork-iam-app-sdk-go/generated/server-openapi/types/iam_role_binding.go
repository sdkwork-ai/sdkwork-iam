package types

// One role binding. Tenant and organization identity come from the authenticated context; roleId is immutable after creation and delete revokes rather than removes the row.
type IamRoleBinding struct {
	Id string `json:"id"`
	TenantId string `json:"tenantId"`
	OrganizationId string `json:"organizationId"`
	RoleId string `json:"roleId"`
	RoleCode string `json:"roleCode"`
	PrincipalKind string `json:"principalKind"`
	PrincipalId string `json:"principalId"`
	PrincipalDisplayName string `json:"principalDisplayName"`
	PrincipalUsername string `json:"principalUsername"`
	ScopeKind string `json:"scopeKind"`
	ScopeId string `json:"scopeId"`
	Effect string `json:"effect"`
	Status string `json:"status"`
	DataScopeKind string `json:"dataScopeKind"`
	EffectiveFrom string `json:"effectiveFrom"`
	EffectiveTo string `json:"effectiveTo"`
}
