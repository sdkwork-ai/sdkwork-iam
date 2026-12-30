# REVIEW-20261217: IAM roles organization scope

- Status: implemented (local unit verification passed)
- Date: `2026-12-17`
- Owner: `sdkwork-iam`
- Scope: `roles.*`, `roles.permissions.*`, `roles.menuPolicy.*`, `roleBindings.list`,
  `roleTemplates.apply`, `groups.list`, `serviceAccounts.list` used by the enterprise-admin
  `/roles` page

## Background

`/roles` is reached from the organization-facing enterprise console. The login scope is
resolved from the verified `auth_token`/`access_token` claims (`API_SPEC.md` §10.4):

- `ORGANIZATION` binds the positive caller organization and must read and write only that
  organization's rows;
- `TENANT` binds the tenant-level sentinel `0` by default and is not an unscoped admin
  credential.

Tenant-level (`organization_id = 0`) roles are the shared system-role catalog. The roles page
shows them in a separate `系统角色` tab and the console renders them read-only.

## Defects Fixed

1. **Organization session could mutate tenant-level system roles.** `role_organization_manageable`
   returned true for `organization_id = 0`, so an `ORGANIZATION` session could update/delete
   non-standard tenant-level roles, grant or revoke their permissions, and rewrite their menu
   policy through the API even though the list UI hid the edit buttons.
   `role_organization_manageable` now allows an `ORGANIZATION` session to manage only roles of
   its own organization; the tenant-level sentinel is read-only for it. A `TENANT` session
   keeps platform administration. (`role_organization_visible` still allows reading the system
   catalog for the `system` tab.)
2. **`roles.permissions.list` had no role visibility check.** It listed the grants of any role
   in the tenant by id (`rp.tenant_id = $1 AND rp.role_id = $2`). It now resolves the role and
   applies the same `role_organization_visible` guard as `roles.retrieve` (canonical role id is
   used for the query); a foreign organization's role answers `404 iam_role_not_found`.
3. **`groups.list` and `serviceAccounts.list` were tenant-wide.** Both tables carry
   `organization_id` and creation stamps the resolved scope, but the list SQL never filtered
   it. They now bind `organization_id = resolved scope` (`ORGANIZATION` → caller organization,
   `TENANT` → sentinel `0`), stopping the role-binding candidate pickers from exposing another
   organization's groups and service accounts.
4. **`roles.list` merged tenant-level and organization rows when `organization_scope` was
   omitted.** The SQL now binds exactly one `organization_id`:
   - explicit `system` → `0` (both login scopes);
   - explicit `current_organization` → caller organization, rejected with `40304` for `TENANT`;
   - omitted → caller organization for `ORGANIZATION`; tenant-level sentinel `0` for `TENANT`,
     which may still name one explicit `organization_id` target as an administrator.
   The OpenAPI parameter description was updated and the backend SDK / OpenAPI mirrors
   regenerated.
5. **`roleBindings.list` exposed tenant-scope bindings to an organization session.** The read
   visibility SQL now binds `b.organization_id = $2` and accepts only organization/department
   bindings of that organization (matching the existing mutation scope), so tenant-wide
   assignments are not visible to an `ORGANIZATION` login.
6. **`roleTemplates.apply` misclassified a `TENANT` session.** `organization_id_from_context`
   returns `Some("0")` for a tenant-level session, so the code treated it like an organization
   session and rejected an explicit target organization. The sentinel is now normalized away:
   `ORGANIZATION` stays pinned to its own organization, `TENANT` may name the target
   organization (or falls back to `0`).

## Verification

| Command | Result |
| --- | --- |
| `cargo test -p sdkwork-routes-iam-backend-api --lib` | 124 passed, 0 failed (includes the new `organization_session_reads_system_roles_but_only_manages_its_own` and updated `role_list_organization_scope_resolves_server_side` / binding visibility tests) |
| `node ../sdkwork-specs/tools/check-api-operation-patterns.mjs --workspace .` | passed |
| `node tools/generators/materialize-iam-v3-openapi-boundaries.mjs` | 86 app-api, 277 backend-api, 18 open-api operations materialized |
| `node sdks/sdkwork-iam-backend-sdk/bin/generate-sdk.mjs` | regenerated (only the roles.list scope description changed) |
| `node ../sdkwork-specs/tools/check-tenant-isolation-sql.mjs --root .` | passed (run after the role SQL changes) |

PostgreSQL integration tests remain `#[ignore]`d without `SDKWORK_DATABASE_URL`; the scope
changes are unit-tested at the resolver/guard level and compile against the SQLx queries.

## Residual

- `users.list` is the tenant-level identity directory (`iam_user` has no `organization_id`).
  The `/roles` binding picker no longer uses it for an `ORGANIZATION` session: it lists the
  caller organization's membership roster and maps those users into `user` candidates. The
  endpoint itself is unchanged for tenant administration.
- The `系统角色` tab remains readable for an `ORGANIZATION` session (explicit
  `organization_scope=system`) as the shared read-only system catalog; all writes to those
  roles are rejected by the owning API.

## Addendum 2026-12-31: `roles.list` follows verified login scope only

Supersedes the second residual above: an `ORGANIZATION` session may no longer request
`organization_scope=system` (it fails with `403 / 40304
iam_role_system_requires_tenant_session`), and a `TENANT` session may not request
`current_organization`. Omitted scope binds the verified login scope, and a foreign
`organization_id` target fails with `403 / 40304 iam_role_organization_scope_mismatch`.
The console role-visibility picker now requests one scope matching the login
(`current-organization` for an organization session, `system` for a tenant session)
instead of merging both. See `REVIEW-20261231-iam-roles-login-scope.md`.
