-- sdkwork:migration
-- id: 0074_iam_enterprise_seat_reconcile_insert_and_manual_release
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Repair two seat-reconciliation defects from 0056.
--   * The directory triggers' INSERT branch compared NEW.tenant_id/user_id
--     against OLD (NULL on INSERT), so joining members never reconciled and
--     automatic department seats materialized only lazily. Each trigger now
--     reconciles explicitly on INSERT.
--   * Manual seats of departed/deleted members leaked capacity forever
--     (active in counts, invisible in joins). The reconcile release loop now
--     includes manual seats whose tenant membership or user is gone/inactive
--     or who are blacklisted, while manual seats still survive department
--     changes without a policy mismatch.
-- reversible: false
-- rollback: forward-fix (restoring the 0056 functions would reintroduce both
--   defects; DATABASE_FRAMEWORK_SPEC.md section 7.1 keeps this forward-only)
-- transactional: true
-- lock: trigger/function replacement only (CREATE OR REPLACE FUNCTION plus
--   trigger recreation); brief row locks on the function definitions
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; the repaired reconcile function converges seat state
--   on the next directory write or authenticated request per subject.

BEGIN;

COMMENT ON COLUMN iam_application_enterprise_seat.allocation_method IS
    'manual, department_auto or department_login. Membership, primary-department, user-status and blacklist changes release policy seats; manual seats survive department changes but are released when the member or user is gone or blacklisted.';

CREATE OR REPLACE FUNCTION iam_reconcile_enterprise_seats(
    p_tenant_id TEXT, p_user_id TEXT DEFAULT NULL, p_include_login BOOLEAN DEFAULT FALSE,
    p_application_id TEXT DEFAULT NULL
) RETURNS VOID
LANGUAGE plpgsql
AS $$
DECLARE
    v_order RECORD;
    v_seat RECORD;
    v_policy RECORD;
    v_user RECORD;
    v_active BIGINT;
    v_cap BIGINT;
    v_seat_id TEXT;
BEGIN
    FOR v_order IN
        SELECT * FROM iam_application_enterprise_order o
         WHERE o.enterprise_tenant_id = p_tenant_id AND o.order_status = 'active'
           AND o.deleted_at IS NULL AND o.authorization_mode = 'seat'
           AND (o.expires_at IS NULL OR o.expires_at > NOW())
           AND (p_application_id IS NULL OR o.application_id = p_application_id)
         ORDER BY o.id FOR UPDATE
    LOOP
        -- Eligibility is evaluated on the member's active primary assignment.
        -- The nearest ancestor policy wins, then policy id provides a stable
        -- final tie-break. Manual seats are excluded unless blacklisted.
        FOR v_seat IN
            SELECT s.* FROM iam_application_enterprise_seat s
             WHERE s.tenant_id = p_tenant_id AND s.order_id = v_order.id
               AND s.seat_status = 'active'
               AND (s.allocation_method <> 'manual' OR EXISTS (
                   SELECT 1 FROM iam_application_enterprise_seat_blacklist b
                    WHERE b.tenant_id = p_tenant_id AND b.order_id = v_order.id
                      AND b.user_id = s.user_id
               ) OR NOT EXISTS (
                   SELECT 1 FROM iam_tenant_member tm
                    WHERE tm.tenant_id = p_tenant_id AND tm.user_id = s.user_id
                      AND tm.status = 'active'
               ) OR NOT EXISTS (
                   SELECT 1 FROM iam_user u
                    WHERE u.tenant_id = p_tenant_id AND u.id = s.user_id
                      AND u.status = 'active'
               ))
               AND (p_user_id IS NULL OR s.user_id = p_user_id)
             ORDER BY s.id
        LOOP
            v_policy := NULL;
            SELECT p.* INTO v_policy
              FROM iam_application_enterprise_seat_policy p
              JOIN iam_department_closure c ON c.tenant_id = p.tenant_id
               AND c.organization_id = p.organization_id AND c.ancestor_department_id = p.department_id
              JOIN iam_department_assignment da ON da.tenant_id = c.tenant_id
               AND da.organization_id = c.organization_id AND da.department_id = c.descendant_department_id
               AND da.user_id = v_seat.user_id AND da.status = 'active' AND da.is_primary = 1
               AND (da.effective_from IS NULL OR da.effective_from = '' OR (da.effective_from ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' AND da.effective_from::timestamptz <= NOW()))
               AND (da.effective_to IS NULL OR da.effective_to = '' OR (da.effective_to ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' AND da.effective_to::timestamptz > NOW()))
              JOIN iam_organization_membership om ON om.tenant_id = p.tenant_id
               AND om.organization_id = p.organization_id AND om.user_id = v_seat.user_id
               AND om.status = 'active'
              JOIN iam_organization org ON org.tenant_id = p.tenant_id
               AND org.id = p.organization_id AND org.status = 'active'
              JOIN iam_department dept ON dept.tenant_id = p.tenant_id
               AND dept.organization_id = p.organization_id AND dept.id = p.department_id
               AND dept.status = 'active'
             WHERE p.tenant_id = p_tenant_id AND p.order_id = v_order.id
               AND (v_order.enterprise_organization_id = '0'
                    OR p.organization_id = v_order.enterprise_organization_id)
             ORDER BY c.depth, p.id
             LIMIT 1;
            IF EXISTS (SELECT 1 FROM iam_application_enterprise_seat_blacklist b WHERE b.tenant_id = p_tenant_id AND b.order_id = v_order.id AND b.user_id = v_seat.user_id)
               OR NOT EXISTS (SELECT 1 FROM iam_tenant_member tm WHERE tm.tenant_id = p_tenant_id AND tm.user_id = v_seat.user_id AND tm.status = 'active')
               OR NOT EXISTS (SELECT 1 FROM iam_user u WHERE u.tenant_id = p_tenant_id AND u.id = v_seat.user_id AND u.status = 'active')
               OR (v_seat.allocation_method <> 'manual'
                   AND (v_policy.id IS NULL OR v_policy.id <> v_seat.policy_id)) THEN
                UPDATE iam_application_enterprise_seat
                   SET seat_status = 'released', released_by = 'system', released_at = NOW(),
                       updated_at = NOW(), version = version + 1
                 WHERE tenant_id = p_tenant_id AND id = v_seat.id AND seat_status = 'active';
                INSERT INTO iam_application_enterprise_order_event
                    (id, tenant_id, order_id, event_type, actor_kind, actor_id, payload_json, created_at)
                VALUES ('iaeev_' || replace(gen_random_uuid()::text, '-', ''), v_order.tenant_id,
                        v_order.id, 'seat_released', 'system', NULL,
                        json_build_object('seatId', v_seat.id, 'reason',
                            CASE WHEN EXISTS (SELECT 1 FROM iam_application_enterprise_seat_blacklist b
                                               WHERE b.tenant_id = p_tenant_id AND b.order_id = v_order.id
                                                 AND b.user_id = v_seat.user_id)
                                 THEN 'blacklisted' ELSE 'membership_or_department_changed' END)::text, NOW());
            END IF;
        END LOOP;

        v_active := (SELECT COUNT(*) FROM iam_application_enterprise_seat
                      WHERE tenant_id = p_tenant_id AND order_id = v_order.id AND seat_status = 'active');
        v_cap := v_order.seat_count;
        FOR v_user IN
            SELECT u.id, chosen.id AS policy_id, chosen.allocation_type, chosen.organization_id
              FROM iam_user u
              JOIN iam_tenant_member tm ON tm.tenant_id = u.tenant_id AND tm.user_id = u.id AND tm.status = 'active'
              JOIN LATERAL (
                  SELECT p.id, p.allocation_type, p.organization_id
                    FROM iam_application_enterprise_seat_policy p
                    JOIN iam_department_closure c ON c.tenant_id = p.tenant_id
                     AND c.organization_id = p.organization_id AND c.ancestor_department_id = p.department_id
                    JOIN iam_department_assignment da ON da.tenant_id = c.tenant_id
                     AND da.organization_id = c.organization_id AND da.department_id = c.descendant_department_id
                     AND da.user_id = u.id AND da.status = 'active' AND da.is_primary = 1
                     AND (da.effective_from IS NULL OR da.effective_from = '' OR (da.effective_from ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' AND da.effective_from::timestamptz <= NOW()))
                     AND (da.effective_to IS NULL OR da.effective_to = '' OR (da.effective_to ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' AND da.effective_to::timestamptz > NOW()))
                    JOIN iam_organization_membership om ON om.tenant_id = p.tenant_id
                     AND om.organization_id = p.organization_id AND om.user_id = u.id AND om.status = 'active'
                    JOIN iam_organization org ON org.tenant_id = p.tenant_id
                     AND org.id = p.organization_id AND org.status = 'active'
                    JOIN iam_department dept ON dept.tenant_id = p.tenant_id
                     AND dept.organization_id = p.organization_id AND dept.id = p.department_id
                     AND dept.status = 'active'
                   WHERE p.tenant_id = p_tenant_id AND p.order_id = v_order.id
                     AND (v_order.enterprise_organization_id = '0'
                          OR p.organization_id = v_order.enterprise_organization_id)
                   ORDER BY c.depth, p.id
                   LIMIT 1
              ) chosen ON TRUE
             WHERE u.tenant_id = p_tenant_id AND u.status = 'active'
               AND (p_user_id IS NULL OR u.id = p_user_id)
               AND (p_include_login OR chosen.allocation_type = 'auto')
               AND NOT EXISTS (SELECT 1 FROM iam_application_enterprise_seat_blacklist b
                                WHERE b.tenant_id = p_tenant_id AND b.order_id = v_order.id AND b.user_id = u.id)
               AND NOT EXISTS (SELECT 1 FROM iam_application_enterprise_seat s
                                WHERE s.tenant_id = p_tenant_id AND s.order_id = v_order.id
                                  AND s.user_id = u.id AND s.seat_status = 'active')
             ORDER BY tm.created_at, u.id
             FOR UPDATE OF u SKIP LOCKED
        LOOP
            EXIT WHEN v_active >= v_cap;
            v_seat_id := 'iaest_' || replace(gen_random_uuid()::text, '-', '');
            INSERT INTO iam_application_enterprise_seat
                (id, tenant_id, organization_id, order_id, application_id, user_id, seat_status,
                 assigned_by, assigned_at, allocation_method, policy_id, created_at, updated_at, version)
            VALUES (v_seat_id, p_tenant_id, CASE WHEN v_order.enterprise_organization_id = '0' THEN v_user.organization_id ELSE v_order.enterprise_organization_id END, v_order.id,
                    v_order.application_id, v_user.id, 'active', 'system', NOW(),
                    CASE WHEN v_user.allocation_type = 'auto' THEN 'department_auto' ELSE 'department_login' END,
                    v_user.policy_id, NOW(), NOW(), 0);
            INSERT INTO iam_application_enterprise_order_event
                (id, tenant_id, order_id, event_type, actor_kind, actor_id, payload_json, created_at)
            VALUES ('iaeev_' || replace(gen_random_uuid()::text, '-', ''), v_order.tenant_id,
                    v_order.id, 'seat_assigned', 'system', NULL,
                    json_build_object('userId', v_user.id, 'policyId', v_user.policy_id,
                                      'allocationMethod', CASE WHEN v_user.allocation_type = 'auto' THEN 'department_auto' ELSE 'department_login' END)::text, NOW());
            v_active := v_active + 1;
        END LOOP;
    END LOOP;
END;
$$;

CREATE OR REPLACE FUNCTION iam_enterprise_membership_reconcile() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, OLD.user_id, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'INSERT' THEN
        PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NEW.user_id, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'UPDATE' AND NEW.user_id = OLD.user_id AND NEW.tenant_id = OLD.tenant_id
       AND NEW.status = OLD.status THEN RETURN NULL; END IF;
    PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, OLD.user_id, FALSE);
    IF NEW.tenant_id <> OLD.tenant_id OR NEW.user_id <> OLD.user_id THEN
        PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NEW.user_id, FALSE);
    END IF;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS trg_iam_tenant_member_enterprise_seats ON iam_tenant_member;
CREATE TRIGGER trg_iam_tenant_member_enterprise_seats AFTER INSERT OR UPDATE OR DELETE ON iam_tenant_member
    FOR EACH ROW EXECUTE FUNCTION iam_enterprise_membership_reconcile();

CREATE OR REPLACE FUNCTION iam_enterprise_organization_membership_reconcile() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, OLD.user_id, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'INSERT' THEN
        PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NEW.user_id, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'UPDATE' AND NEW.user_id = OLD.user_id AND NEW.tenant_id = OLD.tenant_id
       AND NEW.organization_id = OLD.organization_id AND NEW.status = OLD.status THEN RETURN NULL; END IF;
    PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, OLD.user_id, FALSE);
    IF NEW.tenant_id <> OLD.tenant_id OR NEW.user_id <> OLD.user_id THEN
        PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NEW.user_id, FALSE);
    END IF;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS trg_iam_organization_membership_enterprise_seats ON iam_organization_membership;
CREATE TRIGGER trg_iam_organization_membership_enterprise_seats AFTER INSERT OR UPDATE OR DELETE ON iam_organization_membership
    FOR EACH ROW EXECUTE FUNCTION iam_enterprise_organization_membership_reconcile();

CREATE OR REPLACE FUNCTION iam_enterprise_assignment_reconcile() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, OLD.user_id, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'INSERT' THEN
        PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NEW.user_id, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'UPDATE' AND NEW.user_id = OLD.user_id AND NEW.tenant_id = OLD.tenant_id
       AND NEW.organization_id = OLD.organization_id AND NEW.department_id = OLD.department_id
       AND NEW.organization_membership_id = OLD.organization_membership_id
       AND NEW.status = OLD.status AND NEW.is_primary = OLD.is_primary
       AND NEW.effective_from = OLD.effective_from AND NEW.effective_to = OLD.effective_to THEN RETURN NULL; END IF;
    PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, OLD.user_id, FALSE);
    IF NEW.tenant_id <> OLD.tenant_id OR NEW.user_id <> OLD.user_id THEN
        PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NEW.user_id, FALSE);
    END IF;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS trg_iam_department_assignment_enterprise_seats ON iam_department_assignment;
CREATE TRIGGER trg_iam_department_assignment_enterprise_seats AFTER INSERT OR UPDATE OR DELETE ON iam_department_assignment
    FOR EACH ROW EXECUTE FUNCTION iam_enterprise_assignment_reconcile();

CREATE OR REPLACE FUNCTION iam_enterprise_user_reconcile() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, OLD.id, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'INSERT' THEN
        PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NEW.id, FALSE);
        RETURN NULL;
    END IF;
    IF TG_OP = 'UPDATE' AND NEW.id = OLD.id AND NEW.tenant_id = OLD.tenant_id
       AND NEW.status = OLD.status THEN RETURN NULL; END IF;
    PERFORM iam_reconcile_enterprise_seats(OLD.tenant_id, OLD.id, FALSE);
    IF NEW.tenant_id <> OLD.tenant_id OR NEW.id <> OLD.id THEN
        PERFORM iam_reconcile_enterprise_seats(NEW.tenant_id, NEW.id, FALSE);
    END IF;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS trg_iam_user_enterprise_seats ON iam_user;
CREATE TRIGGER trg_iam_user_enterprise_seats AFTER INSERT OR UPDATE OR DELETE ON iam_user
    FOR EACH ROW EXECUTE FUNCTION iam_enterprise_user_reconcile();

COMMIT;

