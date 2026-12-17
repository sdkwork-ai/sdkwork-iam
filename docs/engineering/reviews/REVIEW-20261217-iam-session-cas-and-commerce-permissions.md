# REVIEW-20261217: IAM session refresh CAS and commerce permission catalog

- Status: implemented (unit verification passed)
- Date: `2026-12-17`
- Owner: `sdkwork-iam`

## 1. Authorization refresh compare-and-set restored

`cdb0437f` (organization enterprise console) replaced the compare-and-set refresh in
`refresh_session_authorization_if_stale` with an unconditional update in a new
`refresh_session_authorization`, leaving `adopt_concurrent_session_refresh` unused and the
`session_refresh_does_not_overwrite_a_newer_authorization_epoch` regression test failing.

The test encodes a real guarantee: a refresh computed from an older authorization epoch must
never overwrite a snapshot a concurrent request already persisted at a newer epoch (otherwise
the session carries an old permission snapshot stamped with the new epoch).

Restored in `refresh_session_authorization`:

- read the session row's current `authz_epoch` as the compare-and-set token;
- persist with `WHERE id = $1 AND tenant_id = $5 AND organization_id = $6 AND user_id = $7 AND
  principal_kind = 'user' AND revoked_at IS NULL AND authz_epoch IS NOT DISTINCT FROM $8`;
- when `rows_affected() != 1`, call `adopt_concurrent_session_refresh(pg, context)` and accept
  the winner's snapshot only when it carries the live epoch (a revoked session or still-stale
  snapshot keeps failing closed).

The function can again refresh `TENANT` sessions (`organization_id` is `"0"` / absent):
`resolve_session_scopes` receives the tenant-level `None` scope, and only a positive
organization scope is checked against the fixed organization console owner. The previous
unconditional shape returned `false` for every tenant-level user session whose epoch advanced.

The regression test now inspects `pub async fn refresh_session_authorization` and asserts the
`authz_epoch IS NOT DISTINCT FROM $8` predicate, the `expected_session_epoch` bind, the
`rows_affected() != 1` branch, and the adoption call.

## 2. Commerce marketing permissions added to the canonical manifest

`sdkwork-promotion` operations declare `commerce.marketing.read` and `commerce.marketing.manage`
in its OpenAPI authority and `agent.app.config.json`, but the IAM canonical commerce manifest
(`iam/modules/commerce/iam.module.manifest.json`) never published them. The enterprise-admin
repository contract test therefore failed.

Added both permissions (resource `commerce.marketing`, actions `read`/`manage`, active, since
`1.2.0`) and the `commerce.commerce_marketing` feature group. The locale label seed already
contained `commerce.marketing.*`. The module registry materializes manifest permissions into
`iam_permission` at startup, so no hand-seeded row is needed.

## Verification

| Command | Result |
| --- | --- |
| `cargo test -p sdkwork-iam-web-adapter --lib` | **448 passed, 0 failed, 4 ignored** (the previously failing `session_refresh_does_not_overwrite_a_newer_authorization_epoch` now passes) |
| `cargo test -p sdkwork-routes-iam-backend-api --lib` | 124 passed, 0 failed |
| `node tools/validators/validate-iam-module-manifests.mjs` | all module manifests valid (commerce included) |
| `node ../sdkwork-specs/tools/check-api-operation-patterns.mjs --workspace .` | passed |
| `node ../sdkwork-specs/tools/check-tenant-isolation-sql.mjs --root .` | passed |
| `node --test tests/repository-contract.test.mjs` (`sdkwork-enterprise-admin`) | **41 passed, 0 failed** after the permission catalog fix |

## PostgreSQL integration regression

A local PostgreSQL cluster was started from `D:\sdkwork-space\.local-pg` on port `55432`
(`pg_hba.conf` trust for loopback) and the ignored enterprise-order suites were run with
`SDKWORK_DATABASE_URL=postgres://postgres@127.0.0.1:55432/postgres`:

| Suite | Result |
| --- | --- |
| `enterprise_order_cancel_postgres` | 3 passed, 0 failed (includes the new publisher-list organization-scope test) |
| `enterprise_authorization_postgres` | 2 passed, 0 failed |
| `enterprise_seat_management_postgres` | 8 passed, 0 failed |

Other opt-in PostgreSQL suites in the repository were not run this round.
