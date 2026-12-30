import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { pathToFileURL } from "node:url";
import { validateDatabaseFramework } from "../../../../sdkwork-specs/tools/check-database-framework-standard.mjs";

const iamRoot = path.resolve(import.meta.dirname, "../../..");

function readText(relativePath) {
  return fs.readFileSync(path.join(iamRoot, relativePath), "utf8");
}

const REQUIRED_DB_SCRIPTS = [
  "db:validate",
  "db:plan",
  "db:init",
  "db:migrate",
  "db:seed",
  "db:status",
  "db:drift",
  "db:drift:check",
  "db:materialize:contract",
  "db:bootstrap",
];

test("IAM database module satisfies DATABASE_FRAMEWORK_SPEC layout and lifecycle scripts", () => {
  const result = validateDatabaseFramework(iamRoot);
  assert.equal(result.skipped, false, "sdkwork-iam must own database/");
  assert.equal(result.ok, true, result.failures.join("; "));
});

test("IAM workspace exposes governed database lifecycle entrypoints", () => {
  const packageJson = JSON.parse(readText("package.json"));
  for (const scriptName of REQUIRED_DB_SCRIPTS) {
    assert.ok(packageJson.scripts?.[scriptName], `package.json must define ${scriptName}`);
  }
  assert.equal(
    packageJson.scripts?.["check:database"],
    "node scripts/run-database-contract-check.mjs",
  );
  assert.equal(
    packageJson.scripts?.["test:contract:database"],
    "node --test tests/contract/database-framework.contract.test.mjs tests/contract/iam-database-contract-alignment.test.mjs tests/contract/iam-permission-group-database.test.mjs",
  );
});

test("IAM database contract check runs framework validation and table alignment", async () => {
  const module = await import(
    pathToFileURL(path.join(iamRoot, "scripts/run-database-contract-check.mjs")).href
  );
  const plan = module.createDatabaseContractCheckPlan({ cwd: iamRoot });
  assert.equal(plan.length, 5);
  assert.match(plan[0].args.join(" "), /check-database-framework-standard\.mjs/u);
  assert.match(plan[1].args[0], /iam-database-contract-alignment\.test\.mjs/u);
  assert.match(plan[2].args.join(" "), /check-sql-tenant-scope\.mjs/u);
  assert.match(plan[3].args[0], /sql-scope\.contract\.test\.mjs/u);
  // The OAuth column-drift gate guards baseline+migration coverage for the
  // columns the OAuth handlers reference.
  assert.match(plan[4].args[0], /check-oauth-column-drift\.mjs/u);
});

test("IAM database host integrates sdkwork-database lifecycle orchestrator", () => {
  const rootCargo = readText("Cargo.toml");
  // The workspace key follows the dependency package name (NAMING_SPEC section
  // 3.1: kebab-case on the package/dependency plane), while consumers import the
  // snake_case lib target. Accept either spelling so a rename between the planes
  // does not read as a missing dependency.
  assert.match(rootCargo, /sdkwork[-_]database[-_]config/u);
  assert.match(rootCargo, /sdkwork[-_]database[-_]sqlx/u);
  assert.match(rootCargo, /sdkwork_database_lifecycle/u);
  assert.match(rootCargo, /sdkwork_database_spi/u);

  const databaseHostCargo = readText("crates/sdkwork-iam-database-host/Cargo.toml");
  assert.match(databaseHostCargo, /sdkwork_database_lifecycle/u);
  assert.match(databaseHostCargo, /sdkwork_database_spi/u);

  const databaseHostLib = readText("crates/sdkwork-iam-database-host/src/lib.rs");
  assert.match(databaseHostLib, /bootstrap_iam_database_from_env/u);
  assert.match(databaseHostLib, /LifecycleOrchestrator/u);
  assert.match(databaseHostLib, /\.init\(\)/u);
  assert.match(databaseHostLib, /\.migrate\(\)/u);
  assert.match(databaseHostLib, /SDKWORK_IAM_APP_ROOT/u);

  const databaseHostBin = readText("crates/sdkwork-iam-database-host/src/bin/sdkwork-iam-db.rs");
  assert.match(databaseHostBin, /Commands::Init/u);
  assert.match(databaseHostBin, /Commands::Bootstrap/u);
  assert.match(databaseHostBin, /apply_workspace_postgres_env/u);
  assert.doesNotMatch(databaseHostBin, /SDKWork Appbase IAM database/u);
});

test("IAM database host loads unified postgres profile before pool creation", () => {
  const databaseHostLib = readText("crates/sdkwork-iam-database-host/src/lib.rs");
  assert.match(databaseHostLib, /apply_workspace_postgres_env\(&app_root\)/u);
  assert.ok(
    fs.existsSync(
      path.join(iamRoot, "crates/sdkwork-iam-database-host/src/unified_postgres_env.rs"),
    ),
  );
});

test("IAM database README documents init and bootstrap lifecycle commands", () => {
  const readme = readText("database/README.md");
  for (const command of ["pnpm run db:init", "pnpm run db:bootstrap", "pnpm run check:database"]) {
    assert.match(readme, new RegExp(command.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "u"));
  }
  assert.match(readme, /sdkwork-iam-database-host/u);
});

test("IAM database contract declares sdkwork-iam ownership", () => {
  const manifest = JSON.parse(readText("database/database.manifest.json"));
  const prefixRegistry = JSON.parse(readText("database/contract/prefix-registry.json"));
  const schemaYaml = readText("database/contract/schema.yaml");

  assert.equal(manifest.owner, "sdkwork-iam");
  assert.equal(manifest.spi?.provider, "sdkwork-iam");
  assert.doesNotMatch(JSON.stringify(manifest), /appbase-platform|appbase-iam/u);
  assert.ok(prefixRegistry.prefixes.every((entry) => entry.owner === "sdkwork-iam"));
  assert.match(schemaYaml, /owner_team: sdkwork-iam/u);
  assert.doesNotMatch(schemaYaml, /appbase-platform|appbase-iam/u);
});

test("operational seed profile loads IAM subject and application bootstrap data", () => {
  const seedManifest = JSON.parse(readText("database/seeds/seed.manifest.json"));
  const common = seedManifest.profiles.operational.common;
  const defaultLocaleFiles = seedManifest.profiles.operational.locales["zh-CN"];

  // Assert membership rather than an exact array: the operational profile grows
  // with each governed catalog seed, and an equality assertion here turned every
  // such addition into a false regression.
  assert.ok(common.includes("002_default_iam_subject.sql"));
  assert.ok(common.includes("003_iam_application_bootstrap_seed.sql"));
  assert.ok(common.includes("004_iam_role_catalog_seed.sql"));
  assert.ok(defaultLocaleFiles.includes("001_iam_locale_display.sql"));
});

test("every declared seed locale file exists and belongs to its own locale directory", () => {
  const seedManifest = JSON.parse(readText("database/seeds/seed.manifest.json"));

  for (const [locale, localeSet] of Object.entries(seedManifest.localeSets)) {
    assert.ok(seedManifest.activeLocales.includes(locale) || localeSet.required === false);
    assert.ok(Array.isArray(localeSet.files));
    for (const file of localeSet.files) {
      assert.ok(
        file.startsWith(`locales/${locale}/`),
        `localeSets.${locale} must only reference its own locale directory, saw ${file}`,
      );
      assert.ok(
        fs.existsSync(path.join(iamRoot, "database/seeds", file)),
        `localeSets.${locale} references a missing seed file: ${file}`,
      );
    }
  }

  for (const [profileName, profile] of Object.entries(seedManifest.profiles)) {
    for (const file of profile.common) {
      assert.ok(
        fs.existsSync(path.join(iamRoot, "database/seeds/common", file)),
        `profiles.${profileName}.common references a missing seed file: ${file}`,
      );
    }
    for (const [locale, files] of Object.entries(profile.locales)) {
      assert.ok(localeSetIsDeclared(seedManifest, locale), `profiles.${profileName} uses undeclared locale ${locale}`);
      for (const file of files) {
        assert.ok(
          (seedManifest.localeSets[locale]?.files ?? []).includes(`locales/${locale}/${file}`),
          `profiles.${profileName}.locales.${locale} references ${file} outside the declared locale set`,
        );
      }
    }
  }
});

test("role catalog keeps language-neutral columns in common and display copy in locale seeds", () => {
  const commonSeed = readText("database/seeds/common/004_iam_role_catalog_seed.sql");
  const insertStart = commonSeed.indexOf("INSERT INTO iam_role");
  assert.ok(insertStart >= 0, "the common role catalog seed must insert the role catalog");
  const insertColumns = commonSeed.slice(insertStart, commonSeed.indexOf("VALUES", insertStart));
  assert.doesNotMatch(
    insertColumns,
    /label_i18n|description_i18n/u,
    "the common role catalog seed must not author localized display columns",
  );

  const seedManifest = JSON.parse(readText("database/seeds/seed.manifest.json"));
  for (const locale of ["zh-CN", "en-US"]) {
    const roleLabelFile = locale === "zh-CN" ? "003_iam_role_labels.sql" : "002_iam_role_labels.sql";
    assert.ok(
      seedManifest.localeSets[locale].files.includes(`locales/${locale}/${roleLabelFile}`),
      `localeSets.${locale} must declare the role label seed`,
    );
    const roleLabels = readText(`database/seeds/locales/${locale}/${roleLabelFile}`);
    // Role display copy lives in `iam_role_translation` (0073), one row per
    // (role, locale). The locale seed inserts that row for the standard catalog
    // and merges the same key on re-run, so a locale activation still needs no
    // schema change and no tenant literal.
    assert.match(roleLabels, /INSERT INTO iam_role_translation/u);
    assert.match(roleLabels, new RegExp(`SELECT r\\.id, '${locale}'`, "u"));
    assert.match(roleLabels, /JOIN iam_role r ON r\.code = v\.code AND r\.standard = 1/u);
    assert.match(roleLabels, /ON CONFLICT \(role_id, locale\) DO UPDATE SET/u);
  }
});

test("locale set checksums and versions track the seed content they declare", () => {
  const seedManifest = JSON.parse(readText("database/seeds/seed.manifest.json"));

  for (const [locale, localeSet] of Object.entries(seedManifest.localeSets)) {
    if (localeSet.files.length === 0) {
      continue;
    }
    // DATABASE_FRAMEWORK_SPEC section 8.1: a locale set's version and checksum
    // MUST change when its seed content changes. The set checksum covers the
    // declared files' bytes in declaration order, so a silent edit to a locale
    // seed without a manifest update fails here instead of shipping stale
    // initialization data.
    const hash = createHash("sha256");
    for (const file of localeSet.files) {
      const content = fs.readFileSync(path.join(iamRoot, "database/seeds", file), "utf8")
        .replaceAll("\r\n", "\n");
      hash.update(content, "utf8");
    }
    assert.equal(
      localeSet.checksum,
      `sha256:${hash.digest("hex")}`,
      `localeSets.${locale} checksum does not match its declared seed files`,
    );
    assert.match(localeSet.version, /^\d+\.\d+\.\d+$/u, `localeSets.${locale}.version must be semantic`);
  }
});

test("catalog locale seed manifest versions follow the authored locale catalog version", () => {
  const seedManifest = JSON.parse(readText("database/seeds/seed.manifest.json"));
  const localeData = JSON.parse(
    readText("tools/iam-catalog/data/catalog-labels.zh-CN.json"),
  );

  assert.equal(
    seedManifest.i18nVersion,
    localeData.version,
    "i18nVersion must match the locale catalog version authored in the generator data",
  );
  for (const [locale, localeSet] of Object.entries(seedManifest.localeSets)) {
    assert.equal(
      localeSet.version,
      localeData.version,
      `localeSets.${locale}.version must match the locale catalog version`,
    );
  }
});

test("role localization columns are declared by the baseline and the forward migration", () => {
  const baseline = readText("database/ddl/baseline/postgres/0001_iam_baseline.sql");
  const migration = readText(
    "database/migrations/postgres/0032_iam_role_catalog_localization.up.sql",
  );

  for (const source of [baseline, migration]) {
    assert.match(source, /ALTER TABLE iam_role/u);
    assert.match(source, /ADD COLUMN IF NOT EXISTS label_i18n TEXT NOT NULL DEFAULT '\{\}'/u);
    assert.match(source, /ADD COLUMN IF NOT EXISTS description_i18n TEXT NOT NULL DEFAULT '\{\}'/u);
    assert.match(source, /CHECK \(jsonb_typeof\(label_i18n::jsonb\) = 'object'\)/u);
    assert.match(source, /CHECK \(jsonb_typeof\(description_i18n::jsonb\) = 'object'\)/u);
  }

  assert.match(baseline, /-- folded migration: migrations\/postgres\/0032_iam_role_catalog_localization\.up\.sql/u);
  assert.match(migration, /^-- reversible: false$/mu);
  assert.match(migration, /^-- rollback: forward-fix/mu);
});

function localeSetIsDeclared(seedManifest, locale) {
  return Object.hasOwn(seedManifest.localeSets ?? {}, locale);
}

test("official-account unification migration is folded, irreversible, and forward-fix only", () => {
  const baseline = readText("database/ddl/baseline/postgres/0001_iam_baseline.sql");
  const migration = readText(
    "database/migrations/postgres/0033_official_account_unification.up.sql",
  );

  assert.match(migration, /^-- reversible: false$/mu);
  assert.match(migration, /^-- rollback: forward-fix/mu);
  assert.match(
    baseline,
    /-- folded migration: migrations\/postgres\/0033_official_account_unification\.up\.sql/u,
  );

  for (const source of [baseline, migration]) {
    assert.match(source, /ADD COLUMN IF NOT EXISTS maintainer_user_id TEXT/u);
    assert.match(source, /idx_iam_oauth_resource_account_maintainer/u);
    assert.match(source, /uk_iam_oauth_resource_account_provider_id/u);
    assert.match(source, /access_mode = 'self_managed_account'|'self_managed_account'/u);
  }

  // The legacy aggregate is retired in two steps: 0033 never drops it, and the
  // DROP only exists inside the separately approved 0034 block (which must stay
  // irreversible + forward-fix, exactly like 0033).
  assert.doesNotMatch(migration, /DROP\s+TABLE/iu);
  const dropMigration = readText(
    "database/migrations/postgres/0034_drop_iam_user_official_account.up.sql",
  );
  assert.match(dropMigration, /^-- reversible: false$/mu);
  assert.match(dropMigration, /^-- rollback: forward-fix/mu);
  assert.match(dropMigration, /DROP TABLE IF EXISTS iam_user_official_account/u);
  assert.match(
    baseline,
    /-- folded migration: migrations\/postgres\/0034_drop_iam_user_official_account\.up\.sql/u,
  );

  // The 0033 defect the real-database rehearsal exposed: it created the WeChat
  // client (and its web surface) before isolating a provider-identity conflict,
  // leaving an enabled client no account references. 0035 is the forward fix;
  // it must stay irreversible and forward-fix, and never drop a table.
  const cleanupMigration = readText(
    "database/migrations/postgres/0035_official_account_orphan_client_cleanup.up.sql",
  );
  assert.match(cleanupMigration, /^-- reversible: false$/mu);
  assert.match(cleanupMigration, /^-- rollback: forward-fix/mu);
  assert.doesNotMatch(cleanupMigration, /DROP\s+TABLE/iu);
  assert.match(cleanupMigration, /DELETE FROM iam_oauth_surface/u);
  assert.match(cleanupMigration, /DELETE FROM iam_oauth_client/u);
  assert.match(
    cleanupMigration,
    /NOT EXISTS \(\s*SELECT 1 FROM iam_oauth_resource_account ra\s*WHERE ra\.oauth_client_id = c\.id\s*\)/u,
    "0035 must only delete clients no resource account references",
  );
  assert.match(
    baseline,
    /-- folded migration: migrations\/postgres\/0035_official_account_orphan_client_cleanup\.up\.sql/u,
  );
});

test("oauth resource-account access mode is canonicalized and constrained (0036)", () => {
  const baseline = readText("database/ddl/baseline/postgres/0001_iam_baseline.sql");
  const migration = readText(
    "database/migrations/postgres/0036_iam_oauth_resource_account_access_mode_canonical.up.sql",
  );

  assert.match(migration, /^-- reversible: false$/mu);
  assert.match(migration, /^-- rollback: forward-fix/mu);
  // The retired spelling is rewritten in place, never dropped or coalesced to a
  // different posture.
  assert.match(migration, /SET access_mode = 'operator_authorized_account'/u);
  assert.match(migration, /WHERE access_mode = 'operator_managed'/u);
  // The canonical pair is enforced by the database, not only by readers.
  assert.match(migration, /ADD CONSTRAINT ck_iam_oauth_resource_account_access_mode/u);
  assert.match(
    migration,
    /CHECK \(access_mode IN \('self_managed_account', 'operator_authorized_account'\)\)/u,
  );
  assert.match(
    baseline,
    /-- folded migration: migrations\/postgres\/0036_iam_oauth_resource_account_access_mode_canonical\.up\.sql/u,
  );

  // The write boundary must canonicalize before the insert, or older admin
  // clients would trip the new constraint.
  const backend = readText("crates/sdkwork-routes-iam-backend-api/src/oauth_handlers.impl.rs");
  assert.match(backend, /fn canonical_access_mode\(value: &str\) -> Option<&'static str>/u);
  assert.match(backend, /"operator_authorized_account" \| "operator_managed"/u);
});

test("official-account migration orphan ledger is written by 0033 and retired by 0038", () => {
  const ledgerTable = "iam_official_account_migration_orphan";
  const migrationName = "0033_official_account_unification.up.sql";
  const migrationDir = "database/migrations/postgres";
  const baseline = readText("database/ddl/baseline/postgres/0001_iam_baseline.sql");

  // Every legacy row the unification cannot carry over is isolated, not silently
  // skipped: 0033 must create the ledger, insert into it, and report the count.
  const migration = readText(`${migrationDir}/${migrationName}`);
  assert.match(migration, new RegExp(`CREATE TABLE IF NOT EXISTS ${ledgerTable}`, "u"));
  assert.match(migration, new RegExp(`INSERT INTO ${ledgerTable}`, "u"));
  assert.match(migration, /reason/u);
  assert.match(migration, /RAISE NOTICE/u);
  assert.match(migration, /provider_account_conflict/u);

  // No other migration may know about it.
  for (const file of fs.readdirSync(path.join(iamRoot, migrationDir)).filter((name) => name.endsWith(".up.sql"))) {
    // 0033 writes the ledger; 0034 and 0038 retire the second official-account
    // system. No other migration may know about a table the runtime never owns.
    if (file === migrationName || file.startsWith("0034_") || file.startsWith("0038_")) {
      continue;
    }
    assert.doesNotMatch(
      readText(`${migrationDir}/${file}`),
      new RegExp(ledgerTable, "u"),
      `${file} must not reference the migration orphan ledger`,
    );
  }

  // 0038 retires the ledger with the same fail-closed rule 0034 documents for the
  // legacy table: it never drops unreviewed evidence.
  const retirement = readText(
    `${migrationDir}/0038_retire_official_account_migration_orphan.up.sql`,
  );
  assert.match(retirement, new RegExp(`DROP TABLE IF EXISTS ${ledgerTable}`, "u"));
  assert.match(retirement, /RAISE EXCEPTION/u);

  // The baseline only carries it inside the folded 0033 block.
  const foldedMarker = baseline.indexOf(`-- folded migration: migrations/postgres/${migrationName}`);
  assert.ok(foldedMarker >= 0, "baseline must carry the folded 0033 block");
  assert.ok(
    baseline.indexOf(ledgerTable) > foldedMarker,
    "the orphan ledger may only appear in the baseline through the folded 0033 block",
  );

  // No runtime handler may read or write it: it is migration evidence.
  const runtimeDirs = [
    "crates/sdkwork-routes-iam-app-api/src",
    "crates/sdkwork-routes-iam-backend-api/src",
    "crates/sdkwork-routes-iam-open-api/src",
    "crates/sdkwork-iam-web-adapter/src",
    "crates/sdkwork-iam-directory-repository-sqlx/src",
  ];
  for (const dir of runtimeDirs) {
    for (const file of fs.readdirSync(path.join(iamRoot, dir)).filter((name) => name.endsWith(".rs"))) {
      assert.doesNotMatch(
        readText(`${dir}/${file}`),
        new RegExp(ledgerTable, "u"),
        `${dir}/${file} must not read or write the migration orphan ledger`,
      );
    }
  }
});


test("IAM database seed hooks always provision the bootstrap admin and gate only its credential", () => {
  const databaseModule = readText("crates/sdkwork-iam-database-host/src/iam_database_module.rs");
  const databaseHostLib = readText("crates/sdkwork-iam-database-host/src/lib.rs");
  const bootstrapOperator = readText("crates/sdkwork-iam-bootstrap/src/bootstrap_account.rs");

  assert.match(databaseModule, /ensure_postgres_bootstrap_admin_user/u);
  assert.match(databaseHostLib, /ensure_postgres_bootstrap_admin_user/u);
  assert.match(bootstrapOperator, /DEFAULT_BOOTSTRAP_ADMIN_USERNAME/u);
  assert.match(bootstrapOperator, /DEFAULT_BOOTSTRAP_ADMIN_EMAIL/u);
  assert.match(bootstrapOperator, /PLATFORM_SUPER_ADMIN_ROLE_CODE/u);
  assert.match(bootstrapOperator, /bootstrap_admin_is_fully_provisioned/u);
  assert.match(bootstrapOperator, /rb\.principal_kind = 'user'/u);
  assert.match(bootstrapOperator, /rb\.scope_kind = 'tenant'/u);
  assert.match(bootstrapOperator, /p\.code = '\*'/u);
  assert.match(bootstrapOperator, /SDKWORK_IAM_BOOTSTRAP_PASSWORD_ENV/u);
  assert.match(bootstrapOperator, /if let Some\(password\) = password\.as_deref\(\)/u);
});

test("IAM database seed hooks provision the system developer from its own password env", () => {
  const databaseModule = readText("crates/sdkwork-iam-database-host/src/iam_database_module.rs");
  const databaseHostLib = readText("crates/sdkwork-iam-database-host/src/lib.rs");
  const bootstrapOperator = readText("crates/sdkwork-iam-bootstrap/src/bootstrap_account.rs");

  for (const source of [databaseModule, databaseHostLib]) {
    assert.match(source, /ensure_postgres_bootstrap_developer_user/u);
  }
  assert.match(bootstrapOperator, /DEFAULT_BOOTSTRAP_DEVELOPER_USERNAME/u);
  assert.match(bootstrapOperator, /DEFAULT_BOOTSTRAP_DEVELOPER_EMAIL/u);
  assert.match(bootstrapOperator, /PLATFORM_DEVELOPER_ROLE_CODE/u);
  assert.match(bootstrapOperator, /SDKWORK_IAM_DEVELOPER_PASSWORD_ENV/u);
  // The operations administrator must never inherit the super-admin bootstrap secret.
  assert.doesNotMatch(
    bootstrapOperator,
    /read_env_trimmed\(SDKWORK_IAM_DEVELOPER_PASSWORD_ENV\)\s*\.or_else/u,
  );
});

test("IAM database seed hooks provision the application publisher from its own password env", () => {
  const databaseModule = readText("crates/sdkwork-iam-database-host/src/iam_database_module.rs");
  const databaseHostLib = readText("crates/sdkwork-iam-database-host/src/lib.rs");
  const bootstrapOperator = readText("crates/sdkwork-iam-bootstrap/src/bootstrap_account.rs");

  for (const source of [databaseModule, databaseHostLib]) {
    assert.match(source, /ensure_postgres_bootstrap_publisher_user/u);
  }
  assert.match(bootstrapOperator, /DEFAULT_BOOTSTRAP_PUBLISHER_USERNAME/u);
  assert.match(bootstrapOperator, /DEFAULT_BOOTSTRAP_PUBLISHER_EMAIL/u);
  assert.match(bootstrapOperator, /APP_PUBLISHER_ROLE_CODE/u);
  assert.match(bootstrapOperator, /SDKWORK_IAM_PUBLISHER_PASSWORD_ENV/u);
  // The publisher must never inherit another subject's bootstrap secret.
  assert.doesNotMatch(
    bootstrapOperator,
    /read_env_trimmed\(SDKWORK_IAM_PUBLISHER_PASSWORD_ENV\)\s*\.or_else/u,
  );
  // Passwords stay out of SQL seeds and out of argv; the seed contains only the
  // deterministic role catalog rows.
  const commonSeed = readText("database/seeds/common/004_iam_role_catalog_seed.sql");
  assert.doesNotMatch(commonSeed, /argon2|SDKWORK_IAM_PUBLISHER_PASSWORD|publisher-secret/u);
});

test("default install initializes all system accounts with generated logged and audited passwords", () => {
  const databaseModule = readText("crates/sdkwork-iam-database-host/src/iam_database_module.rs");
  const databaseHostLib = readText("crates/sdkwork-iam-database-host/src/lib.rs");
  const bootstrapAccount = readText("crates/sdkwork-iam-bootstrap/src/bootstrap_account.rs");
  const bootstrapCredentials = readText("crates/sdkwork-iam-bootstrap/src/bootstrap_credentials.rs");

  for (const account of [
    "admin",
    "manager",
    "developer",
    "publisher",
    "open_developer",
    "ops",
    "finance",
    "content_operator",
  ]) {
    assert.match(
      bootstrapAccount,
      new RegExp(`ensure_postgres_bootstrap_${account}_user`, "u"),
      `bootstrap must provision the ${account} system account`,
    );
  }
  for (const source of [databaseModule, databaseHostLib]) {
    for (const fn of [
      "ensure_postgres_bootstrap_admin_user",
      "ensure_postgres_bootstrap_manager_user",
      "ensure_postgres_bootstrap_developer_user",
      "ensure_postgres_bootstrap_publisher_user",
      "ensure_postgres_bootstrap_open_developer_user",
      "ensure_postgres_bootstrap_ops_user",
      "ensure_postgres_bootstrap_finance_user",
      "ensure_postgres_bootstrap_content_operator_user",
    ]) {
      assert.match(source, new RegExp(fn, "u"), `database bootstrap hook must call ${fn}`);
    }
  }

  // Passwords are generated at initialization, not declared in seeds or source.
  assert.match(bootstrapCredentials, /generate_bootstrap_password/u);
  assert.match(bootstrapCredentials, /OsRng/u);
  assert.match(bootstrapCredentials, /BOOTSTRAP_CREDENTIAL_LOG_FILE/u);
  assert.match(bootstrapCredentials, /bootstrap-credentials\.log/u);
  assert.match(bootstrapCredentials, /SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG/u);
  assert.match(bootstrapCredentials, /mode\(0o600\)|from_mode\(0o600\)/u);
  assert.match(bootstrapCredentials, /from_mode\(0o700\)/u);
  assert.match(bootstrapCredentials, /iam\.bootstrap\.initial_credential/u);
  assert.match(bootstrapCredentials, /iam\.bootstrap\.system_account\.provisioned/u);
  assert.match(bootstrapCredentials, /iam_audit_event/u);
  assert.match(bootstrapCredentials, /iam_security_event/u);
  assert.match(bootstrapAccount, /finalize_postgres_bootstrap_account/u);
  assert.match(bootstrapAccount, /SDKWORK_IAM_OPS_PASSWORD_ENV/u);
  assert.match(bootstrapAccount, /SDKWORK_IAM_FINANCE_PASSWORD_ENV/u);
  assert.match(bootstrapAccount, /SDKWORK_IAM_CONTENT_OPERATOR_PASSWORD_ENV/u);
  assert.match(bootstrapAccount, /SDKWORK_IAM_OPEN_DEVELOPER_PASSWORD_ENV/u);

  for (const seedFile of [
    "database/seeds/common/001_bootstrap.sql",
    "database/seeds/common/002_default_iam_subject.sql",
    "database/seeds/common/003_iam_application_bootstrap_seed.sql",
    "database/seeds/common/004_iam_role_catalog_seed.sql",
    "database/seeds/common/005_iam_persona_catalog_seed.sql",
    "database/seeds/oems/birdcoder/001_oem_bootstrap.sql",
    "database/seeds/oems/aidaxuesheng/001_oem_bootstrap.sql",
  ]) {
    const seedSql = readText(seedFile);
    assert.doesNotMatch(seedSql, /\$argon2|SDKWORK_IAM_.*PASSWORD|bootstrap-credentials/iu, `${seedFile} must not contain credentials`);
  }
});

test("app_publisher role is declared in the manifest and seeded with localized labels", () => {
  const manifest = JSON.parse(readText("iam/modules/appstore/iam.module.manifest.json"));
  const role = manifest.roles.domainStandardRoles.find((entry) => entry.code === "app_publisher");
  assert.ok(role, "appstore manifest must declare the app_publisher role");
  assert.equal(role.name, "App Publisher");
  assert.equal(role.surface, "application");
  assert.equal(role.scope, "tenant");
  assert.equal(role.standard, true);
  assert.equal(role.assignable, true);
  assert.equal(role.bindingPrincipalKind, "user");
  for (const permission of [
    "deploy.downloads.read",
    "deploy.downloads.write",
    "appstore.listings.write",
    "appstore.moderation.appeal",
    "appstore.analytics.publisher",
  ]) {
    assert.ok(
      role.permissionPatterns.includes(permission),
      `app_publisher must include ${permission}`,
    );
  }
  assert.equal(manifest.catalogVersion, "1.2.0");

  const commonSeed = readText("database/seeds/common/004_iam_role_catalog_seed.sql");
  assert.match(
    commonSeed,
    /\('iam-role-100001-app-publisher', '100001', 'app_publisher', 'App Publisher', 'active', 'domain_standard', 'appstore', 'application', 1, 1, 'user', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP\)/u,
  );
  assert.match(commonSeed, /ON CONFLICT \(tenant_id, organization_id, code\) DO UPDATE SET/u);

  const roleLabels = {
    "en-US": readText("database/seeds/locales/en-US/002_iam_role_labels.sql"),
    "zh-CN": readText("database/seeds/locales/zh-CN/003_iam_role_labels.sql"),
  };
  assert.match(roleLabels["en-US"], /\('app_publisher', 'App Publisher', '[^']+'\)/u);
  assert.match(roleLabels["zh-CN"], /\('app_publisher', '应用发布者', '[^']+'\)/u);
  for (const labels of Object.values(roleLabels)) {
    assert.match(labels, /INSERT INTO iam_role_translation/u);
    assert.match(labels, /JOIN iam_role r ON r\.code = v\.code AND r\.standard = 1/u);
    assert.match(labels, /ON CONFLICT \(role_id, locale\) DO UPDATE SET/u);
  }
});

test("IAM component spec declares DATABASE_FRAMEWORK_SPEC and database verification", () => {
  const componentSpec = JSON.parse(readText("specs/component.spec.json"));
  const canonicalFiles = (componentSpec.canonicalSpecs ?? []).map((entry) => entry.file);
  assert.ok(canonicalFiles.includes("DATABASE_FRAMEWORK_SPEC.md"));
  assert.match(componentSpec.integration?.database ?? "", /sdkwork-iam-database-host/u);
  assert.ok((componentSpec.verification?.commands ?? []).includes("pnpm run check:database"));
});

/**
 * Folded-block ledger.
 *
 * `DATABASE_FRAMEWORK_SPEC.md` section 7.5 keeps the primary baseline as the
 * bootstrap anchor while the ordered migration set stays the upgrade path. The
 * legacy pre-template model is retired completely: `iam_application` and
 * `iam_application_package` are neither declared nor dropped by the baseline,
 * and the whole folded `0006` block is gone - it only re-declared index
 * statements the canonical section already declares, so removing it changes no
 * schema.
 *
 * Decided consequence: an install created before the template model is no
 * longer converged by the baseline, and a `0006` source migration restored
 * from history would re-introduce both the legacy drops and the duplicate
 * index declarations. Restore it only with a deliberate review, not by copying
 * the old bytes back.
 *
 * The ordered block list is pinned on purpose. Eight blocks are dangling (their
 * source migrations were deleted while the folded blocks stayed), which
 * `tools/fold-migration-into-baseline.mjs` reports as `[missing-source]` and
 * calls a lifecycle defect to repair. Repairing it is a reviewed change that
 * updates this ledger; until then the ledger turns a silent block deletion,
 * reorder, or duplicate into a failing test.
 */
const FOLDED_BLOCK_ORDER = [
  "migrations/postgres/0010_iam_api_key_runtime_context.up.sql",
  "migrations/postgres/0011_iam_application_installation_org_template_unique.up.sql",
  "migrations/postgres/0012_iam_service_account_credentials.up.sql",
  "migrations/postgres/0013_iam_session_principal_compatibility.up.sql",
  "migrations/postgres/0008_iam_query_performance_indexes.up.sql",
  "migrations/postgres/0009_wechat_identity_scope.up.sql",
  "migrations/postgres/0012_iam_service_account_credentials.up.sql",
  "migrations/postgres/0014_iam_scan_login_config.up.sql",
  "migrations/postgres/0015_iam_scan_login_modes.up.sql",
  "migrations/postgres/0016_iam_provider_accounts.up.sql",
  "migrations/postgres/0017_iam_provider_account_scopes.up.sql",
  "migrations/postgres/0018_iam_provider_account_organization_scope_and_identity_kind.up.sql",
  "migrations/postgres/0024_iam_user_official_account.up.sql",
  "migrations/postgres/0030_iam_authz_epoch.up.sql",
  "migrations/postgres/0026_iam_application_installation_oauth_client_id_unique.up.sql",
  "migrations/postgres/0031_iam_user_official_account_domains.up.sql",
  "migrations/postgres/0032_iam_role_catalog_localization.up.sql",
  "migrations/postgres/0033_official_account_unification.up.sql",
  "migrations/postgres/0034_drop_iam_user_official_account.up.sql",
  "migrations/postgres/0035_official_account_orphan_client_cleanup.up.sql",
  "migrations/postgres/0036_iam_oauth_resource_account_access_mode_canonical.up.sql",
  "migrations/postgres/0039_application_installation_environment_and_credential.up.sql",
  "migrations/postgres/0040_installation_deploy_link_and_provisioning_state.up.sql",
  "migrations/postgres/0041_retire_installation_template_columns.up.sql",
  "migrations/postgres/0042_drop_application_template_tables.up.sql",
  "migrations/postgres/0044_application_installation_ownership_scope.up.sql",
  "migrations/postgres/0045_application_factory_safety_guards.up.sql",
  "migrations/postgres/0021_iam_user_persona.up.sql",
  "migrations/postgres/0046_wechat_component_operator_platform.up.sql",
  "migrations/postgres/0048_iam_login_follow_qr.up.sql",
  "migrations/postgres/0049_iam_department_ordering_and_member_scope.up.sql",
  "migrations/postgres/0050_iam_department_version.up.sql",
  "migrations/postgres/0051_iam_personnel_roster_indexes.up.sql",
  "migrations/postgres/0052_iam_reporting_line_and_position_headcount.up.sql",
  "migrations/postgres/0053_iam_personnel_semantics_comments.up.sql",
  "migrations/postgres/0054_iam_application_enterprise_order.up.sql",
  "migrations/postgres/0055_iam_installation_credential_policy.up.sql",
  "migrations/postgres/0056_iam_enterprise_seat_management.up.sql",
  "migrations/postgres/0059_iam_role_principal_integrity.up.sql",
  "migrations/postgres/0064_iam_invite_program.up.sql",
  "migrations/postgres/0065_iam_official_account_message.up.sql",
  "migrations/postgres/0068_iam_application_login_policy.up.sql",
  "migrations/postgres/0073_iam_rbac_catalog_localization.up.sql",
  "migrations/postgres/0074_iam_enterprise_seat_reconcile_insert_and_manual_release.up.sql",
  "migrations/postgres/0075_iam_enterprise_directory_seat_reconcile.up.sql",
  "migrations/postgres/0058_iam_enterprise_order_cancellation_reason.up.sql",
  "migrations/postgres/0060_iam_permission_id_canonicalization.up.sql",
  "migrations/postgres/0061_iam_oauth_authorization_session_binding.up.sql",
  "migrations/postgres/0062_iam_organization_soft_delete_columns.up.sql",
  "migrations/postgres/0063_iam_enterprise_certification.up.sql",
  "migrations/postgres/0066_iam_oauth_provider_catalog_deactivate_unsupported.up.sql",
  "migrations/postgres/0067_iam_enterprise_certification_organization_default.up.sql",
  "migrations/postgres/0069_iam_role_menu_policy.up.sql",
  "migrations/postgres/0070_iam_role_organization_scope.up.sql",
  "migrations/postgres/0071_iam_oauth_scan_login_server_ips_repair.up.sql",
  "migrations/postgres/0072_iam_membership_lifecycle_tenant_user_bindings.up.sql",
  "migrations/postgres/0076_iam_login_binding_requirement.up.sql",
  "migrations/postgres/0025_iam_session_device_id.up.sql",
  "migrations/postgres/0027_iam_organization_tenant_scoped_identity.up.sql",
  "migrations/postgres/0038_retire_official_account_migration_orphan.up.sql",
  "migrations/postgres/0077_iam_role_bilingual_name_uniqueness.up.sql",
  "migrations/postgres/0078_iam_industry_directory_role_templates.up.sql",
  "migrations/postgres/0079_iam_permission_groups.up.sql",
  "migrations/postgres/0080_iam_permission_group_epoch_guards.up.sql",
  "migrations/postgres/0081_iam_permission_group_replacement_fk.up.sql",
  "migrations/postgres/0082_iam_application_sso_login_policy.up.sql",
  "migrations/postgres/0083_iam_enterprise_order_live_per_organization.up.sql",
  "migrations/postgres/0084_iam_organization_console_role_class_reconcile.up.sql",
  "migrations/postgres/0086_iam_developer_account_identity.up.sql",
  "migrations/postgres/0087_iam_commercial_platform_role_catalog.up.sql",
  "migrations/postgres/0088_iam_org_moderator_label_reconcile.up.sql",
  "migrations/postgres/0089_iam_tenant_profile_columns_reconcile.up.sql",
];

const FOLDED_BLOCKS_WITHOUT_SOURCE = [
  "migrations/postgres/0008_iam_query_performance_indexes.up.sql",
  "migrations/postgres/0009_wechat_identity_scope.up.sql",
  "migrations/postgres/0010_iam_api_key_runtime_context.up.sql",
  "migrations/postgres/0011_iam_application_installation_org_template_unique.up.sql",
  "migrations/postgres/0012_iam_service_account_credentials.up.sql",
  "migrations/postgres/0013_iam_session_principal_compatibility.up.sql",
  "migrations/postgres/0014_iam_scan_login_config.up.sql",
  "migrations/postgres/0015_iam_scan_login_modes.up.sql",
];

function foldedBlocks() {
  const lf = readText("database/ddl/baseline/postgres/0001_iam_baseline.sql").replace(/\r\n/g, "\n");
  const markers = [...lf.matchAll(/^-- folded migration: (\S+)$/gm)].map((match) => ({
    path: match[1],
    lineStart: match.index,
  }));
  // Authored baseline DDL may follow the last folded migration; the sentinel
  // keeps it out of the previous block instead of silently extending it.
  const sentinel = lf.match(/^-- end folded migrations$/m);
  const blocksEnd = sentinel ? sentinel.index : lf.length;
  return markers.map((marker, index) => {
    const start = marker.lineStart + `-- folded migration: ${marker.path}`.length + 1;
    const next = markers[index + 1];
    const end = next ? next.lineStart : blocksEnd;
    return { path: marker.path, body: lf.slice(start, end) };
  });
}

test("enterprise seat migration is folded and reverses only without 0056 data", () => {
  const migration = readText(
    "database/migrations/postgres/0056_iam_enterprise_seat_management.up.sql",
  ).replace(/\r+\n/g, "\n");
  const down = readText(
    "database/migrations/postgres/0056_iam_enterprise_seat_management.down.sql",
  ).replace(/\r+\n/g, "\n");
  const baseline = readText(
    "database/ddl/baseline/postgres/0001_iam_baseline.sql",
  ).replace(/\r+\n/g, "\n");
  const marker =
    "-- folded migration: migrations/postgres/0056_iam_enterprise_seat_management.up.sql";

  assert.ok(baseline.includes(marker));
  const body = migration
    .slice(migration.indexOf("BEGIN;") + "BEGIN;".length, migration.lastIndexOf("COMMIT;"))
    .trim();
  const foldedBody = foldedBlocks().find((block) => block.path === marker.slice("-- folded migration: ".length));
  assert.ok(foldedBody, "0056 must have exactly one folded block");
  assert.equal(foldedBody.body.trim(), body);
  assert.match(down, /^-- reversible: true$/mu);
  assert.match(down, /^-- rollback: down-migration/mu);
  assert.match(down, /RAISE EXCEPTION/u);
  assert.doesNotMatch(down, /\bDELETE\s+FROM\b/iu);
  assert.ok(
    down.indexOf("RAISE EXCEPTION") < down.indexOf("DROP TRIGGER"),
    "down-migration data guards must precede every DDL statement",
  );
  for (const trigger of [
    "trg_iam_tenant_member_enterprise_seats",
    "trg_iam_department_assignment_enterprise_seats",
    "trg_iam_organization_membership_enterprise_seats",
    "trg_iam_user_enterprise_seats",
  ]) {
    assert.match(migration, new RegExp(`CREATE TRIGGER ${trigger}`, "u"));
  }
});

test("role principal integrity is forward-folded without rewriting 0057", () => {
  const migration = readText(
    "database/migrations/postgres/0059_iam_role_principal_integrity.up.sql",
  ).replace(/\r+\n/g, "\n");
  const down = readText(
    "database/migrations/postgres/0059_iam_role_principal_integrity.down.sql",
  ).replace(/\r+\n/g, "\n");
  const historical = readText(
    "database/migrations/postgres/0057_iam_role_relation_integrity.up.sql",
  ).replace(/\r+\n/g, "\n");
  const marker = "-- folded migration: migrations/postgres/0059_iam_role_principal_integrity.up.sql";
  const foldedBody = foldedBlocks().find((block) => block.path === marker.slice("-- folded migration: ".length));
  const body = migration
    .slice(migration.indexOf("BEGIN;") + "BEGIN;".length, migration.lastIndexOf("COMMIT;"))
    .trim();
  assert.ok(foldedBody, "0059 must have exactly one folded block");
  assert.equal(foldedBody.body.trim(), body);
  assert.doesNotMatch(historical, /sdkwork_iam_role_binding_principal_reference_valid|fk_iam_role_exclusion_role/u);
  assert.match(migration, /CREATE TRIGGER trg_iam_role_binding_principal_integrity/u);
  assert.match(down, /DROP TRIGGER IF EXISTS trg_iam_role_binding_principal_integrity/u);
  assert.match(down, /DROP CONSTRAINT IF EXISTS fk_iam_role_exclusion_role/u);
  assert.match(down, /DROP CONSTRAINT IF EXISTS fk_iam_role_exclusion_excludes_role/u);
});

test("role bilingual name uniqueness is forward-folded from 0077", () => {
  const migration = readText(
    "database/migrations/postgres/0077_iam_role_bilingual_name_uniqueness.up.sql",
  ).replace(/\r+\n/g, "\n");
  const marker = "-- folded migration: migrations/postgres/0077_iam_role_bilingual_name_uniqueness.up.sql";
  const foldedBody = foldedBlocks().find((block) => block.path === marker.slice("-- folded migration: ".length));
  const body = migration
    .slice(migration.indexOf("BEGIN;") + "BEGIN;".length, migration.lastIndexOf("COMMIT;"))
    .trim();
  assert.ok(foldedBody, "0077 must have exactly one folded block");
  assert.equal(foldedBody.body.trim(), body);
  assert.match(migration, /CREATE UNIQUE INDEX IF NOT EXISTS uk_iam_role_tenant_org_name/u);
  assert.match(migration, /CREATE UNIQUE INDEX IF NOT EXISTS uk_iam_role_translation_tenant_org_locale_label/u);
  assert.match(migration, /CREATE TRIGGER trg_iam_role_translation_sync_scope/u);
  assert.match(migration, /RAISE EXCEPTION/u);
});

test("baseline carries no legacy application residue", () => {
  const baseline = readText("database/ddl/baseline/postgres/0001_iam_baseline.sql");

  // The retired tables are neither declared nor dropped nor referenced in any
  // other form. `(?![_a-z])` keeps the live `iam_application_template*` tables
  // and their indexes out of the check.
  assert.equal(
    (baseline.match(/iam_application(?:_package)?(?![_a-z])/gu) ?? []).length,
    0,
    "the retired iam_application / iam_application_package tables must not appear in the baseline at all",
  );

  // The whole folded 0006 block is gone: all six statements in it only
  // re-declared indexes that the canonical section already declares.
  assert.ok(
    !baseline.includes("0006_iam_application_standard"),
    "the folded 0006 block must not come back: its statements are already canonical",
  );
  assert.equal(
    foldedBlocks().filter((block) => block.path.includes("0006_iam_application_standard")).length,
    0,
  );

  // The retired Studio catalog and the legacy personnel table are retired as
  // debt too: no declaration, no retirement DDL, no mention may survive.
  assert.equal(
    (baseline.match(/studio_/gu) ?? []).length,
    0,
    "baseline must not mention the retired studio_* catalog",
  );
  assert.equal(
    (baseline.match(/iam_organization_member\b/gu) ?? []).length,
    0,
    "baseline must not mention the retired iam_organization_member table",
  );
});

test("OEM seed sets cover every OEM catalog binding and match declared files/checksums", () => {
  const catalog = JSON.parse(readText("etc/oem/oem.catalog.json"));
  const seedManifest = JSON.parse(readText("database/seeds/seed.manifest.json"));
  const oemKeys = Object.keys(catalog.oems);
  assert.ok(oemKeys.length >= 2);
  assert.deepEqual(Object.keys(seedManifest.oems ?? {}).sort(), [...oemKeys].sort());

  for (const key of oemKeys) {
    const oemSet = seedManifest.oems[key];
    assert.match(oemSet.version, /^\d+\.\d+\.\d+$/u, `oems.${key}.version must be semantic`);
    assert.ok(oemSet.files.length > 0, `oems.${key} must declare generated files`);
    const hash = createHash("sha256");
    for (const file of oemSet.files) {
      assert.ok(file.startsWith(`oems/${key}/`), `oems.${key} file ${file} must stay under oems/${key}/`);
      const absolute = path.join(iamRoot, "database/seeds", file);
      assert.ok(fs.existsSync(absolute), `declared OEM seed file is missing: ${file}`);
      hash.update(fs.readFileSync(absolute));
    }
    assert.equal(oemSet.checksum, `sha256:${hash.digest("hex")}`, `oems.${key} checksum drifted`);
  }
});

test("OEM profile seeds follow the binding identity, capabilities, and locale split", () => {
  const catalog = JSON.parse(readText("etc/oem/oem.catalog.json"));
  const seedManifest = JSON.parse(readText("database/seeds/seed.manifest.json"));
  const defaultProfile = seedManifest.profiles.operational;
  const standardProfile = seedManifest.profiles.standard;

  for (const key of Object.keys(catalog.oems)) {
    const binding = JSON.parse(readText(`etc/oem/${catalog.oems[key].binding}`));
    const production = binding.environments.production;
    const capabilities = binding.capabilities ?? {};
    const declaredFeatures = new Set(capabilities.features ?? []);
    const declaredModules = new Set(capabilities.modules ?? []);
    const declaredFiles = new Set(seedManifest.oems[key].files);

    for (const profile of [defaultProfile, standardProfile]) {
      const oemProfile = profile.oems?.[key];
      assert.ok(oemProfile, `profile must declare oems.${key}`);
      for (const entry of [...oemProfile.common, ...Object.values(oemProfile.locales ?? {}).flat()]) {
        const file = typeof entry === "string" ? entry : entry.file;
        assert.ok(declaredFiles.has(file), `${file} must be declared in oems.${key}.files`);
        if (typeof entry === "object" && entry.requires) {
          for (const requirement of entry.requires) {
            if (requirement.startsWith("feature:")) {
              assert.ok(
                declaredFeatures.has(requirement.slice("feature:".length)),
                `${key} profile requires undeclared feature ${requirement}`,
              );
            } else if (requirement.startsWith("module:")) {
              const moduleId = requirement.slice("module:".length);
              assert.ok(
                declaredModules.size === 0 || declaredModules.has(moduleId),
                `${key} profile requires undeclared module ${requirement}`,
              );
            } else {
              assert.fail(`unsupported OEM seed requirement ${requirement}`);
            }
          }
        }
      }
      for (const [locale, entries] of Object.entries(oemProfile.locales ?? {})) {
        for (const entry of entries) {
          const file = typeof entry === "string" ? entry : entry.file;
          assert.ok(
            file.startsWith(`oems/${key}/locales/${locale}/`),
            `${key} locale seed ${file} must live under locales/${locale}/`,
          );
        }
      }
    }

    const bootstrap = readText(`database/seeds/oems/${key}/001_oem_bootstrap.sql`);
    assert.ok(bootstrap.includes(`'${production.tenantId}'`), `${key} bootstrap must use binding tenantId`);
    assert.ok(
      bootstrap.includes(binding.brand.displayName),
      `${key} bootstrap must carry the binding display name`,
    );
    assert.ok(
      bootstrap.includes(binding.brand.primaryDomain),
      `${key} bootstrap must carry the binding primary domain`,
    );
    assert.ok(
      bootstrap.includes(`"key":"${key}"`),
      `${key} bootstrap must record the OEM key in installation metadata`,
    );

    for (const feature of declaredFeatures) {
      const featureFile = `oems/${key}/010_oem_capability_${feature.replace(/[^a-z0-9]+/gu, "_")}.sql`;
      if (fs.existsSync(path.join(iamRoot, "database/seeds", featureFile))) {
        assert.ok(
          defaultProfile.oems[key].common.some(
            (entry) => typeof entry === "object" && entry.file === featureFile
              && entry.requires?.includes(`feature:${feature}`),
          ),
          `${featureFile} must be capability-gated by feature:${feature}`,
        );
      }
    }
  }
});

test("OEM seed generator and checksum gate are wired into package scripts", () => {
  const packageJson = JSON.parse(readText("package.json"));
  assert.equal(packageJson.scripts?.["admin:iam-oem-seeds:generate"], "node tools/generate-oem-seed-sql.mjs");
  assert.equal(packageJson.scripts?.["check:oem-seeds"], "node tools/generate-oem-seed-sql.mjs --check");
  assert.match(packageJson.scripts?.["_sdkwork:check"] ?? "", /check:oem-seeds/u);
});

test("baseline folded-block ledger pins the known dangling upgrade path", () => {
  const blocks = foldedBlocks();
  assert.deepEqual(
    blocks.map((block) => block.path),
    FOLDED_BLOCK_ORDER,
    "folded block set, order, and multiplicity are pinned; repairing the lifecycle must update this ledger",
  );

  const dangling = [
    ...new Set(
      FOLDED_BLOCK_ORDER.filter(
        (blockPath) => !fs.existsSync(path.join(iamRoot, "database", blockPath)),
      ),
    ),
  ].sort();
  assert.deepEqual(
    dangling,
    FOLDED_BLOCKS_WITHOUT_SOURCE,
    "the dangling folded-block set is pinned; restoring a source migration must update this ledger",
  );
});

test("folded 0012 replay is split around 0013 and currently overrides it", () => {
  const blocks = foldedBlocks();
  const positionsOf0012 = blocks
    .map((block, index) => ({ path: block.path, index }))
    .filter((entry) => entry.path.includes("0012_iam_service_account_credentials"));
  const indexOf0013 = blocks.findIndex((block) =>
    block.path.includes("0013_iam_session_principal_compatibility"),
  );

  // Known defect, pinned rather than blessed: migration 0013 drops NOT NULL on
  // `iam_session.principal_id`, but a second, partial replay of 0012 sits after
  // it and sets NOT NULL back. The effective end state therefore contradicts the
  // migration order. Merging the two 0012 blocks or moving the second one before
  // 0013 silently flips `principal_id` to nullable - fix that deliberately (and
  // re-run the lifecycle against a real database), then update this test.
  assert.equal(
    positionsOf0012.length,
    2,
    "0012_iam_service_account_credentials is folded twice; see the note above before changing that",
  );
  assert.ok(
    positionsOf0012[0].index < indexOf0013 && indexOf0013 < positionsOf0012[1].index,
    "the second 0012 block must stay after 0013 until the contradiction is resolved deliberately",
  );
  assert.match(blocks[indexOf0013].body, /ALTER COLUMN principal_id DROP NOT NULL;/u);
  assert.match(blocks[positionsOf0012[1].index].body, /ALTER COLUMN principal_id SET NOT NULL;/u);
});
