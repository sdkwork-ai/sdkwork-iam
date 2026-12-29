/** Unified browser/native exchange of an OAuth authorization code for a dual-token IAM session. */
export interface SessionExchangesCreateRequest {
  clientId: string;
  authorizationCode: string;
  codeVerifier?: string;
  /** Registered redirect URI for the client surface; the authorization code must have been issued for this exact redirect URI. */
  redirectUri: string;
  /** Client application surface. The server validates it against the redirect URI; browser surfaces require HTTP(S) redirects and native surfaces accept custom-scheme, loopback, or HTTPS universal/app-link redirects. */
  surface?: 'web' | 'h5' | 'desktop' | 'ios' | 'android';
  clientSecret?: string;
  /** Stable opaque per-install device identity. A new login replaces only this device's previous session for the same application. */
  deviceId?: string;
}
