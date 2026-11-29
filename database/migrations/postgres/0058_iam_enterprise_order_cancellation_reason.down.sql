-- Down migration for 0058_iam_enterprise_order_cancellation_reason.
--
-- Drops the cancellation reason column and its bound. The order rows, their
-- lifecycle status and every other column the previous schema carried are
-- untouched; only the cancellation note added by the up migration is removed.

BEGIN;

ALTER TABLE iam_application_enterprise_order
    DROP CONSTRAINT IF EXISTS ck_iam_application_enterprise_order_cancellation_reason;

ALTER TABLE iam_application_enterprise_order
    DROP COLUMN IF EXISTS cancellation_reason;

COMMIT;
