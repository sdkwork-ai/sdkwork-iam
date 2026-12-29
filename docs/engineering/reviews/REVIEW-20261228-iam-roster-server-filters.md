# REVIEW-20261228 IAM roster server filters and department member counts

## Background

The enterprise-admin organization member page and its session-management picker were walking the
full IAM organization roster (and the full user directory) to filter status, exclude a department,
or resolve a handful of member names. IAM now owns these projections server-side.

## API changes

- `organizationMemberships.roster.list`
  - `status`: `all | active | inactive | locked` (effective user account status; omitted/all keeps
    every active membership)
  - `exclude_department_id`: exclude members with an active assignment in that department
  - `user_id`: exact single-member resolution
  - `user_ids`: comma-separated batch resolution (deduplicated, at most 200)
  - response rows keep membership `status` and add effective `userStatus` and `lastLoginAt`, so
    consumers no longer page the IAM users directory to overlay account facts
- `organizationMemberships.list`
  - `user_id`: exact membership resolution for mutations without a full membership walk
- `departments.list`
  - `memberCount`: unique active members in the department subtree, computed in the list SQL.

## Implementation

- `crates/sdkwork-routes-iam-backend-api/src/directory_crud.impl.rs`:
  roster filters/params and embedded user status/last-login projection.
- `crates/sdkwork-routes-iam-backend-api/src/management.rs`:
  membership `user_id` filter and department subtree `memberCount`.
- `tools/generators/materialize-iam-v3-openapi-boundaries.mjs` and generated backend
  OpenAPI/TypeScript SDK parameter surfaces updated.

## Validation

- `cargo check -p sdkwork-routes-iam-backend-api` passed (only pre-existing warnings in sibling
  IAM crates and `directory_crud.impl.rs`).
- Enterprise-admin consumer validation: `enterpriseAdminOrganizationService.test.mjs` 26/26,
  `organizationMembersPage.ui.test.tsx` 36/36; `typecheck-strict` own=0.
