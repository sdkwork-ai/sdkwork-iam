//! Backend API invite program administration.
//!
//! This surface is what `/admin/iam/auth-settings` drives. It owns four
//! resources:
//!
//! | Resource | Purpose |
//! | --- | --- |
//! | `invite_settings` | The resolved program policy: on/off and every rule |
//! | `invite_codes` | Issued codes: list, inspect, issue, disable, revoke |
//! | `invite_reward_rules` | Incentive rules: CRUD over the ledger's rule set |
//! | `invite_reward_grants` | The durable grant ledger: list, hold, reverse |
//!
//! Every handler derives the tenant from the verified credential and the
//! organization scope from the request, then binds both into the port calls, so
//! an administration request can never address another tenant's program
//! (`API_SPEC.md` §10).

use std::sync::{Arc, OnceLock};

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use sdkwork_iam_invite_service::{
    AdminListInviteCodesFilter, AdminListRewardRulesFilter, InviteCodeStatus, InviteDomainError,
    InviteIdGenerator, InvitePolicy, InviteRejectReason, InviteScope, InviteService,
    InviteServiceBuilder, ListRewardGrantsFilter, RewardGrantStatus, RewardRule, RewardRuleStatus,
    RewardTarget, RewardTrigger, RewardType,
};

use crate::handlers::{
    actor_user_id_from_context, appbase_created, appbase_error, appbase_ok, postgres_pool_or_error,
    tenant_id_from_context, BackendIamState,
};

/// Longest accepted rule name, matching the column width.
const MAX_RULE_NAME_LEN: usize = 128;
/// Longest accepted rule description, matching the column width.
const MAX_RULE_DESCRIPTION_LEN: usize = 512;
/// Longest accepted reward amount string.
const MAX_AMOUNT_LEN: usize = 32;
/// Longest accepted opaque id path segment.
const MAX_ID_LEN: usize = 64;

/// Process-wide administration invite service.
static ADMIN_INVITE_SERVICE: OnceLock<Arc<InviteService>> = OnceLock::new();

/// Builds the invite administration routes.
pub fn apply_invite_admin_routes(router: Router<BackendIamState>) -> Router<BackendIamState> {
    router
        .route(
            "/backend/v3/api/iam/invite_settings",
            get(retrieve_invite_settings).put(update_invite_settings),
        )
        .route(
            "/backend/v3/api/iam/invite_codes",
            get(list_invite_codes).post(issue_invite_code),
        )
        .route(
            "/backend/v3/api/iam/invite_codes/{inviteCodeId}",
            get(retrieve_invite_code),
        )
        .route(
            "/backend/v3/api/iam/invite_codes/{inviteCodeId}/disable",
            post(disable_invite_code),
        )
        .route(
            "/backend/v3/api/iam/invite_codes/{inviteCodeId}/enable",
            post(enable_invite_code),
        )
        .route(
            "/backend/v3/api/iam/invite_codes/{inviteCodeId}/revoke",
            post(revoke_invite_code),
        )
        .route(
            "/backend/v3/api/iam/invite_reward_rules",
            get(list_reward_rules).post(create_reward_rule),
        )
        .route(
            "/backend/v3/api/iam/invite_reward_rules/{ruleId}",
            get(retrieve_reward_rule)
                .patch(update_reward_rule)
                .delete(delete_reward_rule),
        )
        .route(
            "/backend/v3/api/iam/invite_reward_grants",
            get(list_reward_grants),
        )
        .route(
            "/backend/v3/api/iam/invite_reward_grants/{grantId}/hold",
            post(hold_reward_grant),
        )
        .route(
            "/backend/v3/api/iam/invite_reward_grants/{grantId}/reverse",
            post(reverse_reward_grant),
        )
}

// ── Request payloads ─────────────────────────────────────────────

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InviteSettingsUpdateRequest {
    enabled: Option<bool>,
    register_required: Option<bool>,
    login_required: Option<bool>,
    oauth_signup_required: Option<bool>,
    reject_invalid_supplied_code: Option<bool>,
    self_service_codes: Option<bool>,
    max_active_codes_per_user: Option<i64>,
    default_code_max_uses: Option<i64>,
    bind_invitee: Option<bool>,
    rewards_enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    status: Option<String>,
    #[serde(rename = "q")]
    query: Option<String>,
    campaign_id: Option<String>,
    owner_user_id: Option<String>,
    beneficiary_user_id: Option<String>,
    binding_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssueInviteCodeRequest {
    owner_user_id: String,
    #[serde(default)]
    campaign_id: Option<String>,
    /// `0` or absent means unlimited.
    #[serde(default)]
    max_uses: Option<i64>,
    #[serde(default)]
    expires_at: Option<String>,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RewardRuleWriteRequest {
    name: Option<String>,
    description: Option<String>,
    status: Option<String>,
    reward_type: Option<String>,
    amount: Option<String>,
    target: Option<String>,
    trigger: Option<String>,
    max_grants_per_inviter: Option<i64>,
    starts_at: Option<String>,
    ends_at: Option<String>,
    metadata: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GrantActionRequest {
    reason: Option<String>,
}

// ── Settings ────────────────────────────────────────────────────

async fn retrieve_invite_settings(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
) -> Response {
    let Some(service) = admin_invite_service(&state) else {
        return service_unavailable();
    };
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    match service.policy_for_scope(&scope).await {
        Ok(policy) => appbase_ok(json!({
            "item": policy_to_json(policy),
        })),
        Err(error) => invite_error_response(error),
    }
}

async fn update_invite_settings(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    body: Bytes,
) -> Response {
    let Some(service) = admin_invite_service(&state) else {
        return service_unavailable();
    };
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let request: InviteSettingsUpdateRequest = match parse_body(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    // A PATCH-style merge: only the supplied fields change, so two consoles that
    // edit different switches do not overwrite each other's work.
    let current = match service.policy_for_scope(&scope).await {
        Ok(policy) => policy,
        Err(error) => return invite_error_response(error),
    };
    let merged = merge_policy(current, request);
    if let Err(message) = validate_policy(&merged) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_policy_invalid",
            &message,
        );
    }
    match service
        .save_policy(&scope, merged, actor_user_id_from_context(&ctx))
        .await
    {
        Ok(snapshot) => appbase_ok(json!({
            "item": policy_to_json(snapshot.policy),
            "revision": snapshot.revision,
            "updatedAt": snapshot.updated_at.to_rfc3339(),
        })),
        Err(error) => invite_error_response(error),
    }
}

fn merge_policy(mut policy: InvitePolicy, request: InviteSettingsUpdateRequest) -> InvitePolicy {
    if let Some(value) = request.enabled {
        policy.enabled = value;
    }
    if let Some(value) = request.register_required {
        policy.register_required = value;
    }
    if let Some(value) = request.login_required {
        policy.login_required = value;
    }
    if let Some(value) = request.oauth_signup_required {
        policy.oauth_signup_required = value;
    }
    if let Some(value) = request.reject_invalid_supplied_code {
        policy.reject_invalid_supplied_code = value;
    }
    if let Some(value) = request.self_service_codes {
        policy.self_service_codes = value;
    }
    if let Some(value) = request.max_active_codes_per_user {
        policy.max_active_codes_per_user = value;
    }
    if let Some(value) = request.default_code_max_uses {
        policy.default_code_max_uses = value;
    }
    if let Some(value) = request.bind_invitee {
        policy.bind_invitee = value;
    }
    if let Some(value) = request.rewards_enabled {
        policy.rewards_enabled = value;
    }
    policy
}

fn validate_policy(policy: &InvitePolicy) -> Result<(), String> {
    if policy.max_active_codes_per_user < 0 {
        return Err("maxActiveCodesPerUser must not be negative".to_owned());
    }
    if policy.default_code_max_uses < 0 {
        return Err("defaultCodeMaxUses must not be negative".to_owned());
    }
    if policy.enabled && policy.login_required && !policy.bind_invitee {
        // Login-by-invitation only makes sense when a successful acceptance
        // records a binding; otherwise no account can ever be admitted and the
        // tenant locks itself out.
        return Err("loginRequired cannot be enabled while bindInvitee is disabled".to_owned());
    }
    Ok(())
}

fn policy_to_json(policy: InvitePolicy) -> Value {
    json!({
        "enabled": policy.enabled,
        "registerRequired": policy.register_required,
        "loginRequired": policy.login_required,
        "oauthSignupRequired": policy.oauth_signup_required,
        "rejectInvalidSuppliedCode": policy.reject_invalid_supplied_code,
        "selfServiceCodes": policy.self_service_codes,
        "maxActiveCodesPerUser": policy.max_active_codes_per_user,
        "defaultCodeMaxUses": policy.default_code_max_uses,
        "bindInvitee": policy.bind_invitee,
        "rewardsEnabled": policy.rewards_enabled,
    })
}

// ── Invite codes ────────────────────────────────────────────────

async fn list_invite_codes(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Query(query): Query<ListQuery>,
) -> Response {
    let Some(service) = admin_invite_service(&state) else {
        return service_unavailable();
    };
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let (page, page_size) = page_bounds(query.page, query.page_size);
    let status = match query.status.as_deref().map(InviteCodeStatus::parse) {
        Some(Some(status)) => Some(status),
        Some(None) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_code_status_invalid",
                "status is not a known invite code status",
            )
        }
        None => None,
    };
    let filter = AdminListInviteCodesFilter {
        status,
        campaign_id: query.campaign_id,
        owner_user_id: query.owner_user_id,
        query: query.query,
    };
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let store = sdkwork_iam_invite_repository_sqlx::PostgresInviteCodeStore::new(pg.clone());
    match sdkwork_iam_invite_service::InviteCodeStore::list_codes_for_admin(
        &store,
        &scope,
        &filter,
        page_size,
        (page - 1) * page_size,
    )
    .await
    {
        Ok(result) => appbase_ok(json!({
            "items": result.items.into_iter().map(invite_code_to_json).collect::<Vec<_>>(),
            "pageInfo": { "mode": "offset", "page": page, "pageSize": page_size, "total": result.total },
        })),
        Err(error) => invite_error_response(error),
    }
}

async fn retrieve_invite_code(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Path(invite_code_id): Path<String>,
) -> Response {
    let Some(service) = admin_invite_service(&state) else {
        return service_unavailable();
    };
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    if let Err(response) = validate_identifier(&invite_code_id) {
        return response;
    }
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let store = sdkwork_iam_invite_repository_sqlx::PostgresInviteCodeStore::new(pg.clone());
    match sdkwork_iam_invite_service::InviteCodeStore::find_code_by_id(
        &store,
        &scope,
        &invite_code_id,
    )
    .await
    {
        Ok(Some(code)) => {
            let _ = service;
            appbase_ok(json!({ "item": invite_code_to_json(code) }))
        }
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_invite_code_not_found",
            "invite code was not found",
        ),
        Err(error) => invite_error_response(error),
    }
}

async fn issue_invite_code(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    body: Bytes,
) -> Response {
    let Some(service) = admin_invite_service(&state) else {
        return service_unavailable();
    };
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let request: IssueInviteCodeRequest = match parse_body(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let owner_user_id = request.owner_user_id.trim();
    if owner_user_id.is_empty() || owner_user_id.chars().count() > MAX_ID_LEN {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_owner_required",
            "ownerUserId is required",
        );
    }
    let max_uses = request.max_uses.unwrap_or(0);
    if max_uses < 0 {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_code_uses_invalid",
            "maxUses must not be negative",
        );
    }
    let expires_at = match request.expires_at.as_deref().map(parse_timestamp) {
        Some(Ok(value)) => value,
        Some(Err(message)) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_expiry_invalid",
                &message,
            )
        }
        None => None,
    };
    if let Some(expires_at) = expires_at {
        if expires_at <= Utc::now() {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_expiry_invalid",
                "expiresAt must be in the future",
            );
        }
    }
    match service
        .issue_code(
            &scope,
            owner_user_id,
            request.campaign_id,
            sdkwork_iam_invite_service::InviteIssuer::Operator,
            max_uses,
            expires_at,
            request.label.unwrap_or_default().trim().to_owned(),
        )
        .await
    {
        Ok(code) => appbase_created(json!({ "item": invite_code_to_json(code) })),
        Err(error) => invite_error_response(error),
    }
}

async fn disable_invite_code(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Path(invite_code_id): Path<String>,
) -> Response {
    change_code_status(state, ctx, invite_code_id, CodeStatusChange::Disable).await
}

async fn enable_invite_code(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Path(invite_code_id): Path<String>,
) -> Response {
    change_code_status(state, ctx, invite_code_id, CodeStatusChange::Enable).await
}

async fn revoke_invite_code(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Path(invite_code_id): Path<String>,
) -> Response {
    change_code_status(state, ctx, invite_code_id, CodeStatusChange::Revoke).await
}

enum CodeStatusChange {
    Disable,
    Enable,
    Revoke,
}

async fn change_code_status(
    state: BackendIamState,
    ctx: sdkwork_web_core::WebRequestContext,
    invite_code_id: String,
    change: CodeStatusChange,
) -> Response {
    let Some(service) = admin_invite_service(&state) else {
        return service_unavailable();
    };
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    if let Err(response) = validate_identifier(&invite_code_id) {
        return response;
    }
    let result = match change {
        CodeStatusChange::Disable => service.disable_code(&scope, &invite_code_id).await,
        CodeStatusChange::Enable => service.enable_code(&scope, &invite_code_id).await,
        CodeStatusChange::Revoke => service.revoke_code(&scope, &invite_code_id).await,
    };
    match result {
        Ok(code) => appbase_ok(json!({ "item": invite_code_to_json(code) })),
        Err(error) => invite_error_response(error),
    }
}

fn invite_code_to_json(code: sdkwork_iam_invite_service::InviteCode) -> Value {
    json!({
        "inviteCodeId": code.id,
        "inviteCode": code.code,
        "ownerUserId": code.owner_user_id,
        "campaignId": code.campaign_id,
        "issuer": code.issuer.as_str(),
        "status": code.status.as_str(),
        "maxUses": code.usage.max_uses,
        "usedCount": code.usage.accepted_count,
        "remainingUses": code.usage.remaining(),
        "expiresAt": code.expires_at.map(|at| at.to_rfc3339()),
        "label": code.label,
        "createdAt": code.created_at.to_rfc3339(),
        "updatedAt": code.updated_at.to_rfc3339(),
    })
}

// ── Reward rules ────────────────────────────────────────────────

async fn list_reward_rules(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Query(query): Query<ListQuery>,
) -> Response {
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let (page, page_size) = page_bounds(query.page, query.page_size);
    let store = sdkwork_iam_invite_repository_sqlx::PostgresRewardRuleStore::new(pg.clone());
    let filter = AdminListRewardRulesFilter {
        status: query.status,
        query: query.query,
    };
    match sdkwork_iam_invite_service::RewardRuleStore::list_rules_for_admin(
        &store,
        &scope,
        &filter,
        page_size,
        (page - 1) * page_size,
    )
    .await
    {
        Ok(result) => appbase_ok(json!({
            "items": result.items.into_iter().map(reward_rule_to_json).collect::<Vec<_>>(),
            "pageInfo": { "mode": "offset", "page": page, "pageSize": page_size, "total": result.total },
        })),
        Err(error) => invite_error_response(error),
    }
}

async fn retrieve_reward_rule(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Path(rule_id): Path<String>,
) -> Response {
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    if let Err(response) = validate_identifier(&rule_id) {
        return response;
    }
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let store = sdkwork_iam_invite_repository_sqlx::PostgresRewardRuleStore::new(pg.clone());
    match sdkwork_iam_invite_service::RewardRuleStore::find_rule(&store, &scope, &rule_id).await {
        Ok(Some(rule)) => appbase_ok(json!({ "item": reward_rule_to_json(rule) })),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_invite_reward_rule_not_found",
            "reward rule was not found",
        ),
        Err(error) => invite_error_response(error),
    }
}

async fn create_reward_rule(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    body: Bytes,
) -> Response {
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let request: RewardRuleWriteRequest = match parse_body(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let Some(name) = request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_reward_rule_name_required",
            "name is required",
        );
    };
    if name.chars().count() > MAX_RULE_NAME_LEN {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_reward_rule_name_invalid",
            "name is too long",
        );
    }
    let normalized = match normalize_rule_write(&request) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let now = Utc::now();
    let rule = RewardRule {
        id: Uuid::now_v7().to_string(),
        tenant_id: scope.tenant_id.clone(),
        organization_id: scope.organization_id.clone(),
        name: name.to_owned(),
        description: normalized.description,
        status: normalized.status,
        reward_type: normalized.reward_type,
        amount: normalized.amount,
        target: normalized.target,
        trigger: normalized.trigger,
        max_grants_per_inviter: normalized.max_grants_per_inviter,
        starts_at: normalized.starts_at,
        ends_at: normalized.ends_at,
        metadata: normalized.metadata,
        created_at: now,
        updated_at: now,
    };
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let store = sdkwork_iam_invite_repository_sqlx::PostgresRewardRuleStore::new(pg.clone());
    match sdkwork_iam_invite_service::RewardRuleStore::insert_rule(&store, rule).await {
        Ok(rule) => appbase_created(json!({ "item": reward_rule_to_json(rule) })),
        Err(error) => invite_error_response(error),
    }
}

async fn update_reward_rule(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Path(rule_id): Path<String>,
    body: Bytes,
) -> Response {
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    if let Err(response) = validate_identifier(&rule_id) {
        return response;
    }
    let request: RewardRuleWriteRequest = match parse_body(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let store = sdkwork_iam_invite_repository_sqlx::PostgresRewardRuleStore::new(pg.clone());
    let existing = match sdkwork_iam_invite_service::RewardRuleStore::find_rule(
        &store, &scope, &rule_id,
    )
    .await
    {
        Ok(Some(rule)) => rule,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_invite_reward_rule_not_found",
                "reward rule was not found",
            )
        }
        Err(error) => return invite_error_response(error),
    };
    let normalized = match normalize_rule_write(&request) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let name = request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or(existing.name);
    if name.chars().count() > MAX_RULE_NAME_LEN {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_reward_rule_name_invalid",
            "name is too long",
        );
    }
    let rule = RewardRule {
        name,
        description: normalized.description,
        status: normalized.status,
        reward_type: normalized.reward_type,
        amount: normalized.amount,
        target: normalized.target,
        trigger: normalized.trigger,
        max_grants_per_inviter: normalized.max_grants_per_inviter,
        starts_at: normalized.starts_at,
        ends_at: normalized.ends_at,
        metadata: normalized.metadata,
        updated_at: Utc::now(),
        ..existing
    };
    match sdkwork_iam_invite_service::RewardRuleStore::update_rule(&store, rule).await {
        Ok(rule) => appbase_ok(json!({ "item": reward_rule_to_json(rule) })),
        Err(error) => invite_error_response(error),
    }
}

async fn delete_reward_rule(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Path(rule_id): Path<String>,
) -> Response {
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    if let Err(response) = validate_identifier(&rule_id) {
        return response;
    }
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let store = sdkwork_iam_invite_repository_sqlx::PostgresRewardRuleStore::new(pg.clone());
    match sdkwork_iam_invite_service::RewardRuleStore::delete_rule(&store, &scope, &rule_id).await {
        // `204 No Content` for a delete (`API_SPEC.md` §15.4).
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => invite_error_response(error),
    }
}

/// The normalized subset of a rule write.
struct NormalizedRuleWrite {
    description: String,
    status: RewardRuleStatus,
    reward_type: RewardType,
    amount: String,
    target: RewardTarget,
    trigger: RewardTrigger,
    max_grants_per_inviter: i64,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
    metadata: Value,
}

fn normalize_rule_write(request: &RewardRuleWriteRequest) -> Result<NormalizedRuleWrite, Response> {
    let description = request
        .description
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_owned();
    if description.chars().count() > MAX_RULE_DESCRIPTION_LEN {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_reward_rule_description_invalid",
            "description is too long",
        ));
    }
    let status = match request.status.as_deref() {
        None => RewardRuleStatus::Draft,
        Some(token) => RewardRuleStatus::parse(token).ok_or_else(|| {
            appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_reward_rule_status_invalid",
                "status is not a known reward rule status",
            )
        })?,
    };
    let reward_type = RewardType::parse(request.reward_type.as_deref().unwrap_or("points"));
    if reward_type.as_str().trim().is_empty() {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_reward_rule_type_invalid",
            "rewardType is required",
        ));
    }
    let amount = request.amount.as_deref().unwrap_or("").trim().to_owned();
    if !is_positive_decimal(&amount) {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_reward_rule_amount_invalid",
            "amount must be a positive decimal string",
        ));
    }
    let target = match request.target.as_deref() {
        None => RewardTarget::Inviter,
        Some(token) => RewardTarget::parse(token).ok_or_else(|| {
            appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_reward_rule_target_invalid",
                "target is not a known reward target",
            )
        })?,
    };
    let trigger = match request.trigger.as_deref() {
        None => RewardTrigger::Registration,
        Some(token) => RewardTrigger::parse(token).ok_or_else(|| {
            appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_reward_rule_trigger_invalid",
                "trigger is not a known reward trigger",
            )
        })?,
    };
    let max_grants_per_inviter = request.max_grants_per_inviter.unwrap_or(0);
    if max_grants_per_inviter < 0 {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_reward_rule_cap_invalid",
            "maxGrantsPerInviter must not be negative",
        ));
    }
    let starts_at = match request.starts_at.as_deref().map(parse_timestamp) {
        Some(Ok(value)) => value,
        Some(Err(message)) => {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_reward_rule_window_invalid",
                &message,
            ))
        }
        None => None,
    };
    let ends_at = match request.ends_at.as_deref().map(parse_timestamp) {
        Some(Ok(value)) => value,
        Some(Err(message)) => {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_reward_rule_window_invalid",
                &message,
            ))
        }
        None => None,
    };
    if let (Some(starts_at), Some(ends_at)) = (starts_at, ends_at) {
        if ends_at <= starts_at {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_reward_rule_window_invalid",
                "endsAt must be after startsAt",
            ));
        }
    }
    Ok(NormalizedRuleWrite {
        description,
        status,
        reward_type,
        amount,
        target,
        trigger,
        max_grants_per_inviter,
        starts_at,
        ends_at,
        metadata: request.metadata.clone().unwrap_or(Value::Null),
    })
}

fn reward_rule_to_json(rule: RewardRule) -> Value {
    json!({
        "rewardRuleId": rule.id,
        "name": rule.name,
        "description": rule.description,
        "status": rule.status.as_str(),
        "rewardType": rule.reward_type.as_str(),
        "amount": rule.amount,
        "target": rule.target.as_str(),
        "trigger": rule.trigger.as_str(),
        "maxGrantsPerInviter": rule.max_grants_per_inviter,
        "startsAt": rule.starts_at.map(|at| at.to_rfc3339()),
        "endsAt": rule.ends_at.map(|at| at.to_rfc3339()),
        "metadata": rule.metadata,
        "createdAt": rule.created_at.to_rfc3339(),
        "updatedAt": rule.updated_at.to_rfc3339(),
    })
}

// ── Reward grants ───────────────────────────────────────────────

async fn list_reward_grants(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Query(query): Query<ListQuery>,
) -> Response {
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let (page, page_size) = page_bounds(query.page, query.page_size);
    let status = match query.status.as_deref().map(RewardGrantStatus::parse) {
        Some(Some(status)) => Some(status),
        Some(None) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_invite_reward_grant_status_invalid",
                "status is not a known reward grant status",
            )
        }
        None => None,
    };
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let store = sdkwork_iam_invite_repository_sqlx::PostgresRewardGrantStore::new(pg.clone());
    let filter = ListRewardGrantsFilter {
        beneficiary_user_id: query.beneficiary_user_id,
        binding_id: query.binding_id,
        status,
    };
    match sdkwork_iam_invite_service::RewardGrantStore::list_grants(
        &store,
        &scope,
        &filter,
        page_size,
        (page - 1) * page_size,
    )
    .await
    {
        Ok(result) => appbase_ok(json!({
            "items": result.items.into_iter().map(reward_grant_to_json).collect::<Vec<_>>(),
            "pageInfo": { "mode": "offset", "page": page, "pageSize": page_size, "total": result.total },
        })),
        Err(error) => invite_error_response(error),
    }
}

async fn hold_reward_grant(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Path(grant_id): Path<String>,
    body: Bytes,
) -> Response {
    let Some(service) = admin_invite_service(&state) else {
        return service_unavailable();
    };
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    if let Err(response) = validate_identifier(&grant_id) {
        return response;
    }
    let reason: GrantActionRequest = parse_body(&body).unwrap_or_default();
    match service.hold_grant(&scope, &grant_id, reason.reason).await {
        Ok(grant) => appbase_ok(json!({ "item": reward_grant_to_json(grant) })),
        Err(error) => invite_error_response(error),
    }
}

async fn reverse_reward_grant(
    State(state): State<BackendIamState>,
    ctx: sdkwork_web_core::WebRequestContext,
    Path(grant_id): Path<String>,
) -> Response {
    let Some(service) = admin_invite_service(&state) else {
        return service_unavailable();
    };
    let scope = match scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    if let Err(response) = validate_identifier(&grant_id) {
        return response;
    }
    match service.reverse_grant(&scope, &grant_id).await {
        Ok(grant) => appbase_ok(json!({ "item": reward_grant_to_json(grant) })),
        Err(error) => invite_error_response(error),
    }
}

fn reward_grant_to_json(grant: sdkwork_iam_invite_service::RewardGrant) -> Value {
    json!({
        "rewardGrantId": grant.id,
        "bindingId": grant.binding_id,
        "rewardRuleId": grant.rule_id,
        "beneficiaryUserId": grant.beneficiary_user_id,
        "target": grant.target.as_str(),
        "rewardType": grant.reward_type.as_str(),
        "amount": grant.amount,
        "status": grant.status.as_str(),
        "attemptCount": grant.attempt_count,
        "externalReference": grant.external_reference,
        "lastError": grant.last_error,
        "settledAt": grant.settled_at.map(|at| at.to_rfc3339()),
        "createdAt": grant.created_at.to_rfc3339(),
        "updatedAt": grant.updated_at.to_rfc3339(),
    })
}

// ── Shared helpers ──────────────────────────────────────────────

fn scope_from_context(ctx: &sdkwork_web_core::WebRequestContext) -> Result<InviteScope, Response> {
    let tenant_id = tenant_id_from_context(ctx)?;
    Ok(InviteScope::new(
        tenant_id,
        sdkwork_iam_context_service::normalize_resolved_organization_scope(ctx.organization_id()),
    ))
}

fn page_bounds(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.filter(|value| *value >= 1).unwrap_or(1).min(100_000);
    let page_size = page_size.filter(|value| *value >= 1).unwrap_or(20).min(200);
    (page, page_size)
}

fn validate_identifier(value: &str) -> Result<(), Response> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_ID_LEN {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invite_identifier_invalid",
            "the identifier is not valid",
        ));
    }
    Ok(())
}

fn parse_body<T: serde::de::DeserializeOwned>(body: &Bytes) -> Result<T, Response> {
    serde_json::from_slice(body).map_err(|_| {
        appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_invalid_request_body",
            "request body is not valid for this operation",
        )
    })
}

fn parse_timestamp(value: &str) -> Result<Option<DateTime<Utc>>, String> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    DateTime::parse_from_rfc3339(value.trim())
        .map(|value| Some(value.with_timezone(&Utc)))
        .map_err(|_| "timestamps must be RFC 3339 instants".to_owned())
}

/// True when `value` is a positive decimal with at most 6 fraction digits.
///
/// The ledger column is `NUMERIC(20, 6)`; a value with more precision would be
/// silently rounded by the database, so it is rejected here instead. Positivity
/// is judged on the whole decimal, not on the integer part: `0.000001` is a
/// positive amount, and the ledger must be able to express it.
fn is_positive_decimal(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_AMOUNT_LEN {
        return false;
    }
    let (integer, fraction) = match value.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (value, None),
    };
    if integer.is_empty() || !integer.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    if let Some(fraction) = fraction {
        if fraction.is_empty()
            || fraction.len() > 6
            || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        {
            return false;
        }
    }
    // At least one non-zero digit anywhere means the amount is above zero.
    value
        .bytes()
        .any(|byte| byte.is_ascii_digit() && byte != b'0')
}

fn admin_invite_service(state: &BackendIamState) -> Option<Arc<InviteService>> {
    if let Some(service) = ADMIN_INVITE_SERVICE.get() {
        return Some(Arc::clone(service));
    }
    let pg = postgres_pool_or_error(state).ok()?;
    let repository = sdkwork_iam_invite_repository_sqlx::PostgresInviteRepository::new(pg.clone());
    let service = InviteServiceBuilder::new()
        .policy_store(repository.policy.clone())
        .code_store(repository.codes.clone())
        .binding_store(repository.bindings.clone())
        .acceptance_store(repository.acceptance.clone())
        .rule_store(repository.rules.clone())
        .grant_store(repository.grants.clone())
        .statistics_store(repository.statistics(pg.clone()))
        .id_generator(Arc::new(AdminInviteUuidGenerator))
        .build()
        .ok()?;
    let service = Arc::new(service);
    let installed = ADMIN_INVITE_SERVICE.get_or_init(|| Arc::clone(&service));
    Some(Arc::clone(installed))
}

struct AdminInviteUuidGenerator;

impl InviteIdGenerator for AdminInviteUuidGenerator {
    fn next_id(&self, _resource: &'static str) -> Result<String, InviteDomainError> {
        Ok(Uuid::now_v7().to_string())
    }
}

fn invite_error_response(error: InviteDomainError) -> Response {
    if let Some(reason) = error.reason() {
        let status = match reason {
            InviteRejectReason::CodeNotFound | InviteRejectReason::RewardRuleInvalid => {
                StatusCode::NOT_FOUND
            }
            InviteRejectReason::CodeMalformed | InviteRejectReason::CodeRequired => {
                StatusCode::BAD_REQUEST
            }
            InviteRejectReason::UsageLimitReached
            | InviteRejectReason::IssuerCodeLimitReached
            | InviteRejectReason::CodeInactive
            | InviteRejectReason::AlreadyBound
            | InviteRejectReason::BoundToAnotherInviter
            | InviteRejectReason::CampaignNotActive
            | InviteRejectReason::ProgramDisabled
            | InviteRejectReason::IssuerNotAllowed
            | InviteRejectReason::FeatureUnavailable => StatusCode::CONFLICT,
            InviteRejectReason::SelfInvitation => StatusCode::BAD_REQUEST,
            InviteRejectReason::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            InviteRejectReason::RewardDispatchFailed => StatusCode::BAD_GATEWAY,
        };
        return appbase_error(status, &format!("iam_{}", reason.as_str()), reason.as_str());
    }
    service_unavailable()
}

fn service_unavailable() -> Response {
    appbase_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "iam_invite_unavailable",
        "the invite program is not available in this deployment",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_settings_update_keeps_other_switches() {
        let merged = merge_policy(
            InvitePolicy {
                enabled: true,
                register_required: true,
                login_required: false,
                ..InvitePolicy::default()
            },
            InviteSettingsUpdateRequest {
                login_required: Some(true),
                ..InviteSettingsUpdateRequest::default()
            },
        );
        assert!(merged.enabled);
        assert!(merged.register_required);
        assert!(merged.login_required);
    }

    #[test]
    fn negative_limits_are_rejected() {
        let policy = InvitePolicy {
            max_active_codes_per_user: -1,
            ..InvitePolicy::default()
        };
        assert!(validate_policy(&policy).is_err());
    }

    #[test]
    fn login_required_without_binding_is_rejected() {
        let policy = InvitePolicy {
            enabled: true,
            login_required: true,
            bind_invitee: false,
            ..InvitePolicy::default()
        };
        assert!(
            validate_policy(&policy).is_err(),
            "enabling login-required without binding would lock every account out"
        );
    }

    #[test]
    fn positive_decimal_accepts_documented_amounts() {
        for value in ["1", "100", "12.50", "0.000001"] {
            assert!(is_positive_decimal(value), "{value} must be accepted");
        }
    }

    #[test]
    fn positive_decimal_rejects_invalid_amounts() {
        for value in [
            "",
            "0",
            "0.000000",
            "-1",
            "+1",
            "1e3",
            "1.",
            ".5",
            "1.1234567",
            "abc",
        ] {
            assert!(!is_positive_decimal(value), "{value} must be rejected");
        }
    }

    #[test]
    fn timestamps_must_be_rfc3339() {
        assert!(parse_timestamp("2026-01-01T00:00:00Z")
            .expect("parse")
            .is_some());
        assert!(parse_timestamp("").expect("empty").is_none());
        assert!(parse_timestamp("2026-01-01").is_err());
    }

    #[test]
    fn page_bounds_are_clamped() {
        assert_eq!((1, 20), page_bounds(None, None));
        assert_eq!((1, 20), page_bounds(Some(0), Some(0)));
        assert_eq!((1, 200), page_bounds(Some(1), Some(10_000)));
    }

    #[test]
    fn identifiers_are_bounded() {
        assert!(validate_identifier("ok").is_ok());
        assert!(validate_identifier("  ").is_err());
        let long = "a".repeat(MAX_ID_LEN + 1);
        assert!(validate_identifier(&long).is_err());
    }

    #[test]
    fn rule_write_defaults_are_conservative() {
        let request = RewardRuleWriteRequest {
            amount: Some("100".to_owned()),
            ..RewardRuleWriteRequest::default()
        };
        let normalized = normalize_rule_write(&request).ok().expect("normalized");
        // A new rule starts as a draft so an operator cannot publish an incentive
        // by creating it by accident.
        assert_eq!(RewardRuleStatus::Draft, normalized.status);
        assert_eq!(RewardTarget::Inviter, normalized.target);
        assert_eq!(RewardTrigger::Registration, normalized.trigger);
    }
}
