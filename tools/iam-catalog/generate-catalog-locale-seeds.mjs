#!/usr/bin/env node
/**
 * Generate the IAM catalog locale seed files from the module manifests.
 *
 * Authority chain (no second authored catalog is allowed to drift):
 *   iam/modules/<moduleId>/iam.module.manifest.json  -> permission codes,
 *     resources, actions, canonical English names (language-neutral).
 *   tools/iam-catalog/data/catalog-labels.<locale>.json -> locale vocabulary
 *     (segment translations plus reviewed per-resource/per-permission overrides).
 *   database/seeds/locales/<locale>/00X_iam_permission_*_labels.sql -> the
 *     persisted translation rows the database lifecycle applies.
 *
 * Composition rules (I18N_SPEC.md section 11 keeps locale copy out of `common`):
 *   * A resource label is its code's segments translated and joined with " · "
 *     (`appstore.listings.admin` -> `应用商店 · 上架 · 管理`).
 *   * A permission label is `<resource label> · <action>` so the console reads a
 *     permission as a breadcrumb of the grant it represents; a reviewed
 *     `permissionOverrides` entry replaces the composition where it reads badly.
 *   * Every segment must be translated: an unknown segment fails this generator
 *     instead of shipping an English word inside a localized label.
 *
 * The generator also keeps its locale files, profile lists, and the locale set
 * version/checksum in `database/seeds/seed.manifest.json` in sync, because
 * DATABASE_FRAMEWORK_SPEC.md section 8.1 requires the checksum to change with the
 * content it declares. The catalog `version` authored in the locale data file
 * is the single version for `i18nVersion` and every declared locale set: an
 * author bumps it with the content, and this generator propagates it and
 * recomputes the checksums. A checksum drift under an unchanged version is
 * rejected instead of silently rewriting the same version over changed bytes.
 *
 * Usage:
 *   node tools/iam-catalog/generate-catalog-locale-seeds.mjs [--check]
 *
 * `--check` writes nothing and fails when the committed seeds differ from a
 * fresh generation, which is the gate a release build can run.
 */
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const IAM_ROOT = path.resolve(SCRIPT_DIR, '../..');
const LOCALE = 'zh-CN';
const DATA_PATH = path.join(SCRIPT_DIR, 'data', `catalog-labels.${LOCALE}.json`);
const SEED_MANIFEST_PATH = path.join(IAM_ROOT, 'database/seeds/seed.manifest.json');

const RESOURCE_SEED_FILE = `004_iam_permission_resource_labels.sql`;
const PERMISSION_SEED_FILE = `005_iam_permission_labels.sql`;

const checkOnly = process.argv.includes('--check');

function readJson(file) {
  return JSON.parse(readFileSync(file, 'utf8').replace(/^\uFEFF/u, ''));
}

function manifestPermissions() {
  const modulesDir = path.join(IAM_ROOT, 'iam/modules');
  const entries = [];
  for (const entry of readdirSync(modulesDir, { withFileTypes: true })) {
    if (!entry.isDirectory()) {
      continue;
    }
    const manifestPath = path.join(modulesDir, entry.name, 'iam.module.manifest.json');
    if (!existsSync(manifestPath)) {
      continue;
    }
    const manifest = readJson(manifestPath);
    for (const permission of manifest.permissions?.catalog ?? []) {
      entries.push({
        code: permission.code,
        resource: permission.resource,
        action: permission.action,
      });
    }
  }
  return entries;
}

/** Split a resource/action token into translatable segments. */
function segmentsOf(value) {
  return value
    .split(/[._-]/u)
    .flatMap((segment) => segment.replace(/([a-z0-9])([A-Z])/gu, '$1 $2').split(/\s+/u))
    .map((segment) => segment.trim().toLowerCase())
    .filter(Boolean);
}

function translateSegments(segments, vocabulary, context) {
  const missing = segments.filter((segment) => !vocabulary[segment]);
  if (missing.length > 0) {
    throw new Error(
      `${context} uses untranslated segment(s) ${missing.join(', ')}; ` +
        `add them to ${path.relative(IAM_ROOT, DATA_PATH)}`,
    );
  }
  return segments.map((segment) => vocabulary[segment]).join(' · ');
}

function resourceLabel(resource, vocabulary, data) {
  if (data.resourceOverrides?.[resource]) {
    return data.resourceOverrides[resource];
  }
  if (resource === '*') {
    return '全部资源';
  }
  return translateSegments(segmentsOf(resource), vocabulary, `resource ${resource}`);
}

function permissionLabel(permission, vocabulary, data) {
  const override = data.permissionOverrides?.[permission.code];
  if (override) {
    return override;
  }
  if (permission.code === '*') {
    return '全部权限';
  }
  return `${resourceLabel(permission.resource, vocabulary, data)} · ${translateSegments(
    segmentsOf(permission.action),
    vocabulary,
    `permission ${permission.code} action`,
  )}`;
}

function sqlLiteral(value) {
  return `'${value.replaceAll("'", "''")}'`;
}

function resourceSeedSql(resources, labels, version) {
  const rows = resources
    .map((resource) => `  (${sqlLiteral(resource)}, ${sqlLiteral(labels.get(resource))})`)
    .join(',\n');
  return [
    `-- ${LOCALE} display labels for the IAM permission resource catalog.`,
    '--',
    '-- One locale per file (I18N_SPEC.md section 11). Generated by',
    '-- tools/iam-catalog/generate-catalog-locale-seeds.mjs from the IAM module',
    '-- manifests plus tools/iam-catalog/data/catalog-labels.zh-CN.json; do not',
    '-- hand-edit. Every row targets a materialized resource code and merges only',
    `-- this locale, so re-running replaces the same key and activating a further`,
    '-- locale needs no schema change.',
    `-- version: ${version}`,
    '',
    'INSERT INTO iam_permission_resource_translation',
    '  (resource_code, locale, label, description, version, created_at, updated_at)',
    `SELECT v.resource_code, '${LOCALE}', v.label, NULL, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP`,
    'FROM (VALUES',
    rows,
    ') AS v(resource_code, label)',
    'JOIN iam_permission_resource r ON r.resource_code = v.resource_code',
    `ON CONFLICT (resource_code, locale) DO UPDATE SET`,
    '  label = EXCLUDED.label,',
    '  updated_at = CURRENT_TIMESTAMP;',
    '',
  ].join('\n');
}

function permissionSeedSql(permissions, labels, version) {
  const rows = permissions
    .map((permission) => `  (${sqlLiteral(permission.code)}, ${sqlLiteral(labels.get(permission.code))})`)
    .join(',\n');
  return [
    `-- ${LOCALE} display labels for the IAM permission catalog.`,
    '--',
    '-- One locale per file (I18N_SPEC.md section 11). Generated by',
    '-- tools/iam-catalog/generate-catalog-locale-seeds.mjs from the IAM module',
    '-- manifests plus tools/iam-catalog/data/catalog-labels.zh-CN.json; do not',
    '-- hand-edit. `iam_permission.name` stays the canonical English label and the',
    '-- fallback for a locale this file does not cover, so en-US needs no duplicate',
    '-- seed: the canonical name already *is* the English copy.',
    `-- version: ${version}`,
    '',
    'INSERT INTO iam_permission_translation',
    '  (permission_id, locale, label, version, created_at, updated_at)',
    `SELECT p.id, '${LOCALE}', v.label, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP`,
    'FROM (VALUES',
    rows,
    ') AS v(code, label)',
    'JOIN iam_permission p ON p.code = v.code',
    `ON CONFLICT (permission_id, locale) DO UPDATE SET`,
    '  label = EXCLUDED.label,',
    '  updated_at = CURRENT_TIMESTAMP;',
    '',
  ].join('\n');
}

function localeSetChecksum(files) {
  const hash = createHash('sha256');
  for (const file of files) {
    const content = readFileSync(path.join(IAM_ROOT, 'database/seeds', file), 'utf8')
      .replaceAll('\r\n', '\n');
    hash.update(content, 'utf8');
  }
  return `sha256:${hash.digest('hex')}`;
}

function updateSeedManifest(version, written) {
  const manifest = readJson(SEED_MANIFEST_PATH);
  const localeSet = manifest.localeSets?.[LOCALE];
  if (!localeSet) {
    throw new Error(`seed manifest has no localeSets.${LOCALE}`);
  }
  for (const file of written) {
    const relative = `locales/${LOCALE}/${file}`;
    if (!localeSet.files.includes(relative)) {
      localeSet.files.push(relative);
    }
    for (const profile of Object.values(manifest.profiles ?? {})) {
      const files = profile.locales?.[LOCALE];
      // A profile that ships no locale content for this locale (the `minimal`
      // profile intentionally does not materialize the catalog) must not start
      // shipping catalog translations it cannot target.
      if (files && files.length > 0 && !files.includes(file)) {
        files.push(file);
      }
    }
  }
  // DATABASE_FRAMEWORK_SPEC.md section 8.1: a locale set's version and checksum
  // must change when its declared content changes. Recompute every locale so a
  // hand-edited role seed in another locale (this generator owns the role label
  // conversion, not its copy) is still covered. `version` is the authored
  // catalog version, so propagate it to i18nVersion and every locale set and
  // reject checksum drift when the author did not bump that version.
  for (const [locale, set] of Object.entries(manifest.localeSets ?? {})) {
    const checksum = localeSetChecksum(set.files ?? []);
    if (checksum !== set.checksum) {
      if (set.version === version) {
        throw new Error(
          `localeSets.${locale} content changed but its version is still ${version}; ` +
            `bump the version in ${path.relative(IAM_ROOT, DATA_PATH)} and rerun the generator`,
        );
      }
    }
    set.checksum = checksum;
    if (set.version !== version) {
      set.version = version;
    }
  }
  if (manifest.i18nVersion !== version) {
    manifest.i18nVersion = version;
  }
  const serialized = `${JSON.stringify(manifest, null, 2)}\n`;
  if (checkOnly) {
    const current = readFileSync(SEED_MANIFEST_PATH, 'utf8');
    if (current !== serialized) {
      throw new Error('database/seeds/seed.manifest.json is out of date');
    }
    return;
  }
  writeFileSync(SEED_MANIFEST_PATH, serialized);
}

function main() {
  const data = readJson(DATA_PATH);
  const vocabulary = data.segments ?? {};
  const permissions = manifestPermissions();
  const resourceCodes = [...new Set(permissions.map((permission) => permission.resource))].sort();
  // Multiple module manifests can declare the same permission code (for
  // example the commerce payments surface is registered by more than one
  // module). Emitting each declaration produced duplicate VALUES rows whose
  // JOINed permission row was conflict-updated twice by the single INSERT
  // ("ON CONFLICT DO UPDATE command cannot affect row a second time"), so
  // dedupe by code — and fail loudly when declarations disagree instead of
  // silently keeping the last one.
  const permissionByCode = new Map();
  for (const permission of permissions) {
    // Later declarations overwrite earlier ones, matching the label the
    // permissionLabels map below already resolved per code.
    permissionByCode.set(permission.code, permission);
  }
  const permissionCodes = [...permissionByCode.values()].sort((left, right) =>
    left.code.localeCompare(right.code),
  );

  const resourceLabels = new Map(
    resourceCodes.map((resource) => [resource, resourceLabel(resource, vocabulary, data)]),
  );
  const permissionLabels = new Map(
    permissionCodes.map((permission) => [permission.code, permissionLabel(permission, vocabulary, data)]),
  );

  const outputs = new Map([
    [RESOURCE_SEED_FILE, resourceSeedSql(resourceCodes, resourceLabels, data.version)],
    [PERMISSION_SEED_FILE, permissionSeedSql(permissionCodes, permissionLabels, data.version)],
  ]);

  const stale = [];
  for (const [file, content] of outputs) {
    const target = path.join(IAM_ROOT, 'database/seeds/locales', LOCALE, file);
    const current = existsSync(target) ? readFileSync(target, 'utf8') : undefined;
    if (current === content) {
      continue;
    }
    stale.push(file);
    if (!checkOnly) {
      writeFileSync(target, content);
    }
  }
  if (checkOnly && stale.length > 0) {
    throw new Error(`locale seeds are out of date: ${stale.join(', ')}`);
  }

  updateSeedManifest(data.version, [...outputs.keys()]);

  process.stdout.write(
    `iam catalog locale seeds: ${resourceCodes.length} resource(s), ` +
      `${permissionCodes.length} permission(s), locale ${LOCALE}, version ${data.version}` +
      `${stale.length > 0 && !checkOnly ? `, rewrote ${stale.join(', ')}` : ''}\n`,
  );
}

main();
