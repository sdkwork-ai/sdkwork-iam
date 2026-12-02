import path from 'node:path';
import process from 'node:process';
import { fileURLToPath, pathToFileURL } from 'node:url';

import { runCommandSequence } from './run-command-sequence.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(__dirname, '..');

export function createDatabaseContractCheckPlan({ cwd = appRoot } = {}) {
  return [
    {
      command: process.execPath,
      args: [
        path.join(cwd, '../sdkwork-specs/tools/check-database-framework-standard.mjs'),
        '--root',
        cwd,
      ],
    },
    {
      command: process.execPath,
      args: [path.join(cwd, 'tests/contract/iam-database-contract-alignment.test.mjs')],
    },
    {
      command: process.execPath,
      args: [path.join(cwd, 'scripts/check-sql-tenant-scope.mjs'), '--root', cwd],
    },
    {
      command: process.execPath,
      args: [path.join(cwd, 'tests/contract/sql-scope.contract.test.mjs')],
    },
    {
      // Columns the OAuth handlers write or reference through a table alias
      // must exist in the baseline plus the applied migrations; a phantom
      // predicate fails at PostgreSQL parse time in production rather than in
      // any unit test.
      command: process.execPath,
      args: [path.join(cwd, 'scripts/check-oauth-column-drift.mjs')],
    },
  ];
}

export function runDatabaseContractCheck({
  cwd = appRoot,
  env = process.env,
  runCommands = runCommandSequence,
} = {}) {
  return runCommands({
    commands: createDatabaseContractCheckPlan({ cwd }),
    cwd,
    env,
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exit(runDatabaseContractCheck());
}
