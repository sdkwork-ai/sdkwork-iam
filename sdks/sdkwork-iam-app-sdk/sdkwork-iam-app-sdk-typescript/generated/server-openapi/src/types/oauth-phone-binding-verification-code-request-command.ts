/** Requests the ownership-proof verification code for a pending OAuth account association. Unlike `auth/verification_code_requests` the caller is not yet authenticated; the pending-binding ticket is the authorization. `channel` selects the configured contact channel; the endpoint name retains `phone_binding_sessions` for wire compatibility. */
export interface OauthPhoneBindingVerificationCodeRequestCommand {
  /** One-time `continuationToken` returned by the `OAUTH_PHONE_BINDING_REQUIRED` or `OAUTH_EMAIL_BINDING_REQUIRED` challenge. */
  continuationToken: string;
  /** Contact channel to prove ownership of. Omitted means `phone` for compatibility. */
  channel?: 'phone' | 'email';
  /** Phone number to prove ownership of. Required when `channel` is `phone`. */
  phone?: string;
  /** Email address to prove ownership of. Required when `channel` is `email`. */
  email?: string;
}
