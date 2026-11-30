-- sdkwork:migration
-- id: 0041_retire_installation_template_columns
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Retire the application-template anchor of an installation. An
--   installation is created from a deploy application plus explicit attributes
--   (`APPLICATION_IDENTITY_SPEC.md` §9 supersedes the template as a third
--   application definition), so `iam_application_installation` must stop carrying
--   `template_id`/`template_version` and the (tenant, organization, template)
--   dedupe index must go. The deploy application anchor and the instance key
--   already enforce installation identity.
-- reversible: false
-- rollback: forward-fix (dropping a column discards its stored values; the
--   template tables are dropped by 0042 and no runtime reader remains, so the
--   retirement is completed by a forward fix, not by re-creating the columns)
-- transactional: true
-- lock: ACCESS EXCLUSIVE on iam_application_installation
-- lock_timeout: 2s
-- statement_timeout: 60s
--
-- Preflight (must return 0 before applying):
--   SELECT count(*) FROM iam_application_installation WHERE template_id IS NULL;
--   (every existing row still carries the legacy anchor)
-- Deployments that intend to keep the template assignment can read it before
-- the migration:
--   SELECT id, app_id, template_id, template_version FROM iam_application_installation;

BEGIN;

DROP INDEX IF EXISTS uk_iam_application_installation_org_template;
DROP INDEX IF EXISTS idx_iam_application_installation_template;

ALTER TABLE iam_application_installation
    DROP COLUMN IF EXISTS template_id,
    DROP COLUMN IF EXISTS template_version;

COMMIT;
