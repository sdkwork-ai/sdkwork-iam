# Tools

Owner: `sdkwork-iam` maintainers.

- `generate-oem-seed-sql.mjs` — generates `database/seeds/oems/<key>/` and the
  OEM sections of `database/seeds/seed.manifest.json` from `etc/oem` bindings.
  Run `pnpm run admin:iam-oem-seeds:generate` to regenerate and
  `pnpm run check:oem-seeds` to gate drift.
- `iam-catalog/generate-catalog-locale-seeds.mjs` — generates localized IAM
  authorization catalog seeds (`--check` gates drift).
- `account-operations/iam-account/` - server-only `iam-account` command for
  deployed account registration, declarative account types, password reset,
  and role assignment through IAM app-api/backend-api authorities. Verification:
  `node tools/account-operations/iam-account/iam-account.test.mjs`.
- `check-deployment-descriptor-sources.mjs`, `validators/`, and `generators/` —
  repository governance and OpenAPI/materialization tooling.
