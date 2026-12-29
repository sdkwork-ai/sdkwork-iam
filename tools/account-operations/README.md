# Account Operations

Owner: `sdkwork-iam` maintainers.

Server-only account operations tooling owned by IAM and shared with backend deployments.

- [`iam-account/`](iam-account/README.md) — canonical `iam-account` command for
  server-side account registration, declarative account types, password reset,
  and role assignment through the IAM app-api/backend-api authorities. No
  listener, no raw SQL, no passwords in argv. Verification:
  `node tools/account-operations/iam-account/iam-account.test.mjs`.
