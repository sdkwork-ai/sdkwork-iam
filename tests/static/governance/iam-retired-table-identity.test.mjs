#!/usr/bin/env node
/**
 * Guards the retirement of the installation table's pre-design name.
 *
 * The name is retired completely: the baseline declares `iam_application_installation`
 * directly, the rename migration and its folded block were deleted, and no
 * statement, filename, ledger entry, contract entry, or document may name the
 * old table again. This test scans every authored surface and fails on the first
 * occurrence, so a future rename cannot silently leave the retired identifier in
 * a query that compiles and then fails at runtime with `relation does not exist`.
 *
 * The identifier is assembled from parts: a guard that spelled it out would
 * itself be the occurrence it forbids. Generated SDK run logs under the
 * `.sdkwork` directories of `sdks/` are excluded — they record which files a
 * generator changed, not a surface anyone edits.
 * @module tests/static/governance/iam-retired-table-identity
 */
import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { test } from 'node:test'

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..')
/** The retired installation-table identifier, assembled so this file stays clean. */
const RETIRED = ['iam', 'tenant', 'application'].join('_')
const SURFACES = ['database', 'crates', 'apis', 'docs', 'specs', 'apps']
const EXTENSIONS = new Set([
  '.rs', '.sql', '.md', '.json', '.yaml', '.yml', '.ts', '.tsx', '.mjs', '.toml', '.sh',
])
const SKIP_DIRS = new Set([
  '.git', '.sdkwork', 'node_modules', 'target', 'dist', 'lib', 'generated', 'coverage',
])

/** Collects every authored file under `directory` that carries a scanned extension. */
function authoredFiles(directory, files = []) {
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    if (SKIP_DIRS.has(entry.name)) continue
    const absolute = path.join(directory, entry.name)
    if (entry.isDirectory()) {
      authoredFiles(absolute, files)
      continue
    }
    if (EXTENSIONS.has(path.extname(entry.name))) files.push(absolute)
  }
  return files
}

test('the retired installation-table identifier is gone from every authored surface', () => {
  const offenders = []
  for (const surface of SURFACES) {
    let directory
    try {
      directory = authoredFiles(path.join(repoRoot, surface))
    } catch {
      continue
    }
    for (const file of directory) {
      const relative = path.relative(repoRoot, file).replaceAll('\\', '/')
      if (relative.includes(RETIRED)) offenders.push(`${relative} (filename)`)
      const text = readFileSync(file, 'utf8')
      if (!text.includes(RETIRED)) continue
      const line = text.slice(0, text.indexOf(RETIRED)).split('\n').length
      offenders.push(`${relative}:${line}`)
    }
  }
  assert.deepEqual(
    offenders,
    [],
    `the retired installation-table identifier must not appear again:\n${offenders.join('\n')}`,
  )
})
