-- sdkwork:migration
-- id: 0090_iam_session_principal_nullable_reconcile
-- engine: postgres
-- module: iam
-- purpose: Reconcile iam_session.principal_id nullability on databases installed from the duplicated 0012 baseline block, restoring the nullable end state established by 0013.
-- reversible: false
-- rollback: forward-fix (0013 intentionally made principal_id nullable for service-account sessions; restoring NOT NULL would reintroduce the duplicate-block contradiction)
-- transactional: true
-- lock: table
-- lock_timeout: 5s
-- statement_timeout: 60s

BEGIN;

ALTER TABLE iam_session
  ALTER COLUMN principal_id DROP NOT NULL;

COMMIT;
