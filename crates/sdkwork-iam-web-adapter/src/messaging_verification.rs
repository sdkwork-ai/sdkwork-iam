//! Server-side verification against `messaging_verification_challenge` rows.
//!
//! Verification-code delivery is owned by `sdkwork-messaging`; IAM consumes the
//! authoritative challenge store when co-deployed against a shared database.

use chrono::Utc;
use sdkwork_utils_rust::{aes_gcm_decrypt, derive_aes_256_key, secure_compare, sha256_hash};
use sqlx::{PgPool, Row};

pub const MESSAGING_VERIFICATION_SCENE_RESET_PASSWORD: &str = "RESET_PASSWORD";
pub const MESSAGING_VERIFICATION_SCENE_BIND_EMAIL: &str = "BIND_EMAIL";
pub const MESSAGING_VERIFICATION_SCENE_BIND_PHONE: &str = "BIND_PHONE";
pub const MESSAGING_VERIFICATION_SCENE_LOGIN: &str = "LOGIN";
/// Ownership proof for a phone number that is being associated with an
/// inbound OAuth identity (third-party login, mini program, official account).
pub const MESSAGING_VERIFICATION_SCENE_OAUTH_PHONE_BINDING: &str = "OAUTH_PHONE_BINDING";
pub const MESSAGING_VERIFICATION_SCENE_REGISTER: &str = "REGISTER";

pub fn messaging_verification_enabled() -> bool {
    read_env_flag(&[
        "SDKWORK_IAM_MESSAGING_VERIFICATION_ENABLED",
        "SDKWORK_IAM_MESSAGING_VERIFICATION",
    ])
}

pub fn messaging_verification_target_hash(target: &str, channel: &str) -> String {
    let normalized = if channel == "email" {
        target.trim().to_ascii_lowercase()
    } else {
        target.trim().to_owned()
    };
    sha256_hash(normalized.as_bytes())
}

pub fn messaging_verification_code_hash(code: &str) -> String {
    sha256_hash(code.trim().as_bytes())
}

pub struct MessagingVerificationRequest<'a> {
    pub tenant_id: &'a str,
    pub organization_id: &'a str,
    pub scene_code: &'a str,
    pub channel: &'a str,
    pub target: &'a str,
    pub code: &'a str,
}

pub async fn messaging_verification_table_available(pg: &PgPool) -> bool {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS ( \
            SELECT 1 FROM information_schema.tables \
            WHERE table_schema = 'public' AND table_name = 'messaging_verification_challenge' \
         )",
    )
    .fetch_one(pg)
    .await
    .unwrap_or(false)
}

/// Scrubs the plaintext verification code (body and subject) from a
/// spent challenge's send record. Pending records keep the code so an
/// operator can read it from the detail; once the challenge is consumed,
/// locked or superseded the durable copy is redacted.
async fn redact_verification_body(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    outbound_message_id: Option<i64>,
    timestamp: &str,
) -> Result<(), String> {
    let Some(outbound_message_id) = outbound_message_id else {
        return Ok(());
    };
    sqlx::query(
        "UPDATE messaging_outbound_message \
         SET body = '[verification code redacted]', subject = NULL, \
             updated_at = $2::timestamptz \
         WHERE id = $1",
    )
    .bind(outbound_message_id)
    .bind(timestamp)
    .execute(&mut **tx)
    .await
    .map_err(|error| format!("redact verification send record failed: {error}"))?;
    Ok(())
}

fn verification_attempt_limit(max_attempts: i32) -> i32 {
    max_attempts.clamp(1, 10)
}

pub async fn verify_and_consume_messaging_challenge(
    pg: &PgPool,
    request: &MessagingVerificationRequest<'_>,
) -> Result<(), String> {
    if !messaging_verification_table_available(pg).await {
        return Err("messaging verification store is not available".to_string());
    }

    let tenant_id = parse_scope_id(request.tenant_id, "tenant_id")?;
    let organization_id = parse_scope_id(request.organization_id, "organization_id")?;
    let target_hash = messaging_verification_target_hash(request.target, request.channel);
    let code_hash = messaging_verification_code_hash(request.code);
    let now = Utc::now();

    let mut tx = pg
        .begin()
        .await
        .map_err(|error| format!("begin messaging verification transaction failed: {error}"))?;

    let row = sqlx::query(
        "SELECT c.id, c.code_hash, c.attempt_count, c.status, c.verified_at, \
                c.outbound_message_id, COALESCE(p.max_attempts, 5) \
         FROM messaging_verification_challenge c \
         LEFT JOIN messaging_verification_policy p \
           ON p.tenant_id = c.tenant_id AND p.organization_id = c.organization_id \
          AND p.scene_code = c.scene_code AND p.channel = c.channel \
         WHERE c.tenant_id = $1 AND c.organization_id = $2 AND c.scene_code = $3 \
           AND c.channel = $4 AND c.target_hash = $5 \
           AND c.status IN ('pending', 'verified') \
           AND c.expires_at > $6 \
         ORDER BY c.created_at DESC \
         FOR UPDATE OF c \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(request.scene_code)
    .bind(request.channel)
    .bind(&target_hash)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load messaging verification challenge failed: {error}"))?;

    let Some(row) = row else {
        tx.rollback()
            .await
            .map_err(|error| format!("rollback missing messaging challenge failed: {error}"))?;
        return Err("verification code is invalid or expired".to_string());
    };

    let challenge_id: i64 = row.get(0);
    let stored_code_hash: String = row.get(1);
    let attempt_count: i32 = row.get(2);
    let max_attempts = verification_attempt_limit(row.get::<i32, _>(6));
    let challenge_status: String = row.get(3);
    let verified_at: Option<chrono::DateTime<Utc>> = row.get(4);
    let outbound_message_id: Option<i64> = row.get(5);
    let timestamp = now.to_rfc3339();

    // A challenge already marked `verified` by the messaging verify
    // surface (the PC/H5 pre-check) is accepted once by IAM's own
    // register/login/reset endpoints, provided the proof is fresh, and
    // then burned to `expired` so it can never be replayed. Without this
    // bridge the client pre-check would consume the proof the server
    // endpoint then rejects as already spent.
    if challenge_status == "verified" {
        let fresh = verified_at.is_some_and(|verified_at| {
            let age = now.signed_duration_since(verified_at);
            age.num_seconds() >= 0 && age.num_seconds() <= 300
        });
        if !fresh || !secure_compare(&stored_code_hash, &code_hash) {
            tx.rollback()
                .await
                .map_err(|error| format!("rollback stale verified challenge failed: {error}"))?;
            return Err("verification code is invalid or expired".to_string());
        }
        sqlx::query(
            "UPDATE messaging_verification_challenge \
             SET status = 'expired', expired_at = $2::timestamptz, updated_at = $2::timestamptz \
             WHERE id = $1",
        )
        .bind(challenge_id)
        .bind(&timestamp)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("burn verified messaging challenge failed: {error}"))?;
        redact_verification_body(&mut tx, outbound_message_id, &timestamp).await?;
        tx.commit()
            .await
            .map_err(|error| format!("commit verified messaging challenge burn failed: {error}"))?;
        return Ok(());
    }

    if !secure_compare(&stored_code_hash, &code_hash) {
        let next_attempt_count = attempt_count.saturating_add(1);
        let status = if next_attempt_count >= max_attempts {
            "locked"
        } else {
            "pending"
        };
        sqlx::query(
            "UPDATE messaging_verification_challenge \
             SET attempt_count = $2, status = $3, locked_at = CASE WHEN $3 = 'locked' THEN $4::timestamptz ELSE locked_at END, updated_at = $4::timestamptz \
             WHERE id = $1",
        )
        .bind(challenge_id)
        .bind(next_attempt_count)
        .bind(status)
        .bind(&timestamp)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("record messaging verification failure failed: {error}"))?;
        if status == "locked" {
            redact_verification_body(&mut tx, outbound_message_id, &timestamp).await?;
            tracing::warn!(
                target: "sdkwork_iam_messaging_verification",
                tenant_id = %request.tenant_id,
                scene_code = %request.scene_code,
                channel = %request.channel,
                challenge_id,
                attempt_count = next_attempt_count,
                max_attempts,
                "verification challenge locked after reaching the attempt limit"
            );
        }
        tx.commit()
            .await
            .map_err(|error| format!("commit messaging verification failure failed: {error}"))?;
        return Err("verification code is invalid".to_string());
    }

    sqlx::query(
        "UPDATE messaging_verification_challenge \
         SET status = 'verified', verified_at = $2::timestamptz, updated_at = $2::timestamptz \
         WHERE id = $1",
    )
    .bind(challenge_id)
    .bind(&timestamp)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("mark messaging verification challenge verified failed: {error}"))?;
    // IAM consumption is terminal for this proof: scrub the plaintext
    // code from the durable send record (the pending window is over).
    redact_verification_body(&mut tx, outbound_message_id, &timestamp).await?;

    tx.commit()
        .await
        .map_err(|error| format!("commit messaging verification success failed: {error}"))?;
    tracing::info!(
        target: "sdkwork_iam_messaging_verification",
        tenant_id = %request.tenant_id,
        scene_code = %request.scene_code,
        channel = %request.channel,
        challenge_id,
        "verification challenge consumed"
    );

    Ok(())
}

/// Whether a tenant/organization scope can address the messaging tables,
/// whose tenant and organization columns are `BIGINT`. Local test tenants
/// with non-numeric ids keep using the ephemeral fixed-code store instead.
pub fn messaging_verification_scope_numeric(tenant_id: &str, organization_id: &str) -> bool {
    parse_scope_id(tenant_id, "tenant_id").is_ok()
        && parse_scope_id(organization_id, "organization_id").is_ok()
}

/// Whether verification reads/writes should use the messaging challenge
/// store for this deployment: explicitly enabled, or co-deployed against a
/// database that carries the messaging tables while no dev fixed code is
/// in play.
pub async fn messaging_verification_usable(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    fixed_code_allowed: bool,
) -> bool {
    if !messaging_verification_scope_numeric(tenant_id, organization_id) {
        return false;
    }
    messaging_verification_enabled()
        || (!fixed_code_allowed && messaging_verification_tables_available(pg).await)
}

/// Masks a verification target the way the messaging send-record surface
/// does, so an operator can recognise the destination without the full
/// phone number or email address being the only handle in logs.
pub fn mask_messaging_verification_target(target: &str, channel: &str) -> String {
    let trimmed = target.trim();
    if channel == "email" {
        return match trimmed.split_once('@') {
            Some((local, domain)) if !local.is_empty() && !domain.is_empty() => {
                let first = local.chars().next().unwrap_or_default();
                format!("{first}***@{domain}")
            }
            _ => "***".to_owned(),
        };
    }
    let digits: String = trimmed.chars().filter(|ch| ch.is_ascii_digit()).collect();
    if digits.len() >= 7 {
        let head = &digits[..3];
        let tail = &digits[digits.len() - 4..];
        format!("{head}****{tail}")
    } else if digits.is_empty() {
        "***".to_owned()
    } else {
        format!("{}****", &digits[..digits.len().min(2)])
    }
}

/// Renders a verification policy body pattern. The supported tokens are
/// `{{code}}`, `{{ttlMinutes}}` and `{{appName}}` — the same tokens the
/// seeded messaging verification policies use.
pub fn render_messaging_verification_text(pattern: &str, code: &str, ttl_minutes: i64) -> String {
    pattern
        .replace("{{code}}", code)
        .replace("{{ttlMinutes}}", &ttl_minutes.to_string())
        .replace("{{appName}}", "SDKWork")
}

const DEFAULT_SMS_VERIFICATION_BODY_PATTERN: &str =
    "您的验证码为 {{code}}，{{ttlMinutes}} 分钟内有效，请勿告知他人。";
const DEFAULT_EMAIL_VERIFICATION_SUBJECT_PATTERN: &str = "【SDKWork】您的验证码为 {{code}}";
const DEFAULT_EMAIL_VERIFICATION_BODY_PATTERN: &str =
    "<p>您好，</p><p>您的验证码为：</p><p style=\"font-size:28px;font-weight:700;letter-spacing:6px;color:#0369a1\">{{code}}</p><p>验证码 {{ttlMinutes}} 分钟内有效。请勿向任何人透露。</p>";

fn default_verification_ttl_seconds(scene_code: &str, channel: &str) -> i64 {
    match (scene_code, channel) {
        (MESSAGING_VERIFICATION_SCENE_REGISTER, "sms") => 600,
        (_, "email") => 600,
        _ => 300,
    }
}

/// One issued verification challenge plus its durable send record.
#[derive(Clone, Debug)]
pub struct IssuedMessagingVerification {
    /// Challenge uuid (the `codeId` clients track).
    pub challenge_id: String,
    /// `messaging_outbound_message.id` — the send-record id operators open.
    pub outbound_message_id: i64,
    pub expires_at: String,
    /// Terminal delivery state after the dispatch attempt:
    /// `sent` when a provider accepted the message, otherwise `failed`
    /// with the reason recorded on the delivery row.
    pub delivery_status: String,
    pub provider: Option<String>,
}

pub struct MessagingVerificationIssueRequest<'a> {
    pub tenant_id: &'a str,
    pub organization_id: &'a str,
    pub scene_code: &'a str,
    pub channel: &'a str,
    pub target: &'a str,
    pub code: &'a str,
}

/// Whether every messaging table the issue path writes exists.
pub async fn messaging_verification_tables_available(pg: &PgPool) -> bool {
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(1) FROM information_schema.tables \
         WHERE table_schema = 'public' AND table_name IN \
           ('messaging_verification_challenge', 'messaging_verification_policy', \
            'messaging_outbound_message', 'messaging_outbound_delivery')",
    )
    .fetch_one(pg)
    .await
    .unwrap_or(0);
    count >= 4
}

/// Issues a verification code record-first, then dispatches it.
///
/// The write order is the contract operators rely on:
///
/// 1. One transaction inserts the `messaging_outbound_message` send record
///    and its `messaging_outbound_delivery` attempt in the `queued`
///    (sending) state — never marked successful up front — plus the
///    `pending` verification challenge linked to the outbound message.
/// 2. Only after that commit does dispatch resolve the configured
///    provider for the tenant and call it. When no usable provider is
///    configured yet the record stays `queued` (sending) — never marked
///    successful — with the reason merged into the send-record payload
///    (`providerConfigStatus`); a provider attempt that was made and
///    rejected flips the rows to `failed` with `error_code`/
///    `error_message`. Either way the challenge stays `pending`, so the
///    code remains usable and readable from the send record detail
///    (message body and send parameters) by an operator.
pub async fn issue_messaging_verification_challenge(
    pg: &PgPool,
    request: &MessagingVerificationIssueRequest<'_>,
) -> Result<IssuedMessagingVerification, String> {
    if !messaging_verification_tables_available(pg).await {
        return Err("messaging verification store is not available".to_string());
    }
    let tenant_id = parse_scope_id(request.tenant_id, "tenant_id")?;
    let organization_id = parse_scope_id(request.organization_id, "organization_id")?;
    let channel = request.channel.trim().to_ascii_lowercase();
    if !matches!(channel.as_str(), "sms" | "email") {
        return Err(format!("unsupported verification channel `{channel}`"));
    }
    let target = request.target.trim().to_owned();
    if target.is_empty() {
        return Err("verification target is required".to_string());
    }
    if channel == "email" {
        // Reject malformed addresses before they are recorded or used
        // as envelope recipients (header/command injection guard).
        crate::email_delivery::validate_email_address(&target, "verification target")
            .map_err(|error| format!("invalid email target: {error}"))?;
    }
    let code = request.code.trim().to_owned();
    if code.is_empty() {
        return Err("verification code is required".to_string());
    }
    let target_hash = messaging_verification_target_hash(&target, &channel);
    let target_masked = mask_messaging_verification_target(&target, &channel);
    let code_hash = messaging_verification_code_hash(&code);
    let now = Utc::now();
    let now_text = now.to_rfc3339();

    let mut tx = pg.begin().await.map_err(|error| {
        format!("begin messaging verification issue transaction failed: {error}")
    })?;

    // The challenge table carries a composite foreign key to the policy
    // table, so a scene without a policy row cannot issue at all. Seed the
    // default policy for this scene on first use instead of failing the
    // first register/login/reset code request.
    let policy_row = sqlx::query(
        "SELECT ttl_seconds, message_subject, message_body_pattern, enabled \
         FROM messaging_verification_policy \
         WHERE tenant_id = $1 AND organization_id = $2 AND scene_code = $3 AND channel = $4",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(request.scene_code)
    .bind(&channel)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("load messaging verification policy failed: {error}"))?;

    let (ttl_seconds, subject_pattern, body_pattern) = match &policy_row {
        Some(row) => {
            let enabled: bool = row.get(3);
            if !enabled {
                return Err(format!(
                    "verification policy is disabled for scene `{}` channel `{channel}`",
                    request.scene_code
                ));
            }
            (
                i64::from(row.get::<i32, _>(0)).clamp(30, 3600),
                row.get::<Option<String>, _>(1),
                row.get::<String, _>(2),
            )
        }
        None => {
            // Borrow the seeded lowercase-scene policy (login/register/
            // password_reset) when one exists so operator-tuned TTL and
            // copy apply to the uppercase IAM scene names too.
            let seeded = sqlx::query(
                "SELECT ttl_seconds, message_subject, message_body_pattern \
                 FROM messaging_verification_policy \
                 WHERE tenant_id = $1 AND organization_id = $2 \
                   AND scene_code = $3 AND channel = $4 AND enabled = TRUE \
                 ORDER BY id LIMIT 1",
            )
            .bind(tenant_id)
            .bind(organization_id)
            .bind(request.scene_code.to_ascii_lowercase())
            .bind(&channel)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| format!("load seeded verification policy failed: {error}"))?;
            let (ttl, subject, body) = match &seeded {
                Some(row) => (
                    i64::from(row.get::<i32, _>(0)).clamp(30, 3600),
                    row.get::<Option<String>, _>(1),
                    row.get::<String, _>(2),
                ),
                None => {
                    let ttl = default_verification_ttl_seconds(request.scene_code, &channel);
                    let (subject, body) = if channel == "email" {
                        (
                            Some(DEFAULT_EMAIL_VERIFICATION_SUBJECT_PATTERN.to_owned()),
                            DEFAULT_EMAIL_VERIFICATION_BODY_PATTERN.to_owned(),
                        )
                    } else {
                        (None, DEFAULT_SMS_VERIFICATION_BODY_PATTERN.to_owned())
                    };
                    (ttl, subject, body)
                }
            };
            sqlx::query(
                "INSERT INTO messaging_verification_policy \
                 (id, uuid, tenant_id, organization_id, scene_code, channel, ttl_seconds, \
                  max_attempts, message_subject, message_body_pattern, enabled) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 5, $8, $9, TRUE) \
                 ON CONFLICT (tenant_id, organization_id, scene_code, channel) DO NOTHING",
            )
            .bind(next_messaging_row_id())
            .bind(format!("iam-vpolicy-{}", uuid::Uuid::now_v7()))
            .bind(tenant_id)
            .bind(organization_id)
            .bind(request.scene_code)
            .bind(&channel)
            .bind(ttl)
            .bind(&subject)
            .bind(&body)
            .execute(&mut *tx)
            .await
            .map_err(|error| format!("create messaging verification policy failed: {error}"))?;
            (ttl, subject, body)
        }
    };

    let expires_at = now + chrono::Duration::seconds(ttl_seconds);
    let ttl_minutes = ttl_seconds.div_euclid(60) + i64::from(ttl_seconds.rem_euclid(60) > 0);
    let body = render_messaging_verification_text(&body_pattern, &code, ttl_minutes);
    let subject = subject_pattern
        .as_deref()
        .map(|pattern| render_messaging_verification_text(pattern, &code, ttl_minutes));

    // A fresh code supersedes every still-pending code for the same
    // target/scene, so only the most recently sent code can verify.
    // Superseded codes are scrubbed from their send records.
    let superseded = sqlx::query(
        "UPDATE messaging_verification_challenge \
         SET status = 'expired', expired_at = $6::timestamptz, updated_at = $6::timestamptz \
         WHERE tenant_id = $1 AND organization_id = $2 AND scene_code = $3 \
           AND channel = $4 AND target_hash = $5 AND status = 'pending' \
         RETURNING outbound_message_id",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(request.scene_code)
    .bind(&channel)
    .bind(&target_hash)
    .bind(&now_text)
    .fetch_all(&mut *tx)
    .await
    .map_err(|error| format!("expire prior messaging verification challenges failed: {error}"))?;
    for superseded_row in &superseded {
        let superseded_outbound_id: Option<i64> = superseded_row.get(0);
        redact_verification_body(&mut tx, superseded_outbound_id, &now_text).await?;
    }

    let challenge_id = uuid::Uuid::now_v7().to_string();
    let outbound_message_id = next_messaging_row_id();
    let delivery_id = next_messaging_row_id();
    let payload_json = serde_json::json!({
        "scenario": "verification_code",
        "sceneCode": request.scene_code,
        "channel": channel,
        "templateCode": "verification_code",
        "challengeId": challenge_id,
        // Recorded so an operator can redispatch this exact message
        // after fixing provider configuration (admin-only surfaces).
        "target": target,
    });

    sqlx::query(
        "INSERT INTO messaging_outbound_message \
         (id, uuid, tenant_id, organization_id, message_key, channel, target_hash, \
          target_masked, subject, body, payload_json, idempotency_key, payload_hash, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 'queued')",
    )
    .bind(outbound_message_id)
    .bind(format!("iam-vcode-{challenge_id}"))
    .bind(tenant_id)
    .bind(organization_id)
    .bind(format!("out-iam-vcode-{challenge_id}"))
    .bind(&channel)
    .bind(&target_hash)
    .bind(&target_masked)
    .bind(&subject)
    .bind(&body)
    .bind(&payload_json)
    .bind(format!("iam-vcode-{challenge_id}"))
    .bind(sha256_hash(body.as_bytes()))
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("insert messaging verification send record failed: {error}"))?;

    sqlx::query(
        "INSERT INTO messaging_verification_challenge \
         (id, uuid, tenant_id, organization_id, scene_code, channel, target_hash, \
          target_masked, code_hash, status, attempt_count, idempotency_key, expires_at, \
          outbound_message_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'pending', 0, $10, $11::timestamptz, $12)",
    )
    .bind(next_messaging_row_id())
    .bind(&challenge_id)
    .bind(tenant_id)
    .bind(organization_id)
    .bind(request.scene_code)
    .bind(&channel)
    .bind(&target_hash)
    .bind(&target_masked)
    .bind(&code_hash)
    .bind(format!("iam-vcode-ch-{challenge_id}"))
    .bind(expires_at.to_rfc3339())
    .bind(outbound_message_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("insert messaging verification challenge failed: {error}"))?;

    sqlx::query(
        "INSERT INTO messaging_outbound_delivery \
         (id, uuid, tenant_id, organization_id, outbound_message_id, channel, status) \
         VALUES ($1, $2, $3, $4, $5, $6, 'queued')",
    )
    .bind(delivery_id)
    .bind(format!("iam-vdelivery-{challenge_id}"))
    .bind(tenant_id)
    .bind(organization_id)
    .bind(outbound_message_id)
    .bind(&channel)
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("insert messaging verification delivery attempt failed: {error}"))?;

    tx.commit()
        .await
        .map_err(|error| format!("commit messaging verification issue failed: {error}"))?;

    let outcome = dispatch_messaging_verification(
        pg,
        &VerificationDispatchContext {
            tenant_id,
            organization_id,
            channel: &channel,
            target: &target,
            body: &body,
            challenge_id: &challenge_id,
            subject: subject.as_deref(),
        },
    )
    .await;

    let finished_at = Utc::now().to_rfc3339();
    let delivery_status = outcome.status.clone();
    sqlx::query(
        "UPDATE messaging_outbound_delivery \
         SET provider = $2, provider_message_id = $3, status = $4, error_code = $5, \
             error_message = $6, \
             sent_at = CASE WHEN $4 = 'sent' THEN $7::timestamptz ELSE sent_at END, \
             failed_at = CASE WHEN $4 = 'failed' THEN $7::timestamptz ELSE failed_at END, \
             updated_at = $7::timestamptz \
         WHERE id = $1",
    )
    .bind(delivery_id)
    .bind(outcome.provider.as_deref())
    .bind(outcome.provider_message_id.as_deref())
    .bind(&delivery_status)
    .bind(outcome.error_code.as_deref())
    .bind(outcome.error_message.as_deref())
    .bind(&finished_at)
    .execute(pg)
    .await
    .map_err(|error| format!("record messaging verification dispatch outcome failed: {error}"))?;

    let mut payload_update = serde_json::Map::new();
    if let Some(provider) = &outcome.provider {
        payload_update.insert(
            "provider".to_string(),
            serde_json::Value::String(provider.clone()),
        );
    }
    if delivery_status == "queued" {
        payload_update.insert(
            "providerConfigStatus".to_string(),
            serde_json::Value::String(
                outcome
                    .error_code
                    .clone()
                    .unwrap_or_else(|| "provider_not_configured".to_owned()),
            ),
        );
        if let Some(message) = &outcome.error_message {
            payload_update.insert(
                "dispatchError".to_string(),
                serde_json::Value::String(message.clone()),
            );
        }
    }
    sqlx::query(
        "UPDATE messaging_outbound_message \
         SET status = $2, payload_json = payload_json || $3::jsonb, updated_at = $4::timestamptz \
         WHERE id = $1",
    )
    .bind(outbound_message_id)
    .bind(&delivery_status)
    .bind(serde_json::Value::Object(payload_update).to_string())
    .bind(&finished_at)
    .execute(pg)
    .await
    .map_err(|error| format!("record messaging verification send outcome failed: {error}"))?;

    tracing::info!(
        target: "sdkwork_iam_messaging_verification",
        tenant_id = %request.tenant_id,
        scene_code = %request.scene_code,
        channel = %channel,
        challenge_id,
        delivery_status = %delivery_status,
        provider = ?outcome.provider,
        "verification challenge issued"
    );
    Ok(IssuedMessagingVerification {
        challenge_id,
        outbound_message_id,
        expires_at: expires_at.to_rfc3339(),
        delivery_status,
        provider: outcome.provider,
    })
}

struct VerificationDispatchOutcome {
    status: String,
    provider: Option<String>,
    provider_message_id: Option<String>,
    error_code: Option<String>,
    error_message: Option<String>,
}

impl VerificationDispatchOutcome {
    fn failed(provider: Option<String>, error_code: &str, error_message: String) -> Self {
        Self {
            status: "failed".to_owned(),
            provider,
            provider_message_id: None,
            error_code: Some(error_code.to_owned()),
            error_message: Some(truncate_text(&error_message, 512)),
        }
    }

    /// The record stays in the `queued` (sending) state: no usable
    /// provider is configured yet, so no dispatch was attempted. The
    /// reason is carried on the outcome and merged into the send
    /// record payload (`providerConfigStatus`) for the operator.
    fn pending(provider: Option<String>, error_code: &str, error_message: String) -> Self {
        Self {
            status: "queued".to_owned(),
            provider,
            provider_message_id: None,
            error_code: Some(error_code.to_owned()),
            error_message: Some(truncate_text(&error_message, 512)),
        }
    }
}

struct ResolvedVerificationProvider {
    provider: String,
    config: serde_json::Value,
    sign_name: Option<String>,
    secret_ciphertext: Option<String>,
    secret_key_id: Option<String>,
    from_address: Option<String>,
    from_name: Option<String>,
}

impl ResolvedVerificationProvider {
    fn config_str(&self, keys: &[&str]) -> Option<String> {
        keys.iter()
            .find_map(|key| self.config.get(*key))
            .and_then(|value| match value {
                serde_json::Value::String(text) => Some(text.trim().to_owned()),
                serde_json::Value::Number(number) => Some(number.to_string()),
                _ => None,
            })
            .filter(|value| !value.is_empty())
    }

    /// Decodes the stored channel secret with the same codec contract
    /// `sdkwork-messaging` writes with (see
    /// `decode_messaging_channel_secret`).
    fn decoded_secret(&self) -> Option<String> {
        let key_id = self.secret_key_id.as_deref()?;
        let ciphertext = self.secret_ciphertext.as_deref()?;
        decode_messaging_channel_secret(key_id, ciphertext).ok()
    }
}

/// Decodes a `messaging_sms_account.secret_ciphertext` value. The
/// ciphertext is produced by sdkwork-messaging's AES-256-GCM codec
/// (`AesGcmMessagingSecretCodec`): the key is derived from
/// `SDKWORK_MESSAGING_SECRET_ENCRYPTION_KEY` with the same salt/info,
/// falling back to the documented local development key outside
/// production. IAM only decodes when co-deployed against the shared
/// messaging database and the environment carries the same master
/// secret; any failure reads as "no usable credential".
fn decode_messaging_channel_secret(key_id: &str, ciphertext: &str) -> Result<String, String> {
    const KEY_ID_DEV: &str = "dev-local";
    const DEFAULT_KEY_SALT: &[u8] = b"sdkwork-messaging-channel-secret";
    const DEFAULT_KEY_INFO: &[u8] = b"sdkwork-messaging:channel-secret:v1";

    let (expected_key_id, master_secret): (String, Vec<u8>) =
        match std::env::var("SDKWORK_MESSAGING_SECRET_ENCRYPTION_KEY") {
            Ok(master) if !master.trim().is_empty() => (
                format!("key-{}", sha256_hash(master.trim().as_bytes())),
                master.trim().as_bytes().to_vec(),
            ),
            _ if std::env::var("SDKWORK_MESSAGING_ENVIRONMENT")
                .map(|value| value.trim().eq_ignore_ascii_case("production"))
                .unwrap_or(false) =>
            {
                return Err(
                    "SDKWORK_MESSAGING_SECRET_ENCRYPTION_KEY must be set to read channel secrets"
                        .to_owned(),
                );
            }
            _ => (
                KEY_ID_DEV.to_owned(),
                b"sdkwork-messaging-dev-master-secret-do-not-use-in-prod".to_vec(),
            ),
        };
    if key_id != expected_key_id {
        return Err(format!(
            "channel secret was encrypted with key `{key_id}` which is not active"
        ));
    }
    let key = derive_aes_256_key(&master_secret, DEFAULT_KEY_SALT, DEFAULT_KEY_INFO);
    let plaintext = aes_gcm_decrypt(&key, ciphertext)?;
    String::from_utf8(plaintext).map_err(|error| format!("channel secret is not UTF-8: {error}"))
}

/// Extracts the six-digit verification code from a rendered message
/// body. Verification bodies carry exactly one such code (the
/// `{{code}}` substitution), which cloud SMS template parameters need.
pub fn extract_verification_code_from_body(body: &str) -> Option<String> {
    let mut run = String::new();
    for ch in body.chars() {
        if ch.is_ascii_digit() {
            run.push(ch);
            if run.len() == 6 {
                return Some(run);
            }
        } else {
            run.clear();
        }
    }
    None
}

/// Percent-encodes per the Aliyun RPC signature rules (RFC 3986
/// unreserved characters only; space is `%20`, never `+`).
pub fn aliyun_percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Builds the sorted, signed form parameters of an Aliyun Dysmsapi
/// `SendSms` RPC call. `timestamp` is RFC3339 UTC
/// (`2026-01-01T00:00:00Z`); `nonce` should be unique per call.
#[allow(clippy::too_many_arguments)] // one parameter per signed RPC field
pub fn aliyun_sms_signed_params(
    access_key_id: &str,
    access_key_secret: &str,
    region_id: &str,
    phone_number: &str,
    sign_name: &str,
    template_code: &str,
    template_param_json: &str,
    nonce: &str,
    timestamp: &str,
) -> Vec<(String, String)> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use hmac::{Hmac, Mac};
    type HmacSha1 = Hmac<sha1::Sha1>;

    let mut params: Vec<(String, String)> = vec![
        ("AccessKeyId".into(), access_key_id.into()),
        ("Action".into(), "SendSms".into()),
        ("Format".into(), "JSON".into()),
        ("PhoneNumbers".into(), phone_number.into()),
        ("RegionId".into(), region_id.into()),
        ("SignName".into(), sign_name.into()),
        ("SignatureMethod".into(), "HMAC-SHA1".into()),
        ("SignatureNonce".into(), nonce.into()),
        ("SignatureVersion".into(), "1.0".into()),
        ("TemplateCode".into(), template_code.into()),
        ("TemplateParam".into(), template_param_json.into()),
        ("Timestamp".into(), timestamp.into()),
        ("Version".into(), "2017-05-25".into()),
    ];
    params.sort_by(|left, right| left.0.cmp(&right.0));
    let canonical = params
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                aliyun_percent_encode(key),
                aliyun_percent_encode(value)
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    let string_to_sign = format!("POST&%2F&{}", aliyun_percent_encode(&canonical));
    let mut mac = HmacSha1::new_from_slice(format!("{access_key_secret}&").as_bytes())
        .expect("hmac-sha1 accepts any key length");
    mac.update(string_to_sign.as_bytes());
    let signature = STANDARD.encode(mac.finalize().into_bytes());
    params.push(("Signature".into(), signature));
    params
}

/// Builds the TC3-HMAC-SHA256 headers for a Tencent Cloud SMS
/// `SendSms` call over `payload_json`. `timestamp` is epoch seconds.
pub fn tencent_sms_headers(
    secret_id: &str,
    secret_key: &str,
    region: &str,
    host: &str,
    payload_json: &str,
    timestamp: i64,
) -> Vec<(String, String)> {
    let date = chrono::DateTime::from_timestamp(timestamp, 0)
        .map(|moment| moment.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let service = "sms";
    let canonical_headers =
        format!("content-type:application/json; charset=utf-8\nhost:{host}\nx-tc-action:sendsms\n");
    let signed_headers = "content-type;host;x-tc-action";
    let hashed_payload = sha256_hash(payload_json.as_bytes());
    let canonical_request =
        format!("POST\n/\n\n{canonical_headers}\n{signed_headers}\n{hashed_payload}");
    let scope = format!("{date}/{service}/tc3_request");
    let string_to_sign = format!(
        "TC3-HMAC-SHA256\n{timestamp}\n{scope}\n{}",
        sha256_hash(canonical_request.as_bytes())
    );
    let hmac_hex = |key: &[u8], message: &str| -> Vec<u8> {
        use hmac::{Hmac, Mac};
        type HmacSha256 = Hmac<sha2::Sha256>;
        let mut mac = HmacSha256::new_from_slice(key).expect("hmac-sha256 accepts any key length");
        mac.update(message.as_bytes());
        mac.finalize().into_bytes().to_vec()
    };
    let k_date = hmac_hex(format!("TC3{secret_key}").as_bytes(), &date);
    let k_service = hmac_hex(&k_date, service);
    let k_signing = hmac_hex(&k_service, "tc3_request");
    let signature = {
        use hmac::{Hmac, Mac};
        type HmacSha256 = Hmac<sha2::Sha256>;
        let mut mac =
            HmacSha256::new_from_slice(&k_signing).expect("hmac-sha256 accepts any key length");
        mac.update(string_to_sign.as_bytes());
        mac.finalize()
            .into_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    vec![
        (
            "Authorization".into(),
            format!(
                "TC3-HMAC-SHA256 Credential={secret_id}/{scope}, SignedHeaders={signed_headers}, Signature={signature}"
            ),
        ),
        ("Content-Type".into(), "application/json; charset=utf-8".into()),
        ("Host".into(), host.into()),
        ("X-TC-Action".into(), "SendSms".into()),
        ("X-TC-Timestamp".into(), timestamp.to_string()),
        ("X-TC-Version".into(), "2021-01-11".into()),
        ("X-TC-Region".into(), region.into()),
    ]
}

/// Builds the form/JSON body a `generic_http` SMS endpoint receives. The
/// endpoint contract is deliberately minimal and documented on the
/// provider account: `target`/`phone`, rendered `content`, plus routing
/// metadata (`signName`, `templateCode`, provider template id when the
/// template binding resolved one, and the challenge id for correlation).
pub fn generic_http_sms_payload(
    target: &str,
    body: &str,
    sign_name: Option<&str>,
    provider_template_id: Option<&str>,
    challenge_id: &str,
) -> serde_json::Value {
    serde_json::json!({
        "target": target,
        "phone": target,
        "content": body,
        "body": body,
        "signName": sign_name,
        "templateCode": "verification_code",
        "providerTemplateId": provider_template_id,
        "challengeId": challenge_id,
    })
}

struct VerificationDispatchContext<'a> {
    tenant_id: i64,
    organization_id: i64,
    channel: &'a str,
    target: &'a str,
    body: &'a str,
    challenge_id: &'a str,
    subject: Option<&'a str>,
}

async fn dispatch_messaging_verification(
    pg: &PgPool,
    context: &VerificationDispatchContext<'_>,
) -> VerificationDispatchOutcome {
    let channel = context.channel;
    let resolved = if channel == "sms" {
        resolve_sms_verification_provider(pg, context.tenant_id, context.organization_id).await
    } else {
        resolve_email_verification_provider(pg, context.tenant_id, context.organization_id).await
    };
    let Some(resolved) = resolved else {
        return VerificationDispatchOutcome::pending(
            None,
            "provider_not_configured",
            format!(
                "no enabled {channel} provider account is configured for this tenant; \
                 the record stays queued (sending) and the verification code is \
                 recorded in the send record detail"
            ),
        );
    };
    let provider_name = resolved.provider.clone();

    if channel != "sms" {
        return dispatch_email_verification(context, resolved).await;
    }

    match provider_name.as_str() {
        "generic_http" => dispatch_generic_http_sms(context, resolved).await,
        "aliyun" => dispatch_aliyun_sms(pg, context, resolved).await,
        "tencent" => dispatch_tencent_sms(pg, context, resolved).await,
        _ => VerificationDispatchOutcome::pending(
            Some(provider_name.clone()),
            "provider_dispatch_not_supported",
            format!(
                "SMS provider `{provider_name}` dispatch is not wired yet; \
                 the record stays queued (sending) and the code remains readable \
                 in the send record detail"
            ),
        ),
    }
}

async fn dispatch_email_verification(
    context: &VerificationDispatchContext<'_>,
    resolved: ResolvedVerificationProvider,
) -> VerificationDispatchOutcome {
    let provider_name = resolved.provider.clone();
    let pending = |error_code: &str, message: String| {
        VerificationDispatchOutcome::pending(Some(provider_name.clone()), error_code, message)
    };
    let subject_line = context.subject.unwrap_or("Your verification code");
    let from_address = resolved
        .from_address
        .clone()
        .or_else(|| resolved.config_str(&["fromAddress", "from_address", "username", "user"]));
    let Some(from_address) = from_address else {
        return pending(
            "provider_not_configured",
            "email provider account has no sender address configured; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };

    let transport = resolved
        .config_str(&["transport"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    let http_providers = ["sendgrid", "resend", "mailgun", "postmark"];
    if transport == "http_api" || http_providers.contains(&provider_name.as_str()) {
        if !http_providers.contains(&provider_name.as_str()) {
            return pending(
                "provider_dispatch_not_supported",
                format!(
                    "email provider `{provider_name}` HTTP API dispatch is not wired yet; \
                     the record stays queued (sending)"
                ),
            );
        }
        let secret = resolved.decoded_secret();
        if secret.is_none() {
            return pending(
                "provider_not_configured",
                format!(
                    "{provider_name} email provider account has no readable secret configured; \
                     the record stays queued (sending)"
                ),
            );
        }
        return match crate::email_delivery::send_email_http_api(
            &provider_name,
            &resolved.config,
            secret.as_deref(),
            &from_address,
            resolved.from_name.as_deref(),
            context.target,
            subject_line,
            context.body,
        )
        .await
        {
            Ok(provider_message_id) => VerificationDispatchOutcome {
                status: "sent".to_owned(),
                provider: Some(provider_name),
                provider_message_id,
                error_code: None,
                error_message: None,
            },
            Err(error) if error.starts_with("not_configured:") => pending(
                "provider_not_configured",
                format!(
                    "{}; the record stays queued (sending)",
                    error.trim_start_matches("not_configured: ")
                ),
            ),
            Err(error) => VerificationDispatchOutcome::failed(
                Some(provider_name),
                "provider_request_failed",
                error,
            ),
        };
    }

    // SMTP-family providers (the seeded catalog default): enterprise
    // mailboxes and cloud direct-mail products share this transport.
    let Some(host) = resolved.config_str(&["host", "smtpHost", "smtp_host"]) else {
        return pending(
            "provider_not_configured",
            "SMTP email provider account has no host configured; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };
    let encryption = crate::email_delivery::SmtpEncryption::from_config(
        resolved.config_str(&["encryption"]).as_deref(),
    );
    let port = resolved
        .config_str(&["port", "smtpPort", "smtp_port"])
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or_else(|| encryption.default_port());
    let secret = resolved.decoded_secret();
    let configured_username = resolved.config_str(&["username", "user", "account"]);
    if configured_username.is_some() && secret.is_none() {
        return pending(
            "provider_not_configured",
            "SMTP email provider account has a username but no readable secret; \
             the record stays queued (sending)"
                .to_owned(),
        );
    }
    let username = configured_username.or_else(|| secret.as_ref().map(|_| from_address.clone()));
    let smtp_config = crate::email_delivery::SmtpDeliveryConfig {
        host,
        port,
        encryption,
        username,
        secret,
    };
    match crate::email_delivery::send_email_smtp(
        smtp_config,
        &from_address,
        resolved.from_name.as_deref(),
        context.target,
        subject_line,
        context.body,
    )
    .await
    {
        Ok(provider_message_id) => VerificationDispatchOutcome {
            status: "sent".to_owned(),
            provider: Some(provider_name),
            provider_message_id,
            error_code: None,
            error_message: None,
        },
        Err(error) => {
            VerificationDispatchOutcome::failed(Some(provider_name), "provider_smtp_error", error)
        }
    }
}

async fn dispatch_generic_http_sms(
    context: &VerificationDispatchContext<'_>,
    resolved: ResolvedVerificationProvider,
) -> VerificationDispatchOutcome {
    let target = context.target;
    let body = context.body;
    let challenge_id = context.challenge_id;
    let provider_name = resolved.provider.clone();

    let endpoint = resolved.config_str(&["endpoint", "url", "apiBaseUrl", "api_base_url"]);
    let Some(endpoint) = endpoint else {
        return VerificationDispatchOutcome::pending(
            Some(provider_name),
            "provider_not_configured",
            "generic_http SMS provider account has no endpoint configured; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };

    let payload = generic_http_sms_payload(
        target,
        body,
        resolved.sign_name.as_deref(),
        None,
        challenge_id,
    );
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return VerificationDispatchOutcome::failed(
                Some(provider_name),
                "provider_request_failed",
                format!("failed to build SMS provider HTTP client: {error}"),
            );
        }
    };
    let mut request = client.post(endpoint.clone()).json(&payload);
    let config_token = resolved.config_str(&["token", "apiKey", "api_key"]);
    if let Some(token) = resolved
        .decoded_secret()
        .filter(|value| !value.trim().is_empty())
        .or(config_token)
    {
        request = request.bearer_auth(token);
    }
    match request.send().await {
        Ok(response) => {
            let status = response.status();
            if status.is_success() {
                let provider_message_id = response
                    .json::<serde_json::Value>()
                    .await
                    .ok()
                    .and_then(|value| {
                        ["id", "messageId", "requestId", "bizId", "code"]
                            .iter()
                            .find_map(|key| value.get(*key))
                            .map(|item| match item {
                                serde_json::Value::String(text) => text.clone(),
                                serde_json::Value::Number(number) => number.to_string(),
                                _ => String::new(),
                            })
                            .filter(|text| !text.is_empty())
                    })
                    .map(|text| truncate_text(&text, 256));
                VerificationDispatchOutcome {
                    status: "sent".to_owned(),
                    provider: Some(provider_name),
                    provider_message_id,
                    error_code: None,
                    error_message: None,
                }
            } else {
                let detail = response.text().await.unwrap_or_default();
                VerificationDispatchOutcome::failed(
                    Some(provider_name),
                    &format!("provider_http_{}", status.as_u16()),
                    format!("generic_http SMS provider responded {status}: {detail}"),
                )
            }
        }
        Err(error) => VerificationDispatchOutcome::failed(
            Some(provider_name),
            "provider_request_failed",
            format!("generic_http SMS provider request to {endpoint} failed: {error}"),
        ),
    }
}

async fn dispatch_aliyun_sms(
    pg: &PgPool,
    context: &VerificationDispatchContext<'_>,
    resolved: ResolvedVerificationProvider,
) -> VerificationDispatchOutcome {
    let provider_name = resolved.provider.clone();
    let pending_not_configured = |message: String| {
        VerificationDispatchOutcome::pending(
            Some(provider_name.clone()),
            "provider_not_configured",
            message,
        )
    };
    let Some(access_key_id) = resolved.config_str(&["accessKeyId", "access_key_id"]) else {
        return pending_not_configured(
            "aliyun SMS provider account has no accessKeyId configured; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };
    let Some(access_key_secret) = resolved.decoded_secret() else {
        return pending_not_configured(
            "aliyun SMS provider account has no readable access-key secret; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };
    let Some(sign_name) = resolved.sign_name.clone() else {
        return pending_not_configured(
            "aliyun SMS provider account has no enabled signature configured; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };
    let Some(template_code) = resolve_verification_provider_template_id(
        pg,
        context.tenant_id,
        context.organization_id,
        "aliyun",
    )
    .await
    else {
        return VerificationDispatchOutcome::failed(
            Some(provider_name),
            "provider_template_not_configured",
            "no synced verification_code template binding exists for provider `aliyun`".to_owned(),
        );
    };
    let Some(code) = extract_verification_code_from_body(context.body) else {
        return VerificationDispatchOutcome::failed(
            Some(provider_name),
            "verification_code_missing_in_body",
            "rendered verification body carries no six-digit code".to_owned(),
        );
    };
    let region_id = resolved
        .config_str(&["region", "regionId", "region_id"])
        .unwrap_or_else(|| "cn-hangzhou".to_owned());
    let endpoint = resolved
        .config_str(&["endpoint", "url"])
        .unwrap_or_else(|| "https://dysmsapi.aliyuncs.com".to_owned());
    let phone_number = context.target.trim().trim_start_matches('+').to_owned();
    let template_param = serde_json::json!({ "code": code }).to_string();
    let timestamp = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let params = aliyun_sms_signed_params(
        &access_key_id,
        &access_key_secret,
        &region_id,
        &phone_number,
        &sign_name,
        &template_code,
        &template_param,
        &uuid::Uuid::now_v7().to_string(),
        &timestamp,
    );
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return VerificationDispatchOutcome::failed(
                Some(provider_name),
                "provider_request_failed",
                format!("failed to build SMS provider HTTP client: {error}"),
            );
        }
    };
    match client.post(&endpoint).form(&params).send().await {
        Ok(response) => {
            let http_status = response.status();
            let body: serde_json::Value = response.json().await.unwrap_or_default();
            let provider_code = body
                .get("Code")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            if http_status.is_success() && provider_code == "OK" {
                VerificationDispatchOutcome {
                    status: "sent".to_owned(),
                    provider: Some(provider_name),
                    provider_message_id: body
                        .get("BizId")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned),
                    error_code: None,
                    error_message: None,
                }
            } else {
                let message = body
                    .get("Message")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("no provider message");
                let error_code = if provider_code.is_empty() {
                    format!("provider_http_{}", http_status.as_u16())
                } else {
                    provider_code.to_owned()
                };
                VerificationDispatchOutcome::failed(
                    Some(provider_name),
                    &error_code,
                    format!("aliyun SMS provider responded {http_status}: {message}"),
                )
            }
        }
        Err(error) => VerificationDispatchOutcome::failed(
            Some(provider_name),
            "provider_request_failed",
            format!("aliyun SMS provider request to {endpoint} failed: {error}"),
        ),
    }
}

async fn dispatch_tencent_sms(
    pg: &PgPool,
    context: &VerificationDispatchContext<'_>,
    resolved: ResolvedVerificationProvider,
) -> VerificationDispatchOutcome {
    let provider_name = resolved.provider.clone();
    let pending_not_configured = |message: String| {
        VerificationDispatchOutcome::pending(
            Some(provider_name.clone()),
            "provider_not_configured",
            message,
        )
    };
    let Some(secret_id) = resolved.config_str(&["secretId", "secret_id"]) else {
        return pending_not_configured(
            "tencent SMS provider account has no secretId configured; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };
    let Some(app_id) = resolved.config_str(&["appId", "sdkAppId", "sdk_app_id", "app_id"]) else {
        return pending_not_configured(
            "tencent SMS provider account has no appId (SdkAppId) configured; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };
    let Some(secret_key) = resolved.decoded_secret() else {
        return pending_not_configured(
            "tencent SMS provider account has no readable secret key; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };
    let Some(sign_name) = resolved.sign_name.clone() else {
        return pending_not_configured(
            "tencent SMS provider account has no enabled signature configured; \
             the record stays queued (sending)"
                .to_owned(),
        );
    };
    let Some(template_id) = resolve_verification_provider_template_id(
        pg,
        context.tenant_id,
        context.organization_id,
        "tencent",
    )
    .await
    else {
        return VerificationDispatchOutcome::failed(
            Some(provider_name),
            "provider_template_not_configured",
            "no synced verification_code template binding exists for provider `tencent`".to_owned(),
        );
    };
    let Some(code) = extract_verification_code_from_body(context.body) else {
        return VerificationDispatchOutcome::failed(
            Some(provider_name),
            "verification_code_missing_in_body",
            "rendered verification body carries no six-digit code".to_owned(),
        );
    };
    let region = resolved
        .config_str(&["region", "regionId", "region_id"])
        .unwrap_or_else(|| "ap-guangzhou".to_owned());
    let endpoint = resolved
        .config_str(&["endpoint", "url"])
        .unwrap_or_else(|| "https://sms.tencentcloudapi.com".to_owned());
    let host = endpoint
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("sms.tencentcloudapi.com")
        .to_owned();
    let phone_number = tencent_sms_phone_number(context.target);
    let payload = serde_json::json!({
        "PhoneNumberSet": [phone_number],
        "SdkAppId": app_id,
        "SignName": sign_name,
        "TemplateId": template_id,
        "TemplateParamSet": [code],
    })
    .to_string();
    let timestamp = Utc::now().timestamp();
    let headers = tencent_sms_headers(&secret_id, &secret_key, &region, &host, &payload, timestamp);
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return VerificationDispatchOutcome::failed(
                Some(provider_name),
                "provider_request_failed",
                format!("failed to build SMS provider HTTP client: {error}"),
            );
        }
    };
    let mut request = client.post(&endpoint).body(payload);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    match request.send().await {
        Ok(response) => {
            let http_status = response.status();
            let body: serde_json::Value = response.json().await.unwrap_or_default();
            let inner = body.get("Response").cloned().unwrap_or_default();
            let first_status = inner
                .get("SendStatus")
                .and_then(serde_json::Value::as_array)
                .and_then(|items| items.first())
                .cloned()
                .unwrap_or_default();
            let code_value = first_status
                .get("Code")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            if http_status.is_success() && code_value == "Ok" {
                VerificationDispatchOutcome {
                    status: "sent".to_owned(),
                    provider: Some(provider_name),
                    provider_message_id: first_status
                        .get("SerialNo")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned),
                    error_code: None,
                    error_message: None,
                }
            } else {
                let (error_code, error_message) = match inner.get("Error") {
                    Some(error) => (
                        error
                            .get("Code")
                            .and_then(serde_json::Value::as_str)
                            .filter(|value| !value.is_empty())
                            .map(str::to_owned),
                        error
                            .get("Message")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("no provider message")
                            .to_owned(),
                    ),
                    None => (
                        None,
                        first_status
                            .get("Message")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("no provider message")
                            .to_owned(),
                    ),
                };
                VerificationDispatchOutcome::failed(
                    Some(provider_name),
                    error_code.as_deref().unwrap_or("provider_error"),
                    format!("tencent SMS provider responded {http_status}: {error_message}"),
                )
            }
        }
        Err(error) => VerificationDispatchOutcome::failed(
            Some(provider_name),
            "provider_request_failed",
            format!("tencent SMS provider request to {endpoint} failed: {error}"),
        ),
    }
}

/// Normalizes a mainland 11-digit number to Tencent's `+86` form and
/// guarantees a leading `+` for international numbers.
fn tencent_sms_phone_number(target: &str) -> String {
    let trimmed = target.trim();
    if let Some(rest) = trimmed.strip_prefix('+') {
        format!("+{rest}")
    } else if trimmed.len() == 11 && trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        format!("+86{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

/// Reads one verification routing-chain step id from a stored
/// `chain_json` value (bare string ids or `{id, enabled}` objects).
fn verification_chain_step_ids(chain_json: &serde_json::Value) -> Vec<i64> {
    chain_json
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| match item {
                    serde_json::Value::String(raw) => raw.trim().parse::<i64>().ok(),
                    serde_json::Value::Object(map) => {
                        let enabled = map
                            .get("enabled")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(true);
                        if !enabled {
                            return None;
                        }
                        map.get("id").and_then(|value| match value {
                            serde_json::Value::String(raw) => raw.trim().parse::<i64>().ok(),
                            serde_json::Value::Number(number) => number.as_i64(),
                            _ => None,
                        })
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

async fn resolve_sms_verification_provider(
    pg: &PgPool,
    tenant_id: i64,
    organization_id: i64,
) -> Option<ResolvedVerificationProvider> {
    // Candidate accounts in priority order: every enabled step of the
    // verification_code rule, then the default rule, then any enabled
    // account. A disabled/deleted step must not shadow healthy fallbacks.
    let mut candidate_ids: Vec<i64> = Vec::new();
    let rules = sqlx::query(
        "SELECT chain_json FROM messaging_sms_send_rule \
         WHERE tenant_id = $1 AND organization_id = $2 AND enabled = TRUE \
           AND scenario IN ('verification_code', 'default') \
         ORDER BY CASE scenario WHEN 'verification_code' THEN 0 ELSE 1 END, id LIMIT 2",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_all(pg)
    .await
    .ok()?;
    for row in &rules {
        let chain: serde_json::Value = row.get(0);
        candidate_ids.extend(verification_chain_step_ids(&chain));
    }
    if candidate_ids.is_empty() {
        let fallback = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM messaging_sms_account \
             WHERE tenant_id = $1 AND organization_id = $2 AND enabled = TRUE \
               AND deleted_at IS NULL \
             ORDER BY id LIMIT 1",
        )
        .bind(tenant_id)
        .bind(organization_id)
        .fetch_optional(pg)
        .await
        .ok()
        .flatten();
        if let Some(id) = fallback {
            candidate_ids.push(id);
        }
    }

    let mut chosen: Option<(i64, sqlx::postgres::PgRow)> = None;
    for candidate_id in candidate_ids {
        let row = sqlx::query(
            "SELECT provider, config_json, secret_ciphertext, secret_key_id \
             FROM messaging_sms_account \
             WHERE id = $1 AND tenant_id = $2 AND organization_id = $3 \
               AND enabled = TRUE AND deleted_at IS NULL",
        )
        .bind(candidate_id)
        .bind(tenant_id)
        .bind(organization_id)
        .fetch_optional(pg)
        .await
        .ok()
        .flatten();
        if let Some(row) = row {
            chosen = Some((candidate_id, row));
            break;
        }
    }
    let (account_id, row) = chosen?;
    let sign_name = sqlx::query_scalar::<_, String>(
        "SELECT sign_name FROM messaging_sms_signature \
         WHERE account_id = $1 AND tenant_id = $2 AND organization_id = $3 \
           AND enabled = TRUE \
         ORDER BY id LIMIT 1",
    )
    .bind(account_id)
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
    .ok()
    .flatten();
    Some(ResolvedVerificationProvider {
        provider: row.get(0),
        config: row.get(1),
        sign_name,
        secret_ciphertext: row.get(2),
        secret_key_id: row.get(3),
        from_address: None,
        from_name: None,
    })
}

async fn resolve_email_verification_provider(
    pg: &PgPool,
    tenant_id: i64,
    organization_id: i64,
) -> Option<ResolvedVerificationProvider> {
    // Rule-chain first: the `verification_code` (then `default`) send
    // rule names sender identities in priority order.
    let rules = sqlx::query(
        "SELECT chain_json FROM messaging_email_send_rule \
         WHERE tenant_id = $1 AND organization_id = $2 AND enabled = TRUE \
           AND scenario IN ('verification_code', 'default') \
         ORDER BY CASE scenario WHEN 'verification_code' THEN 0 ELSE 1 END, id LIMIT 2",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_all(pg)
    .await
    .ok()?;
    for rule in &rules {
        let chain: serde_json::Value = rule.get(0);
        for sender_id in verification_chain_step_ids(&chain) {
            if let Some(resolved) =
                email_provider_for_sender(pg, tenant_id, organization_id, sender_id).await
            {
                return Some(resolved);
            }
        }
    }

    // Fallback: the first enabled sender identity, then the first
    // enabled account (its configured username acts as the sender).
    let sender_id = sqlx::query_scalar::<_, i64>(
        "SELECT s.id FROM messaging_email_sender s \
         JOIN messaging_email_account a ON a.id = s.account_id \
         WHERE s.tenant_id = $1 AND s.organization_id = $2 \
           AND s.enabled = TRUE AND s.deleted_at IS NULL \
           AND a.enabled = TRUE AND a.deleted_at IS NULL \
         ORDER BY s.id LIMIT 1",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
    .ok()
    .flatten();
    if let Some(sender_id) = sender_id {
        if let Some(resolved) =
            email_provider_for_sender(pg, tenant_id, organization_id, sender_id).await
        {
            return Some(resolved);
        }
    }

    let row = sqlx::query(
        "SELECT provider, config_json, secret_ciphertext, secret_key_id \
         FROM messaging_email_account \
         WHERE tenant_id = $1 AND organization_id = $2 AND enabled = TRUE \
           AND deleted_at IS NULL \
         ORDER BY id LIMIT 1",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
    .ok()??;
    let config: serde_json::Value = row.get(1);
    let from_address = config
        .get("username")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    Some(ResolvedVerificationProvider {
        provider: row.get(0),
        config,
        sign_name: None,
        secret_ciphertext: row.get(2),
        secret_key_id: row.get(3),
        from_address,
        from_name: None,
    })
}

async fn email_provider_for_sender(
    pg: &PgPool,
    tenant_id: i64,
    organization_id: i64,
    sender_id: i64,
) -> Option<ResolvedVerificationProvider> {
    let row = sqlx::query(
        "SELECT a.provider, a.config_json, a.secret_ciphertext, a.secret_key_id, \
                s.from_address, s.from_name \
         FROM messaging_email_sender s \
         JOIN messaging_email_account a ON a.id = s.account_id \
         WHERE s.id = $1 AND s.tenant_id = $2 AND s.organization_id = $3 \
           AND s.enabled = TRUE AND s.deleted_at IS NULL \
           AND a.enabled = TRUE AND a.deleted_at IS NULL",
    )
    .bind(sender_id)
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
    .ok()??;
    Some(ResolvedVerificationProvider {
        provider: row.get(0),
        config: row.get(1),
        sign_name: None,
        secret_ciphertext: row.get(2),
        secret_key_id: row.get(3),
        from_address: row.get(4),
        from_name: row.get(5),
    })
}

/// Resolves the provider-side template id bound for the seeded
/// `verification_code` template on this provider, when an operator has
/// synced and approved that binding in the messaging admin console.
async fn resolve_verification_provider_template_id(
    pg: &PgPool,
    tenant_id: i64,
    organization_id: i64,
    provider: &str,
) -> Option<String> {
    sqlx::query_scalar::<_, String>(
        "SELECT tp.provider_template_id FROM messaging_template_provider tp \
         JOIN messaging_template t ON t.id = tp.template_id \
         WHERE t.tenant_id = $1 AND t.organization_id = $2 \
           AND t.template_code = 'verification_code' AND t.channel = 'sms' \
           AND tp.provider = $3 AND tp.sync_status = 'synced' \
           AND tp.provider_template_id IS NOT NULL \
         ORDER BY tp.id LIMIT 1",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(provider)
    .fetch_optional(pg)
    .await
    .ok()
    .flatten()
    .filter(|value| !value.trim().is_empty())
}

fn truncate_text(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_owned();
    }
    value.chars().take(max_chars).collect()
}

/// Monotonic snowflake-shaped row ids for messaging-owned tables. The
/// messaging plane allocates through its platform id service; this local
/// fallback keeps co-deployed IAM issuance collision-free per process
/// (millis << 22 | sequence) exactly like the messaging local generator.
fn next_messaging_row_id() -> i64 {
    use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static LAST_MILLIS: AtomicI64 = AtomicI64::new(0);
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);

    let mut last = LAST_MILLIS.load(Ordering::Relaxed);
    loop {
        let now_millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(last);
        let millis = now_millis.max(last);
        match LAST_MILLIS.compare_exchange(last, millis, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => {
                let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed) & ((1 << 22) - 1);
                return (millis << 22) | sequence as i64;
            }
            Err(updated) => last = updated,
        }
    }
}

fn parse_scope_id(value: &str, field: &str) -> Result<i64, String> {
    value
        .trim()
        .parse::<i64>()
        .map_err(|_| format!("{field} must be a numeric scope id"))
}

fn read_env_flag(keys: &[&str]) -> bool {
    for key in keys {
        if let Ok(value) = std::env::var(key) {
            let normalized = value.trim().to_ascii_lowercase();
            if matches!(normalized.as_str(), "1" | "true" | "yes" | "on") {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_hash_normalizes_email_case() {
        let lower = messaging_verification_target_hash("User@Example.com", "email");
        let upper = messaging_verification_target_hash("user@example.com", "email");
        assert_eq!(lower, upper);
    }

    #[test]
    fn code_hash_trims_whitespace() {
        let trimmed = messaging_verification_code_hash("123456");
        let padded = messaging_verification_code_hash(" 123456 ");
        assert_eq!(trimmed, padded);
    }

    #[test]
    fn target_masking_hides_phone_middle_and_email_local_part() {
        assert_eq!(
            mask_messaging_verification_target("+8613800000000", "sms"),
            "861****0000"
        );
        assert_eq!(
            mask_messaging_verification_target("13800000000", "sms"),
            "138****0000"
        );
        assert_eq!(
            mask_messaging_verification_target("user@example.com", "email"),
            "u***@example.com"
        );
    }

    #[test]
    fn body_rendering_substitutes_policy_tokens() {
        let rendered = render_messaging_verification_text(
            "您的验证码为 {{code}}，{{ttlMinutes}} 分钟内有效（{{appName}}）",
            "123456",
            5,
        );
        assert_eq!(rendered, "您的验证码为 123456，5 分钟内有效（SDKWork）");
    }

    #[test]
    fn generic_http_payload_carries_target_content_and_correlation() {
        let payload = generic_http_sms_payload(
            "13800000000",
            "您的验证码为 123456",
            Some("SDKWork"),
            Some("SMS_001"),
            "challenge-1",
        );
        assert_eq!(payload["target"], "13800000000");
        assert_eq!(payload["content"], "您的验证码为 123456");
        assert_eq!(payload["signName"], "SDKWork");
        assert_eq!(payload["providerTemplateId"], "SMS_001");
        assert_eq!(payload["challengeId"], "challenge-1");
        assert_eq!(payload["templateCode"], "verification_code");
    }

    #[test]
    fn routing_chain_reads_bare_and_object_steps() {
        let bare = serde_json::json!(["101", "102"]);
        assert_eq!(verification_chain_step_ids(&bare), vec![101, 102]);
        let objects = serde_json::json!([
            {"id": "201", "enabled": true},
            {"id": 202, "enabled": false},
            {"id": "203"}
        ]);
        assert_eq!(verification_chain_step_ids(&objects), vec![201, 203]);
    }

    #[test]
    fn scope_numeric_requires_both_ids() {
        assert!(messaging_verification_scope_numeric("100001", "0"));
        assert!(!messaging_verification_scope_numeric("tenant_abc", "0"));
        assert!(!messaging_verification_scope_numeric("100001", ""));
    }

    #[test]
    fn verification_attempt_limit_honors_the_seeded_policy_bounds() {
        assert_eq!(verification_attempt_limit(3), 3);
        assert_eq!(verification_attempt_limit(5), 5);
        assert_eq!(verification_attempt_limit(0), 1);
        assert_eq!(verification_attempt_limit(99), 10);
    }

    #[test]
    fn aliyun_signature_matches_reference_vector() {
        let params = aliyun_sms_signed_params(
            "testAK",
            "testSecret",
            "cn-hangzhou",
            "13800000000",
            "SDKWork",
            "SMS_001",
            "{\"code\":\"123456\"}",
            "nonce-123",
            "2026-01-01T00:00:00Z",
        );
        let signature = params
            .iter()
            .find(|(key, _)| key == "Signature")
            .map(|(_, value)| value.as_str())
            .expect("signature param");
        assert_eq!(signature, "9HWFzcwf5S0FtcPqvbr/Nh5eZWk=");
        assert_eq!(aliyun_percent_encode("a b*c~d"), "a%20b%2Ac~d");
    }

    #[test]
    fn tencent_authorization_matches_reference_vector() {
        let payload = "{\"PhoneNumberSet\":[\"+8613800000000\"],\"SdkAppId\":\"1400000001\",\"SignName\":\"SDKWork\",\"TemplateId\":\"12345\",\"TemplateParamSet\":[\"123456\"]}";
        let headers = tencent_sms_headers(
            "AKIDtest",
            "testSecretKey",
            "ap-guangzhou",
            "sms.tencentcloudapi.com",
            payload,
            1767225600,
        );
        let authorization = headers
            .iter()
            .find(|(key, _)| key == "Authorization")
            .map(|(_, value)| value.as_str())
            .expect("authorization header");
        assert_eq!(
            authorization,
            "TC3-HMAC-SHA256 Credential=AKIDtest/2026-01-01/sms/tc3_request, \
             SignedHeaders=content-type;host;x-tc-action, \
             Signature=31bdcff07440c938e791cb39aff3c691105df42b28921d47434335122b6ca1c3"
        );
    }

    #[test]
    fn code_extraction_and_tencent_phone_normalization() {
        assert_eq!(
            extract_verification_code_from_body("您的验证码为 123456，5分钟内有效"),
            Some("123456".to_owned())
        );
        assert_eq!(extract_verification_code_from_body("no code"), None);
        assert_eq!(tencent_sms_phone_number("13800000000"), "+8613800000000");
        assert_eq!(tencent_sms_phone_number("+85212345678"), "+85212345678");
    }

    #[test]
    fn local_row_ids_are_strictly_increasing() {
        let mut previous = 0;
        for _ in 0..1024 {
            let id = next_messaging_row_id();
            assert!(id > previous, "ids must increase monotonically");
            previous = id;
        }
    }
}
