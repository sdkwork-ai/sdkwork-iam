-- sdkwork:migration
-- id: 0072_iam_membership_lifecycle_tenant_user_bindings
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Tenant-level user role bindings must survive membership
--   disable/delete. Migration 0059's membership lifecycle trigger revoked
--   `user` principal bindings in the membership's organization scope
--   unconditionally; for the tenant sentinel organization ('0') that also
--   revoked person-level tenant-scoped bindings, which do not depend on
--   any single membership. This replacement restricts the user-binding
--   revocation to organization-scoped memberships (organization_id <> '0'),
--   matching the principal-lifecycle contract exercised by the backend
--   integration suite. Membership-principal revocation is unchanged.
-- reversible: false
-- rollback: forward-fix (restoring the unconditional revocation would
--   reintroduce the tenant-binding loss; a function replacement is safe
--   to supersede with a newer CREATE OR REPLACE)
-- transactional: true
-- lock: access-exclusive metadata-only CREATE OR REPLACE FUNCTION
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: none; bindings already revoked under the old semantics
--   are not auto-restored (operators re-grant if needed)

BEGIN;

CREATE OR REPLACE FUNCTION sdkwork_iam_revoke_membership_role_bindings()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM sdkwork_iam_revoke_principal_role_bindings(
            OLD.tenant_id, 'organization_membership', OLD.id
        );
        IF OLD.organization_id <> '0' THEN
            PERFORM sdkwork_iam_revoke_principal_role_bindings(
                OLD.tenant_id, 'user', OLD.user_id, OLD.organization_id
            );
        END IF;
        UPDATE iam_authz_epoch SET epoch = epoch + 1 WHERE id = 1;
        RETURN OLD;
    END IF;

    IF NEW.status <> 'active'
       OR NEW.organization_id <> OLD.organization_id
       OR NEW.user_id <> OLD.user_id THEN
        PERFORM sdkwork_iam_revoke_principal_role_bindings(
            NEW.tenant_id, 'organization_membership', NEW.id
        );
        IF OLD.organization_id <> '0' AND (NEW.status <> 'active' OR NEW.user_id <> OLD.user_id) THEN
            PERFORM sdkwork_iam_revoke_principal_role_bindings(
                NEW.tenant_id, 'user', OLD.user_id, OLD.organization_id
            );
        ELSIF OLD.organization_id <> '0' AND NOT EXISTS (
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

COMMIT;
