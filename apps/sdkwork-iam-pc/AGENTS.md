# SDKWork IAM PC Application Root

## Identity

`sdkwork-iam-pc` hosts reusable IAM PC React packages for the `sdkwork-iam` domain workspace. It is a module host root, not a standalone product application.

## Required Specs

- `../../sdkwork-specs/APP_PC_ARCHITECTURE_SPEC.md`
- `../../sdkwork-specs/APP_PC_REACT_UI_SPEC.md`
- `../../sdkwork-specs/APP_COMPOSITION_SPEC.md`
- `../../sdkwork-specs/IAM_SPEC.md`
- `../../sdkwork-specs/IAM_OAUTH_SPEC.md`
- `../../sdkwork-specs/IAM_LOGIN_INTEGRATION_SPEC.md`
- `../../sdkwork-specs/BACKEND_UI_SPEC.md`

## Layout

- `packages/`: IAM PC React packages split by surface:
  - **App** (`sdkwork.architecture = pc-react`): `sdkwork-iam-pc-core`, auth, user-center, and related app modules
  - **Backend-admin** (`sdkwork.architecture = pc-admin`): `sdkwork-iam-pc-admin-core`, `sdkwork-iam-pc-admin-shell`, and capability packages `sdkwork-iam-pc-admin-{oauth,tenant,organization,permission,account-binding}`
- `docs/PACKAGE_SURFACES.md`: app vs console vs admin naming for this PC root
- `specs/component.spec.json`: component contract and SDK client families
- Core package composition entrypoints: `packages/sdkwork-iam-pc-core/src/composition/`
- Cross-architecture IAM contracts/runtime: `../../apps/sdkwork-iam-common/packages/`

## Verification

Run from repository root:

- `pnpm run check:structure`
- `pnpm run test:iam-standard-contracts`
- `pnpm run typecheck`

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
