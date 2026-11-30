-- sdkwork:migration
-- id: 0061_iam_oauth_authorization_session_binding
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Bind each OAuth grant to the exact IAM session and authorization
--   context that approved it. Exchange and refresh fail closed when that
--   session, application, environment, organization, or authorization epoch no
--   longer matches. Existing grants remain historical and cannot refresh until
--   their users authorize again because their authorizing session is unknown.
-- reversible: false
-- rollback: forward-fix (dropping these columns would discard security bindings)
-- transactional: true
-- lock: table
-- lock_timeout: 5s
-- statement_timeout: 120s
-- backfill_plan: none; legacy grants fail closed on refresh

BEGIN;

ALTER TABLE iam_oauth_grant
  ADD COLUMN IF NOT EXISTS authorization_session_id TEXT,
  ADD COLUMN IF NOT EXISTS authorization_app_id TEXT,
  ADD COLUMN IF NOT EXISTS authorization_environment TEXT,
  ADD COLUMN IF NOT EXISTS authorization_authz_epoch BIGINT;

ALTER TABLE iam_oauth_grant
  ADD CONSTRAINT fk_iam_oauth_grant_authorization_session
  FOREIGN KEY (authorization_session_id)
  REFERENCES iam_session(id)
  ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_iam_oauth_grant_authorization_session
  ON iam_oauth_grant(authorization_session_id)
  WHERE authorization_session_id IS NOT NULL;

COMMIT;
