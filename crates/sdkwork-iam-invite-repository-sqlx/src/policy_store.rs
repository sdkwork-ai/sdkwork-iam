//! Invite policy persistence.
//!
//! One optional row per `(tenant, organization)` scope. An absent row means the
//! platform default, so a fresh installation registers users without any invite
//! configuration and an operator opts the program in explicitly.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sdkwork_iam_invite_service::{
    InviteDomainError, InvitePolicy, InvitePolicySnapshot, InvitePolicyStore, InviteScope,
};
use sqlx::{PgPool, Row};

use crate::error::InviteRepositoryError;

/// PostgreSQL implementation of [`InvitePolicyStore`].
#[derive(Debug, Clone)]
pub struct PostgresInvitePolicyStore {
    pool: PgPool,
}

impl PostgresInvitePolicyStore {
    /// Builds the store over `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl InvitePolicyStore for PostgresInvitePolicyStore {
    async fn load_policy(
        &self,
        scope: &InviteScope,
    ) -> Result<Option<InvitePolicySnapshot>, InviteDomainError> {
        load(self, scope).await.map_err(Into::into)
    }

    async fn save_policy(
        &self,
        scope: &InviteScope,
        policy: &InvitePolicySnapshot,
    ) -> Result<InvitePolicySnapshot, InviteDomainError> {
        save(self, scope, policy).await.map_err(Into::into)
    }
}

async fn load(
    store: &PostgresInvitePolicyStore,
    scope: &InviteScope,
) -> Result<Option<InvitePolicySnapshot>, InviteRepositoryError> {
    const OPERATION: &str = "load_invite_policy";
    let row = sqlx::query(
        r#"
        SELECT enabled, register_required, login_required, oauth_signup_required,
               reject_invalid_supplied_code, self_service_codes,
               max_active_codes_per_user, default_code_max_uses,
               bind_invitee, rewards_enabled, revision, updated_by, updated_at
        FROM iam_invite_policy
        WHERE tenant_id = $1 AND organization_id = $2
        "#,
    )
    .bind(&scope.tenant_id)
    .bind(&scope.organization_id)
    .fetch_optional(&store.pool)
    .await
    .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;

    let Some(row) = row else {
        return Ok(None);
    };

    let policy = InvitePolicy {
        enabled: row
            .try_get("enabled")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "enabled"))?,
        register_required: row
            .try_get("register_required")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "register_required"))?,
        login_required: row
            .try_get("login_required")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "login_required"))?,
        oauth_signup_required: row
            .try_get("oauth_signup_required")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "oauth_signup_required"))?,
        reject_invalid_supplied_code: row
            .try_get("reject_invalid_supplied_code")
            .map_err(|_| {
                InviteRepositoryError::decode(OPERATION, "reject_invalid_supplied_code")
            })?,
        self_service_codes: row
            .try_get("self_service_codes")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "self_service_codes"))?,
        max_active_codes_per_user: row
            .try_get("max_active_codes_per_user")
            .map_err(|_| {
                InviteRepositoryError::decode(OPERATION, "max_active_codes_per_user")
            })?,
        default_code_max_uses: row
            .try_get("default_code_max_uses")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "default_code_max_uses"))?,
        bind_invitee: row
            .try_get("bind_invitee")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "bind_invitee"))?,
        rewards_enabled: row
            .try_get("rewards_enabled")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "rewards_enabled"))?,
    };

    Ok(Some(InvitePolicySnapshot {
        policy,
        updated_at: row
            .try_get::<DateTime<Utc>, _>("updated_at")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "updated_at"))?,
        updated_by: row
            .try_get("updated_by")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "updated_by"))?,
        revision: row
            .try_get("revision")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "revision"))?,
    }))
}

async fn save(
    store: &PostgresInvitePolicyStore,
    scope: &InviteScope,
    snapshot: &InvitePolicySnapshot,
) -> Result<InvitePolicySnapshot, InviteRepositoryError> {
    const OPERATION: &str = "save_invite_policy";
    let policy = &snapshot.policy;
    // The conflict branch bumps the revision in SQL rather than trusting the
    // caller's value, so two concurrent console writes cannot both claim the
    // same revision and a stale writer is visible in the returned row.
    let row = sqlx::query(
        r#"
        INSERT INTO iam_invite_policy (
            tenant_id, organization_id, enabled, register_required, login_required,
            oauth_signup_required, reject_invalid_supplied_code, self_service_codes,
            max_active_codes_per_user, default_code_max_uses, bind_invitee,
            rewards_enabled, revision, updated_by, created_at, updated_at
        )
        VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 1, $13, $14, $14
        )
        ON CONFLICT (tenant_id, organization_id) DO UPDATE SET
            enabled = EXCLUDED.enabled,
            register_required = EXCLUDED.register_required,
            login_required = EXCLUDED.login_required,
            oauth_signup_required = EXCLUDED.oauth_signup_required,
            reject_invalid_supplied_code = EXCLUDED.reject_invalid_supplied_code,
            self_service_codes = EXCLUDED.self_service_codes,
            max_active_codes_per_user = EXCLUDED.max_active_codes_per_user,
            default_code_max_uses = EXCLUDED.default_code_max_uses,
            bind_invitee = EXCLUDED.bind_invitee,
            rewards_enabled = EXCLUDED.rewards_enabled,
            revision = iam_invite_policy.revision + 1,
            updated_by = EXCLUDED.updated_by,
            updated_at = EXCLUDED.updated_at
        RETURNING enabled, register_required, login_required, oauth_signup_required,
                  reject_invalid_supplied_code, self_service_codes,
                  max_active_codes_per_user, default_code_max_uses,
                  bind_invitee, rewards_enabled, revision, updated_by, updated_at
        "#,
    )
    .bind(&scope.tenant_id)
    .bind(&scope.organization_id)
    .bind(policy.enabled)
    .bind(policy.register_required)
    .bind(policy.login_required)
    .bind(policy.oauth_signup_required)
    .bind(policy.reject_invalid_supplied_code)
    .bind(policy.self_service_codes)
    .bind(policy.max_active_codes_per_user)
    .bind(policy.default_code_max_uses)
    .bind(policy.bind_invitee)
    .bind(policy.rewards_enabled)
    .bind(snapshot.updated_by.as_deref())
    .bind(snapshot.updated_at)
    .fetch_one(&store.pool)
    .await
    .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;

    Ok(InvitePolicySnapshot {
        policy: InvitePolicy {
            enabled: row
                .try_get("enabled")
                .map_err(|_| InviteRepositoryError::decode(OPERATION, "enabled"))?,
            register_required: row
                .try_get("register_required")
                .map_err(|_| InviteRepositoryError::decode(OPERATION, "register_required"))?,
            login_required: row
                .try_get("login_required")
                .map_err(|_| InviteRepositoryError::decode(OPERATION, "login_required"))?,
            oauth_signup_required: row.try_get("oauth_signup_required").map_err(|_| {
                InviteRepositoryError::decode(OPERATION, "oauth_signup_required")
            })?,
            reject_invalid_supplied_code: row
                .try_get("reject_invalid_supplied_code")
                .map_err(|_| {
                    InviteRepositoryError::decode(OPERATION, "reject_invalid_supplied_code")
                })?,
            self_service_codes: row
                .try_get("self_service_codes")
                .map_err(|_| InviteRepositoryError::decode(OPERATION, "self_service_codes"))?,
            max_active_codes_per_user: row
                .try_get("max_active_codes_per_user")
                .map_err(|_| {
                    InviteRepositoryError::decode(OPERATION, "max_active_codes_per_user")
                })?,
            default_code_max_uses: row.try_get("default_code_max_uses").map_err(|_| {
                InviteRepositoryError::decode(OPERATION, "default_code_max_uses")
            })?,
            bind_invitee: row
                .try_get("bind_invitee")
                .map_err(|_| InviteRepositoryError::decode(OPERATION, "bind_invitee"))?,
            rewards_enabled: row
                .try_get("rewards_enabled")
                .map_err(|_| InviteRepositoryError::decode(OPERATION, "rewards_enabled"))?,
        },
        updated_at: row
            .try_get::<DateTime<Utc>, _>("updated_at")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "updated_at"))?,
        updated_by: row
            .try_get("updated_by")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "updated_by"))?,
        revision: row
            .try_get("revision")
            .map_err(|_| InviteRepositoryError::decode(OPERATION, "revision"))?,
    })
}
