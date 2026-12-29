-- sdkwork:migration
-- id: 0086_iam_developer_account_identity
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Retire the historical `operator` bootstrap account in favor of the
--   built-in system `developer` account, publish the new platform standard
--   roles (`platform_developer`, `open_platform_developer`, `platform_ops`,
--   `platform_finance`, `platform_content_operator`), and move the canonical
--   bootstrap developer from `platform_system_admin` to `platform_developer`.
--
--   The role definitions and localized labels are also authored in the IAM
--   role catalog seed and Rust standard-role definitions; this forward
--   migration converges already-initialized databases without re-seeding.
-- reversible: false
-- rollback: forward-fix (the retired operator identity must not be
--   recreated; converging accounts and bindings forward is the only safe
--   direction)
-- transactional: true
-- lock: row-level updates on the canonical bootstrap user and its tenant role
--   bindings; inserts are idempotent on the existing unique keys
-- lock_timeout: 2s
-- statement_timeout: 30s
-- backfill_plan: rename the canonical bootstrap user id 3 from username
--   `operator` to `developer` when no developer username already exists in
--   the tenant, insert the new platform standard roles for tenants with an
--   existing standard role catalog, attach the canonical developer to
--   `platform_developer`, and retire its legacy tenant
--   `platform_system_admin` binding.

BEGIN;

UPDATE iam_user
SET username = 'developer',
    display_name = 'System Developer',
    email = 'developer@sdkwork.com',
    updated_at = CURRENT_TIMESTAMP
WHERE tenant_id = '100001'
  AND id = '3'
  AND username = 'operator'
  AND NOT EXISTS (
    SELECT 1 FROM iam_user existing
    WHERE existing.tenant_id = '100001'
      AND existing.username = 'developer'
  );

INSERT INTO iam_role (
  id,
  tenant_id,
  organization_id,
  code,
  name,
  status,
  role_class,
  module_id,
  surface,
  assignable,
  standard,
  binding_principal_kind,
  created_at,
  updated_at
)
SELECT
  'iam-role-' || t.tenant_id || '-' || v.slug,
  t.tenant_id,
  '0',
  v.code,
  v.name,
  'active',
  'platform_standard',
  'iam-kernel',
  'platform',
  1,
  1,
  'organization_membership',
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
FROM (
  SELECT DISTINCT tenant_id
  FROM iam_role
  WHERE standard = 1
) t
CROSS JOIN (
  VALUES
    ('platform_developer', 'platform-developer', 'System Developer'),
    ('open_platform_developer', 'open-platform-developer', 'Open Platform Developer'),
    ('platform_ops', 'platform-ops', 'System Operations'),
    ('platform_finance', 'platform-finance', 'Finance Operator'),
    ('platform_content_operator', 'platform-content-operator', 'Content Operator')
) AS v(code, slug, name)
ON CONFLICT (tenant_id, organization_id, code) DO UPDATE SET
  name = EXCLUDED.name,
  status = EXCLUDED.status,
  role_class = EXCLUDED.role_class,
  module_id = EXCLUDED.module_id,
  surface = EXCLUDED.surface,
  assignable = EXCLUDED.assignable,
  standard = EXCLUDED.standard,
  binding_principal_kind = EXCLUDED.binding_principal_kind,
  updated_at = CURRENT_TIMESTAMP;

INSERT INTO iam_role_translation
  (role_id, locale, label, description, version, created_at, updated_at)
SELECT
  roles.id,
  'en-US',
  v.label,
  v.description,
  0,
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
FROM (
  SELECT r.id, r.code
  FROM iam_role r
  WHERE r.code IN (
    'platform_developer',
    'open_platform_developer',
    'platform_ops',
    'platform_finance',
    'platform_content_operator'
  )
) roles
JOIN (
  VALUES
    ('platform_developer', 'System Developer', 'Operates every application and bootstrap capability of the tenant'),
    ('open_platform_developer', 'Open Platform Developer', 'Operates only applications associated with this developer account'),
    ('platform_ops', 'System Operations', 'Runs runtime, audit, deployment, and system operation capabilities'),
    ('platform_finance', 'Finance Operator', 'Manages finance, settlement, payment, invoice, and revenue operations'),
    ('platform_content_operator', 'Content Operator', 'Enters and maintains content, catalog, and application metadata')
) AS v(code, label, description) ON v.code = roles.code
ON CONFLICT (role_id, locale) DO UPDATE SET
  label = EXCLUDED.label,
  description = EXCLUDED.description,
  updated_at = CURRENT_TIMESTAMP;

INSERT INTO iam_role_translation
  (role_id, locale, label, description, version, created_at, updated_at)
SELECT
  r.id,
  'zh-CN',
  v.label,
  v.description,
  0,
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
FROM iam_role r
JOIN (
  VALUES
    ('platform_developer', '系统开发者', '可操作租户内全部应用与引导能力'),
    ('open_platform_developer', '开放平台开发者', '仅可操作与本开发者账号关联的应用'),
    ('platform_ops', '系统运维', '负责运行时、审计、部署与系统运维能力'),
    ('platform_finance', '财务运营', '负责财务、结算、支付、发票与营收运营'),
    ('platform_content_operator', '内容运营', '负责内容、目录与应用元数据的录入与维护')
) AS v(code, label, description) ON v.code = r.code
ON CONFLICT (role_id, locale) DO UPDATE SET
  label = EXCLUDED.label,
  description = EXCLUDED.description,
  updated_at = CURRENT_TIMESTAMP;

INSERT INTO iam_role_binding (
  id,
  tenant_id,
  organization_id,
  role_id,
  principal_kind,
  principal_id,
  scope_kind,
  scope_id,
  effect,
  status,
  created_at,
  updated_at
)
SELECT
  'iamb_' || u.id || '_tenant_' || u.tenant_id || '_platform_developer',
  u.tenant_id,
  '0',
  r.id,
  'user',
  u.id,
  'tenant',
  u.tenant_id,
  'allow',
  'active',
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
FROM iam_user u
JOIN iam_role r
  ON r.tenant_id = u.tenant_id
 AND r.organization_id = '0'
 AND r.code = 'platform_developer'
WHERE u.username = 'developer'
ON CONFLICT (tenant_id, role_id, principal_kind, principal_id, scope_kind, scope_id) DO UPDATE SET
  effect = 'allow',
  status = 'active',
  updated_at = CURRENT_TIMESTAMP;

UPDATE iam_role_binding b
SET status = 'inactive',
    updated_at = CURRENT_TIMESTAMP
FROM iam_user u, iam_role r
WHERE u.username = 'developer'
  AND r.tenant_id = u.tenant_id
  AND r.organization_id = '0'
  AND r.code = 'platform_system_admin'
  AND b.tenant_id = u.tenant_id
  AND b.role_id = r.id
  AND b.principal_kind = 'user'
  AND b.principal_id = u.id
  AND b.scope_kind = 'tenant'
  AND b.scope_id = u.tenant_id
  AND b.status = 'active';

COMMIT;
