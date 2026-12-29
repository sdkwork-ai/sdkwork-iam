#!/usr/bin/env node
/**
 * Generate per-OEM database seed SQL from the selected OEM bindings.
 *
 * Authority chain:
 *   etc/oem/oem.catalog.json + etc/oem/<key>/oem.json -> OEM identity, brand,
 *     primary domain, production tenant/organization, and capability set.
 *   database/seeds/seed.manifest.json -> active locales and OEM seed profiles.
 *   database/seeds/oems/<key>/** -> generated, idempotent OEM SQL.
 *
 * Rules (DATABASE_FRAMEWORK_SPEC.md sections 6.4 and 8.5,
 * OEM_DEPLOYMENT_SPEC.md section 7.2):
 *   * Language-neutral OEM structural/bootstrap values live in
 *     oems/<key>/001_oem_bootstrap.sql.
 *   * Capability-gated data scripts live in oems/<key>/010_oem_capability_*.sql
 *     and are declared in the profile with requires: ["feature:<id>"].
 *   * Localized brand display copy lives in
 *     oems/<key>/locales/<locale>/*.sql.
 *   * The manifest oems.<key> version/checksum and profile oems lists are
 *     generated together with the files so they cannot drift.
 *
 * Usage:
 *   node tools/generate-oem-seed-sql.mjs [--check]
 *
 * `--check` writes nothing and fails when committed OEM seed files or the
 * manifest differ from a fresh generation.
 */
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const IAM_ROOT = path.resolve(SCRIPT_DIR, '..');
const OEM_CATALOG_PATH = path.join(IAM_ROOT, 'etc/oem/oem.catalog.json');
const SEED_MANIFEST_PATH = path.join(IAM_ROOT, 'database/seeds/seed.manifest.json');
const SEEDS_DIR = path.join(IAM_ROOT, 'database/seeds');
const MODULES_DIR = path.join(IAM_ROOT, 'iam/modules');

const checkOnly = process.argv.includes('--check');

/**
 * Capability feature -> data initialization rules. A binding feature listed
 * here produces a gated OEM seed script; a feature without a rule is still a
 * valid runtime feature flag and produces no script.
 */
const FEATURE_SEED_RULES = {
  'persona.developer': {
    personaRoles: {
      active: ['developer', 'creator', 'manager', 'employee', 'partner', 'visitor'],
      inactive: ['learner', 'teacher'],
    },
    personaInterests: {
      active: [
        'recommendation',
        'employment',
        'certification',
        'language',
        'ai-skills',
        'development',
        'content',
        'management',
      ],
      inactive: ['postgraduate', 'civil-service', 'study-abroad', 'k12'],
    },
  },
  'persona.education': {
    personaRoles: {
      active: ['learner', 'teacher', 'employee', 'partner', 'visitor'],
      inactive: ['manager', 'developer', 'creator'],
    },
    personaInterests: {
      active: [
        'postgraduate',
        'recommendation',
        'employment',
        'civil-service',
        'study-abroad',
        'certification',
        'language',
        'k12',
        'ai-skills',
      ],
      inactive: ['development', 'content', 'management'],
    },
  },
};

const ALL_PERSONA_ROLES = [
  'learner',
  'employee',
  'teacher',
  'partner',
  'manager',
  'developer',
  'creator',
  'visitor',
];

const ALL_PERSONA_INTERESTS = [
  'postgraduate',
  'recommendation',
  'employment',
  'civil-service',
  'study-abroad',
  'certification',
  'language',
  'k12',
  'ai-skills',
  'development',
  'content',
  'management',
];

function readJson(filePath) {
  return JSON.parse(readFileSync(filePath, 'utf8').replace(/^\uFEFF/u, ''));
}

function sqlLiteral(value) {
  return `'${String(value).replaceAll("'", "''")}'`;
}

function sqlList(values) {
  return values.map(sqlLiteral).join(', ');
}

function normalizeDomain(value) {
  return String(value ?? '').trim().toLowerCase();
}

function isValidSemver(value) {
  return typeof value === 'string' && /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/u.test(value);
}

function bumpPatch(version) {
  if (!isValidSemver(version)) return '1.0.0';
  const [major, minor, patch] = version.split('.').map(Number);
  return `${major}.${minor}.${patch + 1}`;
}

function loadBindings() {
  const catalog = readJson(OEM_CATALOG_PATH);
  const entries = Object.entries(catalog.oems ?? {});
  if (entries.length === 0) {
    throw new Error(`${path.relative(IAM_ROOT, OEM_CATALOG_PATH)} declares no OEM bindings`);
  }
  const bindings = [];
  for (const [key, entry] of entries) {
    const bindingPath = path.join(IAM_ROOT, 'etc/oem', entry.binding);
    if (!existsSync(bindingPath)) {
      throw new Error(`OEM binding ${key} is missing: ${path.relative(IAM_ROOT, bindingPath)}`);
    }
    const binding = readJson(bindingPath);
    if (binding.key !== key) {
      throw new Error(`OEM binding ${key} declares key=${JSON.stringify(binding.key)}`);
    }
    const capabilities = binding.capabilities ?? {};
    const modules = Array.isArray(capabilities.modules) ? capabilities.modules : [];
    const features = Array.isArray(capabilities.features) ? capabilities.features : [];
    if (modules.length > 0) {
      if (!modules.includes('iam-kernel')) {
        throw new Error(`OEM binding ${key} capabilities.modules must include iam-kernel`);
      }
      for (const moduleId of modules) {
        if (!existsSync(path.join(MODULES_DIR, moduleId, 'iam.module.manifest.json'))) {
          throw new Error(`OEM binding ${key} capability module ${moduleId} has no module manifest`);
        }
      }
    }
    const production = binding.environments?.production;
    if (!production) {
      throw new Error(`OEM binding ${key} must declare environments.production`);
    }
    bindings.push({ key, binding, modules, features, production });
  }
  return bindings;
}

function buildOemFiles({ key, binding, features, production }, activeLocales) {
  const tenantId = String(production.tenantId ?? '').trim();
  const organizationId = String(production.organizationId ?? '').trim();
  if (!/^\d+$/u.test(tenantId) || tenantId === '0') {
    throw new Error(`OEM binding ${key} production tenantId must be a positive decimal string`);
  }
  if (!/^\d+$/u.test(organizationId)) {
    throw new Error(`OEM binding ${key} production organizationId must be a decimal string`);
  }
  const domain = normalizeDomain(binding.brand.primaryDomain);
  const displayName = binding.brand.displayName;
  const installationId = `tapp_${tenantId}_${organizationId}_sdkwork_platform`;
  const appId = `app_${tenantId}`;
  const tenantCode = key.toUpperCase().replaceAll('-', '_');
  const oemMetadata = JSON.stringify({
    oem: {
      key,
      domain,
      capabilities: {
        modules: Array.isArray(binding.capabilities?.modules) ? binding.capabilities.modules : [],
        features: Array.isArray(binding.capabilities?.features) ? binding.capabilities.features : [],
      },
    },
  });

  const files = new Map();
  const commonEntries = [];
  const localeEntriesByLocale = new Map();

  const bootstrapPath = `oems/${key}/001_oem_bootstrap.sql`;
  files.set(
    bootstrapPath,
    [
      `-- OEM bootstrap for ${key} (${domain}).`,
      '--',
      '-- Generated by tools/generate-oem-seed-sql.mjs from etc/oem/' + key + '/oem.json.',
      '-- Do not hand-edit. Idempotent upserts only: no credentials or secrets.',
      `-- tenant=${tenantId} organization=${organizationId}`,
      '',
      'INSERT INTO iam_tenant (id, code, name, status, created_at, updated_at)',
      `VALUES (${sqlLiteral(tenantId)}, ${sqlLiteral(tenantCode)}, ${sqlLiteral(displayName)}, 'active', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)`,
      'ON CONFLICT (id) DO UPDATE SET',
      '  code = EXCLUDED.code,',
      '  name = EXCLUDED.name,',
      '  status = EXCLUDED.status,',
      '  updated_at = CURRENT_TIMESTAMP;',
      '',
      'INSERT INTO iam_organization (',
      '  id, tenant_id, parent_organization_id, code, name, path, status,',
      '  organization_kind, tenant_boundary_kind, data_boundary_kind,',
      '  app_boundary_enabled, verification_status, created_at, updated_at',
      ')',
      'VALUES (',
      `  ${sqlLiteral(organizationId)}, ${sqlLiteral(tenantId)}, NULL, 'root', ${sqlLiteral(`${displayName} Root Organization`)}, ${sqlLiteral(`/${organizationId}`)}, 'active',`,
      `  'team', 'exclusive', 'tenant', 0, 'verified', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP`,
      ')',
      'ON CONFLICT (tenant_id, id) DO UPDATE SET',
      '  parent_organization_id = EXCLUDED.parent_organization_id,',
      '  code = EXCLUDED.code,',
      '  name = EXCLUDED.name,',
      '  path = EXCLUDED.path,',
      '  status = EXCLUDED.status,',
      '  updated_at = CURRENT_TIMESTAMP;',
      '',
      '-- Platform installation row carries the OEM brand and primary domain.',
      'UPDATE iam_application_installation SET',
      `  app_id = ${sqlLiteral(appId)},`,
      `  tenant_id = ${sqlLiteral(tenantId)},`,
      `  organization_id = ${sqlLiteral(organizationId)},`,
      "  instance_key = 'default',",
      `  display_name = ${sqlLiteral(displayName)},`,
      "  environment = 'prod',",
      "  application_type = 'pc',",
      "  status = 'enabled',",
      `  primary_domain = ${sqlLiteral(domain)},`,
      `  domain_config_json = COALESCE(domain_config_json, '{}'::jsonb) || ${sqlLiteral(oemMetadata)}::jsonb,`,
      `  access_permissions_json = '["iam.self"]'::jsonb,`,
      '  activated_at = CURRENT_TIMESTAMP,',
      '  updated_at = CURRENT_TIMESTAMP',
      `WHERE id = ${sqlLiteral(installationId)};`,
      '',
      'INSERT INTO iam_application_installation (',
      '  id, app_id, tenant_id, organization_id, instance_key, display_name,',
      '  environment, application_type, status, primary_domain, domain_config_json,',
      '  access_permissions_json, runtime_config_json, provisioned_at, activated_at,',
      '  created_at, updated_at',
      ')',
      'SELECT',
      `  ${sqlLiteral(installationId)}, ${sqlLiteral(appId)}, ${sqlLiteral(tenantId)}, ${sqlLiteral(organizationId)}, 'default', ${sqlLiteral(displayName)},`,
      `  'prod', 'pc', 'enabled', ${sqlLiteral(domain)}, ${sqlLiteral(oemMetadata)}::jsonb,`,
      `  '["iam.self"]'::jsonb, '{}'::jsonb, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP,`,
      '  CURRENT_TIMESTAMP, CURRENT_TIMESTAMP',
      'WHERE NOT EXISTS (',
      `  SELECT 1 FROM iam_application_installation WHERE id = ${sqlLiteral(installationId)}`,
      ');',
      '',
    ].join('\n'),
  );
  commonEntries.push(bootstrapPath);

  const featureEntries = [];
  for (const feature of features) {
    const rule = FEATURE_SEED_RULES[feature];
    if (!rule) {
      continue;
    }
    const fileToken = feature.replace(/[^a-z0-9]+/gu, '_');
    const featurePath = `oems/${key}/010_oem_capability_${fileToken}.sql`;
    files.set(
      featurePath,
      [
        `-- OEM capability data for feature:${feature} (${key}).`,
        '--',
        '-- Generated by tools/generate-oem-seed-sql.mjs; capability-gated by',
        `-- seeds/seed.manifest.json requires: ["feature:${feature}"].`,
        '',
        'UPDATE iam_persona_role',
        `SET status = CASE WHEN code IN (${sqlList(rule.personaRoles.active)}) THEN 'active' ELSE 'inactive' END,`,
        '    updated_at = CURRENT_TIMESTAMP',
        `WHERE owner_tenant_id = '0' AND code IN (${sqlList(ALL_PERSONA_ROLES)});`,
        '',
        'UPDATE iam_persona_interest',
        `SET status = CASE WHEN code IN (${sqlList(rule.personaInterests.active)}) THEN 'active' ELSE 'inactive' END,`,
        '    updated_at = CURRENT_TIMESTAMP',
        `WHERE owner_tenant_id = '0' AND code IN (${sqlList(ALL_PERSONA_INTERESTS)});`,
        '',
      ].join('\n'),
    );
    featureEntries.push({ file: featurePath, requires: [`feature:${feature}`] });
  }

  const localeEntries = {};
  const displayNames = binding.brand.displayNames ?? {};
  for (const locale of activeLocales) {
    const localizedName = displayNames[locale];
    if (!localizedName || localizedName === displayName) {
      continue;
    }
    const localePath = `oems/${key}/locales/${locale}/001_oem_brand_name.sql`;
    files.set(
      localePath,
      [
        `-- ${locale} display copy for OEM ${key}.`,
        '--',
        '-- Generated by tools/generate-oem-seed-sql.mjs from etc/oem/' + key + '/oem.json',
        '-- brand.displayNames; one locale per file (I18N_SPEC.md section 11).',
        '',
        'UPDATE iam_application_installation',
        `SET display_name = ${sqlLiteral(localizedName)}, updated_at = CURRENT_TIMESTAMP`,
        `WHERE tenant_id = ${sqlLiteral(tenantId)} AND id = ${sqlLiteral(installationId)};`,
        '',
      ].join('\n'),
    );
    localeEntriesByLocale.set(locale, [localePath]);
  }

  return { files, commonEntries, featureEntries, localeEntries, localeEntriesByLocale };
}

function main() {
  const seedManifest = readJson(SEED_MANIFEST_PATH);
  const activeLocales = Array.isArray(seedManifest.activeLocales) ? seedManifest.activeLocales : [];
  const bindings = loadBindings();
  const expectedFiles = new Map();
  const generatedByKey = new Map();

  for (const binding of bindings) {
    const generated = buildOemFiles(binding, activeLocales);
    generatedByKey.set(binding.key, generated);
    for (const [relative, content] of generated.files) {
      expectedFiles.set(relative, content);
    }
  }

  const nextManifest = JSON.parse(JSON.stringify(seedManifest));
  const previousOems = seedManifest.oems ?? {};
  const nextOems = {};
  const profileOemLists = new Map();

  for (const binding of bindings) {
    const { key } = binding;
    const generated = generatedByKey.get(key);
    const files = [
      ...generated.commonEntries,
      ...generated.featureEntries.map((entry) => entry.file),
    ];
    for (const localePaths of generated.localeEntriesByLocale.values()) {
      files.push(...localePaths);
    }
    const hash = createHash('sha256');
    for (const file of files) {
      hash.update(Buffer.from(expectedFiles.get(file).replaceAll('\r\n', '\n'), 'utf8'));
    }
    const checksum = `sha256:${hash.digest('hex')}`;
    const previous = previousOems[key];
    let version;
    if (previous && previous.checksum === checksum && isValidSemver(previous.version)) {
      version = previous.version;
    } else if (previous && isValidSemver(previous.version)) {
      version = bumpPatch(previous.version);
    } else {
      version = '1.0.0';
    }
    nextOems[key] = { version, checksum, files };

    const common = [
      ...generated.commonEntries,
      ...generated.featureEntries.map((entry) => (
        entry.requires?.length ? { file: entry.file, requires: entry.requires } : entry.file
      )),
    ];
    const locales = {};
    for (const [locale, paths] of generated.localeEntriesByLocale) {
      locales[locale] = paths;
    }
    profileOemLists.set(key, { common, locales });
  }

  nextManifest.oems = nextOems;
  for (const [profileName, profile] of Object.entries(nextManifest.profiles ?? {})) {
    if (!profile || typeof profile !== 'object' || profileName === 'minimal') {
      continue;
    }
    const oems = {};
    for (const binding of bindings) {
      oems[binding.key] = profileOemLists.get(binding.key);
    }
    profile.oems = oems;
  }

  const expectedManifestText = `${JSON.stringify(nextManifest, null, 2)}\n`;
  const actualManifestText = readFileSync(SEED_MANIFEST_PATH, 'utf8').replace(/^\uFEFF/u, '');
  const mismatches = [];

  for (const [relative, content] of expectedFiles) {
    const absolute = path.join(SEEDS_DIR, relative);
    if (!existsSync(absolute)) {
      mismatches.push(`missing ${relative}`);
      continue;
    }
    const actual = readFileSync(absolute, 'utf8').replace(/^\uFEFF/u, '');
    if (actual !== content) {
      mismatches.push(`stale ${relative}`);
    }
  }
  if (actualManifestText !== expectedManifestText) {
    mismatches.push('stale database/seeds/seed.manifest.json');
  }

  if (checkOnly) {
    if (mismatches.length > 0) {
      for (const mismatch of mismatches) {
        console.error(`oem seed check failed: ${mismatch}`);
      }
      process.exit(1);
    }
    console.log('oem seed check passed');
    return;
  }

  for (const [relative, content] of expectedFiles) {
    const absolute = path.join(SEEDS_DIR, relative);
    mkdirSync(path.dirname(absolute), { recursive: true });
    writeFileSync(absolute, content, 'utf8');
  }
  writeFileSync(SEED_MANIFEST_PATH, expectedManifestText, 'utf8');

  // Report undeclared authored files under seeds/oems so a retired capability
  // script cannot silently remain outside the manifest.
  const oemDir = path.join(SEEDS_DIR, 'oems');
  if (existsSync(oemDir)) {
    for (const key of readdirSync(oemDir, { withFileTypes: true })) {
      if (!key.isDirectory()) continue;
      const walk = (dir) => {
        for (const entry of readdirSync(dir, { withFileTypes: true })) {
          const absolute = path.join(dir, entry.name);
          if (entry.isDirectory()) {
            walk(absolute);
          } else if (entry.isFile() && entry.name.endsWith('.sql')) {
            const relative = path.relative(SEEDS_DIR, absolute).replaceAll('\\', '/');
            if (!expectedFiles.has(relative)) {
              console.warn(`warning: ${relative} is not produced by the OEM seed generator`);
            }
          }
        }
      };
      walk(path.join(oemDir, key.name));
    }
  }
  console.log(`generated ${expectedFiles.size} OEM seed file(s) for ${bindings.length} OEM binding(s)`);
}

try {
  main();
} catch (error) {
  console.error(`oem seed generation failed: ${error.message}`);
  process.exit(1);
}
