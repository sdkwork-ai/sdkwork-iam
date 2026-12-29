package types

// Requests the ownership-proof verification code for a pending OAuth account association. Unlike `auth/verification_code_requests` the caller is not yet authenticated; the pending-binding ticket is the authorization. `channel` selects the configured contact channel; the endpoint name retains `phone_binding_sessions` for wire compatibility.
type OauthPhoneBindingVerificationCodeRequestCommand struct {
	ContinuationToken string `json:"continuationToken"`
	Channel string `json:"channel"`
	Phone string `json:"phone"`
	Email string `json:"email"`
}
