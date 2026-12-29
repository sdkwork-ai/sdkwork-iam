package types

// Completes a pending OAuth account association after the person proved ownership of the contact the application's policy configured (phone or email). Answered with the standard session payload, or with the `LOGIN_CONTEXT_SELECTION` challenge for an account that belongs to several organizations. The endpoint name retains `phone_binding_sessions` for wire compatibility; `channel` selects the configured contact channel.
type OauthPhoneBindingSessionCreateCommand struct {
	ContinuationToken string `json:"continuationToken"`
	Channel string `json:"channel"`
	Phone string `json:"phone"`
	Email string `json:"email"`
	VerificationCode string `json:"verificationCode"`
	SurfaceCode string `json:"surfaceCode"`
	DeviceId string `json:"deviceId"`
}
