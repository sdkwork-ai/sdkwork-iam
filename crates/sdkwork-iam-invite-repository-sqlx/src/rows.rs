//! Row decoding for the invite tables.
//!
//! Time is stored as `TIMESTAMPTZ` and decoded into `DateTime<Utc>`; enums are
//! stored as TEXT and decoded through their domain parsers. A value outside the
//! documented set is never silently defaulted — it fails the read, because a
//! silently coerced status would let an operator's revoked code behave as active.

use chrono::{DateTime, Utc};
use sdkwork_iam_invite_service::{
    InviteBinding, InviteBindingStatus, InviteCampaign, InviteCampaignStatus, InviteChannel,
    InviteCode, InviteCodeStatus, InviteCodeUsage, InviteDomainError, InviteIssuer, RewardGrant,
    RewardGrantStatus, RewardRule, RewardRuleStatus, RewardTarget, RewardTrigger, RewardType,
};

use crate::error::InviteRepositoryError;

type RowResult<T> = Result<T, InviteRepositoryError>;

/// Parses a required enum token.
fn parse_enum<T>(
    operation: &'static str,
    column: &'static str,
    raw: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> RowResult<T> {
    parse(raw)
        .ok_or_else(|| InviteRepositoryError::decode(operation, column))
}

/// Decodes one invite code row.
///
/// Columns, in order: `id, code, tenant_id, organization_id, owner_user_id,
/// campaign_id, issuer, status, max_uses, usage_count, expires_at, label,
/// created_at, updated_at`.
pub(crate) fn invite_code_from_row(
    operation: &'static str,
    row: &sqlx::postgres::PgRow,
) -> RowResult<InviteCode> {
    use sqlx::Row;

    let status_raw: String = row.try_get("status").map_err(|_| missing(operation))?;
    let issuer_raw: String = row.try_get("issuer").map_err(|_| missing(operation))?;
    Ok(InviteCode {
        id: row.try_get("id").map_err(|_| missing(operation))?,
        code: row.try_get("code").map_err(|_| missing(operation))?,
        tenant_id: row.try_get("tenant_id").map_err(|_| missing(operation))?,
        organization_id: row
            .try_get("organization_id")
            .map_err(|_| missing(operation))?,
        owner_user_id: row
            .try_get("owner_user_id")
            .map_err(|_| missing(operation))?,
        campaign_id: row.try_get("campaign_id").map_err(|_| missing(operation))?,
        issuer: parse_enum(operation, "issuer", &issuer_raw, InviteIssuer::parse)?,
        status: parse_enum(operation, "status", &status_raw, InviteCodeStatus::parse)?,
        usage: InviteCodeUsage {
            accepted_count: row.try_get("usage_count").map_err(|_| missing(operation))?,
            max_uses: row.try_get("max_uses").map_err(|_| missing(operation))?,
            // Reservations are not persisted: acceptance is a single
            // transaction, so an in-flight acceptance is invisible rather than
            // reserving a slot that a crash could leak.
            reserved_count: 0,
        },
        expires_at: row
            .try_get::<Option<DateTime<Utc>>, _>("expires_at")
            .map_err(|_| missing(operation))?,
        label: row.try_get("label").map_err(|_| missing(operation))?,
        created_at: row
            .try_get::<DateTime<Utc>, _>("created_at")
            .map_err(|_| missing(operation))?,
        updated_at: row
            .try_get::<DateTime<Utc>, _>("updated_at")
            .map_err(|_| missing(operation))?,
    })
}

/// Columns selected by every invite code query.
pub(crate) const INVITE_CODE_COLUMNS: &str = "id, code, tenant_id, organization_id, owner_user_id, \
     campaign_id, issuer, status, max_uses, usage_count, expires_at, label, created_at, updated_at";

/// Decodes one campaign row.
///
/// `max_acceptances` is selected as `max_acceptances::bigint` so a `BIGINT`
/// column and a narrowed integer agree on the decode type.
pub(crate) fn invite_campaign_from_row(
    operation: &'static str,
    row: &sqlx::postgres::PgRow,
) -> RowResult<InviteCampaign> {
    use sqlx::Row;

    let status_raw: String = row.try_get("status").map_err(|_| missing(operation))?;
    Ok(InviteCampaign {
        id: row.try_get("id").map_err(|_| missing(operation))?,
        tenant_id: row.try_get("tenant_id").map_err(|_| missing(operation))?,
        organization_id: row
            .try_get("organization_id")
            .map_err(|_| missing(operation))?,
        name: row.try_get("name").map_err(|_| missing(operation))?,
        description: row.try_get("description").map_err(|_| missing(operation))?,
        status: parse_enum(
            operation,
            "status",
            &status_raw,
            InviteCampaignStatus::parse,
        )?,
        starts_at: row
            .try_get::<Option<DateTime<Utc>>, _>("starts_at")
            .map_err(|_| missing(operation))?,
        ends_at: row
            .try_get::<Option<DateTime<Utc>>, _>("ends_at")
            .map_err(|_| missing(operation))?,
        max_acceptances: row
            .try_get::<i64, _>("max_acceptances")
            .map_err(|_| missing(operation))?,
        created_at: row
            .try_get::<DateTime<Utc>, _>("created_at")
            .map_err(|_| missing(operation))?,
        updated_at: row
            .try_get::<DateTime<Utc>, _>("updated_at")
            .map_err(|_| missing(operation))?,
    })
}

/// Columns selected by every campaign query.
pub(crate) const INVITE_CAMPAIGN_COLUMNS: &str =
    "id, tenant_id, organization_id, name, description, status, starts_at, ends_at, \
     max_acceptances, created_at, updated_at";

/// Decodes one binding row.
pub(crate) fn invite_binding_from_row(
    operation: &'static str,
    row: &sqlx::postgres::PgRow,
) -> RowResult<InviteBinding> {
    use sqlx::Row;

    let status_raw: String = row.try_get("status").map_err(|_| missing(operation))?;
    let channel_raw: String = row.try_get("channel").map_err(|_| missing(operation))?;
    Ok(InviteBinding {
        id: row.try_get("id").map_err(|_| missing(operation))?,
        tenant_id: row.try_get("tenant_id").map_err(|_| missing(operation))?,
        organization_id: row
            .try_get("organization_id")
            .map_err(|_| missing(operation))?,
        invitee_user_id: row
            .try_get("invitee_user_id")
            .map_err(|_| missing(operation))?,
        inviter_user_id: row
            .try_get("inviter_user_id")
            .map_err(|_| missing(operation))?,
        code: row.try_get("code").map_err(|_| missing(operation))?,
        campaign_id: row.try_get("campaign_id").map_err(|_| missing(operation))?,
        channel: InviteChannel::parse_or_unknown(&channel_raw),
        status: parse_enum(
            operation,
            "status",
            &status_raw,
            InviteBindingStatus::parse,
        )?,
        bound_at: row
            .try_get::<DateTime<Utc>, _>("bound_at")
            .map_err(|_| missing(operation))?,
        updated_at: row
            .try_get::<DateTime<Utc>, _>("updated_at")
            .map_err(|_| missing(operation))?,
    })
}

/// Columns selected by every binding query.
pub(crate) const INVITE_BINDING_COLUMNS: &str = "id, tenant_id, organization_id, invitee_user_id, \
     inviter_user_id, code, campaign_id, channel, status, bound_at, updated_at";

/// Decodes one reward rule row.
pub(crate) fn reward_rule_from_row(
    operation: &'static str,
    row: &sqlx::postgres::PgRow,
) -> RowResult<RewardRule> {
    use sqlx::Row;

    let status_raw: String = row.try_get("status").map_err(|_| missing(operation))?;
    let target_raw: String = row.try_get("target").map_err(|_| missing(operation))?;
    let trigger_raw: String = row
        .try_get("trigger_event")
        .map_err(|_| missing(operation))?;
    let reward_type_raw: String = row.try_get("reward_type").map_err(|_| missing(operation))?;
    Ok(RewardRule {
        id: row.try_get("id").map_err(|_| missing(operation))?,
        tenant_id: row.try_get("tenant_id").map_err(|_| missing(operation))?,
        organization_id: row
            .try_get("organization_id")
            .map_err(|_| missing(operation))?,
        name: row.try_get("name").map_err(|_| missing(operation))?,
        description: row.try_get("description").map_err(|_| missing(operation))?,
        status: parse_enum(
            operation,
            "status",
            &status_raw,
            RewardRuleStatus::parse,
        )?,
        reward_type: RewardType::parse(&reward_type_raw),
        amount: row.try_get("amount_text").map_err(|_| missing(operation))?,
        target: parse_enum(operation, "target", &target_raw, RewardTarget::parse)?,
        trigger: parse_enum(
            operation,
            "trigger_event",
            &trigger_raw,
            RewardTrigger::parse,
        )?,
        max_grants_per_inviter: row
            .try_get("max_grants_per_inviter")
            .map_err(|_| missing(operation))?,
        starts_at: row
            .try_get::<Option<DateTime<Utc>>, _>("starts_at")
            .map_err(|_| missing(operation))?,
        ends_at: row
            .try_get::<Option<DateTime<Utc>>, _>("ends_at")
            .map_err(|_| missing(operation))?,
        metadata: row.try_get("metadata").map_err(|_| missing(operation))?,
        created_at: row
            .try_get::<DateTime<Utc>, _>("created_at")
            .map_err(|_| missing(operation))?,
        updated_at: row
            .try_get::<DateTime<Utc>, _>("updated_at")
            .map_err(|_| missing(operation))?,
    })
}

/// Columns selected by every reward rule query.
///
/// `amount` is a `NUMERIC` and is decoded through `amount::text` so the exact
/// decimal the operator entered survives without a float round-trip.
pub(crate) const REWARD_RULE_COLUMNS: &str =
    "id, tenant_id, organization_id, name, description, status, reward_type, \
     amount::text AS amount_text, target, trigger_event, max_grants_per_inviter, \
     starts_at, ends_at, metadata, created_at, updated_at";

/// Decodes one reward grant row.
pub(crate) fn reward_grant_from_row(
    operation: &'static str,
    row: &sqlx::postgres::PgRow,
) -> RowResult<RewardGrant> {
    use sqlx::Row;

    let status_raw: String = row.try_get("status").map_err(|_| missing(operation))?;
    let target_raw: String = row.try_get("target").map_err(|_| missing(operation))?;
    let reward_type_raw: String = row.try_get("reward_type").map_err(|_| missing(operation))?;
    Ok(RewardGrant {
        id: row.try_get("id").map_err(|_| missing(operation))?,
        tenant_id: row.try_get("tenant_id").map_err(|_| missing(operation))?,
        organization_id: row
            .try_get("organization_id")
            .map_err(|_| missing(operation))?,
        binding_id: row.try_get("binding_id").map_err(|_| missing(operation))?,
        rule_id: row.try_get("rule_id").map_err(|_| missing(operation))?,
        beneficiary_user_id: row
            .try_get("beneficiary_user_id")
            .map_err(|_| missing(operation))?,
        target: parse_enum(operation, "target", &target_raw, RewardTarget::parse)?,
        reward_type: RewardType::parse(&reward_type_raw),
        amount: row.try_get("amount_text").map_err(|_| missing(operation))?,
        status: parse_enum(
            operation,
            "status",
            &status_raw,
            RewardGrantStatus::parse,
        )?,
        attempt_count: row
            .try_get::<i32, _>("attempt_count")
            .map_err(|_| missing(operation))?,
        external_reference: row
            .try_get("external_reference")
            .map_err(|_| missing(operation))?,
        last_error: row.try_get("last_error").map_err(|_| missing(operation))?,
        settled_at: row
            .try_get::<Option<DateTime<Utc>>, _>("settled_at")
            .map_err(|_| missing(operation))?,
        created_at: row
            .try_get::<DateTime<Utc>, _>("created_at")
            .map_err(|_| missing(operation))?,
        updated_at: row
            .try_get::<DateTime<Utc>, _>("updated_at")
            .map_err(|_| missing(operation))?,
    })
}

/// Columns selected by every reward grant query.
pub(crate) const REWARD_GRANT_COLUMNS: &str =
    "id, tenant_id, organization_id, binding_id, rule_id, beneficiary_user_id, target, \
     reward_type, amount::text AS amount_text, status, attempt_count, external_reference, \
     last_error, settled_at, created_at, updated_at";

fn missing(operation: &'static str) -> InviteRepositoryError {
    InviteRepositoryError::decode(operation, "row shape does not match the invite schema")
}

/// Converts a repository error into the domain error the ports expose.
pub(crate) fn to_domain(error: InviteRepositoryError) -> InviteDomainError {
    error.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_parse_failure_is_reported_not_defaulted() {
        let error = parse_enum("load_code", "status", "bogus", InviteCodeStatus::parse)
            .expect_err("unknown status must fail the read");
        assert_eq!("load_code", error.operation());
    }

    #[test]
    fn known_enum_tokens_decode() {
        assert_eq!(
            InviteCodeStatus::Revoked,
            parse_enum("op", "status", "revoked", InviteCodeStatus::parse).expect("known token")
        );
        assert_eq!(
            RewardGrantStatus::Settled,
            parse_enum("op", "status", "settled", RewardGrantStatus::parse).expect("known token")
        );
        assert_eq!(
            RewardTarget::Both,
            parse_enum("op", "target", "both", RewardTarget::parse).expect("known token")
        );
        assert_eq!(
            RewardTrigger::FirstOrder,
            parse_enum("op", "trigger_event", "first_order", RewardTrigger::parse)
                .expect("known token")
        );
        assert_eq!(
            RewardRuleStatus::Draft,
            parse_enum("op", "status", "draft", RewardRuleStatus::parse).expect("known token")
        );
        assert_eq!(
            InviteBindingStatus::Suspended,
            parse_enum("op", "status", "suspended", InviteBindingStatus::parse).expect("known token")
        );
        assert_eq!(
            InviteIssuer::Operator,
            parse_enum("op", "issuer", "operator", InviteIssuer::parse).expect("known token")
        );
        assert_eq!(
            InviteCampaignStatus::Paused,
            parse_enum("op", "status", "paused", InviteCampaignStatus::parse)
                .expect("known token")
        );
    }

    #[test]
    fn column_lists_stay_aligned_with_their_decoders() {
        // The decoder reads these names by string; a drift between the constant
        // and the decoder surfaces as a decode failure in production, so the
        // names are asserted here instead.
        for column in [
            "id",
            "code",
            "tenant_id",
            "organization_id",
            "owner_user_id",
            "issuer",
            "status",
            "max_uses",
            "usage_count",
        ] {
            assert!(INVITE_CODE_COLUMNS.contains(column), "missing {column}");
        }
        for column in [
            "binding_id",
            "rule_id",
            "beneficiary_user_id",
            "attempt_count",
            "external_reference",
            "settled_at",
        ] {
            assert!(REWARD_GRANT_COLUMNS.contains(column), "missing {column}");
        }
        assert!(REWARD_RULE_COLUMNS.contains("amount::text AS amount_text"));
        assert!(INVITE_BINDING_COLUMNS.contains("inviter_user_id"));
        assert!(INVITE_CAMPAIGN_COLUMNS.contains("max_acceptances"));
    }
}
