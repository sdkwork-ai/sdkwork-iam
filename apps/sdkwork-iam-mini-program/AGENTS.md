<!-- SDKWORK-CLIENT-APP-SURFACES-GENERATED: do not edit by hand; regenerate with `node scripts/materialize-client-app-surfaces.mjs`. -->
# SDKWork IAM Mini Program

`apps/sdkwork-iam-mini-program` is the SDKWork IAM **Mini Program** client application root.

## Authority

- `../../../sdkwork-specs/APP_CLIENT_ARCHITECTURE_ALIGNMENT_SPEC.md` — cross-client root,
  package taxonomy, route identity, dependency direction, config alignment.
- `../../../sdkwork-specs/MINI_PROGRAM_APP_ARCHITECTURE_SPEC.md` — this architecture's root standard.
- `../../../sdkwork-specs/APP_MINI_PROGRAM_UI_SPEC.md` — package UI rules.

## Cross-client references

- Cross-architecture IAM contracts/runtime: `../../apps/sdkwork-iam-common/packages/`.
- OAuth runtime discovery: `../../../sdkwork-specs/IAM_OAUTH_SPEC.md`, re-exported by `@sdkwork/iam-mp-core` from `@sdkwork/iam-contracts`.
- Owner: `sdkwork-iam` maintainers.

## Layout

- `packages/sdkwork-iam-mp-core/` — runtime config, SDK factories, session store,
  route registry (`src/modules/index.ts`), host adapter contracts.
- `packages/sdkwork-iam-mp-commons/` — domain-neutral UI primitives.
- `packages/sdkwork-iam-mp-shell/` — app shell and route assembly.
- `packages/sdkwork-iam-mp-<capability>/` — one domain capability per package.
- `packages/sdkwork-iam-mp-console-*/` — user-facing console family (app-api).
- `packages/sdkwork-iam-mp-admin-*/` — internal operator family (backend-api, approved).
- `src/bootstrap/` — bootstrap only (environment, runtime, SDK clients, IAM runtime, host adapters, routes).
- `src/` (root) — thin entry and composition only.
- `config/mini-program/` — per-profile non-secret runtime config.

## Non-negotiable rules

- Business screens, services, state, i18n and route contributions live in packages, not in the root entry.
- Capability packages never construct SDK clients and never import generated SDK packages; SDK clients are built in `sdkwork-iam-mp-core` and injected.
- Admin packages are `backend-admin` and use the generated backend SDK. They require the governance approval recorded in `specs/component.spec.json`.
- Route ids follow `<surface>.<domain>.<capability>.<screen>` and are identical across every IAM client root.
- Platform APIs stay behind typed host adapter contracts.
- Config is secret-free. Public runtime config loads before SDK client construction.

## Related standards for this root

- `PNPM_SCRIPT_SPEC.md` — package script names and the `_sdkwork:*` lifecycle.
- `GITHUB_WORKFLOW_SPEC.md` — CI and release workflow contract.
- `PAGINATION_SPEC.md` — list endpoints use `SdkWorkListQuery`/`SdkWorkPageInfo`/`q`.
  Validated by `node ../../../sdkwork-specs/tools/check-pagination.mjs --root .`
- Lists use dynamic progressive loading (load more / infinite scroll), never
  full-page reloads.
- Language specs load on-demand per locale and per package i18n fragment.

## Verification

```bash
node ../../../sdkwork-specs/tools/check-frontend-composition.mjs --root .
node ../../../sdkwork-specs/tools/check-component-port-bindings.mjs --root .
node ../../../sdkwork-specs/tools/check-i18n-standard.mjs --root .
node ../../../sdkwork-specs/tools/check-source-config-standard.mjs --root .
node ../../scripts/verify-client-app-surfaces.mjs --surface mp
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
