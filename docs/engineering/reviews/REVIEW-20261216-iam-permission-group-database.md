# REVIEW-20261216 — IAM Permission Group Database And Catalog Alignment

- Owner: sdkwork-iam
- Status: database/materialization and runtime API/issuance adoption landed; one module-ownership conflict remains open
- Follows: `REVIEW-20261216-permission-resource-standards.md` in `sdkwork-specs`

## 1. Delivered

| Area | Change |
| --- | --- |
| Migration | New `0079_iam_permission_groups` migration, folded byte-for-byte into the baseline. |
| Group catalog | `iam_permission_group` (code, module_id, domain, name, description, kind, status, since, replacement_group, sort_order) with kind/status/replacement constraints and indexes. |
| Localization | `iam_permission_group_translation` keyed by `(group_code, locale)` following the 0073 permission translation shape. |
| Membership | `iam_permission.group_code` nullable FK to `iam_permission_group(code)`; legacy ungrouped permissions stay valid. |
| Deploy association | `iam_application_installation.access_permission_groups_json JSONB NOT NULL DEFAULT '[]'` with an array check; explicitly separate from `access_permissions_json`. |
| Contract | Contract materializer now strips SQL comments and accepts multiline Rust table constants; 97 IAM tables materialized into `schema.yaml` / `table-registry.json`; Rust `IamTables` and TS `SDKWORK_IAM_TABLES` complete; SQL scope classifies the seven added/global tables. |
| Epoch and referential guards | 0080 adds authorization-epoch triggers for permission-group catalog changes and installation `access_permission_groups_json` changes; 0081 adds a deferrable FK for `replacement_group`. Both are folded into the baseline and applied to the isolated verification database. |
| Materializer | `PermissionsSection.groups`, `PermissionEntry.group`, role `permissionGroups` parsed; validation enforces group naming/ownership/completeness/lifecycle/platform rules; Postgres materialization upserts groups before permissions and writes `group_code`; role group references expand into effective role patterns; lock file records `permissionGroupCount`. |
| Initialization | Fresh isolated database (`sdkwork_ai_test_iampermverify`) initialized from baseline + migrations and seeded: 100 tables, 939 permissions, 475 permission groups, all 939 permissions grouped. |
| Regression repairs | Locale seed checksum refreshed; missing zh-CN segment `console` added; 0079 folded-block ledger pinned; new permission-group database contract test added. |
| Workspace | `align-permission-groups.mjs` deterministic migration applied to 89 manifests in the workspace (888 groups); `iam/modules` bundle and sibling `specs/iam.module.manifest.json` sources aligned; workspace group checker passes. |
| Runtime API | `TenantApplication` and provision/update/read commands carry `accessPermissionGroups`; manifest `backend.accessPermissionGroups` maps through Rust embedded bootstrap and TS application bootstrap; provisioning/update validate active non-platform groups; enable/readiness accept group-derived access; token issuance (delegated, bootstrap, service-account) uses explicit permissions ∪ group expansion; generated backend SDK and OpenAPI snapshots refreshed. |

## 2. Verification

```bash
# sdkwork-specs
node --test tools/check-permission-groups.test.mjs            # 10 pass
node tools/check-permission-groups.mjs --workspace D:/sdkwork-space   # passed

# sdkwork-iam
cargo test -p sdkwork-iam-module-registry --lib               # 6 pass
node --test tests/contract/iam-database-contract-alignment.test.mjs   # pass (97 tables)
node --test tests/contract/iam-permission-group-database.test.mjs    # 5 pass (with epoch/FK checks)
node --test tests/static/governance/iam-database-init-standard.test.mjs  # 24 pass
node tools/iam-catalog/generate-catalog-locale-seeds.mjs --check      # pass
pnpm run check:database                                       # pass

# Runtime API / SDK
cargo test -p sdkwork-iam-web-adapter --lib permission_group    # 2 pass
cargo test -p sdkwork-iam-web-adapter --lib app_manifest        # 9 pass
pnpm --dir apps/sdkwork-iam-common/packages/sdkwork-iam-application-bootstrap test  # 52 pass
SDKWORK_DATABASE_URL=<fresh-seeded-db> cargo test -p sdkwork-iam-web-adapter \
  --test installation_permission_groups_postgres -- --ignored     # 2 pass
node ./bin/publish-core.mjs --language typescript --project-dir . --action check/build  # pass
```

Fresh init was run against the isolated database with the repository lifecycle CLI
(`sdkwork-iam-db --app-root . init`, then `seed`) and verified by direct SQL: the 0079 tables,
`iam_permission.group_code`, and `iam_application_installation.access_permission_groups_json`
exist and materialization populated 475 groups for 939 permissions.

## 3. Open Items

1. **Duplicate module ownership conflict.** Both `sdkwork-enterprise-admin/specs/iam.module.manifest.json`
   and `sdkwork-settings/specs/iam.module.manifest.json` declare `moduleId = enterprise-settings`;
   the enterprise-admin repository's own contract test says Settings owns the catalog. Removing the
   duplicate tracked manifest requires explicit human confirmation under the destructive-operation
   standard. `sync-app-module-manifests.mjs --check` therefore still fails with the duplicate
   `moduleId`; the IAM bundle and workspace source manifests were aligned independently and the
   group checker passes.
2. **Group translations** are created/empty until locale seed tooling generates group-label rows;
   group names currently use the canonical English manifest `name`.
3. Existing uncommitted changes in `sdkwork-iam` that predate this review (enterprise console,
   OpenAPI, AGENTS sync, etc.) were not staged except for files in this change set.
