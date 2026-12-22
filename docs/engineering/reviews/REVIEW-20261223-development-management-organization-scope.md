# Development Management Organization Scope — IAM OAuth Accounts

Date: 2026-12-23

## Scope

The enterprise-admin “公众号账号” and “小程序账号” pages consume the IAM
backend OAuth developer-management operations. This change binds those
operations to the verified login organization scope.

## Decisions

- `iam.oauth.resourceAccounts.*` and `iam.oauth.integrations.*` are
  organization-scoped. The server resolves the scope from the verified login:
  `TENANT` binds `"0"`, `ORGANIZATION` binds its positive organization id.
  Missing or contradictory scope fails closed.
- List, retrieve, update, delete, create lookups, duplicate checks, client
  binding, cascaded client/secret/surface writes, and exchange-context reads
  all carry the resolved scope. Another organization's row is reported as not
  found.
- Other OAuth admin tables keep their existing tenant-level contract; this
  change is intentionally limited to the developer-management resources.
- The backend OpenAPI authority documents the scope on all eight affected
  operations. The derived SDK inputs do not carry operation descriptions and
  were left unchanged.

## Files

- `crates/sdkwork-routes-iam-backend-api/src/handlers.rs`
- `crates/sdkwork-routes-iam-backend-api/src/oauth_handlers.impl.rs`
- `crates/sdkwork-routes-iam-backend-api/src/oauth_management.rs`
- `crates/sdkwork-routes-iam-backend-api/tests/iam_backend_postgres_integration.rs`
- `apis/backend-api/iam/sdkwork-iam-backend-api.openapi.yaml`

## Verification

- `cargo check -p sdkwork-routes-iam-backend-api` — passed.
- `cargo test -p sdkwork-routes-iam-backend-api --lib` and the route-standard
  test — passed.
- `cargo test -p sdkwork-routes-iam-backend-api --test iam_backend_postgres_integration backend_postgres_oauth_developer_management_is_bound_to_the_login_organization -- --nocapture`
  against a migrated temporary PostgreSQL 18 database — 1 passed. It covers
  organization A/B and tenant-global list isolation, rejected cross-org
  update/delete, and API-created integration + resource-account rows under both
  an ORGANIZATION login (positive organization) and a TENANT login (sentinel
  `0`).
- `check-pagination.mjs --workspace .`, Rust naming/manifest gates — passed
  (naming reports existing warnings only).
- `check-api-operation-patterns.mjs --workspace .` — passed.
- `check-tenant-isolation-sql.mjs --root .` still reports 20 pre-existing
  findings in unrelated IAM files; none are in the changed OAuth
  developer-management files.

## Residual

The full existing OAuth list regression uses the full environment router and
fails in this local harness while issuing a bootstrap credential (503); the
new business-router organization-scope regression passes. No SDK generation
was run because the API shape and derived inputs did not change.
