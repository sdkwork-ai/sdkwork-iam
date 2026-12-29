package types


type IamOrganizationMembership struct {
	Id string `json:"id"`
	UserId string `json:"userId"`
	MembershipId string `json:"membershipId"`
	OrganizationId string `json:"organizationId"`
	TenantId string `json:"tenantId"`
	MembershipKind string `json:"membershipKind"`
	Status string `json:"status"`
	Username string `json:"username"`
	DisplayName string `json:"displayName"`
	Email string `json:"email"`
	Phone string `json:"phone"`
}
