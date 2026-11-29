-- sdkwork:migration
-- id: 0058_iam_enterprise_order_cancellation_reason
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Cancelling a pending enterprise order carried no reason. The
--   termination flow already persists and audits a justification
--   (`termination_reason` / `termination_note`), but the cancel command was a
--   bare status flip, so an operator could retire an issued authorization
--   without leaving any accounting for it. Add the matching cancellation
--   reason column so the command can record a bounded, trimmed justification
--   next to the order and in the append-only lifecycle ledger.
--   See docs/architecture/tech/TECH-application-enterprise-authorization.md.
-- reversible: true
-- rollback: down-migration (drops the one added column; every value the
--   previous schema carried is untouched, only the cancellation note is lost)
-- transactional: true
-- lock: access-exclusive on iam_application_enterprise_order; one row per
--   published authorization, so the rewrite is small
-- lock_timeout: 2s
-- statement_timeout: 30s

BEGIN;

-- Optional: a pending order can still be cancelled with a single click, so the
-- column stays nullable. When a reason is supplied the service trims it and
-- rejects blank or over-long input before writing, and the check below keeps
-- the same 1..=200 bound as the termination reason so a direct SQL write cannot
-- smuggle unbounded audit text into the row.
ALTER TABLE iam_application_enterprise_order
    ADD COLUMN IF NOT EXISTS cancellation_reason TEXT;

ALTER TABLE iam_application_enterprise_order
    ADD CONSTRAINT ck_iam_application_enterprise_order_cancellation_reason
    CHECK (
        cancellation_reason IS NULL
        OR (length(cancellation_reason) BETWEEN 1 AND 200)
    );

COMMENT ON COLUMN iam_application_enterprise_order.cancellation_reason IS
    'Optional 1..=200-character reason recorded when the publisher cancels a pending_authorization order; mirrored into the cancelled ledger event payload.';

COMMIT;
