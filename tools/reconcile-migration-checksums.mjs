#!/usr/bin/env node
/**
 * Print the one-time history reconciliation for a migration set whose files were
 * renamed or rewritten between releases.
 *
 * `ops_schema_migration_history` records the checksum of each applied migration
 * file. The lifecycle refuses to continue when a file's checksum no longer
 * matches its history row (`checksum_mismatch`), which is the guard that keeps
 * applied migrations immutable. A release that deliberately renames a migration
 * file, rewrites its SQL, or deletes a migration whose effect is now part of the
 * baseline therefore owes an environment a one-time reconciliation.
 *
 * This tool never writes: it prints SQL for review. It emits one `UPDATE` per
 * migration that exists on disk (version, current name, current sha256) and one
 * `DELETE` per retired version passed with `--retire`.
 *
 * Usage:
 *   node tools/reconcile-migration-checksums.mjs --retire 0043 > reconcile.sql
 *   psql "$SDKWORK_DATABASE_URL" -f reconcile.sql
 *
 * Run it from the repository root. `SDKWORK_DATABASE_URL` pins the schema
 * through `search_path`, so the statements are intentionally unqualified.
 * @module tools/reconcile-migration-checksums
 */
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'

const MIGRATIONS = path.resolve(import.meta.dirname, '../database/migrations/postgres')
const MODULE = 'iam'
const ENGINE = 'postgres'

/** Reads `--retire <version>` repeated; each names a migration removed upstream. */
function retiredVersions(argv) {
  const versions = []
  for (let index = 0; index < argv.length; index += 1) {
    if (argv[index] !== '--retire') continue
    const value = (argv[index + 1] ?? '').trim()
    if (value === '') throw new Error('--retire requires a migration version, for example 0043')
    versions.push(value)
    index += 1
  }
  return versions
}

const retired = retiredVersions(process.argv.slice(2))
const rows = []
for (const file of readdirSync(MIGRATIONS).filter((name) => name.endsWith('.up.sql'))) {
  const stem = file.slice(0, -'.up.sql'.length)
  const separator = stem.indexOf('_')
  if (separator < 1) continue
  const version = stem.slice(0, separator)
  const name = stem.slice(separator + 1)
  const checksum = createHash('sha256')
    .update(readFileSync(path.join(MIGRATIONS, file)))
    .digest('hex')
  rows.push({ version, name, checksum })
}
rows.sort((left, right) => left.version.localeCompare(right.version))

const lines = [
  `-- IAM migration history reconciliation (${rows.length} applied file(s))`,
  '-- Review before running. Each UPDATE is a no-op for a version an environment never applied.',
  'BEGIN;',
  '',
]
for (const row of rows) {
  lines.push(
    `UPDATE ops_schema_migration_history SET checksum = '${row.checksum}', name = '${row.name}' `
    + `WHERE module_id = '${MODULE}' AND engine = '${ENGINE}' AND version = '${row.version}';`,
  )
}
if (retired.length > 0) {
  lines.push('', '-- Versions whose effect now lives in the baseline and whose files were deleted.')
  lines.push(
    `DELETE FROM ops_schema_migration_history WHERE module_id = '${MODULE}' `
    + `AND engine = '${ENGINE}' AND version IN (${retired.map((version) => `'${version}'`).join(', ')});`,
  )
}
lines.push('', 'COMMIT;', '')
process.stdout.write(lines.join('\n'))
