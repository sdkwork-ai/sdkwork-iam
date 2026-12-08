//! App API invite code surface.
//!
//! Two audiences meet here:
//!
//! * **Anonymous, credential-entry callers** ask whether a code is required and
//!   whether a code they hold is acceptable. These routes run before a session
//!   exists and must never leak who owns a code.
//! * **Authenticated users** fetch their own personal code, read their invite
//!   roster and reward history, and accept a code after signing up.
//!
//! Every route resolves the tenant from the verified `Access-Token`; a caller
//! never supplies its own tenant or user id (`API_SPEC.md` §10).

use std::sync::{Arc, OnceLock};

use axum::body::Bytes;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use sdkwork_iam_invite_service::{
    AcceptInviteCommand, AuthSurface, InviteChannel, InviteDomainError, InviteRejectReason,
    InviteScope, InviteService, InviteServiceBuilder, InviteeProfile,
};

use crate::responses::{appbase_created, appbase_error, appbase_ok, iam_session_required_error};
use crate::state::LocalIamState;

/// Longest invite code accepted from a client, including grouping separators.
const MAX_INVITE_CODE_INPUT_LEN: usize = 64;

/// Process-wide invite service built over the app API pool.
///
/// The service is stateless apart from its ports, so one instance serves every
/// request; this keeps the reward SPI registry (and any product dispatcher
/// registered into it) a single authority instead of one copy per request.
static INVITE_SERVICE: OnceLock<Arc<InviteService>> = OnceLock::new();

/// Builds the invite routes.
///
/// The service is constructed lazily on first use from the state's pool, so a
/// deployment that never touches the invite program pays nothing for it.
pub(crate) fn invite_routes() -> Router<LocalIamState> {
    Router::new()
        .route("/app/v3/api/iam/invite/policy", get(fetch_invite_policy))
        .route(
            "/app/v3/api/iam/invites/validate",
            post(validate_invite_code),
        )
        .route("/app/v3/api/iam/invites/me", get(fetch_my_invite_code))
        .route("/app/v3/api/iam/invites/claim", post(claim_invite_relation))
        .route("/app/v3/api/iam/invites/statistics", get(fetch_statistics))
        .route("/app/v3/api/iam/invites/records", get(list_invite_records))
        .route("/app/v3/api/iam/invites/rewards", get(list_my_rewards))
}

// ── Request / response payloads ───────────────────────────────────

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InviteCodeRequest {
    invite_code: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InvitePolicyResponse {
    enabled: bool,
    /// Whether this surface needs a code, so the form can show the field.
    code_required: bool,
    self_service_codes: bool,
    rewards_enabled: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InviteValidateResponse {
    valid: bool,
    /// Canonical code form for display, empty when the input was unusable.
    normalized_code: String,
    /// Stable rejection token; empty when valid.
    reason: String,
    /// Remaining uses, omitted when unlimited.
    #[serde(skip_serializing_if = "Option::is_none")]
    remaining_uses: Option<i64>,
    campaign_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MyInviteCodeResponse {
    invite_code: String,
    status: String,
    max_uses: i64,
    used_count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    remaining_uses: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClaimInviteResponse {
    bound: bool,
    already_bound: bool,
    /// Reward grants created by this acceptance; empty on an idempotent retry.
    grants: Vec<GrantSummary>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GrantSummary {
    grant_id: String,
    reward_type: String,
    amount: String,
    target: String,
    status: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InviteRecordItem {
    binding_id: String,
    /// Invitee identity is deliberately not projected: the roster tells the
    /// inviter how many people joined and when, not who they are, because the
    /// invitee never consented to being named to the inviter.
    invitee_user_id: String,
    channel: String,
    status: String,
    bound_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InviteRecordPage {
    items: Vec<InviteRecordItem>,
    page: i64,
    page_size: i64,
    total: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RewardItem {
    grant_id: String,
    reward_type: String,
    amount: String,
    status: String,
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    settled_at: Option<String>,
}

// ── Handlers ──────────────────────────────────────────────────────

async fn fetch_invite_policy(
    State(state): State<LocalIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
) -> Response {
    let Ok(tenant_id) = ctx.require_tenant_id() else {
        return appbase_error(
            axum::http::StatusCode::UNAUTHORIZED,
            "iam_access_token_required",
            "invite policy requires a valid Access-Token",
        );
    };
    let scope = InviteScope::new(tenant_id, crate::invite_scope::organization_scope(&ctx));
    let Some(service) = invite_service(&state) else {
        return invite_unavailable_error();
    };
    match service.policy_for_scope(&scope).await {
        Ok(policy) => {
            let surface = AuthSurface::Registration;
            appbase_ok(
                serde_json::to_value(InvitePolicyResponse {
                    enabled: policy.enabled,
                    code_required: policy.requires_code(surface),
                    self_service_codes: policy.allows_self_service_codes(),
                    rewards_enabled: policy.allows_rewards(),
                })
                .unwrap_or(Value::Null),
            )
            .into_response()
        }
        Err(error) => invite_error_response(error),
    }
}

async fn validate_invite_code(
    State(state): State<LocalIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    body: Bytes,
) -> Response {
    let Ok(tenant_id) = ctx.require_tenant_id() else {
        return appbase_error(
            axum::http::StatusCode::UNAUTHORIZED,
            "iam_access_token_required",
            "invite validation requires a valid Access-Token",
        );
    };
    let request = match parse_body::<InviteCodeRequest>(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let Some(code) = normalize_client_code(&request.invite_code) else {
        return appbase_error(
            axum::http::StatusCode::BAD_REQUEST,
            "iam_invite_code_required",
            "inviteCode is required",
        );
    };
    let scope = InviteScope::new(tenant_id, crate::invite_scope::organization_scope(&ctx));
    let Some(service) = invite_service(&state) else {
        return invite_unavailable_error();
    };
    match service.validate_code(&scope, &code).await {
        Ok(validation) => {
            let normalized = sdkwork_iam_invite_service::normalize_invite_code(&code);
            appbase_created(
                serde_json::to_value(InviteValidateResponse {
                    valid: validation.valid,
                    normalized_code: if validation.valid || validation.reason.is_some() {
                        normalized
                    } else {
                        String::new()
                    },
                    reason: validation
                        .reason
                        .map_or_else(String::new, |reason| reason.as_str().to_owned()),
                    remaining_uses: validation.remaining_uses,
                    campaign_id: validation.campaign_id,
                })
                .unwrap_or(Value::Null),
            )
            .into_response()
        }
        Err(error) => invite_error_response(error),
    }
}

async fn fetch_my_invite_code(
    State(state): State<LocalIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
) -> Response {
    let Some(subject) = authenticated_invite_subject(&ctx) else {
        return iam_session_required_error();
    };
    let Some(service) = invite_service(&state) else {
        return invite_unavailable_error();
    };
    match service
        .personal_code(&subject.scope, &subject.user_id)
        .await
    {
        Ok(code) => appbase_ok(
            serde_json::to_value(MyInviteCodeResponse {
                invite_code: code.code.clone(),
                status: code.status.as_str().to_owned(),
                max_uses: code.usage.max_uses,
                used_count: code.usage.accepted_count,
                remaining_uses: code.usage.remaining(),
                expires_at: code.expires_at.map(|at| at.to_rfc3339()),
            })
            .unwrap_or(Value::Null),
        )
        .into_response(),
        Err(error) => invite_error_response(error),
    }
}

async fn claim_invite_relation(
    State(state): State<LocalIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    body: Bytes,
) -> Response {
    let Some(subject) = authenticated_invite_subject(&ctx) else {
        return iam_session_required_error();
    };
    let request = match parse_body::<InviteCodeRequest>(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let Some(code) = normalize_client_code(&request.invite_code) else {
        return appbase_error(
            axum::http::StatusCode::BAD_REQUEST,
            "iam_invite_code_required",
            "inviteCode is required",
        );
    };
    let Some(service) = invite_service(&state) else {
        return invite_unavailable_error();
    };
    let now = chrono::Utc::now();
    match service
        .accept_invite(AcceptInviteCommand {
            tenant_id: subject.scope.tenant_id.clone(),
            organization_id: subject.scope.organization_id.clone(),
            invitee_user_id: subject.user_id.clone(),
            code,
            channel: InviteChannel::Manual,
            invitee: InviteeProfile {
                email: None,
                phone: None,
                device_id: None,
                client_ip: None,
            },
            accepted_at: now,
            request_metadata: Value::Null,
        })
        .await
    {
        Ok(accepted) => {
            // The grant ids are stable identifiers; returning them lets the
            // client show "reward pending" without a second round trip, while
            // the amounts stay server-owned and are read from the ledger.
            let grants = match service
                .list_beneficiary_grants(&subject.scope, &subject.user_id, 20, 0)
                .await
            {
                Ok(page) => page
                    .items
                    .into_iter()
                    .filter(|grant| accepted.grant_ids.iter().any(|id| id == &grant.id))
                    .map(|grant| GrantSummary {
                        grant_id: grant.id,
                        reward_type: grant.reward_type.as_str().to_owned(),
                        amount: grant.amount,
                        target: grant.target.as_str().to_owned(),
                        status: grant.status.as_str().to_owned(),
                    })
                    .collect(),
                Err(_) => Vec::new(),
            };
            appbase_created(
                serde_json::to_value(ClaimInviteResponse {
                    bound: true,
                    already_bound: accepted.already_bound,
                    grants,
                })
                .unwrap_or(Value::Null),
            )
            .into_response()
        }
        Err(error) => invite_error_response(error),
    }
}

async fn fetch_statistics(
    State(state): State<LocalIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
) -> Response {
    let Some(subject) = authenticated_invite_subject(&ctx) else {
        return iam_session_required_error();
    };
    let Some(service) = invite_service(&state) else {
        return invite_unavailable_error();
    };
    match service
        .inviter_statistics(&subject.scope, &subject.user_id)
        .await
    {
        Ok(statistics) => appbase_ok(json!({
            "invitedCount": statistics.invited_count,
            "grantCount": statistics.grant_count,
            "settledGrantCount": statistics.settled_grant_count,
        }))
        .into_response(),
        Err(error) => invite_error_response(error),
    }
}

async fn list_invite_records(
    State(state): State<LocalIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    axum::extract::Query(query): axum::extract::Query<InviteListQuery>,
) -> Response {
    let Some(subject) = authenticated_invite_subject(&ctx) else {
        return iam_session_required_error();
    };
    let (page, page_size) = crate::invite_scope::normalize_page(query.page, query.page_size);
    let Some(service) = invite_service(&state) else {
        return invite_unavailable_error();
    };
    match service
        .list_invited_users(
            &subject.scope,
            &subject.user_id,
            page_size,
            (page - 1) * page_size,
        )
        .await
    {
        Ok(result) => appbase_ok(
            serde_json::to_value(InviteRecordPage {
                items: result
                    .items
                    .into_iter()
                    .map(|binding| InviteRecordItem {
                        binding_id: binding.id,
                        invitee_user_id: binding.invitee_user_id,
                        channel: binding.channel.as_str().to_owned(),
                        status: binding.status.as_str().to_owned(),
                        bound_at: binding.bound_at.to_rfc3339(),
                    })
                    .collect(),
                page,
                page_size,
                total: result.total,
            })
            .unwrap_or(Value::Null),
        )
        .into_response(),
        Err(error) => invite_error_response(error),
    }
}

async fn list_my_rewards(
    State(state): State<LocalIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    axum::extract::Query(query): axum::extract::Query<InviteListQuery>,
) -> Response {
    let Some(subject) = authenticated_invite_subject(&ctx) else {
        return iam_session_required_error();
    };
    let (page, page_size) = crate::invite_scope::normalize_page(query.page, query.page_size);
    let Some(service) = invite_service(&state) else {
        return invite_unavailable_error();
    };
    match service
        .list_beneficiary_grants(
            &subject.scope,
            &subject.user_id,
            page_size,
            (page - 1) * page_size,
        )
        .await
    {
        Ok(result) => appbase_ok(json!({
            "items": result
                .items
                .into_iter()
                .map(|grant| RewardItem {
                    grant_id: grant.id,
                    reward_type: grant.reward_type.as_str().to_owned(),
                    amount: grant.amount,
                    status: grant.status.as_str().to_owned(),
                    created_at: grant.created_at.to_rfc3339(),
                    settled_at: grant.settled_at.map(|at| at.to_rfc3339()),
                })
                .collect::<Vec<_>>(),
            "page": page,
            "pageSize": page_size,
            "total": result.total,
        }))
        .into_response(),
        Err(error) => invite_error_response(error),
    }
}

// ── Helpers ──────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InviteListQuery {
    page: Option<i64>,
    page_size: Option<i64>,
}

/// Trims a client invite code and enforces the input bound.
fn normalize_client_code(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_INVITE_CODE_INPUT_LEN {
        return None;
    }
    Some(trimmed.to_owned())
}

fn parse_body<T: serde::de::DeserializeOwned>(body: &Bytes) -> Result<T, Response> {
    serde_json::from_slice(body).map_err(|_| {
        appbase_error(
            axum::http::StatusCode::BAD_REQUEST,
            "iam_invalid_request_body",
            "request body is not a valid invite request",
        )
    })
}

/// The authenticated invite caller, resolved only from the verified session.
pub(crate) struct AuthenticatedInviteSubject {
    /// Resolved tenant/organization scope.
    pub(crate) scope: InviteScope,
    /// Caller user id.
    pub(crate) user_id: String,
}

pub(crate) fn authenticated_invite_subject(
    ctx: &sdkwork_web_core::WebRequestContext,
) -> Option<AuthenticatedInviteSubject> {
    let tenant_id = ctx.require_tenant_id().ok()?;
    let user_id = ctx.user_id()?.to_owned();
    Some(AuthenticatedInviteSubject {
        scope: InviteScope::new(tenant_id, crate::invite_scope::organization_scope(ctx)),
        user_id: user_id.to_owned(),
    })
}

/// Returns the process-wide invite service, building it on first use.
///
/// Returns `None` when the state has no PostgreSQL pool (SQLite/embedded
/// deployments), so the invite routes answer a documented "unavailable" instead
/// of panicking.
pub(crate) fn invite_service(state: &LocalIamState) -> Option<Arc<InviteService>> {
    if let Some(service) = INVITE_SERVICE.get() {
        return Some(Arc::clone(service));
    }
    let pool = state.pool.as_postgres()?;
    let repository =
        sdkwork_iam_invite_repository_sqlx::PostgresInviteRepository::new(pool.clone());
    let service = InviteServiceBuilder::new()
        .policy_store(repository.policy.clone())
        .code_store(repository.codes.clone())
        .binding_store(repository.bindings.clone())
        .acceptance_store(repository.acceptance.clone())
        .rule_store(repository.rules.clone())
        .grant_store(repository.grants.clone())
        .statistics_store(repository.statistics(pool.clone()))
        .id_generator(Arc::new(crate::invite_scope::InviteUuidGenerator::new()))
        .build()
        .ok()?;
    let service = Arc::new(service);
    // A racing first request may have won the OnceLock; use whichever copy is
    // installed so every caller shares one reward SPI registry.
    let installed = INVITE_SERVICE.get_or_init(|| Arc::clone(&service));
    Some(Arc::clone(installed))
}

/// Maps a domain failure onto the documented App API error.
pub(crate) fn invite_error_response(error: InviteDomainError) -> Response {
    use axum::http::StatusCode;

    if let Some(reason) = error.reason() {
        let status = match reason {
            InviteRejectReason::CodeRequired
            | InviteRejectReason::CodeMalformed
            | InviteRejectReason::SelfInvitation => StatusCode::BAD_REQUEST,
            InviteRejectReason::CodeNotFound => StatusCode::NOT_FOUND,
            InviteRejectReason::CodeInactive
            | InviteRejectReason::UsageLimitReached
            | InviteRejectReason::CampaignNotActive
            | InviteRejectReason::ProgramDisabled
            | InviteRejectReason::IssuerCodeLimitReached
            | InviteRejectReason::IssuerNotAllowed
            | InviteRejectReason::FeatureUnavailable
            | InviteRejectReason::RewardRuleInvalid => StatusCode::CONFLICT,
            InviteRejectReason::AlreadyBound | InviteRejectReason::BoundToAnotherInviter => {
                StatusCode::CONFLICT
            }
            InviteRejectReason::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            InviteRejectReason::RewardDispatchFailed => StatusCode::BAD_GATEWAY,
        };
        // The wire code is derived from the stable reason token, so a client can
        // branch on it without parsing prose (`API_SPEC.md` §15).
        let wire_code = format!("iam_{}", reason.as_str());
        return appbase_error(status, &wire_code, reason.as_str());
    }
    appbase_error(
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        "iam_invite_unavailable",
        "the invite program is temporarily unavailable",
    )
}

fn invite_unavailable_error() -> Response {
    appbase_error(
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        "iam_invite_unavailable",
        "the invite program is not available in this deployment",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_code_is_trimmed_and_bounded() {
        assert_eq!(Some("ABCD".to_owned()), normalize_client_code("  ABCD  "));
        assert_eq!(None, normalize_client_code("   "));
        let long = "A".repeat(MAX_INVITE_CODE_INPUT_LEN + 1);
        assert_eq!(None, normalize_client_code(&long));
    }

    #[test]
    fn every_reject_reason_maps_to_an_http_status() {
        use InviteRejectReason::*;
        let reasons = [
            CodeRequired,
            CodeMalformed,
            CodeNotFound,
            CodeInactive,
            SelfInvitation,
            AlreadyBound,
            BoundToAnotherInviter,
            CampaignNotActive,
            IssuerNotAllowed,
            IssuerCodeLimitReached,
            UsageLimitReached,
            RateLimited,
            ProgramDisabled,
            RewardRuleInvalid,
            RewardDispatchFailed,
            FeatureUnavailable,
        ];
        for reason in reasons {
            let response = invite_error_response(InviteDomainError::rejected(reason));
            let status = response.status();
            assert!(
                status.is_client_error() || status.is_server_error(),
                "{reason:?} produced {status}"
            );
        }
    }

    #[test]
    fn infrastructure_failure_maps_to_service_unavailable() {
        let response = invite_error_response(InviteDomainError::infrastructure(
            "load_invite_code",
            std::io::Error::other("db down"),
        ));
        assert_eq!(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            response.status()
        );
    }
}
