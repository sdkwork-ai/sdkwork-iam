/** Completes a pending OAuth account association after the person proved ownership of the contact the application's policy configured (phone or email). Answered with the standard session payload, or with the `LOGIN_CONTEXT_SELECTION` challenge for an account that belongs to several organizations. The endpoint name retains `phone_binding_sessions` for wire compatibility; `channel` selects the configured contact channel. */
export interface OauthPhoneBindingSessionCreateCommand {
  /** One-time `continuationToken` returned by the `OAUTH_PHONE_BINDING_REQUIRED` or `OAUTH_EMAIL_BINDING_REQUIRED` challenge of an OAuth, mini-program, or official-account session exchange. */
  continuationToken: string;
  /** Contact channel whose ownership was proven. Must match the channel configured on the application binding; omitted means `phone` for compatibility. */
  channel?: 'phone' | 'email';
  /** Phone number that owns the target IAM account. Required when `channel` is `phone`. When no account owns it yet, a new account is registered for the OAuth identity if the application allows OAuth auto-registration. */
  phone?: string;
  /** Email address that owns the target IAM account. Required when `channel` is `email`. */
  email?: string;
  /** One-time verification code requested for this phone or email. */
  verificationCode: string;
  /** Originating client surface, recorded with the association. */
  surfaceCode?: string;
  /** Opaque client device identity kept from the challenge. Omit it only when the original request did not send one; the session then binds no device slot. */
  deviceId?: string;
}
