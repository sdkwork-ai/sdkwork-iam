# @sdkwork/iam-h5-auth

H5/mobile React authentication capability for `sdkwork-iam-h5`.

- Package pattern: `sdkwork-iam-h5-auth` (`APP_H5_ARCHITECTURE_SPEC.md`)
- API surface: app-api via `@sdkwork/iam-app-sdk` through `@sdkwork/iam-service`
- Login context selection: personal login uses `loginScope=TENANT` with `organizationId=0`; organization login uses `loginScope=ORGANIZATION` with a non-zero organization id returned by appbase
- Exports: `createSdkworkIamH5AuthController`, `SdkworkIamH5AuthLoginScreen`, `SdkworkIamH5AuthLoginContextSelectionScreen`, `SdkworkIamH5AuthOAuthCallbackScreen`, `SdkworkIamH5AuthOAuthContactBindingScreen`, `IAM_H5_AUTH_ROUTES`

## Auth and OAuth namespaces

`IAM_H5_AUTH_ROUTES.loginPath` (`/auth/login`) belongs to the website's own
account surface. The provider callback is an OAuth hop, so it lives at
`IAM_H5_AUTH_ROUTES.callbackPath` (`/oauth/callback`) instead of under the auth
base path: the login screen sends that path as the provider redirect URI, and
the callback screen redeems the code against it. A host that registered a
different callback with the provider passes `oauthCallbackPath` to the screens
and to `SdkworkIamH5AuthRoutes`.

## Official-account login and account association

The WeChat provider entry is rendered from `oauth.providers.list`. When the
runtime application has an official-account binding, IAM adds the binding's
`loginScope` and `accountAssociation` to that provider row:

- `base` starts `snsapi_base` (silent); `userinfo` starts `snsapi_userinfo`
  (consent). The login screen follows the configured scope instead of always
  choosing silent.
- An OAuth identity that must be linked to an existing IAM account is answered
  with `OAUTH_PHONE_BINDING_REQUIRED` or `OAUTH_EMAIL_BINDING_REQUIRED` and no
  session. `SdkworkIamH5AuthOAuthContactBindingScreen` collects the configured
  contact plus a verification code, requests the code through the host's
  messaging client, and completes the association through
  `oauth.phoneBindingSessions` (the wire name is retained for compatibility).
- Auto-registration, silent linking on a provider-verified phone, and the
  required-proof rule are application configuration owned by the App Center and
  enforced by IAM.
- Verification-code delivery is host-injected. The deployment must provide a
  messaging client and enable the `OAUTH_PHONE_BINDING` / `OAUTH_EMAIL_BINDING`
  verification scenes; without a client the flow fails closed with an
  actionable error rather than pretending a code was sent.

## SDKWork first-party OAuth redirect

For first-party SDKWork-driven authorization, `createSdkworkIamH5OAuthRedirect`
builds a PKCE S256 authorize URL and persists the pending flow (verifier and
state only) under `sdkwork.iam.h5.sdkworkOAuthFlow.v1`;
`completeSdkworkIamH5OAuthRedirect` validates the callback state and redeems the
code through the unified `oauth.sessionExchanges.create` operation with the app
surface (`h5`/`web` for browser shells, `ios`/`android` for native wrappers).
The controller exposes the same flow as `beginSdkworkOAuthAuthorization` and
`completeSdkworkOAuthCallback`, and clears the callback query parameters after
processing. Hosts bind durable storage for the pending flow when the WebView can
be recreated between authorization and callback.

## Login account-scope policy

The controller exposes `getAccountScopePolicy()` over the generated IAM app
SDK's `system.iam.runtime.retrieve()` operation. The login screen prefers that
server-resolved policy over the static `runtimeConfig.accountScopePolicy`, uses
the shared `@sdkwork/iam-contracts` mode/channel resolvers, and renders no
credential form when the policy disables both login channels. Password,
verification-code, OAuth, and mini-program login inputs accept `accountType`;
the controller forwards it on the generated session request when present. See
`sdkwork-specs/IAM_LOGIN_INTEGRATION_SPEC.md` §5.0.1–§5.0.4.

Fixed-channel entrypoints are available from
`@sdkwork/iam-h5-auth/channels/personal` and
`@sdkwork/iam-h5-auth/channels/enterprise` (login and register screens, plus a
shared recovery screen). They pin `fixedAccountType` at the entrypoint and still
intersect it with the server-resolved policy, so a disabled channel renders the
unavailable state rather than being forced.

## Verification

```bash
pnpm --filter @sdkwork/iam-h5-auth typecheck
pnpm exec vitest run apps/sdkwork-iam-h5/packages/sdkwork-iam-h5-auth/tests --config vitest.config.ts --configLoader native --pool vmThreads
```
