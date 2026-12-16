import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';

const root = process.cwd();
const baseline = fs.readFileSync(
  path.join(root, 'database/ddl/baseline/postgres/0001_iam_baseline.sql'),
  'utf8',
).replace(/\r\n/g, '\n');
const migration = fs.readFileSync(
  path.join(root, 'database/migrations/postgres/0079_iam_permission_groups.up.sql'),
  'utf8',
).replace(/\r\n/g, '\n');
const schema = fs.readFileSync(path.join(root, 'database/contract/schema.yaml'), 'utf8');
const tableRegistry = JSON.parse(
  fs.readFileSync(path.join(root, 'database/contract/table-registry.json'), 'utf8'),
);
const sqlScope = JSON.parse(
  fs.readFileSync(path.join(root, 'database/contract/sql-scope.json'), 'utf8'),
);
const epochGuards = fs.readFileSync(
  path.join(root, 'database/migrations/postgres/0080_iam_permission_group_epoch_guards.up.sql'),
  'utf8',
).replace(/\r\n/g, '\n');
const replacementFk = fs.readFileSync(
  path.join(root, 'database/migrations/postgres/0081_iam_permission_group_replacement_fk.up.sql'),
  'utf8',
).replace(/\r\n/g, '\n');

test('0079 permission group migration is folded into the baseline', () => {
  const marker =
    '-- folded migration: migrations/postgres/0079_iam_permission_groups.up.sql';
  assert.equal(baseline.split(marker).length - 1, 1, '0079 must be folded exactly once');
  const foldedStart = baseline.indexOf(marker) + marker.length;
  const nextFolded = baseline.indexOf('\n-- folded migration:', foldedStart);
  const sentinel = baseline.indexOf('\n-- end folded migrations', foldedStart);
  const endCandidates = [nextFolded, sentinel].filter((index) => index >= 0);
  const nextMarker = endCandidates.length > 0 ? Math.min(...endCandidates) : -1;
  const folded = baseline
    .slice(foldedStart, nextMarker < 0 ? undefined : nextMarker)
    .trim();
  const body = migration
    .slice(migration.indexOf('BEGIN;') + 'BEGIN;'.length, migration.lastIndexOf('COMMIT;'))
    .trim();
  assert.equal(folded, body, 'folded 0079 body must match the upgrade migration');
});

test('permission group schema, membership, and installation association exist in the contract', () => {
  const tableNames = new Set(tableRegistry.tables.map((entry) => entry.table_name));
  for (const table of ['iam_permission_group', 'iam_permission_group_translation']) {
    assert.ok(tableNames.has(table), `${table} must be registered`);
    assert.match(schema, new RegExp(`- name: ${table}\\b`, 'u'));
  }
  for (const table of ['iam_permission_group', 'iam_permission_group_translation']) {
    assert.equal(sqlScope.tables[table], 'platform', `${table} is global catalog data`);
  }
  for (const source of [baseline, migration]) {
    assert.match(source, /CREATE TABLE IF NOT EXISTS iam_permission_group \(/u);
    assert.match(source, /CREATE TABLE IF NOT EXISTS iam_permission_group_translation \(/u);
    assert.match(source, /ALTER TABLE iam_permission\s+ADD COLUMN IF NOT EXISTS group_code TEXT/u);
    assert.match(
      source,
      /ALTER TABLE iam_application_installation\s+ADD COLUMN IF NOT EXISTS access_permission_groups_json JSONB NOT NULL DEFAULT '\[\]'::jsonb/u,
    );
  }
});

test('permission group constraints encode lifecycle and membership invariants', () => {
  for (const source of [baseline, migration]) {
    assert.match(source, /ck_iam_permission_group_kind/u);
    assert.match(source, /ck_iam_permission_group_status/u);
    assert.match(source, /ck_iam_permission_group_deprecated_replacement/u);
    assert.match(source, /ck_iam_permission_group_active_replacement/u);
    assert.match(source, /fk_iam_permission_group\b/u);
    assert.match(source, /fk_iam_permission_group_translation_group/u);
    assert.match(source, /ck_iam_application_installation_access_permission_groups/u);
  }
});

test('group metadata and installation group-link changes advance the authorization epoch', () => {
  for (const source of [baseline, epochGuards]) {
    assert.match(source, /trg_iam_permission_group_authz_epoch/u);
    assert.match(source, /trg_iam_installation_access_groups_authz_epoch/u);
    assert.match(source, /OLD\.access_permission_groups_json IS DISTINCT FROM NEW\.access_permission_groups_json/u);
  }
  const marker =
    '-- folded migration: migrations/postgres/0080_iam_permission_group_epoch_guards.up.sql';
  assert.equal(baseline.split(marker).length - 1, 1, '0080 must be folded exactly once');
});

test('deprecated group replacement references are enforced by the database', () => {
  for (const source of [baseline, replacementFk]) {
    assert.match(source, /fk_iam_permission_group_replacement/u);
    assert.match(source, /FOREIGN KEY \(replacement_group\)/u);
    assert.match(source, /DEFERRABLE INITIALLY DEFERRED/u);
  }
  const marker =
    '-- folded migration: migrations/postgres/0081_iam_permission_group_replacement_fk.up.sql';
  assert.equal(baseline.split(marker).length - 1, 1, '0081 must be folded exactly once');
});
