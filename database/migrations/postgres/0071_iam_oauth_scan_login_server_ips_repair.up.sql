-- sdkwork:migration
-- id: 0071_iam_oauth_scan_login_server_ips_repair
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Repair drift where migration 0037 is recorded as applied but
--   `iam_oauth_scan_login_config.server_ips` is absent (database rebuilt
--   from an older baseline without replaying migrations). The baseline now
--   declares the column; this idempotent statement aligns existing
--   databases that recorded 0037 without the column actually landing.
-- reversible: false
-- rollback: forward-fix (same rationale as 0037: dropping the column would
--   discard the operator's allowlist)
-- transactional: true
-- lock: lightweight
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; existing rows take the '[]' default

BEGIN;

ALTER TABLE iam_oauth_scan_login_config
  ADD COLUMN IF NOT EXISTS server_ips JSONB NOT NULL DEFAULT '[]'::jsonb;

COMMIT;
