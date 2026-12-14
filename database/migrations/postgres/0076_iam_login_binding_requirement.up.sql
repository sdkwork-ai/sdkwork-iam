-- sdkwork:migration
-- id: 0076_iam_login_binding_requirement
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Extensible login/registration required-binding policy.
--
--   The account-binding policy document used to describe only OAuth
--   association. A deployment may also require every login or self-service
--   registration to finish with a verified phone, a verified email, a linked
--   WeChat identity, or any other OAuth provider. The requirement is stored
--   one row per (tenant, phase, channel) so adding a future channel or phase
--   is data, not a schema migration. Runtime reads join these rows against
--   the user's verified contacts and active `iam_oauth_account_link` rows;
--   the policy JSON mirror stays as the audit-friendly copy written in the
--   same transaction as these rows.
--
--   * `phase` is an open lowercase token (`login`, `register`, ...); IAM
--     validates it at the admin boundary so a new phase can be introduced
--     without a DDL change.
--   * `channel` is `phone`, `email`, `wechat`, or `oauth:<provider>`; the
--     OAuth provider code is validated against the provider catalog by the
--     application when the policy is saved.
--   * The primary key makes a duplicated requirement harmless and gives the
--     runtime loader an index for its per-tenant lookup.
-- reversible: false
-- rollback: forward-fix (dropping the table would discard operator-saved
--   binding requirements that cannot be reconstructed;
--   DATABASE_FRAMEWORK_SPEC.md section 7.1 forbids a lossy .down.sql)
-- transactional: true
-- lock: lightweight (CREATE TABLE only; no existing table is rewritten)
-- lock_timeout: 2s
-- statement_timeout: 30s

BEGIN;

CREATE TABLE IF NOT EXISTS iam_login_binding_requirement (
    tenant_id TEXT NOT NULL,
    phase TEXT NOT NULL,
    channel TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (tenant_id, phase, channel),
    CONSTRAINT ck_iam_login_binding_requirement_phase
        CHECK (phase ~ '^[a-z][a-z0-9_]{0,31}$'),
    CONSTRAINT ck_iam_login_binding_requirement_channel
        CHECK (channel ~ '^[a-z][a-z0-9_:]{0,127}$')
);

COMMENT ON TABLE iam_login_binding_requirement IS
    'Per-tenant login/registration required-binding policy: one row per phase and extensible channel id.';

COMMIT;
