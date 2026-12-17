-- sdkwork:migration
-- id: 0083_iam_enterprise_order_live_per_organization
-- engine: postgres
-- module: sdkwork-iam
-- purpose: One live enterprise order per (application, enterprise
--   organization) inside the operator tenant.
--
--   A tenant is the operating subject that provides service; the
--   subscribing enterprise is an organization within that tenant. The
--   publisher tenant and the enterprise tenant of an order are therefore
--   the same operator tenant, and `enterprise_organization_id` is the
--   dimension that separates one subscribing enterprise from another.
--   Migration 0054 keyed the live-order uniqueness on
--   (tenant_id, application_id, enterprise_tenant_id) — the grantee
--   tenant — so a second enterprise organization in the same operator
--   tenant could never hold its own live order for the same application.
--
--   This migration recreates `ux_iam_application_enterprise_order_live`
--   with `enterprise_organization_id` in the key. Tenant-wide orders
--   (`enterprise_organization_id = '0'`, created only through the
--   publisher plane) keep a distinct key; the service-layer claimed
--   checks continue to treat a live tenant-wide order as blocking.
-- reversible: false
-- rollback: forward-fix (restoring the tenant-only key would reject the
--   legitimate multi-organization live orders this migration admits)
-- transactional: true
-- lock: lightweight (DROP INDEX / CREATE INDEX only)
-- lock_timeout: 2s
-- statement_timeout: 60s

BEGIN;

DROP INDEX IF EXISTS ux_iam_application_enterprise_order_live;

CREATE UNIQUE INDEX ux_iam_application_enterprise_order_live
    ON iam_application_enterprise_order
        (tenant_id, application_id, enterprise_tenant_id, enterprise_organization_id)
    WHERE order_status IN ('pending_authorization', 'active', 'pending_termination')
      AND deleted_at IS NULL;

COMMIT;
