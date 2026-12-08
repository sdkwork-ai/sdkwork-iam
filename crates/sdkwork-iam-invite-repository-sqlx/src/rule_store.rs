//! Reward rule persistence.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sdkwork_iam_invite_service::{
    AdminListRewardRulesFilter, InviteDomainError, InviteRejectReason, InviteScope, RewardRule,
    RewardRuleStore, ScopedPage,
};
use sqlx::PgPool;

use crate::error::InviteRepositoryError;
use crate::rows::{reward_rule_from_row, REWARD_RULE_COLUMNS};
use crate::sql_builder::audited;

/// PostgreSQL implementation of [`RewardRuleStore`].
#[derive(Debug, Clone)]
pub struct PostgresRewardRuleStore {
    pool: PgPool,
}

impl PostgresRewardRuleStore {
    /// Builds the store over `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RewardRuleStore for PostgresRewardRuleStore {
    async fn list_effective_rules(
        &self,
        scope: &InviteScope,
        now: DateTime<Utc>,
    ) -> Result<Vec<RewardRule>, InviteDomainError> {
        const OPERATION: &str = "list_effective_reward_rules";
        // Ordering is deterministic (`created_at`, then `id`) so two engines
        // evaluating the same rules produce the same grant order.
        let sql = format!(
            "SELECT {REWARD_RULE_COLUMNS} FROM iam_invite_reward_rule \
             WHERE tenant_id = $1 AND organization_id = $2 \
               AND status = 'active' \
               AND (starts_at IS NULL OR starts_at <= $3) \
               AND (ends_at IS NULL OR ends_at > $3) \
             ORDER BY created_at ASC, id ASC"
        );
        let rows = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(&scope.organization_id)
            .bind(now)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        rows.iter()
            .map(|row| reward_rule_from_row(OPERATION, row))
            .collect::<Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    async fn list_rules_for_admin(
        &self,
        scope: &InviteScope,
        filter: &AdminListRewardRulesFilter,
        limit: i64,
        offset: i64,
    ) -> Result<ScopedPage<RewardRule>, InviteDomainError> {
        const OPERATION: &str = "list_admin_reward_rules";
        let sql = format!(
            "SELECT {REWARD_RULE_COLUMNS} FROM iam_invite_reward_rule \
             WHERE tenant_id = $1 AND organization_id = $2 \
               AND ($3::text IS NULL OR status = $3) \
               AND ($4::text IS NULL OR name ILIKE '%' || $4 || '%' \
                    OR description ILIKE '%' || $4 || '%') \
             ORDER BY created_at DESC, id DESC LIMIT $5 OFFSET $6"
        );
        let rows = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(&scope.organization_id)
            .bind(filter.status.as_deref())
            .bind(filter.query.as_deref())
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        let total = sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*) FROM iam_invite_reward_rule
            WHERE tenant_id = $1 AND organization_id = $2
              AND ($3::text IS NULL OR status = $3)
              AND ($4::text IS NULL OR name ILIKE '%' || $4 || '%'
                   OR description ILIKE '%' || $4 || '%')
            "#,
        )
        .bind(&scope.tenant_id)
        .bind(&scope.organization_id)
        .bind(filter.status.as_deref())
        .bind(filter.query.as_deref())
        .fetch_one(&self.pool)
        .await
        .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        let items = rows
            .iter()
            .map(|row| reward_rule_from_row(OPERATION, row))
            .collect::<Result<Vec<_>, _>>()
            .map_err(InviteDomainError::from)?;
        Ok(ScopedPage { items, total })
    }

    async fn find_rule(
        &self,
        scope: &InviteScope,
        rule_id: &str,
    ) -> Result<Option<RewardRule>, InviteDomainError> {
        const OPERATION: &str = "find_reward_rule";
        let sql = format!(
            "SELECT {REWARD_RULE_COLUMNS} FROM iam_invite_reward_rule \
             WHERE tenant_id = $1 AND id = $2 LIMIT 1"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(rule_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        row.map(|row| reward_rule_from_row(OPERATION, &row))
            .transpose()
            .map_err(Into::into)
    }

    async fn insert_rule(&self, rule: RewardRule) -> Result<RewardRule, InviteDomainError> {
        const OPERATION: &str = "insert_reward_rule";
        let sql = format!(
            "INSERT INTO iam_invite_reward_rule (
                id, tenant_id, organization_id, name, description, status,
                reward_type, amount, target, trigger_event, max_grants_per_inviter,
                starts_at, ends_at, metadata, created_at, updated_at
             ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8::numeric, $9, $10, $11, $12, $13, $14, $15, $15
             )
             RETURNING {REWARD_RULE_COLUMNS}"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&rule.id)
            .bind(&rule.tenant_id)
            .bind(&rule.organization_id)
            .bind(&rule.name)
            .bind(&rule.description)
            .bind(rule.status.as_str())
            .bind(rule.reward_type.as_str())
            .bind(&rule.amount)
            .bind(rule.target.as_str())
            .bind(rule.trigger.as_str())
            .bind(rule.max_grants_per_inviter)
            .bind(rule.starts_at)
            .bind(rule.ends_at)
            .bind(&rule.metadata)
            .bind(rule.created_at)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| rule_write_error(OPERATION, error))?;
        reward_rule_from_row(OPERATION, &row).map_err(Into::into)
    }

    async fn update_rule(&self, rule: RewardRule) -> Result<RewardRule, InviteDomainError> {
        const OPERATION: &str = "update_reward_rule";
        let sql = format!(
            "UPDATE iam_invite_reward_rule SET
                name = $3, description = $4, status = $5, reward_type = $6,
                amount = $7::numeric, target = $8, trigger_event = $9,
                max_grants_per_inviter = $10, starts_at = $11, ends_at = $12,
                metadata = $13, updated_at = $14
             WHERE tenant_id = $1 AND id = $2
             RETURNING {REWARD_RULE_COLUMNS}"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&rule.tenant_id)
            .bind(&rule.id)
            .bind(&rule.name)
            .bind(&rule.description)
            .bind(rule.status.as_str())
            .bind(rule.reward_type.as_str())
            .bind(&rule.amount)
            .bind(rule.target.as_str())
            .bind(rule.trigger.as_str())
            .bind(rule.max_grants_per_inviter)
            .bind(rule.starts_at)
            .bind(rule.ends_at)
            .bind(&rule.metadata)
            .bind(rule.updated_at)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| rule_write_error(OPERATION, error))?
            .ok_or_else(|| InviteDomainError::rejected(InviteRejectReason::RewardRuleInvalid))?;
        reward_rule_from_row(OPERATION, &row).map_err(Into::into)
    }

    async fn delete_rule(
        &self,
        scope: &InviteScope,
        rule_id: &str,
    ) -> Result<(), InviteDomainError> {
        const OPERATION: &str = "delete_reward_rule";
        let affected =
            sqlx::query(r#"DELETE FROM iam_invite_reward_rule WHERE tenant_id = $1 AND id = $2"#)
                .bind(&scope.tenant_id)
                .bind(rule_id)
                .execute(&self.pool)
                .await
                .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?
                .rows_affected();
        if affected == 0 {
            return Err(InviteDomainError::rejected(
                InviteRejectReason::RewardRuleInvalid,
            ));
        }
        Ok(())
    }
}

/// Maps a rule write failure.
///
/// The `amount > 0` check and the window check are the operator-facing
/// validation the console must report as a business rejection, not a 500.
fn rule_write_error(operation: &'static str, error: sqlx::Error) -> InviteDomainError {
    let constraint = error
        .as_database_error()
        .and_then(|database_error| database_error.constraint());
    if let Some(constraint) = constraint {
        if constraint == "ck_iam_invite_reward_rule_amount"
            || constraint == "ck_iam_invite_reward_rule_window"
            || constraint == "ck_iam_invite_reward_rule_status"
            || constraint == "ck_iam_invite_reward_rule_target"
            || constraint == "ck_iam_invite_reward_rule_trigger"
            || constraint == "ck_iam_invite_reward_rule_cap"
        {
            return InviteDomainError::rejected(InviteRejectReason::RewardRuleInvalid);
        }
    }
    InviteRepositoryError::storage(operation, error).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_errors_stay_retryable() {
        let error = rule_write_error("insert_reward_rule", sqlx::Error::Protocol("x".to_owned()));
        assert!(error.is_retryable());
    }
}
