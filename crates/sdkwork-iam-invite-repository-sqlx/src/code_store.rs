//! Invite code persistence.
//!
//! Uniqueness is enforced by `ux_iam_invite_code_tenant_code`; a collision is a
//! retryable generation event, not a system error, so it is translated into the
//! domain's documented "generate another code" rejection.

use async_trait::async_trait;
use sdkwork_iam_invite_service::{
    AdminListInviteCodesFilter, FindInviteCodeQuery, InsertInviteCodeCommand, InviteCampaign,
    InviteCode, InviteCodePage, InviteCodeStatus, InviteCodeStore, InviteDomainError,
    InviteRejectReason, InviteScope, ListOwnerInviteCodesQuery, UpdateInviteCodeStatusCommand,
};
use sqlx::PgPool;

use crate::error::InviteRepositoryError;
use crate::sql_builder::audited;
use crate::rows::{
    invite_campaign_from_row, invite_code_from_row, INVITE_CAMPAIGN_COLUMNS, INVITE_CODE_COLUMNS,
};

/// Unique index that reports an invite code collision.
const CODE_UNIQUE_INDEX: &str = "ux_iam_invite_code_tenant_code";

/// PostgreSQL implementation of [`InviteCodeStore`].
#[derive(Debug, Clone)]
pub struct PostgresInviteCodeStore {
    pool: PgPool,
}

impl PostgresInviteCodeStore {
    /// Builds the store over `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// True when `error` is an invite-code collision on the unique code index.
fn is_code_collision(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|database_error| database_error.constraint())
        .is_some_and(|constraint| constraint == CODE_UNIQUE_INDEX)
}

#[async_trait]
impl InviteCodeStore for PostgresInviteCodeStore {
    async fn find_code(
        &self,
        query: FindInviteCodeQuery,
    ) -> Result<Option<InviteCode>, InviteDomainError> {
        const OPERATION: &str = "find_invite_code";
        let sql = format!(
            "SELECT {INVITE_CODE_COLUMNS} FROM iam_invite_code \
             WHERE tenant_id = $1 AND code = $2 LIMIT 1"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&query.scope.tenant_id)
            .bind(&query.code)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        row.map(|row| invite_code_from_row(OPERATION, &row))
            .transpose()
            .map_err(Into::into)
    }

    async fn find_code_by_id(
        &self,
        scope: &InviteScope,
        code_id: &str,
    ) -> Result<Option<InviteCode>, InviteDomainError> {
        const OPERATION: &str = "find_invite_code_by_id";
        let sql = format!(
            "SELECT {INVITE_CODE_COLUMNS} FROM iam_invite_code \
             WHERE tenant_id = $1 AND id = $2 LIMIT 1"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(code_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        row.map(|row| invite_code_from_row(OPERATION, &row))
            .transpose()
            .map_err(Into::into)
    }

    async fn count_owner_codes(
        &self,
        scope: &InviteScope,
        owner_user_id: &str,
        status: InviteCodeStatus,
    ) -> Result<i64, InviteDomainError> {
        const OPERATION: &str = "count_owner_invite_codes";
        sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*) FROM iam_invite_code
            WHERE tenant_id = $1 AND organization_id = $2
              AND owner_user_id = $3 AND status = $4
            "#,
        )
        .bind(&scope.tenant_id)
        .bind(&scope.organization_id)
        .bind(owner_user_id)
        .bind(status.as_str())
        .fetch_one(&self.pool)
        .await
        .map_err(|error| InviteRepositoryError::storage(OPERATION, error))
        .map_err(Into::into)
    }

    async fn list_owner_codes(
        &self,
        query: ListOwnerInviteCodesQuery,
    ) -> Result<InviteCodePage, InviteDomainError> {
        const OPERATION: &str = "list_owner_invite_codes";
        // `include_inactive` widens both the page and its total, so the list and
        // the count are derived from the same predicate instead of counting a
        // narrower set than the one displayed.
        let status_predicate = if query.include_inactive {
            ""
        } else {
            " AND status = 'active'"
        };
        let sql = format!(
            "SELECT {INVITE_CODE_COLUMNS} FROM iam_invite_code \
             WHERE tenant_id = $1 AND organization_id = $2 AND owner_user_id = $3\
             {status_predicate} \
             ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5"
        );
        let rows = sqlx::query(audited(sql.clone()))
            .bind(&query.scope.tenant_id)
            .bind(&query.scope.organization_id)
            .bind(&query.owner_user_id)
            .bind(query.limit)
            .bind(query.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;

        let count_sql = format!(
            "SELECT COUNT(*) FROM iam_invite_code \
             WHERE tenant_id = $1 AND organization_id = $2 AND owner_user_id = $3\
             {status_predicate}"
        );
        let total = sqlx::query_scalar::<_, i64>(audited(count_sql.clone()))
            .bind(&query.scope.tenant_id)
            .bind(&query.scope.organization_id)
            .bind(&query.owner_user_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;

        let items = rows
            .iter()
            .map(|row| invite_code_from_row(OPERATION, row))
            .collect::<Result<Vec<_>, _>>()
            .map_err(InviteDomainError::from)?;
        Ok(InviteCodePage { items, total })
    }

    async fn list_codes_for_admin(
        &self,
        scope: &InviteScope,
        filter: &AdminListInviteCodesFilter,
        limit: i64,
        offset: i64,
    ) -> Result<InviteCodePage, InviteDomainError> {
        const OPERATION: &str = "list_admin_invite_codes";
        // Optional filters are bound as NULL so one prepared statement serves
        // every filter combination instead of string-concatenating SQL.
        let sql = format!(
            "SELECT {INVITE_CODE_COLUMNS} FROM iam_invite_code \
             WHERE tenant_id = $1 AND organization_id = $2 \
               AND ($3::text IS NULL OR status = $3) \
               AND ($4::text IS NULL OR campaign_id = $4) \
               AND ($5::text IS NULL OR owner_user_id = $5) \
               AND ($6::text IS NULL OR code ILIKE '%' || $6 || '%' OR label ILIKE '%' || $6 || '%') \
             ORDER BY created_at DESC, id DESC LIMIT $7 OFFSET $8"
        );
        let rows = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(&scope.organization_id)
            .bind(filter.status.map(InviteCodeStatus::as_str))
            .bind(filter.campaign_id.as_deref())
            .bind(filter.owner_user_id.as_deref())
            .bind(filter.query.as_deref())
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;

        let total = sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*) FROM iam_invite_code
            WHERE tenant_id = $1 AND organization_id = $2
              AND ($3::text IS NULL OR status = $3)
              AND ($4::text IS NULL OR campaign_id = $4)
              AND ($5::text IS NULL OR owner_user_id = $5)
              AND ($6::text IS NULL OR code ILIKE '%' || $6 || '%' OR label ILIKE '%' || $6 || '%')
            "#,
        )
        .bind(&scope.tenant_id)
        .bind(&scope.organization_id)
        .bind(filter.status.map(InviteCodeStatus::as_str))
        .bind(filter.campaign_id.as_deref())
        .bind(filter.owner_user_id.as_deref())
        .bind(filter.query.as_deref())
        .fetch_one(&self.pool)
        .await
        .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;

        let items = rows
            .iter()
            .map(|row| invite_code_from_row(OPERATION, row))
            .collect::<Result<Vec<_>, _>>()
            .map_err(InviteDomainError::from)?;
        Ok(InviteCodePage { items, total })
    }

    async fn insert_code(
        &self,
        command: InsertInviteCodeCommand,
    ) -> Result<InviteCode, InviteDomainError> {
        const OPERATION: &str = "insert_invite_code";
        let sql = format!(
            "INSERT INTO iam_invite_code (
                id, tenant_id, organization_id, code, owner_user_id, campaign_id,
                issuer, status, max_uses, usage_count, expires_at, label,
                created_at, updated_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, 'active', $8, 0, $9, $10, $11, $11)
             RETURNING {INVITE_CODE_COLUMNS}"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&command.id)
            .bind(&command.scope.tenant_id)
            .bind(&command.scope.organization_id)
            .bind(&command.code)
            .bind(&command.owner_user_id)
            .bind(command.campaign_id.as_deref())
            .bind(command.issuer.as_str())
            .bind(command.max_uses)
            .bind(command.expires_at)
            .bind(&command.label)
            .bind(command.created_at)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| {
                if is_code_collision(&error) {
                    // A collision is a normal retryable outcome of random code
                    // generation, so it is a business rejection, not a failure.
                    InviteDomainError::rejected(InviteRejectReason::CodeMalformed)
                } else {
                    InviteRepositoryError::storage(OPERATION, error).into()
                }
            })?;
        invite_code_from_row(OPERATION, &row).map_err(Into::into)
    }

    async fn update_code_status(
        &self,
        command: UpdateInviteCodeStatusCommand,
    ) -> Result<InviteCode, InviteDomainError> {
        const OPERATION: &str = "update_invite_code_status";
        let sql = format!(
            "UPDATE iam_invite_code SET status = $3, updated_at = $4 \
             WHERE tenant_id = $1 AND id = $2 \
             RETURNING {INVITE_CODE_COLUMNS}"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&command.scope.tenant_id)
            .bind(&command.code_id)
            .bind(command.status.as_str())
            .bind(command.updated_at)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?
            .ok_or_else(|| InviteDomainError::rejected(InviteRejectReason::CodeNotFound))?;
        invite_code_from_row(OPERATION, &row).map_err(Into::into)
    }

    async fn find_campaign(
        &self,
        scope: &InviteScope,
        campaign_id: &str,
    ) -> Result<Option<InviteCampaign>, InviteDomainError> {
        const OPERATION: &str = "find_invite_campaign";
        let sql = format!(
            "SELECT {INVITE_CAMPAIGN_COLUMNS} FROM iam_invite_campaign \
             WHERE tenant_id = $1 AND id = $2 LIMIT 1"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(campaign_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        row.map(|row| invite_campaign_from_row(OPERATION, &row))
            .transpose()
            .map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collision_detection_requires_the_documented_index() {
        // `constraint()` is only populated for database errors; a protocol error
        // must never be mistaken for a code collision.
        assert!(!is_code_collision(&sqlx::Error::Protocol("dup".to_owned())));
        assert!(!is_code_collision(&sqlx::Error::RowNotFound));
    }

    #[test]
    fn collision_index_name_matches_the_migration() {
        assert_eq!("ux_iam_invite_code_tenant_code", CODE_UNIQUE_INDEX);
    }
}
