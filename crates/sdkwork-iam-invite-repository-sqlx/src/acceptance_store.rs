//! Atomic invite acceptance.
//!
//! Acceptance is the only multi-write invite operation, and getting it wrong
//! loses money in both directions: a lost binding loses attribution, and a
//! double-committed usage counter oversells a capped code.
//!
//! The whole operation runs in one transaction that, in order:
//!
//! 1. locks the invite code row (`SELECT … FOR UPDATE`) so a concurrent
//!    acceptance for the same code waits instead of racing the usage cap;
//! 2. re-checks status, expiry, and capacity **inside** the transaction, because
//!    the check the caller already did happened outside it;
//! 3. inserts the binding through the unique invitee index, so two concurrent
//!    acceptances by the same invitee settle to one binding;
//! 4. increments the code usage counter and, when the code belongs to a
//!    campaign, the campaign counter;
//! 5. inserts the pending grants.
//!
//! Steps 3–5 are skipped when a binding already exists for the same inviter
//! (idempotent retry), and rejected when it exists for a different one.

use async_trait::async_trait;
use sdkwork_iam_invite_service::{
    AcceptInviteAtomicallyCommand, AcceptInviteAtomicallyResult, InviteAcceptanceStore,
    InviteDomainError, InviteRejectReason,
};
use sqlx::{PgPool, Postgres, Row, Transaction};

use crate::error::InviteRepositoryError;
use crate::rows::{
    invite_binding_from_row, reward_grant_from_row, INVITE_BINDING_COLUMNS, REWARD_GRANT_COLUMNS,
};
use crate::sql_builder::audited;

/// Unique index that reports a duplicate invitee binding.
const BINDING_UNIQUE_INDEX: &str = "ux_iam_invite_binding_invitee";

/// PostgreSQL implementation of [`InviteAcceptanceStore`].
#[derive(Debug, Clone)]
pub struct PostgresInviteAcceptanceStore {
    pool: PgPool,
}

impl PostgresInviteAcceptanceStore {
    /// Builds the store over `pool`.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl InviteAcceptanceStore for PostgresInviteAcceptanceStore {
    async fn accept_invite_atomically(
        &self,
        command: AcceptInviteAtomicallyCommand,
    ) -> Result<AcceptInviteAtomicallyResult, InviteDomainError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| InviteRepositoryError::storage("accept_invite_begin", error))?;

        let outcome = accept_within(&mut tx, &command).await?;
        tx.commit()
            .await
            .map_err(|error| InviteRepositoryError::storage("accept_invite_commit", error))?;
        Ok(outcome)
    }
}

async fn accept_within(
    tx: &mut Transaction<'_, Postgres>,
    command: &AcceptInviteAtomicallyCommand,
) -> Result<AcceptInviteAtomicallyResult, InviteDomainError> {
    const LOCK_OPERATION: &str = "accept_invite_lock_code";

    // Lock the code row first. Every acceptance for one code serializes here, so
    // the capacity check below cannot be overtaken by a concurrent request.
    let code_row = sqlx::query(
        r#"
        SELECT id, status, max_uses, usage_count, expires_at, owner_user_id, campaign_id
        FROM iam_invite_code
        WHERE tenant_id = $1 AND code = $2
        FOR UPDATE
        "#,
    )
    .bind(&command.scope.tenant_id)
    .bind(&command.code)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| InviteRepositoryError::storage(LOCK_OPERATION, error))?
    .ok_or_else(|| InviteDomainError::rejected(InviteRejectReason::CodeNotFound))?;

    let status: String = code_row
        .try_get("status")
        .map_err(|_| InviteRepositoryError::decode(LOCK_OPERATION, "status"))?;
    if status != "active" {
        return Err(InviteDomainError::rejected(
            InviteRejectReason::CodeInactive,
        ));
    }
    let max_uses: i64 = code_row
        .try_get("max_uses")
        .map_err(|_| InviteRepositoryError::decode(LOCK_OPERATION, "max_uses"))?;
    let usage_count: i64 = code_row
        .try_get("usage_count")
        .map_err(|_| InviteRepositoryError::decode(LOCK_OPERATION, "usage_count"))?;
    let expires_at: Option<chrono::DateTime<chrono::Utc>> = code_row
        .try_get("expires_at")
        .map_err(|_| InviteRepositoryError::decode(LOCK_OPERATION, "expires_at"))?;
    if expires_at.is_some_and(|expires_at| expires_at <= command.accepted_at) {
        return Err(InviteDomainError::rejected(
            InviteRejectReason::CodeInactive,
        ));
    }

    // Idempotency check inside the transaction: an existing binding for the same
    // inviter is a success with no new side effects.
    if let Some(existing) = load_binding(tx, command).await? {
        let inviter_user_id: String = existing
            .try_get("inviter_user_id")
            .map_err(|_| InviteRepositoryError::decode("accept_invite_load_binding", "inviter"))?;
        if inviter_user_id == command.binding.inviter_user_id {
            return Ok(AcceptInviteAtomicallyResult {
                binding: invite_binding_from_row("accept_invite_load_binding", &existing)?,
                already_bound: true,
                grants: Vec::new(),
            });
        }
        return Err(InviteDomainError::rejected(
            InviteRejectReason::BoundToAnotherInviter,
        ));
    }

    if max_uses > 0 && usage_count >= max_uses {
        return Err(InviteDomainError::rejected(
            InviteRejectReason::UsageLimitReached,
        ));
    }

    let campaign_id: Option<String> = code_row
        .try_get("campaign_id")
        .map_err(|_| InviteRepositoryError::decode(LOCK_OPERATION, "campaign_id"))?;
    if let Some(campaign_id) = campaign_id.as_deref() {
        claim_campaign_capacity(tx, command, campaign_id).await?;
    }

    // The unique invitee index is the last line of defence: two transactions
    // that both passed the check above cannot both insert.
    let binding_sql = format!(
        "INSERT INTO iam_invite_binding (
            id, tenant_id, organization_id, invitee_user_id, inviter_user_id,
            code, campaign_id, channel, status, bound_at, created_at, updated_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'bound', $9, $9, $9)
         RETURNING {INVITE_BINDING_COLUMNS}"
    );
    let binding_row = sqlx::query(audited(binding_sql.clone()))
        .bind(&command.binding.id)
        .bind(&command.scope.tenant_id)
        .bind(&command.scope.organization_id)
        .bind(&command.invitee_user_id)
        .bind(&command.binding.inviter_user_id)
        .bind(&command.code)
        .bind(command.binding.campaign_id.as_deref())
        .bind(&command.channel)
        .bind(command.binding.bound_at)
        .fetch_one(&mut **tx)
        .await
        .map_err(|error| binding_insert_error(error))?;

    // The CHECK constraint `ck_iam_invite_code_usage_within_limit` also guards
    // this UPDATE, so the cap holds even if the read above were stale.
    sqlx::query(
        r#"
        UPDATE iam_invite_code
        SET usage_count = usage_count + 1, updated_at = $3
        WHERE tenant_id = $1 AND code = $2
        "#,
    )
    .bind(&command.scope.tenant_id)
    .bind(&command.code)
    .bind(command.accepted_at)
    .execute(&mut **tx)
    .await
    .map_err(|error| {
        if is_check_violation(&error, "ck_iam_invite_code_usage_within_limit") {
            InviteDomainError::rejected(InviteRejectReason::UsageLimitReached)
        } else {
            InviteRepositoryError::storage("accept_invite_increment_usage", error).into()
        }
    })?;

    let mut grants = Vec::with_capacity(command.grants.len());
    if !command.grants.is_empty() {
        let grant_sql = format!(
            "INSERT INTO iam_invite_reward_grant (
                id, tenant_id, organization_id, binding_id, rule_id,
                beneficiary_user_id, target, reward_type, amount, status,
                attempt_count, created_at, updated_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::numeric, 'pending', 0, $10, $10)
             ON CONFLICT (binding_id, rule_id, target) DO NOTHING
             RETURNING {REWARD_GRANT_COLUMNS}"
        );
        for grant in &command.grants {
            if let Some(row) = sqlx::query(audited(grant_sql.clone()))
                .bind(&grant.id)
                .bind(&command.scope.tenant_id)
                .bind(&command.scope.organization_id)
                .bind(&command.binding.id)
                .bind(&grant.rule_id)
                .bind(&grant.beneficiary_user_id)
                .bind(grant.target.as_str())
                .bind(&grant.reward_type)
                .bind(&grant.amount)
                .bind(grant.created_at)
                .fetch_optional(&mut **tx)
                .await
                .map_err(|error| InviteRepositoryError::storage("accept_invite_grant", error))?
            {
                grants.push(reward_grant_from_row("accept_invite_grant", &row)?);
            }
        }
    }

    Ok(AcceptInviteAtomicallyResult {
        binding: invite_binding_from_row("accept_invite_binding", &binding_row)?,
        already_bound: false,
        grants,
    })
}

async fn load_binding(
    tx: &mut Transaction<'_, Postgres>,
    command: &AcceptInviteAtomicallyCommand,
) -> Result<Option<sqlx::postgres::PgRow>, InviteDomainError> {
    const OPERATION: &str = "accept_invite_load_binding";
    let sql = format!(
        "SELECT {INVITE_BINDING_COLUMNS} FROM iam_invite_binding \
         WHERE tenant_id = $1 AND organization_id = $2 AND invitee_user_id = $3 LIMIT 1"
    );
    sqlx::query(audited(sql.clone()))
        .bind(&command.scope.tenant_id)
        .bind(&command.scope.organization_id)
        .bind(&command.invitee_user_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|error| InviteRepositoryError::storage(OPERATION, error).into())
}

/// Reserves one campaign acceptance, honouring the campaign's own cap.
async fn claim_campaign_capacity(
    tx: &mut Transaction<'_, Postgres>,
    command: &AcceptInviteAtomicallyCommand,
    campaign_id: &str,
) -> Result<(), InviteDomainError> {
    const OPERATION: &str = "accept_invite_claim_campaign";
    let campaign = sqlx::query(
        r#"
        SELECT status, starts_at, ends_at, max_acceptances, accepted_count
        FROM iam_invite_campaign
        WHERE tenant_id = $1 AND id = $2
        FOR UPDATE
        "#,
    )
    .bind(&command.scope.tenant_id)
    .bind(campaign_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;

    let Some(campaign) = campaign else {
        // A code may outlive its campaign row; the absence of a campaign cannot
        // retroactively reject a code the operator still shows as active.
        return Ok(());
    };

    let status: String = campaign
        .try_get("status")
        .map_err(|_| InviteRepositoryError::decode(OPERATION, "status"))?;
    if status != "active" {
        return Err(InviteDomainError::rejected(
            InviteRejectReason::CampaignNotActive,
        ));
    }
    let starts_at: Option<chrono::DateTime<chrono::Utc>> = campaign
        .try_get("starts_at")
        .map_err(|_| InviteRepositoryError::decode(OPERATION, "starts_at"))?;
    let ends_at: Option<chrono::DateTime<chrono::Utc>> = campaign
        .try_get("ends_at")
        .map_err(|_| InviteRepositoryError::decode(OPERATION, "ends_at"))?;
    let now = command.accepted_at;
    if starts_at.is_some_and(|starts_at| starts_at > now)
        || ends_at.is_some_and(|ends_at| ends_at <= now)
    {
        return Err(InviteDomainError::rejected(
            InviteRejectReason::CampaignNotActive,
        ));
    }
    let max_acceptances: i64 = campaign
        .try_get("max_acceptances")
        .map_err(|_| InviteRepositoryError::decode(OPERATION, "max_acceptances"))?;
    let accepted_count: i64 = campaign
        .try_get("accepted_count")
        .map_err(|_| InviteRepositoryError::decode(OPERATION, "accepted_count"))?;
    if max_acceptances > 0 && accepted_count >= max_acceptances {
        return Err(InviteDomainError::rejected(
            InviteRejectReason::CampaignNotActive,
        ));
    }

    sqlx::query(
        r#"
        UPDATE iam_invite_campaign
        SET accepted_count = accepted_count + 1, updated_at = $3
        WHERE tenant_id = $1 AND id = $2
        "#,
    )
    .bind(&command.scope.tenant_id)
    .bind(campaign_id)
    .bind(now)
    .execute(&mut **tx)
    .await
    .map_err(|error| InviteRepositoryError::storage(OPERATION, error))?;
    Ok(())
}

fn is_check_violation(error: &sqlx::Error, constraint: &str) -> bool {
    error
        .as_database_error()
        .and_then(|database_error| database_error.constraint())
        .is_some_and(|violated| violated == constraint)
}

fn binding_insert_error(error: sqlx::Error) -> InviteDomainError {
    if error
        .as_database_error()
        .and_then(|database_error| database_error.constraint())
        .is_some_and(|constraint| constraint == BINDING_UNIQUE_INDEX)
    {
        // The concurrent winner committed first; the caller retries its read and
        // sees the same inviter as an idempotent success.
        return InviteDomainError::rejected(InviteRejectReason::AlreadyBound);
    }
    InviteRepositoryError::storage("accept_invite_insert_binding", error).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_unique_index_name_matches_the_migration() {
        assert_eq!("ux_iam_invite_binding_invitee", BINDING_UNIQUE_INDEX);
    }

    #[test]
    fn protocol_errors_are_not_mistaken_for_constraint_violations() {
        let error = sqlx::Error::Protocol("boom".to_owned());
        assert!(!is_check_violation(
            &error,
            "ck_iam_invite_code_usage_within_limit"
        ));
        let domain = binding_insert_error(sqlx::Error::RowNotFound);
        assert!(
            domain.is_retryable(),
            "a non-constraint failure is retryable"
        );
    }
}
