import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { pathToFileURL } from 'node:url';

const iamRoot = path.resolve(import.meta.dirname, '../../..');

async function loadModule() {
  return import(
    pathToFileURL(
      path.join(iamRoot, 'scripts', 'appbase-governance-node-test-catalog.mjs'),
    ).href,
  );
}

test('iam governance node test catalog publishes the exact governed test surface', async () => {
  const module = await loadModule();

  assert.equal(typeof module.listIamGovernanceNodeTestFiles, 'function');
  assert.deepEqual(
    module.listIamGovernanceNodeTestFiles(),
    [
      'tests/static/governance/appbase-governance-node-test-catalog.test.mjs',
      'tests/static/governance/appbase-sdk-boundary-contract.test.mjs',
      'tests/static/governance/environment-credential-standard.test.mjs',
      'tests/static/governance/api-prefix-standard-governance.test.mjs',
      'tests/static/governance/common-package-test-script-standard.test.mjs',
      'tests/static/governance/iam-application-bootstrap-standard.test.mjs',
      'tests/static/governance/iam-consumer-independence-standard.test.mjs',
      'tests/static/governance/iam-database-init-standard.test.mjs',
      'tests/static/governance/iam-login-integration-standard.test.mjs',
      'tests/static/governance/credential-entry-runtime-standard.test.mjs',
      'tests/static/governance/iam-renderer-dev-bootstrap-orchestration-standard.test.mjs',
      'tests/static/governance/iam-utils-adoption-standard.test.mjs',
      'tests/static/governance/iam-quality-gate-workflow.test.mjs',
      'tests/static/governance/iam-gateway-assembly-health-standard.test.mjs',
      'tests/static/governance/iam-legacy-subject-repair-standard.test.mjs',
      'tests/static/governance/run-rust-workspace-tests.test.mjs',
      'tests/static/governance/iam-apps-layout-standard.test.mjs',
      'tests/static/governance/iam-module-federation-standard.test.mjs',
      'tests/static/governance/iam-app-permission-surface-alignment.test.mjs',
      'tests/static/governance/iam-bootstrap-subject-workspace-alignment.test.mjs',
  'tests/static/governance/iam-crate-migrations-forbidden.test.mjs',
  'tests/static/governance/iam-retired-table-identity.test.mjs',
      'tests/static/governance/request-identity-standard-governance.test.mjs',
      'tests/static/governance/run-iam-standard-governance.test.mjs',
      'tests/static/governance/run-iam-standard-contracts.test.mjs',
      'tests/static/governance/run-appbase-governance-node-tests.test.mjs',
      'tests/static/governance/run-workspace-vitest.test.mjs',
      'tests/static/governance/run-workspace-typecheck.test.mjs',
      'tests/static/governance/review-workspace-structure.test.mjs',
      'tests/static/governance/rust-workspace-standard.test.mjs',
      'tests/static/governance/sdkwork-brand-standard.test.mjs',
      'tests/static/governance/run-user-center-standard-contracts.test.mjs',
      'tests/static/governance/user-center-command-matrix.test.mjs',
      'tests/static/governance/user-center-upstream-dispatch-target-catalog.test.mjs',
      'tests/static/governance/user-center-upstream-dispatch.test.mjs',
      'tests/static/governance/user-center-upstream-dispatch-workflow.test.mjs',
      'tests/static/governance/workspace-verify-script-standard.test.mjs',
      'tests/static/governance/appbase-sdk-family-surfaces.test.mjs',
      'tests/static/governance/sdk-family-component-spec-standard.test.mjs',
      'tests/static/governance/workspace-path-standard.test.mjs',
      'tests/contract/iam-database-contract-alignment.test.mjs',
      'tests/static/component-spec-metadata.test.mjs',
    ],
  );
});

test('iam governance node test catalog entries all exist on disk', async () => {
  const module = await loadModule();
  const missing = module
    .listIamGovernanceNodeTestFiles()
    .filter((relativePath) => !fs.existsSync(path.join(iamRoot, relativePath)));

  // A catalog entry pointing at a file that does not exist is silently skipped
  // by `node --test` when other files are present, so the governed test surface
  // quietly shrinks. This guard keeps the list and the tree in step.
  assert.deepEqual(missing, []);
});
