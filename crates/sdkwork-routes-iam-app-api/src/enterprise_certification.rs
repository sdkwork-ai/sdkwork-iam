//! Self-service enterprise (company) certification for one organization.
//!
//! A person who wants to buy an organization-billed product needs a certified
//! company behind the account. This module owns the applicant-facing half of
//! that flow; the operator half (review queue, approve, reject) lives in the
//! IAM backend-api surface and writes the same two tables, so the customer view
//! and the reviewer view can never disagree about state.
//!
//! ## Ownership
//!
//! - `iam_organization.verification_status` is the coarse state machine, kept in
//!   step with the newest attempt by `transition_organization_status_tx`.
//! - `iam_enterprise_certification` is one review attempt (see migration 0063);
//!   a rejected attempt stays readable so a re-submission keeps its history.
//! - `iam_organization_representative` is the people the attempt collected.
//! - `iam_enterprise_certification_evidence` is the admission record for an
//!   uploaded file; bytes live in the media store under a server-generated,
//!   content-addressed key.
//!
//! ## Jurisdictions
//!
//! `CN` and `OVERSEAS` are two schema profiles over one state machine, not two
//! flows: the same endpoint accepts either, and the profiles endpoint publishes
//! the field requirements each one enforces so a client renders the right form
//! without hard-coding the split. Overseas verification is human review by
//! default and accepts a pluggable KYB decision through
//! `verificationMethod = 'vendor'`; see the enterprise certification ADR in
//! `docs/architecture/decisions`.
//!
//! ## Identity
//!
//! Every handler resolves the caller from the verified `WebRequestContext` and
//! binds the session `tenant_id`. The organization the attempt certifies is an
//! explicit **target** on the path, authorized against the caller's own active
//! membership there: certifying an organization is an administration operation
//! on that organization, never an ambient-scope read.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};

use sdkwork_web_core::WebRequestContext;

use crate::handlers::postgres_pool_or_error;
use crate::responses::{
    appbase_created, appbase_error, appbase_ok, iam_permission_forbidden_error,
    iam_session_required_error,
};
use crate::state::LocalIamState;
use crate::tokens::resolve_session_from_context;

/// Upper bound of supporting evidence files attached to one attempt.
const MAX_SUPPORTING_EVIDENCE: usize = 8;

/// Longest accepted free-text value (legal name, address, comment).
const MAX_TEXT_LEN: usize = 512;

/// Membership kinds allowed to certify the organization.
const CERTIFYING_MEMBERSHIP_KINDS: &[&str] = &["owner", "admin"];

/// How long an approved certification stays valid before it needs renewal.
///
/// Company registration data (shareholders, directors, registered address)
/// changes; an evergreen verification would drift from the registry. A reviewer
/// may shorten this window on approval.
pub(crate) const DEFAULT_VALIDITY_DAYS: i64 = 365;

/// Largest evidence file accepted, before base64 expansion.
///
/// A scanned business license or certificate of incorporation is well under
/// 5 MiB; the ceiling exists so one request cannot stream a large payload into
/// memory before the size check runs.
pub(crate) const MAX_EVIDENCE_BYTES: usize = 5 * 1024 * 1024;

/// `GET` — jurisdiction schema profiles and accepted vocabulary.
pub(crate) const CERTIFICATION_PROFILES_PATH: &str =
    "/app/v3/api/iam/enterprise_certification_profiles";

/// `POST` — upload one evidence file (base64 JSON body).
pub(crate) const CERTIFICATION_EVIDENCE_PATH: &str =
    "/app/v3/api/iam/enterprise_certifications/evidence";

/// `POST` — submit a new review attempt.
pub(crate) const CERTIFICATION_COLLECTION_PATH: &str =
    "/app/v3/api/iam/organizations/{organizationId}/enterprise_certification";

/// `GET` — the current certification state of one organization.
pub(crate) const CERTIFICATION_PATH: &str =
    "/app/v3/api/iam/organizations/{organizationId}/enterprise_certification";

/// `POST` — resubmit after a rejection or an expiry (a new attempt, never an
/// overwrite).
pub(crate) const CERTIFICATION_RESUBMISSION_PATH: &str =
    "/app/v3/api/iam/organizations/{organizationId}/enterprise_certification/resubmissions";

/// Binds the enterprise certification routes to the surface's shared state.
pub(crate) fn enterprise_certification_routes() -> Router<LocalIamState> {
    Router::new()
        .route(
            CERTIFICATION_PROFILES_PATH,
            get(retrieve_certification_profiles),
        )
        .route(
            CERTIFICATION_EVIDENCE_PATH,
            post(create_certification_evidence),
        )
        .route(
            CERTIFICATION_COLLECTION_PATH,
            post(create_enterprise_certification),
        )
        .route(CERTIFICATION_PATH, get(retrieve_enterprise_certification))
        .route(
            CERTIFICATION_RESUBMISSION_PATH,
            post(create_enterprise_certification_resubmission),
        )
}

// ---------------------------------------------------------------------------
// Vocabulary
// ---------------------------------------------------------------------------

/// Legal entity types accepted per jurisdiction.
///
/// The codes are jurisdiction-neutral where the concept is, and CN-specific
/// where Chinese company law distinguishes them: a 个体工商户 is not a company,
/// and a 分支机构 is certified as part of its parent.
static ENTITY_TYPES: &[(&str, &str)] = &[
    ("CN", "enterprise_legal_person"),
    ("CN", "individual_business"),
    ("CN", "branch"),
    ("OVERSEAS", "company"),
    ("OVERSEAS", "llp"),
    ("OVERSEAS", "partnership"),
    ("OVERSEAS", "sole_trader"),
    ("OVERSEAS", "non_profit"),
];

/// Subject identifier types accepted per jurisdiction.
static SUBJECT_ID_TYPES: &[(&str, &str)] = &[
    ("CN", "unified_social_credit_code"),
    ("OVERSEAS", "registration_number"),
];

/// Evidence kinds a submission may attach.
const EVIDENCE_KINDS: &[&str] = &[
    "business_license",
    "certificate_of_incorporation",
    "authorization_letter",
    "legal_representative_id",
    "other",
];

/// The evidence kind that carries the primary certificate of record.
fn primary_evidence_kind(jurisdiction: &str) -> &'static str {
    match jurisdiction {
        "CN" => "business_license",
        _ => "certificate_of_incorporation",
    }
}

/// MIME types an evidence upload may carry after magic-byte sniffing.
static ACCEPTED_EVIDENCE_MIME_TYPES: &[&str] =
    &["image/jpeg", "image/png", "image/webp", "application/pdf"];

/// Decides the real MIME type from the file's leading bytes.
///
/// The client's declared `Content-Type` is only a hint: a request must not be
/// able to store an executable or an HTML document under an image label and
/// have it served back to a reviewer later.
///
/// @param bytes - the decoded payload.
/// @returns the sniffed MIME type when it is supported, otherwise `None`.
pub(crate) fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some("image/jpeg");
    }
    if bytes.len() >= 8 && bytes[0..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some("image/png");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() >= 5 && &bytes[0..5] == b"%PDF-" {
        return Some("application/pdf");
    }
    None
}

/// File extension used in the content-addressed object key.
fn evidence_file_extension(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "pdf",
    }
}

// ---------------------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------------------

/// Weights of the 18-character unified social credit code check digit
/// (GB 32100-2015).
const USCC_WEIGHTS: [u32; 17] = [
    1, 3, 9, 27, 19, 26, 16, 17, 20, 29, 25, 13, 8, 24, 10, 30, 28,
];

/// Code alphabet of the unified social credit code; index 31 is not issued.
const USCC_ALPHABET: &[u8] = b"0123456789ABCDEFGHJKLMNPQRTUWXY";

/// Verifies a unified social credit code (统一社会信用代码) per GB 32100-2015.
///
/// The check digit is a modulo-31 weighted sum, and the alphabet deliberately
/// omits `I`, `O`, `S`, `V`, and `Z` so they cannot be confused with digits.
/// Rejecting a mistyped code at submission time is the difference between a
/// reviewer catching it in minutes and the applicant waiting days for a
/// rejection they cannot diagnose.
///
/// @param code - the applicant-supplied code, case insensitive.
/// @returns `true` when the format and the check digit are both valid.
pub fn is_valid_unified_social_credit_code(code: &str) -> bool {
    let normalized = code.trim().to_ascii_uppercase();
    let bytes = normalized.as_bytes();
    if bytes.len() != 18 {
        return false;
    }
    let Some(check) = USCC_ALPHABET.iter().position(|value| *value == bytes[17]) else {
        return false;
    };
    let mut sum = 0u32;
    for (index, byte) in bytes[0..17].iter().enumerate() {
        let Some(value) = USCC_ALPHABET.iter().position(|entry| *entry == *byte) else {
            return false;
        };
        sum += (value as u32) * USCC_WEIGHTS[index];
    }
    let remainder = sum % 31;
    let expected: usize = if remainder == 0 {
        0
    } else {
        (31 - remainder) as usize
    };
    expected == check
}

/// Weights and mapping table of the 18-digit resident identity card (GB 11643).
const CN_ID_WEIGHTS: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
const CN_ID_CHECK: [char; 11] = ['1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2'];

/// Verifies an 18-digit resident identity card number (居民身份证号码).
///
/// The legal representative's identity is the strongest claim the flow
/// collects; a checksum failure here means a typo that would otherwise reach a
/// human reviewer.
///
/// @param value - the upper-cased candidate.
/// @returns `true` when the birth date is plausible and the check character
///   matches.
pub fn is_valid_cn_id_document(value: &str) -> bool {
    let characters: Vec<char> = value.chars().collect();
    if characters.len() != 18 {
        return false;
    }
    if !characters[..17].iter().all(char::is_ascii_digit) {
        return false;
    }
    let birth: String = characters[6..14].iter().collect();
    let year = birth[..4].parse::<u32>().unwrap_or(0);
    let month = birth[4..6].parse::<u32>().unwrap_or(0);
    let day = birth[6..8].parse::<u32>().unwrap_or(0);
    if !(1900..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return false;
    }
    let mut sum = 0u32;
    for (index, character) in characters[..17].iter().enumerate() {
        let Some(digit) = character.to_digit(10) else {
            return false;
        };
        sum += digit * CN_ID_WEIGHTS[index];
    }
    CN_ID_CHECK[(sum % 11) as usize] == characters[17]
}

/// Trims a free-text value and enforces the stored length ceiling.
///
/// @param raw - the candidate value; `None` and blank strings normalize to
///   `None`.
/// @returns the trimmed value, or `None` when it is blank or over-long.
fn normalize_text(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let length = trimmed.chars().count();
    if length > MAX_TEXT_LEN {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Normalizes a phone number to E.164.
///
/// The representative phone is stored in one canonical shape so two submissions
/// of the same number compare equal and a reviewer sees a dialable value.
///
/// @param country_code - the dial prefix without `+`, e.g. `86` or `1`.
/// @param raw - the national or international number as typed, with any
///   spaces, dashes, or parentheses.
/// @returns the normalized `+<country><number>` value when it is a plausible
///   E.164 number.
pub(crate) fn normalize_phone(country_code: Option<&str>, raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let country: String = country_code
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let is_international = raw.trim_start().starts_with('+');
    let combined = if is_international {
        digits
    } else if !country.is_empty() && !digits.starts_with(&country) {
        format!("{country}{digits}")
    } else if !country.is_empty() {
        digits
    } else {
        return None;
    };
    // E.164 allows at most 15 digits; a shorter value is a typo rather than an
    // international number.
    if !(7..=15).contains(&combined.len()) {
        return None;
    }
    if combined.starts_with('0') {
        return None;
    }
    Some(format!("+{combined}"))
}

/// Masks an identifier so a read can show it without disclosing it.
///
/// @param value - the stored identifier.
/// @returns the value with all but the last four characters replaced.
fn mask_identifier(value: &str) -> String {
    let characters: Vec<char> = value.chars().collect();
    if characters.len() <= 4 {
        return "*".repeat(characters.len());
    }
    let visible: String = characters[characters.len() - 4..].iter().collect();
    let hidden = "*".repeat(characters.len() - 4);
    format!("{hidden}{visible}")
}

/// Masks a phone number, keeping the dial prefix and the last two digits.
fn mask_phone(value: &str) -> String {
    let characters: Vec<char> = value.chars().collect();
    if characters.len() <= 6 {
        return mask_identifier(value);
    }
    let head: String = characters[..3].iter().collect();
    let tail: String = characters[characters.len() - 2..].iter().collect();
    format!("{head}{}{tail}", "*".repeat(characters.len() - 5))
}

// ---------------------------------------------------------------------------
// Error responses
// ---------------------------------------------------------------------------

fn certification_unavailable(message: &str) -> Response {
    appbase_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "iam_enterprise_certification_unavailable",
        message,
    )
}

/// Builds the `422 problem+json` for one rejected field.
///
/// The detail carries `field|reason|explanation`. A generated SDK surfaces
/// `ProblemDetail.detail` verbatim, so the first segment is what the client
/// component switches on to focus the offending input while the last segment is
/// what a person reads.
fn certification_invalid(field: &str, reason: &str, detail: &str) -> Response {
    appbase_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "iam_enterprise_certification_invalid",
        &format!("{field}|{reason}|{detail}"),
    )
}

fn certification_state_conflict(detail: &str) -> Response {
    appbase_error(
        StatusCode::CONFLICT,
        "iam_enterprise_certification_state_conflict",
        detail,
    )
}

// ---------------------------------------------------------------------------
// Request bodies
// ---------------------------------------------------------------------------

/// One representative the submission collects.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RepresentativeCommand {
    /// `legal_representative` | `business_administrator`.
    pub(crate) role: String,
    pub(crate) full_name: String,
    pub(crate) phone: String,
    #[serde(default)]
    pub(crate) phone_country_code: Option<String>,
    #[serde(default)]
    pub(crate) email: Option<String>,
    #[serde(default)]
    pub(crate) id_document_type: Option<String>,
    #[serde(default)]
    pub(crate) id_document_number: Option<String>,
    #[serde(default)]
    pub(crate) id_document_country: Option<String>,
    #[serde(default)]
    pub(crate) attestation_accepted: bool,
}

/// Body of `POST .../enterprise_certification` and its resubmission twin.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnterpriseCertificationCommand {
    /// `CN` | `OVERSEAS`; omitted means `CN`, the audience this surface was
    /// introduced for. A wrong choice is recoverable before the reviewer sees it
    /// because the profile vocabulary is published up front.
    #[serde(default)]
    pub(crate) jurisdiction: Option<String>,
    pub(crate) entity_type: String,
    pub(crate) subject_id_type: String,
    pub(crate) subject_id: String,
    #[serde(default)]
    pub(crate) registration_country: Option<String>,
    #[serde(default)]
    pub(crate) tax_id: Option<String>,
    pub(crate) legal_name: String,
    #[serde(default)]
    pub(crate) trading_name: Option<String>,
    #[serde(default)]
    pub(crate) registered_address: Option<String>,
    /// Evidence id of the certificate of record, from the evidence upload.
    pub(crate) license_evidence_id: String,
    #[serde(default)]
    pub(crate) supporting_evidence_ids: Vec<String>,
    #[serde(default)]
    pub(crate) representatives: Vec<RepresentativeCommand>,
    #[serde(default)]
    pub(crate) verification_method: Option<String>,
}

/// Body of `POST .../enterprise_certifications/evidence`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EvidenceUploadCommand {
    pub(crate) evidence_kind: String,
    /// Client-declared MIME type; verified against the sniffed type.
    #[serde(default)]
    pub(crate) content_type: Option<String>,
    #[serde(default)]
    pub(crate) file_name: Option<String>,
    /// Standard base64 payload, optionally with a `data:` URL prefix.
    pub(crate) content_base64: String,
}

// ---------------------------------------------------------------------------
// Authorization
// ---------------------------------------------------------------------------

/// Resolves the session and proves the caller may certify the organization.
///
/// Certifying an organization is an administration operation on that
/// organization: the caller must hold an active `owner` or `admin` membership
/// there. A plain `member` sees the status but cannot submit, which is what keeps
/// one employee from re-binding a company's billing identity.
async fn require_certifying_session(
    state: &LocalIamState,
    ctx: &WebRequestContext,
    organization_id: &str,
) -> Result<(PgPool, crate::state::LocalSession), Response> {
    let pool = postgres_pool_or_error(state)?.clone();
    let Some(session) = resolve_session_from_context(&pool, ctx).await else {
        return Err(iam_session_required_error());
    };
    match caller_membership_kind(&pool, &session, organization_id).await {
        Ok(Some(kind)) if CERTIFYING_MEMBERSHIP_KINDS.contains(&kind.as_str()) => {
            Ok((pool, session))
        }
        Ok(_) => Err(iam_permission_forbidden_error()),
        Err(response) => Err(response),
    }
}

/// Reads the caller's own active membership kind in one organization.
///
/// @returns the highest-privilege membership kind, or `None` when the caller has
///   no active membership there. A storage failure is returned as a response so
///   the caller never treats "could not read" as "not a member" (a misleading
///   403) or as "member" (a hole).
async fn caller_membership_kind(
    pg: &PgPool,
    session: &crate::state::LocalSession,
    organization_id: &str,
) -> Result<Option<String>, Response> {
    let row = sqlx::query(
        "SELECT membership_kind FROM iam_organization_membership \
         WHERE tenant_id = $1 AND organization_id = $2 AND user_id = $3 AND status = 'active' \
         ORDER BY CASE membership_kind WHEN 'owner' THEN 0 WHEN 'admin' THEN 1 ELSE 2 END \
         LIMIT 1",
    )
    .bind(&session.user.tenant_id)
    .bind(organization_id)
    .bind(&session.user.id)
    .fetch_optional(pg)
    .await
    .map_err(|_| certification_unavailable("organization membership could not be read"))?;
    Ok(row.and_then(|row| row.try_get::<String, _>("membership_kind").ok()))
}

/// Proves the organization exists and is active in the session tenant.
async fn require_organization(
    pg: &PgPool,
    session: &crate::state::LocalSession,
    organization_id: &str,
) -> Result<(), Response> {
    let exists = sqlx::query(
        "SELECT 1 FROM iam_organization WHERE tenant_id = $1 AND id = $2 AND status = 'active'",
    )
    .bind(&session.user.tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
    .map_err(|_| certification_unavailable("organization could not be read"))?;
    if exists.is_none() {
        return Err(appbase_error(
            StatusCode::NOT_FOUND,
            "iam_organization_not_found",
            "organization does not exist in this tenant",
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Vocabulary endpoint
// ---------------------------------------------------------------------------

/// `GET /app/v3/api/iam/enterprise_certification_profiles`
///
/// Publishes the jurisdiction vocabulary so a client component renders the right
/// form for the right country without embedding the rules. The content is
/// static, but it stays behind the session so the surface never advertises which
/// jurisdictions an installation supports before sign-in.
pub(crate) async fn retrieve_certification_profiles(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
) -> Response {
    let pool = match postgres_pool_or_error(&state) {
        Ok(pool) => pool.clone(),
        Err(response) => return response,
    };
    if resolve_session_from_context(&pool, &ctx).await.is_none() {
        return iam_session_required_error();
    }

    let profiles: Vec<Value> = ["CN", "OVERSEAS"]
        .iter()
        .map(|jurisdiction| {
            let entity_types: Vec<&str> = ENTITY_TYPES
                .iter()
                .filter(|(scope, _)| scope == jurisdiction)
                .map(|(_, code)| *code)
                .collect();
            let subject_id_types: Vec<&str> = SUBJECT_ID_TYPES
                .iter()
                .filter(|(scope, _)| scope == jurisdiction)
                .map(|(_, code)| *code)
                .collect();
            let is_cn = *jurisdiction == "CN";
            json!({
                "jurisdiction": jurisdiction,
                "entityTypes": entity_types,
                "subjectIdTypes": subject_id_types,
                "primaryEvidenceKind": primary_evidence_kind(jurisdiction),
                "evidenceKinds": EVIDENCE_KINDS,
                "acceptedEvidenceMimeTypes": ACCEPTED_EVIDENCE_MIME_TYPES,
                "maxEvidenceBytes": MAX_EVIDENCE_BYTES,
                "maxSupportingEvidence": MAX_SUPPORTING_EVIDENCE,
                "requiredRepresentativeRoles": ["legal_representative", "business_administrator"],
                "fields": {
                    "registrationCountry": !is_cn,
                    "taxId": !is_cn,
                    "registeredAddress": !is_cn,
                    "tradingName": true,
                    "legalRepresentativeIdNumber": is_cn,
                    "legalRepresentativeIdType": is_cn,
                    "email": true,
                    "phone": true,
                },
                "verificationMethod": "manual",
            })
        })
        .collect();

    appbase_ok(json!({ "item": { "profiles": profiles } }))
}

// ---------------------------------------------------------------------------
// Evidence upload
// ---------------------------------------------------------------------------

/// `POST /app/v3/api/iam/enterprise_certifications/evidence`
///
/// Stores one evidence file and returns the opaque id a submission attaches.
///
/// The caller names the organization the evidence is for through the
/// `organizationId` query parameter and must be able to certify it: evidence is
/// organization-scoped from the moment it lands, so an uploaded file cannot be
/// grafted onto an organization the uploader has no rights over.
pub(crate) async fn create_certification_evidence(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
    Json(body): Json<EvidenceUploadCommand>,
) -> Response {
    let Some(organization_id) = crate::utils::optional_query_string(&query, &["organizationId"])
    else {
        return certification_invalid("organizationId", "required", "organizationId is required");
    };
    let (pg, session) = match require_certifying_session(&state, &ctx, &organization_id).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = require_organization(&pg, &session, &organization_id).await {
        return response;
    }
    if !EVIDENCE_KINDS.contains(&body.evidence_kind.as_str()) {
        return certification_invalid(
            "evidenceKind",
            "unsupported",
            "evidenceKind is not an accepted evidence kind",
        );
    }
    let Some(bytes) = decode_base64(&body.content_base64) else {
        return certification_invalid(
            "contentBase64",
            "malformed",
            "contentBase64 must be standard base64",
        );
    };
    if bytes.is_empty() {
        return certification_invalid("contentBase64", "empty", "the uploaded file is empty");
    }
    if bytes.len() > MAX_EVIDENCE_BYTES {
        return certification_invalid(
            "contentBase64",
            "too_large",
            &format!("evidence must not exceed {MAX_EVIDENCE_BYTES} bytes"),
        );
    }
    let Some(mime_type) = sniff_mime(&bytes) else {
        return certification_invalid(
            "contentBase64",
            "unsupported_type",
            "evidence must be a JPEG, PNG, WebP image, or a PDF document",
        );
    };
    if let Some(declared) = body.content_type.as_deref() {
        if !declared.trim().eq_ignore_ascii_case(mime_type) {
            return certification_invalid(
                "contentType",
                "mismatch",
                "the declared content type does not match the uploaded file",
            );
        }
    }

    let digest = sha256_hex(&bytes);
    let tenant_id = session.user.tenant_id.as_str();

    // Idempotency: a retried upload of identical bytes for the same
    // organization resolves to the row that already exists instead of storing a
    // second copy.
    if let Ok(Some(id)) = existing_evidence_id(&pg, tenant_id, &organization_id, &digest).await {
        return appbase_ok(json!({
            "item": evidence_item(
                &id,
                &organization_id,
                &body.evidence_kind,
                mime_type,
                bytes.len() as i64,
                true,
            ),
        }));
    }

    let evidence_id = format!("iamev-{}", uuid::Uuid::new_v4());
    let object_key = format!(
        "iam/enterprise-certification/{tenant_id}/{organization_id}/{digest}.{}",
        evidence_file_extension(mime_type)
    );
    let now = chrono::Utc::now();

    if let Err(error) = sqlx::query(
        "INSERT INTO iam_enterprise_certification_evidence \
         (id, tenant_id, organization_id, evidence_kind, mime_type, byte_size, sha256, object_key, \
          original_file_name, uploaded_by, status, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'uploaded', $11)",
    )
    .bind(&evidence_id)
    .bind(tenant_id)
    .bind(&organization_id)
    .bind(&body.evidence_kind)
    .bind(mime_type)
    .bind(bytes.len() as i64)
    .bind(&digest)
    .bind(&object_key)
    .bind(normalize_text(body.file_name.as_deref()))
    .bind(&session.user.id)
    .bind(now)
    .execute(&pg)
    .await
    {
        // A concurrent identical upload won the unique key; resolve to it rather
        // than failing the retried request.
        if unique_violation(&error).is_some() {
            if let Ok(Some(id)) =
                existing_evidence_id(&pg, tenant_id, &organization_id, &digest).await
            {
                return appbase_ok(json!({
                    "item": evidence_item(
                        &id,
                        &organization_id,
                        &body.evidence_kind,
                        mime_type,
                        bytes.len() as i64,
                        true,
                    ),
                }));
            }
        }
        return certification_unavailable("evidence could not be stored");
    }

    // The bytes are written after the admission row exists, so a failed store
    // leaves an orphan row a cleanup job retires rather than an object nothing
    // references.
    if let Err(error) = store_evidence_object(&object_key, &bytes).await {
        let _ = sqlx::query(
            "DELETE FROM iam_enterprise_certification_evidence WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(&evidence_id)
        .execute(&pg)
        .await;
        return certification_unavailable(&error);
    }

    appbase_created(json!({
        "item": evidence_item(
            &evidence_id,
            &organization_id,
            &body.evidence_kind,
            mime_type,
            bytes.len() as i64,
            false,
        ),
    }))
}

/// Resolves the evidence row that already holds these bytes for this scope.
async fn existing_evidence_id(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    digest: &str,
) -> Result<Option<String>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id FROM iam_enterprise_certification_evidence \
         WHERE tenant_id = $1 AND organization_id = $2 AND sha256 = $3",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(digest)
    .fetch_optional(pg)
    .await?;
    Ok(row.and_then(|row| row.try_get::<String, _>("id").ok()))
}

/// Serializes one evidence admission row.
fn evidence_item(
    evidence_id: &str,
    organization_id: &str,
    evidence_kind: &str,
    mime_type: &str,
    byte_size: i64,
    reused: bool,
) -> Value {
    json!({
        "evidenceId": evidence_id,
        "organizationId": organization_id,
        "evidenceKind": evidence_kind,
        "mimeType": mime_type,
        "byteSize": byte_size,
        "reused": reused,
    })
}

/// Persists the evidence bytes through the deployment's media directory.
///
/// The app-api crate has no media adapter in its dependency set; the deployment
/// binds one through `IAM_ENTERPRISE_CERTIFICATION_EVIDENCE_DIR` (a durable media
/// directory, which may be a mounted bucket) so the default deployment works
/// without another service. A deployment with neither fails closed: accepting an
/// admission row whose bytes went nowhere would show a reviewer a broken file
/// days later, after the applicant has left.
async fn store_evidence_object(object_key: &str, bytes: &[u8]) -> Result<(), String> {
    let Some(root) = crate::utils::first_env_value(&[
        "IAM_ENTERPRISE_CERTIFICATION_EVIDENCE_DIR",
        "SDKWORK_IAM_ENTERPRISE_CERTIFICATION_EVIDENCE_DIR",
    ]) else {
        return Err(
            "enterprise certification evidence storage is not configured \
             (IAM_ENTERPRISE_CERTIFICATION_EVIDENCE_DIR)"
                .to_owned(),
        );
    };
    let path = std::path::Path::new(&root).join(object_key);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| {
            "enterprise certification evidence directory is not writable".to_owned()
        })?;
    }
    std::fs::write(&path, bytes)
        .map_err(|_| "enterprise certification evidence could not be written".to_owned())
}

// ---------------------------------------------------------------------------
// Submission
// ---------------------------------------------------------------------------

/// A validated submission, in the shape the insert binds.
struct ValidatedSubmission {
    jurisdiction: String,
    entity_type: String,
    subject_id_type: String,
    subject_id: String,
    registration_country: Option<String>,
    tax_id: Option<String>,
    legal_name: String,
    trading_name: Option<String>,
    registered_address: Option<String>,
    license_evidence_id: String,
    supporting_evidence_ids: Vec<String>,
    representatives: Vec<ValidatedRepresentative>,
    verification_method: String,
}

/// One validated representative.
struct ValidatedRepresentative {
    role: String,
    full_name: String,
    phone: String,
    phone_country_code: Option<String>,
    email: Option<String>,
    id_document_type: Option<String>,
    id_document_number: Option<String>,
    id_document_country: Option<String>,
    attestation_accepted: bool,
}

/// Applies the jurisdiction profile to a submitted body.
///
/// This is the single place the CN and OVERSEAS rules live. A client may render a
/// jurisdiction-specific form, but a hand-crafted request reaches the same
/// checks, so a missing overseas registration country or an unverified Chinese
/// credit code cannot slip through by skipping the UI.
fn validate_submission(
    command: EnterpriseCertificationCommand,
) -> Result<ValidatedSubmission, Response> {
    let jurisdiction = command
        .jurisdiction
        .as_deref()
        .map(|value| value.trim().to_ascii_uppercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "CN".to_owned());
    if jurisdiction != "CN" && jurisdiction != "OVERSEAS" {
        return Err(certification_invalid(
            "jurisdiction",
            "unsupported",
            "jurisdiction must be CN or OVERSEAS",
        ));
    }
    let entity_type = command.entity_type.trim().to_string();
    if !ENTITY_TYPES
        .iter()
        .any(|(scope, code)| *scope == jurisdiction && *code == entity_type)
    {
        return Err(certification_invalid(
            "entityType",
            "unsupported",
            "entityType is not accepted for this jurisdiction",
        ));
    }
    let subject_id_type = command.subject_id_type.trim().to_string();
    if !SUBJECT_ID_TYPES
        .iter()
        .any(|(scope, code)| *scope == jurisdiction && *code == subject_id_type)
    {
        return Err(certification_invalid(
            "subjectIdType",
            "unsupported",
            "subjectIdType is not accepted for this jurisdiction",
        ));
    }
    let subject_id = command
        .subject_id
        .trim()
        .to_ascii_uppercase()
        .replace(' ', "");
    if subject_id.is_empty() || subject_id.chars().count() > 64 {
        return Err(certification_invalid(
            "subjectId",
            "required",
            "the registration identifier is required",
        ));
    }
    if jurisdiction == "CN" && !is_valid_unified_social_credit_code(&subject_id) {
        return Err(certification_invalid(
            "subjectId",
            "checksum_failed",
            "the unified social credit code failed its check digit",
        ));
    }
    if jurisdiction == "OVERSEAS"
        && !subject_id
            .chars()
            .all(|value| value.is_ascii_alphanumeric())
    {
        return Err(certification_invalid(
            "subjectId",
            "format",
            "a registration number contains only letters and digits",
        ));
    }

    let Some(legal_name) = normalize_text(Some(&command.legal_name)) else {
        return Err(certification_invalid(
            "legalName",
            "required",
            "the registered legal name is required",
        ));
    };

    let registration_country = if jurisdiction == "OVERSEAS" {
        let Some(country) = normalize_text(command.registration_country.as_deref()) else {
            return Err(certification_invalid(
                "registrationCountry",
                "required",
                "overseas certification requires the registration country",
            ));
        };
        let country = country.to_ascii_uppercase();
        if country.len() != 2 || !country.chars().all(|value| value.is_ascii_alphabetic()) {
            return Err(certification_invalid(
                "registrationCountry",
                "format",
                "registrationCountry must be an ISO 3166-1 alpha-2 code",
            ));
        }
        Some(country)
    } else {
        None
    };

    let registered_address = if jurisdiction == "OVERSEAS" {
        match normalize_text(command.registered_address.as_deref()) {
            Some(value) => Some(value),
            None => {
                return Err(certification_invalid(
                    "registeredAddress",
                    "required",
                    "overseas certification requires the registered address",
                ))
            }
        }
    } else {
        normalize_text(command.registered_address.as_deref())
    };

    let license_evidence_id = command.license_evidence_id.trim().to_owned();
    if license_evidence_id.is_empty() {
        return Err(certification_invalid(
            "licenseEvidenceId",
            "required",
            "the certificate of record must be uploaded",
        ));
    }

    let mut supporting = Vec::new();
    for evidence_id in command.supporting_evidence_ids {
        let trimmed = evidence_id.trim().to_owned();
        if trimmed.is_empty() || supporting.contains(&trimmed) {
            continue;
        }
        if supporting.len() >= MAX_SUPPORTING_EVIDENCE {
            return Err(certification_invalid(
                "supportingEvidenceIds",
                "too_many",
                "too many supporting evidence files",
            ));
        }
        supporting.push(trimmed);
    }

    let mut representatives = Vec::new();
    for command in command.representatives {
        representatives.push(validate_representative(&jurisdiction, command)?);
    }
    for required in ["legal_representative", "business_administrator"] {
        if !representatives.iter().any(|entry| entry.role == required) {
            return Err(certification_invalid(
                "representatives",
                "required",
                &format!("representative role {required} is required"),
            ));
        }
    }

    let verification_method = command
        .verification_method
        .as_deref()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "manual".to_owned());
    if verification_method != "manual" && verification_method != "vendor" {
        return Err(certification_invalid(
            "verificationMethod",
            "unsupported",
            "verificationMethod must be manual or vendor",
        ));
    }

    Ok(ValidatedSubmission {
        jurisdiction,
        entity_type,
        subject_id_type,
        subject_id,
        registration_country,
        tax_id: normalize_text(command.tax_id.as_deref()),
        legal_name,
        trading_name: normalize_text(command.trading_name.as_deref()),
        registered_address,
        license_evidence_id,
        supporting_evidence_ids: supporting,
        representatives,
        verification_method,
    })
}

/// Applies the representative rules for one jurisdiction.
fn validate_representative(
    jurisdiction: &str,
    command: RepresentativeCommand,
) -> Result<ValidatedRepresentative, Response> {
    let role = command.role.trim().to_ascii_lowercase();
    if role != "legal_representative" && role != "business_administrator" {
        return Err(certification_invalid(
            "representatives[].role",
            "unsupported",
            "representative role must be legal_representative or business_administrator",
        ));
    }
    let Some(full_name) = normalize_text(Some(&command.full_name)) else {
        return Err(certification_invalid(
            "representatives[].fullName",
            "required",
            "the representative name is required",
        ));
    };
    let Some(phone) = normalize_phone(command.phone_country_code.as_deref(), &command.phone) else {
        return Err(certification_invalid(
            "representatives[].phone",
            "invalid",
            "the representative phone is not a valid number",
        ));
    };
    let email = match normalize_text(command.email.as_deref()) {
        Some(value) if value.contains('@') && value.contains('.') && !value.contains(' ') => {
            Some(value)
        }
        Some(_) => {
            return Err(certification_invalid(
                "representatives[].email",
                "invalid",
                "the representative email is not a valid address",
            ))
        }
        None => None,
    };
    if !command.attestation_accepted {
        return Err(certification_invalid(
            "representatives[].attestationAccepted",
            "required",
            "the representative must confirm their appointment",
        ));
    }

    let mut id_document_type = None;
    let mut id_document_number = None;
    let mut id_document_country = None;
    if jurisdiction == "CN" && role == "legal_representative" {
        let Some(document) = normalize_text(command.id_document_number.as_deref()) else {
            return Err(certification_invalid(
                "representatives[].idDocumentNumber",
                "required",
                "the legal representative identity number is required",
            ));
        };
        let document = document.to_ascii_uppercase();
        if !is_valid_cn_id_document(&document) {
            return Err(certification_invalid(
                "representatives[].idDocumentNumber",
                "checksum_failed",
                "the identity document number failed its check digit",
            ));
        }
        id_document_type = Some(
            normalize_text(command.id_document_type.as_deref())
                .unwrap_or_else(|| "ID_CARD".to_owned()),
        );
        id_document_number = Some(document);
    } else if let Some(document) = normalize_text(command.id_document_number.as_deref()) {
        // Overseas, and any non-legal-representative contact: a document is
        // optional, but when supplied it records the issuing country.
        id_document_type = normalize_text(command.id_document_type.as_deref());
        id_document_number = Some(document.to_ascii_uppercase());
        id_document_country = normalize_text(command.id_document_country.as_deref())
            .map(|value| value.to_ascii_uppercase());
    }

    Ok(ValidatedRepresentative {
        role,
        full_name,
        phone,
        phone_country_code: normalize_text(command.phone_country_code.as_deref()),
        email,
        id_document_type,
        id_document_number,
        id_document_country,
        attestation_accepted: command.attestation_accepted,
    })
}

/// Proves every referenced evidence id belongs to this organization.
async fn ensure_evidence_belongs(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    evidence_ids: &[String],
) -> Result<(), Response> {
    for evidence_id in evidence_ids {
        let row = sqlx::query(
            "SELECT 1 FROM iam_enterprise_certification_evidence \
             WHERE tenant_id = $1 AND organization_id = $2 AND id = $3",
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(evidence_id)
        .fetch_optional(pg)
        .await
        .map_err(|_| certification_unavailable("evidence could not be read"))?;
        if row.is_none() {
            return Err(appbase_error(
                StatusCode::NOT_FOUND,
                "iam_enterprise_certification_evidence_not_found",
                "an evidence id does not belong to this organization",
            ));
        }
    }
    Ok(())
}

/// `POST /app/v3/api/iam/organizations/{organizationId}/enterprise_certification`
///
/// Creates a review attempt and moves the organization to `pending`.
///
/// Only one attempt may be open at a time: submitting again while `pending` is a
/// 409 rather than a silent overwrite, because the reviewer may already be
/// reading the first submission. After a rejection the applicant uses the
/// resubmission target, which keeps the rejected attempt as history.
pub(crate) async fn create_enterprise_certification(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Path(organization_id): Path<String>,
    Json(command): Json<EnterpriseCertificationCommand>,
) -> Response {
    submit_certification(state, ctx, organization_id, command, false).await
}

/// `POST .../enterprise_certification/resubmissions`
///
/// Creates a new attempt after a rejection or an expiry.
pub(crate) async fn create_enterprise_certification_resubmission(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Path(organization_id): Path<String>,
    Json(command): Json<EnterpriseCertificationCommand>,
) -> Response {
    submit_certification(state, ctx, organization_id, command, true).await
}

async fn submit_certification(
    state: LocalIamState,
    ctx: WebRequestContext,
    organization_id: String,
    command: EnterpriseCertificationCommand,
    is_resubmission: bool,
) -> Response {
    let (pg, session) = match require_certifying_session(&state, &ctx, &organization_id).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = require_organization(&pg, &session, &organization_id).await {
        return response;
    }
    let submission = match validate_submission(command) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let tenant_id = session.user.tenant_id.clone();

    let mut evidence_ids = vec![submission.license_evidence_id.clone()];
    evidence_ids.extend(submission.supporting_evidence_ids.iter().cloned());
    if let Err(response) =
        ensure_evidence_belongs(&pg, &tenant_id, &organization_id, &evidence_ids).await
    {
        return response;
    }

    let certification_id = format!("iamcert-{}", uuid::Uuid::new_v4());
    let now = chrono::Utc::now();
    let mut tx = match pg.begin().await {
        Ok(transaction) => transaction,
        Err(_) => return certification_unavailable("the certification could not be started"),
    };

    // The state guards must read inside the transaction, under a row lock.
    //
    // Read before `BEGIN`, two concurrent submissions from the same owner (a
    // double-tapped "submit", or two tabs) both observe `unverified` and both
    // insert: the unique index only covers `subject_id`, so one organization
    // ends up with two open review attempts and the reviewer has to guess which
    // is real. Locking the organization row serializes the decision, and the
    // second waiter re-reads the state the first one committed.
    let locked = sqlx::query(
        "SELECT verification_status FROM iam_organization \
         WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(&tenant_id)
    .bind(&organization_id)
    .fetch_optional(&mut *tx)
    .await;
    let current_status = match locked {
        Ok(Some(row)) => row
            .try_get::<Option<String>, _>("verification_status")
            .ok()
            .flatten()
            .unwrap_or_else(|| "unverified".to_owned()),
        Ok(None) => {
            let _ = tx.rollback().await;
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_organization_not_found",
                "organization does not exist in this tenant",
            );
        }
        Err(_) => {
            let _ = tx.rollback().await;
            return certification_unavailable("organization could not be locked for review");
        }
    };
    let open_attempt = match read_open_attempt_tx(&mut tx, &tenant_id, &organization_id).await {
        Ok(value) => value,
        Err(response) => {
            let _ = tx.rollback().await;
            return response;
        }
    };
    if open_attempt.is_some() || current_status == "pending" {
        let _ = tx.rollback().await;
        return certification_state_conflict(
            "an enterprise certification is already under review for this organization",
        );
    }
    if !is_resubmission && current_status == "verified" {
        let _ = tx.rollback().await;
        return certification_state_conflict(
            "this organization is already certified; re-verification starts from the expiry flow",
        );
    }
    if is_resubmission && current_status != "rejected" && current_status != "expired" {
        let _ = tx.rollback().await;
        return certification_state_conflict(
            "resubmission is only available after a rejection or an expiry",
        );
    }

    if let Err(error) = sqlx::query(
        "INSERT INTO iam_enterprise_certification \
         (id, tenant_id, organization_id, jurisdiction, entity_type, subject_id_type, subject_id, \
          registration_country, tax_id, legal_name, trading_name, registered_address, \
          license_evidence_id, supporting_evidence_ids, verification_method, status, submitted_at, \
          submitted_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, 'pending', \
                 $16, $17, $16, $16)",
    )
    .bind(&certification_id)
    .bind(&tenant_id)
    .bind(&organization_id)
    .bind(&submission.jurisdiction)
    .bind(&submission.entity_type)
    .bind(&submission.subject_id_type)
    .bind(&submission.subject_id)
    .bind(&submission.registration_country)
    .bind(&submission.tax_id)
    .bind(&submission.legal_name)
    .bind(&submission.trading_name)
    .bind(&submission.registered_address)
    .bind(&submission.license_evidence_id)
    .bind(
        serde_json::to_string(&submission.supporting_evidence_ids).unwrap_or_else(|_| "[]".into()),
    )
    .bind(&submission.verification_method)
    .bind(now)
    .bind(&session.user.id)
    .execute(&mut *tx)
    .await
    {
        let _ = tx.rollback().await;
        if unique_violation(&error).is_some() {
            return certification_state_conflict(
                "another organization has already certified this registration identifier",
            );
        }
        return certification_unavailable("the certification could not be stored");
    }

    for representative in &submission.representatives {
        let id = format!("iamrep-{}", uuid::Uuid::new_v4());
        if let Err(error) = sqlx::query(
            "INSERT INTO iam_organization_representative \
             (id, tenant_id, organization_id, certification_id, role, full_name, phone, \
              phone_country_code, email, id_document_type, id_document_number, \
              id_document_country, attestation_accepted_at, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 'active', $13, $13) \
             ON CONFLICT (tenant_id, organization_id, role) WHERE status = 'active' \
             DO UPDATE SET full_name = EXCLUDED.full_name, phone = EXCLUDED.phone, \
                 phone_country_code = EXCLUDED.phone_country_code, email = EXCLUDED.email, \
                 id_document_type = EXCLUDED.id_document_type, \
                 id_document_number = EXCLUDED.id_document_number, \
                 id_document_country = EXCLUDED.id_document_country, \
                 certification_id = EXCLUDED.certification_id, \
                 attestation_accepted_at = EXCLUDED.attestation_accepted_at, \
                 updated_at = EXCLUDED.updated_at",
        )
        .bind(&id)
        .bind(&tenant_id)
        .bind(&organization_id)
        .bind(&certification_id)
        .bind(&representative.role)
        .bind(&representative.full_name)
        .bind(&representative.phone)
        .bind(&representative.phone_country_code)
        .bind(&representative.email)
        .bind(&representative.id_document_type)
        .bind(&representative.id_document_number)
        .bind(&representative.id_document_country)
        .bind(now)
        .execute(&mut *tx)
        .await
        {
            let _ = error;
            let _ = tx.rollback().await;
            return certification_unavailable("a representative could not be stored");
        }
    }

    if let Err(error) = sqlx::query(
        "UPDATE iam_enterprise_certification_evidence SET certification_id = $1, status = 'attached' \
         WHERE tenant_id = $2 AND organization_id = $3 AND id = ANY($4)",
    )
    .bind(&certification_id)
    .bind(&tenant_id)
    .bind(&organization_id)
    .bind(&evidence_ids)
    .execute(&mut *tx)
    .await
    {
        let _ = error;
        let _ = tx.rollback().await;
        return certification_unavailable("evidence could not be attached to the certification");
    }

    if let Err(response) =
        transition_organization_status_tx(&mut tx, &tenant_id, &organization_id, "pending").await
    {
        let _ = tx.rollback().await;
        return response;
    }

    if tx.commit().await.is_err() {
        return certification_unavailable("the certification could not be committed");
    }

    let submitted_at = now.to_rfc3339();
    appbase_created(json!({
        "item": {
            "organizationId": organization_id,
            "verificationStatus": "pending",
            "certificationId": certification_id,
            "submittedAt": submitted_at,
            "decidedAt": Value::Null,
            "rejectionReason": Value::Null,
            "validUntil": Value::Null,
        },
    }))
}

// ---------------------------------------------------------------------------
// Read
// ---------------------------------------------------------------------------

/// `GET /app/v3/api/iam/organizations/{organizationId}/enterprise_certification`
///
/// Answers the current state for the organization **and** the caller's own
/// certifying capability, so the client component renders the right landing step
/// without a second round trip.
///
/// An organization that was never submitted answers `unverified` with
/// `certification: null`; this endpoint never 404s for "not started yet".
pub(crate) async fn retrieve_enterprise_certification(
    State(state): State<LocalIamState>,
    ctx: WebRequestContext,
    Path(organization_id): Path<String>,
) -> Response {
    let pool = match postgres_pool_or_error(&state) {
        Ok(pool) => pool.clone(),
        Err(response) => return response,
    };
    let Some(session) = resolve_session_from_context(&pool, &ctx).await else {
        return iam_session_required_error();
    };
    if let Err(response) = require_organization(&pool, &session, &organization_id).await {
        return response;
    }
    // A plain member may read the state (they need to know whether the company
    // can buy), but `canSubmit` is false so the component never offers them a
    // submission they would be rejected for.
    let membership_kind = match caller_membership_kind(&pool, &session, &organization_id).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(membership_kind) = membership_kind else {
        return iam_permission_forbidden_error();
    };
    let can_submit = CERTIFYING_MEMBERSHIP_KINDS.contains(&membership_kind.as_str());

    let tenant_id = session.user.tenant_id.as_str();
    let status =
        match read_organization_verification_status(&pool, tenant_id, &organization_id).await {
            Ok(value) => value,
            Err(response) => return response,
        };
    let attempt = match read_latest_attempt(&pool, tenant_id, &organization_id).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let representatives = match read_representatives(&pool, tenant_id, &organization_id).await {
        Ok(value) => value,
        Err(response) => return response,
    };

    let detail = match attempt {
        Some(row) => certification_detail_json(&row, &representatives, can_submit),
        None => Value::Null,
    };

    appbase_ok(json!({
        "item": {
            "organizationId": organization_id,
            "verificationStatus": status,
            "canSubmit": can_submit,
            "canResubmit": can_submit && (status == "rejected" || status == "expired"),
            "certification": detail,
            "requiredActions": required_actions(&status, can_submit),
        },
    }))
}

/// Lists what the client must do next for one status.
///
/// The closed vocabulary is what the component branches on, so a new status
/// cannot silently render as "nothing to do".
fn required_actions(status: &str, can_submit: bool) -> Vec<&'static str> {
    match status {
        "unverified" if can_submit => vec!["submit_certification"],
        "rejected" | "expired" if can_submit => vec!["resubmit_certification"],
        "pending" => vec!["await_review"],
        "verified" => vec![],
        _ => vec!["request_administrator"],
    }
}

/// One stored attempt row, projected before it leaves the handler.
struct AttemptRow {
    id: String,
    jurisdiction: String,
    entity_type: String,
    subject_id_type: String,
    subject_id: String,
    registration_country: Option<String>,
    legal_name: String,
    trading_name: Option<String>,
    registered_address: Option<String>,
    license_evidence_id: Option<String>,
    supporting_evidence_ids: Vec<String>,
    verification_method: String,
    status: String,
    submitted_at: Option<String>,
    decided_at: Option<String>,
    rejection_reason: Option<String>,
    valid_until: Option<String>,
}

async fn read_organization_verification_status(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
) -> Result<String, Response> {
    let row = sqlx::query(
        "SELECT verification_status FROM iam_organization WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
    .map_err(|_| certification_unavailable("organization could not be read"))?;
    let Some(row) = row else {
        return Err(appbase_error(
            StatusCode::NOT_FOUND,
            "iam_organization_not_found",
            "organization does not exist in this tenant",
        ));
    };
    Ok(row
        .try_get::<Option<String>, _>("verification_status")
        .ok()
        .flatten()
        .unwrap_or_else(|| "unverified".to_owned()))
}

/// Reads the open review attempt inside an existing transaction.
///
/// The submission path calls this after locking the organization row, so the
/// answer cannot change between the check and the insert that depends on it.
async fn read_open_attempt_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: &str,
    organization_id: &str,
) -> Result<Option<String>, Response> {
    let row = sqlx::query(
        "SELECT id FROM iam_enterprise_certification \
         WHERE tenant_id = $1 AND organization_id = $2 AND status = 'pending' LIMIT 1",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|_| certification_unavailable("certification history could not be read"))?;
    Ok(row.and_then(|row| row.try_get::<String, _>("id").ok()))
}

async fn read_latest_attempt(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
) -> Result<Option<AttemptRow>, Response> {
    let row = sqlx::query(
        "SELECT id, jurisdiction, entity_type, subject_id_type, subject_id, registration_country, \
                legal_name, trading_name, registered_address, license_evidence_id, \
                supporting_evidence_ids, verification_method, status, \
                to_char(submitted_at AT TIME ZONE 'UTC', \
                        'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS submitted_at, \
                to_char(decided_at AT TIME ZONE 'UTC', \
                        'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS decided_at, \
                rejection_reason, \
                to_char(valid_until AT TIME ZONE 'UTC', \
                        'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS valid_until \
         FROM iam_enterprise_certification \
         WHERE tenant_id = $1 AND organization_id = $2 \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
    .map_err(|_| certification_unavailable("certification history could not be read"))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let supporting_raw: String = row
        .try_get("supporting_evidence_ids")
        .unwrap_or_else(|_| "[]".to_owned());
    Ok(Some(AttemptRow {
        id: row.try_get("id").unwrap_or_default(),
        jurisdiction: row.try_get("jurisdiction").unwrap_or_default(),
        entity_type: row.try_get("entity_type").unwrap_or_default(),
        subject_id_type: row.try_get("subject_id_type").unwrap_or_default(),
        subject_id: row.try_get("subject_id").unwrap_or_default(),
        registration_country: row.try_get("registration_country").ok().flatten(),
        legal_name: row.try_get("legal_name").unwrap_or_default(),
        trading_name: row.try_get("trading_name").ok().flatten(),
        registered_address: row.try_get("registered_address").ok().flatten(),
        license_evidence_id: row.try_get("license_evidence_id").ok().flatten(),
        supporting_evidence_ids: serde_json::from_str::<Vec<String>>(&supporting_raw)
            .unwrap_or_default(),
        verification_method: row
            .try_get("verification_method")
            .unwrap_or_else(|_| "manual".to_owned()),
        status: row
            .try_get("status")
            .unwrap_or_else(|_| "pending".to_owned()),
        submitted_at: row.try_get("submitted_at").ok().flatten(),
        decided_at: row.try_get("decided_at").ok().flatten(),
        rejection_reason: row.try_get("rejection_reason").ok().flatten(),
        valid_until: row.try_get("valid_until").ok().flatten(),
    }))
}

/// Reads the organization's representatives for display.
///
/// The identity document number and the phone are masked: this read is available
/// to any member, and a colleague has no need for the legal representative's full
/// identity number. A reviewer reads the unmasked values through the backend
/// surface.
async fn read_representatives(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
) -> Result<Vec<Value>, Response> {
    let rows = sqlx::query(
        "SELECT id, role, full_name, phone, phone_country_code, email, id_document_type, \
                id_document_number, id_document_country, \
                to_char(attestation_accepted_at AT TIME ZONE 'UTC', \
                        'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS attested_at \
         FROM iam_organization_representative \
         WHERE tenant_id = $1 AND organization_id = $2 AND status = 'active' \
         ORDER BY CASE role WHEN 'legal_representative' THEN 0 ELSE 1 END",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_all(pg)
    .await
    .map_err(|_| certification_unavailable("representatives could not be read"))?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let phone: String = row.try_get("phone").unwrap_or_default();
            let id_number: Option<String> = row.try_get("id_document_number").ok().flatten();
            json!({
                "representativeId": row.try_get::<String, _>("id").unwrap_or_default(),
                "role": row.try_get::<String, _>("role").unwrap_or_default(),
                "fullName": row.try_get::<String, _>("full_name").unwrap_or_default(),
                "phone": mask_phone(&phone),
                "phoneCountryCode": row
                    .try_get::<Option<String>, _>("phone_country_code")
                    .ok()
                    .flatten(),
                "email": row.try_get::<Option<String>, _>("email").ok().flatten(),
                "idDocumentType": row
                    .try_get::<Option<String>, _>("id_document_type")
                    .ok()
                    .flatten(),
                "idDocumentNumberMasked": id_number.as_deref().map(mask_identifier),
                "idDocumentCountry": row
                    .try_get::<Option<String>, _>("id_document_country")
                    .ok()
                    .flatten(),
                "attestedAt": row.try_get::<Option<String>, _>("attested_at").ok().flatten(),
            })
        })
        .collect())
}

fn certification_detail_json(
    row: &AttemptRow,
    representatives: &[Value],
    can_submit: bool,
) -> Value {
    json!({
        "certificationId": row.id,
        "jurisdiction": row.jurisdiction,
        "entityType": row.entity_type,
        "subjectIdType": row.subject_id_type,
        "subjectId": row.subject_id,
        "registrationCountry": row.registration_country,
        "legalName": row.legal_name,
        "tradingName": row.trading_name,
        "registeredAddress": row.registered_address,
        "licenseEvidenceId": row.license_evidence_id,
        "supportingEvidenceIds": row.supporting_evidence_ids,
        "verificationMethod": row.verification_method,
        "status": row.status,
        "submittedAt": row.submitted_at,
        "decidedAt": row.decided_at,
        "rejectionReason": row.rejection_reason,
        "validUntil": row.valid_until,
        "representatives": representatives,
        "canResubmit": can_submit && (row.status == "rejected" || row.status == "expired"),
    })
}

// ---------------------------------------------------------------------------
// State transitions
// ---------------------------------------------------------------------------

/// Moves the organization's coarse verification status inside a transaction.
///
/// The organization column exists in the baseline; the attempt table keeps the
/// history. Both are written in one transaction so a customer never reads
/// `verified` while the attempt that justified it is still `pending`.
async fn transition_organization_status_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: &str,
    organization_id: &str,
    status: &str,
) -> Result<(), Response> {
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
    .map_err(|_| certification_unavailable("the organization status could not be updated"))?;
    Ok(())
}

/// Records an approval and starts the validity window.
///
/// Used by the operator review surface and by the expiry sweep.
///
/// @param validity_days - window length; the reviewer may shorten
///   [`DEFAULT_VALIDITY_DAYS`].
pub async fn approve_attempt(
    pg: &PgPool,
    tenant_id: &str,
    certification_id: &str,
    reviewer_id: &str,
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
    .bind(reviewer_id)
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
    transition_organization_status_tx(&mut tx, tenant_id, &organization_id, "verified")
        .await
        .map_err(|_| "the organization status could not be updated".to_owned())?;
    tx.commit()
        .await
        .map_err(|_| "the approval could not be committed".to_owned())
}

/// Records a rejection with the reason shown to the applicant.
pub async fn reject_attempt(
    pg: &PgPool,
    tenant_id: &str,
    certification_id: &str,
    reviewer_id: &str,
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
    .bind(reviewer_id)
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
    transition_organization_status_tx(&mut tx, tenant_id, &organization_id, "rejected")
        .await
        .map_err(|_| "the organization status could not be updated".to_owned())?;
    tx.commit()
        .await
        .map_err(|_| "the rejection could not be committed".to_owned())
}

/// Expires every approved certification whose validity window has closed.
///
/// Runs from the IAM maintenance worker; returning the affected count makes the
/// run observable without reading logs.
pub async fn expire_lapsed_certifications(pg: &PgPool) -> Result<u64, String> {
    let rows = sqlx::query(
        "UPDATE iam_enterprise_certification SET status = 'expired', updated_at = CURRENT_TIMESTAMP \
         WHERE status = 'verified' AND valid_until IS NOT NULL AND valid_until < CURRENT_TIMESTAMP \
         RETURNING tenant_id, organization_id",
    )
    .fetch_all(pg)
    .await
    .map_err(|_| "the expiry sweep could not run".to_owned())?;
    for row in &rows {
        let tenant_id: String = row.try_get("tenant_id").unwrap_or_default();
        let organization_id: String = row.try_get("organization_id").unwrap_or_default();
        let _ = sqlx::query(
            "UPDATE iam_organization SET verification_status = 'expired', \
             updated_at = CURRENT_TIMESTAMP \
             WHERE tenant_id = $1 AND id = $2 AND verification_status = 'verified'",
        )
        .bind(&tenant_id)
        .bind(&organization_id)
        .execute(pg)
        .await;
    }
    Ok(rows.len() as u64)
}

// ---------------------------------------------------------------------------
// Encoding helpers
// ---------------------------------------------------------------------------

/// Detects a PostgreSQL unique-constraint violation.
fn unique_violation(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => database_error
            .constraint()
            .map(|constraint| constraint.to_owned()),
        _ => None,
    }
}

/// Decodes standard or URL-safe base64, with or without padding.
///
/// Accepts a `data:<mime>;base64,` prefix so a browser `FileReader` result can be
/// posted verbatim; the prefix is not trusted, the magic bytes are.
pub(crate) fn decode_base64(encoded: &str) -> Option<Vec<u8>> {
    let payload = encoded
        .split_once(',')
        .filter(|(head, _)| head.trim_start().starts_with("data:"))
        .map(|(_, body)| body)
        .unwrap_or(encoded);
    let compact: String = payload
        .chars()
        .filter(|value| !matches!(value, ' ' | '\r' | '\n' | '\t'))
        .collect();
    let trimmed = compact.trim_end_matches('=');
    STANDARD
        .decode(trimmed)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed))
        .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(trimmed))
        .ok()
}

/// Computes the lower-case hex SHA-256 of a byte slice.
fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn unified_social_credit_code_accepts_a_valid_code() {
        // A publicly known valid code: Tencent's 91440300708461136T.
        assert!(is_valid_unified_social_credit_code("91440300708461136T"));
        assert!(is_valid_unified_social_credit_code("91440300708461136t"));
    }

    #[test]
    fn unified_social_credit_code_rejects_bad_check_digit() {
        assert!(!is_valid_unified_social_credit_code("91440300708461136A"));
    }

    #[test]
    fn unified_social_credit_code_rejects_forbidden_characters() {
        // `O` and `I` are not in the alphabet.
        assert!(!is_valid_unified_social_credit_code("9144O300708461136T"));
        assert!(!is_valid_unified_social_credit_code("9144I300708461136T"));
    }

    #[test]
    fn cn_id_document_validates_check_character() {
        assert!(is_valid_cn_id_document("11010519491231002X"));
        assert!(!is_valid_cn_id_document("110105194912310021"));
        assert!(!is_valid_cn_id_document("11010519401231002X"));
    }

    #[test]
    fn phone_normalization_prefixes_country_code() {
        assert_eq!(
            normalize_phone(Some("86"), "138 0013 8000"),
            Some("+8613800138000".to_owned())
        );
        assert_eq!(
            normalize_phone(None, "+44 7911 123456"),
            Some("+447911123456".to_owned())
        );
        assert_eq!(normalize_phone(None, "13800138000"), None);
    }

    #[test]
    fn masking_keeps_only_the_tail() {
        // 18 characters: 14 hidden, the last 4 visible.
        assert_eq!(mask_identifier("91440300708461136T"), "**************136T");
        assert_eq!(mask_identifier("123"), "***");
    }

    #[test]
    fn sniffing_rejects_unknown_payloads() {
        assert_eq!(sniff_mime(b"%PDF-1.7 ..."), Some("application/pdf"));
        assert_eq!(sniff_mime(b"<html>"), None);
        assert_eq!(
            sniff_mime(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            Some("image/png")
        );
    }

    #[test]
    fn base64_decoding_accepts_data_url_prefix() {
        assert_eq!(
            decode_base64("data:image/png;base64,iVBORw0KGgo="),
            Some(vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
        );
        assert_eq!(decode_base64("!!!not-base64"), None);
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
