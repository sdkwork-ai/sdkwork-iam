-- sdkwork:migration
-- id: 0059_iam_role_principal_integrity
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Enforce live tenant-scoped RBAC principals and role exclusions while
--   preserving revoked authorization history. Existing invalid rows block the
--   migration for explicit review.
-- reversible: true
-- rollback: down-migration
-- transactional: true
-- lock: table
-- lock_timeout: 5s
-- statement_timeout: 120s
-- contract_version: 1.1.0
-- rewrite_expectation: none; validation and DDL only
-- replication_impact: WAL records validation locks, function DDL, and constraint DDL
-- backfill_plan: none; invalid active bindings abort for explicit remediation
-- observability: migration history records duration; failures identify the violated invariant
-- cancellation_point: any failure rolls back the complete transaction
-- recovery_command: apply the paired 0059 down migration, then repair forward

BEGIN;

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM iam_role_permission rp
        LEFT JOIN iam_role r ON r.tenant_id = rp.tenant_id AND r.id = rp.role_id
        WHERE r.id IS NULL
    ) THEN
        RAISE EXCEPTION 'iam_role_permission contains orphan role references';
    END IF;
    IF EXISTS (
        SELECT 1 FROM iam_role_permission rp
        LEFT JOIN iam_permission p ON p.id = rp.permission_id
        WHERE p.id IS NULL
    ) THEN
        RAISE EXCEPTION 'iam_role_permission contains orphan permission references';
    END IF;
    IF EXISTS (
        SELECT 1 FROM iam_role_binding rb
        LEFT JOIN iam_role r ON r.tenant_id = rb.tenant_id AND r.id = rb.role_id
        WHERE r.id IS NULL
    ) THEN
        RAISE EXCEPTION 'iam_role_binding contains orphan role references';
    END IF;
    IF EXISTS (
        SELECT 1 FROM iam_role_exclusion re
        LEFT JOIN iam_role r ON r.tenant_id = re.tenant_id AND r.id = re.role_id
        WHERE r.id IS NULL
    ) THEN
        RAISE EXCEPTION 'iam_role_exclusion contains orphan role references';
    END IF;
    IF EXISTS (
        SELECT 1 FROM iam_role_exclusion re
        LEFT JOIN iam_role r ON r.tenant_id = re.tenant_id AND r.id = re.excludes_role_id
        WHERE r.id IS NULL
    ) THEN
        RAISE EXCEPTION 'iam_role_exclusion contains orphan excluded role references';
    END IF;
END;
$$;

-- Active bindings must resolve a live principal in the same tenant and, for
-- organization/department scopes, in the resolved active organization. Revoked
-- bindings deliberately bypass this check so authorization history remains
-- readable after a subject is disabled, moved, or removed.
CREATE OR REPLACE FUNCTION sdkwork_iam_role_binding_principal_reference_valid(
    p_tenant_id TEXT,
    p_organization_id TEXT,
    p_principal_kind TEXT,
    p_principal_id TEXT,
    p_scope_kind TEXT,
    p_scope_id TEXT,
    p_status TEXT
) RETURNS BOOLEAN
LANGUAGE plpgsql
AS $$
DECLARE
    v_target_organization_id TEXT;
    v_principal_organization_id TEXT;
BEGIN
    IF p_status <> 'active' THEN
        RETURN TRUE;
    END IF;

    IF p_scope_kind = 'tenant' THEN
        -- Management writes the canonical tenant scope id '0'; bootstrap/app
        -- provisioning also has historical rows keyed by the tenant id itself.
        IF p_scope_id NOT IN ('0', p_tenant_id) OR p_organization_id <> '0' THEN
            RETURN FALSE;
        END IF;
        v_target_organization_id := '0';
    ELSIF p_scope_kind = 'organization' THEN
        SELECT o.id INTO v_target_organization_id
        FROM iam_organization o
        WHERE o.tenant_id = p_tenant_id AND o.id = p_scope_id AND o.status = 'active'
        FOR UPDATE;
        IF NOT FOUND OR p_organization_id <> v_target_organization_id THEN
            RETURN FALSE;
        END IF;
    ELSIF p_scope_kind = 'department' THEN
        SELECT d.organization_id INTO v_target_organization_id
        FROM iam_department d
        JOIN iam_organization o ON o.tenant_id = d.tenant_id AND o.id = d.organization_id
        WHERE d.tenant_id = p_tenant_id AND d.id = p_scope_id AND d.status = 'active'
          AND o.status = 'active'
        FOR UPDATE OF d, o;
        IF NOT FOUND OR p_organization_id <> v_target_organization_id THEN
            RETURN FALSE;
        END IF;
    ELSE
        RETURN FALSE;
    END IF;

    IF p_principal_kind = 'user' THEN
        PERFORM 1 FROM iam_user u
        WHERE u.tenant_id = p_tenant_id AND u.id = p_principal_id
          AND u.status = 'active' AND COALESCE(u.is_deleted, 0) = 0
        FOR UPDATE;
        IF NOT FOUND THEN
            RETURN FALSE;
        END IF;
        IF v_target_organization_id <> '0' THEN
            PERFORM 1 FROM iam_organization_membership m
            WHERE m.tenant_id = p_tenant_id AND m.organization_id = v_target_organization_id
              AND m.user_id = p_principal_id AND m.status = 'active'
            FOR UPDATE;
            IF NOT FOUND THEN
                RETURN FALSE;
            END IF;
        END IF;
    ELSIF p_principal_kind = 'organization_membership' THEN
        SELECT m.organization_id INTO v_principal_organization_id
        FROM iam_organization_membership m
        JOIN iam_user u ON u.tenant_id = m.tenant_id AND u.id = m.user_id
        WHERE m.tenant_id = p_tenant_id AND m.id = p_principal_id
          AND m.status = 'active' AND u.status = 'active' AND COALESCE(u.is_deleted, 0) = 0
        FOR UPDATE OF m, u;
        IF NOT FOUND THEN
            RETURN FALSE;
        END IF;
        IF v_target_organization_id <> '0'
           AND v_principal_organization_id <> v_target_organization_id THEN
            RETURN FALSE;
        END IF;
    ELSIF p_principal_kind = 'group' THEN
        SELECT g.organization_id INTO v_principal_organization_id
        FROM iam_group g
        WHERE g.tenant_id = p_tenant_id AND g.id = p_principal_id AND g.status = 'active'
        FOR UPDATE;
        IF NOT FOUND THEN
            RETURN FALSE;
        END IF;
        IF v_target_organization_id <> '0'
           AND v_principal_organization_id <> v_target_organization_id THEN
            RETURN FALSE;
        END IF;
    ELSIF p_principal_kind = 'service_account' THEN
        SELECT sa.organization_id INTO v_principal_organization_id
        FROM iam_service_account sa
        WHERE sa.tenant_id = p_tenant_id AND sa.id = p_principal_id AND sa.status = 'active'
        FOR UPDATE;
        IF NOT FOUND THEN
            RETURN FALSE;
        END IF;
        IF v_target_organization_id <> '0'
           AND v_principal_organization_id <> v_target_organization_id THEN
            RETURN FALSE;
        END IF;
    ELSE
        RETURN FALSE;
    END IF;

    RETURN TRUE;
END;
$$;

COMMENT ON FUNCTION sdkwork_iam_role_binding_principal_reference_valid IS
    'Validates and locks active role-binding principals; revoked bindings are preserved without principal validation.';

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM iam_role_binding rb
        WHERE rb.status = 'active'
          AND NOT sdkwork_iam_role_binding_principal_reference_valid(
              rb.tenant_id, rb.organization_id, rb.principal_kind, rb.principal_id,
              rb.scope_kind, rb.scope_id, rb.status
          )
    ) THEN
        RAISE EXCEPTION 'iam_role_binding contains invalid active principal references';
    END IF;
END;
$$;

CREATE OR REPLACE FUNCTION sdkwork_iam_enforce_role_binding_principal_reference()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NOT sdkwork_iam_role_binding_principal_reference_valid(
        NEW.tenant_id, NEW.organization_id, NEW.principal_kind, NEW.principal_id,
        NEW.scope_kind, NEW.scope_id, NEW.status
    ) THEN
        RAISE EXCEPTION 'active role binding principal reference is invalid'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS trg_iam_role_binding_principal_integrity ON iam_role_binding;
CREATE TRIGGER trg_iam_role_binding_principal_integrity
BEFORE INSERT OR UPDATE ON iam_role_binding
FOR EACH ROW EXECUTE FUNCTION sdkwork_iam_enforce_role_binding_principal_reference();

CREATE OR REPLACE FUNCTION sdkwork_iam_revoke_principal_role_bindings(
    p_tenant_id TEXT,
    p_principal_kind TEXT,
    p_principal_id TEXT,
    p_organization_id TEXT DEFAULT NULL
) RETURNS VOID
LANGUAGE plpgsql
AS $$
BEGIN
    UPDATE iam_role_binding
    SET status = 'revoked', updated_at = CURRENT_TIMESTAMP
    WHERE tenant_id = p_tenant_id
      AND status = 'active'
      AND principal_kind = p_principal_kind
      AND principal_id = p_principal_id
      AND (p_organization_id IS NULL OR organization_id = p_organization_id);
END;
$$;

CREATE OR REPLACE FUNCTION sdkwork_iam_revoke_organization_role_bindings(
    p_tenant_id TEXT,
    p_organization_id TEXT
) RETURNS VOID
LANGUAGE plpgsql
AS $$
BEGIN
    UPDATE iam_role_binding
    SET status = 'revoked', updated_at = CURRENT_TIMESTAMP
    WHERE tenant_id = p_tenant_id AND organization_id = p_organization_id
      AND status = 'active' AND scope_kind <> 'tenant';
    UPDATE iam_session
    SET revoked_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP
    WHERE tenant_id = p_tenant_id AND organization_id = p_organization_id
      AND revoked_at IS NULL;
    UPDATE iam_oauth_grant
    SET status = 'revoked', updated_at = CURRENT_TIMESTAMP
    WHERE tenant_id = p_tenant_id AND organization_id = p_organization_id
      AND status = 'active';
END;
$$;

CREATE OR REPLACE FUNCTION sdkwork_iam_revoke_department_role_bindings(
    p_tenant_id TEXT,
    p_department_id TEXT
) RETURNS VOID
LANGUAGE plpgsql
AS $$
DECLARE
    v_path TEXT;
    v_organization_id TEXT;
BEGIN
    SELECT path, organization_id INTO v_path, v_organization_id
    FROM iam_department
    WHERE tenant_id = p_tenant_id AND id = p_department_id;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    UPDATE iam_role_binding
    SET status = 'revoked', updated_at = CURRENT_TIMESTAMP
    WHERE tenant_id = p_tenant_id AND organization_id = v_organization_id
      AND status = 'active' AND scope_kind = 'department'
      AND scope_id IN (
          SELECT id FROM iam_department
          WHERE tenant_id = p_tenant_id AND organization_id = v_organization_id
            AND (id = p_department_id OR strpos(path, v_path || '/') = 1)
      );
END;
$$;

CREATE OR REPLACE FUNCTION sdkwork_iam_revoke_scope_role_bindings()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF TG_TABLE_NAME = 'iam_organization' THEN
            PERFORM sdkwork_iam_revoke_organization_role_bindings(OLD.tenant_id, OLD.id);
        ELSE
            PERFORM sdkwork_iam_revoke_department_role_bindings(OLD.tenant_id, OLD.id);
        END IF;
        UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1;
        RETURN OLD;
    END IF;

    IF NEW.status <> 'active' THEN
        IF TG_TABLE_NAME = 'iam_organization' THEN
            PERFORM sdkwork_iam_revoke_organization_role_bindings(NEW.tenant_id, NEW.id);
        ELSE
            PERFORM sdkwork_iam_revoke_department_role_bindings(NEW.tenant_id, NEW.id);
        END IF;
        UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1;
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION sdkwork_iam_revoke_user_role_bindings()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_membership_id TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM sdkwork_iam_revoke_principal_role_bindings(OLD.tenant_id, 'user', OLD.id);
        FOR v_membership_id IN
            SELECT id FROM iam_organization_membership
            WHERE tenant_id = OLD.tenant_id AND user_id = OLD.id
        LOOP
            PERFORM sdkwork_iam_revoke_principal_role_bindings(
                OLD.tenant_id, 'organization_membership', v_membership_id
            );
        END LOOP;
        UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1;
        RETURN OLD;
    END IF;

    IF NEW.status <> 'active' OR COALESCE(NEW.is_deleted, 0) <> 0 THEN
        PERFORM sdkwork_iam_revoke_principal_role_bindings(NEW.tenant_id, 'user', NEW.id);
        FOR v_membership_id IN
            SELECT id FROM iam_organization_membership
            WHERE tenant_id = NEW.tenant_id AND user_id = NEW.id
        LOOP
            PERFORM sdkwork_iam_revoke_principal_role_bindings(
                NEW.tenant_id, 'organization_membership', v_membership_id
            );
        END LOOP;
        UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1;
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION sdkwork_iam_revoke_direct_principal_role_bindings()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_principal_kind TEXT;
BEGIN
    v_principal_kind := CASE TG_TABLE_NAME
        WHEN 'iam_group' THEN 'group'
        WHEN 'iam_service_account' THEN 'service_account'
    END;
    IF TG_OP = 'DELETE' THEN
        PERFORM sdkwork_iam_revoke_principal_role_bindings(
            OLD.tenant_id, v_principal_kind, OLD.id
        );
        UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1;
        RETURN OLD;
    END IF;

    IF NEW.status <> 'active' OR NEW.organization_id <> OLD.organization_id THEN
        PERFORM sdkwork_iam_revoke_principal_role_bindings(
            NEW.tenant_id, v_principal_kind, NEW.id
        );
        UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1;
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION sdkwork_iam_revoke_membership_role_bindings()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM sdkwork_iam_revoke_principal_role_bindings(
            OLD.tenant_id, 'organization_membership', OLD.id
        );
        PERFORM sdkwork_iam_revoke_principal_role_bindings(
            OLD.tenant_id, 'user', OLD.user_id, OLD.organization_id
        );
        UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1;
        RETURN OLD;
    END IF;

    IF NEW.status <> 'active'
       OR NEW.organization_id <> OLD.organization_id
       OR NEW.user_id <> OLD.user_id THEN
        PERFORM sdkwork_iam_revoke_principal_role_bindings(
            NEW.tenant_id, 'organization_membership', NEW.id
        );
        IF NEW.status <> 'active' OR NEW.user_id <> OLD.user_id THEN
            PERFORM sdkwork_iam_revoke_principal_role_bindings(
                NEW.tenant_id, 'user', OLD.user_id, OLD.organization_id
            );
        ELSIF NOT EXISTS (
            SELECT 1 FROM iam_organization_membership m
            WHERE m.tenant_id = NEW.tenant_id
              AND m.organization_id = OLD.organization_id
              AND m.user_id = NEW.user_id
              AND m.status = 'active'
              AND m.id <> NEW.id
        ) THEN
            PERFORM sdkwork_iam_revoke_principal_role_bindings(
                NEW.tenant_id, 'user', NEW.user_id, OLD.organization_id
            );
        END IF;
        IF NEW.organization_id <> OLD.organization_id OR NEW.user_id <> OLD.user_id THEN
            PERFORM sdkwork_iam_revoke_principal_role_bindings(
                NEW.tenant_id, 'user', NEW.user_id, NEW.organization_id
            );
        END IF;
        UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS trg_iam_user_role_binding_lifecycle ON iam_user;
CREATE TRIGGER trg_iam_user_role_binding_lifecycle
AFTER UPDATE OF status, is_deleted OR DELETE ON iam_user
FOR EACH ROW EXECUTE FUNCTION sdkwork_iam_revoke_user_role_bindings();

DROP TRIGGER IF EXISTS trg_iam_group_role_binding_lifecycle ON iam_group;
CREATE TRIGGER trg_iam_group_role_binding_lifecycle
AFTER UPDATE OF status, organization_id OR DELETE ON iam_group
FOR EACH ROW EXECUTE FUNCTION sdkwork_iam_revoke_direct_principal_role_bindings();

DROP TRIGGER IF EXISTS trg_iam_service_account_role_binding_lifecycle ON iam_service_account;
CREATE TRIGGER trg_iam_service_account_role_binding_lifecycle
AFTER UPDATE OF status, organization_id OR DELETE ON iam_service_account
FOR EACH ROW EXECUTE FUNCTION sdkwork_iam_revoke_direct_principal_role_bindings();

DROP TRIGGER IF EXISTS trg_iam_membership_role_binding_lifecycle ON iam_organization_membership;
CREATE TRIGGER trg_iam_membership_role_binding_lifecycle
AFTER UPDATE OF status, organization_id, user_id OR DELETE ON iam_organization_membership
FOR EACH ROW EXECUTE FUNCTION sdkwork_iam_revoke_membership_role_bindings();

DROP TRIGGER IF EXISTS trg_iam_organization_role_binding_lifecycle ON iam_organization;
CREATE TRIGGER trg_iam_organization_role_binding_lifecycle
AFTER UPDATE OF status OR DELETE ON iam_organization
FOR EACH ROW EXECUTE FUNCTION sdkwork_iam_revoke_scope_role_bindings();

DROP TRIGGER IF EXISTS trg_iam_department_role_binding_lifecycle ON iam_department;
CREATE TRIGGER trg_iam_department_role_binding_lifecycle
AFTER UPDATE OF status OR DELETE ON iam_department
FOR EACH ROW EXECUTE FUNCTION sdkwork_iam_revoke_scope_role_bindings();

DROP TRIGGER IF EXISTS trg_iam_group_member_authz_epoch ON iam_group_member;
CREATE TRIGGER trg_iam_group_member_authz_epoch
AFTER INSERT OR UPDATE OR DELETE ON iam_group_member
FOR EACH STATEMENT EXECUTE FUNCTION iam_bump_authz_epoch();

DROP TRIGGER IF EXISTS trg_iam_group_metadata_authz_epoch ON iam_group;
CREATE TRIGGER trg_iam_group_metadata_authz_epoch
AFTER UPDATE OF code, name, group_kind ON iam_group
FOR EACH STATEMENT EXECUTE FUNCTION iam_bump_authz_epoch();

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conname = 'fk_iam_role_exclusion_role'
           AND conrelid = 'iam_role_exclusion'::regclass
    ) THEN
        ALTER TABLE iam_role_exclusion
            ADD CONSTRAINT fk_iam_role_exclusion_role
            FOREIGN KEY (tenant_id, role_id) REFERENCES iam_role (tenant_id, id)
            ON DELETE RESTRICT NOT VALID;
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conname = 'fk_iam_role_exclusion_excludes_role'
           AND conrelid = 'iam_role_exclusion'::regclass
    ) THEN
        ALTER TABLE iam_role_exclusion
            ADD CONSTRAINT fk_iam_role_exclusion_excludes_role
            FOREIGN KEY (tenant_id, excludes_role_id) REFERENCES iam_role (tenant_id, id)
            ON DELETE RESTRICT NOT VALID;
    END IF;
END;
$$;

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conname = 'fk_iam_role_exclusion_role'
           AND conrelid = 'iam_role_exclusion'::regclass
    ) THEN
        ALTER TABLE iam_role_exclusion
            VALIDATE CONSTRAINT fk_iam_role_exclusion_role;
    END IF;
    IF EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conname = 'fk_iam_role_exclusion_excludes_role'
           AND conrelid = 'iam_role_exclusion'::regclass
    ) THEN
        ALTER TABLE iam_role_exclusion
            VALIDATE CONSTRAINT fk_iam_role_exclusion_excludes_role;
    END IF;
END;
$$;

COMMIT;
