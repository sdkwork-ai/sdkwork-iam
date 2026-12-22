# Auth Surface Composition Guide

Status: active  
Owner: `sdkwork-iam` maintainers  
Audience: application integrators, client package maintainers, deployment operators

Normative authority:

- [`sdkwork-specs/IAM_SPEC.md`](../../../sdkwork-specs/IAM_SPEC.md) §5.1 — account-scope policy and backend outcome matrix.
- [`sdkwork-specs/IAM_LOGIN_INTEGRATION_SPEC.md`](../../../sdkwork-specs/IAM_LOGIN_INTEGRATION_SPEC.md) §5.0–§5.0.4 — surface policy authority, decoupled channel components, complete journeys, and cross-architecture parity.
- [`sdkwork-specs/APP_IDENTITY_SETTINGS_COMPOSITION_SPEC.md`](../../../sdkwork-specs/APP_IDENTITY_SETTINGS_COMPOSITION_SPEC.md) §2 — which platform identity package each client root mounts and how a `platform-gap` is recorded.

This guide explains how to adopt those rules. It does not replace them.

## 1. What Changed And Why

The login engine already knows whether an application allows personal login,
enterprise login, or both. The missing link was the surface: some client roots rendered a
hard-coded account-type choice, ignored the server-resolved policy, or only supported
enterprise login. That produced a familiar failure: the IAM backend was configured
for one mode, while a packaged client advertised another (or none).

The fix is not another environment variable. Account-scope policy is a server-owned,
per-application fact:

```text
iam_application_login_policy (tenant + runtime application anchor)
  -> GET /app/v3/api/system/iam/runtime (accountScopePolicy)
  -> @sdkwork/iam-contracts shared policy/mode resolver
  -> host composer selects personal / enterprise / both / unavailable
  -> channel module renders only the resolved journeys
  -> every credential, continuation, and context-switch call is re-checked server-side
```

The frontend may supply a static fallback for an architecture that has no runtime
metadata read, but it can never override the server policy. Packaging
`__SDKWORK_AUTH__`, environment defaults, or a build flag is not a policy authority.

## 2. Modes And The Wire Shape

`accountScopePolicy` contains four booleans:

| Field | Meaning |
| --- | --- |
| `personalLoginEnabled` | Tenant-level (`login_scope = TENANT`, `organization_id = "0"`) login is allowed |
| `enterpriseLoginEnabled` | Organization-scoped (`login_scope = ORGANIZATION`, non-zero organization) login is allowed |
| `personalRegistrationEnabled` | Personal registration is offered (effective only with personal login) |
| `enterpriseRegistrationEnabled` | Enterprise registration is offered (effective only with enterprise login) |

| Resolved mode | Login rule | Typical product |
| --- | --- | --- |
| `PERSONAL_ONLY` | personal only | Consumer/C-end app, individual workspace |
| `ENTERPRISE_ONLY` | enterprise only | B-end console, tenant-managed organization product |
| `BOTH` | explicit personal or enterprise choice | platform serving both consumers and organizations |
| `UNAVAILABLE` | no credential form | invalid both-disabled policy or unreadable policy with no safe fallback |

Rules every integrator must apply:

- Use the shared resolver in `@sdkwork/iam-contracts`; do not re-implement the mode
  table in a screen or host.
- An explicitly both-disabled policy is invalid. Render an unavailable state with
  operator remediation. Never self-heal it to `PERSONAL_ONLY`.
- A registration switch is effective only when the matching login channel is
  enabled. Hide the registration entry and let the backend reject a direct call.
- `BOTH` requires an explicit user choice. Preselecting enterprise, auto-entering
  the first organization, or downgrading an enterprise request to personal is a
  contract violation.
- Recovery (`forgot password`) is not a login channel. It stays available per
  `recoveryMethods` when at least one login channel is enabled, and it returns to
  the resolved login mode after reset.

The complete outcome table (including zero/one/many organization memberships,
implicit grants, continuation, and context switch) remains in
[`IAM_SPEC.md`](../../../sdkwork-specs/IAM_SPEC.md) §5.1.

## 3. Configuring A Surface

### 3.1 Server-side application policy

Set the saved per-application policy for the runtime application anchor of every
served tenant. The anchor is resolved from the bootstrap credential, not from the
application slug or a build-time constant.

```json
{
  "personalLoginEnabled": false,
  "enterpriseLoginEnabled": true,
  "personalRegistrationEnabled": false,
  "enterpriseRegistrationEnabled": true
}
```

For the example above, deploying a PC console, H5, Flutter app, and mini program
means each served runtime application anchor must resolve to that policy. An
application whose row is absent silently resolves to `BOTH`; a client that still
hard-codes enterprise-only would then disagree with the server.

### 3.2 Client runtime metadata

`GET /app/v3/api/system/iam/runtime` returns the policy twice for compatibility:
at the document root and under `auth.accountScopePolicy`. Integrators should pass
the canonical auth document through
`resolveSdkworkAuthRuntimeConfigFromMetadata(...)` from `@sdkwork/iam-contracts`
(re-exported by the architecture auth packages) and feed the resulting
`accountScopePolicy` to the host composer.

```ts
import {
  resolveSdkworkAuthAccountTypesForAction,
  resolveSdkworkAuthAccountScopePolicyFromRuntimeMetadata,
  resolveSdkworkAuthSurfacePolicy,
} from "@sdkwork/iam-contracts";

const runtimeAuth = await iamAppClient.system.iam.runtime.retrieve();
const runtimeConfig = resolveSdkworkAuthRuntimeConfigFromMetadata(
  runtimeAuth.value.auth ?? runtimeAuth.value,
);

const policy = resolveSdkworkAuthAccountScopePolicyFromRuntimeMetadata(runtimeAuth.value);
const surface = resolveSdkworkAuthSurfacePolicy(policy);
const loginChannels = resolveSdkworkAuthAccountTypesForAction(surface, "login");
// surface.loginMode: PERSONAL_ONLY | ENTERPRISE_ONLY | BOTH | UNAVAILABLE
```

The generated IAM app SDK is the transport. The public runtime endpoint is
anonymous and is not a substitute for credential-entry bootstrap on login calls.
The architecture's auth runtime/service reads this metadata and exposes it to the
host composer. The IAM PC runtime's `getAccountScopePolicy()` and the H5
controller's `getAccountScopePolicy()` are the current reference
implementations; a host-authored auth runtime must expose the same resolved
policy instead of re-deriving channels.

### 3.3 Static fallback for a `platform-gap`

Some host packages or offline harnesses do not yet read runtime metadata. They
may pass a static `accountScopePolicy` as fallback. Record the limitation in the
client root's `specs/app-capabilities.spec.json` as a `platform-gap` (owner and
expiry), and test that the static value never renders a channel the server
disables. When runtime metadata becomes available, it must win.

Do not put tenant policy in a public `runtime-env.json`, a Vite `define`, or a
settings-center user preference. Those are not authoritative IAM policy.

## 4. Component Architecture

Keep a small shared kernel and two independent channel modules:

| Layer | Owns | Must not own |
| --- | --- | --- |
| Shared kernel (`@sdkwork/iam-contracts`, `@sdkwork/iam-service`) | policy/mode resolver, account-type wire vocabulary, route constants, login/registration/recovery/verification orchestration, verification policy normalization | architecture UI, channel-specific copy, brand slots |
| Architecture auth runtime | generated SDK wiring, credential-entry, session commit/recovery, TokenManager, secure storage | channel-specific fields, account-type policy decisions |
| Personal channel module | personal login, personal registration/recovery UI, personal validation and error mapping | importing or routing to the enterprise module |
| Enterprise channel module | enterprise login, enterprise registration/invite/certification UI, organization fields and context-choice copy | importing or routing to the personal module |
| Host composer (existing public auth package) | route composition, locale/theme/brand slots, selecting allowed modules, unavailable/retry state | duplicating policy rules, credential transport, token storage |

Package names stay in the existing architecture matrix. When a channel is split
out, use the naming pattern in `IAM_LOGIN_INTEGRATION_SPEC.md` §5.0.2, for
example:

- `@sdkwork/auth-personal-pc-react` / `@sdkwork/auth-enterprise-pc-react`
- `@sdkwork/iam-h5-auth-personal` / `@sdkwork/iam-h5-auth-enterprise`
- `sdkwork_iam_flutter_mobile_auth_personal` / `sdkwork_iam_flutter_mobile_auth_enterprise`
- `@sdkwork/iam-mp-auth-personal` / `@sdkwork/iam-mp-auth-enterprise`

Each split package gets its own `specs/component.spec.json`, depends on the
shared kernel and primitives, and never imports its sibling. The host composer
may keep its existing monolith during migration, but new shared behavior goes
into the kernel or a channel module rather than another account-type branch.

The first decoupled channel entrypoints are now shipped by `@sdkwork/auth-pc-react`:

- `@sdkwork/auth-pc-react/channels/personal` — `SdkworkAuthPersonalLoginPanel`,
  `SdkworkAuthPersonalRegisterPanel`, and the shared `SdkworkAuthRecoveryPanel`.
- `@sdkwork/auth-pc-react/channels/enterprise` — `SdkworkAuthEnterpriseLoginPanel`,
  `SdkworkAuthEnterpriseRegisterPanel`, and the shared `SdkworkAuthRecoveryPanel`.

Each login panel takes an explicit `loginMethods` list and forwards its fixed
`accountType` on password, email-code, phone-code, and session-bridge grants.
Each register panel fixes `accountType` and delegates validation, verification,
password confirmation, and organization-name handling to the shared register
flow. A host composer must mount the personal or enterprise entrypoint only
when the resolved policy allows that channel; the wrappers never switch
channels or decide policy.

H5 and Flutter expose matching fixed-channel entrypoints over their policy-aware
screen kernels:

- H5 `@sdkwork/iam-h5-auth/channels/personal` —
  `SdkworkIamH5AuthPersonalLoginScreen`,
  `SdkworkIamH5AuthPersonalRegisterScreen`, shared
  `SdkworkIamH5AuthRecoveryScreen`; `.../channels/enterprise` —
  `SdkworkIamH5AuthEnterpriseLoginScreen`,
  `SdkworkIamH5AuthEnterpriseRegisterScreen`.
- Flutter `sdkwork_iam_flutter_mobile_auth` —
  `IamFlutterMobilePersonalLoginScreen`,
  `IamFlutterMobileEnterpriseLoginScreen`,
  `IamFlutterMobilePersonalRegisterScreen`,
  `IamFlutterMobileEnterpriseRegisterScreen`, and shared
  `IamFlutterMobileRecoveryScreen`.

The H5/Flutter wrappers pin the channel at the entrypoint, then still intersect
it with the fetched server policy: a wrapper for a server-disabled channel
renders the unavailable state instead of forcing the channel. The underlying
screen remains the host composer; migrating its internal conditionals into
separate channel packages is the next structural step.

Branding slots are allowed for logo, title, terms copy, and provider list
presentation. They are not allowed to alter policy, credential semantics,
verification requirements, or consent recording.

## 5. Journey Coverage

A channel is complete only when every journey its policy enables works on that
architecture. The following checklist is the practical version of
`IAM_LOGIN_INTEGRATION_SPEC.md` §5.0.3.

### Personal-only

- [ ] Personal password and verification-code login; no enterprise fields or organization picker.
- [ ] Personal registration when `personalRegistrationEnabled`, including contact verification when required.
- [ ] Forgot-password request and reset per `recoveryMethods`; neutral response that does not reveal account existence.
- [ ] Post-login organization switch is unavailable and clearly explained if attempted.
- [ ] OAuth/QR/mini-program/session-bridge implicit grants resolve to a personal session; hidden enterprise entries stay rejected server-side.

### Enterprise-only

- [ ] Enterprise login with explicit account type; zero eligible organizations returns `iam_enterprise_membership_required` with no tokens and a localized certification/admin remediation message.
- [ ] One organization completes directly; several organizations display the server's organization-only choice; personal continuation is rejected.
- [ ] Enterprise registration only when `enterpriseRegistrationEnabled`; no personal registration form.
- [ ] Recovery returns to enterprise login; personal login is never offered as recovery.
- [ ] Enterprise invitation/certification/join guidance is reachable where the product provides it (typically after authentication).

### Both

- [ ] Explicit personal/enterprise selection on login and registration.
- [ ] Personal outcome is direct; enterprise outcome follows zero/one/many organization handling; personal never opens an organization picker.
- [ ] Continuation offers organizations plus the personal option; the server re-checks mode at continuation.
- [ ] Context switch rotates both tokens and refreshes caches; refresh preserves the issued scope.
- [ ] Switching account type never reuses a draft password, stale continuation credential, or previous user's organization choice.

### Verification and recovery rules

- Verification-code delivery and verification use the injected generated
  messaging app SDK (`messaging.verificationCodes.*`). No raw HTTP and no local
  bypass.
- Only enabled methods show an active send button; resend respects the cooldown.
- Preserve the literal password; reject mismatched confirmation before dispatch;
  never synthesize a missing confirmation.
- Tests cover loading, disabled/empty, validation, server error with retry, and
  success for each enabled journey.

## 6. Per-Architecture Adoption

| Client root | Host composer / runtime | Current adoption expectation |
| --- | --- | --- |
| PC / pad React | `@sdkwork/auth-pc-react` + `@sdkwork/auth-runtime-pc-react` | Read runtime policy in the auth service, expose it to the login page, derive channels from the shared resolver, and render an unavailable state. Pad/desktop use their secure-storage adapter. |
| H5 / Capacitor React | `@sdkwork/iam-h5-auth` + `@sdkwork/iam-runtime` | Same policy and journeys in the mobile layout. Password, code, OAuth, QR, and mini-program grants carry the selected account type where the grant contract supports it. |
| Mini program | `@sdkwork/iam-mp-auth` or declared host adapter | Same policy and journeys; mini-program code exchange carries the explicit account type when both channels are allowed. |
| Flutter mobile | `sdkwork_iam_flutter_mobile_auth` + host shell | Same policy; secure refresh-token storage; explicit account type on login/code/register/OAuth completion. |
| HarmonyOS mobile | `sdkwork-iam-harmony-mobile-auth` | Same policy and journey matrix. |
| uni-app x | `sdkwork-iam-uniappx-auth` | Same policy and journey matrix. |
| Desktop/native wrappers | host renderer + platform IAM runtime | Storage, deep-link, and window concerns only; policy and login use the same kernel. |

An architecture that has not adopted runtime policy must be recorded as
`in-progress` or `platform-gap` in its client composition contract. "It works on
PC" is not evidence for H5, Flutter, or mini program.

### Implementation status (2026-12-22)

| Surface | Policy read | Fixed-channel entrypoints | Login / registration / recovery status |
| --- | --- | --- | --- |
| IAM PC `@sdkwork/auth-pc-react` | Server runtime policy wins; unavailable state | `./channels/personal`, `./channels/enterprise` (login + register), shared recovery | Complete shared journeys; channel panels forward fixed `accountType` |
| IAM H5 `@sdkwork/iam-h5-auth` | Server runtime policy wins; unavailable state | `./channels/personal`, `./channels/enterprise` (login + register), shared recovery | Complete shared journeys; wrappers pin channel and intersect with policy |
| IAM Flutter `sdkwork_iam_flutter_mobile_auth` | Server runtime policy wins; unavailable state | Personal/enterprise login + register wrappers, shared recovery | Complete shared journeys; wrappers pin channel and intersect with policy |
| IAM mini program | Server runtime policy wins; login/register/recovery gated | Route-level fixed channel via `?accountType=personal|enterprise` on login/register; still intersected with policy | Enterprise registration and recovery gating shipped; reusable `@sdkwork/iam-mp-auth` UI extraction remains open |
| Enterprise Admin PC | Runtime policy read by shared IAM page | Inherits PC channel entrypoints | Shared IAM login/registration/recovery journeys |
| Enterprise Admin H5 | Runtime policy read by core; unavailable state | Not yet split | Password login + forgot/reset shipped; no self-registration by B-end product scope |
| Enterprise Admin mini program | Runtime policy read by core; unavailable state | Not yet split | Password/WeChat login + forgot/reset shipped; no self-registration by B-end product scope |
| Enterprise Admin Flutter | Runtime policy read by core; unavailable state | Not yet split | Password login + forgot/reset shipped; no self-registration by B-end product scope |

The table records shipped behavior, not a claim that every architecture has
finished its channel-package migration. H5 and Flutter wrappers still delegate
to their host screen kernel; the mini program still branches inside its pages.
Enterprise Admin H5 and mini-program core now import the pure
`@sdkwork/iam-contracts/auth-surface` kernel, so their policy resolution shares
one implementation with the IAM surfaces instead of carrying interim copies.

## 7. Integration Checklist

1. Confirm the runtime application anchor for the surface and the saved
   `iam_application_login_policy` row in every served tenant.
2. Confirm the surface reads `iam.runtime.retrieve` via the generated IAM app
   SDK and uses the shared resolver; remove hard-coded `accountScopePolicy` or
   `requiredLoginScope` assumptions.
3. Check the host composer mounts only policy-allowed channels and renders an
   explicit choice in `BOTH`; an all-disabled policy shows unavailable/retry.
4. Verify the journey matrix above for the surface's allowed channels,
   including registration, verification, forgot-password, and continuation.
5. Update `specs/component.spec.json` (SDK dependencies and runtime policy
   source) and any `app-capabilities.spec.json` declaration.
6. Run the owning package tests and the repository's standard contract gates.
7. Before release, probe the real login endpoint for each mode × explicit
   personal / explicit enterprise / implicit × zero/one/many organizations and
   confirm no forbidden-scope session is issued.

## 8. Common Mistakes

| Mistake | Why it fails |
| --- | --- |
| Hard-coding `accountScopePolicy` in `src/auth/...` | Packaged client ignores a later server policy change; mode drift between surfaces. |
| Passing `requiredLoginScope` only on the client | It is a declaration/defense-in-depth, not enforcement; server policy still decides. |
| Treating both-disabled as "enable personal for safety" | Hides an operator error and can issue a session for a channel the product disabled. |
| Showing enterprise registration because `enterpriseRegistrationEnabled` is true while enterprise login is off | Creates accounts that cannot use the application; server must reject the save/request. |
| Hiding an entry only in UI | Direct SDK calls still reach the server; server-mode tests must cover every grant. |
| Letting personal and enterprise modules import each other | Reintroduces the monolith and makes one channel's fields/routes leak into the other. |
| Showing personal recovery to an `ENTERPRISE_ONLY` user | After reset the user still cannot log in; recovery must return to the resolved mode. |
