-- sdkwork:migration
-- id: 0070_iam_role_organization_scope
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Organization-scoped roles.
--
--   Roles were tenant-wide templates only (`UNIQUE (tenant_id, code)`), so
--   every organization in a tenant shared the same role definitions and an
--   organization administrator could not own a private role variant. This
--   migration adds the DB089 organization column to `iam_role`:
--
--   * `organization_id = '0'` is the tenant-level sentinel (standard
--     platform/domain roles materialized per tenant, unchanged);
--   * any other value is the owning organization: the role is visible and
--     manageable only inside that organization (tenant-level sessions may
--     still administer it from the platform console), and bindings may
--     reference it only with the same organization scope;
--   * uniqueness becomes `(tenant_id, organization_id, code)` so two
--     organizations may hold same-code custom roles independently. All
--     pre-existing rows land on the sentinel and keep their identity.
-- reversible: false
-- rollback: forward-fix (collapsing the column would merge distinct
--   organization roles that share a code and discard their separate grant
--   and menu-policy histories; DATABASE_FRAMEWORK_SPEC.md section 7.1
--   forbids that lossy reversal)
-- transactional: true
-- lock: access-exclusive metadata-only ADD COLUMN with constant default plus
--   constraint swap on iam_role
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; the constant default '0' classifies every existing
--   role as tenant-level, which is exactly their current semantics

BEGIN;

ALTER TABLE iam_role
    ADD COLUMN IF NOT EXISTS organization_id TEXT NOT NULL DEFAULT '0';

ALTER TABLE iam_role
    DROP CONSTRAINT IF EXISTS iam_role_tenant_id_code_key;

ALTER TABLE iam_role
    ADD CONSTRAINT uk_iam_role_tenant_org_code
        UNIQUE (tenant_id, organization_id, code);

CREATE INDEX IF NOT EXISTS idx_iam_role_tenant_organization
    ON iam_role (tenant_id, organization_id);

COMMIT;
