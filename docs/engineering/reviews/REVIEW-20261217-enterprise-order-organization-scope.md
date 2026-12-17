# REVIEW-20261217: Enterprise order organization scope

- Status: implemented (local verification passed)
- Date: `2026-12-17`
- Owner: `sdkwork-iam`
- Scope: `iam_application_enterprise_order` and the `enterpriseOrders.*`,
  `publisherEnterpriseOrders.*`, `enterpriseGrants.*`, `enterpriseApplications.*` operations

## Background

The enterprise console is organization-facing. An `ORGANIZATION` login resolves the
organization scope from the verified `auth_token` and must read and write only that
organization's rows. A `TENANT` login binds the sentinel `organization_id = 0`
(`API_SPEC.md` §10.4).

The enterprise order row carries two organization dimensions:

- `organization_id` — publisher-side organization narrowing (`0` = tenant-wide publisher row);
- `enterprise_organization_id` — the subscribing enterprise organization inside the operator
  tenant.

Migration `0083_iam_enterprise_order_live_per_organization` keys the live-order uniqueness on
`(tenant_id, application_id, enterprise_tenant_id, enterprise_organization_id)` so two
enterprise organizations of one operator tenant can each hold a live order.

## Defects Fixed

1. `list_enterprise_orders` (publisher plane) only bound `tenant_id`. An `ORGANIZATION` login
   therefore listed every publisher order of the tenant, including other organizations' rows.
   It now takes the server-resolved organization scope and always binds
   `organization_id = $4` in both the count and the page query.
2. The publisher handlers for list, retrieve, cancel, termination request, and lifecycle
   events checked only `tenant_id`. They now resolve the scope from the verified request
   context and reject an order whose `organization_id` differs from that scope (not found,
   so existence never leaks across organizations).
3. `create_enterprise_order` accepted `organizationId` from the body unconditionally. An
   `ORGANIZATION` session now creates only inside its own organization; a body organization
   that differs is rejected. A `TENANT` session keeps explicit target semantics.
4. `POST /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders` used
   `enterpriseOrders.subscribe`, which the API operation-pattern standard classifies as a
   `create` collection POST and requires a `create` operationId of. The route is now the
   command path `POST .../enterprise_orders/subscribe` with the unchanged operationId
   `enterpriseOrders.subscribe`, and it returns `200` like every command (`API_SPEC.md`
   §7.3, §7.4). The OpenAPI boundary materializer and the regenerated TypeScript backend SDK
   follow the new path.

## Tests

Added `the_publisher_order_list_binds_the_resolved_organization_scope` in
`crates/sdkwork-iam-web-adapter/tests/enterprise_order_cancel_postgres.rs`: seeds rows in two
organizations and one tenant-wide row, then proves `"org_a"` sees only its own row, `"0"` sees
only the tenant-wide row, and an unrelated organization sees nothing. The PostgreSQL suites
are `#[ignore]`d until `SDKWORK_DATABASE_URL` is configured.

## Verification

| Command | Result |
| --- | --- |
| `cargo test -p sdkwork-routes-iam-backend-api --lib` | 123 passed, 0 failed |
| `cargo test -p sdkwork-iam-web-adapter --lib` | 447 passed, 1 failed, 4 ignored — the failure is the pre-existing `iam_session::tests::session_refresh_does_not_overwrite_a_newer_authorization_epoch` source assertion; `iam_session.rs` is unchanged against `HEAD` |
| `node tools/generators/materialize-iam-v3-openapi-boundaries.mjs` | 86 app-api, 277 backend-api, 18 open-api operations materialized |
| `node sdks/sdkwork-iam-backend-sdk/bin/generate-sdk.mjs` | regenerated |
| `node ../sdkwork-specs/tools/check-api-operation-patterns.mjs --workspace .` | passed |
| `node ../sdkwork-specs/tools/check-tenant-isolation-sql.mjs --root .` | `tenant isolation SQL standard ok` |
| `node ../sdkwork-specs/tools/sync-agent-tenant-identity-standard.mjs --root . --check` | aligned (v3) |

## Residual Risks

- PostgreSQL integration regression for the new org-scoped publisher queries and migration
  0083 still requires a live `SDKWORK_DATABASE_URL`; only compile/unit coverage ran locally.
- The `organization_id` of rows created before the publisher-organization model is `'0'`
  (tenant-wide); they are visible only to a `TENANT` login, never to an `ORGANIZATION` login.
