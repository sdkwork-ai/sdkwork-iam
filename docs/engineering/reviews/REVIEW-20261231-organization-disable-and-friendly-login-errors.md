# Organization Disable Gating and Friendly Login Errors

- Date: `2026-12-31`
- Owner: `sdkwork-iam`, shared login surfaces
- Scope: organization-scoped session resolution, login-context selection, and browser-login failure display

## Organization lifecycle rule

An organization's lifecycle is driven by `iam_organization.status`: an `active`
organization with an active membership may sign in regardless of KYB
`verification_status`; a `disabled` organization must lose all organization
access and login capability immediately.

- `iam_session_principal_active` requires the organization to be `active` for
  `ORGANIZATION` sessions (PostgreSQL and the SQLite resolver parity query).
- `IamSessionAuthorizationScopeSource` resolves organization sessions only for
  active organizations with active memberships, so cached authorization scope
  cannot outlive the organization.
- Organization status updates and soft deletes set `status = 'disabled'`; the
  database trigger revokes organization role bindings, organization sessions,
  and OAuth grants in the same transaction.
- Login-context selection revalidates organization status before issuing a
  session and returns `403 / iam_login_organization_disabled` with the message
  `selected organization is disabled` instead of the generic membership
  rejection.

## Friendly login errors

- The browser-login overlay maps stable problem codes (`40103`, `40304`, and
  organization/login lifecycle business codes) to localized Chinese and English
  explanations instead of displaying raw English wire details on the primary
  card.
- The card shows the stable error code line when present; raw server detail,
  trace id, OAuth error, and callback data remain available under the
  expandable diagnostics and copied support report.
- Added localized keys for disabled organization, forbidden organization,
  expired login flow, enterprise-login disabled, missing organization, and
  credential failures.

## Verification

| Command | Result |
| --- | --- |
| `cargo test -p sdkwork-iam-web-adapter --lib iam_session::tests` | 21 passed, 0 failed |
| `cargo test -p sdkwork-iam-web-adapter --lib authorization_scope::tests` | 1 passed, 0 failed |
| `pnpm --dir packages/client/ui-sdkwork-iam exec tsc-compat -p tsconfig.tests.json --noEmit` | passed |
| `pnpm exec vitest run packages/client/ui-sdkwork-iam/tests/sign-in-overlay.client.spec.tsx -t "explains a 40103|explains a disabled|uses a captured"` | 3 passed |
| `pnpm exec vitest run packages/client/ui-sdkwork-iam/tests/sign-in-overlay.client.spec.tsx` | 30 passed, 3 pre-existing login-step failures from duplicate React in the sibling cloudrouter workspace |

The PostgreSQL app-router fixture in this workspace currently fails at deploy
credential admission (`Deploy credential issuer is not allowed`) before reaching
the login-selection assertion; the adapter unit suites above cover the changed
session and authorization-scope predicates.
