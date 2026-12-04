<!-- SDKWORK-CLIENT-APP-SURFACES-GENERATED: do not edit by hand; regenerate with `node scripts/materialize-client-app-surfaces.mjs`. -->
# SDKWork IAM HarmonyOS Mobile

`apps/sdkwork-iam-harmony-mobile` is the SDKWork IAM **HarmonyOS native mobile** client
application root.

## Authority

- `../../../sdkwork-specs/APP_CLIENT_ARCHITECTURE_ALIGNMENT_SPEC.md` — cross-client root,
  package taxonomy, route identity, dependency direction.
- `../../../sdkwork-specs/HARMONY_APP_MOBILE_ARCHITECTURE_SPEC.md` — this architecture's root standard.
- `../../../sdkwork-specs/APP_HARMONY_NATIVE_UI_SPEC.md` — ArkUI package rules.
- `../../../sdkwork-specs/ENVIRONMENT_SPEC.md` — required runtime-environment keys and
  the native HarmonyOS materialization.

## Cross-client references

- Cross-architecture IAM contracts/runtime: `../../apps/sdkwork-iam-common/packages/`.
- Cross-client route identity: the same route ids as the PC, H5, Flutter and mini
  program IAM roots; only the physical page path differs.

## Layout

- `entry/` — the installable Harmony application entry and composition module:
  ability, bootstrap, providers, route/page projection. No product workflows.
- `packages/sdkwork-iam-harmony-mobile-core/` — runtime config, SDK factory contract, token manager,
  session store, host contracts, route registry.
- `packages/sdkwork-iam-harmony-mobile-commons/` — domain-neutral ArkUI primitives, design tokens,
  route contribution contract, locale helpers and the fragment loader.
- `packages/sdkwork-iam-harmony-mobile-shell/` — app shell, navigation and auth gate.
- `packages/sdkwork-iam-harmony-mobile-<capability>/` — one domain capability per package.
- `packages/sdkwork-iam-harmony-mobile-console-*/` — user-facing console family (app-api).
- `packages/sdkwork-iam-harmony-mobile-admin-*/` — internal operator family (backend-api, approved).
- `packages/sdkwork-iam-harmony-mobile-host/` — HarmonyOS platform adapters.
- `config/app/` — per-profile non-secret runtime documents.
- `config/host/` — bundle id, module ids, device types, permissions, signing and
  distribution references. No secrets and no business route constants.

## Non-negotiable rules

- `entry/` stays thin: composition and registry only. Business pages, components,
  view models, controllers, services, state, i18n and route contributions live in
  packages.
- Capability packages never construct SDK clients and never import generated SDK
  packages; the bootstrap constructs the client and injects it through the port the
  capability declares.
- Feature packages never call HarmonyOS system APIs, hold an ability context, or
  handle a raw want. Platform behaviour goes through the typed adapters in
  `packages/sdkwork-iam-harmony-mobile-host/`.
- Route ids align with every other client root; physical page paths may differ.

Owner: `sdkwork-iam` maintainers.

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
