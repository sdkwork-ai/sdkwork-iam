package types

// Unified browser/native exchange of an OAuth authorization code for a dual-token IAM session.
type SessionExchangesCreateRequest struct {
	ClientId string `json:"clientId"`
	AuthorizationCode string `json:"authorizationCode"`
	CodeVerifier string `json:"codeVerifier"`
	RedirectUri string `json:"redirectUri"`
	Surface string `json:"surface"`
	ClientSecret string `json:"clientSecret"`
	DeviceId string `json:"deviceId"`
}
