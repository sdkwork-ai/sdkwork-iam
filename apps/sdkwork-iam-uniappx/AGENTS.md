# SDKWork IAM uni-app x

`apps/sdkwork-iam-uniappx` is the SDKWork IAM **uni-app x** client application
root. It is an HBuilderX uni-app x project in `vapor` (蒸汽模式) mode and ships
App targets only in this change.

## Authority

- `../../../sdkwork-specs/UNIAPP_X_APP_ARCHITECTURE_SPEC.md` — this architecture's
  root standard, including the vapor/VDOM contract.
- `../../../sdkwork-specs/APP_CLIENT_ARCHITECTURE_ALIGNMENT_SPEC.md` —
  cross-client root, package taxonomy, route identity, dependency direction.
- `../../../sdkwork-specs/APP_SDK_INTEGRATION_SPEC.md` — generated SDK wiring,
  appbase IAM runtime, one global TokenManager.
- `../../../sdkwork-specs/ICON_SPEC.md` — paired navigation icons.
- Cross-architecture IAM contracts/runtime:
  `../../apps/sdkwork-iam-common/packages/`.

## Layout

- `bootstrap/` — bootstrap only: environment, runtime, SDK clients, IAM runtime,
  host adapters, routes.
- `pages/` — thin root pages (`login`, `account`, `error`) that render package
  components.
- `packages/sdkwork-iam-uniappx-core/` — TokenManager, context store, generated
  app SDK port, request transport contract, route registry.
- `packages/sdkwork-iam-uniappx-auth/` — auth/session state machine, login form,
  `.uvue` login page, `AuthGate`.
- `packages/sdkwork-iam-uniappx-host/` — typed `uni.*` adapters, request
  transport, mode-conditional platform facts.
- `packages/sdkwork-iam-uniappx-shell/` — account header/menu `.uvue` components,
  shell route composition.
- `config/app/` — public runtime profiles; `config/host/` — platform metadata.

## Non-negotiable rules

- Pages are `.uvue`. `.vue` pages are forbidden; the compiler silently skips them.
- `<script setup>` only. Options API, mixins, `this`, and Vuex are forbidden.
- Mode is declared once: `manifest.json` `uni-app-x.vapor` mirrors
  `agent.app.config.json` `runtime.uniappxMode` and
  `specs/uniappx-mode.spec.json`.
- `VUE3-VAPOR` conditional compilation stays in `packages/sdkwork-iam-uniappx-host/`
  and `bootstrap/`.
- Business packages never call `uni.request`, `uni.*`, UTS plugin APIs, or
  platform globals. The only `uni.request` implementation is
  `packages/sdkwork-iam-uniappx-host/src/uni/request-transport.ts`.
- SDK clients are constructed in bootstrap and injected. One global TokenManager
  is shared by every authenticated client.
- Auth/session clearing runs on logout, refresh failure, account switch, and
  tenant switch; it clears tokens, context, sensitive state, and storage bridges.
- Route ids follow `<surface>.<domain>.<capability>.<screen>` and align with the
  other IAM client roots.
- Config is secret-free. Public runtime profiles carry only the public
  application access token.
- The uni-app x compiler does not typecheck; `pnpm typecheck` is the type gate.

## Verification

```bash
node ../../../sdkwork-specs/tools/check-uniappx-architecture.mjs --root .
node ../../../sdkwork-specs/tools/check-app-manifest-standard.mjs --root .
node scripts/verify-uniappx-root.mjs
node --test tests/*.test.mjs
pnpm typecheck
```

<!-- SDKWORK-TENANT-IDENTITY-STANDARD: v1 -->
## Tenant Identity Is Server-Resolved (API_SPEC §10, FRONTEND_SPEC §6)

The caller's tenant and organization are resolved by the server from the verified credential.
A client does not choose them.

- A client MUST NOT supply `tenantId`, `organizationId`, `tenant_id`, `organization_id`,
  `X-Tenant-Id`, or an equivalent value to identify **the caller's own** tenant or organization.
  Ordinary business traffic is authenticated by `Authorization` and `Access-Token` alone; the
  server resolves ambient scope from those credentials. Passing the caller's own tenant id is a
  defect even when the server would verify it, because it creates a second tenant authority that
  disagrees across surfaces — a desktop WebView and a browser tab hold separate token stores — and
  then fails closed for reasons unrelated to the request.
- A client MUST NOT decode a JWT to obtain `tenant_id`, `organization_id`, `user_id`, or any
  authorization-bearing claim and send it as request context. A tenant value the server
  *projected* into a session response MAY be read for display, but it is not a credential.
- The only permitted client-supplied tenant and organization ids are **target** ids of an
  administration operation: tenant or organization CRUD, cross-tenant membership, installation or
  application provisioning, or an organization-scoped business resource the caller is explicitly
  authorized to act in. Those operations are `backend-admin` or platform scoped, declare a
  platform/cross-tenant permission, and are verified server-side; a caller lacking the permission
  is rejected with `40301`/`40303`, never silently defaulted to a scope.
- When a client cannot resolve a tenant projection, it MUST still send the request with its
  credential and let the server resolve scope or reject it. A client-side throw before dispatch is
  a defect: it makes routing, account-group selection, and mock accounts unreachable and surfaces
  as "the request was never sent".

Authority: `../../../sdkwork-specs/API_SPEC.md` section 10, `../../../sdkwork-specs/FRONTEND_SPEC.md` section 6.

Verification (from the repository root):

```bash
node ../../../sdkwork-specs/tools/check-api-operation-patterns.mjs --workspace .
node ../../../sdkwork-specs/tools/sync-agent-tenant-identity-standard.mjs --root . --check
```

The first fails when a protected contract declares a current-tenant selector; the second fails
when this block is out of date.
<!-- /SDKWORK-TENANT-IDENTITY-STANDARD: v1 -->
