//! Operator review queue for enterprise (company) certification.
//!
//! This is the backend-admin half of the flow whose applicant half lives in
//! `sdkwork-routes-iam-app-api::enterprise_certification`. Both surfaces write
//! the same three tables and share the same transition helpers, so the customer
//! page and the reviewer console can never disagree about what state an
//! organization is in.
//!
//! Three operations, matching how a reviewer actually works:
//!
//! 1. **List** the tenant's review queue, filtered by status, oldest first — the
//!    order an SLA clock cares about.
//! 2. **Retrieve** one submission with everything needed to decide: the
//!    unmasked identity documents, the evidence ids, and the representatives.
//! 3. **Decide** — approve with an optional shortened validity window, or reject
//!    with a reason the applicant will read.
//!
//! Every decision is audited (`iam_enterprise_certification.approve` /
//! `.reject`) because it changes what a company is allowed to buy.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{PgPool, Row};

use sdkwork_web_core::WebRequestContext;

use crate::backend_audit::record_backend_mutation_audit_tx;
use crate::handlers::BackendIamState;
use crate::handlers::{appbase_error, appbase_ok, postgres_pool_or_error, tenant_id_from_context};

/// `GET /backend/v3/api/iam/enterprise_certifications`
pub(crate) const CERTIFICATION_QUEUE_PATH: &str = "/backend/v3/api/iam/enterprise_certifications";

/// `GET /backend/v3/api/iam/enterprise_certifications/{certificationId}`
pub(crate) const CERTIFICATION_DETAIL_PATH: &str =
    "/backend/v3/api/iam/enterprise_certifications/{certificationId}";

/// `POST /backend/v3/api/iam/enterprise_certifications/{certificationId}/approval`
pub(crate) const CERTIFICATION_APPROVAL_PATH: &str =
    "/backend/v3/api/iam/enterprise_certifications/{certificationId}/approval";

/// `POST /backend/v3/api/iam/enterprise_certifications/{certificationId}/rejection`
pub(crate) const CERTIFICATION_REJECTION_PATH: &str =
    "/backend/v3/api/iam/enterprise_certifications/{certificationId}/rejection";

/// Applies the review routes onto an existing backend router.
///
/// The backend router is composed by chaining `apply_*` functions (rather than
/// `merge`) so every module contributes to one state type and the write-rate
/// limit layer is applied once, at the end, by the caller.
pub(crate) fn apply_enterprise_certification_review_routes(
    router: Router<BackendIamState>,
) -> Router<BackendIamState> {
    router
        .route(CERTIFICATION_QUEUE_PATH, get(list_certifications))
        .route(CERTIFICATION_DETAIL_PATH, get(retrieve_certification))
        .route(CERTIFICATION_APPROVAL_PATH, post(approve_certification))
        .route(CERTIFICATION_REJECTION_PATH, post(reject_certification))
}

/// Body of the approval command.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApprovalCommand {
    /// Reviewer-facing note; never shown to the applicant verbatim.
    #[serde(default)]
    pub(crate) reviewer_comment: Option<String>,
    /// Validity window in days; the server default applies when omitted.
    #[serde(default)]
    pub(crate) validity_days: Option<i64>,
}

/// Body of the rejection command.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RejectionCommand {
    /// Reason shown to the applicant; required, because a rejection without a
    /// reason leaves them resubmitting the same document.
    pub(crate) reason: String,
    /// Reviewer-facing note; never shown to the applicant verbatim.
    #[serde(default)]
    pub(crate) reviewer_comment: Option<String>,
}

/// Review statuses a queue filter may address.
const REVIEW_STATUSES: &[&str] = &["pending", "verified", "rejected", "expired", "revoked"];

fn review_invalid(field: &str, detail: &str) -> Response {
    appbase_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "iam_enterprise_certification_invalid",
        &format!("{field}: {detail}"),
    )
}

fn review_unavailable(detail: &str) -> Response {
    appbase_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "iam_enterprise_certification_unavailable",
        detail,
    )
}

/// `GET /backend/v3/api/iam/enterprise_certifications`
///
/// Lists the tenant's submissions, oldest first within a status so an operator
/// works the queue in the order it arrived.
pub(crate) async fn list_certifications(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(value) => value.clone(),
        Err(response) => return response,
    };
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(value) => value.to_owned(),
        Err(response) => return response,
    };
    let status = query
        .get("status")
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty());
    if let Some(status) = status.as_deref() {
        if !REVIEW_STATUSES.contains(&status) {
            return review_invalid("status", "status is not a review status");
        }
    }
    let page = query
        .get("page")
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value >= 1)
        .unwrap_or(1);
    let page_size = query
        .get("page_size")
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value >= 1 && *value <= 200)
        .unwrap_or(20);

    let total: i64 = match sqlx::query(
        "SELECT COUNT(*) AS total FROM iam_enterprise_certification \
         WHERE tenant_id = $1 AND ($2::text IS NULL OR status = $2)",
    )
    .bind(&tenant_id)
    .bind(&status)
    .fetch_one(&pg)
    .await
    {
        Ok(row) => row.try_get("total").unwrap_or(0),
        Err(_) => return review_unavailable("the review queue could not be read"),
    };

    let rows = match sqlx::query(
        "SELECT c.id, c.organization_id, o.name AS organization_name, c.jurisdiction, \
                c.entity_type, c.subject_id_type, c.subject_id, c.legal_name, c.status, \
                c.verification_method, \
                to_char(c.submitted_at AT TIME ZONE 'UTC', \
                        'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS submitted_at, \
                to_char(c.decided_at AT TIME ZONE 'UTC', \
                        'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS decided_at, \
                c.rejection_reason \
         FROM iam_enterprise_certification c \
         LEFT JOIN iam_organization o ON o.tenant_id = c.tenant_id AND o.id = c.organization_id \
         WHERE c.tenant_id = $1 AND ($2::text IS NULL OR c.status = $2) \
         ORDER BY c.submitted_at ASC NULLS LAST, c.created_at ASC \
         LIMIT $3 OFFSET $4",
    )
    .bind(&tenant_id)
    .bind(&status)
    .bind(page_size)
    .bind((page - 1) * page_size)
    .fetch_all(&pg)
    .await
    {
        Ok(rows) => rows,
        Err(_) => return review_unavailable("the review queue could not be read"),
    };

    let items: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "certificationId": row.try_get::<String, _>("id").unwrap_or_default(),
                "organizationId": row.try_get::<String, _>("organization_id").unwrap_or_default(),
                "organizationName": row.try_get::<Option<String>, _>("organization_name").ok().flatten(),
                "jurisdiction": row.try_get::<String, _>("jurisdiction").unwrap_or_default(),
                "entityType": row.try_get::<String, _>("entity_type").unwrap_or_default(),
                "legalName": row.try_get::<String, _>("legal_name").unwrap_or_default(),
                "subjectIdType": row.try_get::<String, _>("subject_id_type").unwrap_or_default(),
                "subjectId": row.try_get::<String, _>("subject_id").unwrap_or_default(),
                "status": row.try_get::<String, _>("status").unwrap_or_default(),
                "verificationMethod": row
                    .try_get::<String, _>("verification_method")
                    .unwrap_or_else(|_| "manual".to_owned()),
                "submittedAt": row.try_get::<Option<String>, _>("submitted_at").ok().flatten(),
                "decidedAt": row.try_get::<Option<String>, _>("decided_at").ok().flatten(),
                "rejectionReason": row.try_get::<Option<String>, _>("rejection_reason").ok().flatten(),
            })
        })
        .collect();

    appbase_ok(json!({
        "items": items,
        "pageInfo": {
            "mode": "offset",
            "page": page,
            "pageSize": page_size,
            "totalItems": total.to_string(),
            "totalPages": (total + page_size - 1) / page_size,
            "hasMore": page * page_size < total,
        },
    }))
}

/// `GET /backend/v3/api/iam/enterprise_certifications/{certificationId}`
///
/// Answers everything a reviewer needs to decide, including the **unmasked**
/// identity numbers and the evidence ids. This is the one place those values are
/// projected, which is what keeps the applicant-facing read masked.
pub(crate) async fn retrieve_certification(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(certification_id): Path<String>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(value) => value.clone(),
        Err(response) => return response,
    };
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(value) => value.to_owned(),
        Err(response) => return response,
    };

    let row = match sqlx::query(
        "SELECT c.*, o.name AS organization_name, \
                to_char(c.submitted_at AT TIME ZONE 'UTC', \
                        'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS submitted_at, \
                to_char(c.decided_at AT TIME ZONE 'UTC', \
                        'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS decided_at, \
                to_char(c.valid_until AT TIME ZONE 'UTC', \
                        'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS valid_until \
         FROM iam_enterprise_certification c \
         LEFT JOIN iam_organization o ON o.tenant_id = c.tenant_id AND o.id = c.organization_id \
         WHERE c.tenant_id = $1 AND c.id = $2",
    )
    .bind(&tenant_id)
    .bind(&certification_id)
    .fetch_optional(&pg)
    .await
    {
        Ok(row) => row,
        Err(_) => return review_unavailable("the certification could not be read"),
    };
    let Some(row) = row else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_enterprise_certification_not_found",
            "certification does not exist in this tenant",
        );
    };

    let organization_id: String = row.try_get("organization_id").unwrap_or_default();
    let representatives = match sqlx::query(
        "SELECT id, role, full_name, phone, phone_country_code, email, id_document_type, \
                id_document_number, id_document_country, status \
         FROM iam_organization_representative \
         WHERE tenant_id = $1 AND organization_id = $2 AND status = 'active' \
         ORDER BY CASE role WHEN 'legal_representative' THEN 0 ELSE 1 END",
    )
    .bind(&tenant_id)
    .bind(&organization_id)
    .fetch_all(&pg)
    .await
    {
        Ok(rows) => rows,
        Err(_) => return review_unavailable("representatives could not be read"),
    };
    let evidence = match sqlx::query(
        "SELECT id, evidence_kind, mime_type, byte_size, original_file_name, status \
         FROM iam_enterprise_certification_evidence \
         WHERE tenant_id = $1 AND certification_id = $2 ORDER BY evidence_kind, created_at",
    )
    .bind(&tenant_id)
    .bind(&certification_id)
    .fetch_all(&pg)
    .await
    {
        Ok(rows) => rows,
        Err(_) => return review_unavailable("evidence could not be read"),
    };

    let supporting_raw: String = row
        .try_get::<Option<String>, _>("supporting_evidence_ids")
        .ok()
        .flatten()
        .unwrap_or_else(|| "[]".to_owned());

    appbase_ok(json!({
        "item": {
            "certificationId": row.try_get::<String, _>("id").unwrap_or_default(),
            "organizationId": organization_id,
            "organizationName": row.try_get::<Option<String>, _>("organization_name").ok().flatten(),
            "jurisdiction": row.try_get::<String, _>("jurisdiction").unwrap_or_default(),
            "entityType": row.try_get::<String, _>("entity_type").unwrap_or_default(),
            "subjectIdType": row.try_get::<String, _>("subject_id_type").unwrap_or_default(),
            "subjectId": row.try_get::<String, _>("subject_id").unwrap_or_default(),
            "registrationCountry": row
                .try_get::<Option<String>, _>("registration_country")
                .ok()
                .flatten(),
            "taxId": row.try_get::<Option<String>, _>("tax_id").ok().flatten(),
            "legalName": row.try_get::<String, _>("legal_name").unwrap_or_default(),
            "tradingName": row.try_get::<Option<String>, _>("trading_name").ok().flatten(),
            "registeredAddress": row
                .try_get::<Option<String>, _>("registered_address")
                .ok()
                .flatten(),
            "licenseEvidenceId": row
                .try_get::<Option<String>, _>("license_evidence_id")
                .ok()
                .flatten(),
            "supportingEvidenceIds": serde_json::from_str::<Vec<String>>(&supporting_raw)
                .unwrap_or_default(),
            "verificationMethod": row
                .try_get::<String, _>("verification_method")
                .unwrap_or_else(|_| "manual".to_owned()),
            "vendorReference": row.try_get::<Option<String>, _>("vendor_reference").ok().flatten(),
            "status": row.try_get::<String, _>("status").unwrap_or_default(),
            "submittedAt": row.try_get::<Option<String>, _>("submitted_at").ok().flatten(),
            "submittedBy": row.try_get::<String, _>("submitted_by").unwrap_or_default(),
            "decidedAt": row.try_get::<Option<String>, _>("decided_at").ok().flatten(),
            "reviewedBy": row.try_get::<Option<String>, _>("reviewed_by").ok().flatten(),
            "rejectionReason": row.try_get::<Option<String>, _>("rejection_reason").ok().flatten(),
            "reviewerComment": row.try_get::<Option<String>, _>("reviewer_comment").ok().flatten(),
            "validFrom": row.try_get::<Option<String>, _>("valid_from").ok().flatten(),
            "validUntil": row.try_get::<Option<String>, _>("valid_until").ok().flatten(),
            "representatives": representatives.iter().map(|row| json!({
                "representativeId": row.try_get::<String, _>("id").unwrap_or_default(),
                "role": row.try_get::<String, _>("role").unwrap_or_default(),
                "fullName": row.try_get::<String, _>("full_name").unwrap_or_default(),
                // Unmasked by design: a reviewer must compare the document number
                // against the uploaded scan, which a masked value cannot support.
                "phone": row.try_get::<String, _>("phone").unwrap_or_default(),
                "phoneCountryCode": row
                    .try_get::<Option<String>, _>("phone_country_code")
                    .ok()
                    .flatten(),
                "email": row.try_get::<Option<String>, _>("email").ok().flatten(),
                "idDocumentType": row
                    .try_get::<Option<String>, _>("id_document_type")
                    .ok()
                    .flatten(),
                "idDocumentNumber": row
                    .try_get::<Option<String>, _>("id_document_number")
                    .ok()
                    .flatten(),
                "idDocumentCountry": row
                    .try_get::<Option<String>, _>("id_document_country")
                    .ok()
                    .flatten(),
            })).collect::<Vec<_>>(),
            "evidence": evidence.iter().map(|row| json!({
                "evidenceId": row.try_get::<String, _>("id").unwrap_or_default(),
                "evidenceKind": row.try_get::<String, _>("evidence_kind").unwrap_or_default(),
                "mimeType": row.try_get::<String, _>("mime_type").unwrap_or_default(),
                "byteSize": row.try_get::<i64, _>("byte_size").unwrap_or(0),
                "fileName": row
                    .try_get::<Option<String>, _>("original_file_name")
                    .ok()
                    .flatten(),
                "status": row.try_get::<String, _>("status").unwrap_or_default(),
            })).collect::<Vec<_>>(),
        },
    }))
}

/// `POST /backend/v3/api/iam/enterprise_certifications/{certificationId}/approval`
///
/// Approves one pending attempt and starts its validity window.
pub(crate) async fn approve_certification(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(certification_id): Path<String>,
    Json(body): Json<ApprovalCommand>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(value) => value.clone(),
        Err(response) => return response,
    };
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(value) => value.to_owned(),
        Err(response) => return response,
    };
    if let Some(days) = body.validity_days {
        if !(1..=1095).contains(&days) {
            return review_invalid("validityDays", "validityDays must be between 1 and 1095");
        }
    }
    match approve_attempt_tx(&pg, &ctx, &tenant_id, &certification_id, body.validity_days).await {
        Ok(()) => {}
        Err(message) if message.contains("not awaiting review") => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_enterprise_certification_state_conflict",
                &message,
            );
        }
        Err(message) => return review_unavailable(&message),
    }
    appbase_ok(json!({
        "item": { "certificationId": certification_id, "status": "verified" },
    }))
}

/// `POST /backend/v3/api/iam/enterprise_certifications/{certificationId}/rejection`
///
/// Rejects one pending attempt with the reason the applicant will read.
pub(crate) async fn reject_certification(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(certification_id): Path<String>,
    Json(body): Json<RejectionCommand>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(value) => value.clone(),
        Err(response) => return response,
    };
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(value) => value.to_owned(),
        Err(response) => return response,
    };
    let reason = body.reason.trim();
    if reason.is_empty() || reason.chars().count() > 500 {
        return review_invalid(
            "reason",
            "a rejection reason between 1 and 500 characters is required",
        );
    }
    match reject_attempt_tx(
        &pg,
        &ctx,
        &tenant_id,
        &certification_id,
        reason,
        body.reviewer_comment.as_deref(),
    )
    .await
    {
        Ok(()) => {}
        Err(message) if message.contains("not awaiting review") => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_enterprise_certification_state_conflict",
                &message,
            );
        }
        Err(message) => return review_unavailable(&message),
    }
    appbase_ok(json!({
        "item": { "certificationId": certification_id, "status": "rejected" },
    }))
}

/// Resolves the reviewer's user id from the verified context.
fn reviewer_id(ctx: &WebRequestContext) -> String {
    ctx.principal
        .as_ref()
        .map(|principal| principal.user_id().to_owned())
        .unwrap_or_else(|| "system".to_owned())
}

/// Approves one pending attempt inside its own transaction.
///
/// The transition lives here rather than in the app-api crate because this crate
/// does not depend on it, and a reviewer console that could not decide without
/// loading the applicant surface would be the wrong dependency direction. Both
/// copies write the same two tables under the same row lock; the audit row is
/// written in the same transaction, so a committed decision always has its
/// evidence.
pub(crate) async fn approve_attempt_tx(
    pg: &PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
    certification_id: &str,
    validity_days: Option<i64>,
) -> Result<(), String> {
    let days = validity_days
        .unwrap_or(DEFAULT_VALIDITY_DAYS)
        .clamp(1, 1095);
    let mut tx = pg
        .begin()
        .await
        .map_err(|_| "the approval could not be started".to_owned())?;
    let row = sqlx::query(
        "UPDATE iam_enterprise_certification SET status = 'verified', \
         decided_at = CURRENT_TIMESTAMP, reviewed_by = $1, valid_from = CURRENT_TIMESTAMP, \
         valid_until = CURRENT_TIMESTAMP + make_interval(days => $2), updated_at = CURRENT_TIMESTAMP \
         WHERE tenant_id = $3 AND id = $4 AND status = 'pending' \
         RETURNING organization_id",
    )
    .bind(reviewer_id(ctx))
    .bind(days as i32)
    .bind(tenant_id)
    .bind(certification_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| "the approval could not be stored".to_owned())?;
    let Some(row) = row else {
        return Err("the certification is not awaiting review".to_owned());
    };
    let organization_id: String = row
        .try_get("organization_id")
        .map_err(|_| "the approval could not be read back".to_owned())?;
    set_organization_verification_tx(&mut tx, tenant_id, &organization_id, "verified").await?;
    record_backend_mutation_audit_tx(
        &mut *tx,
        ctx,
        "iam_enterprise_certification.approve",
        "iam_enterprise_certification",
        certification_id,
        json!({ "validityDays": days, "organizationId": organization_id }),
    )
    .await?;
    tx.commit()
        .await
        .map_err(|_| "the approval could not be committed".to_owned())
}

/// Rejects one pending attempt inside its own transaction.
pub(crate) async fn reject_attempt_tx(
    pg: &PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
    certification_id: &str,
    reason: &str,
    reviewer_comment: Option<&str>,
) -> Result<(), String> {
    let mut tx = pg
        .begin()
        .await
        .map_err(|_| "the rejection could not be started".to_owned())?;
    let row = sqlx::query(
        "UPDATE iam_enterprise_certification SET status = 'rejected', \
         decided_at = CURRENT_TIMESTAMP, reviewed_by = $1, rejection_reason = $2, \
         reviewer_comment = $3, updated_at = CURRENT_TIMESTAMP \
         WHERE tenant_id = $4 AND id = $5 AND status = 'pending' \
         RETURNING organization_id",
    )
    .bind(reviewer_id(ctx))
    .bind(reason)
    .bind(reviewer_comment)
    .bind(tenant_id)
    .bind(certification_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| "the rejection could not be stored".to_owned())?;
    let Some(row) = row else {
        return Err("the certification is not awaiting review".to_owned());
    };
    let organization_id: String = row
        .try_get("organization_id")
        .map_err(|_| "the rejection could not be read back".to_owned())?;
    set_organization_verification_tx(&mut tx, tenant_id, &organization_id, "rejected").await?;
    record_backend_mutation_audit_tx(
        &mut *tx,
        ctx,
        "iam_enterprise_certification.reject",
        "iam_enterprise_certification",
        certification_id,
        json!({ "reason": reason, "organizationId": organization_id }),
    )
    .await?;
    tx.commit()
        .await
        .map_err(|_| "the rejection could not be committed".to_owned())
}

/// Keeps `iam_organization.verification_status` in step with the attempt.
async fn set_organization_verification_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: &str,
    organization_id: &str,
    status: &str,
) -> Result<(), String> {
    sqlx::query(
        "UPDATE iam_organization SET verification_status = $1, \
         updated_at = to_char(CURRENT_TIMESTAMP AT TIME ZONE 'UTC', \
                              'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"') \
         WHERE tenant_id = $2 AND id = $3",
    )
    .bind(status)
    .bind(tenant_id)
    .bind(organization_id)
    .execute(&mut **tx)
    .await
    .map(|_| ())
    .map_err(|_| "the organization status could not be updated".to_owned())
}

/// Default validity window of an approval, in days.
const DEFAULT_VALIDITY_DAYS: i64 = 365;
