use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use sqlx::{types::Json, PgPool, Row};

use crate::{
    directory::{session_to_json, user_to_json},
    state::*,
    utils::*,
};

const KIND_LOGIN_CONTINUATION: &str = "login_continuation";
const KIND_PASSWORD_RESET: &str = "password_reset";
const KIND_CODE_LOGIN: &str = "code_login";
const KIND_QR_SESSION: &str = "qr_session";
const KIND_OAUTH_STATE: &str = "oauth_state";
const KIND_OAUTH_PHONE_BINDING: &str = "oauth_phone_binding";
const KIND_LOGIN_BINDING: &str = "login_binding";

pub(crate) const OAUTH_STATE_TTL_MILLIS: u128 = 10 * 60 * 1000;
/// Maximum failed verification attempts for ephemeral code artifacts
/// (password reset / code login) before the artifact is invalidated.
/// Mirrors the messaging-plane challenge limit.
pub(crate) const MAX_VERIFICATION_CODE_ATTEMPTS: u64 = 5;
/// Lifetime of a pending OAuth phone-binding challenge. The window has to be
/// long enough for the person to receive and type an SMS code, and short
/// enough that a stolen ticket is useless.
pub(crate) const OAUTH_PHONE_BINDING_TTL_MILLIS: u128 = 10 * 60 * 1000;

fn artifact_key(tenant_id: &str, kind: &str, key: &str) -> String {
    format!("{tenant_id}:{kind}:{key}")
}

fn millis_to_timestamp(millis: u128) -> DateTime<Utc> {
    let seconds = (millis / 1000) as i64;
    let nanos = ((millis % 1000) * 1_000_000) as u32;
    DateTime::from_timestamp(seconds, nanos).unwrap_or_else(Utc::now)
}

pub(crate) async fn cleanup_expired_artifacts(pg: &PgPool) -> Result<(), String> {
    sqlx::query("DELETE FROM iam_ephemeral_artifact WHERE expires_at <= $1")
        .bind(current_timestamp_utc())
        .execute(pg)
        .await
        .map_err(|error| format!("cleanup ephemeral artifacts failed: {error}"))?;
    Ok(())
}

pub(crate) async fn check_rate_limit(
    pg: &PgPool,
    tenant_id: &str,
    key: &str,
    max_requests: u32,
    window_seconds: u32,
) -> Result<bool, String> {
    sdkwork_iam_web_adapter::check_rate_limit(pg, tenant_id, key, max_requests, window_seconds)
        .await
}

pub(crate) async fn upsert_password_reset_request(
    pg: &PgPool,
    tenant_id: &str,
    account_key: &str,
    request: &LocalPasswordResetRequest,
) -> Result<(), String> {
    let storage_key = artifact_key(tenant_id, KIND_PASSWORD_RESET, account_key);
    let payload = json!({
        "codeHash": crate::tokens::hash_token(&request.code),
        "attempts": 0,
        "expireTimeMs": request.expire_time,
        "username": request.username,
    });
    let timestamp = current_timestamp_utc();
    sqlx::query(
        "INSERT INTO iam_ephemeral_artifact \
         (artifact_key, tenant_id, artifact_kind, payload_json, expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (artifact_key) DO UPDATE SET \
           payload_json = EXCLUDED.payload_json, \
           expires_at = EXCLUDED.expires_at, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&storage_key)
    .bind(tenant_id)
    .bind(KIND_PASSWORD_RESET)
    .bind(Json(payload))
    .bind(millis_to_timestamp(request.expire_time))
    .bind(&timestamp)
    .bind(&timestamp)
    .execute(pg)
    .await
    .map_err(|error| format!("upsert password reset artifact failed: {error}"))?;
    Ok(())
}

pub(crate) async fn consume_password_reset_request(
    pg: &PgPool,
    tenant_id: &str,
    account_key: &str,
    expected_username: &str,
    expected_code: &str,
) -> Result<bool, String> {
    let storage_key = artifact_key(tenant_id, KIND_PASSWORD_RESET, account_key);
    consume_code_artifact(
        pg,
        &storage_key,
        "username",
        expected_username,
        expected_code,
    )
    .await
    .map_err(|error| format!("consume password reset artifact failed: {error}"))
}

/// Consumes a verification-code artifact: constant-time hash comparison,
/// one-time deletion on success, and an attempt ceiling
/// ([`MAX_VERIFICATION_CODE_ATTEMPTS`]) after which the artifact is
/// invalidated. The row lock serializes concurrent attempts so the
/// counter cannot be raced. Artifacts written before code hashing landed
/// (plaintext `code`, lived at most one TTL) are still accepted by hashing
/// the stored value before comparison.
async fn consume_code_artifact(
    pg: &PgPool,
    storage_key: &str,
    identity_field: &str,
    expected_identity: &str,
    expected_code: &str,
) -> Result<bool, String> {
    let expected_hash = crate::tokens::hash_token(expected_code);
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin code artifact transaction failed: {error}"))?;
    let row = sqlx::query(
        "SELECT payload_json, expires_at FROM iam_ephemeral_artifact \
         WHERE artifact_key = $1 FOR UPDATE",
    )
    .bind(storage_key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load code artifact failed: {error}"))?;
    let Some(row) = row else {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback missing code artifact failed: {error}"))?;
        return Ok(false);
    };
    let payload: Json<Value> = row.get(0);
    let expires_at: DateTime<Utc> = row.get(1);
    if expires_at <= current_timestamp_utc()
        || payload.0.get(identity_field).and_then(Value::as_str) != Some(expected_identity)
    {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback rejected code artifact failed: {error}"))?;
        return Ok(false);
    }
    let stored_hash = payload
        .0
        .get("codeHash")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            payload
                .0
                .get("code")
                .and_then(Value::as_str)
                .map(|code| crate::tokens::hash_token(code))
        });
    if let Some(stored_hash) = stored_hash {
        if crate::directory::secure_compare_secrets(&stored_hash, &expected_hash) {
            sqlx::query("DELETE FROM iam_ephemeral_artifact WHERE artifact_key = $1")
                .bind(storage_key)
                .execute(&mut *tx)
                .await
                .map_err(|error| format!("delete consumed code artifact failed: {error}"))?;
            tx.commit()
                .await
                .map_err(|error| format!("commit code artifact consumption failed: {error}"))?;
            return Ok(true);
        }
    }
    let attempts = payload
        .0
        .get("attempts")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        + 1;
    if attempts >= MAX_VERIFICATION_CODE_ATTEMPTS {
        sqlx::query("DELETE FROM iam_ephemeral_artifact WHERE artifact_key = $1")
            .bind(storage_key)
            .execute(&mut *tx)
            .await
            .map_err(|error| format!("delete exhausted code artifact failed: {error}"))?;
    } else {
        let mut updated = payload.0;
        updated["attempts"] = json!(attempts);
        // Scrub any legacy plaintext code field on rewrite.
        if let Value::Object(fields) = &mut updated {
            fields.remove("code");
        }
        sqlx::query(
            "UPDATE iam_ephemeral_artifact SET payload_json = $2, updated_at = $3 \
             WHERE artifact_key = $1",
        )
        .bind(storage_key)
        .bind(Json(updated))
        .bind(current_timestamp_utc())
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("record code attempt failed: {error}"))?;
    }
    tx.commit()
        .await
        .map_err(|error| format!("commit code attempt record failed: {error}"))?;
    Ok(false)
}

pub(crate) async fn upsert_code_login_request(
    pg: &PgPool,
    tenant_id: &str,
    account_key: &str,
    request: &LocalPasswordResetRequest,
) -> Result<(), String> {
    let storage_key = artifact_key(tenant_id, KIND_CODE_LOGIN, account_key);
    let payload = json!({
        "codeHash": crate::tokens::hash_token(&request.code),
        "attempts": 0,
        "expireTimeMs": request.expire_time,
        "account": request.username,
    });
    let timestamp = current_timestamp_utc();
    sqlx::query(
        "INSERT INTO iam_ephemeral_artifact \
         (artifact_key, tenant_id, artifact_kind, payload_json, expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (artifact_key) DO UPDATE SET \
           payload_json = EXCLUDED.payload_json, \
           expires_at = EXCLUDED.expires_at, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&storage_key)
    .bind(tenant_id)
    .bind(KIND_CODE_LOGIN)
    .bind(Json(payload))
    .bind(millis_to_timestamp(request.expire_time))
    .bind(&timestamp)
    .bind(&timestamp)
    .execute(pg)
    .await
    .map_err(|error| format!("upsert code login artifact failed: {error}"))?;
    Ok(())
}

pub(crate) async fn consume_code_login_request(
    pg: &PgPool,
    tenant_id: &str,
    account_key: &str,
    expected_account: &str,
    expected_code: &str,
) -> Result<bool, String> {
    let storage_key = artifact_key(tenant_id, KIND_CODE_LOGIN, account_key);
    consume_code_artifact(pg, &storage_key, "account", expected_account, expected_code)
        .await
        .map_err(|error| format!("consume code login artifact failed: {error}"))
}

pub(crate) async fn insert_login_continuation(
    pg: &PgPool,
    tenant_id: &str,
    token: &str,
    continuation: &LocalLoginContinuation,
) -> Result<(), String> {
    let storage_key = artifact_key(tenant_id, KIND_LOGIN_CONTINUATION, token);
    let payload = login_continuation_to_json(continuation);
    let timestamp = current_timestamp_utc();
    sqlx::query(
        "INSERT INTO iam_ephemeral_artifact \
         (artifact_key, tenant_id, artifact_kind, payload_json, expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (artifact_key) DO UPDATE SET \
           payload_json = EXCLUDED.payload_json, \
           expires_at = EXCLUDED.expires_at, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&storage_key)
    .bind(tenant_id)
    .bind(KIND_LOGIN_CONTINUATION)
    .bind(Json(payload))
    .bind(millis_to_timestamp(continuation.expire_time))
    .bind(&timestamp)
    .bind(&timestamp)
    .execute(pg)
    .await
    .map_err(|error| format!("insert login continuation artifact failed: {error}"))?;
    Ok(())
}

pub(crate) async fn take_login_continuation(
    pg: &PgPool,
    tenant_id: &str,
    token: &str,
) -> Result<Option<LocalLoginContinuation>, String> {
    let storage_key = artifact_key(tenant_id, KIND_LOGIN_CONTINUATION, token);
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin login continuation transaction failed: {error}"))?;
    let row = sqlx::query(
        "SELECT payload_json FROM iam_ephemeral_artifact \
         WHERE artifact_key = $1 AND expires_at > $2 \
         FOR UPDATE",
    )
    .bind(&storage_key)
    .bind(current_timestamp_utc())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load login continuation artifact failed: {error}"))?;
    let Some(row) = row else {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback empty login continuation failed: {error}"))?;
        return Ok(None);
    };
    let payload: Json<Value> = row.get(0);
    sqlx::query("DELETE FROM iam_ephemeral_artifact WHERE artifact_key = $1")
        .bind(&storage_key)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("delete login continuation artifact failed: {error}"))?;
    tx.commit()
        .await
        .map_err(|error| format!("commit login continuation transaction failed: {error}"))?;
    Ok(login_continuation_from_json(&payload.0))
}

/// Restores a login continuation that was consumed but rejected afterwards.
///
/// `take_login_continuation` deletes the artifact before the caller validates
/// the selection, so a rejected selection would otherwise burn the single-use
/// token and force the user back through credential entry. Handlers call this
/// on every validation failure so the browser can correct its choice once
/// without losing the login attempt.
pub(crate) async fn release_login_continuation(
    pg: &PgPool,
    tenant_id: &str,
    token: &str,
    continuation: &LocalLoginContinuation,
) -> Result<(), String> {
    if continuation.expire_time < current_millis() {
        return Ok(());
    }
    insert_login_continuation(pg, tenant_id, token, continuation).await
}

pub(crate) async fn upsert_qr_session(
    pg: &PgPool,
    tenant_id: &str,
    session: &LocalQrSession,
) -> Result<(), String> {
    let storage_key = artifact_key(tenant_id, KIND_QR_SESSION, &session.session_key);
    let payload = qr_session_to_payload(session)?;
    let timestamp = current_timestamp_utc();
    sqlx::query(
        "INSERT INTO iam_ephemeral_artifact \
         (artifact_key, tenant_id, artifact_kind, payload_json, expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (artifact_key) DO UPDATE SET \
           payload_json = EXCLUDED.payload_json, \
           expires_at = EXCLUDED.expires_at, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&storage_key)
    .bind(tenant_id)
    .bind(KIND_QR_SESSION)
    .bind(Json(payload))
    .bind(millis_to_timestamp(session.expire_time))
    .bind(&timestamp)
    .bind(&timestamp)
    .execute(pg)
    .await
    .map_err(|error| format!("upsert qr session artifact failed: {error}"))?;
    Ok(())
}

pub(crate) async fn get_qr_session(
    pg: &PgPool,
    tenant_id: &str,
    session_key: &str,
) -> Result<Option<LocalQrSession>, String> {
    let storage_key = artifact_key(tenant_id, KIND_QR_SESSION, session_key);
    let row = sqlx::query(
        "SELECT payload_json FROM iam_ephemeral_artifact \
         WHERE artifact_key = $1 AND expires_at > $2",
    )
    .bind(&storage_key)
    .bind(current_timestamp_utc())
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load qr session artifact failed: {error}"))?;
    Ok(row.and_then(|row| {
        let payload: Json<Value> = row.get(0);
        qr_session_from_payload(&payload.0, session_key)
    }))
}

pub(crate) async fn qr_session_exists(
    pg: &PgPool,
    tenant_id: &str,
    session_key: &str,
) -> Result<bool, String> {
    let storage_key = artifact_key(tenant_id, KIND_QR_SESSION, session_key);
    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS( \
           SELECT 1 FROM iam_ephemeral_artifact \
           WHERE artifact_key = $1 AND expires_at > $2 \
         )",
    )
    .bind(&storage_key)
    .bind(current_timestamp_utc())
    .fetch_one(pg)
    .await
    .map_err(|error| format!("check qr session artifact failed: {error}"))?;
    Ok(exists)
}

pub(crate) async fn mutate_qr_session(
    pg: &PgPool,
    tenant_id: &str,
    session_key: &str,
    mutate: impl FnOnce(&mut LocalQrSession),
) -> Result<Option<LocalQrSession>, String> {
    let storage_key = artifact_key(tenant_id, KIND_QR_SESSION, session_key);
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin qr session transaction failed: {error}"))?;
    let row = sqlx::query(
        "SELECT payload_json FROM iam_ephemeral_artifact \
         WHERE artifact_key = $1 AND expires_at > $2 \
         FOR UPDATE",
    )
    .bind(&storage_key)
    .bind(current_timestamp_utc())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load qr session artifact failed: {error}"))?;
    let Some(row) = row else {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback empty qr session failed: {error}"))?;
        return Ok(None);
    };
    let payload: Json<Value> = row.get(0);
    let mut session = qr_session_from_payload(&payload.0, session_key)
        .ok_or_else(|| "qr session payload is invalid".to_string())?;
    mutate(&mut session);
    let next_payload = qr_session_to_payload(&session)?;
    let timestamp = current_timestamp_utc();
    sqlx::query(
        "UPDATE iam_ephemeral_artifact \
         SET payload_json = $2, expires_at = $3, updated_at = $4 \
         WHERE artifact_key = $1",
    )
    .bind(&storage_key)
    .bind(Json(next_payload))
    .bind(millis_to_timestamp(session.expire_time))
    .bind(&timestamp)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("update qr session artifact failed: {error}"))?;
    tx.commit()
        .await
        .map_err(|error| format!("commit qr session transaction failed: {error}"))?;
    Ok(Some(session))
}

/// Stores one pending OAuth phone-binding challenge under `token`.
///
/// The ticket is the only thing the client holds between "the provider told us
/// who this is" and "the person proved ownership of a phone"; it carries no
/// session and is consumed exactly once by the completion call.
pub(crate) async fn upsert_oauth_phone_binding(
    pg: &PgPool,
    tenant_id: &str,
    token: &str,
    expire_time_millis: u128,
    payload: &Value,
) -> Result<(), String> {
    let storage_key = artifact_key(tenant_id, KIND_OAUTH_PHONE_BINDING, token);
    let timestamp = current_timestamp_utc();
    sqlx::query(
        "INSERT INTO iam_ephemeral_artifact \
         (artifact_key, tenant_id, artifact_kind, payload_json, expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (artifact_key) DO UPDATE SET \
           payload_json = EXCLUDED.payload_json, \
           expires_at = EXCLUDED.expires_at, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&storage_key)
    .bind(tenant_id)
    .bind(KIND_OAUTH_PHONE_BINDING)
    .bind(Json(payload.clone()))
    .bind(millis_to_timestamp(expire_time_millis))
    .bind(&timestamp)
    .bind(&timestamp)
    .execute(pg)
    .await
    .map_err(|error| format!("upsert oauth phone binding artifact failed: {error}"))?;
    Ok(())
}

/// Reads a pending OAuth phone-binding challenge without consuming it, so the
/// verification-code request can validate the ticket while the completion call
/// still owns the single consumption.
pub(crate) async fn get_oauth_phone_binding(
    pg: &PgPool,
    tenant_id: &str,
    token: &str,
) -> Result<Option<Value>, String> {
    let storage_key = artifact_key(tenant_id, KIND_OAUTH_PHONE_BINDING, token);
    let row = sqlx::query(
        "SELECT payload_json FROM iam_ephemeral_artifact \
         WHERE artifact_key = $1 AND expires_at > $2",
    )
    .bind(&storage_key)
    .bind(current_timestamp_utc())
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load oauth phone binding artifact failed: {error}"))?;
    Ok(row.map(|row| {
        let payload: Json<Value> = row.get(0);
        payload.0
    }))
}

/// Atomically consumes a pending OAuth phone-binding challenge.
pub(crate) async fn take_oauth_phone_binding(
    pg: &PgPool,
    tenant_id: &str,
    token: &str,
) -> Result<Option<Value>, String> {
    let storage_key = artifact_key(tenant_id, KIND_OAUTH_PHONE_BINDING, token);
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin oauth phone binding transaction failed: {error}"))?;
    let row = sqlx::query(
        "SELECT payload_json FROM iam_ephemeral_artifact \
         WHERE artifact_key = $1 AND expires_at > $2 \
         FOR UPDATE",
    )
    .bind(&storage_key)
    .bind(current_timestamp_utc())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load oauth phone binding artifact failed: {error}"))?;
    let Some(row) = row else {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback empty oauth phone binding failed: {error}"))?;
        return Ok(None);
    };
    let payload: Json<Value> = row.get(0);
    sqlx::query("DELETE FROM iam_ephemeral_artifact WHERE artifact_key = $1")
        .bind(&storage_key)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("delete oauth phone binding artifact failed: {error}"))?;
    tx.commit()
        .await
        .map_err(|error| format!("commit oauth phone binding transaction failed: {error}"))?;
    Ok(Some(payload.0))
}

/// Stores one pending login/registration binding challenge under `token`.
pub(crate) async fn upsert_login_binding(
    pg: &PgPool,
    tenant_id: &str,
    token: &str,
    expire_time_millis: u128,
    payload: &Value,
) -> Result<(), String> {
    let storage_key = artifact_key(tenant_id, KIND_LOGIN_BINDING, token);
    let timestamp = current_timestamp_utc();
    sqlx::query(
        "INSERT INTO iam_ephemeral_artifact \
         (artifact_key, tenant_id, artifact_kind, payload_json, expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (artifact_key) DO UPDATE SET \
           payload_json = EXCLUDED.payload_json, \
           expires_at = EXCLUDED.expires_at, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&storage_key)
    .bind(tenant_id)
    .bind(KIND_LOGIN_BINDING)
    .bind(Json(payload.clone()))
    .bind(millis_to_timestamp(expire_time_millis))
    .bind(&timestamp)
    .bind(&timestamp)
    .execute(pg)
    .await
    .map_err(|error| format!("upsert login binding artifact failed: {error}"))?;
    Ok(())
}

/// Reads a pending binding challenge without consuming it.
pub(crate) async fn get_login_binding(
    pg: &PgPool,
    tenant_id: &str,
    token: &str,
) -> Result<Option<Value>, String> {
    let storage_key = artifact_key(tenant_id, KIND_LOGIN_BINDING, token);
    let row = sqlx::query(
        "SELECT payload_json FROM iam_ephemeral_artifact \
         WHERE artifact_key = $1 AND expires_at > $2",
    )
    .bind(&storage_key)
    .bind(current_timestamp_utc())
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load login binding artifact failed: {error}"))?;
    Ok(row.map(|row| {
        let payload: Json<Value> = row.get(0);
        payload.0
    }))
}

/// Atomically consumes a pending binding challenge.
pub(crate) async fn take_login_binding(
    pg: &PgPool,
    tenant_id: &str,
    token: &str,
) -> Result<Option<Value>, String> {
    let storage_key = artifact_key(tenant_id, KIND_LOGIN_BINDING, token);
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin login binding transaction failed: {error}"))?;
    let row = sqlx::query(
        "SELECT payload_json FROM iam_ephemeral_artifact \
         WHERE artifact_key = $1 AND expires_at > $2 \
         FOR UPDATE",
    )
    .bind(&storage_key)
    .bind(current_timestamp_utc())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load login binding artifact failed: {error}"))?;
    let Some(row) = row else {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback empty login binding failed: {error}"))?;
        return Ok(None);
    };
    let payload: Json<Value> = row.get(0);
    sqlx::query("DELETE FROM iam_ephemeral_artifact WHERE artifact_key = $1")
        .bind(&storage_key)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("delete login binding artifact failed: {error}"))?;
    tx.commit()
        .await
        .map_err(|error| format!("commit login binding transaction failed: {error}"))?;
    Ok(Some(payload.0))
}

fn login_continuation_to_json(continuation: &LocalLoginContinuation) -> Value {
    json!({
        "continuationKind": continuation.continuation_kind,
        "deviceId": continuation.device_id,
        "expireTimeMs": continuation.expire_time,
        "organizationIds": continuation.organization_ids,
        "policyAppId": continuation.policy_app_id,
        "qrSessionKey": continuation.qr_session_key,
        "runtimeAppId": continuation.runtime_app_id,
        "tenantId": continuation.tenant_id,
        "user": user_to_json(&continuation.user),
    })
}

fn login_continuation_from_json(payload: &Value) -> Option<LocalLoginContinuation> {
    let expire_time = payload["expireTimeMs"].as_u64()? as u128;
    let continuation_kind = optional_string(payload.get("continuationKind"))
        .unwrap_or_else(|| "organization".to_string());
    let organization_ids = payload
        .get("organizationIds")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let qr_session_key = optional_string(payload.get("qrSessionKey"));
    let runtime_app_id = optional_string(payload.get("runtimeAppId"))
        .or_else(|| optional_string(payload.get("runtime_app_id")))
        .unwrap_or_default();
    let policy_app_id = optional_string(payload.get("policyAppId"))
        .or_else(|| optional_string(payload.get("policy_app_id")))
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| runtime_app_id.clone());
    let tenant_id = optional_string(payload.get("tenantId")).unwrap_or_default();
    let user = user_from_json(payload.get("user")?)?;
    Some(LocalLoginContinuation {
        continuation_kind,
        device_id: optional_string(payload.get("deviceId"))
            .or_else(|| optional_string(payload.get("device_id"))),
        expire_time,
        organization_ids,
        policy_app_id,
        qr_session_key,
        runtime_app_id,
        tenant_id,
        user,
    })
}

/// Encrypts a QR-artifact secret (poll secret, completed-session JSON) at
/// rest with the signing secret-reference encryption. In a production
/// posture without a signing master secret this fails closed instead of
/// persisting plaintext bearer material in the ephemeral table.
pub(crate) fn encrypt_qr_artifact_secret(plaintext: &str) -> Result<String, String> {
    sdkwork_iam_bootstrap::try_encode_signing_secret_ref(plaintext.as_bytes())
}

pub(crate) fn decrypt_qr_artifact_secret(stored: &str) -> Option<String> {
    let bytes = sdkwork_iam_bootstrap::decode_signing_secret_ref(stored).ok()?;
    String::from_utf8(bytes).ok()
}

fn completed_session_from_payload(payload: &Value) -> Option<LocalSession> {
    payload
        .get("completedSessionEncrypted")
        .and_then(Value::as_str)
        .and_then(decrypt_qr_artifact_secret)
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| session_from_json(&value))
        // Read compatibility for artifacts written before encryption landed
        // (they expire within one QR-session TTL).
        .or_else(|| payload.get("completedSession").and_then(session_from_json))
}

fn qr_session_to_payload(session: &LocalQrSession) -> Result<Value, String> {
    let mut payload = json!({
        "expireTimeMs": session.expire_time,
        "fallbackUrl": session.fallback_url,
        "followLogin": session.follow_login.clone(),
        "organizationSelection": session.organization_selection.clone(),
        "ownerTenantId": session.owner_tenant_id,
        "policyAppId": session.policy_app_id,
        "purpose": session.purpose,
        "qrContent": session.qr_content,
        "qrContentMode": session.qr_content_mode,
        "qrImageUrl": session.qr_image_url,
        "sessionExchanged": session.session_exchanged,
        "sessionKey": session.session_key,
        "status": session.status,
    });
    if !session.scan_token.is_empty() {
        payload["scanTokenEncrypted"] = json!(encrypt_qr_artifact_secret(&session.scan_token)?);
    }
    if !session.poll_secret.is_empty() {
        payload["pollSecretEncrypted"] = json!(encrypt_qr_artifact_secret(&session.poll_secret)?);
    }
    if let Some(completed) = session.completed_session.as_ref() {
        let serialized = serde_json::to_string(&session_to_json(completed))
            .map_err(|error| format!("serialize completed QR session failed: {error}"))?;
        payload["completedSessionEncrypted"] = json!(encrypt_qr_artifact_secret(&serialized)?);
    }
    Ok(payload)
}

fn qr_session_from_payload(payload: &Value, session_key: &str) -> Option<LocalQrSession> {
    let completed_session = completed_session_from_payload(payload);
    Some(LocalQrSession {
        completed_session,
        expire_time: payload["expireTimeMs"].as_u64()? as u128,
        fallback_url: optional_string(payload.get("fallbackUrl"))?,
        follow_login: payload
            .get("followLogin")
            .cloned()
            .filter(|value| !value.is_null()),
        organization_selection: payload.get("organizationSelection").cloned(),
        owner_tenant_id: optional_string(payload.get("ownerTenantId"))
            .or_else(|| optional_string(payload.get("owner_tenant_id"))),
        policy_app_id: optional_string(payload.get("policyAppId"))
            .or_else(|| optional_string(payload.get("policy_app_id"))),
        poll_secret: optional_string(payload.get("pollSecretEncrypted"))
            .and_then(|encrypted| decrypt_qr_artifact_secret(&encrypted))
            .or_else(|| optional_string(payload.get("pollSecret")))?,
        scan_token: optional_string(payload.get("scanTokenEncrypted"))
            .and_then(|encrypted| decrypt_qr_artifact_secret(&encrypted))
            .or_else(|| optional_string(payload.get("scanToken")))
            .unwrap_or_default(),
        purpose: optional_string(payload.get("purpose"))?,
        qr_content: optional_string(payload.get("qrContent"))?,
        qr_content_mode: optional_string(payload.get("qrContentMode"))?,
        qr_image_url: optional_string(payload.get("qrImageUrl")),
        session_exchanged: payload["sessionExchanged"].as_bool().unwrap_or(false),
        session_key: optional_string(payload.get("sessionKey"))
            .unwrap_or_else(|| session_key.to_string()),
        status: optional_string(payload.get("status"))?,
    })
}

fn user_from_json(value: &Value) -> Option<LocalIamUser> {
    let tenant_id = optional_string(value.get("tenantId"))
        .or_else(|| optional_string(value.get("tenant_id")))?;
    Some(LocalIamUser {
        display_name: optional_string(value.get("displayName"))
            .or_else(|| optional_string(value.get("name")))?,
        email: optional_string(value.get("email")),
        email_verified: value["emailVerified"].as_bool().unwrap_or(false),
        id: optional_string(value.get("id")).or_else(|| optional_string(value.get("userId")))?,
        last_login_at: optional_string(value.get("lastLoginAt")),
        password_changed_at: optional_string(value.get("passwordChangedAt")),
        phone: optional_string(value.get("phone")),
        phone_verified: value["phoneVerified"].as_bool().unwrap_or(false),
        tenant_id,
        username: optional_string(value.get("username"))?,
    })
}

fn session_from_json(value: &Value) -> Option<LocalSession> {
    use sdkwork_iam_context_service::{AuthLevel, DeploymentMode, IamAppContext, IamUserSurface};

    let access_token = optional_string(value.get("accessToken"))?;
    let auth_token = optional_string(value.get("authToken"))?;
    let refresh_token = optional_string(value.get("refreshToken")).unwrap_or_default();
    let session_id = optional_string(value.get("sessionId"))?;
    let context = value.get("context")?;
    let user = user_from_json(value.get("user")?)?;
    let auth_level = match optional_string(context.get("authLevel"))?.as_str() {
        "mfa" => AuthLevel::Mfa,
        "system" => AuthLevel::System,
        "password" => AuthLevel::Password,
        _ => AuthLevel::Anonymous,
    };
    let deployment_mode = match optional_string(context.get("deploymentMode"))?.as_str() {
        "local" => DeploymentMode::Local,
        "private" => DeploymentMode::Private,
        _ => DeploymentMode::Saas,
    };
    let data_scope = context["dataScope"]
        .as_array()?
        .iter()
        .filter_map(|entry| entry.as_str().map(str::to_string))
        .collect();
    let permission_scope = context["permissionScope"]
        .as_array()?
        .iter()
        .filter_map(|entry| entry.as_str().map(str::to_string))
        .collect();
    let login_scope = login_scope_from_string(
        &optional_string(context.get("loginScope")).unwrap_or_else(|| "TENANT".to_string()),
    );
    let organization_id = resolve_login_organization_scope(
        optional_string(context.get("organizationId")).as_deref(),
        &login_scope,
    )?;
    let organization_member = login_scope == sdkwork_iam_context_service::LoginScope::Organization;
    Some(LocalSession {
        access_token,
        auth_token,
        context: IamAppContext {
            app_id: optional_string(context.get("appId"))?,
            auth_level,
            data_scope,
            deployment_mode,
            environment: environment_from_config(
                &optional_string(context.get("environment")).unwrap_or_else(|| "local".to_string()),
            ),
            login_scope,
            organization_id: Some(organization_id),
            permission_scope,
            session_id: optional_string(context.get("sessionId"))
                .unwrap_or_else(|| session_id.clone()),
            tenant_id: optional_string(context.get("tenantId"))?,
            user_id: optional_string(context.get("userId")).unwrap_or_else(|| user.id.clone()),
            principal_kind: sdkwork_iam_context_service::IamPrincipalKind::User,
            principal_id: optional_string(context.get("userId")).unwrap_or_else(|| user.id.clone()),
            user_surface: IamUserSurface {
                app: true,
                organization_member,
            },
            menu_visibility: sdkwork_iam_context_service::default_session_menu_visibility(),
            standard_role_codes: Vec::new(),
            display_name: user.display_name.clone(),
            email: user.email.clone().unwrap_or_default(),
            email_verified: user.email_verified,
        },
        refresh_token,
        session_id,
        user,
        device_id: optional_string(value.get("deviceId"))
            .or_else(|| optional_string(value.get("device_id"))),
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct OAuthStateRecord {
    pub(crate) pkce_verifier: Option<String>,
    pub(crate) provider: String,
    pub(crate) redirect_uri: String,
    /// Resource account explicitly selected by a scan-login mode. When set,
    /// code exchange uses this account's OAuth client instead of the runtime
    /// application's default provider binding.
    pub(crate) resource_account_id: Option<String>,
    pub(crate) state: String,
    pub(crate) tenant_id: String,
    pub(crate) runtime_app_id: String,
    /// OAuth scope requested at authorization time (WeChat
    /// `snsapi_base`/`snsapi_userinfo`). Carried into the code exchange so
    /// the exchange can skip userinfo for silent authorization.
    pub(crate) scope: Option<String>,
    /// When this OAuth round trip is binding a provider identity onto an
    /// account that is already authenticated but still owes a required
    /// binding, this carries the one-time login-binding ticket. The callback
    /// exchange uses the ticket's user as the signed-in link target instead of
    /// requiring a session that the user does not have yet.
    pub(crate) binding_continuation_token: Option<String>,
}

/// Registers an OAuth state artifact. Returns `Ok(false)` when the state
/// already exists but is bound to a different provider or redirect URI —
/// re-registering it would let one request hijack another's pending
/// authorization, so callers must reject that as a conflict.
pub(crate) async fn upsert_oauth_state(
    pg: &PgPool,
    tenant_id: &str,
    record: &OAuthStateRecord,
) -> Result<bool, String> {
    let storage_key = artifact_key(tenant_id, KIND_OAUTH_STATE, &record.state);
    let payload = json!({
        "pkceVerifier": record.pkce_verifier,
        "provider": record.provider,
        "redirectUri": record.redirect_uri,
        "resourceAccountId": record.resource_account_id,
        "state": record.state,
        "tenantId": record.tenant_id,
        "runtimeAppId": record.runtime_app_id,
        "scope": record.scope,
        "bindingContinuationToken": record.binding_continuation_token,
    });
    let expires_at = millis_to_timestamp(current_millis() + OAUTH_STATE_TTL_MILLIS);
    let timestamp = current_timestamp_utc();
    let result = sqlx::query(
        "INSERT INTO iam_ephemeral_artifact \
         (artifact_key, tenant_id, artifact_kind, payload_json, expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (artifact_key) DO UPDATE SET \
           payload_json = EXCLUDED.payload_json, \
           expires_at = EXCLUDED.expires_at, \
           updated_at = EXCLUDED.updated_at \
         WHERE iam_ephemeral_artifact.payload_json->>'provider' = EXCLUDED.payload_json->>'provider' \
           AND iam_ephemeral_artifact.payload_json->>'redirectUri' = EXCLUDED.payload_json->>'redirectUri'",
    )
    .bind(&storage_key)
    .bind(tenant_id)
    .bind(KIND_OAUTH_STATE)
    .bind(Json(payload))
    .bind(expires_at)
    .bind(&timestamp)
    .bind(&timestamp)
    .execute(pg)
    .await
    .map_err(|error| format!("upsert oauth state artifact failed: {error}"))?;
    Ok(result.rows_affected() > 0)
}

pub(crate) async fn take_oauth_state(
    pg: &PgPool,
    tenant_id: &str,
    state: &str,
) -> Result<Option<OAuthStateRecord>, String> {
    let storage_key = artifact_key(tenant_id, KIND_OAUTH_STATE, state);
    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin oauth state transaction failed: {error}"))?;
    let row = sqlx::query(
        "SELECT payload_json FROM iam_ephemeral_artifact \
         WHERE artifact_key = $1 AND expires_at > $2 \
         FOR UPDATE",
    )
    .bind(&storage_key)
    .bind(current_timestamp_utc())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load oauth state artifact failed: {error}"))?;
    let Some(row) = row else {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback empty oauth state failed: {error}"))?;
        return Ok(None);
    };
    let payload: Json<Value> = row.get(0);
    sqlx::query("DELETE FROM iam_ephemeral_artifact WHERE artifact_key = $1")
        .bind(&storage_key)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("delete oauth state artifact failed: {error}"))?;
    tx.commit()
        .await
        .map_err(|error| format!("commit oauth state transaction failed: {error}"))?;
    let provider = payload
        .0
        .get("provider")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "stored oauth state is missing provider".to_string())?;
    let redirect_uri = payload
        .0
        .get("redirectUri")
        .or_else(|| payload.0.get("redirect_uri"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "stored oauth state is missing redirectUri".to_string())?;
    let tenant_id = payload
        .0
        .get("tenantId")
        .or_else(|| payload.0.get("tenant_id"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_default();
    let runtime_app_id = payload
        .0
        .get("runtimeAppId")
        .or_else(|| payload.0.get("runtime_app_id"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_default();
    let pkce_verifier = payload
        .0
        .get("pkceVerifier")
        .or_else(|| payload.0.get("pkce_verifier"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let scope = payload
        .0
        .get("scope")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let resource_account_id = payload
        .0
        .get("resourceAccountId")
        .or_else(|| payload.0.get("resource_account_id"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let binding_continuation_token = payload
        .0
        .get("bindingContinuationToken")
        .or_else(|| payload.0.get("binding_continuation_token"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Ok(Some(OAuthStateRecord {
        binding_continuation_token,
        pkce_verifier,
        provider,
        redirect_uri,
        resource_account_id,
        scope,
        state: state.to_string(),
        tenant_id,
        runtime_app_id,
    }))
}
