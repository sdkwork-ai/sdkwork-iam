-- sdkwork:migration
-- id: 0088_iam_org_moderator_label_reconcile
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Reconcile the zh-CN label of the organization moderator role without
--   rewriting the already-published 0087 migration.
-- reversible: false
-- rollback: forward-fix (the disambiguated organization label is the canonical
--   translation and must not regress to the shared generic moderator label)
-- transactional: true
-- lock: catalog-sized row update on iam_role_translation
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: update existing organization-moderator translations to the
--   same unique label already used by fresh baselines and localized seeds

BEGIN;

UPDATE iam_role_translation AS translation
SET label = '组织内容审核员',
    updated_at = CURRENT_TIMESTAMP
FROM iam_role AS role
WHERE role.id = translation.role_id
  AND role.code = 'org_moderator'
  AND translation.locale = 'zh-CN'
  AND translation.label IS DISTINCT FROM '组织内容审核员';

COMMIT;
