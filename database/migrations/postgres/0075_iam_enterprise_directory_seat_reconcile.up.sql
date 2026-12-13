-- sdkwork:migration
-- id: 0075_iam_enterprise_directory_seat_reconcile
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Department and organization lifecycle writes now reconcile
--   enterprise seats. Deactivating or moving a department (or deactivating
--   its organization) previously left policy seats active until an unrelated
--   membership write or a lazy authenticated-request reconcile happened to
--   run; the directory triggers make the recycle/re-grant converge at the
--   write that caused it.
-- reversible: false
-- rollback: forward-fix (dropping the triggers would reintroduce stale
--   policy seats; DATABASE_FRAMEWORK_SPEC.md section 7.1 keeps this
--   forward-only)
-- transactional: true
-- lock: trigger creation on directory tables; reconcile itself locks order
--   rows FOR UPDATE inside the firing transaction
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; the next directory write or authenticated request per
--   subject converges any seat state the missing triggers left stale.

BEGIN;

CREATE OR REPLACE FUNCTION iam_enterprise_directory_reconcile() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, NULL, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'UPDATE' AND NEW.tenant_id = OLD.tenant_id
       AND NEW.organization_id = OLD.organization_id
       AND NEW.status = OLD.status
       AND NEW.parent_department_id IS NOT DISTINCT FROM OLD.parent_department_id
    THEN
        RETURN NULL;
    END IF;
    PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NULL, FALSE);
    IF TG_OP = 'UPDATE' AND (NEW.tenant_id <> OLD.tenant_id OR NEW.organization_id <> OLD.organization_id) THEN
        PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, NULL, FALSE);
    END IF;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS trg_iam_department_enterprise_seats ON iam_department;
CREATE TRIGGER trg_iam_department_enterprise_seats AFTER INSERT OR UPDATE OR DELETE ON iam_department
    FOR EACH ROW EXECUTE FUNCTION iam_enterprise_directory_reconcile();

CREATE OR REPLACE FUNCTION iam_enterprise_organization_reconcile() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, NULL, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'UPDATE' AND NEW.tenant_id = OLD.tenant_id
       AND NEW.id = OLD.id AND NEW.status = OLD.status THEN
        RETURN NULL;
    END IF;
    PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NULL, FALSE);
    IF TG_OP = 'UPDATE' AND NEW.tenant_id <> OLD.tenant_id THEN
        PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, NULL, FALSE);
    END IF;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS trg_iam_organization_enterprise_seats ON iam_organization;
CREATE TRIGGER trg_iam_organization_enterprise_seats AFTER INSERT OR UPDATE OR DELETE ON iam_organization
    FOR EACH ROW EXECUTE FUNCTION iam_enterprise_organization_reconcile();

COMMIT;
