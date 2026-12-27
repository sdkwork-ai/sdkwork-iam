#!/usr/bin/env node
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const baseline = readFileSync(path.join(ROOT, 'database/ddl/baseline/postgres/0001_iam_baseline.sql'), 'utf8');
const up = readFileSync(path.join(ROOT, 'database/migrations/postgres/0085_iam_reference_indexes.up.sql'), 'utf8');
const down = readFileSync(path.join(ROOT, 'database/migrations/postgres/0085_iam_reference_indexes.down.sql'), 'utf8');
const expected = ["idx_iam_mfa_factor_tenant_scope","idx_iam_role_permission_permission_id","idx_iam_oauth_client_tenant_scope","idx_iam_oauth_scope_profile_tenant_scope","idx_iam_oauth_claim_mapping_tenant_scope","idx_iam_oauth_policy_tenant_scope","idx_iam_oauth_tenant_binding_tenant_scope","idx_iam_oauth_resource_authorization_tenant_scope","idx_iam_oauth_webhook_config_tenant_scope","idx_iam_oauth_authorization_state_tenant_scope","idx_iam_oauth_grant_tenant_scope","idx_iam_oauth_diagnostic_run_tenant_scope","idx_iam_service_account_credential_service_account_id","idx_iam_service_account_credential_tenant_application_id","idx_iam_provider_credential_provider_account_id","idx_iam_application_installation_credential_installati_6dc79755","idx_iam_oauth_channel_callback_event_tenant_scope","idx_iam_application_enterprise_order_event_order_id"];
for (const name of expected) {
  assert.ok(name.length <= 63, `index name too long: ${name}`);
  assert.ok(baseline.includes(`CREATE INDEX IF NOT EXISTS ${name}`), `baseline missing ${name}`);
  assert.ok(up.includes(`CREATE INDEX CONCURRENTLY IF NOT EXISTS ${name}`), `up missing ${name}`);
  assert.ok(down.includes(`DROP INDEX CONCURRENTLY IF EXISTS ${name}`), `down missing ${name}`);
}
process.stdout.write('iam-reference-indexes.contract.test.mjs passed (' + expected.length + ' indexes)\n');
