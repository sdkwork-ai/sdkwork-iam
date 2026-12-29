package types

// Session creation command for credential login and external user-center session exchange.
type AppbaseSessionCreateCommand struct {
	GrantType string `json:"grantType"`
	Account string `json:"account"`
	Email string `json:"email"`
	Username string `json:"username"`
	Phone string `json:"phone"`
	Password string `json:"password"`
	Code string `json:"code"`
	ExternalToken string `json:"externalToken"`
	ProviderKey string `json:"providerKey"`
	TenantId string `json:"tenantId"`
	OrganizationId string `json:"organizationId"`
	LoginScope string `json:"loginScope"`
	DeviceId string `json:"deviceId"`
}
