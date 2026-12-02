-- sdkwork:migration
-- id: 0062_iam_organization_soft_delete_columns
-- engine: postgres
-- module: sdkwork-iam
-- purpose: The OAuth authorization-session binding added in 0061
--   (`load_authorizing_session`) re-checks that the session's organization and
--   membership are still live before it anchors a grant, and it tests
--   `is_deleted = 0` on both rows. Neither `iam_organization` nor
--   `iam_organization_membership` ever carried that column: soft delete exists
--   only on `iam_user`, while organizations are retired through `status`. The
--   statement therefore failed at parse time on every desktop authorization
--   completion ("column o.is_deleted does not exist"), which the hosted page
--   reports to the app as `server_error` and turns into a dead login. Add the
--   two markers the query already assumes so the schema and the authorization
--   server agree; every existing row is not deleted.
-- reversible: false
-- rollback: forward-fix (dropping the columns would discard which rows were
--   retired; the rollback-safe form is to leave them in place, and the
--   previous release never reads them)
-- transactional: true
-- lock: access-exclusive on iam_organization and iam_organization_membership
--   for the metadata-only ADD COLUMN; PostgreSQL 11+ stores the constant
--   default in the catalog, so no row is rewritten
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; `NOT NULL DEFAULT 0` materializes for existing rows
--   without a rewrite, so every organization and membership is "not deleted"

BEGIN;

ALTER TABLE iam_organization
    ADD COLUMN IF NOT EXISTS is_deleted INTEGER NOT NULL DEFAULT 0;

ALTER TABLE iam_organization_membership
    ADD COLUMN IF NOT EXISTS is_deleted INTEGER NOT NULL DEFAULT 0;

COMMENT ON COLUMN iam_organization.is_deleted IS
    'Soft-delete marker enforced by the OAuth authorizing-session binding; 0 = live. Retirement of an organization still runs through status.';
COMMENT ON COLUMN iam_organization_membership.is_deleted IS
    'Soft-delete marker enforced by the OAuth authorizing-session binding; 0 = live. Leaving an organization still runs through status/left_at.';

COMMIT;
