# IAM Organization Login Session Verification Regression

- Date: `2026-12-31`
- Owner: `sdkwork-iam`
- Scope: `iam_session` request resolution (`sdkwork-iam-web-adapter`)
- Authority: `sdkwork-iam/docs/architecture/decisions/ADR-20261206-enterprise-certification.md`

## Problem

Personal (`TENANT`) login succeeded while enterprise (`ORGANIZATION`) login failed
with `40103 invalid or expired IAM session`. The failure surfaced during OAuth
completion (`POST /app/v3/api/oauth/authorizations/{id}/completions`): the login
endpoint issued a valid `ORGANIZATION` session, then the dual-token resolver
rejected every request carrying it.

Production evidence: a freshly created `ORGANIZATION` session belonged to an
active organization whose `verification_status` was `unverified` (the default
for self-service enterprise workspaces). The session liveness predicate in
`iam_session_principal_active` required `o.verification_status = 'verified'`
for `login_scope = 'ORGANIZATION'`, so the resolver query matched zero rows and
returned `None` → `40103`. The same predicate is shared by the dual-token,
auth-token and access-token session lookups.

`e96534f1` had already decoupled KYB verification from login eligibility in the
app-api handlers (active organization + active membership suffice), but
`cdb0437f` added the verification requirement back in the adapter's shared
session predicate.

## Fix

- Removed `AND o.verification_status = 'verified'` from
  `iam_session_principal_active`; organization sessions now require only an
  active matching membership in an active organization, matching the SQLite
  resolver and the app-api login eligibility rules.
- Kept certification checks where they belong: `session_member_org`,
  `refresh_organization_console_authorization` and
  `has_fixed_organization_console_owner` still require a verified organization
  before retaining `iam.organization_enterprise_console.manage`.
- Updated the predicate assertions and added
  `organization_session_resolution_accepts_an_unverified_active_organization`.

## Verification

| Command | Result |
| --- | --- |
| `cargo test -p sdkwork-iam-web-adapter --lib iam_session::tests` | 21 passed, 0 failed |
| Production PostgreSQL predicate check on the rejected session | `with_verified_gate = 0`, `without_verified_gate = 1` |
| `rustfmt --edition 2021 --check crates/sdkwork-iam-web-adapter/src/iam_session.rs` | passed |
