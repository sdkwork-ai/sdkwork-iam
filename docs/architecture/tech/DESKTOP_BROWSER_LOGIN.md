# Desktop Browser Login And Deep Link Hand-Off

Status: implemented design note for the SDKWork IAM desktop (Electron/Tauri) browser-login flow. Authority remains with the global specs (`IAM_OAUTH_SPEC.md`, `IAM_LOGIN_INTEGRATION_SPEC.md`, `DESKTOP_APP_ARCHITECTURE_SPEC.md`); this document is narrative and does not restate their rules.

## Goal

A desktop application (Electron or Tauri shell) must never render its own login UI. Clicking the login entry in the desktop app hands the flow to the system browser, where the full hosted web experience runs — login, registration, and password reset — regardless of where the flow started. After success the browser shows a login-success page and hands the session proof back to the desktop app through a deep link.

## Flow

```text
┌────────────┐ 1. open system browser                        ┌──────────────────────┐
│ Desktop app │ ───────────────────────────────────────────▶ │ IAM hosted login page │
│ (login UI)  │  GET /iam/oauth/authorize                 │ /oauth/login          │
└─────┬──────┘    response_type=code                         │ login / register /    │
      │                                 client_id=<app_id>   │ forgot password       │
      │                                 redirect_uri=        └──────────┬───────────┘
      │                                   sdkwork-iam://auth/callback   2. any web method
      │                                 code_challenge (S256)             (login context
      │                                 state                              selection included)
      │                                                                   ▼
      │                                              POST /app/v3/api/oauth/authorizations/
      │                                              {authorizationStateId}/completions
      │                                                       │
      │ 4. OS routes the deep link                            ▼
      │ ◀────────────────────────────── 3. browser lands on /oauth/desktop/launch
┌─────┴──────┐                                   (login-success page) which hands the
│ Desktop app │                                   redirect URL to the OS
│ receives    │
│ code+state  │  5. redeem: POST /app/v3/api/oauth/session_exchanges
└─────┬──────┘     { clientId, authorizationCode, codeVerifier, redirectUri }
      │             → standard SdkworkAuthSession (authToken + accessToken
      ▼              + refreshToken), same shape as every other login surface
  desktop app session bridge / token manager → logged in
```

Security properties (per `IAM_OAUTH_SPEC.md` section 7):

- The desktop app is a **public OAuth client**: `client_id` is the tenant application `app_id`, the redirect URI is a private-use scheme (for example `sdkwork-iam://auth/callback`), and PKCE S256 is mandatory.
- The authorization code is single-use, five minutes, server-side state bound to the PKCE challenge; the desktop app proves possession only with `code_verifier`.
- Tokens never travel through URLs: the deep link carries the one-time `code`, not a session.
- Deep-link redirect URIs are registered on the application's OAuth relying-party config (`runtimeConfig.oauth.relyingParty.redirectUris`); RFC 8252 loopback redirects (`http://127.0.0.1:<ephemeral-port>/…`) may be registered port-less and match on any port.

## Ownership by layer

| Concern | Owner |
| --- | --- |
| Redirect URI matching for custom schemes and loopback ports, redirect channel classification (`web` / `native`), authorization-code redemption core | `sdkwork-iam-web-adapter` (`oauth_authorization_server.rs`) |
| `POST /app/v3/api/oauth/session_exchanges` redeem endpoint (`oauth.sessionExchanges.create`, pure anonymous) | `sdkwork-routes-iam-app-api` |
| Desktop deep-link contract (scheme derivation, endpoint paths, bridge names) | `sdkwork-iam-tauri-host` crate (`desktop_login.rs`) |
| PKCE, state, callback validation, redeem via `oauth.sessionExchanges.create`, pending-flow store | `@sdkwork/iam-desktop-auth` |
| Hosted login-success page (`/oauth/desktop/launch`) and the browser-login entry on the login page | `@sdkwork/auth-pc-react` |
| OS protocol registration, deep-link routing, preload allowlist | `@sdkwork/iam-pc-electron` (Electron) / Tauri deep-link + opener plugins via `@sdkwork/iam-pc-tauri` |
| Session commit into the auth runtime | Product composition (session bridge), never the host adapter |

## Component map

- `apps/sdkwork-iam-common/packages/sdkwork-iam-desktop-auth` — flow engine (`createSdkworkIamDesktopAuthController`, `bindSdkworkDesktopSessionExchange`, `createBrowserDesktopAuthHost` fallback).
- `apps/sdkwork-iam-pc/packages/sdkwork-iam-pc-electron` — `createSdkworkElectronDeepLinkBridge` (main), `exposeSdkworkDesktopPreloadBridge` (preload, method allowlist only), `createElectronDesktopAuthHost` (renderer port).
- `apps/sdkwork-iam-pc/packages/sdkwork-iam-pc-tauri` — `createTauriDesktopAuthHost` over injected deep-link/opener plugin handles.
- `apps/sdkwork-iam-pc/packages/sdkwork-auth-pc-react` — `SdkworkAuthDesktopLaunchPage`, `desktopBrowserLogin` binding on `SdkworkAuthPage`, `SdkworkIamAuthRoutes` dispatch.

The login-success page exists for the case where the browser is in the foreground after completion: it confirms the login (a success mark plus "return to <product>") and, when the tenant has pinned an official account, shows that account's follow QR under the "follow our official account" line. The operator picks the account in the OAuth admin surface's **Follow QR** page (`/admin/iam/oauth/login-follow-qr`), which generates the account's permanent follow QR once, previews it for scanning, and saves it as the login-success QR (`iam_oauth_scan_login_config.login_follow_qr_*`, written through `iam.oauth.loginFollowQr.update`). The page reads the published image through the anonymous `GET /app/v3/api/oauth/login_follow_qr`, so neither the browser nor the page ever holds the account AppSecret; an unconfigured tenant renders the page without a QR. The page stays on screen for two seconds — long enough to read the confirmation and the QR — and then auto-attempts the deep-link navigation; it also offers a manual "open desktop app" button, renders the same hand-off as a user-activatable link for browsers that refuse a scripted custom-scheme navigation, and explains what to check when nothing opens. The link's text is copy, never the URL, so the one-time authorization code stays out of the rendered page. When the desktop app is already waiting (browser-login entry used), the same page still fires the deep link and the app-side listener completes the flow.

## Standard integration for any desktop application

The one-call entry is `createSdkworkIamDesktopAuthRuntime` in
`@sdkwork/iam-desktop-auth`. An application supplies four things — app
identity, the generated app SDK client, the host port, and a session
committer — and receives a ready-to-wire runtime:

```ts
import { createClient } from "@sdkwork/iam-app-sdk";
import {
  createSdkworkIamDesktopAuthRuntime,
} from "@sdkwork/iam-desktop-auth";
import { createElectronDesktopAuthHost } from "@sdkwork/iam-pc-electron";

const appSdkClient = createClient({ /* app config */ });
const runtime = createSdkworkIamDesktopAuthRuntime({
  appId: "sdkwork-cloudrouter",        // also the OAuth client_id
  authorizeBaseUrl: "https://iam.example.com",
  appSdkClient,
  host: createElectronDesktopAuthHost({ bridge: window.sdkworkDesktop }),
  onSession: (session) => sessionBridge.commitSession(session),
});

// login entry click:
await runtime.beginLogin();
// app bootstrap (cold start — the OS launched the app with the callback):
await runtime.completePendingCallbackFromLaunch();
```

The deep-link redirect URI derives from the application key
(`sdkwork-cloudrouter://auth/callback`); keys outside `[a-z][a-z0-9-]*` must
pass `redirectUri` explicitly.

### Integration flow per host

**Electron (`clientArchitecture: "electron"`, package
`@sdkwork/iam-pc-electron`)** — three wiring points, all inside the Electron
host package:

```ts
// 1. main process: register the scheme + collect deep links + allowlisted IPC
import { app, BrowserWindow, ipcMain, shell } from "electron";
import { createSdkworkElectronDeepLinkBridge } from "@sdkwork/iam-pc-electron";

createSdkworkElectronDeepLinkBridge({
  app, ipcMain, shell,
  scheme: "sdkwork-cloudrouter",
  getWindow: () => BrowserWindow.getAllWindows()[0] ?? null,
  // optional: allowedOpenSchemes (default ["https", scheme])
});

// 2. preload: expose exactly the bridge allowlist (no pass-through)
import { exposeSdkworkDesktopPreloadBridge } from "@sdkwork/iam-pc-electron";
exposeSdkworkDesktopPreloadBridge({ contextBridge, ipcRenderer });

// 3. renderer: the host port for the auth runtime
import { createElectronDesktopAuthHost } from "@sdkwork/iam-pc-electron";
const host = createElectronDesktopAuthHost({ bridge: window.sdkworkDesktop });
```

macOS delivers deep links through `open-url`; Windows/Linux through
`second-instance` argv — the bridge normalizes both, and the renderer only
ever sees `getInitialUrl()` / `onOpenUrl()`. `shellOpen` rejects every scheme
outside the allowlist (default `https` + the app's own scheme) before the OS
is involved. Electron security baseline applies unchanged
(`contextIsolation`, `sandbox`, preload allowlist).

Development-mode note: on Windows, `app.setAsDefaultProtocolClient(scheme)`
only routes deep links for a **packaged** executable. For unpackaged dev
runs, pass the executable path and arguments explicitly —
`app.setAsDefaultProtocolClient(scheme, { path: process.execPath, args: [path.resolve(process.argv[1])] })`
— or register the scheme once through an installer/script. macOS dev builds
need the `CFBundleURLTypes` entry in the dev app's Info.plist to receive
`open-url`.

**Tauri (`clientArchitecture: "tauri"`, package `@sdkwork/iam-pc-tauri`)** —
renderer wiring plus plugin config in the app shell's `tauri.conf.json`:

```json
{ "plugins": { "deep-link": { "desktop": { "schemes": ["sdkwork-cloudrouter"] } } } }
```

```ts
import { createTauriDesktopAuthHost } from "@sdkwork/iam-pc-tauri";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";
import { openUrl } from "@tauri-apps/plugin-opener";

const host = createTauriDesktopAuthHost({
  deepLink: { getCurrent, onOpenUrl },
  opener: { openUrl },
});
```

The Tauri CLI/installer registers the scheme with the OS from the plugin
config (NSIS/MSI on Windows, Info.plist on macOS). The Rust-side contract
lives in the `sdkwork-iam-tauri-host` crate; feature code never imports
`@tauri-apps/*` directly.

**Browser fallback (web build of the same renderer)** — no native shell:
`createBrowserDesktopAuthHost()` opens the authorize URL in a new tab and
never emits deep links. The desktop login entry simply does not render
(desktopBrowserLogin binding absent), so web behavior is unchanged.

**Custom/other hosts** — implement the three-method
`SdkworkDesktopAuthHostPort` (`openExternal`, `getInitialUrl`, `onOpenUrl`)
over whatever the shell provides (Capacitor desktop provider plugin, a custom
bridge) and pass it to the runtime. Bridge method names follow
`DESKTOP_APP_ARCHITECTURE_SPEC.md` section 5.6 (`sdkwork:deepLinks:*`,
`sdkwork:shellOpen:open`).

### Interaction sequences

1. **Fresh login (the normal path).** User clicks "Sign in with browser" in
   the desktop login page → PKCE pair + state stored → system browser opens
   the IAM authorize endpoint → OAuth login step (`/oauth/login?oauthAuthorizationStateId=…`)
   → the user signs in, registers, or resets a password — the full web
   experience, login-context selection included → completion triggers the
   hosted login-success page (`/oauth/desktop/launch`) → the page shows the
   confirmation for two seconds and then fires the deep link (with a manual
   "Open desktop app" button and guidance if nothing opens) → the desktop app
   receives `code` + `state`, validates
   them against the pending flow, redeems the code through
   `oauth.sessionExchanges.create`, and commits the standard dual-token
   session. The desktop page flips from "waiting" to logged in.
2. **Browser already signed in.** The hosted login page revalidates the stored
   session before it paints anything that assumes a visitor: the first paint is
   the session check, never the login form. A valid session then renders the
   account-choice card — the current account (name plus the product the
   authorization is for) and a "sign in with another account" action — and the
   pending authorization completes only when the account row is used. That
   action raises the normal login form, and the authorization completes through
   the form's own flow. A session that no longer holds falls back to the login
   form.
3. **Third-party provider during a desktop authorization.** If the user
   picks WeChat/GitHub/… on the hosted login page, the pending
   `oauthAuthorizationStateId` rides along the provider round-trip; after the
   provider callback creates the browser session, the callback page completes
   the pending authorization and still hands off to the desktop app.
4. **Cold start / app relaunch.** The browser finished while the desktop app
   was not running (or was launching): the pending PKCE flow is persisted in
   renderer storage (verifier plus state only), so the OS relaunches the app
   with the deep link and `completePendingCallbackFromLaunch()` during
   bootstrap redeems it without user interaction. A callback with no flow
   (expired, already redeemed, or started before persistence shipped) is
   ignored rather than reported as a failed login.
5. **Cancel.** The waiting card on the desktop login page offers "Cancel
   browser sign-in" — the pending flow is dropped and the entry returns; the
   controller stays usable.
6. **Failure handling.** Provider denial (`error=access_denied`), state
   mismatch (forged/stale deep link — the pending flow survives), flow expiry
   (10 minutes), and exchange failure (single-use code) all surface typed
   errors; every terminal failure resets the waiting state so a fresh login
   is one click away. Tokens never appear in any URL or log.
   - The pending-flow deadline is enforced while the browser is open: when
     it elapses the controller leaves the waiting state, clears the flow, and
     reports `flow-expired` through `onFlowExpired` (the runtime forwards it
     to `onError`), so the host UI never waits forever.
   - A failed hosted authorization completion is handed back through the same
     registered deep link as `error` + `error_description` + `state` (only
     when the redirect is the `<clientId>://auth/callback` shape derived from
     the request's client id). The desktop validates `state` before clearing
     the pending flow; a forged error callback cannot cancel a real login.
   - A new session replaces only the previous session of the same
     application on the same device. The redeem carries a stable per-install
     device id, so signing in on the desktop leaves the browser session that
     completed the authorization, the user's sessions in other applications,
     and another device's session intact; credential changes still revoke all
     sessions for the user.
   - Sign-out posts the stored refresh token to
     `/app/v3/api/auth/sessions/current/logout`. That public operation revokes
     the server session even after the short-lived access token expired;
     `sessions.current.delete` remains the fallback when no refresh token is
     stored. Local storage and the durable host copy are cleared in a
     `finally` block, so a network failure still signs the client out
     locally.
   - The runtime auth service refreshes the session one minute before the
     access token's `exp` and reschedules after every commit. Transient
     refresh failures (network/429/5xx) retry with capped backoff instead of
     forcing a sign-out; a 4xx rejection clears the session. Refreshes are
     serialized across tabs with the Web Locks API, so two tabs presenting the
     same rotating refresh token do not sign each other out; the loser adopts
     the winner's tokens. An explicit sign-out broadcasts through
     `BroadcastChannel` so the other tabs clear and reset immediately; a failed
     refresh is not broadcast. A rejected refresh token clears the local
     session and resets the controller to the signed-out state, so a
     long-running desktop session does not start failing every API call after
     the one-hour token lifetime.

## Auth-surface semantics

- The OAuth surfaces and the account surface are disjoint. The OAuth hosted
  paths — `/oauth/*` plus the platform's authorize entry (`/iam/oauth/authorize`
  and `/iam/v3/oauth/authorize`) — are the only ones that read
  `oauthAuthorizationStateId` or an authorization request (`isSdkworkOAuthHostedPath`).
  A page rendered anywhere else, the account surface in particular, ignores both,
  so a stray link cannot turn `/auth/login` into an OAuth step.
- `resolveAuthAccess` never bounces the OAuth protocol routes
  (`/oauth/callback`, `/oauth/desktop/launch`) to the app home: the browser is
  authenticated when it lands there, and every account route still redirects
  away as before. A host that guards its own auth mount needs no hand-off
  exemption, because the OAuth routes live outside that mount.
- `AuthPage` never paints the login form before the stored session is
  revalidated: the first paint is the session-check card while `bootstrap()`
  answers (bounded by `SESSION_CHECK_BUDGET_MS`, so a stalled endpoint releases
  the form instead of withholding it). On the OAuth login step, an authenticated
  browser with a pending `oauthAuthorizationStateId` gets the account-choice card
  (`SdkworkAuthAccountChoice`) instead of a second login form, and the
  authorization completes only from that card's account row; its
  "sign in with another account" action switches the page to the login form.
  A failed completion keeps the card (and reports the failure through a toast)
  so the choice can be retried.
- `SdkworkAuthDesktopLaunchPage` fetches the follow QR through the controller's
  `getLoginFollowQr()` once on mount; the read is best-effort, so a missing or
  failed QR never delays or fails the hand-off.
- The hosted auth surfaces render one shared product header
  (`SdkworkAuthSurfaceHeader`): the host brand, and the signed-in account menu
  with sign-out whenever the browser has a session. The account-choice and
  session-check cards render it, so an already signed-in browser can add the
  app to a different account (sign out, sign in again, and the pending
  authorization still completes) without leaving the authorization page.
- The platform's OAuth entry page (`CloudRouterAppAuthorizeEntry`) never renders
  a login form of its own: a valid authorization request renders the hosted IAM
  auth surface in place on the entry route, and only an invalid or incomplete
  link renders the entry's branded failure card. The hosted page creates the
  pending authorization state lazily — at the moment the browser signs in (or
  confirms the account) — because the platform's standalone gateway composes
  the IAM app-api (`/app/v3/api`), not the open-api authorize endpoint
  (`/iam/v3/api`). An anonymous visitor therefore reaches the login form
  immediately, and a signed-in browser reaches the account choice. A
  third-provider sign-in creates the state before the provider round-trip, so
  the callback still carries `oauthAuthorizationStateId`. A state created by
  the IAM authorization server (the `<loginBase>/login?oauthAuthorizationStateId=…`
  redirect, or an already-issued link) keeps the original behaviour.
- `AuthOAuthCallbackPage` keeps the component mounted when a threaded
  `oauthAuthorizationStateId` is present (the authenticated Navigate is
  suppressed until the pending authorization completes and the hand-off
  runs).
- `SdkworkIamDesktopAuthController.cancelLogin()` abandons a waiting flow
  without destroying the controller; `dispose()` is final teardown. A failed
  session exchange resets the flow (the authorization code is single-use, so
  retrying with the same code can never succeed) and the user starts a fresh
  browser login with one click.

## Hosted-login deployment requirements

The authorize endpoint redirects the browser to
`<SDKWORK_IAM_LOGIN_BASE_URL>/login?oauthAuthorizationStateId=…`. A deployment
that hosts the login pages on its platform origin sets that variable (for
example `https://platform.birdcoder.com/auth`); the built-in default (`/auth`,
a relative path) resolves against the API origin and only suits a deployment
that serves the login pages there. `SDKWORK_IAM_OAUTH_ISSUER` must name the
public IAM origin, because the discovery document advertises
`<issuer>/iam/v3/oauth/authorize` and the token/userinfo endpoints.

A platform gateway composes the IAM open-api under `/iam/v3/api` (its
`dependency_surfaces` open prefix), so the hosted entry on the platform origin
forwards the browser to `/iam/v3/api/oauth/authorize`; that route is declared
`public` by the IAM open manifest. The versionless `/iam/oauth/authorize` is
the address the application opens on the platform (the platform also answers
the legacy `/iam/v3/oauth/authorize` spelling), and it stays a platform entry
rather than a gateway route; discovery keeps advertising the versioned IAM
open-api path for server-to-server deployments.

Authorization errors follow RFC 6749 section 4.1.2.1: once the client and its
redirect URI are trusted, the error returns to that URI with `error` and the
request `state`; an unregistered redirect URI keeps a local error. That local
error body is a Problem+json superset that also carries `error` /
`error_description`, so a platform gateway preserves the OAuth error instead of
replacing it with a generic `40002 Malformed request`.

## Registration requirements for a desktop client

1. Tenant application `app_id` with `runtimeConfig.oauth.relyingParty = { enabled: true, clientId: "<brand client id>", confidential: false, redirectUris: ["<scheme>://auth/callback"], allowedScopes: ["openid", "profile", "offline_access"] }` — register through the PC admin relying-party surface (`iam.tenantApplications.management.update`) or declare `oauth.relyingParty` in `agent.app.config.json` so the embedded bootstrap registers it when the auto-registration policy allows the lifecycle. `clientId` may be omitted; it then equals `app_id`.
2. OS-level protocol registration for the scheme: Electron `setAsDefaultProtocolClient` (inside `createSdkworkElectronDeepLinkBridge`); Tauri deep-link plugin `desktop.schemes` config.
3. The scheme must derive from the app key (lowercase letters, digits, `-`); `normalize_deep_link_scheme` in `sdkwork-iam-tauri-host` and `deriveSdkworkDesktopRedirectUri` in `@sdkwork/iam-desktop-auth` enforce the same rules on both sides.

### Integration checklist for a new desktop application

- [ ] Tenant application registered as a public OAuth relying party with the deep-link redirect URI (and, if used, an RFC 8252 loopback URI).
- [ ] Host package chosen (`@sdkwork/iam-pc-electron` or `@sdkwork/iam-pc-tauri`), scheme registered with the OS.
- [ ] `createSdkworkIamDesktopAuthRuntime` wired with the generated app SDK client and the product session bridge as `onSession`.
- [ ] `completePendingCallbackFromLaunch()` called during app bootstrap.
- [ ] Desktop login entry rendered by passing the `desktopBrowserLogin` binding to `SdkworkAuthPage` / `SdkworkIamAuthRoutes`.
- [ ] Logout clears the product session and any host secure storage (spec section 10 of `IAM_LOGIN_INTEGRATION_SPEC.md`).

## Machine-readable contract

The flow is a generic SDKWork IAM integration surface, not a product-private
protocol. Its contract is materialized from the route manifests and is
regenerated by `node tools/generators/materialize-iam-v3-openapi-boundaries.mjs`
(`pnpm api:materialize:openapi`):

| Surface | Authority | Operations |
| --- | --- | --- |
| open-api | `apis/open-api/iam/sdkwork-iam-open-api.openapi.yaml` | `GET /iam/v3/api/oauth/authorize` (query parameters, `302` with `Location`), `POST /iam/v3/api/oauth/token` (form body, `200` RFC 6749 token) |
| app-api | `apis/app-api/iam/sdkwork-iam-app-api.openapi.yaml` | `POST /app/v3/api/oauth/authorizations/{authorizationStateId}/completions` (`{ authorizationCode, redirectUrl }`), `POST /app/v3/api/oauth/session_exchanges` (required `clientId`/`authorizationCode`/`redirectUri`, optional `surface`/`codeVerifier`/`clientSecret`/`deviceId`, `201` `data.item` dual-token session; shared by web, desktop, and mobile surfaces) |

`POST /app/v3/api/auth/sessions` — the credential-entry login the hosted login
page calls — documents the login fields: `email` / `username` / `phone` plus
`password`, and `grantType` (`password`, `phone_code`, `email_code`). An
omitted `grantType` means the password grant, because the hosted login posts
`email` + `password`.

Client generators consume these authorities directly, so a new application or
SDK does not restate the protocol by hand.

Browser hosts import the protocol paths from one canonical module:
`@sdkwork/auth-pc-react/oauth-app-paths` exports
`SDKWORK_OAUTH_APP_AUTHORIZE_PATH`,
`SDKWORK_OAUTH_APP_AUTHORIZE_VERSIONLESS_PATH`,
`SDKWORK_OAUTH_APP_AUTHORIZE_PATHS`,
`SDKWORK_OAUTH_APP_AUTHORIZE_ENDPOINT_PATH`,
`SDKWORK_OAUTH_APP_ALIAS_PATH`, `SDKWORK_OAUTH_APP_LOGIN_PATH`,
`SDKWORK_OAUTH_APP_LAUNCH_PATH`, `SDKWORK_OAUTH_PROVIDER_CALLBACK_PATH`,
`SDKWORK_OAUTH_PROVIDER_CALLBACK_ROUTE_PATTERN`, the aggregate
`SDKWORK_OAUTH_ROUTES`, and `SDKWORK_OAUTH_AUTHORIZATION_STATE_PARAM`.

The account surface has its own model: `createAuthRouteCatalog` returns only the
`/auth/*` pages and `SdkworkAuthRouteId` names only account routes, so iterating
the auth catalog never yields an OAuth path. The OAuth surfaces come from
`SDKWORK_OAUTH_ROUTES`, and `isSdkworkOAuthHostedPath` is the predicate that
decides whether a hosted path may read a pending authorization. A platform entry
(the CloudRouter PC entry is the reference) validates and forwards to the same
paths without local literals.

Every route that exists only to serve an OAuth flow lives in the `/oauth`
namespace: the `/oauth/app` alias entry, the `/oauth/login` step, the
`/oauth/desktop/launch` hand-off page, and the `/oauth/callback` provider
callback of the website's own OAuth client. The website's account surface keeps
the `/auth` namespace (`/auth/login`, `/auth/register`, `/auth/sign-out`), and
the OAuth routes are protocol-level paths, so they do not follow the auth base
path a host mounts.

A deployment that overrides `SDKWORK_IAM_LOGIN_BASE_URL` must point it at the
web base that serves `/oauth/login` (the default is `/oauth`, producing
`/oauth/login?oauthAuthorizationStateId=…`). A base that still ends in `/auth`
is migrated to its `/oauth` sibling at runtime with a warning, because the
account surface no longer completes an OAuth authorization.

## Reusing the flow in another application

The only product-specific inputs are the tenant `app_id`, the registered
redirect URI, the deep-link scheme, and the deployment's
`SDKWORK_IAM_LOGIN_BASE_URL`. Everything else is shared:

1. **Register the client** — one tenant application with
   `runtimeConfig.oauth.relyingParty.redirectUris` naming the deep-link (and
   optionally the loopback) URI, `confidential: false`, and the scopes the app
   may request.
2. **Browser side** — reuse `@sdkwork/auth-pc-react`: `SdkworkIamAuthRoutes`
   serves the hosted login and `/oauth/desktop/launch` dispatches the deep link
   (`SdkworkAuthDesktopLaunchPage`); the launch page only follows native-app
   redirect surfaces (`isSafeSdkworkDesktopLaunchUrl`). A platform entry reads
   its paths from `@sdkwork/auth-pc-react/oauth-app-paths` rather than
   restating them, and a platform that hosts the login pages itself reuses the
   same route contract instead of copying the page.
3. **Desktop side** — reuse `@sdkwork/iam-desktop-auth`:
   `createSdkworkIamDesktopAuthController` owns the PKCE pair, state token,
   flow TTL, `state` match, single exchange, and callback consumption; a host
   supplies only its browser opener, deep-link source, and session sink.
4. **Session storage** — the host persists the exchanged dual-token session
   (`authToken`, `accessToken`, `refreshToken`, `sessionId`, `user`,
   `context`) in its own store and feeds every SDK client through one token
   manager. The DeepSeek Harness reference host
   (`packages/client/ui-sdkwork-iam` in `sdkwork-birdcoder2`) implements that
   port: `IamTokenStore` reads/writes `<DSH_HOME>/iam/session.json`
   atomically and mirrors the pair into the shared SDK token manager.
5. **Verify against the contract** — generate the client from the authority
   above and assert the redirect carries `code` + unchanged `state`, the
   exchange returns both tokens, and a replayed code fails.

Normative security requirements apply to every reuse: PKCE `S256` for public
clients, a `state` bound to the pending flow, a validated `surface` parameter
for `session_exchanges` (`desktop` for native deep links, `web` for browser
redirects), and no token in the deep-link URL.

