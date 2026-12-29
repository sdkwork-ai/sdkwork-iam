# OEM seed scripts

Generated per-OEM seed SQL keyed by the OEM binding's catalog key. Do not hand-edit:
run `pnpm run admin:iam-oem-seeds:generate` after changing `etc/oem/<key>/oem.json` or the
feature rules in `tools/generate-oem-seed-sql.mjs`, then verify with
`pnpm run check:oem-seeds`.

- `001_oem_bootstrap.sql` — language-neutral OEM tenant, root organization, and
  platform installation identity/brand/domain/capability metadata.
- `010_oem_capability_<feature>.sql` — capability-gated catalog data listed in
  `seed.manifest.json` with `requires: ["feature:<id>"]`.
- `locales/<locale>/001_oem_brand_name.sql` — locale-specific brand display copy.

Execution order follows `DATABASE_FRAMEWORK_SPEC.md` §8.5: shared common, shared
locale, OEM common, OEM locale. Every script is idempotent and secret-free.
