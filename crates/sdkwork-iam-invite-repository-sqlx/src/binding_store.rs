//! Invite binding persistence.
//!
//! Bindings are permanent: `ux_iam_invite_binding_invitee` guarantees one
//! invitation per account, which is what makes acceptance idempotent under
//! concurrent requests instead of relying on a read-then-write check.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sdkwork_iam_invite_service::{
    InviteBinding, InviteBindingStatus, InviteBindingStore, InviteDomainError, InviteRejectReason,
    InviteScope, ScopedPage,
};
use sqlx::PgPool;

use crate::error::InviteRepositoryError;
use crate::rows::{invite_binding_from_row, INVITE_BINDING_COLUMNS};
use crate::sql_builder::audited;

/// PostgreSQL implementation of [`InviteBindingStore`].
#[derive(Debug, Clone)]
pub struct PostgresInviteBindingStore {
    pool: PgPool,
}

impl PostgresInviteBindingStore {
    /// Builds the store over `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl InviteBindingStore for PostgresInviteBindingStore {
    async fn find_binding_by_invitee(
        &self,
        scope: &InviteScope,
        invitee_user_id: &str,
    ) -> Result<Option<InviteBinding>, InviteDomainError> {
        const OPERATION: &str = "find_invite_binding_by_invitee";
        let sql = format!(
            "SELECT {INVITE_BINDING_COLUMNS} FROM iam_invite_binding \
             WHERE tenant_id = $1 AND organization_id = $2 AND invitee_user_id = $3 LIMIT 1"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(&scope.organization_id)
            .bind(invitee_user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        row.map(|row| invite_binding_from_row(OPERATION, &row))
            .transpose()
            .map_err(Into::into)
    }

    async fn list_bindings_by_inviter(
        &self,
        scope: &InviteScope,
        inviter_user_id: &str,
        limit: i64,
        offset: i64,
    ) -> Result<ScopedPage<InviteBinding>, InviteDomainError> {
        const OPERATION: &str = "list_invite_bindings_by_inviter";
        let sql = format!(
            "SELECT {INVITE_BINDING_COLUMNS} FROM iam_invite_binding \
             WHERE tenant_id = $1 AND organization_id = $2 AND inviter_user_id = $3 \
             ORDER BY bound_at DESC, id DESC LIMIT $4 OFFSET $5"
        );
        let rows = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(&scope.organization_id)
            .bind(inviter_user_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        let total = sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*) FROM iam_invite_binding
            WHERE tenant_id = $1 AND organization_id = $2 AND inviter_user_id = $3
            "#,
        )
        .bind(&scope.tenant_id)
        .bind(&scope.organization_id)
        .bind(inviter_user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        let items = rows
            .iter()
            .map(|row| invite_binding_from_row(OPERATION, row))
            .collect::<Result<Vec<_>, _>>()
            .map_err(InviteDomainError::from)?;
        Ok(ScopedPage { items, total })
    }

    async fn count_bindings_by_inviter(
        &self,
        scope: &InviteScope,
        inviter_user_id: &str,
    ) -> Result<i64, InviteDomainError> {
        const OPERATION: &str = "count_invite_bindings_by_inviter";
        sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*) FROM iam_invite_binding
            WHERE tenant_id = $1 AND organization_id = $2
              AND inviter_user_id = $3 AND status = 'bound'
            "#,
        )
        .bind(&scope.tenant_id)
        .bind(&scope.organization_id)
        .bind(inviter_user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| InviteRepositoryError::storage(OPERATION, error))
        .map_err(Into::into)
    }

    async fn update_binding_status(
        &self,
        scope: &InviteScope,
        binding_id: &str,
        status: InviteBindingStatus,
        updated_at: DateTime<Utc>,
    ) -> Result<InviteBinding, InviteDomainError> {
        const OPERATION: &str = "update_invite_binding_status";
        let sql = format!(
            "UPDATE iam_invite_binding SET status = $3, updated_at = $4 \
             WHERE tenant_id = $1 AND id = $2 \
             RETURNING {INVITE_BINDING_COLUMNS}"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(binding_id)
            .bind(status.as_str())
            .bind(updated_at)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?
            .ok_or_else(|| InviteDomainError::rejected(InviteRejectReason::CodeNotFound))?;
        invite_binding_from_row(OPERATION, &row).map_err(Into::into)
    }
}
