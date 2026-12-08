//! Reward grant ledger persistence.
//!
//! Every state change is a compare-and-set on the current status, so two
//! dispatchers (or a dispatcher and an operator) can never both apply the same
//! transition. A lost race returns a business rejection rather than silently
//! overwriting the winner.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sdkwork_iam_invite_service::{
    InsertRewardGrantCommand, InviteDomainError, InviteRejectReason, InviteScope,
    ListRewardGrantsFilter, RewardGrant, RewardGrantStatus, RewardGrantStore, ScopedPage,
};
use sqlx::PgPool;

use crate::error::InviteRepositoryError;
use crate::rows::{reward_grant_from_row, REWARD_GRANT_COLUMNS};
use crate::sql_builder::audited;

/// PostgreSQL implementation of [`RewardGrantStore`].
#[derive(Debug, Clone)]
pub struct PostgresRewardGrantStore {
    pool: PgPool,
}

impl PostgresRewardGrantStore {
    /// Builds the store over `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RewardGrantStore for PostgresRewardGrantStore {
    async fn find_grant(
        &self,
        scope: &InviteScope,
        grant_id: &str,
    ) -> Result<Option<RewardGrant>, InviteDomainError> {
        const OPERATION: &str = "find_reward_grant";
        let sql = format!(
            "SELECT {REWARD_GRANT_COLUMNS} FROM iam_invite_reward_grant \
             WHERE tenant_id = $1 AND id = $2 LIMIT 1"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(grant_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        row.map(|row| reward_grant_from_row(OPERATION, &row))
            .transpose()
            .map_err(Into::into)
    }

    async fn insert_grant(
        &self,
        scope: &InviteScope,
        binding_id: &str,
        command: InsertRewardGrantCommand,
    ) -> Result<RewardGrant, InviteDomainError> {
        const OPERATION: &str = "insert_reward_grant";
        let sql = format!(
            "INSERT INTO iam_invite_reward_grant (
                id, tenant_id, organization_id, binding_id, rule_id,
                beneficiary_user_id, target, reward_type, amount, status,
                attempt_count, created_at, updated_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::numeric, 'pending', 0, $10, $10)
             ON CONFLICT (binding_id, rule_id, target) DO NOTHING
             RETURNING {REWARD_GRANT_COLUMNS}"
        );
        let grant = command.grant;
        let row = sqlx::query(audited(sql.clone()))
            .bind(&grant.id)
            .bind(&scope.tenant_id)
            .bind(&scope.organization_id)
            .bind(binding_id)
            .bind(&grant.rule_id)
            .bind(&grant.beneficiary_user_id)
            .bind(grant.target.as_str())
            .bind(&grant.reward_type)
            .bind(&grant.amount)
            .bind(grant.created_at)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| {
                if is_amount_violation(&error) {
                    InviteDomainError::rejected(InviteRejectReason::RewardRuleInvalid)
                } else {
                    InviteRepositoryError::storage(OPERATION, error).into()
                }
            })?;

        match row {
            Some(row) => reward_grant_from_row(OPERATION, &row).map_err(Into::into),
            None => {
                // The unique index already holds this (binding, rule, target):
                // load and return it so a retried acceptance is idempotent.
                let existing = sqlx::query(audited(format!(
                    "SELECT {REWARD_GRANT_COLUMNS} FROM iam_invite_reward_grant \
                     WHERE tenant_id = $1 AND binding_id = $2 AND rule_id = $3 AND target = $4 \
                     LIMIT 1"
                )))
                .bind(&scope.tenant_id)
                .bind(binding_id)
                .bind(&grant.rule_id)
                .bind(grant.target.as_str())
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
                existing
                    .map(|row| reward_grant_from_row(OPERATION, &row))
                    .transpose()
                    .map_err(InviteDomainError::from)?
                    .ok_or_else(|| {
                        InviteDomainError::infrastructure(
                            OPERATION,
                            std::io::Error::other("grant row is neither inserted nor found"),
                        )
                    })
            }
        }
    }

    async fn list_grants(
        &self,
        scope: &InviteScope,
        filter: &ListRewardGrantsFilter,
        limit: i64,
        offset: i64,
    ) -> Result<ScopedPage<RewardGrant>, InviteDomainError> {
        const OPERATION: &str = "list_reward_grants";
        let sql = format!(
            "SELECT {REWARD_GRANT_COLUMNS} FROM iam_invite_reward_grant \
             WHERE tenant_id = $1 AND organization_id = $2 \
               AND ($3::text IS NULL OR beneficiary_user_id = $3) \
               AND ($4::text IS NULL OR binding_id = $4) \
               AND ($5::text IS NULL OR status = $5) \
             ORDER BY created_at DESC, id DESC LIMIT $6 OFFSET $7"
        );
        let rows = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(&scope.organization_id)
            .bind(filter.beneficiary_user_id.as_deref())
            .bind(filter.binding_id.as_deref())
            .bind(filter.status.map(RewardGrantStatus::as_str))
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        let total = sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*) FROM iam_invite_reward_grant
            WHERE tenant_id = $1 AND organization_id = $2
              AND ($3::text IS NULL OR beneficiary_user_id = $3)
              AND ($4::text IS NULL OR binding_id = $4)
              AND ($5::text IS NULL OR status = $5)
            "#,
        )
        .bind(&scope.tenant_id)
        .bind(&scope.organization_id)
        .bind(filter.beneficiary_user_id.as_deref())
        .bind(filter.binding_id.as_deref())
        .bind(filter.status.map(RewardGrantStatus::as_str))
        .fetch_one(&self.pool)
        .await
        .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        let items = rows
            .iter()
            .map(|row| reward_grant_from_row(OPERATION, row))
            .collect::<Result<Vec<_>, _>>()
            .map_err(InviteDomainError::from)?;
        Ok(ScopedPage { items, total })
    }

    async fn count_grants_per_rule_for_beneficiary(
        &self,
        scope: &InviteScope,
        beneficiary_user_id: &str,
        rule_ids: &[String],
    ) -> Result<Vec<(String, i64)>, InviteDomainError> {
        const OPERATION: &str = "count_reward_grants_per_rule";
        if rule_ids.is_empty() {
            return Ok(Vec::new());
        }
        // A zero count is returned for a rule with no grants, because the policy
        // provider compares against the cap and a missing entry must read as 0,
        // not as "unknown". `unnest` keeps this one round trip for any rule count.
        let rows = sqlx::query_as::<_, (String, i64)>(
            r#"
            SELECT requested.rule_id, COALESCE(counted.total, 0)
            FROM unnest($3::text[]) AS requested(rule_id)
            LEFT JOIN (
                SELECT rule_id, COUNT(*) AS total
                FROM iam_invite_reward_grant
                WHERE tenant_id = $1 AND organization_id = $2
                  AND beneficiary_user_id = $4
                  AND rule_id = ANY($3::text[])
                GROUP BY rule_id
            ) AS counted ON counted.rule_id = requested.rule_id
            "#,
        )
        .bind(&scope.tenant_id)
        .bind(&scope.organization_id)
        .bind(rule_ids)
        .bind(beneficiary_user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
        Ok(rows)
    }

    async fn transition_grant(
        &self,
        scope: &InviteScope,
        grant_id: &str,
        expected: RewardGrantStatus,
        next: RewardGrantStatus,
        external_reference: Option<String>,
        last_error: Option<String>,
        updated_at: DateTime<Utc>,
    ) -> Result<RewardGrant, InviteDomainError> {
        const OPERATION: &str = "transition_reward_grant";
        // The domain state machine is re-checked here so a caller that bypassed
        // it (an operator tool, a worker, a future RPC) cannot write an
        // undocumented transition.
        if !expected.can_transition_to(next) {
            return Err(InviteDomainError::rejected(
                InviteRejectReason::RewardRuleInvalid,
            ));
        }
        let sql = format!(
            "UPDATE iam_invite_reward_grant SET
                status = $4,
                external_reference = COALESCE($5, external_reference),
                last_error = $6,
                settled_at = CASE WHEN $4 = 'settled' THEN $7 ELSE settled_at END,
                updated_at = $7
             WHERE tenant_id = $1 AND id = $2 AND status = $3
             RETURNING {REWARD_GRANT_COLUMNS}"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(grant_id)
            .bind(expected.as_str())
            .bind(next.as_str())
            .bind(external_reference.as_deref())
            .bind(last_error.as_deref())
            .bind(updated_at)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;

        match row {
            Some(row) => reward_grant_from_row(OPERATION, &row).map_err(Into::into),
            None => {
                // Either the grant is gone or another writer moved it first. A
                // lost compare-and-set is reported as a conflict so the caller
                // re-reads instead of assuming its transition applied.
                let exists = sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM iam_invite_reward_grant \
                     WHERE tenant_id = $1 AND id = $2",
                )
                .bind(&scope.tenant_id)
                .bind(grant_id)
                .fetch_one(&self.pool)
                .await
                .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
                if exists == 0 {
                    return Err(InviteDomainError::rejected(
                        InviteRejectReason::RewardRuleInvalid,
                    ));
                }
                Err(InviteDomainError::infrastructure(
                    OPERATION,
                    std::io::Error::other("reward grant was concurrently transitioned"),
                ))
            }
        }
    }

    async fn record_dispatch_attempt(
        &self,
        scope: &InviteScope,
        grant_id: &str,
        last_error: Option<String>,
        updated_at: DateTime<Utc>,
    ) -> Result<RewardGrant, InviteDomainError> {
        const OPERATION: &str = "record_reward_grant_attempt";
        let sql = format!(
            "UPDATE iam_invite_reward_grant SET
                attempt_count = attempt_count + 1,
                last_error = COALESCE($3, last_error),
                updated_at = $4
             WHERE tenant_id = $1 AND id = $2
             RETURNING {REWARD_GRANT_COLUMNS}"
        );
        let row = sqlx::query(audited(sql.clone()))
            .bind(&scope.tenant_id)
            .bind(grant_id)
            .bind(last_error.as_deref())
            .bind(updated_at)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?
            .ok_or_else(|| InviteDomainError::rejected(InviteRejectReason::RewardRuleInvalid))?;
        reward_grant_from_row(OPERATION, &row).map_err(Into::into)
    }
}

fn is_amount_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|database_error| database_error.constraint())
        .is_some_and(|constraint| constraint == "ck_iam_invite_reward_grant_amount")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_errors_are_not_amount_violations() {
        assert!(!is_amount_violation(&sqlx::Error::Protocol("x".to_owned())));
    }
}
