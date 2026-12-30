# IAM Role List Login-Scope Fix

- Date: `2026-12-31`
- Owner: `sdkwork-iam`
- Scope: `roles.list` (`GET /backend/v3/api/iam/roles`)
- Authority: `sdkwork-specs/API_SPEC.md` §10.4, §10.4.2; `IAM_SPEC.md` §5.1

## Problem

An `ORGANIZATION` login could request `organization_scope=system` on `roles.list`
and receive every tenant-level (`organization_id = 0`) role in addition to its own
organization's roles. Catalog role-visibility pickers in `sdkwork-enterprise-admin`
issued both `current_organization` and `system` requests and merged the results, so
an organization user saw roles outside the current organization.

## Fix

`roles.list` now derives the readable role scope only from the verified login
credential and never widens it from request input:

- `ORGANIZATION` session → caller organization roles only.
  - `organization_scope=current_organization` or omitted resolves to the caller
    organization from the credential.
  - `organization_scope=system` is rejected with `403 / 40304
    iam_role_system_requires_tenant_session`.
- `TENANT` session → tenant-level system roles (`organization_id = 0`) only.
  - `organization_scope=system` or omitted resolves to the sentinel `0`.
  - `organization_scope=current_organization` stays rejected with `403 / 40304
    iam_role_current_organization_requires_organization_session`.
- Any `organization_id` / `organizationId` query target must equal the resolved
  login scope; mismatch is `403 / 40304 iam_role_organization_scope_mismatch`.

The OpenAPI authority, derived SDK OpenAPI snapshots, and generated TypeScript
backend SDK were regenerated through the materializer and SDK generator. No SQL
widening was added; the exact `r.organization_id = $5` predicate now always binds
the credential-derived scope.

## Files

- `crates/sdkwork-routes-iam-backend-api/src/management.rs`
- `crates/sdkwork-routes-iam-backend-api/tests/iam_backend_postgres_integration.rs`
- `crates/sdkwork-iam-web-adapter/src/http_responses.rs`
- `tools/generators/materialize-iam-v3-openapi-boundaries.mjs`
- `apis/backend-api/iam/sdkwork-iam-backend-api.openapi.yaml`
- `sdks/sdkwork-iam-backend-sdk/openapi/*.yaml`
- `sdks/sdkwork-iam-backend-sdk/sdkwork-iam-backend-sdk-typescript/generated/server-openapi/**`

## Verification

| Command | Result |
| --- | --- |
| `node tools/generators/materialize-iam-v3-openapi-boundaries.mjs` | Materialized 86 app-api, 279 backend-api, 18 open-api operations |
| `node sdks/sdkwork-iam-backend-sdk/bin/generate-sdk.mjs` | Generated TypeScript backend SDK successfully |
| `node bin/publish-core.mjs --language typescript --project-dir . --action check` (generated SDK) | passed |
| `node bin/publish-core.mjs --language typescript --project-dir . --action build` (generated SDK) | passed |
| `cargo test -p sdkwork-routes-iam-backend-api --lib role_list_organization_scope` | 1 passed, 0 failed |
| `rustfmt --edition 2021 --check` on the three touched Rust files | passed |
| `cargo test -p sdkwork-iam-web-adapter --lib role_list_scope_mismatches_are_organization_access_denied` | 1 passed, 0 failed |
| `node ../sdkwork-specs/tools/check-api-operation-patterns.mjs --workspace .` | passed |
| `node ../sdkwork-specs/tools/check-tenant-isolation-sql.mjs --root .` | passed |

The PostgreSQL integration suite remains opt-in without `SDKWORK_DATABASE_URL`; the
updated integration case covers the organization `system` rejection and foreign
target rejection alongside the existing scope tests.
