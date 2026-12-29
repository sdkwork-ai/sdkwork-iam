/// An explicit target organization is a resource identifier, never an
/// ambient override: an ORGANIZATION session may only address its own
/// organization. Tenant-level callers keep the route's own permission check.
fn guard_organization_scope(
    ctx: &sdkwork_web_core::WebRequestContext,
    organization_id: Option<String>,
) -> Result<Option<String>, axum::response::Response> {
    if let Some(target) = organization_id.as_deref() {
        crate::handlers::ensure_session_organization_matches(ctx, target)?;
    }
    Ok(organization_id)
}

fn patch_fields(body: &Value) -> Vec<(String, PatchValue)> {
    let mut assignments = Vec::new();
    for (column, keys) in [
        ("username", ["username"].as_slice()),
        ("display_name", ["displayName", "display_name"].as_slice()),
        ("email", ["email"].as_slice()),
        ("phone", ["phone"].as_slice()),
        ("name", ["name"].as_slice()),
        ("code", ["code"].as_slice()),
        ("status", ["status"].as_slice()),
        ("policy_json", ["policyJson", "policy_json"].as_slice()),
        (
            "membership_kind",
            ["membershipKind", "membership_kind"].as_slice(),
        ),
        (
            "department_kind",
            ["departmentKind", "department_kind"].as_slice(),
        ),
        (
            "position_kind",
            ["positionKind", "position_kind"].as_slice(),
        ),
        (
            "assignment_kind",
            ["assignmentKind", "assignment_kind"].as_slice(),
        ),
        ("member_kind", ["memberKind", "member_kind"].as_slice()),
        ("group_kind", ["groupKind", "group_kind"].as_slice()),
        (
            "credential_kind",
            ["credentialKind", "credential_kind"].as_slice(),
        ),
        // Organization ownership is an isolation boundary, not a generic
        // mutable field. Moving a record between organizations requires an
        // explicit typed operation; a PATCH must never widen or escape the
        // caller's resolved organization scope.
    ] {
        if let Some(value) = read_string_field(body, keys) {
            assignments.push((column.to_owned(), PatchValue::Text(value)));
        }
    }
    for (column, keys) in [
        ("is_primary", ["isPrimary", "is_primary"].as_slice()),
        ("rank_level", ["rankLevel", "rank_level"].as_slice()),
    ] {
        if let Some(value) = read_i32_field(body, keys) {
            assignments.push((column.to_owned(), PatchValue::Int(value)));
        }
    }
    assignments
}

/// Snapshot size ceiling for operator-managed images (user avatar,
/// organization logo). Keeps the `*_resource_snapshot` JSON — and therefore
/// every list row that carries it — bounded regardless of what the client
/// submits.
const IMAGE_SNAPSHOT_MAX_BYTES: usize = 128 * 1024;
/// Password length bounds for operator-issued passwords; mirrors the app-api
/// password policy defaults (`SDKWORK_IAM_PASSWORD_(MIN|MAX)_LENGTH`).
const ADMIN_PASSWORD_MIN_LENGTH: usize = 8;
const ADMIN_PASSWORD_MAX_LENGTH: usize = 64;
/// `iam_tenant_member.member_kind` of a regular tenant member. Password and
/// code login join the tenant membership with `status = 'active'`; without this
/// row a created account has a usable credential and still cannot sign in.
const TENANT_MEMBER_KIND_MEMBER: &str = "member";
/// Id prefix of `iam_tenant_member` rows, matching the app-api directory
/// (`stable_local_id("iamtenantmember", ...)`).
const TENANT_MEMBER_ID_PREFIX: &str = "iamtenantmember";

/// Deterministic `iam_tenant_member` id for one (tenant, user, kind).
///
/// Mirrors the app-api directory's `stable_local_id`: the id is a normalized,
/// lower-cased join of its parts, truncated to the longest id that still fits
/// the 128-character bound (the overflow path keeps a `_` + 16 hex digest tail
/// so distinct inputs stay distinct).
fn tenant_member_id_for(tenant_id: &str, user_id: &str, member_kind: &str) -> String {
    const MAX_LOCAL_ID_LEN: usize = 128;
    let normalize = |value: &str| -> String {
        value
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    character.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect::<String>()
            .split('_')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("_")
    };
    let suffix = [tenant_id, user_id, member_kind]
        .iter()
        .map(|part| normalize(part))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    let raw = if suffix.is_empty() {
        TENANT_MEMBER_ID_PREFIX.to_owned()
    } else {
        format!("{TENANT_MEMBER_ID_PREFIX}_{suffix}")
    };
    if raw.len() <= MAX_LOCAL_ID_LEN {
        return raw;
    }
    let raw_for_hash = format!("{TENANT_MEMBER_ID_PREFIX}_{tenant_id}_{user_id}_{member_kind}");
    let digest = hex_u64(fnv1a64(raw_for_hash.as_bytes()));
    let head_budget =
        MAX_LOCAL_ID_LEN.saturating_sub(TENANT_MEMBER_ID_PREFIX.len() + 2 + digest.len());
    format!(
        "{TENANT_MEMBER_ID_PREFIX}_{}_{digest}",
        &suffix[..suffix.len().min(head_budget)]
    )
}

/// FNV-1a 64-bit hash. Pure and stable across processes, unlike
/// `DefaultHasher`, so a retried create produces the same id.
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn hex_u64(value: u64) -> String {
    format!("{value:016x}")
}

/// Lifecycle state of a directory account, as the tenant-membership commands
/// need to classify it before writing.
enum TenantUserState {
    Active,
    Inactive,
    Missing,
}

async fn tenant_exists(pg: &PgPool, tenant_id: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM iam_tenant WHERE id = $1)")
        .bind(tenant_id)
        .fetch_one(pg)
        .await
}

fn tenant_not_found_response() -> Response {
    appbase_error(
        StatusCode::NOT_FOUND,
        "iam_tenant_not_found",
        "tenant not found",
    )
}

async fn tenant_user_state(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
) -> Result<TenantUserState, sqlx::Error> {
    let row = sqlx::query(
        "SELECT status, COALESCE(is_deleted, 0) FROM iam_user \
         WHERE tenant_id = $1 AND id = $2 LIMIT 1",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(pg)
    .await?;
    let Some(row) = row else {
        return Ok(TenantUserState::Missing);
    };
    let status: String = row.get(0);
    let is_deleted: i32 = row.get(1);
    if is_deleted != 0 || !status.eq_ignore_ascii_case("active") {
        return Ok(TenantUserState::Inactive);
    }
    Ok(TenantUserState::Active)
}

async fn active_tenant_member_exists(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM iam_tenant_member \
         WHERE tenant_id = $1 AND user_id = $2 AND status = 'active')",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_one(pg)
    .await
}

async fn active_tenant_owner_ids(pg: &PgPool, tenant_id: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        "SELECT user_id FROM iam_tenant_member \
         WHERE tenant_id = $1 AND member_kind = 'owner' AND status = 'active'",
    )
    .bind(tenant_id)
    .fetch_all(pg)
    .await
}

/// Operator-managed profile fields accepted by users.create / users.update.
struct UserProfileFields {
    avatar_snapshot: Option<String>,
    birth_date: Option<String>,
    country: Option<String>,
    gender: Option<String>,
    initial_password: Option<String>,
}

fn read_user_profile_fields(body: &Value) -> Result<UserProfileFields, Response> {
    Ok(UserProfileFields {
        avatar_snapshot: read_avatar_snapshot(body)?,
        birth_date: read_profile_birth_date(body)?,
        country: read_profile_country(body)?,
        gender: read_profile_gender(body)?,
        initial_password: read_initial_password(body)?,
    })
}

fn read_profile_gender(body: &Value) -> Result<Option<String>, Response> {
    let Some(gender) = read_string_field(body, &["gender"]) else {
        return Ok(None);
    };
    let normalized = gender.to_ascii_lowercase();
    if !matches!(normalized.as_str(), "male" | "female" | "unknown") {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_user_invalid_gender",
            "gender must be one of male, female, unknown",
        ));
    }
    Ok(Some(normalized))
}

fn read_profile_birth_date(body: &Value) -> Result<Option<String>, Response> {
    let Some(birth_date) = read_string_field(body, &["birthDate", "birth_date"]) else {
        return Ok(None);
    };
    if chrono::NaiveDate::parse_from_str(birth_date.trim(), "%Y-%m-%d").is_err() {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_user_invalid_birth_date",
            "birthDate must be an ISO calendar date (YYYY-MM-DD)",
        ));
    }
    Ok(Some(birth_date.trim().to_owned()))
}

fn read_profile_country(body: &Value) -> Result<Option<String>, Response> {
    let Some(country) = read_string_field(body, &["country"]) else {
        return Ok(None);
    };
    let normalized = country.to_ascii_uppercase();
    let is_alpha_two = normalized.len() == 2
        && normalized
            .chars()
            .all(|character| character.is_ascii_alphabetic());
    if !is_alpha_two {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_user_invalid_country",
            "country must be an ISO 3166-1 alpha-2 code",
        ));
    }
    Ok(Some(normalized))
}

fn external_image_snapshot(url: &str) -> String {
    let source = if url.starts_with("data:") {
        "data_url"
    } else {
        "external_url"
    };
    json!({ "kind": "image", "publicUrl": url, "source": source, "url": url }).to_string()
}

/// Accepts either a full media-resource object (`object_key`) or a plain
/// delivery URL (`url_keys`) and returns the JSON snapshot stored in the
/// owning table's `*_resource_snapshot` column.
fn read_image_snapshot(
    body: &Value,
    object_key: &str,
    url_keys: &[&str],
    error_code: &str,
) -> Result<Option<String>, Response> {
    let snapshot = match body.get(object_key) {
        Some(Value::Object(resource)) => {
            Some(serde_json::to_string(resource).map_err(|error| {
                appbase_error(
                    StatusCode::BAD_REQUEST,
                    error_code,
                    &format!("{object_key} resource is not serializable: {error}"),
                )
            })?)
        }
        Some(Value::String(url)) => Some(external_image_snapshot(url.trim())),
        _ => read_string_field(body, url_keys).map(|url| external_image_snapshot(&url)),
    };
    let Some(snapshot) = snapshot else {
        return Ok(None);
    };
    if snapshot.len() > IMAGE_SNAPSHOT_MAX_BYTES {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            error_code,
            &format!("{object_key} resource exceeds the 128 KiB snapshot limit"),
        ));
    }
    Ok(Some(snapshot))
}

/// Accepts either a full media-resource object (`avatar`) or a plain delivery
/// URL (`avatarUrl`) and returns the JSON snapshot stored in
/// `iam_user.avatar_resource_snapshot`.
fn read_avatar_snapshot(body: &Value) -> Result<Option<String>, Response> {
    read_image_snapshot(
        body,
        "avatar",
        &["avatarUrl", "avatar_url"],
        "iam_user_invalid_avatar",
    )
}

/// Same contract as `read_avatar_snapshot` for the organization logo stored in
/// `iam_organization.logo_resource_snapshot`.
fn read_logo_snapshot(body: &Value) -> Result<Option<String>, Response> {
    read_image_snapshot(
        body,
        "logo",
        &["logoUrl", "logo_url"],
        "iam_organization_invalid_logo",
    )
}

/// Same contract as `read_avatar_snapshot` for the tenant logo stored in
/// `iam_tenant.logo_resource_snapshot`.
fn read_tenant_logo_snapshot(body: &Value) -> Result<Option<String>, Response> {
    read_image_snapshot(
        body,
        "logo",
        &["logoUrl", "logo_url"],
        "iam_tenant_invalid_logo",
    )
}

/// Organization kinds the backend-admin console may submit for
/// organizations.create / organizations.update. The column is free-form TEXT
/// but the API fail-closes on an explicit token set so tree rendering and
/// policy routing stay deterministic.
const ORGANIZATION_KINDS: [&str; 5] = ["enterprise", "government", "nonprofit", "team", "other"];

fn read_organization_kind(body: &Value) -> Result<Option<String>, Response> {
    let Some(kind) = read_string_field(body, &["organizationKind", "organization_kind"]) else {
        return Ok(None);
    };
    let normalized = kind.to_ascii_lowercase();
    if !ORGANIZATION_KINDS.contains(&normalized.as_str()) {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_organization_invalid_kind",
            "organizationKind must be one of enterprise, government, nonprofit, team, other",
        ));
    }
    Ok(Some(normalized))
}

fn read_initial_password(body: &Value) -> Result<Option<String>, Response> {
    let Some(password) = read_string_field(body, &["initialPassword", "initial_password"]) else {
        return Ok(None);
    };
    let length = password.chars().count();
    if !(ADMIN_PASSWORD_MIN_LENGTH..=ADMIN_PASSWORD_MAX_LENGTH).contains(&length) {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_user_invalid_password",
            "initialPassword must be 8-64 characters",
        ));
    }
    Ok(Some(password))
}

fn hash_admin_password(password: &str) -> Result<String, Response> {
    use argon2::password_hash::{rand_core::OsRng, PasswordHasher, SaltString};
    use argon2::Argon2;

    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|hash| hash.to_string())
        .map_err(|error| {
            appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_user_password_hash_failed",
                &format!("failed to hash the operator-issued password: {error}"),
            )
        })
}

/// Applies an operator-issued password to `iam_credential` and stamps
/// `iam_user.password_changed_at`. Runs outside the directory mutation's
/// transaction, mirroring how the bootstrap operator provisions credentials.
async fn apply_admin_password(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    password_hash: &str,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let credential_id = format!("iamc_admin_{user_id}");
    sqlx::query(
        "INSERT INTO iam_credential (id, tenant_id, user_id, credential_type, credential_hash, \
         failed_attempts, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'password', $4, 0, 'active', $5, $5) \
         ON CONFLICT (tenant_id, user_id, credential_type) DO UPDATE SET \
           credential_hash = EXCLUDED.credential_hash, \
           failed_attempts = 0, \
           locked_until = NULL, \
           status = 'active', \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(credential_id)
    .bind(tenant_id)
    .bind(user_id)
    .bind(password_hash)
    .bind(&now)
    .execute(pg)
    .await
    .map(|_| ())
    .map_err(|error| error.to_string())?;
    sqlx::query(
        "UPDATE iam_user SET password_changed_at = $3, updated_at = $3 \
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(&now)
    .execute(pg)
    .await
    .map(|_| ())
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn read_policy_json(body: &Value) -> Option<String> {
    read_string_field(body, &["policyJson", "policy_json"]).or_else(|| {
        body.get("policy")
            .filter(|value| value.is_object())
            .map(Value::to_string)
    })
}

fn nest_tree(records: Vec<Value>, id_key: &str, parent_key: &str) -> Vec<Value> {
    fn build(
        id: &str,
        nodes: &HashMap<String, Value>,
        children: &HashMap<String, Vec<String>>,
        visiting: &mut std::collections::HashSet<String>,
    ) -> Option<Value> {
        if !visiting.insert(id.to_owned()) {
            return None;
        }
        let mut node = nodes.get(id)?.clone();
        let child_values = children
            .get(id)
            .into_iter()
            .flatten()
            .filter_map(|child_id| build(child_id, nodes, children, visiting))
            .collect::<Vec<_>>();
        if let Value::Object(map) = &mut node {
            map.insert("children".to_owned(), Value::Array(child_values));
        }
        visiting.remove(id);
        Some(node)
    }

    let mut nodes = HashMap::<String, Value>::new();
    let mut parents = HashMap::<String, Option<String>>::new();
    for mut node in records {
        let Some(id) = node.get(id_key).and_then(Value::as_str).map(str::to_owned) else {
            continue;
        };
        if let Value::Object(map) = &mut node {
            map.remove("children");
        }
        let parent = node
            .get(parent_key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        parents.insert(id.clone(), parent);
        nodes.insert(id, node);
    }

    let mut children = HashMap::<String, Vec<String>>::new();
    let mut roots = Vec::new();
    for (id, parent) in parents {
        match parent {
            Some(parent_id) if nodes.contains_key(&parent_id) => {
                children.entry(parent_id).or_default().push(id);
            }
            _ => roots.push(id),
        }
    }
    roots.sort();
    for child_ids in children.values_mut() {
        child_ids.sort();
    }
    roots
        .iter()
        .filter_map(|id| build(id, &nodes, &children, &mut std::collections::HashSet::new()))
        .collect()
}

async fn fetch_permission_row<'e>(
    pg: &'e PgPool,
    permission_ref: &str,
) -> Result<Option<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(
        "SELECT id, code, name, resource, action, COALESCE(status, 'active') AS status \
         FROM iam_permission WHERE id = $1 OR code = $1 LIMIT 1",
    )
    .bind(permission_ref)
    .fetch_optional(pg)
    .await
}

async fn soft_delete(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    table: &str,
    id: &str,
    not_found_code: &str,
    error_code: &str,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(ctx) else {
        return tenant_id_from_context(ctx).err().expect("error response");
    };
    if table == "iam_role" {
        return match soft_delete_role_record(pg, ctx, &tenant_id, id, &Utc::now().to_rfc3339())
            .await
        {
            Ok(true) => StatusCode::NO_CONTENT.into_response(),
            Ok(false) => appbase_error(StatusCode::NOT_FOUND, not_found_code, "resource not found"),
            Err(error) => role_crud_error_response(error, error_code),
        };
    }
    let now = Utc::now().to_rfc3339();
    let sql = format!(
        "UPDATE {table} SET status = 'disabled', updated_at = $3 \
         WHERE tenant_id = $1 AND id = $2 AND status <> 'disabled'"
    );
    let tenant_id = tenant_id.to_owned();
    let id = id.to_owned();
    let table = table.to_owned();
    let action = format!("{table}.delete");
    match execute_conditional_mutation_with_audit(
        pg,
        ctx,
        &action,
        &table,
        id.to_string(),
        json!({ "deleted": true }),
        |tx| {
            Box::pin(async move {
                let sql = sql.clone();
                let tenant_id = tenant_id.clone();
                let row_id = id.clone();
                let now = now.clone();

                let result = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                    .bind(&tenant_id)
                    .bind(&row_id)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;
                Ok::<u64, sqlx::Error>(result.rows_affected())
            })
        },
        |rows_affected| *rows_affected > 0,
    )
    .await
    {
        Ok(rows_affected) if rows_affected > 0 => StatusCode::NO_CONTENT.into_response(),
        Ok(_) => appbase_error(StatusCode::NOT_FOUND, not_found_code, "resource not found"),
        Err(error) => appbase_error(StatusCode::INTERNAL_SERVER_ERROR, error_code, &error),
    }
}

fn policy_row_to_json(row: &sqlx::postgres::PgRow) -> Value {
    let policy_json = row.get::<String, _>(4);
    let policy = serde_json::from_str::<Value>(&policy_json).unwrap_or_else(|_| json!({}));
    json!({
        "code": row.get::<String, _>(2),
        "id": row.get::<String, _>(0),
        "name": row.get::<String, _>(3),
        "policy": policy,
        "policyId": row.get::<String, _>(0),
        "policyJson": policy_json,
        "status": row.get::<String, _>(5),
        "tenantId": row.get::<String, _>(1),
    })
}

/// Profile column tail appended to every iam_organization SELECT that feeds
/// `organization_row_to_json`. The JSON builder reads columns positionally, so
/// every caller must select the seven base columns and this tail in the same
/// order.
pub(crate) const ORGANIZATION_PROFILE_COLUMNS: &str =
    "organization_category, industry_category, description, contact_phone, contact_email, \
     address, logo_resource_snapshot";

async fn fetch_organization_row<'e>(
    pg: &'e PgPool,
    tenant_id: &str,
    organization_id: &str,
) -> Result<Option<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, code, name, status, organization_kind, parent_organization_id, \
         {ORGANIZATION_PROFILE_COLUMNS} \
         FROM iam_organization WHERE tenant_id = $1 AND id = $2 LIMIT 1"
    )))
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
}

async fn fetch_department_row<'e>(
    pg: &'e PgPool,
    tenant_id: &str,
    department_id: &str,
) -> Result<Option<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(
        "SELECT id, tenant_id, organization_id, code, name, status, parent_department_id, \
                sort_order, department_kind, path, version \
         FROM iam_department WHERE tenant_id = $1 AND id = $2 LIMIT 1",
    )
    .bind(tenant_id)
    .bind(department_id)
    .fetch_optional(pg)
    .await
}

async fn create_user(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let username = read_string_field(&body, &["username"]);
    let display_name = read_string_field(&body, &["displayName", "display_name"]);
    if username.as_deref().unwrap_or("").is_empty()
        || display_name.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_user_invalid",
            "username and displayName are required",
        );
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let username_value = username.as_ref().expect("validated").clone();
    let display_name_value = display_name.as_ref().expect("validated").clone();
    let email = read_string_field(&body, &["email"]);
    let phone = read_string_field(&body, &["phone"]);
    let profile = match read_user_profile_fields(&body) {
        Ok(profile) => profile,
        Err(response) => return response,
    };
    let UserProfileFields {
        gender,
        birth_date,
        country,
        avatar_snapshot,
        initial_password,
    } = profile;
    let initial_password_hash = match initial_password.as_deref() {
        Some(password) => match hash_admin_password(password) {
            Ok(password_hash) => Some(password_hash),
            Err(response) => return response,
        },
        None => None,
    };
    // Shape and reachability are checked here as well as in the console: this
    // endpoint is what actually decides whether the account exists, and an
    // account with a malformed identity or with no way to sign in is not a user
    // an operator can hand out. Duplicate identities are enforced by the unique
    // keys below and reported with their own wire codes.
    if let Err(response) = validate_user_identity(
        &username_value,
        email.as_deref(),
        phone.as_deref(),
        initial_password_hash.is_some(),
    ) {
        return response;
    }
    // Sign-in resolves the account with `LOWER(username) = $1 OR LOWER(email) = $1`
    // (see the credential-entry lookup), while the unique indexes are
    // case-sensitive. Left alone, "Carol" and "carol" can both exist and the
    // login query picks one of them arbitrarily — the same person by every
    // human reading, two accounts by the database. Refuse the case-variant here,
    // with the same wording the unique-violation path uses so the console
    // recognises which field to point at.
    let identity_clash: Option<String> = match sqlx::query_scalar(
        "SELECT username FROM iam_user \
         WHERE tenant_id = $1 AND COALESCE(is_deleted, 0) = 0 \
           AND (LOWER(username) = LOWER($2) \
                OR ($3::text IS NOT NULL AND LOWER(COALESCE(email, '')) = LOWER($3))) \
         LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&username_value)
    .bind(email.as_deref())
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => return internal_handler_error("iam_user_create_failed", error),
    };
    if let Some(existing_username) = identity_clash {
        return if existing_username.eq_ignore_ascii_case(&username_value) {
            appbase_error(
                StatusCode::CONFLICT,
                "iam_user_conflict",
                "a user with this username already exists",
            )
        } else {
            appbase_error(
                StatusCode::CONFLICT,
                "iam_user_email_conflict",
                "a user with this email already exists",
            )
        };
    }
    let tenant_id_for_insert = tenant_id.clone();
    let detail = json!({ "username": username });
    match directory_create_with_audit_typed(
        pg,
        &ctx,
        "iam_user",
        id.clone(),
        detail,
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_for_insert.clone();
            let username_value = username_value.clone();
            let display_name_value = display_name_value.clone();
            let email = email.clone();
            let phone = phone.clone();
            let gender = gender.clone();
            let birth_date = birth_date.clone();
            let country = country.clone();
            let avatar_snapshot = avatar_snapshot.clone();
            let initial_password_hash = initial_password_hash.clone();
            let now = now.clone();

                sqlx::query(
                    "INSERT INTO iam_user (id, tenant_id, username, display_name, email, phone, gender, birth_date, country, avatar_resource_snapshot, password_changed_at, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'active', $12, $12)",
                )
                .bind(&insert_id)
                .bind(&tenant_id)
                .bind(&username_value)
                .bind(&display_name_value)
                .bind(email)
                .bind(phone)
                .bind(gender)
                .bind(birth_date)
                .bind(country)
                .bind(avatar_snapshot)
                .bind(initial_password_hash.as_ref().map(|_| now.clone()))
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())?;
            // Creating a person in the tenant directory must also make them a
            // tenant member. Password and code login join
            // `iam_tenant_member` with `status = 'active'`, so an account that
            // only has `iam_user` + `iam_credential` rows is rejected with the
            // uniform invalid-credentials answer even though its password
            // verifies — exactly the "new member cannot sign in" symptom. The
            // startup backfill hides this only until the next process restart,
            // which is why the member an operator adds between restarts is the
            // one that fails.
            // Deterministic id, the same shape the app-api directory seeding
            // wrote for every earlier member (`stable_local_id(...)`), so a
            // person created by an operator and a person who registered
            // themselves are indistinguishable downstream.
            let tenant_member_id =
                tenant_member_id_for(&tenant_id, &insert_id, TENANT_MEMBER_KIND_MEMBER);
            sqlx::query(
                "INSERT INTO iam_tenant_member (id, tenant_id, user_id, member_kind, status, \
                 joined_at, created_at, updated_at) \
                 VALUES ($1, $2, $3, 'member', 'active', $4, $4, $4) \
                 ON CONFLICT (tenant_id, user_id, member_kind) DO NOTHING",
            )
            .bind(&tenant_member_id)
            .bind(&tenant_id)
            .bind(&insert_id)
            .bind(&now)
            .execute(&mut **tx)
            .await
            .map(|_| ())?;
            if let Some(password_hash) = initial_password_hash {
                let credential_id = format!("iamc_admin_{insert_id}");
                sqlx::query(
                    "INSERT INTO iam_credential (id, tenant_id, user_id, credential_type, credential_hash, \
                     failed_attempts, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, 'password', $4, 0, 'active', $5, $5) \
                     ON CONFLICT (tenant_id, user_id, credential_type) DO UPDATE SET \
                       credential_hash = EXCLUDED.credential_hash, \
                       status = 'active', \
                       updated_at = EXCLUDED.updated_at",
                )
                .bind(credential_id)
                .bind(&tenant_id)
                .bind(&insert_id)
                .bind(&password_hash)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())?;
            }
            Ok(())
        }),
    )
    .await
    {
        Ok(_) => match fetch_user_row(pg, &tenant_id, &id).await {
            Ok(Some(row)) => appbase_ok(user_row_to_json(&row)),
            _ => appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_user_create_failed",
                "user created but could not be loaded",
            ),
        },
        // A duplicate username, email, or phone is the caller's to fix; keep
        // the typed database error so it reports as a conflict, not a 500.
        Err(error) => match user_create_conflict_response(&error) {
            Some(response) => response,
            None => internal_handler_error("iam_user_create_failed", error),
        },
    }
}

/// `409` for a duplicate user identity, or `None` for every other database
/// error (the caller keeps reporting it as an internal failure).
/// Validates the identity shape and the account's ability to sign in.
///
/// Returns `Err(response)` with a specific wire code so the console can render a
/// localized message next to the offending field, instead of storing an account
/// nobody can use: an unusable identity is worse than a rejected create because
/// it looks like success.
fn validate_user_identity(
    username: &str,
    email: Option<&str>,
    phone: Option<&str>,
    has_password: bool,
) -> Result<(), Response> {
    let username_valid = (3..=64).contains(&username.chars().count())
        && username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | '+' | '-'));
    if !username_valid {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_user_invalid_username",
            "username must be 3-64 characters using letters, digits and . _ @ + - only",
        ));
    }
    if let Some(email) = email {
        let trimmed = email.trim();
        let mut parts = trimmed.split('@');
        let local = parts.next().unwrap_or("");
        let domain = parts.next().unwrap_or("");
        let email_valid = !local.is_empty()
            && !domain.is_empty()
            && parts.next().is_none()
            && domain.contains('.')
            && !trimmed.chars().any(char::is_whitespace);
        if !email_valid {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_user_invalid_email",
                "email is not a valid address",
            ));
        }
    }
    if let Some(phone) = phone {
        let trimmed = phone.trim();
        let digits = trimmed.strip_prefix('+').unwrap_or(trimmed);
        let phone_valid = (6..=15).contains(&digits.chars().count())
            && digits.chars().all(|c| c.is_ascii_digit());
        if !phone_valid {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_user_invalid_phone",
                "phone must be 6-15 digits, optionally prefixed with +",
            ));
        }
    }
    // No password and no contact means no sign-in path at all.
    if !has_password && email.is_none() && phone.is_none() {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_user_login_capability_required",
            "set an initial password or provide an email or phone so the account can sign in",
        ));
    }
    Ok(())
}

fn user_create_conflict_response(error: &sqlx::Error) -> Option<Response> {
    let sqlx::Error::Database(database_error) = error else {
        return None;
    };
    let (wire_code, detail) = match database_error.constraint() {
        Some("iam_user_tenant_email_unique") => (
            "iam_user_email_conflict",
            "a user with this email already exists",
        ),
        Some("iam_user_tenant_phone_unique") => (
            "iam_user_phone_conflict",
            "a user with this phone already exists",
        ),
        _ => (
            "iam_user_conflict",
            "a user with this username already exists",
        ),
    };
    let detail = unique_violation_detail(error, detail)?;
    Some(appbase_error(StatusCode::CONFLICT, wire_code, &detail))
}

async fn update_user(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(user_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    if let Some(status) = read_string_field(&body, &["status"]) {
        let normalized = status.trim().to_ascii_lowercase();
        if !matches!(
            normalized.as_str(),
            "active" | "banned" | "disabled" | "locked"
        ) {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_user_invalid_status",
                "status must be one of active, banned, disabled, locked",
            );
        }
    }
    let profile = match read_user_profile_fields(&body) {
        Ok(profile) => profile,
        Err(response) => return response,
    };
    let initial_password_hash = match profile.initial_password.as_deref() {
        Some(password) => match hash_admin_password(password) {
            Ok(password_hash) => Some(password_hash),
            Err(response) => return response,
        },
        None => None,
    };
    let mut assignments = patch_fields(&body);
    if let Some(gender) = profile.gender {
        assignments.push(("gender".to_owned(), PatchValue::Text(gender)));
    }
    if let Some(birth_date) = profile.birth_date {
        assignments.push(("birth_date".to_owned(), PatchValue::Text(birth_date)));
    }
    if let Some(country) = profile.country {
        assignments.push(("country".to_owned(), PatchValue::Text(country)));
    }
    if let Some(avatar_snapshot) = profile.avatar_snapshot {
        assignments.push((
            "avatar_resource_snapshot".to_owned(),
            PatchValue::Text(avatar_snapshot),
        ));
    }
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));
    if assignments.len() == 1 && initial_password_hash.is_none() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_user_invalid",
            "no updatable fields provided",
        );
    }
    match patch_directory_row(pg, &ctx, &tenant_id, "iam_user", &user_id, &assignments).await {
        Ok(true) => {
            if let Some(password_hash) = initial_password_hash.as_deref() {
                if let Err(error) =
                    apply_admin_password(pg, &tenant_id, &user_id, password_hash).await
                {
                    return internal_handler_error("iam_user_update_failed", error);
                }
            }
            match fetch_user_row(pg, &tenant_id, &user_id).await {
                Ok(Some(row)) => appbase_ok(user_row_to_json(&row)),
                _ => appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_user_not_found",
                    "user not found",
                ),
            }
        }
        Ok(false) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_user_not_found",
            "user not found",
        ),
        Err(error) => internal_handler_error("iam_user_update_failed", error),
    }
}

async fn delete_user(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(user_id): Path<String>,
) -> Response {
    soft_delete(
        &state,
        &ctx,
        "iam_user",
        &user_id,
        "iam_user_not_found",
        "iam_user_delete_failed",
    )
    .await
}

enum RoleCrudError {
    NotFound,
    StandardRoleReadOnly,
    DuplicateCode,
    DuplicateName,
    Database(sqlx::Error),
}

impl From<sqlx::Error> for RoleCrudError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

fn role_crud_error_response(error: RoleCrudError, failure_code: &str) -> Response {
    match error {
        RoleCrudError::NotFound => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_role_not_found",
            "role not found",
        ),
        RoleCrudError::StandardRoleReadOnly => appbase_error(
            StatusCode::CONFLICT,
            "iam_standard_role_read_only",
            "standard roles are platform-managed",
        ),
        RoleCrudError::DuplicateCode => appbase_error(
            StatusCode::CONFLICT,
            "iam_role_code_exists",
            "role code already exists",
        ),
        RoleCrudError::DuplicateName => appbase_error(
            StatusCode::CONFLICT,
            "iam_role_name_exists",
            "role name already exists",
        ),
        RoleCrudError::Database(error) => internal_handler_error(failure_code, error),
    }
}

/// Role codes are stable machine identifiers shared with bindings and
/// catalog grants: a lowercase letter followed by lowercase letters,
/// digits, or underscores, 2-64 characters total. The console's
/// click-to-generate flow mints codes in exactly this shape
/// (`<english-name-slug>_<random suffix>`).
fn is_valid_role_code(code: &str) -> bool {
    let mut chars = code.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() => {}
        _ => return false,
    }
    code.len() >= 2
        && code.len() <= 64
        && chars.all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        })
}

/// Locale tags accepted on `iam_role_translation` rows, mirroring the
/// table check `locale ~ '^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$'`.
fn is_valid_role_locale(locale: &str) -> bool {
    let mut subtags = locale.split('-');
    let Some(language) = subtags.next() else {
        return false;
    };
    if language.len() < 2 || language.len() > 3 || !language.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    subtags.all(|subtag| {
        subtag.len() >= 2
            && subtag.len() <= 8
            && subtag.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

/// Reads the optional bilingual `labels` map (`{"en-US": "...", "zh-CN":
/// "..."}`) a role create/update may carry. Returns locale-sorted
/// `(locale, label)` pairs with trimmed, non-empty labels. An absent or
/// empty map yields an empty vec (legacy `{code, name}` clients keep
/// working); a present map must be an object of valid locales to
/// non-empty strings, otherwise the caller answers 400. Labels land in
/// `iam_role_translation`; the `en-US` label is also the canonical
/// `iam_role.name`.
fn role_labels_from_body(body: &Value) -> Result<Vec<(String, String)>, String> {
    let Some(raw) = body.get("labels") else {
        return Ok(Vec::new());
    };
    let Some(map) = raw.as_object() else {
        return Err("labels must be an object keyed by locale".to_owned());
    };
    let mut labels = Vec::with_capacity(map.len());
    for (locale, value) in map {
        if !is_valid_role_locale(locale) {
            return Err(format!("labels locale is invalid: {locale}"));
        }
        let Some(label) = value.as_str().map(str::trim).filter(|v| !v.is_empty()) else {
            return Err(format!("labels.{locale} must be a non-empty role name"));
        };
        labels.push((locale.clone(), label.to_owned()));
    }
    labels.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(labels)
}

/// Maps a Postgres unique-violation on a role write onto the typed
/// duplicate errors the console renders distinctly: the code conflict
/// (`uk_iam_role_tenant_org_code`, 0070), the canonical English name
/// conflict (`uk_iam_role_tenant_org_name`, 0077), and any localized
/// label conflict (`uk_iam_role_translation_tenant_org_locale_label`,
/// 0077). Anything else stays a database failure.
fn role_unique_violation(error: &sqlx::Error) -> Option<RoleCrudError> {
    let sqlx::Error::Database(database_error) = error else {
        return None;
    };
    if database_error.code().as_deref() != Some("23505") {
        return None;
    }
    match (
        database_error.table().as_deref(),
        database_error.constraint().as_deref(),
    ) {
        (Some("iam_role"), Some("uk_iam_role_tenant_org_code")) => {
            Some(RoleCrudError::DuplicateCode)
        }
        (Some("iam_role"), Some("uk_iam_role_tenant_org_name"))
        | (
            Some("iam_role_translation"),
            Some("uk_iam_role_translation_tenant_org_locale_label"),
        ) => Some(RoleCrudError::DuplicateName),
        _ => None,
    }
}

async fn lock_role_for_crud_mutation(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    role_id: &str,
) -> Result<(), RoleCrudError> {
    let row = sqlx::query(
        "SELECT standard, organization_id FROM iam_role WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(role_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(row) = row else {
        return Err(RoleCrudError::NotFound);
    };
    // Only platform-managed standard templates (tenant-level, organization
    // '0') are read-only. Enterprise-owned roles — including the standard
    // clones organization initialization stamps into the organization —
    // belong to that organization and stay editable and deletable by it.
    if row.get::<i32, _>(0) != 0 && row.get::<String, _>(1) == "0" {
        return Err(RoleCrudError::StandardRoleReadOnly);
    }
    Ok(())
}

async fn create_role_record(
    pg: &PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
    organization_id: &str,
    id: &str,
    code: &str,
    name: &str,
    labels: &[(String, String)],
    now: &str,
) -> Result<(), RoleCrudError> {
    let mut tx = pg.begin().await?;
    if let Err(error) = sqlx::query(
        "INSERT INTO iam_role (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'active', $6, $6)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(organization_id)
    .bind(code)
    .bind(name)
    .bind(now)
    .execute(&mut *tx)
    .await
    {
        return Err(role_unique_violation(&error).unwrap_or(RoleCrudError::Database(error)));
    }
    // Localized display names land in the same transaction; the sync
    // trigger copies tenant/organization scope onto each translation row.
    for (locale, label) in labels {
        if let Err(error) = sqlx::query(
            "INSERT INTO iam_role_translation (role_id, locale, label, version, created_at, updated_at) \
             VALUES ($1, $2, $3, 0, $4, $4)",
        )
        .bind(id)
        .bind(locale)
        .bind(label)
        .bind(now)
        .execute(&mut *tx)
        .await
        {
            return Err(role_unique_violation(&error).unwrap_or(RoleCrudError::Database(error)));
        }
    }
    record_backend_mutation_audit_tx(
        &mut *tx,
        ctx,
        "iam_role.create",
        "iam_role",
        id,
        json!({
            "code": code,
            "organizationId": organization_id,
            "locales": labels.iter().map(|(locale, _)| locale.as_str()).collect::<Vec<_>>(),
        }),
    )
    .await
    .map_err(|error| RoleCrudError::Database(sqlx::Error::Protocol(error)))?;
    tx.commit().await?;
    Ok(())
}

async fn revoke_role_bindings_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    role_id: &str,
    now: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE iam_role_binding SET status = 'revoked', updated_at = $3 \
         WHERE tenant_id = $1 AND role_id = $2 AND status <> 'revoked'",
    )
    .bind(tenant_id)
    .bind(role_id)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

fn role_patch_disables_role(assignments: &[(String, PatchValue)]) -> bool {
    assignments.iter().any(|(column, value)| {
        column == "status" && matches!(value, PatchValue::Text(status) if status == "disabled")
    })
}

async fn update_role_record(
    pg: &PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
    role_id: &str,
    assignments: &[(String, PatchValue)],
    labels: &[(String, String)],
) -> Result<bool, RoleCrudError> {
    let mut tx = pg.begin().await?;
    lock_role_for_crud_mutation(&mut tx, tenant_id, role_id).await?;
    let updated = match patch_tenant_row_tx(&mut *tx, tenant_id, "iam_role", role_id, assignments).await {
        Ok(updated) => updated,
        Err(error) => {
            return Err(role_unique_violation(&error).unwrap_or(RoleCrudError::Database(error)));
        }
    };
    // Localized display names upsert in the same transaction (and under
    // the same standard-role lock) as the scalar patch.
    let label_now = Utc::now().to_rfc3339();
    for (locale, label) in labels {
        if let Err(error) = sqlx::query(
            "INSERT INTO iam_role_translation (role_id, locale, label, version, created_at, updated_at) \
             VALUES ($1, $2, $3, 0, $4, $4) \
             ON CONFLICT (role_id, locale) DO UPDATE SET \
               label = EXCLUDED.label, \
               version = iam_role_translation.version + 1, \
               updated_at = EXCLUDED.updated_at",
        )
        .bind(role_id)
        .bind(locale)
        .bind(label)
        .bind(&label_now)
        .execute(&mut *tx)
        .await
        {
            return Err(role_unique_violation(&error).unwrap_or(RoleCrudError::Database(error)));
        }
    }
    if updated {
        if role_patch_disables_role(assignments) {
            revoke_role_bindings_tx(&mut tx, tenant_id, role_id, &Utc::now().to_rfc3339()).await?;
        }
        let audit_detail = json!({
            "updatedFields": assignments
                .iter()
                .map(|(column, _)| column.as_str())
                .filter(|column| *column != "updated_at")
                .collect::<Vec<_>>(),
            "labelLocales": labels.iter().map(|(locale, _)| locale.as_str()).collect::<Vec<_>>(),
        });
        record_backend_mutation_audit_tx(
            &mut *tx,
            ctx,
            "iam_role.update",
            "iam_role",
            role_id,
            audit_detail,
        )
        .await
        .map_err(|error| RoleCrudError::Database(sqlx::Error::Protocol(error)))?;
    }
    tx.commit().await?;
    Ok(updated)
}

async fn soft_delete_role_record(
    pg: &PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
    role_id: &str,
    now: &str,
) -> Result<bool, RoleCrudError> {
    let mut tx = pg.begin().await?;
    lock_role_for_crud_mutation(&mut tx, tenant_id, role_id).await?;
    let result = sqlx::query(
        "UPDATE iam_role SET status = 'disabled', updated_at = $3 \
         WHERE tenant_id = $1 AND id = $2 AND status <> 'disabled'",
    )
    .bind(tenant_id)
    .bind(role_id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() == 0 {
        return Ok(false);
    }
    revoke_role_bindings_tx(&mut tx, tenant_id, role_id, now).await?;
    record_backend_mutation_audit_tx(
        &mut *tx,
        ctx,
        "iam_role.delete",
        "iam_role",
        role_id,
        json!({ "deleted": true }),
    )
    .await
    .map_err(|error| RoleCrudError::Database(sqlx::Error::Protocol(error)))?;
    tx.commit().await?;
    Ok(true)
}

async fn create_role(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let code = read_string_field(&body, &["code"]);
    let name = read_string_field(&body, &["name"]);
    let Some(code_value) = code.filter(|value| !value.trim().is_empty()) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_invalid",
            "code and name are required",
        );
    };
    if !is_valid_role_code(&code_value) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_invalid",
            "code must be 2-64 characters: a lowercase letter followed by lowercase letters, digits, or underscores",
        );
    }
    let labels = match role_labels_from_body(&body) {
        Ok(labels) => labels,
        Err(message) => {
            return appbase_error(StatusCode::BAD_REQUEST, "iam_role_invalid", &message);
        }
    };
    let label_of = |locale: &str| {
        labels
            .iter()
            .find(|(candidate, _)| candidate == locale)
            .map(|(_, label)| label.clone())
    };
    // Bilingual creates (the console always sends both names) must carry
    // en-US and zh-CN together; the en-US label is the canonical
    // `iam_role.name`. A legacy `{code, name}` body without labels keeps
    // its previous meaning.
    if !labels.is_empty() && (label_of("en-US").is_none() || label_of("zh-CN").is_none()) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_invalid",
            "labels must include en-US and zh-CN role names",
        );
    }
    let name_value = match (label_of("en-US"), &name) {
        (Some(english), Some(provided)) if &english != provided => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_role_invalid",
                "name and labels.en-US must agree",
            );
        }
        (Some(english), _) => english,
        (None, Some(provided)) => provided.clone(),
        (None, None) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_role_invalid",
                "code and name are required",
            );
        }
    };
    // Organization-scoped roles: an organization session always creates
    // roles inside its own organization; a tenant session may target any
    // organization (or the tenant level with the '0' sentinel).
    let caller_organization_id = role_binding_organization_id(&ctx);
    let requested_organization_id = read_string_field(&body, &["organizationId", "organization_id"])
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let organization_id = match (caller_organization_id.as_deref(), requested_organization_id.as_deref()) {
        (Some(caller_org), Some(requested)) if requested != "0" && requested != caller_org => {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_role_cross_organization_forbidden",
                "organization sessions may only create roles in their own organization",
            );
        }
        (Some(caller_org), _) => caller_org.to_string(),
        (None, Some(requested)) => requested.to_string(),
        (None, None) => "0".to_string(),
    };
    if organization_id != "0" {
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS( \
             SELECT 1 FROM iam_organization \
             WHERE tenant_id = $1 AND id = $2 AND status = 'active' \
             )",
        )
        .bind(&tenant_id)
        .bind(&organization_id)
        .fetch_one(pg)
        .await;
        match exists {
            Ok(true) => {}
            Ok(false) => {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_role_invalid_organization",
                    "organizationId does not identify an active organization in this tenant",
                );
            }
            Err(error) => return internal_handler_error("iam_role_create_failed", error),
        }
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    match create_role_record(pg, &ctx, &tenant_id, &organization_id, &id, &code_value, &name_value, &labels, &now).await {
        Ok(()) => match fetch_role_row(pg, &tenant_id, &id).await {
            Ok(Some(row)) => appbase_ok(role_row_to_json(&row)),
            Ok(None) => internal_handler_error(
                "iam_role_create_failed",
                "role created but could not be loaded",
            ),
            Err(error) => internal_handler_error("iam_role_create_failed", error),
        },
        Err(error) => role_crud_error_response(error, "iam_role_create_failed"),
    }
}

async fn update_role(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(role_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    match fetch_role_row(pg, &tenant_id, &role_id).await {
        Ok(Some(existing)) => {
            let role_org = role_row_organization_id(&existing);
            let caller_org = role_binding_organization_id(&ctx);
            if !role_organization_visible(&role_org, caller_org.as_deref()) {
                return appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_role_not_found",
                    "role not found",
                );
            }
            if !role_organization_manageable(&role_org, caller_org.as_deref()) {
                return appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_role_cross_organization_forbidden",
                    "roles of another organization cannot be modified here",
                );
            }
        }
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_role_not_found",
                "role not found",
            )
        }
        Err(error) => return internal_handler_error("iam_role_update_failed", error),
    }
    let labels = match role_labels_from_body(&body) {
        Ok(labels) => labels,
        Err(message) => {
            return appbase_error(StatusCode::BAD_REQUEST, "iam_role_invalid", &message);
        }
    };
    let mut assignments = patch_fields(&body);
    if let Some((_, PatchValue::Text(code))) = assignments.iter().find(|(column, _)| column == "code") {
        if !is_valid_role_code(code) {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_role_invalid",
                "code must be 2-64 characters: a lowercase letter followed by lowercase letters, digits, or underscores",
            );
        }
    }
    // The en-US label is the canonical `iam_role.name`; keep the scalar
    // patch and the translation row in agreement in one write.
    if let Some(english) = labels
        .iter()
        .find(|(locale, _)| locale == "en-US")
        .map(|(_, label)| label.clone())
    {
        if let Some((_, PatchValue::Text(existing))) =
            assignments.iter().find(|(column, _)| column == "name")
        {
            if existing != &english {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_role_invalid",
                    "name and labels.en-US must agree",
                );
            }
        }
        assignments.retain(|(column, _)| column != "name");
        assignments.push(("name".to_owned(), PatchValue::Text(english)));
    }
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));
    match update_role_record(pg, &ctx, &tenant_id, &role_id, &assignments, &labels).await {
        Ok(true) => match fetch_role_row(pg, &tenant_id, &role_id).await {
            Ok(Some(row)) => appbase_ok(role_row_to_json(&row)),
            Ok(None) => appbase_error(
                StatusCode::NOT_FOUND,
                "iam_role_not_found",
                "role not found",
            ),
            Err(error) => internal_handler_error("iam_role_update_failed", error),
        },
        Ok(false) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_role_not_found",
            "role not found",
        ),
        Err(error) => role_crud_error_response(error, "iam_role_update_failed"),
    }
}

async fn delete_role(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(role_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    match fetch_role_row(pg, &tenant_id, &role_id).await {
        Ok(Some(existing)) => {
            let role_org = role_row_organization_id(&existing);
            let caller_org = role_binding_organization_id(&ctx);
            if !role_organization_visible(&role_org, caller_org.as_deref()) {
                return appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_role_not_found",
                    "role not found",
                );
            }
            if !role_organization_manageable(&role_org, caller_org.as_deref()) {
                return appbase_error(
                    StatusCode::FORBIDDEN,
                    "iam_role_cross_organization_forbidden",
                    "roles of another organization cannot be modified here",
                );
            }
        }
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_role_not_found",
                "role not found",
            )
        }
        Err(error) => return internal_handler_error("iam_role_delete_failed", error),
    }
    soft_delete(
        &state,
        &ctx,
        "iam_role",
        &role_id,
        "iam_role_not_found",
        "iam_role_delete_failed",
    )
    .await
}

async fn create_permission(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_platform_catalog_access(&ctx) {
        return response;
    }
    let code = read_string_field(&body, &["code"]);
    let name = read_string_field(&body, &["name"]);
    let resource = read_string_field(&body, &["resource"]);
    let action = read_string_field(&body, &["action"]);
    if [
        code.as_deref(),
        name.as_deref(),
        resource.as_deref(),
        action.as_deref(),
    ]
    .iter()
    .any(|value| value.is_none_or(|text| text.is_empty()))
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_permission_invalid",
            "code, name, resource, and action are required",
        );
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let code_value = code.as_ref().expect("validated").clone();
    let name_value = name.as_ref().expect("validated").clone();
    let resource_value = resource.as_ref().expect("validated").clone();
    let action_value = action.as_ref().expect("validated").clone();
    match directory_create_with_audit(
        pg,
        &ctx,
        "iam_permission",
        id.clone(),
        json!({ "code": code }),
        |tx| {
            Box::pin(async move {
                let code_value = code_value.clone();
                let name_value = name_value.clone();
                let resource_value = resource_value.clone();
                let action_value = action_value.clone();
                let now = now.clone();

                sqlx::query(
                    "INSERT INTO iam_permission (id, code, name, resource, action, created_at) \
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(&insert_id)
                .bind(&code_value)
                .bind(&name_value)
                .bind(&resource_value)
                .bind(&action_value)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            })
        },
    )
    .await
    {
        Ok(_) => match fetch_permission_row(pg, &id).await {
            Ok(Some(row)) => appbase_ok(permission_row_to_json(&row)),
            _ => appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_permission_create_failed",
                "permission created but could not be loaded",
            ),
        },
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_permission_create_failed",
            &error,
        ),
    }
}

async fn update_permission(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(permission_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_platform_catalog_access(&ctx) {
        return response;
    }
    let assignments = patch_fields(&body);
    if assignments.is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_permission_invalid",
            "no updatable fields provided",
        );
    }
    let mut set_clause = String::new();
    for (index, (column, _)) in assignments.iter().enumerate() {
        if index > 0 {
            set_clause.push_str(", ");
        }
        set_clause.push_str(column);
        set_clause.push_str(" = $");
        set_clause.push_str(&(index + 2).to_string());
    }
    let sql = format!("UPDATE iam_permission SET {set_clause} WHERE id = $1 OR code = $1");
    let permission_id_for_update = permission_id.clone();
    let assignment_values: Vec<PatchValue> =
        assignments.iter().map(|(_, value)| value.clone()).collect();
    let audit_detail = json!({
        "updatedFields": assignments
            .iter()
            .map(|(column, _)| column.as_str())
            .collect::<Vec<_>>()
    });
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam_permission.update",
        "iam_permission",
        permission_id.clone(),
        audit_detail,
        |tx| {
            Box::pin(async move {
                let sql = sql.clone();
                let permission_id = permission_id_for_update.clone();
                let assignment_values = assignment_values.clone();

                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str())).bind(&permission_id);
                for value in &assignment_values {
                    query = match value {
                        PatchValue::Text(text) => query.bind(text),
                        PatchValue::Int(int) => query.bind(*int),
                        PatchValue::NullText => query.bind(Option::<String>::None),
                    };
                }
                query
                    .execute(&mut **tx)
                    .await
                    .map(|result| result.rows_affected())
            })
        },
        |rows_affected| *rows_affected > 0,
    )
    .await
    {
        Ok(rows_affected) if rows_affected > 0 => {
            match fetch_permission_row(pg, &permission_id).await {
                Ok(Some(row)) => appbase_ok(permission_row_to_json(&row)),
                _ => appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_permission_not_found",
                    "permission not found",
                ),
            }
        }
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_permission_not_found",
            "permission not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_permission_update_failed",
            &error,
        ),
    }
}

async fn delete_permission(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(permission_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_platform_catalog_access(&ctx) {
        return response;
    }
    let permission_id_owned = permission_id.clone();
    let insert_id = permission_id.clone();
    match execute_conditional_mutation_with_audit_typed(
        pg,
        &ctx,
        "iam_permission.delete",
        "iam_permission",
        permission_id_owned.clone(),
        json!({ "deleted": true }),
        |tx| {
            Box::pin(async move {
                let resolved_id = sqlx::query_scalar::<_, String>(
                    "SELECT id FROM iam_permission WHERE id = $1 OR code = $1 FOR UPDATE",
                )
                .bind(&insert_id)
                .fetch_optional(&mut **tx)
                .await?;
                let Some(resolved_id) = resolved_id else {
                    return Ok::<u64, sqlx::Error>(0);
                };
                sqlx::query(
                    "DELETE FROM iam_role_permission rp USING iam_role r \
                 WHERE rp.role_id = r.id AND rp.tenant_id = r.tenant_id \
                 AND rp.permission_id = $1",
                )
                .bind(&resolved_id)
                .execute(&mut **tx)
                .await?;
                let result = sqlx::query("DELETE FROM iam_permission WHERE id = $1")
                    .bind(&resolved_id)
                    .execute(&mut **tx)
                    .await?;
                Ok::<u64, sqlx::Error>(result.rows_affected())
            })
        },
        |rows_affected| *rows_affected > 0,
    )
    .await
    {
        Ok(rows_affected) if rows_affected > 0 => StatusCode::NO_CONTENT.into_response(),
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_permission_not_found",
            "permission not found",
        ),
        Err(error)
            if error
                .as_database_error()
                .is_some_and(|error| error.code().as_deref() == Some("23503")) =>
        {
            appbase_error(
                StatusCode::CONFLICT,
                "iam_permission_in_use",
                "permission is still referenced",
            )
        }
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_permission_delete_failed",
            &error.to_string(),
        ),
    }
}

enum RolePermissionMutationError {
    NotFound,
    PermissionNotFound,
    PermissionRetired,
    AssignerForbidden(String),
    CrossOrganization,
    Conflict(&'static str, &'static str),
    Database(sqlx::Error),
}

impl From<sqlx::Error> for RolePermissionMutationError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

const ROLE_PERMISSION_ROLE_LOCK_SQL: &str = "SELECT id, status, standard, organization_id FROM iam_role \
     WHERE tenant_id = $1 AND (id = $2 OR code = $2) LIMIT 1 FOR UPDATE";
const ROLE_PERMISSION_PERMISSION_LOCK_SQL: &str =
    "SELECT id, code, COALESCE(status, 'active') AS status \
     FROM iam_permission WHERE id = $1 OR code = $1 LIMIT 1 FOR UPDATE";

async fn lock_role_for_permission_mutation(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    role_ref: &str,
    caller_organization_id: Option<&str>,
) -> Result<String, RolePermissionMutationError> {
    let role = sqlx::query(ROLE_PERMISSION_ROLE_LOCK_SQL)
        .bind(tenant_id)
        .bind(role_ref)
        .fetch_optional(&mut **tx)
        .await?;
    let Some(role) = role else {
        return Err(RolePermissionMutationError::NotFound);
    };
    let role_organization_id: String = role.get(3);
    if let Some((code, message)) = role_permission_mutation_denial(
        role.get::<String, _>(1).as_str(),
        role.get::<i32, _>(2),
        &role_organization_id,
    ) {
        return Err(RolePermissionMutationError::Conflict(code, message));
    }
    if !role_organization_visible(&role_organization_id, caller_organization_id) {
        return Err(RolePermissionMutationError::NotFound);
    }
    if !role_organization_manageable(&role_organization_id, caller_organization_id) {
        return Err(RolePermissionMutationError::CrossOrganization);
    }
    Ok(role.get(0))
}

async fn lock_permission_for_role_mutation(
    tx: &mut Transaction<'_, Postgres>,
    permission_ref: &str,
) -> Result<sqlx::postgres::PgRow, RolePermissionMutationError> {
    sqlx::query(ROLE_PERMISSION_PERMISSION_LOCK_SQL)
        .bind(permission_ref)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(RolePermissionMutationError::PermissionNotFound)
}

struct RolePermissionMutationOutput {
    rows_affected: u64,
    permission_id: String,
}

async fn execute_role_permission_mutation_with_audit<F>(
    pg: &PgPool,
    ctx: &WebRequestContext,
    action: &str,
    tenant_id: &str,
    role_id: &str,
    caller_organization_id: Option<&str>,
    mutate: F,
) -> Result<(String, RolePermissionMutationOutput), RolePermissionMutationError>
where
    F: for<'a> FnOnce(
        &'a mut Transaction<'_, Postgres>,
        String,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<RolePermissionMutationOutput, RolePermissionMutationError>>
                + Send
                + 'a,
        >,
    >,
{
    let mut tx = pg.begin().await?;
    let locked_role_id =
        lock_role_for_permission_mutation(&mut tx, tenant_id, role_id, caller_organization_id).await?;
    let mutation_result = mutate(&mut tx, locked_role_id.clone()).await?;
    if mutation_result.rows_affected > 0 {
        record_backend_mutation_audit_tx(
            &mut *tx,
            ctx,
            action,
            "iam_role_permission",
            &format!("{locked_role_id}:{}", mutation_result.permission_id),
            json!({
                "permissionId": mutation_result.permission_id,
                "roleId": locked_role_id,
            }),
        )
        .await
        .map_err(sqlx::Error::Protocol)?;
    }
    tx.commit().await?;
    Ok((locked_role_id, mutation_result))
}

fn role_permission_mutation_error_response(
    error: RolePermissionMutationError,
    failure_code: &str,
) -> Response {
    match error {
        RolePermissionMutationError::NotFound => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_role_not_found",
            "role not found",
        ),
        RolePermissionMutationError::PermissionNotFound => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_permission_not_found",
            "permission not found",
        ),
        RolePermissionMutationError::PermissionRetired => appbase_error(
            StatusCode::CONFLICT,
            "iam_permission_retired",
            "cannot grant retired permission to role",
        ),
        RolePermissionMutationError::AssignerForbidden(message) => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_role_permission_assigner_scope_exceeded",
            &message,
        ),
        RolePermissionMutationError::CrossOrganization => appbase_error(
            StatusCode::FORBIDDEN,
            "iam_role_cross_organization_forbidden",
            "roles of another organization cannot be modified here",
        ),
        RolePermissionMutationError::Conflict(code, message) => {
            appbase_error(StatusCode::CONFLICT, code, message)
        }
        RolePermissionMutationError::Database(error) => internal_handler_error(failure_code, error),
    }
}

fn validate_locked_role_permission(
    status: &str,
    code: &str,
    assigner_scope: &[String],
) -> Result<(), RolePermissionMutationError> {
    if status == "retired" {
        return Err(RolePermissionMutationError::PermissionRetired);
    }
    sdkwork_iam_bootstrap::ensure_permission_grant_within_assigner_scope(assigner_scope, code)
        .map_err(RolePermissionMutationError::AssignerForbidden)
}

async fn create_role_permission(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(role_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let permission_ref = read_string_field(
        &body,
        &[
            "permissionId",
            "permission_id",
            "permissionCode",
            "permission_code",
        ],
    );
    let Some(permission_ref) = permission_ref else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_permission_invalid",
            "permissionId or permissionCode is required",
        );
    };
    let assigner_scope = match crate::handlers::assigner_permission_scope(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };

    let id_insert = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    let tenant_id_insert = tenant_id.clone();
    let permission_id_insert = permission_ref.clone();
    let assigner_scope_insert = assigner_scope.clone();
    match execute_role_permission_mutation_with_audit(
        pg,
        &ctx,
        "iam_role_permission.create",
        &tenant_id,
        &role_id,
        role_binding_organization_id(&ctx).as_deref(),
        |tx, locked_role_id| Box::pin(async move {
            let permission =
                lock_permission_for_role_mutation(tx, &permission_id_insert).await?;
            let permission_id: String = permission.get(0);
            let permission_code: String = permission.get(1);
            validate_locked_role_permission(
                permission.get::<String, _>(2).as_str(),
                &permission_code,
                &assigner_scope_insert,
            )?;
            let result = sqlx::query(
                "INSERT INTO iam_role_permission (id, tenant_id, role_id, permission_id, created_at) \
                 VALUES ($1, $2, $3, $4, $5) ON CONFLICT (tenant_id, role_id, permission_id) DO NOTHING",
            )
            .bind(id_insert)
            .bind(tenant_id_insert)
            .bind(locked_role_id)
            .bind(&permission_id)
            .bind(now)
            .execute(&mut **tx)
            .await
            .map_err(RolePermissionMutationError::Database)?;
            Ok(RolePermissionMutationOutput {
                rows_affected: result.rows_affected(),
                permission_id,
            })
        }),
    )
    .await
    {
        Ok((locked_role_id, result)) => {
            let permission_id = result.permission_id;
            appbase_created(json!({ "permissionId": permission_id, "roleId": locked_role_id }))
        }
        Err(error) => role_permission_mutation_error_response(error, "iam_role_permission_create_failed"),
    }
}

async fn delete_role_permission(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((role_id, permission_id)): Path<(String, String)>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let tenant_id_delete = tenant_id.clone();
    let permission_id_delete = permission_id.clone();
    match execute_role_permission_mutation_with_audit(
        pg,
        &ctx,
        "iam_role_permission.delete",
        &tenant_id,
        &role_id,
        role_binding_organization_id(&ctx).as_deref(),
        |tx, locked_role_id| Box::pin(async move {
            let permission = lock_permission_for_role_mutation(tx, &permission_id_delete).await?;
            let permission_id: String = permission.get(0);
            let result = sqlx::query(
                "DELETE FROM iam_role_permission WHERE tenant_id = $1 AND role_id = $2 AND permission_id = $3",
            )
            .bind(tenant_id_delete)
            .bind(locked_role_id)
            .bind(&permission_id)
            .execute(&mut **tx)
            .await
            .map_err(RolePermissionMutationError::Database)?;
            Ok(RolePermissionMutationOutput {
                rows_affected: result.rows_affected(),
                permission_id,
            })
        }),
    )
    .await
    {
        Ok((_, result)) if result.rows_affected > 0 => StatusCode::NO_CONTENT.into_response(),
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_role_permission_not_found",
            "role permission not found",
        ),
        Err(error) => role_permission_mutation_error_response(error, "iam_role_permission_delete_failed"),
    }
}

async fn list_policies(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    match list_tenant_rows(
        pg,
        &tenant_id,
        "iam_policy",
        "id, tenant_id, code, name, policy_json, status, created_at, updated_at",
        "name, id",
        &params,
        list_search_pattern(&query),
        &["code", "name"],
        &[],
    )
    .await
    {
        Ok(rows) => appbase_ok(page_json_from_rows(rows, &params, policy_row_to_json)),
        Err(error) => internal_handler_error("iam_policies_list_failed", error),
    }
}

async fn retrieve_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(policy_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    match retrieve_tenant_row(
        pg,
        &tenant_id,
        "iam_policy",
        "id, tenant_id, code, name, policy_json, status, created_at, updated_at",
        &policy_id,
    )
    .await
    {
        Ok(Some(row)) => appbase_ok(policy_row_to_json(&row)),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_policy_not_found",
            "policy not found",
        ),
        Err(error) => internal_handler_error("iam_policy_retrieve_failed", error),
    }
}

async fn create_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let code = read_string_field(&body, &["code"]);
    let name = read_string_field(&body, &["name"]);
    if code.as_deref().unwrap_or("").is_empty() || name.as_deref().unwrap_or("").is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_policy_invalid",
            "code and name are required",
        );
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    let policy_json = read_policy_json(&body).unwrap_or_else(|| "{}".to_owned());
    let id_insert = id.clone();
    let tenant_id_insert = tenant_id.clone();
    let code_insert = code.as_ref().expect("validated").clone();
    let name_insert = name.as_ref().expect("validated").clone();
    let policy_json_insert = policy_json.clone();
    match directory_create_with_audit_typed(
        pg,
        &ctx,
        "iam_policy",
        id.clone(),
        json!({ "code": code, "name": name }),
        |tx| Box::pin(async move {
            sqlx::query(
                "INSERT INTO iam_policy (id, tenant_id, code, name, policy_json, status, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, 'active', $6, $6)",
            )
            .bind(id_insert)
            .bind(tenant_id_insert)
            .bind(code_insert)
            .bind(name_insert)
            .bind(policy_json_insert)
            .bind(now)
            .execute(&mut **tx)
            .await
            .map(|_| ())
        }),
    )
    .await
    {
        Ok(_) => retrieve_policy(State(state), ctx, Path(id)).await,
        Err(error) => match unique_violation_detail(&error, "a policy with this code already exists") {
            Some(detail) => appbase_error(StatusCode::CONFLICT, "iam_policy_code_conflict", &detail),
            None => internal_handler_error("iam_policy_create_failed", error),
        },
    }
}

async fn update_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(policy_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let mut assignments = patch_fields(&body);
    if let Some(policy_json) = read_policy_json(&body) {
        assignments.retain(|(column, _)| column != "policy_json");
        assignments.push(("policy_json".to_owned(), PatchValue::Text(policy_json)));
    }
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));
    match patch_directory_row(pg, &ctx, &tenant_id, "iam_policy", &policy_id, &assignments).await {
        Ok(true) => retrieve_policy(State(state), ctx, Path(policy_id)).await,
        Ok(false) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_policy_not_found",
            "policy not found",
        ),
        Err(error) => internal_handler_error("iam_policy_update_failed", error),
    }
}

async fn delete_policy(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(policy_id): Path<String>,
) -> Response {
    soft_delete(
        &state,
        &ctx,
        "iam_policy",
        &policy_id,
        "iam_policy_not_found",
        "iam_policy_delete_failed",
    )
    .await
}

/// Whether the tenant already owns an organization with this code.
///
/// `iam_organization_tenant_id_code_key` spans every status, so a disabled
/// organization still reserves its code.
async fn organization_code_exists(
    pg: &PgPool,
    tenant_id: &str,
    code: &str,
) -> Result<bool, sqlx::Error> {
    let existing: Option<i32> = sqlx::query_scalar(
        "SELECT 1 FROM iam_organization WHERE tenant_id = $1 AND code = $2 LIMIT 1",
    )
    .bind(tenant_id)
    .bind(code)
    .fetch_optional(pg)
    .await?;
    Ok(existing.is_some())
}

fn organization_code_conflict_response() -> Response {
    appbase_error(
        StatusCode::CONFLICT,
        "iam_organization_code_conflict",
        "an organization with this code already exists",
    )
}

/// Grants the organization creator an `owner` membership inside the create
/// transaction.
///
/// The organization directory is membership-scoped on the app surface: the
/// console lists `GET /app/v3/api/iam/organizations` through the caller's
/// active memberships, and a tenant-scoped session contributes no organization
/// ids of its own. Without this row a freshly created organization is stored
/// but listed as empty, so the operator cannot reach the record they just made.
///
/// The insert is idempotent on the `(tenant_id, organization_id, user_id,
/// membership_kind)` key so a retried create never fails on the membership.
async fn ensure_creator_organization_membership_tx(
    tx: &mut sqlx::PgConnection,
    tenant_id: &str,
    organization_id: &str,
    user_id: &str,
    now: &str,
) -> Result<(), sqlx::Error> {
    // Skip a principal that has no `iam_user` row in this tenant. The membership
    // table owns a composite FK to `iam_user(tenant_id, id)`, so such a caller
    // could not be granted a membership at all; the organization create itself
    // must not fail because of it (a service principal can legitimately create
    // organizations without a human membership).
    let creator_exists: Option<i32> = sqlx::query_scalar(
        "SELECT 1 FROM iam_user WHERE tenant_id = $1 AND id = $2 LIMIT 1",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    if creator_exists.is_none() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO iam_organization_membership \
         (id, tenant_id, organization_id, user_id, membership_kind, is_primary, status, \
          joined_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'owner', 1, 'active', $5, $5, $5) \
         ON CONFLICT (tenant_id, organization_id, user_id, membership_kind) DO NOTHING",
    )
    .bind(sdkwork_iam_bootstrap::new_iam_snowflake_id())
    .bind(tenant_id)
    .bind(organization_id)
    .bind(user_id)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map(|_| ())
}

async fn create_organization(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let code = read_string_field(&body, &["code"]);
    let name = read_string_field(&body, &["name"]);
    if code.as_deref().unwrap_or("").is_empty() || name.as_deref().unwrap_or("").is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_organization_invalid",
            "code and name are required",
        );
    }
    let organization_kind = match read_organization_kind(&body) {
        Ok(kind) => kind.unwrap_or_else(|| "enterprise".to_owned()),
        Err(response) => return response,
    };
    let logo_snapshot = match read_logo_snapshot(&body) {
        Ok(snapshot) => snapshot,
        Err(response) => return response,
    };
    // Canonical snowflake organization id (SUBJECT_ID_SPEC / IAM_SPEC
    // §5.2): the same numeric minting as tenant and user ids, so the
    // organization claim maps straight onto BIGINT subject scopes.
    let id = sdkwork_iam_bootstrap::new_iam_organization_id();
    let now = Utc::now().to_rfc3339();
    let path = format!("/{}", code.as_ref().expect("validated"));
    // Answer a repeat submit or client retry before opening the transaction.
    // The unique key stays the authority for a concurrent create that commits
    // between this lookup and the INSERT (classified below).
    match organization_code_exists(pg, &tenant_id, code.as_deref().expect("validated")).await {
        Ok(true) => return organization_code_conflict_response(),
        Ok(false) => {}
        Err(error) => return internal_handler_error("iam_organization_create_failed", error),
    }
    let parent_organization_id =
        read_string_field(&body, &["parentOrganizationId", "parent_organization_id"]);
    let organization_category =
        read_string_field(&body, &["organizationCategory", "organization_category"]);
    let industry_category = read_string_field(&body, &["industryCategory", "industry_category"]);
    let description = read_string_field(&body, &["description"]);
    let contact_phone = read_string_field(&body, &["contactPhone", "contact_phone"]);
    let contact_email = read_string_field(&body, &["contactEmail", "contact_email"]);
    let address = read_string_field(&body, &["address"]);
    let mut tx = match pg.begin().await {
        Ok(transaction) => transaction,
        Err(error) => {
            return internal_handler_error("iam_organization_create_failed", error);
        }
    };
    if let Err(error) = sqlx::query(
        "INSERT INTO iam_organization \
         (id, tenant_id, parent_organization_id, code, name, organization_kind, tenant_boundary_kind, \
          data_boundary_kind, verification_status, path, logo_resource_snapshot, organization_category, \
          industry_category, description, contact_phone, contact_email, address, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'shared', 'organization', 'unverified', $7, $8, $9, $10, $11, $12, $13, $14, 'active', $15, $15)",
    )
    .bind(&id)
    .bind(&tenant_id)
    .bind(&parent_organization_id)
    .bind(code.as_ref().expect("validated"))
    .bind(name.as_ref().expect("validated"))
    .bind(&organization_kind)
    .bind(&path)
    .bind(&logo_snapshot)
    .bind(&organization_category)
    .bind(&industry_category)
    .bind(&description)
    .bind(&contact_phone)
    .bind(&contact_email)
    .bind(&address)
    .bind(&now)
    .execute(&mut *tx)
    .await
    {
        let _ = tx.rollback().await;
        // A concurrent create of the same code committed after the lookup
        // above; the unique key still decides, and the caller still owns it.
        if let Some(detail) =
            unique_violation_detail(&error, "an organization with this code already exists")
        {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_organization_code_conflict",
                &detail,
            );
        }
        return internal_handler_error("iam_organization_create_failed", error);
    }
    if let Err(error) = sqlx::query(
        "INSERT INTO iam_organization_closure \
         (id, tenant_id, ancestor_organization_id, descendant_organization_id, depth, created_at) \
         VALUES ($1, $2, $3, $3, 0, $4)",
    )
    .bind(sdkwork_iam_bootstrap::new_iam_snowflake_id())
    .bind(&tenant_id)
    .bind(&id)
    .bind(&now)
    .execute(&mut *tx)
    .await
    {
        let _ = tx.rollback().await;
        return internal_handler_error("iam_organization_create_failed", error);
    }
    if let Some(parent_id) = parent_organization_id.as_deref() {
        let ancestors = match sqlx::query(
            "SELECT ancestor_organization_id, depth \
             FROM iam_organization_closure \
             WHERE tenant_id = $1 AND descendant_organization_id = $2 \
             ORDER BY depth DESC",
        )
        .bind(&tenant_id)
        .bind(parent_id)
        .fetch_all(&mut *tx)
        .await
        {
            Ok(rows) => rows,
            Err(error) => {
                let _ = tx.rollback().await;
                return internal_handler_error("iam_organization_create_failed", error);
            }
        };
        for ancestor in ancestors {
            let ancestor_id: String = ancestor.get(0);
            let parent_depth: i32 = ancestor.get(1);
            if let Err(error) = sqlx::query(
                "INSERT INTO iam_organization_closure \
                 (id, tenant_id, ancestor_organization_id, descendant_organization_id, depth, created_at) \
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(sdkwork_iam_bootstrap::new_iam_snowflake_id())
            .bind(&tenant_id)
            .bind(ancestor_id)
            .bind(&id)
            .bind(parent_depth + 1)
            .bind(&now)
            .execute(&mut *tx)
            .await
            {
                let _ = tx.rollback().await;
                return internal_handler_error("iam_organization_create_failed", error);
            }
        }
    }
    // The creator must become the organization's owner in the same transaction.
    // `GET /app/v3/api/iam/organizations` scopes its rows to the caller's active
    // memberships (a tenant-scoped session contributes no organization ids of
    // its own), so an organization created without a membership row is stored
    // but invisible to the operator who created it.
    if let Some(creator_user_id) = actor_user_id_from_context(&ctx) {
        if let Err(error) = ensure_creator_organization_membership_tx(
            &mut tx,
            &tenant_id,
            &id,
            &creator_user_id,
            &now,
        )
        .await
        {
            let _ = tx.rollback().await;
            return internal_handler_error("iam_organization_create_failed", error);
        }
    }
    // Every new organization starts with its own standard-role resources
    // cloned from the tenant templates, in the same transaction, so the
    // organization is fully administrable the moment creation commits.
    if let Err(error) = initialize_organization_resources_tx(&mut tx, &tenant_id, &id, &now).await {
        let _ = tx.rollback().await;
        return internal_handler_error("iam_organization_create_failed", error);
    }
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_organization.create",
        "iam_organization",
        &id,
        json!({ "code": code }),
    )
    .await
    {
        let _ = tx.rollback().await;
        return appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_organization_create_failed",
            &error,
        );
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_organization_create_failed", error);
    }
    match fetch_organization_row(pg, &tenant_id, &id).await {
        Ok(Some(row)) => appbase_ok(organization_row_to_json(&row)),
        _ => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_organization_create_failed",
            "organization created but could not be loaded",
        ),
    }
}

async fn retrieve_organization(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(organization_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    match fetch_organization_row(pg, &tenant_id, &organization_id).await {
        Ok(Some(row)) => appbase_ok(organization_row_to_json(&row)),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_organization_not_found",
            "organization not found",
        ),
        Err(error) => internal_handler_error("iam_organization_retrieve_failed", error),
    }
}

/// Column allowlist accepted by organizations.update. Kept organization-
/// specific (instead of the shared `patch_fields`) so a stray logo or parent
/// field on a department/membership update can never reach a foreign table.
fn organization_patch_fields(body: &Value) -> Result<Vec<(String, PatchValue)>, Response> {
    let mut assignments = Vec::new();
    // Required identifiers never clear; an absent or empty value leaves them
    // untouched.
    for (column, keys) in [
        ("name", ["name"].as_slice()),
        ("code", ["code"].as_slice()),
        ("status", ["status"].as_slice()),
    ] {
        if let Some(value) = read_string_field(body, keys) {
            assignments.push((column.to_owned(), PatchValue::Text(value)));
        }
    }
    // Nullable profile columns accept an explicit empty string as "clear it".
    for (column, keys) in [
        (
            "organization_category",
            ["organizationCategory", "organization_category"].as_slice(),
        ),
        (
            "industry_category",
            ["industryCategory", "industry_category"].as_slice(),
        ),
        ("description", ["description"].as_slice()),
        (
            "contact_phone",
            ["contactPhone", "contact_phone"].as_slice(),
        ),
        (
            "contact_email",
            ["contactEmail", "contact_email"].as_slice(),
        ),
        ("address", ["address"].as_slice()),
    ] {
        if let Some(value) = read_patch_text(body, keys) {
            assignments.push((
                column.to_owned(),
                value.map_or(PatchValue::NullText, PatchValue::Text),
            ));
        }
    }
    if let Some(kind) = read_organization_kind(body)? {
        assignments.push(("organization_kind".to_owned(), PatchValue::Text(kind)));
    }
    // An explicit `logo: null` (with no delivery URL) is the console's
    // "remove the logo" request. An omitted key still means "leave the
    // snapshot unchanged", but the removal must clear the column instead of
    // being dropped like an absent field — otherwise the shared upload
    // component's remove affordance would silently do nothing.
    let clears_logo = body.get("logo").map(Value::is_null).unwrap_or(false)
        && read_string_field(body, &["logoUrl", "logo_url"]).is_none();
    if clears_logo {
        assignments.push(("logo_resource_snapshot".to_owned(), PatchValue::NullText));
    } else if let Some(snapshot) = read_logo_snapshot(body)? {
        assignments.push((
            "logo_resource_snapshot".to_owned(),
            PatchValue::Text(snapshot),
        ));
    }
    Ok(assignments)
}

/// Reads the parent-move request from an organizations.update body:
/// `Ok(None)` — key absent, parent unchanged; `Ok(Some(None))` — clear the
/// parent (move to root); `Ok(Some(Some(id)))` — re-parent under `id`.
fn read_parent_move_request(body: &Value) -> Result<Option<Option<String>>, Response> {
    let Some(value) = body
        .get("parentOrganizationId")
        .or_else(|| body.get("parent_organization_id"))
    else {
        return Ok(None);
    };
    let parent = match value {
        Value::Null => None,
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }
        _ => {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_organization_invalid_parent",
                "parentOrganizationId must be a string",
            ))
        }
    };
    Ok(Some(parent))
}

/// Applies a parent move inside the caller's transaction: validates the new
/// parent (exists, not self, not a descendant of the moved node) and rebuilds
/// the `iam_organization_closure` links that cross the moved subtree's
/// boundary. Intrinsic links inside the subtree stay untouched; links to
/// external ancestors are deleted and re-created through the new parent
/// chain. Returns the parent id to persist (`None` = root) so the caller can
/// add it to the column patch.
async fn apply_organization_parent_move(
    tx: &mut sqlx::postgres::PgConnection,
    tenant_id: &str,
    organization_id: &str,
    request: Option<String>,
) -> Result<Option<String>, Response> {
    if let Some(parent_id) = &request {
        if parent_id == organization_id {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_organization_parent_cycle",
                "an organization cannot be its own parent",
            ));
        }
        let exists: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM iam_organization WHERE tenant_id = $1 AND id = $2 AND status = 'active'",
        )
        .bind(tenant_id)
        .bind(parent_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| internal_handler_error("iam_organization_update_failed", error))?;
        if exists.is_none() {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_organization_parent_not_found",
                "parentOrganizationId does not reference an active organization in this tenant",
            ));
        }
        let descendant: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM iam_organization_closure \
             WHERE tenant_id = $1 AND ancestor_organization_id = $2 AND descendant_organization_id = $3",
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(parent_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| internal_handler_error("iam_organization_update_failed", error))?;
        if descendant.is_some() {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_organization_parent_cycle",
                "parentOrganizationId is a descendant of the organization",
            ));
        }
    }

    // Skip the rebuild when the parent is unchanged; the edit form always
    // submits the current parent, so this keeps no-op saves cheap.
    let current_parent: Option<Option<String>> = sqlx::query_scalar(
        "SELECT parent_organization_id FROM iam_organization WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| internal_handler_error("iam_organization_update_failed", error))?;
    if current_parent.is_none() {
        // Unknown organization: let the column patch report not_found.
        return Ok(request);
    }
    let normalized_request = request.clone().filter(|value| !value.is_empty());
    if current_parent.expect("checked") == normalized_request {
        return Ok(request);
    }

    let tree_limit = sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES + 1;
    let subtree: Vec<(String, i32)> = sqlx::query_as(
        "SELECT descendant_organization_id, depth FROM iam_organization_closure \
         WHERE tenant_id = $1 AND ancestor_organization_id = $2 ORDER BY depth LIMIT $3",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(tree_limit)
    .fetch_all(&mut *tx)
    .await
    .map_err(|error| internal_handler_error("iam_organization_update_failed", error))?;
    if subtree.len() > sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES as usize {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_organizations_tree_too_large",
            "organization subtree exceeds configured node limit",
        ));
    }

    sqlx::query(
        "DELETE FROM iam_organization_closure \
         WHERE tenant_id = $1 \
           AND descendant_organization_id IN (\
             SELECT descendant_organization_id FROM iam_organization_closure \
             WHERE tenant_id = $1 AND ancestor_organization_id = $2) \
           AND ancestor_organization_id NOT IN (\
             SELECT descendant_organization_id FROM iam_organization_closure \
             WHERE tenant_id = $1 AND ancestor_organization_id = $2)",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| internal_handler_error("iam_organization_update_failed", error))?;

    if let Some(parent_id) = &normalized_request {
        // The closure rows under the new parent include the parent itself at
        // depth 0, so this covers both the direct link and every ancestor.
        let ancestors: Vec<(String, i32)> = sqlx::query_as(
            "SELECT ancestor_organization_id, depth FROM iam_organization_closure \
             WHERE tenant_id = $1 AND descendant_organization_id = $2 ORDER BY depth",
        )
        .bind(tenant_id)
        .bind(parent_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| internal_handler_error("iam_organization_update_failed", error))?;
        let now = Utc::now().to_rfc3339();
        for (ancestor_id, ancestor_depth) in ancestors {
            for (descendant_id, descendant_depth) in &subtree {
                sqlx::query(
                    "INSERT INTO iam_organization_closure \
                     (id, tenant_id, ancestor_organization_id, descendant_organization_id, depth, created_at) \
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(sdkwork_iam_bootstrap::new_iam_snowflake_id())
                .bind(tenant_id)
                .bind(&ancestor_id)
                .bind(descendant_id)
                .bind(ancestor_depth + 1 + descendant_depth)
                .bind(&now)
                .execute(&mut *tx)
                .await
                .map_err(|error| internal_handler_error("iam_organization_update_failed", error))?;
            }
        }
    }
    Ok(normalized_request)
}

async fn update_organization(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(organization_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let mut assignments = match organization_patch_fields(&body) {
        Ok(assignments) => assignments,
        Err(response) => return response,
    };
    let parent_request = match read_parent_move_request(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let parent_key_present = parent_request.is_some();
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));
    let mut tx = match pg.begin().await {
        Ok(transaction) => transaction,
        Err(error) => return internal_handler_error("iam_organization_update_failed", error),
    };
    let moved_parent = match apply_organization_parent_move(
        &mut *tx,
        &tenant_id,
        &organization_id,
        parent_request.flatten(),
    )
    .await
    {
        Ok(parent) => parent,
        Err(response) => {
            let _ = tx.rollback().await;
            return response;
        }
    };
    if parent_key_present {
        assignments.push((
            "parent_organization_id".to_owned(),
            moved_parent.map_or(PatchValue::NullText, PatchValue::Text),
        ));
    }
    match patch_tenant_row_tx(
        &mut *tx,
        &tenant_id,
        "iam_organization",
        &organization_id,
        &assignments,
    )
    .await
    {
        Ok(true) => {}
        Ok(false) => {
            let _ = tx.rollback().await;
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_organization_not_found",
                "organization not found",
            );
        }
        Err(error) => {
            let _ = tx.rollback().await;
            return internal_handler_error("iam_organization_update_failed", error);
        }
    }
    // Disabling an organization revokes its live sessions in the same
    // transaction: a suspended organization must not keep working through
    // already-issued organization sessions until their natural expiry.
    let disables_organization = assignments.iter().any(|(column, value)| {
        column == "status" && matches!(value, PatchValue::Text(status) if status != "active")
    });
    if disables_organization {
        let now = Utc::now().to_rfc3339();
        if let Err(error) = sqlx::query(
            "UPDATE iam_session SET revoked_at = $3, updated_at = $3 \
             WHERE tenant_id = $1 AND organization_id = $2 AND revoked_at IS NULL",
        )
        .bind(&tenant_id)
        .bind(&organization_id)
        .bind(&now)
        .execute(&mut *tx)
        .await
        {
            let _ = tx.rollback().await;
            return internal_handler_error("iam_organization_update_failed", error);
        }
    }
    let audit_detail = json!({
        "updatedFields": assignments
            .iter()
            .map(|(column, _)| column.as_str())
            .filter(|column| *column != "updated_at")
            .collect::<Vec<_>>(),
    });
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_organization.update",
        "iam_organization",
        &organization_id,
        audit_detail,
    )
    .await
    {
        let _ = tx.rollback().await;
        return appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_organization_update_failed",
            &error,
        );
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_organization_update_failed", error);
    }
    match fetch_organization_row(pg, &tenant_id, &organization_id).await {
        Ok(Some(row)) => appbase_ok(organization_row_to_json(&row)),
        _ => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_organization_update_failed",
            "organization updated but could not be loaded",
        ),
    }
}

async fn delete_organization(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(organization_id): Path<String>,
) -> Response {
    soft_delete(
        &state,
        &ctx,
        "iam_organization",
        &organization_id,
        "iam_organization_not_found",
        "iam_organization_delete_failed",
    )
    .await
}

async fn organizations_tree(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let tree_limit = sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES + 1;
    match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, code, name, status, organization_kind, parent_organization_id, \
         {ORGANIZATION_PROFILE_COLUMNS} \
         FROM iam_organization WHERE tenant_id = $1 AND status = 'active' ORDER BY name, id LIMIT $2"
    ))).bind(&tenant_id).bind(tree_limit).fetch_all(pg).await {
        Ok(rows) => {
            if rows.len() > sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES as usize {
                return appbase_error(StatusCode::BAD_REQUEST, "iam_organizations_tree_too_large", "organization tree exceeds configured node limit");
            }
            appbase_ok(tree_resource_json(nest_tree(rows.iter().map(organization_row_to_json).collect(), "id", "parentOrganizationId")))
        },
        Err(error) => internal_handler_error("iam_organizations_tree_failed", error),
    }
}

async fn create_organization_membership(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let organization_id = match guard_organization_scope(
        &ctx,
        read_string_field(&body, &["organizationId", "organization_id"])
            .or_else(|| organization_id_from_context(&ctx)),
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user_id = read_string_field(&body, &["userId", "user_id"]);
    if organization_id.as_deref().unwrap_or("").is_empty()
        || user_id.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_membership_invalid",
            "organizationId and userId are required",
        );
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    let organization_id = organization_id.expect("validated");
    let user_id = user_id.expect("validated");
    let membership_kind = read_string_field(&body, &["membershipKind", "membership_kind"])
        .unwrap_or_else(|| "employee".to_owned());
    // An organization session may only manage its own organization, and
    // membership kind is server-controlled: `owner` is reachable only
    // through the ownership-transfer appointment flow, never by creating
    // a membership row with a client-chosen kind.
    if let Err(response) =
        crate::handlers::ensure_session_organization_matches(&ctx, &organization_id)
    {
        return response;
    }
    if membership_kind == "owner" {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_membership_kind_invalid",
            "owner memberships are created through the ownership transfer flow",
        );
    }
    if !matches!(membership_kind.as_str(), "member" | "employee" | "admin") {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_membership_kind_invalid",
            "membershipKind must be member, employee, or admin",
        );
    }

    // "Already a member" is a property of the *person in the organization*, not
    // of the membership kind. The table's unique key is
    // `(tenant_id, organization_id, user_id, membership_kind)`, so relying on it
    // alone let a second screen or a different `membershipKind` create a second
    // active membership for the same person in the same organization — which then
    // made every roster and assignment path see them twice. Check the identity
    // before inserting so the answer is a 409 that names the real situation.
    // Only stable columns are referenced: `is_deleted` exists in some deployed
    // schemas but not in the baseline this module ships, and a presence check
    // that depends on it turns a duplicate join into a 500 on those databases.
    let existing_membership: Option<String> = match sqlx::query_scalar(
        "SELECT id FROM iam_organization_membership \
         WHERE tenant_id = $1 AND organization_id = $2 AND user_id = $3 \
           AND status = 'active' \
         LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&organization_id)
    .bind(&user_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => return internal_handler_error("iam_membership_create_failed", error),
    };
    if let Some(existing_membership) = existing_membership {
        // Idempotent for the caller: the picker learns the membership it was about
        // to create already exists, and can carry on to the department assignment.
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_membership_already_exists",
            &format!("this user is already a member of the organization ({existing_membership})"),
        );
    }

    let tenant_id_insert = tenant_id.clone();
    let organization_id_insert = organization_id.clone();
    let user_id_insert = user_id.clone();
    let membership_kind_insert = membership_kind.clone();
    let id_insert = id.clone();
    match directory_create_with_audit_typed(
        pg,
        &ctx,
        "iam_organization_membership",
        id.clone(),
        json!({ "organizationId": organization_id, "userId": user_id }),
        |tx| Box::pin(async move {
            sqlx::query("INSERT INTO iam_organization_membership (id, tenant_id, organization_id, user_id, membership_kind, status, joined_at, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, 'active', $6, $6, $6)")
                .bind(id_insert)
                .bind(tenant_id_insert)
                .bind(organization_id_insert)
                .bind(user_id_insert)
                .bind(membership_kind_insert)
                .bind(now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
        }),
    )
    .await
    {
        Ok(()) => appbase_ok(json!({ "membershipId": id })),
        // Joining an organization the person already belongs to is an expected
        // outcome of the member picker (a retry, a double click, another tab),
        // not a server fault. Reporting it as 500 / 50001 left the console with
        // nothing to say beyond "operation failed".
        Err(error) => match unique_violation_detail(
            &error,
            "this user is already a member of the organization",
        ) {
            Some(detail) => appbase_error(
                StatusCode::CONFLICT,
                "iam_membership_already_exists",
                &detail,
            ),
            // The user foreign key is the only place an unknown `userId` is
            // rejected. It is a missing referent (`404`), not an internal fault:
            // the framework maps the `_not_found` code accordingly.
            None => match foreign_key_violation_detail(
                &error,
                "the referenced user does not exist in this tenant",
            ) {
                Some(detail) => appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_membership_user_not_found",
                    &detail,
                ),
                None => internal_handler_error("iam_membership_create_failed", error),
            },
        },
    }
}

/// Reads a `jsonb_agg(...)::text` projection into a JSON array, tolerating a
/// NULL aggregate (member without departments/positions/roles).
fn json_array_column(row: &sqlx::postgres::PgRow, index: usize) -> Value {
    row.get::<Option<String>, _>(index)
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(Value::is_array)
        .unwrap_or_else(|| json!([]))
}

/// Personnel-management roster: one page of organization members joined with
/// their departments, positions, and active role bindings. This is the read
/// model behind the "人员管理" member table; it keeps the join server-side so the
/// console never assembles N+1 cross-product views.
async fn organization_membership_roster(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let organization_id = optional_query_value(&query, "organization_id")
        .or_else(|| organization_id_from_context(&ctx));
    let Some(organization_id) = organization_id else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_organization_required",
            "organization_id is required for the member roster",
        );
    };
    if let Some(context_organization_id) =
        organization_id_from_context(&ctx).filter(|value| !value.is_empty() && value != "0")
    {
        if context_organization_id != organization_id {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_organization_scope_forbidden",
                "the requested organization is outside the authenticated organization scope",
            );
        }
    }
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    let now = Utc::now().to_rfc3339();

    // Data scope (G3): the permission check already let the caller read; this
    // narrows *which* members. Callers without a matching allow binding resolve
    // to SelfOnly (fail-closed). Legacy `scope` bindings inherit their own scope
    // inside resolve_principal_data_scope.
    let caller_user_id = match actor_user_id_from_context(&ctx) {
        Some(value) => value,
        None => {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_member_roster_session_required",
                "a signed-in user is required for the member roster",
            );
        }
    };
    let data_scope = match sdkwork_iam_bootstrap::rbac_scope::resolve_principal_data_scope(
        pg,
        &tenant_id,
        &caller_user_id,
        "iam.memberships.read",
        &organization_id,
    )
    .await
    {
        Ok(scope) => scope,
        Err(error) => return internal_handler_error("iam_member_roster_failed", error),
    };
    let department_scope_ids: Vec<String> = if matches!(
        data_scope,
        sdkwork_iam_bootstrap::rbac_scope::DataScope::Department
            | sdkwork_iam_bootstrap::rbac_scope::DataScope::DepartmentAndChildren
    ) {
        let rows: Result<Vec<String>, sqlx::Error> = sqlx::query_scalar(
            "SELECT DISTINCT b.scope_id FROM iam_role_binding b \
             JOIN iam_role_permission rp ON rp.tenant_id = b.tenant_id AND rp.role_id = b.role_id \
             JOIN iam_permission p ON p.id = rp.permission_id \
              WHERE b.tenant_id = $1 AND b.status = 'active' AND b.effect = 'allow' \
              AND b.organization_id = $3 AND b.scope_kind = 'department' \
              AND EXISTS ( \
                SELECT 1 FROM iam_department_assignment da \
                JOIN iam_department d ON d.tenant_id = da.tenant_id \
                  AND d.organization_id = da.organization_id AND d.id = da.department_id \
                  AND d.status = 'active' \
                WHERE da.tenant_id = $1 AND da.organization_id = $3 \
                  AND da.user_id = $2 AND da.department_id = b.scope_id \
                  AND da.status = 'active' \
                  AND EXISTS ( \
                    SELECT 1 FROM iam_organization_membership dm \
                    WHERE dm.tenant_id = da.tenant_id \
                      AND dm.id = da.organization_membership_id \
                      AND dm.organization_id = $3 AND dm.user_id = $2 \
                      AND dm.status = 'active')) \
              AND p.code = 'iam.memberships.read' \
               AND ((b.principal_kind = 'user' AND b.principal_id = $2 \
                    AND EXISTS ( \
                      SELECT 1 FROM iam_organization_membership m \
                      WHERE m.tenant_id = $1 AND m.organization_id = $3 \
                        AND m.user_id = $2 AND m.status = 'active')) \
                    OR (b.principal_kind = 'organization_membership' \
                        AND b.principal_id IN ( \
                          SELECT m.id FROM iam_organization_membership m \
                          WHERE m.tenant_id = $1 AND m.organization_id = $3 \
                            AND m.user_id = $2 AND m.status = 'active'))) \
               AND (b.effective_from IS NULL OR b.effective_from = '' \
                    OR b.effective_from::timestamptz <= now()) \
               AND (b.effective_to IS NULL OR b.effective_to = '' \
                    OR b.effective_to::timestamptz > now())",
        )
        .bind(&tenant_id)
        .bind(&caller_user_id)
        .bind(&organization_id)
        .fetch_all(pg)
        .await;
        match rows {
            Ok(rows) => rows,
            Err(error) => return internal_handler_error("iam_member_roster_failed", error),
        }
    } else {
        Vec::new()
    };
    let scope_kind: Option<&str> = match data_scope {
        sdkwork_iam_bootstrap::rbac_scope::DataScope::Tenant => None,
        sdkwork_iam_bootstrap::rbac_scope::DataScope::Organization => Some("organization"),
        sdkwork_iam_bootstrap::rbac_scope::DataScope::SelfOnly => Some("self"),
        sdkwork_iam_bootstrap::rbac_scope::DataScope::Department => Some("department"),
        sdkwork_iam_bootstrap::rbac_scope::DataScope::DepartmentAndChildren => {
            Some("department_and_children")
        }
    };

    let department_ids: Option<Vec<String>> = match optional_query_value(&query, "department_id") {
        None => None,
        Some(department_id) => {
            let include_descendants = query
                .get("include_descendants")
                .map(|value| value != "false")
                .unwrap_or(true);
            if !include_descendants {
                Some(vec![department_id])
            } else {
                let rows: Result<Vec<String>, sqlx::Error> = sqlx::query_scalar(
                    "SELECT descendant_department_id FROM iam_department_closure \
                     WHERE tenant_id = $1 AND organization_id = $2 AND ancestor_department_id = $3",
                )
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&department_id)
                .fetch_all(pg)
                .await;
                match rows {
                    Ok(mut rows) if !rows.is_empty() => {
                        // The closure may not contain the department itself
                        // for legacy rows, so the selected department is
                        // always added (parity with department assignments).
                        if !rows.iter().any(|value| value == &department_id) {
                            rows.push(department_id.to_owned());
                        }
                        Some(rows)
                    }
                    Ok(_) => Some(vec![department_id]),
                    Err(error) => return internal_handler_error("iam_member_roster_failed", error),
                }
            }
        }
    };

    let status_filter = match optional_query_value(&query, "status") {
        Some(status)
            if status == "active"
                || status == "inactive"
                || status == "locked"
                || status == "all" => {
            if status == "all" {
                None
            } else {
                Some(status)
            }
        }
        Some(_) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_member_roster_status_invalid",
                "status must be one of active, inactive, locked, or all",
            );
        }
        None => None,
    };
    let user_id_filter = optional_query_value(&query, "user_id");
    let exclude_department_id = optional_query_value(&query, "exclude_department_id");
    let user_ids_filter = match optional_query_value(&query, "user_ids") {
        None => None,
        Some(raw) => {
            let mut ids: Vec<String> = Vec::new();
            for part in raw.split(',') {
                let id = part.trim();
                if id.is_empty() {
                    return appbase_error(
                        StatusCode::BAD_REQUEST,
                        "iam_member_roster_user_ids_invalid",
                        "user_ids must be a comma-separated list of user ids",
                    );
                }
                if ids.iter().any(|existing| existing.as_str() == id) {
                    continue;
                }
                if ids.len() >= 200 {
                    return appbase_error(
                        StatusCode::BAD_REQUEST,
                        "iam_member_roster_user_ids_invalid",
                        "user_ids accepts at most 200 user ids",
                    );
                }
                ids.push(id.to_owned());
            }
            Some(ids)
        }
    };

    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT m.id, m.tenant_id, m.organization_id, m.user_id, \
                COALESCE(NULLIF(m.display_name, ''), u.display_name) AS display_name, \
                m.employee_no, u.username, u.email, u.phone, m.membership_kind, m.status, \
                m.joined_at, m.is_primary, \
                dept.departments::text, pos.positions::text, bind.roles::text, \
                u.status, COALESCE(u.last_login_at, ''), \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
           FROM iam_organization_membership m \
           JOIN iam_user u ON u.id = m.user_id AND u.tenant_id = m.tenant_id \
           LEFT JOIN LATERAL ( \
                 SELECT jsonb_agg(jsonb_build_object( \
                            'assignmentId', da.id, 'departmentId', d.id, 'code', d.code, \
                            'name', d.name, 'isPrimary', da.is_primary = 1) \
                        ORDER BY da.is_primary DESC, d.sort_order, d.name) AS departments \
                   FROM iam_department_assignment da \
                   JOIN iam_department d ON d.id = da.department_id \
                    AND d.tenant_id = da.tenant_id AND d.organization_id = da.organization_id \
                  WHERE da.tenant_id = m.tenant_id AND da.organization_id = m.organization_id \
                    AND da.organization_membership_id = m.id AND da.status = 'active') dept ON TRUE \
           LEFT JOIN LATERAL ( \
                 SELECT jsonb_agg(jsonb_build_object( \
                            'positionId', p.id, 'code', p.code, 'name', p.name, \
                            'departmentId', da.department_id, 'isPrimary', pa.is_primary = 1) \
                        ORDER BY pa.is_primary DESC, p.name) AS positions \
                   FROM iam_department_assignment da \
                   JOIN iam_position_assignment pa ON pa.department_assignment_id = da.id \
                    AND pa.tenant_id = da.tenant_id AND pa.organization_id = da.organization_id \
                   JOIN iam_position p ON p.id = pa.position_id AND p.tenant_id = pa.tenant_id \
                  WHERE da.tenant_id = m.tenant_id AND da.organization_id = m.organization_id \
                    AND da.organization_membership_id = m.id \
                    AND da.status = 'active' AND pa.status = 'active') pos ON TRUE \
           LEFT JOIN LATERAL ( \
                 SELECT jsonb_agg(jsonb_build_object( \
                            'roleBindingId', rb.id, 'roleId', r.id, 'roleCode', r.code, \
                            'scopeKind', rb.scope_kind, 'scopeId', rb.scope_id, \
                            'dataScopeKind', rb.data_scope_kind, 'effect', rb.effect, \
                            'effectiveFrom', rb.effective_from, 'effectiveTo', rb.effective_to) \
                        ORDER BY r.code) AS roles \
                   FROM iam_role_binding rb \
                   JOIN iam_role r ON r.id = rb.role_id AND r.tenant_id = rb.tenant_id \
                  WHERE rb.tenant_id = m.tenant_id AND rb.organization_id = m.organization_id \
                    AND rb.principal_kind = 'organization_membership' \
                    AND rb.principal_id = m.id AND rb.status = 'active' \
                    AND (rb.effective_from IS NULL OR rb.effective_from <= $7) \
                    AND (rb.effective_to IS NULL OR rb.effective_to > $7)) bind ON TRUE \
          WHERE m.tenant_id = $1 AND m.organization_id = $2 AND m.status = 'active' \
            AND ($5::text IS NULL \
                 OR LOWER(COALESCE(NULLIF(m.display_name, ''), u.display_name)) LIKE $5 \
                 OR LOWER(u.username) LIKE $5 OR LOWER(COALESCE(u.email, '')) LIKE $5 \
                 OR COALESCE(u.phone, '') LIKE $5) \
            AND ($6::text[] IS NULL OR EXISTS ( \
                  SELECT 1 FROM iam_department_assignment da2 \
                   WHERE da2.tenant_id = m.tenant_id \
                     AND da2.organization_id = m.organization_id \
                     AND da2.organization_membership_id = m.id \
                     AND da2.status = 'active' AND da2.department_id = ANY($6))) \
            AND ($8::text IS NULL OR $8 = 'organization' \
                 OR ($8 = 'self' AND m.user_id = $10) \
                 OR ($8 IN ('department', 'department_and_children') AND EXISTS ( \
                       SELECT 1 FROM iam_department_assignment dsa \
                        WHERE dsa.tenant_id = m.tenant_id \
                          AND dsa.organization_id = m.organization_id \
                          AND dsa.organization_membership_id = m.id \
                          AND dsa.status = 'active' \
                          AND (dsa.department_id = ANY($9) \
                               OR ($8 = 'department_and_children' AND dsa.department_id IN ( \
                                     SELECT c.descendant_department_id FROM iam_department_closure c \
                                      WHERE c.tenant_id = m.tenant_id \
                                        AND c.organization_id = m.organization_id \
                                        AND c.ancestor_department_id = ANY($9))))))) \
            AND ($11::text IS NULL \
                 OR ($11 = 'active' AND u.status = 'active') \
                 OR ($11 = 'locked' AND u.status = 'locked') \
                 OR ($11 = 'inactive' AND u.status NOT IN ('active', 'locked'))) \
            AND ($12::text IS NULL OR m.user_id = $12) \
            AND ($13::text IS NULL OR NOT EXISTS ( \
                  SELECT 1 FROM iam_department_assignment xda \
                   WHERE xda.tenant_id = m.tenant_id \
                     AND xda.organization_id = m.organization_id \
                     AND xda.organization_membership_id = m.id \
                     AND xda.status = 'active' \
                     AND xda.department_id = $13)) \
            AND ($14::text[] IS NULL OR m.user_id = ANY($14::text[])) \
          ORDER BY m.joined_at DESC NULLS LAST, m.id \
          LIMIT $3 OFFSET $4"
    )))
    .bind(&tenant_id)
    .bind(&organization_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .bind(department_ids.as_deref())
    .bind(&now)
    .bind(scope_kind)
    .bind(department_scope_ids.as_slice())
    .bind(&caller_user_id)
    .bind(status_filter.as_deref())
    .bind(user_id_filter.as_deref())
    .bind(exclude_department_id.as_deref())
    .bind(user_ids_filter.as_deref())
    .fetch_all(pg)
    .await;

    match rows {
        Ok(rows) => appbase_ok(page_json_from_rows(rows, &params, |row| {
            json!({
                "departments": json_array_column(row, 13),
                "displayName": row.get::<String, _>(4),
                "email": row.get::<Option<String>, _>(7),
                "employeeNo": row.get::<Option<String>, _>(5),
                "isPrimary": row.get::<i32, _>(12) == 1,
                "joinedAt": row.get::<String, _>(11),
                "lastLoginAt": row.get::<String, _>(17),
                "membershipId": row.get::<String, _>(0),
                "membershipKind": row.get::<String, _>(9),
                "organizationId": row.get::<String, _>(2),
                "phone": row.get::<Option<String>, _>(8),
                "positions": json_array_column(row, 14),
                "roles": json_array_column(row, 15),
                "status": row.get::<String, _>(10),
                "tenantId": row.get::<String, _>(1),
                "userId": row.get::<String, _>(3),
                "userStatus": row.get::<String, _>(16),
                "username": row.get::<String, _>(6),
            })
        })),
        Err(error) => internal_handler_error("iam_member_roster_failed", error),
    }
}

/// Replaces the department assignments of one membership in a single
/// transaction: create/reactivate the desired departments, deactivate the ones
/// omitted, and enforce exactly one active primary department. Positions are
/// managed through `position_assignments` and are not touched here.
async fn replace_organization_membership_departments(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(membership_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let organization_id = match guard_organization_scope(
        &ctx,
        read_string_field(&body, &["organizationId", "organization_id"])
            .or_else(|| organization_id_from_context(&ctx)),
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(organization_id) = organization_id else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_organization_required",
            "organizationId is required",
        );
    };
    let Some(entries) = body.get("departments").and_then(Value::as_array) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_membership_departments_invalid",
            "departments must be an array",
        );
    };
    let mut wanted: Vec<(String, bool)> = Vec::new();
    for entry in entries {
        let Some(department_id) = read_string_field(entry, &["departmentId", "department_id"])
        else {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_membership_departments_invalid",
                "every department needs a departmentId",
            );
        };
        if wanted
            .iter()
            .any(|(existing, _)| *existing == department_id)
        {
            continue;
        }
        let is_primary = entry
            .get("isPrimary")
            .or_else(|| entry.get("is_primary"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        wanted.push((department_id, is_primary));
    }
    if wanted.iter().filter(|(_, primary)| *primary).count() > 1 {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_membership_primary_department_conflict",
            "only one department may be primary",
        );
    }
    if !wanted.is_empty() && !wanted.iter().any(|(_, primary)| *primary) {
        if let Some(first) = wanted.first_mut() {
            first.1 = true;
        }
    }

    let membership: Option<(String, String)> = match sqlx::query_as(
        "SELECT user_id, organization_id FROM iam_organization_membership \
         WHERE tenant_id = $1 AND id = $2 AND status = 'active'",
    )
    .bind(&tenant_id)
    .bind(&membership_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => return internal_handler_error("iam_membership_departments_failed", error),
    };
    let Some((user_id, membership_organization_id)) = membership else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_membership_not_found",
            "organization membership not found",
        );
    };
    if membership_organization_id != organization_id {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_membership_organization_mismatch",
            "the membership does not belong to organizationId",
        );
    }
    if !wanted.is_empty() {
        let department_ids: Vec<String> = wanted
            .iter()
            .map(|(department, _)| department.clone())
            .collect();
        let found: i64 = match sqlx::query_scalar(
            "SELECT COUNT(*) FROM iam_department \
             WHERE tenant_id = $1 AND organization_id = $2 AND status = 'active' \
               AND id = ANY($3)",
        )
        .bind(&tenant_id)
        .bind(&organization_id)
        .bind(department_ids.as_slice())
        .fetch_one(pg)
        .await
        {
            Ok(value) => value,
            Err(error) => {
                return internal_handler_error("iam_membership_departments_failed", error)
            }
        };
        if found != department_ids.len() as i64 {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_not_found",
                "every departmentId must reference an active department in this organization",
            );
        }
    }

    let now = Utc::now().to_rfc3339();
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => return internal_handler_error("iam_membership_departments_failed", error),
    };
    let existing: Result<Vec<(String, String)>, sqlx::Error> = sqlx::query_as(
        "SELECT id, department_id FROM iam_department_assignment \
         WHERE tenant_id = $1 AND organization_id = $2 AND organization_membership_id = $3 \
           AND status = 'active'",
    )
    .bind(&tenant_id)
    .bind(&organization_id)
    .bind(&membership_id)
    .fetch_all(&mut *tx)
    .await;
    let existing = match existing {
        Ok(rows) => rows,
        Err(error) => return internal_handler_error("iam_membership_departments_failed", error),
    };

    for (assignment_id, department_id) in &existing {
        if wanted
            .iter()
            .any(|(wanted_department, _)| wanted_department == department_id)
        {
            continue;
        }
        if let Err(error) = sqlx::query(
            "UPDATE iam_department_assignment \
                SET status = 'inactive', is_primary = 0, effective_to = $4, updated_at = $4 \
              WHERE tenant_id = $1 AND organization_id = $2 AND id = $3",
        )
        .bind(&tenant_id)
        .bind(&organization_id)
        .bind(assignment_id)
        .bind(&now)
        .execute(&mut *tx)
        .await
        {
            return internal_handler_error("iam_membership_departments_failed", error);
        }
    }

    for (department_id, is_primary) in &wanted {
        let primary_flag = i32::from(*is_primary);
        let existing_assignment = existing
            .iter()
            .find(|(_, existing_department)| existing_department == department_id);
        let outcome = match existing_assignment {
            Some((assignment_id, _)) => sqlx::query(
                "UPDATE iam_department_assignment SET is_primary = $4, updated_at = $5 \
                     WHERE tenant_id = $1 AND organization_id = $2 AND id = $3",
            )
            .bind(&tenant_id)
            .bind(&organization_id)
            .bind(assignment_id)
            .bind(primary_flag)
            .bind(&now)
            .execute(&mut *tx)
            .await
            .map(|_| ()),
            None => {
                let assignment_id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
                sqlx::query(
                    "INSERT INTO iam_department_assignment \
                     (id, tenant_id, organization_id, organization_membership_id, department_id, \
                      user_id, assignment_kind, is_primary, effective_from, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, 'standard', $7, $8, 'active', $8, $8)",
                )
                .bind(&assignment_id)
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&membership_id)
                .bind(department_id)
                .bind(&user_id)
                .bind(primary_flag)
                .bind(&now)
                .execute(&mut *tx)
                .await
                .map(|_| ())
            }
        };
        if let Err(error) = outcome {
            return internal_handler_error("iam_membership_departments_failed", error);
        }
    }

    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_organization_membership.departments.replace",
        "iam_organization_membership",
        &membership_id,
        json!({
            "departments": wanted
                .iter()
                .map(|(department, primary)| json!({
                    "departmentId": department,
                    "isPrimary": primary,
                }))
                .collect::<Vec<_>>(),
        }),
    )
    .await
    {
        return internal_handler_error(
            "iam_membership_departments_failed",
            sqlx::Error::Protocol(error),
        );
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_membership_departments_failed", error);
    }

    appbase_ok(json!({
        "departments": wanted
            .iter()
            .map(|(department, primary)| json!({
                "departmentId": department,
                "isPrimary": primary,
            }))
            .collect::<Vec<_>>(),
        "membershipId": membership_id,
        "organizationId": organization_id,
    }))
}

enum OrganizationMembershipUpdateError {
    NotFound,
    ReportsToNotFound,
    OrganizationMismatch,
    Cycle,
    Database(sqlx::Error),
}

impl OrganizationMembershipUpdateError {
    fn into_response(self) -> Response {
        match self {
            Self::NotFound => appbase_error(
                StatusCode::NOT_FOUND,
                "iam_membership_not_found",
                "organization membership not found",
            ),
            Self::ReportsToNotFound => appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_membership_reports_to_not_found",
                "reportsToMembershipId does not reference an active membership in this tenant",
            ),
            Self::OrganizationMismatch => appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_membership_reports_to_organization_mismatch",
                "the manager must belong to the same organization",
            ),
            Self::Cycle => appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_membership_reports_to_cycle",
                "the reporting line would create a cycle",
            ),
            Self::Database(error) => internal_handler_error("iam_membership_update_failed", error),
        }
    }
}

fn retryable_membership_update_error(error: &OrganizationMembershipUpdateError) -> bool {
    match error {
        OrganizationMembershipUpdateError::Database(error) => error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .is_some_and(|code| matches!(code.as_ref(), "40001" | "40P01")),
        _ => false,
    }
}

async fn update_organization_membership(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(membership_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let assignments = patch_fields(&body);
    let requested_status = read_string_field(&body, &["status"]);
    let reports_to = read_string_field(
        &body,
        &["reportsToMembershipId", "reports_to_membership_id"],
    );
    if reports_to.as_deref() == Some(&membership_id) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_membership_reports_to_cycle",
            "a membership cannot report to itself",
        );
    }
    if requested_status
        .as_deref()
        .is_some_and(|status| status != "active" && status != "inactive")
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_membership_update_invalid",
            "membership status must be active or inactive",
        );
    }
    if assignments
        .iter()
        .any(|(column, _)| !matches!(column.as_str(), "status" | "membership_kind" | "is_primary"))
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_membership_update_invalid",
            "membership identity and organization fields cannot be changed through update",
        );
    }
    if requested_status.as_deref() == Some("inactive") {
        if reports_to.is_some()
            || assignments
                .iter()
                .any(|(column, _)| !matches!(column.as_str(), "status" | "membership_kind"))
        {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_membership_update_invalid",
                "membership deactivation cannot change reporting or primary assignment fields",
            );
        }
        let Some(organization_id) = organization_id_from_context(&ctx)
            .filter(|organization_id| !organization_id.is_empty() && organization_id != "0")
        else {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_membership_organization_scope_required",
                "an active organization context is required",
            );
        };
        let additional_assignments = assignments
            .iter()
            .filter(|(column, _)| column == "membership_kind")
            .cloned()
            .collect::<Vec<_>>();
        let detail = json!({
            "deactivated": true,
            "updatedFields": assignments
                .iter()
                .map(|(column, _)| column.as_str())
                .collect::<Vec<_>>()
        });
        return match deactivate_organization_membership(
            &pg,
            &ctx,
            &tenant_id,
            &organization_id,
            &membership_id,
            "iam_organization_membership.update",
            detail,
            &additional_assignments,
        )
        .await
        {
            Ok(OrganizationMembershipRemoval::Removed) => {
                appbase_ok(json!({ "membershipId": membership_id }))
            }
            Ok(
                OrganizationMembershipRemoval::NotFound
                | OrganizationMembershipRemoval::OrganizationMismatch,
            ) => OrganizationMembershipUpdateError::NotFound.into_response(),
            Err(error) => internal_handler_error("iam_membership_update_failed", error),
        };
    }

    let result = retry_postgres_transaction_result(
        || async {
            let mut tx = pg
                .begin()
                .await
                .map_err(OrganizationMembershipUpdateError::Database)?;
            let mut attempt_assignments = assignments.clone();
            if let Some(reports_to) = reports_to.as_deref() {
                let locked: Vec<(String, String, String)> = sqlx::query_as(
                    "SELECT id, organization_id, status FROM iam_organization_membership \
                     WHERE tenant_id = $1 AND id IN ($2, $3) ORDER BY id FOR UPDATE",
                )
                .bind(&tenant_id)
                .bind(&membership_id)
                .bind(reports_to)
                .fetch_all(&mut *tx)
                .await
                .map_err(OrganizationMembershipUpdateError::Database)?;
                let current = locked
                    .iter()
                    .find(|(id, _, _)| id == &membership_id)
                    .ok_or(OrganizationMembershipUpdateError::NotFound)?;
                if current.2 != "active" {
                    return Err(OrganizationMembershipUpdateError::NotFound);
                }
                let target = locked
                    .iter()
                    .find(|(id, _, _)| id == reports_to)
                    .ok_or(OrganizationMembershipUpdateError::ReportsToNotFound)?;
                if target.2 != "active" {
                    return Err(OrganizationMembershipUpdateError::ReportsToNotFound);
                }
                if target.1 != current.1 {
                    return Err(OrganizationMembershipUpdateError::OrganizationMismatch);
                }
                let cycle: Option<i32> = sqlx::query_scalar(
                    "WITH RECURSIVE chain(id, depth) AS ( \
                         SELECT $2::text, 0 \
                         UNION ALL \
                         SELECT parent.reports_to_membership_id, chain.depth + 1 \
                           FROM iam_organization_membership parent \
                           JOIN chain ON parent.id = chain.id \
                          WHERE parent.tenant_id = $1 \
                            AND parent.organization_id = $4 \
                            AND parent.reports_to_membership_id IS NOT NULL \
                            AND chain.depth < 64 \
                     ) SELECT 1 FROM chain WHERE id = $3 LIMIT 1",
                )
                .bind(&tenant_id)
                .bind(reports_to)
                .bind(&membership_id)
                .bind(&current.1)
                .fetch_optional(&mut *tx)
                .await
                .map_err(OrganizationMembershipUpdateError::Database)?;
                if cycle.is_some() {
                    return Err(OrganizationMembershipUpdateError::Cycle);
                }
                attempt_assignments.push((
                    "reports_to_membership_id".to_owned(),
                    PatchValue::Text(reports_to.to_owned()),
                ));
            } else {
                let current: Option<(String, String)> = sqlx::query_as(
                    "SELECT organization_id, status FROM iam_organization_membership \
                     WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(&tenant_id)
                .bind(&membership_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(OrganizationMembershipUpdateError::Database)?;
                match current {
                    Some((_, status)) if status == "active" => {}
                    _ => return Err(OrganizationMembershipUpdateError::NotFound),
                }
            }
            attempt_assignments.push((
                "updated_at".to_owned(),
                PatchValue::Text(Utc::now().to_rfc3339()),
            ));
            let updated = patch_tenant_row_tx(
                &mut *tx,
                &tenant_id,
                "iam_organization_membership",
                &membership_id,
                &attempt_assignments,
            )
            .await
            .map_err(OrganizationMembershipUpdateError::Database)?;
            if updated {
                let audit_detail = json!({
                    "updatedFields": attempt_assignments
                        .iter()
                        .map(|(column, _)| column.as_str())
                        .filter(|column| *column != "updated_at")
                        .collect::<Vec<_>>()
                });
                record_backend_mutation_audit_tx(
                    &mut *tx,
                    &ctx,
                    "iam_organization_membership.update",
                    "iam_organization_membership",
                    &membership_id,
                    audit_detail,
                )
                .await
                .map_err(|error| {
                    OrganizationMembershipUpdateError::Database(sqlx::Error::Protocol(error))
                })?;
            }
            tx.commit()
                .await
                .map_err(OrganizationMembershipUpdateError::Database)?;
            Ok(updated)
        },
        retryable_membership_update_error,
    )
    .await;

    match result {
        Ok(true) => appbase_ok(json!({ "membershipId": membership_id })),
        Ok(false) => OrganizationMembershipUpdateError::NotFound.into_response(),
        Err(error) => error.into_response(),
    }
}

enum OrganizationMembershipRemoval {
    NotFound,
    OrganizationMismatch,
    Removed,
}

async fn deactivate_organization_membership(
    pg: &PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
    organization_id: &str,
    membership_id: &str,
    action: &str,
    detail: Value,
    additional_assignments: &[(String, PatchValue)],
) -> Result<OrganizationMembershipRemoval, sqlx::Error> {
    let membership_id_owned = membership_id.to_owned();
    retry_postgres_transaction(|| {
        let tenant_id = tenant_id.to_owned();
        let membership_id_owned = membership_id_owned.clone();
        let organization_id = organization_id.to_owned();
        let additional_assignments = additional_assignments.to_vec();
        execute_conditional_mutation_with_audit_typed(
            pg,
            ctx,
            action,
            "iam_organization_membership",
            membership_id_owned.clone(),
            detail.clone(),
            move |tx| {
                Box::pin(async move {
                    let locked_memberships: Vec<(String, String, String, String)> = sqlx::query_as(
                        "SELECT id, organization_id, user_id, status \
                     FROM iam_organization_membership \
                     WHERE tenant_id = $1 AND (id = $2 OR reports_to_membership_id = $2) \
                     ORDER BY id FOR UPDATE",
                    )
                    .bind(&tenant_id)
                    .bind(&membership_id_owned)
                    .fetch_all(&mut **tx)
                    .await?;
                    let Some(current) = locked_memberships
                        .iter()
                        .find(|(id, _, _, _)| id == &membership_id_owned)
                    else {
                        return Ok(OrganizationMembershipRemoval::NotFound);
                    };
                    if current.1 != organization_id {
                        return Ok(OrganizationMembershipRemoval::OrganizationMismatch);
                    }
                    if current.3 != "active" {
                        return Ok(OrganizationMembershipRemoval::NotFound);
                    }
                    let user_id = current.2.clone();

                    let now = Utc::now().to_rfc3339();
                    sqlx::query(
                        "UPDATE iam_session \
                     SET revoked_at = $4, updated_at = $4 \
                     WHERE tenant_id = $1 AND organization_id = $3 AND user_id = $2 \
                       AND revoked_at IS NULL",
                    )
                    .bind(&tenant_id)
                    .bind(&user_id)
                    .bind(&organization_id)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;
                    sqlx::query(
                        "UPDATE iam_position_assignment \
                     SET status = 'inactive', is_primary = 0, effective_to = $4, updated_at = $4 \
                     WHERE tenant_id = $1 AND organization_id = $3 AND status = 'active' \
                       AND department_assignment_id IN (\
                           SELECT id FROM iam_department_assignment \
                           WHERE tenant_id = $1 AND organization_id = $3 \
                             AND organization_membership_id = $2\
                       )",
                    )
                    .bind(&tenant_id)
                    .bind(&membership_id_owned)
                    .bind(&organization_id)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;

                    sqlx::query(
                        "UPDATE iam_department_assignment \
                     SET status = 'inactive', is_primary = 0, effective_to = $4, updated_at = $4 \
                     WHERE tenant_id = $1 AND organization_id = $3 \
                       AND organization_membership_id = $2 AND status = 'active'",
                    )
                    .bind(&tenant_id)
                    .bind(&membership_id_owned)
                    .bind(&organization_id)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;

                    sqlx::query(
                        "UPDATE iam_department \
                     SET manager_membership_id = NULL, updated_at = $4 \
                     WHERE tenant_id = $1 AND organization_id = $3 \
                       AND manager_membership_id = $2",
                    )
                    .bind(&tenant_id)
                    .bind(&membership_id_owned)
                    .bind(&organization_id)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;

                    sqlx::query(
                        "UPDATE iam_organization_membership \
                     SET reports_to_membership_id = NULL, updated_at = $4 \
                     WHERE tenant_id = $1 AND organization_id = $3 \
                       AND reports_to_membership_id = $2",
                    )
                    .bind(&tenant_id)
                    .bind(&membership_id_owned)
                    .bind(&organization_id)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;

                    sqlx::query(
                        "UPDATE iam_role_binding \
                     SET status = 'revoked', updated_at = $3 \
                     WHERE tenant_id = $1 AND status = 'active' \
                       AND principal_kind = 'organization_membership' AND principal_id = $2",
                    )
                    .bind(&tenant_id)
                    .bind(&membership_id_owned)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;

                    let removed = sqlx::query(
                        "UPDATE iam_organization_membership \
                     SET status = 'inactive', left_at = $4, is_primary = 0, \
                         reports_to_membership_id = NULL, updated_at = $4 \
                     WHERE tenant_id = $1 AND organization_id = $3 AND id = $2 \
                       AND status = 'active'",
                    )
                    .bind(&tenant_id)
                    .bind(&membership_id_owned)
                    .bind(&organization_id)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;
                    if removed.rows_affected() == 0 {
                        return Err(sqlx::Error::RowNotFound);
                    }
                    if !additional_assignments.is_empty() {
                        let mut attempt_assignments = additional_assignments;
                        attempt_assignments
                            .push(("updated_at".to_owned(), PatchValue::Text(now.clone())));
                        let updated = patch_tenant_row_tx(
                            &mut **tx,
                            &tenant_id,
                            "iam_organization_membership",
                            &membership_id_owned,
                            &attempt_assignments,
                        )
                        .await?;
                        if !updated {
                            return Err(sqlx::Error::RowNotFound);
                        }
                    }
                    Ok(OrganizationMembershipRemoval::Removed)
                })
            },
            |outcome| matches!(outcome, OrganizationMembershipRemoval::Removed),
        )
    })
    .await
}

async fn delete_organization_membership(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(membership_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Some(organization_id) = organization_id_from_context(&ctx)
        .filter(|organization_id| !organization_id.is_empty() && organization_id != "0")
    else {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_membership_organization_scope_required",
            "an active organization context is required",
        );
    };
    match deactivate_organization_membership(
        &pg,
        &ctx,
        &tenant_id,
        &organization_id,
        &membership_id,
        "iam_organization_membership.delete",
        json!({ "deactivated": true }),
        &[],
    )
    .await
    {
        Ok(OrganizationMembershipRemoval::Removed) => StatusCode::NO_CONTENT.into_response(),
        Ok(
            OrganizationMembershipRemoval::NotFound
            | OrganizationMembershipRemoval::OrganizationMismatch,
        ) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_membership_not_found",
            "organization membership not found",
        ),
        Err(error) => internal_handler_error("iam_membership_delete_failed", error),
    }
}

async fn create_department(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let organization_id = match guard_organization_scope(
        &ctx,
        read_string_field(&body, &["organizationId", "organization_id"])
            .or_else(|| organization_id_from_context(&ctx)),
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let code = read_string_field(&body, &["code"]);
    let name = read_string_field(&body, &["name"]);
    if organization_id.as_deref().unwrap_or("").is_empty()
        || code.as_deref().unwrap_or("").is_empty()
        || name.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_invalid",
            "organizationId, code, and name are required",
        );
    }
    let organization_id = organization_id.expect("validated");
    let parent_department_id =
        read_string_field(&body, &["parentDepartmentId", "parent_department_id"]);
    // New siblings append to the end of their group unless the caller pins an
    // explicit ordinal (the tree editor renumbers on drop).
    let requested_sort_order = read_i32_field(&body, &["sortOrder", "sort_order"]);
    let path = if let Some(parent_id) = parent_department_id.as_deref() {
        match sqlx::query("SELECT path FROM iam_department WHERE tenant_id = $1 AND organization_id = $2 AND id = $3 AND status <> 'disabled'")
            .bind(&tenant_id).bind(&organization_id).bind(parent_id).fetch_optional(pg).await
        {
            Ok(Some(row)) => format!("{}/{}", row.get::<String, _>(0), code.as_ref().expect("validated")),
            Ok(None) => return appbase_error(StatusCode::BAD_REQUEST, "iam_department_invalid", "parentDepartmentId not found"),
            Err(error) => return internal_handler_error("iam_department_create_failed", error),
        }
    } else {
        format!("/{organization_id}/{}", code.as_ref().expect("validated"))
    };
    let code_conflict: Option<i32> = match sqlx::query_scalar(
        "SELECT 1 FROM iam_department \
         WHERE tenant_id = $1 AND organization_id = $2 AND code = $3 LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&organization_id)
    .bind(code.as_ref().expect("validated"))
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => return internal_handler_error("iam_department_create_failed", error),
    };
    if code_conflict.is_some() {
        // The unique key also covers disabled rows, so report the conflict
        // explicitly instead of surfacing the raw constraint violation as 500.
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_department_code_conflict",
            "a department with this code already exists in the organization",
        );
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now();
    let insert_id = id.clone();
    let code_value = code.as_ref().expect("validated").clone();
    let name_value = name.as_ref().expect("validated").clone();
    let organization_id_insert = organization_id.clone();
    let parent_department_id_insert = parent_department_id.clone();
    let path_insert = path.clone();
    let detail = json!({ "code": code.clone(), "organizationId": organization_id.clone() });
    let tenant_id_insert = tenant_id.clone();
    match directory_create_with_audit_typed(
        pg,
        &ctx,
        "iam_department",
        id.clone(),
        detail,
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id_insert.clone();
            let parent_department_id = parent_department_id_insert.clone();
            let code_value = code_value.clone();
            let name_value = name_value.clone();
            let path = path_insert.clone();
            let now = now;
            
                sqlx::query(
                    "INSERT INTO iam_department (id, tenant_id, organization_id, parent_department_id, code, name, department_kind, path, sort_order, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, 'standard', $7, \
                       COALESCE($9, (SELECT COALESCE(MAX(sort_order), -1) + 1 FROM iam_department \
                                      WHERE tenant_id = $2 AND organization_id = $3 \
                                        AND parent_department_id IS NOT DISTINCT FROM $4 \
                                        AND status = 'active')), \
                       'active', $8, $8)",
                )
                .bind(&insert_id)
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&parent_department_id)
                .bind(&code_value)
                .bind(&name_value)
                .bind(&path)
                .bind(now)
                .bind(requested_sort_order)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await {
        Ok(_) => {
            if let Err(error) = sdkwork_iam_module_registry::ensure_department_closure_postgres(
                pg,
                &tenant_id,
                &organization_id,
                &id,
                parent_department_id.as_deref(),
                now,
            ).await {
                return appbase_error(StatusCode::INTERNAL_SERVER_ERROR, "iam_department_create_failed", &error);
            }
            match fetch_department_row(pg, &tenant_id, &id).await {
                Ok(Some(row)) => appbase_ok(department_row_to_json(&row)),
                _ => appbase_error(StatusCode::INTERNAL_SERVER_ERROR, "iam_department_create_failed", "department created but could not be loaded"),
            }
        }
        // The lookup above closes the ordinary repeat-submit case; the unique
        // key covers a concurrent create that committed in between, so the
        // race reports the same conflict instead of an internal failure.
        Err(error) => match unique_violation_detail(
            &error,
            "a department with this code already exists in the organization",
        ) {
            Some(detail) => appbase_error(StatusCode::CONFLICT, "iam_department_code_conflict", &detail),
            None => internal_handler_error("iam_department_create_failed", error),
        },
    }
}

async fn retrieve_department(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(department_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    match fetch_department_row(pg, &tenant_id, &department_id).await {
        Ok(Some(row)) => appbase_ok(department_row_to_json(&row)),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_department_not_found",
            "department not found",
        ),
        Err(error) => internal_handler_error("iam_department_retrieve_failed", error),
    }
}

/// Column allowlist accepted by departments.update. The tree facts (parent,
/// materialized path, sibling order) are deliberately absent: a re-parent or a
/// reorder needs the closure table and the path rewritten in the same
/// transaction, so it goes through `apply_department_parent_move` instead of the
/// generic column patch.
fn department_patch_fields(body: &Value) -> Vec<(String, PatchValue)> {
    let mut assignments = Vec::new();
    for (column, keys) in [
        ("name", ["name"].as_slice()),
        ("code", ["code"].as_slice()),
        ("status", ["status"].as_slice()),
        (
            "department_kind",
            ["departmentKind", "department_kind"].as_slice(),
        ),
    ] {
        if let Some(value) = read_string_field(body, keys) {
            assignments.push((column.to_owned(), PatchValue::Text(value)));
        }
    }
    assignments
}

/// Reads the parent move from a departments.update body:
/// `Ok(None)` — key absent, parent unchanged; `Ok(Some(None))` — move to root;
/// `Ok(Some(Some(id)))` — re-parent under `id`.
fn read_department_parent_move_request(body: &Value) -> Result<Option<Option<String>>, Response> {
    let Some(value) = body
        .get("parentDepartmentId")
        .or_else(|| body.get("parent_department_id"))
    else {
        return Ok(None);
    };
    let parent = match value {
        Value::Null => None,
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }
        _ => {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_invalid_parent",
                "parentDepartmentId must be a string",
            ))
        }
    };
    Ok(Some(parent))
}

/// Applies a department re-parent or reorder inside the caller's transaction.
///
/// Validates the target (same organization, not itself, not a descendant via the
/// closure table), rewrites the moved subtree's materialized `path`, rebuilds
/// the `iam_department_closure` links that cross the subtree boundary, and
/// normalizes the sibling order by shifting the target group. Returns the parent
/// to persist (`None` = root) plus the effective `sort_order`.
async fn apply_department_parent_move(
    tx: &mut sqlx::postgres::PgConnection,
    tenant_id: &str,
    organization_id: &str,
    department_id: &str,
    request: Option<Option<String>>,
    requested_sort_order: Option<i32>,
    code_override: Option<String>,
) -> Result<(Option<String>, i32), Response> {
    let row = sqlx::query(
        "SELECT parent_department_id, path, code FROM iam_department \
         WHERE tenant_id = $1 AND organization_id = $2 AND id = $3",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(department_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
    let Some(row) = row else {
        return Err(appbase_error(
            StatusCode::NOT_FOUND,
            "iam_department_not_found",
            "department not found",
        ));
    };
    let current_parent: Option<String> = row.get(0);
    let old_path: String = row.get(1);
    let current_code: String = row.get(2);
    // A code change renames the node inside every descendant path, so it takes
    // the same subtree rewrite as a re-parent.
    let code_changed = code_override
        .as_deref()
        .is_some_and(|value| value != current_code);
    let code = code_override.unwrap_or(current_code);

    if let Some(parent_id) = request.as_ref().and_then(|parent| parent.as_ref()) {
        if parent_id == department_id {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_parent_cycle",
                "a department cannot be its own parent",
            ));
        }
        let exists: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM iam_department \
             WHERE tenant_id = $1 AND organization_id = $2 AND id = $3 AND status = 'active'",
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(parent_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
        if exists.is_none() {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_parent_not_found",
                "parentDepartmentId does not reference an active department in this organization",
            ));
        }
        let descendant: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM iam_department_closure \
             WHERE tenant_id = $1 AND organization_id = $2 \
               AND ancestor_department_id = $3 AND descendant_department_id = $4",
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(department_id)
        .bind(parent_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
        if descendant.is_some() {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_parent_cycle",
                "parentDepartmentId is a descendant of the department",
            ));
        }
    }

    let target_parent = request
        .as_ref()
        .and_then(|parent| parent.clone())
        .filter(|value| !value.is_empty());
    let parent_changed = match &request {
        None => false,
        Some(parent) => *parent != current_parent,
    };
    let path_rewrite = parent_changed || code_changed;
    let new_path = if path_rewrite {
        match target_parent.as_deref() {
            Some(parent_id) => {
                let parent_path: String = sqlx::query_scalar(
                    "SELECT path FROM iam_department \
                     WHERE tenant_id = $1 AND organization_id = $2 AND id = $3",
                )
                .bind(tenant_id)
                .bind(organization_id)
                .bind(parent_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
                format!("{parent_path}/{code}")
            }
            None => format!("/{organization_id}/{code}"),
        }
    } else {
        old_path.clone()
    };

    let now = Utc::now().to_rfc3339();
    let sort_order = match requested_sort_order {
        Some(value) if (0..=1_000_000).contains(&value) => value,
        Some(_) => {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_invalid_sort_order",
                "sortOrder must be between 0 and 1000000",
            ))
        }
        None if parent_changed => {
            // Append to the end of the target sibling group.
            let next: i32 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM iam_department \
                 WHERE tenant_id = $1 AND organization_id = $2 \
                   AND parent_department_id IS NOT DISTINCT FROM $3 AND status = 'active'",
            )
            .bind(tenant_id)
            .bind(organization_id)
            .bind(&target_parent)
            .fetch_one(&mut *tx)
            .await
            .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
            next
        }
        None => {
            let current: Option<i32> = sqlx::query_scalar(
                "SELECT sort_order FROM iam_department \
                 WHERE tenant_id = $1 AND organization_id = $2 AND id = $3",
            )
            .bind(tenant_id)
            .bind(organization_id)
            .bind(department_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
            current.unwrap_or(0)
        }
    };

    if path_rewrite {
        if parent_changed {
            // Keep the requested ordinal free inside the target sibling group.
            sqlx::query(
                "UPDATE iam_department SET sort_order = sort_order + 1, updated_at = $4 \
                 WHERE tenant_id = $1 AND organization_id = $2 \
                   AND parent_department_id IS NOT DISTINCT FROM $3 \
                   AND sort_order >= $5 AND id <> $6",
            )
            .bind(tenant_id)
            .bind(organization_id)
            .bind(&target_parent)
            .bind(&now)
            .bind(sort_order)
            .bind(department_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
        }

        // Rewrite the moved subtree's materialized path. `old_path` is a strict
        // prefix of every descendant path, so the suffix is preserved.
        sqlx::query(
            "UPDATE iam_department \
                SET path = $4 || substring(path FROM char_length($5) + 1), updated_at = $6 \
              WHERE tenant_id = $1 AND organization_id = $2 \
                AND id IN (SELECT descendant_department_id FROM iam_department_closure \
                            WHERE tenant_id = $1 AND organization_id = $2 \
                              AND ancestor_department_id = $3)",
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(department_id)
        .bind(&new_path)
        .bind(&old_path)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;

        // Rebuild the closure links that cross the subtree boundary. Intrinsic
        // links inside the subtree stay untouched.
        let tree_limit = sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES + 1;
        let subtree: Vec<(String, i32)> = sqlx::query_as(
            "SELECT descendant_department_id, depth FROM iam_department_closure \
             WHERE tenant_id = $1 AND organization_id = $2 AND ancestor_department_id = $3 \
             LIMIT $4",
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(department_id)
        .bind(tree_limit)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
        if subtree.len() > sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES as usize {
            return Err(appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_departments_tree_too_large",
                "department subtree exceeds configured node limit",
            ));
        }

        sqlx::query(
            "DELETE FROM iam_department_closure \
             WHERE tenant_id = $1 AND organization_id = $2 \
               AND descendant_department_id IN (\
                 SELECT descendant_department_id FROM iam_department_closure \
                  WHERE tenant_id = $1 AND organization_id = $2 \
                    AND ancestor_department_id = $3) \
               AND ancestor_department_id NOT IN (\
                 SELECT descendant_department_id FROM iam_department_closure \
                  WHERE tenant_id = $1 AND organization_id = $2 \
                    AND ancestor_department_id = $3)",
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(department_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;

        if let Some(parent_id) = &target_parent {
            let ancestors: Vec<(String, i32)> = sqlx::query_as(
                "SELECT ancestor_department_id, depth FROM iam_department_closure \
                 WHERE tenant_id = $1 AND organization_id = $2 AND descendant_department_id = $3 \
                 ORDER BY depth",
            )
            .bind(tenant_id)
            .bind(organization_id)
            .bind(parent_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
            for (ancestor_id, ancestor_depth) in ancestors {
                for (descendant_id, descendant_depth) in &subtree {
                    sqlx::query(
                        "INSERT INTO iam_department_closure \
                         (id, tenant_id, organization_id, ancestor_department_id, \
                          descendant_department_id, depth, created_at) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7) \
                         ON CONFLICT (tenant_id, organization_id, ancestor_department_id, \
                                      descendant_department_id) DO NOTHING",
                    )
                    .bind(format!(
                        "iam-dept-closure-{tenant_id}-{organization_id}-{ancestor_id}-{descendant_id}-{}",
                        ancestor_depth + 1 + descendant_depth
                    ))
                    .bind(tenant_id)
                    .bind(organization_id)
                    .bind(&ancestor_id)
                    .bind(descendant_id)
                    .bind(ancestor_depth + 1 + descendant_depth)
                    .bind(&now)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| internal_handler_error("iam_department_update_failed", error))?;
                }
            }
        }
    }

    Ok((target_parent, sort_order))
}

async fn update_department(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(department_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let parent_request = match read_department_parent_move_request(&body) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let requested_sort_order = read_i32_field(&body, &["sortOrder", "sort_order"]);
    let code_override = read_string_field(&body, &["code"]);
    if parent_request.is_none() && requested_sort_order.is_none() && code_override.is_none() {
        // Plain profile edit: no tree facts involved.
        let mut assignments = department_patch_fields(&body);
        assignments.push((
            "updated_at".to_owned(),
            PatchValue::Text(Utc::now().to_rfc3339()),
        ));
        return match patch_directory_row(
            pg,
            &ctx,
            &tenant_id,
            "iam_department",
            &department_id,
            &assignments,
        )
        .await
        {
            Ok(true) => retrieve_department(State(state), ctx, Path(department_id)).await,
            Ok(false) => appbase_error(
                StatusCode::NOT_FOUND,
                "iam_department_not_found",
                "department not found",
            ),
            Err(error) => internal_handler_error("iam_department_update_failed", error),
        };
    }

    let expected_version = read_i32_field(&body, &["expectedVersion", "expected_version"]);
    let row: Option<(String, i32)> = match sqlx::query_as(
        "SELECT organization_id, version FROM iam_department WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&department_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => return internal_handler_error("iam_department_update_failed", error),
    };
    let Some((organization_id, current_version)) = row else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_department_not_found",
            "department not found",
        );
    };
    if let Some(expected) = expected_version {
        if expected != current_version {
            // Two operators dragging the same subtree: fail closed instead of
            // silently overwriting the other edit's order and closure.
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_department_version_conflict",
                "the department changed since it was loaded; reload the tree and retry",
            );
        }
    }

    let parent_move = parent_request.clone();
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => return internal_handler_error("iam_department_update_failed", error),
    };
    let (effective_parent, effective_sort) = match apply_department_parent_move(
        &mut *tx,
        &tenant_id,
        &organization_id,
        &department_id,
        parent_request,
        requested_sort_order,
        code_override,
    )
    .await
    {
        Ok(outcome) => outcome,
        // Dropping the transaction rolls the move back.
        Err(response) => return response,
    };
    let mut assignments = department_patch_fields(&body);
    if parent_move.is_some() {
        assignments.push((
            "parent_department_id".to_owned(),
            effective_parent.map_or(PatchValue::NullText, PatchValue::Text),
        ));
    }
    assignments.push(("sort_order".to_owned(), PatchValue::Int(effective_sort)));
    assignments.push((
        "version".to_owned(),
        PatchValue::Int(current_version.saturating_add(1)),
    ));
    if let Err(error) = patch_tenant_row_tx(
        &mut *tx,
        &tenant_id,
        "iam_department",
        &department_id,
        &assignments,
    )
    .await
    {
        return internal_handler_error("iam_department_update_failed", error);
    }
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_department.update",
        "iam_department",
        &department_id,
        json!({
            "movedToParent": parent_move.clone().flatten(),
            "sortOrder": effective_sort,
        }),
    )
    .await
    {
        return internal_handler_error(
            "iam_department_update_failed",
            sqlx::Error::Protocol(error),
        );
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_department_update_failed", error);
    }
    retrieve_department(State(state), ctx, Path(department_id)).await
}

async fn delete_department(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(department_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    // Business rule (personnel management): a department can only be retired
    // when it has no active child department and no active member assignment.
    // Soft-deleting either case would leave orphaned tree nodes or memberships
    // pointing at a disabled department.
    let organization_id: Option<String> = match sqlx::query_scalar(
        "SELECT organization_id FROM iam_department WHERE tenant_id = $1 AND id = $2 AND status = 'active'",
    )
    .bind(&tenant_id)
    .bind(&department_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => return internal_handler_error("iam_department_delete_failed", error),
    };
    let Some(organization_id) = organization_id else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_department_not_found",
            "department not found",
        );
    };
    let has_children: Option<i32> = match sqlx::query_scalar(
        "SELECT 1 FROM iam_department \
         WHERE tenant_id = $1 AND organization_id = $2 AND parent_department_id = $3 \
           AND status = 'active' LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&organization_id)
    .bind(&department_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => return internal_handler_error("iam_department_delete_failed", error),
    };
    if has_children.is_some() {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_department_has_children",
            "move or delete the child departments before deleting this department",
        );
    }
    let has_assignments: Option<i32> = match sqlx::query_scalar(
        "SELECT 1 FROM iam_department_assignment \
         WHERE tenant_id = $1 AND organization_id = $3 AND department_id = $2 AND status = 'active' LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&department_id)
    .bind(&organization_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => return internal_handler_error("iam_department_delete_failed", error),
    };
    if has_assignments.is_some() {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_department_has_assignments",
            "reassign or remove the active members before deleting this department",
        );
    }
    soft_delete(
        &state,
        &ctx,
        "iam_department",
        &department_id,
        "iam_department_not_found",
        "iam_department_delete_failed",
    )
    .await
}

async fn departments_tree(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let organization_id = optional_query_value(&query, "organization_id")
        .or_else(|| organization_id_from_context(&ctx));
    if let Some(target) = organization_id.as_deref() {
        if let Err(response) =
            crate::handlers::ensure_session_organization_matches(&ctx, target)
        {
            return response;
        }
    }
    let tree_limit = sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES + 1;
    let rows = if let Some(organization_id) = organization_id.as_deref() {
        sqlx::query("SELECT id, tenant_id, organization_id, code, name, status, parent_department_id, sort_order, department_kind, path, version FROM iam_department WHERE tenant_id = $1 AND organization_id = $2 AND status = 'active' ORDER BY sort_order, name, id LIMIT $3").bind(&tenant_id).bind(organization_id).bind(tree_limit).fetch_all(pg).await
    } else {
        sqlx::query("SELECT id, tenant_id, organization_id, code, name, status, parent_department_id, sort_order, department_kind, path, version FROM iam_department WHERE tenant_id = $1 AND status = 'active' ORDER BY sort_order, name, id LIMIT $2").bind(&tenant_id).bind(tree_limit).fetch_all(pg).await
    };
    match rows {
        Ok(rows) => {
            if rows.len() > sdkwork_iam_bootstrap::IAM_TREE_MAX_NODES as usize {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_departments_tree_too_large",
                    "department tree exceeds configured node limit",
                );
            }
            appbase_ok(tree_resource_json(nest_tree(
                rows.iter().map(department_row_to_json).collect(),
                "id",
                "parentDepartmentId",
            )))
        }
        Err(error) => internal_handler_error("iam_departments_tree_failed", error),
    }
}

async fn list_department_assignments(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    // Department scoping is a server-side filter, not a client convenience: a
    // department member table that filters only in the browser would keep
    // paging over the whole tenant's assignments and show another department's
    // members as soon as the caller supplies a page or a search term.
    let department_id = optional_query_value_any(&query, &["department_id", "departmentId"]);
    let organization_id = optional_query_value_any(&query, &["organization_id", "organizationId"])
        .or_else(|| organization_id_from_context(&ctx).filter(|value| !value.is_empty() && value != "0"));
    if let Some(target) = organization_id.as_deref() {
        if let Err(response) =
            crate::handlers::ensure_session_organization_matches(&ctx, target)
        {
            return response;
        }
    }
    let include_descendants = query
        .get("include_descendants")
        .map(|value| value != "false")
        .unwrap_or(true);
    let mut department_ids: Option<Vec<String>> = None;
    if let Some(department_id) = department_id.as_deref() {
        if include_descendants {
            let rows: Result<Vec<String>, sqlx::Error> = sqlx::query_scalar(
                "SELECT descendant_department_id FROM iam_department_closure \
                 WHERE tenant_id = $1 AND ancestor_department_id = $2 \
                   AND organization_id = COALESCE(NULLIF($3::text, ''), organization_id)",
            )
            .bind(&tenant_id)
            .bind(department_id)
            .bind(organization_id.as_deref())
            .fetch_all(pg)
            .await;
            match rows {
                Ok(rows) if !rows.is_empty() => {
                    let mut scoped = rows;
                    // The closure may not contain the department itself for
                    // legacy rows, so the selected department is always added.
                    if !scoped.iter().any(|value| value == department_id) {
                        scoped.push(department_id.to_owned());
                    }
                    department_ids = Some(scoped);
                }
                Ok(_) => department_ids = Some(vec![department_id.to_owned()]),
                Err(error) => {
                    return internal_handler_error("iam_department_assignments_list_failed", error)
                }
            }
        } else {
            department_ids = Some(vec![department_id.to_owned()]);
        }
    }
    match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT a.id, a.tenant_id, a.organization_id, a.organization_membership_id, a.user_id, a.department_id, a.assignment_kind, a.is_primary, a.effective_from, a.status, \
                COALESCE(NULLIF(u.display_name, ''), u.username, a.user_id) AS display_name, \
                u.username, pos.position_name, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_department_assignment a \
         LEFT JOIN iam_user u ON u.tenant_id = a.tenant_id AND u.id = a.user_id \
         LEFT JOIN LATERAL ( \
                SELECT p.name AS position_name \
                  FROM iam_position_assignment pa \
                  JOIN iam_position p ON p.tenant_id = pa.tenant_id AND p.id = pa.position_id \
                 WHERE pa.tenant_id = a.tenant_id AND pa.department_assignment_id = a.id \
                   AND pa.status = 'active' \
                 ORDER BY pa.is_primary DESC, p.name \
                 LIMIT 1) pos ON TRUE \
         WHERE a.tenant_id = $1 AND a.status = 'active' \
           AND a.organization_id = COALESCE(NULLIF($5::text, ''), a.organization_id) \
           AND ($6::text[] IS NULL OR a.department_id = ANY($6)) \
           AND ($4::text IS NULL OR LOWER(a.user_id) LIKE $4 OR LOWER(a.organization_id) LIKE $4 \
                OR LOWER(a.department_id) LIKE $4 \
                OR LOWER(COALESCE(u.display_name, '')) LIKE $4 \
                OR LOWER(COALESCE(u.username, '')) LIKE $4) \
         ORDER BY a.id \
         LIMIT $2 OFFSET $3"
 )   ))
    .bind(&tenant_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .bind(organization_id.as_deref())
    .bind(department_ids.as_deref())
    .fetch_all(pg)
    .await {
        Ok(rows) => appbase_ok(page_json_from_rows(rows, &params, |row| json!({
            "assignmentId": row.get::<String,_>(0),
            "departmentId": row.get::<String,_>(5),
            "displayName": row.get::<String,_>(10),
            "id": row.get::<String,_>(0),
            "isPrimary": row.get::<i32,_>(7) == 1,
            "organizationId": row.get::<String,_>(2),
            "organizationMembershipId": row.get::<String,_>(3),
            "positionName": row.get::<Option<String>,_>(12),
            "status": row.get::<String,_>(9),
            "tenantId": row.get::<String,_>(1),
            "userId": row.get::<String,_>(4),
            "username": row.get::<Option<String>,_>(11)
        }))),
        Err(error) => internal_handler_error("iam_department_assignments_list_failed", error),
    }
}

enum AssignmentMutationError {
    NotFound(&'static str),
    Invalid(&'static str, &'static str),
    Conflict(&'static str, &'static str),
    Database(sqlx::Error),
}

impl AssignmentMutationError {
    fn into_response(self, failure_code: &str) -> Response {
        match self {
            Self::NotFound(code) => {
                appbase_error(StatusCode::NOT_FOUND, code, "referenced record not found")
            }
            Self::Invalid(code, message) => appbase_error(StatusCode::BAD_REQUEST, code, message),
            Self::Conflict(code, message) => appbase_error(StatusCode::CONFLICT, code, message),
            // Assigning the same member to the same department twice is a state
            // the caller may legitimately reach (a retry after a partial batch,
            // two operators working at once, a second tab). It hits the
            // assignment unique key and used to surface as 500 / 50001 — an
            // "internal error" for something that is simply already true, which
            // left the console with nothing actionable to show.
            Self::Database(error) => {
                match unique_violation_detail(
                    &error,
                    "this member is already assigned to the department",
                ) {
                    Some(detail) => appbase_error(
                        StatusCode::CONFLICT,
                        "iam_department_assignment_already_exists",
                        &detail,
                    ),
                    None => internal_handler_error(failure_code, error),
                }
            }
        }
    }
}

fn retryable_assignment_error(error: &AssignmentMutationError) -> bool {
    match error {
        AssignmentMutationError::Database(error) => error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .is_some_and(|code| matches!(code.as_ref(), "40001" | "40P01")),
        _ => false,
    }
}

struct AssignmentMembership {
    organization_id: String,
    user_id: String,
}

async fn lock_assignment_membership(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    membership_id: &str,
    require_active: bool,
) -> Result<AssignmentMembership, AssignmentMutationError> {
    let membership: Option<(String, String, String)> = sqlx::query_as(
        "SELECT organization_id, user_id, status FROM iam_organization_membership \
         WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(membership_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(AssignmentMutationError::Database)?;
    let Some((organization_id, user_id, status)) = membership else {
        return Err(AssignmentMutationError::NotFound(
            "iam_organization_membership_not_found",
        ));
    };
    if require_active && status != "active" {
        return Err(AssignmentMutationError::Conflict(
            "iam_organization_membership_inactive",
            "organization membership must be active before assigning or reactivating records",
        ));
    }
    Ok(AssignmentMembership {
        organization_id,
        user_id,
    })
}

fn validate_assignment_membership(
    membership: &AssignmentMembership,
    organization_id: &str,
    user_id: &str,
) -> Result<(), AssignmentMutationError> {
    if membership.organization_id != organization_id {
        return Err(AssignmentMutationError::Invalid(
            "iam_assignment_organization_mismatch",
            "assignment organization must match the organization membership",
        ));
    }
    if membership.user_id != user_id {
        return Err(AssignmentMutationError::Invalid(
            "iam_assignment_user_mismatch",
            "assignment user must match the organization membership",
        ));
    }
    Ok(())
}

async fn lock_assignment_department(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    department_id: &str,
    organization_id: &str,
    require_active: bool,
) -> Result<(), AssignmentMutationError> {
    let department: Option<(String, String)> = sqlx::query_as(
        "SELECT organization_id, status FROM iam_department \
         WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(department_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(AssignmentMutationError::Database)?;
    let Some((department_organization_id, status)) = department else {
        return Err(AssignmentMutationError::NotFound(
            "iam_department_not_found",
        ));
    };
    if department_organization_id != organization_id {
        return Err(AssignmentMutationError::Invalid(
            "iam_assignment_department_organization_mismatch",
            "department must belong to the assignment organization",
        ));
    }
    if require_active && status != "active" {
        return Err(AssignmentMutationError::Conflict(
            "iam_department_inactive",
            "department must be active before assigning or reactivating records",
        ));
    }
    Ok(())
}

async fn lock_assignment_position(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    position_id: &str,
    organization_id: &str,
    require_active: bool,
) -> Result<Option<i32>, AssignmentMutationError> {
    let position: Option<(String, String, Option<i32>)> = sqlx::query_as(
        "SELECT organization_id, status, headcount FROM iam_position \
         WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(position_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(AssignmentMutationError::Database)?;
    let Some((position_organization_id, status, headcount)) = position else {
        return Err(AssignmentMutationError::NotFound("iam_position_not_found"));
    };
    if position_organization_id != organization_id {
        return Err(AssignmentMutationError::Invalid(
            "iam_assignment_position_organization_mismatch",
            "position must belong to the assignment organization",
        ));
    }
    if require_active && status != "active" {
        return Err(AssignmentMutationError::Conflict(
            "iam_position_inactive",
            "position must be active before assigning or reactivating records",
        ));
    }
    Ok(headcount)
}

struct AssignmentDepartmentRecord {
    organization_membership_id: String,
}

async fn lock_assignment_department_record(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: &str,
    department_assignment_id: &str,
    membership: &AssignmentMembership,
    require_active: bool,
) -> Result<AssignmentDepartmentRecord, AssignmentMutationError> {
    let record: Option<(String, String, String, String)> = sqlx::query_as(
        "SELECT organization_membership_id, organization_id, user_id, status \
         FROM iam_department_assignment WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(department_assignment_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(AssignmentMutationError::Database)?;
    let Some((organization_membership_id, organization_id, user_id, status)) = record else {
        return Err(AssignmentMutationError::NotFound(
            "iam_department_assignment_not_found",
        ));
    };
    validate_assignment_membership(membership, &organization_id, &user_id)?;
    if require_active && status != "active" {
        return Err(AssignmentMutationError::Conflict(
            "iam_department_assignment_inactive",
            "department assignment must be active before assigning or reactivating records",
        ));
    }
    Ok(AssignmentDepartmentRecord {
        organization_membership_id,
    })
}

type AssignmentMutationFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, AssignmentMutationError>> + Send + 'a>>;

async fn execute_assignment_mutation<T, F>(
    pg: &PgPool,
    ctx: &WebRequestContext,
    action: &str,
    table: &str,
    resource_id: String,
    detail: impl Fn() -> Value,
    mut operation: F,
    should_audit: impl Fn(&T) -> bool,
) -> Result<T, AssignmentMutationError>
where
    F: for<'a> FnMut(&'a mut Transaction<'_, Postgres>) -> AssignmentMutationFuture<'a, T>,
{
    let mut backoff_ms = 10_u64;
    for attempt in 0..=3 {
        let mut tx = pg
            .begin()
            .await
            .map_err(AssignmentMutationError::Database)?;
        let result = async {
            let outcome = operation(&mut tx).await?;
            if should_audit(&outcome) {
                record_backend_mutation_audit_tx(
                    &mut *tx,
                    ctx,
                    action,
                    table,
                    &resource_id,
                    detail(),
                )
                .await
                .map_err(|error| AssignmentMutationError::Database(sqlx::Error::Protocol(error)))?;
            }
            tx.commit()
                .await
                .map_err(AssignmentMutationError::Database)?;
            Ok(outcome)
        }
        .await;
        match result {
            Ok(value) => return Ok(value),
            Err(error) if retryable_assignment_error(&error) && attempt < 3 => {
                tokio::time::sleep(std::time::Duration::from_millis(backoff_ms)).await;
                backoff_ms *= 2;
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!("assignment retry loop returns on success or the final error")
}

fn assignment_audit_detail(assignments: &[(String, PatchValue)]) -> Value {
    json!({
        "updatedFields": assignments
            .iter()
            .map(|(column, _)| column.as_str())
            .filter(|column| *column != "updated_at")
            .collect::<Vec<_>>()
    })
}

async fn create_department_assignment(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let organization_id = match guard_organization_scope(
        &ctx,
        read_string_field(&body, &["organizationId", "organization_id"])
            .or_else(|| organization_id_from_context(&ctx)),
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user_id = read_string_field(&body, &["userId", "user_id"]);
    let department_id = read_string_field(&body, &["departmentId", "department_id"]);
    let membership_id = read_string_field(
        &body,
        &["organizationMembershipId", "organization_membership_id"],
    );
    if [
        organization_id.as_deref(),
        user_id.as_deref(),
        department_id.as_deref(),
        membership_id.as_deref(),
    ]
    .iter()
    .any(|v| v.is_none_or(|t| t.is_empty()))
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_assignment_invalid",
            "organizationId, userId, departmentId, and organizationMembershipId are required",
        );
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let organization_id = organization_id.expect("validated");
    let membership_id = membership_id.expect("validated");
    let department_id = department_id.expect("validated");
    let user_id = user_id.expect("validated");
    let assignment_kind = read_string_field(&body, &["assignmentKind", "assignment_kind"])
        .unwrap_or_else(|| "primary".to_owned());
    match execute_assignment_mutation(
        pg,
        &ctx,
        "iam_department_assignment.create",
        "iam_department_assignment",
        id.clone(),
        || json!({ "organizationId": organization_id, "departmentId": department_id, "userId": user_id }),
        |tx| {
            let id = id.clone();
            let tenant_id = tenant_id.clone();
            let organization_id = organization_id.clone();
            let membership_id = membership_id.clone();
            let department_id = department_id.clone();
            let user_id = user_id.clone();
            let assignment_kind = assignment_kind.clone();
            Box::pin(async move {
                let membership = lock_assignment_membership(
                    &mut *tx,
                    &tenant_id,
                    &membership_id,
                    true,
                )
                .await?;
                validate_assignment_membership(&membership, &organization_id, &user_id)?;
                lock_assignment_department(
                    &mut *tx,
                    &tenant_id,
                    &department_id,
                    &organization_id,
                    true,
                )
                .await?;
                let now = Utc::now().to_rfc3339();
                sqlx::query("INSERT INTO iam_department_assignment (id, tenant_id, organization_id, organization_membership_id, department_id, user_id, assignment_kind, is_primary, effective_from, status, created_at, updated_at) VALUES ($1,$2,$3,$4,$5,$6,$7,0,$8,'active',$8,$8)")
                    .bind(id)
                    .bind(tenant_id)
                    .bind(organization_id)
                    .bind(membership_id)
                    .bind(department_id)
                    .bind(user_id)
                    .bind(assignment_kind)
                    .bind(now)
                    .execute(&mut **tx)
                    .await
                    .map_err(AssignmentMutationError::Database)?;
                Ok(())
            })
        },
        |_| true,
    )
    .await
    {
        Ok(()) => appbase_ok(json!({ "assignmentId": id })),
        Err(error) => error.into_response("iam_department_assignment_create_failed"),
    }
}

async fn update_department_assignment(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(assignment_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let assignments = patch_fields(&body);
    let requested_organization_id =
        read_string_field(&body, &["organizationId", "organization_id"]);
    let requested_status = read_string_field(&body, &["status"]);
    let current: Option<(String, String, String, String, String)> = match sqlx::query_as(
        "SELECT organization_membership_id, status, organization_id, user_id, department_id \
         FROM iam_department_assignment WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&assignment_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => {
            return internal_handler_error("iam_department_assignment_update_failed", error)
        }
    };
    let Some((membership_id, current_status, _, _, _)) = current else {
        return AssignmentMutationError::NotFound("iam_department_assignment_not_found")
            .into_response("iam_department_assignment_update_failed");
    };
    let require_active = requested_status.as_deref().unwrap_or(&current_status) == "active";
    match execute_assignment_mutation(
        pg,
        &ctx,
        "iam_department_assignment.update",
        "iam_department_assignment",
        assignment_id.clone(),
        || assignment_audit_detail(&assignments),
        |tx| {
            let tenant_id = tenant_id.clone();
            let assignment_id = assignment_id.clone();
            let membership_id = membership_id.clone();
            let assignments = assignments.clone();
            let requested_organization_id = requested_organization_id.clone();
            Box::pin(async move {
                let membership = lock_assignment_membership(
                    &mut *tx,
                    &tenant_id,
                    &membership_id,
                    require_active,
                )
                .await?;
                let locked: Option<(String, String, String, String, String)> = sqlx::query_as(
                    "SELECT organization_membership_id, status, organization_id, user_id, department_id \
                     FROM iam_department_assignment WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(&tenant_id)
                .bind(&assignment_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(AssignmentMutationError::Database)?;
                let Some((locked_membership_id, _, organization_id, user_id, department_id)) = locked else {
                    return Ok(false);
                };
                if locked_membership_id != membership_id {
                    return Err(AssignmentMutationError::Conflict(
                        "iam_department_assignment_changed",
                        "department assignment membership changed before the row lock was acquired",
                    ));
                }
                let effective_organization_id = requested_organization_id
                    .as_deref()
                    .unwrap_or(&organization_id)
                    .to_owned();
                validate_assignment_membership(&membership, &effective_organization_id, &user_id)?;
                lock_assignment_department(
                    &mut *tx,
                    &tenant_id,
                    &department_id,
                    &effective_organization_id,
                    require_active,
                )
                .await?;
                let mut attempt_assignments = assignments;
                attempt_assignments.push((
                    "updated_at".to_owned(),
                    PatchValue::Text(Utc::now().to_rfc3339()),
                ));
                let updated = patch_tenant_row_tx(
                    &mut **tx,
                    &tenant_id,
                    "iam_department_assignment",
                    &assignment_id,
                    &attempt_assignments,
                )
                .await
                .map_err(AssignmentMutationError::Database)?;
                Ok(updated)
            })
        },
        |updated| *updated,
    )
    .await
    {
        Ok(true) => appbase_ok(json!({ "assignmentId": assignment_id })),
        Ok(false) => AssignmentMutationError::NotFound("iam_department_assignment_not_found")
            .into_response("iam_department_assignment_update_failed"),
        Err(error) => error.into_response("iam_department_assignment_update_failed"),
    }
}

async fn list_positions(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    match list_tenant_rows(
        pg,
        &tenant_id,
        "iam_position",
        "id, tenant_id, organization_id, code, name, position_kind, status, created_at, updated_at",
        "name, id",
        &params,
        list_search_pattern(&query),
        &["code", "name"],
        &[],
    )
    .await
    {
        Ok(rows) => appbase_ok(page_json_from_rows(
            rows,
            &params,
            |row| json!({"code": row.get::<String,_>(3), "id": row.get::<String,_>(0), "name": row.get::<String,_>(4), "organizationId": row.get::<String,_>(2), "positionId": row.get::<String,_>(0), "positionKind": row.get::<String,_>(5), "status": row.get::<String,_>(6), "tenantId": row.get::<String,_>(1)}),
        )),
        Err(error) => internal_handler_error("iam_positions_list_failed", error),
    }
}

async fn create_position(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let organization_id = match guard_organization_scope(
        &ctx,
        read_string_field(&body, &["organizationId", "organization_id"])
            .or_else(|| organization_id_from_context(&ctx)),
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let code = read_string_field(&body, &["code"]);
    let name = read_string_field(&body, &["name"]);
    if organization_id.as_deref().unwrap_or("").is_empty()
        || code.as_deref().unwrap_or("").is_empty()
        || name.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_position_invalid",
            "organizationId, code, and name are required",
        );
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    let organization_id = organization_id.expect("validated");
    let code = code.expect("validated");
    let name = name.expect("validated");
    let department_id = read_string_field(&body, &["departmentId", "department_id"]);
    let position_kind = read_string_field(&body, &["positionKind", "position_kind"])
        .unwrap_or_else(|| "standard".to_owned());
    let id_insert = id.clone();
    let tenant_id_insert = tenant_id.clone();
    let organization_id_insert = organization_id.clone();
    let code_insert = code.clone();
    let name_insert = name.clone();
    let department_id_insert = department_id.clone();
    let position_kind_insert = position_kind.clone();
    match directory_create_with_audit_typed(
        pg,
        &ctx,
        "iam_position",
        id.clone(),
        json!({ "organizationId": organization_id, "code": code }),
        |tx| Box::pin(async move {
            sqlx::query("INSERT INTO iam_position (id, tenant_id, organization_id, department_id, code, name, position_kind, status, created_at, updated_at) VALUES ($1,$2,$3,$4,$5,$6,$7,'active',$8,$8)")
                .bind(id_insert)
                .bind(tenant_id_insert)
                .bind(organization_id_insert)
                .bind(department_id_insert)
                .bind(code_insert)
                .bind(name_insert)
                .bind(position_kind_insert)
                .bind(now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
        }),
    ).await {
        Ok(()) => appbase_ok(json!({ "positionId": id })),
        Err(error) => match unique_violation_detail(
            &error,
            "a position with this code already exists in the organization",
        ) {
            Some(detail) => appbase_error(StatusCode::CONFLICT, "iam_position_code_conflict", &detail),
            None => internal_handler_error("iam_position_create_failed", error),
        },
    }
}

async fn update_position(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(position_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let mut assignments = patch_fields(&body);
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));
    match patch_directory_row(
        pg,
        &ctx,
        &tenant_id,
        "iam_position",
        &position_id,
        &assignments,
    )
    .await
    {
        Ok(true) => appbase_ok(json!({ "positionId": position_id })),
        Ok(false) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_position_not_found",
            "position not found",
        ),
        Err(error) => internal_handler_error("iam_position_update_failed", error),
    }
}

async fn delete_position(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(position_id): Path<String>,
) -> Response {
    soft_delete(
        &state,
        &ctx,
        "iam_position",
        &position_id,
        "iam_position_not_found",
        "iam_position_delete_failed",
    )
    .await
}

async fn list_position_assignments(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, organization_id, department_assignment_id, position_id, user_id, is_primary, effective_from, status, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_position_assignment \
         WHERE tenant_id = $1 AND status = 'active' \
           AND ($4::text IS NULL OR LOWER(user_id) LIKE $4 OR LOWER(organization_id) LIKE $4 \
                OR LOWER(position_id) LIKE $4) \
         ORDER BY id \
         LIMIT $2 OFFSET $3"
 )   ))
    .bind(&tenant_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg).await {
        Ok(rows) => appbase_ok(page_json_from_rows(rows, &params, |row| json!({"assignmentId": row.get::<String,_>(0), "departmentAssignmentId": row.get::<String,_>(3), "id": row.get::<String,_>(0), "organizationId": row.get::<String,_>(2), "positionId": row.get::<String,_>(4), "status": row.get::<String,_>(8), "tenantId": row.get::<String,_>(1), "userId": row.get::<String,_>(5)}))),
        Err(error) => internal_handler_error("iam_position_assignments_list_failed", error),
    }
}

async fn create_position_assignment(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let organization_id = match guard_organization_scope(
        &ctx,
        read_string_field(&body, &["organizationId", "organization_id"])
            .or_else(|| organization_id_from_context(&ctx)),
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let department_assignment_id = read_string_field(
        &body,
        &["departmentAssignmentId", "department_assignment_id"],
    );
    let position_id = read_string_field(&body, &["positionId", "position_id"]);
    let user_id = read_string_field(&body, &["userId", "user_id"]);
    if [
        organization_id.as_deref(),
        department_assignment_id.as_deref(),
        position_id.as_deref(),
        user_id.as_deref(),
    ]
    .iter()
    .any(|v| v.is_none_or(|t| t.is_empty()))
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_position_assignment_invalid",
            "organizationId, departmentAssignmentId, positionId, and userId are required",
        );
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let organization_id = organization_id.expect("validated");
    let department_assignment_id = department_assignment_id.expect("validated");
    let position_id = position_id.expect("validated");
    let user_id = user_id.expect("validated");
    let membership_id: Option<String> = match sqlx::query_scalar(
        "SELECT organization_membership_id FROM iam_department_assignment \
         WHERE tenant_id = $1 AND organization_id = $3 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&department_assignment_id)
    .bind(&organization_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => {
            return internal_handler_error("iam_position_assignment_create_failed", error)
        }
    };
    let Some(membership_id) = membership_id else {
        return AssignmentMutationError::NotFound("iam_department_assignment_not_found")
            .into_response("iam_position_assignment_create_failed");
    };
    match execute_assignment_mutation(
        pg,
        &ctx,
        "iam_position_assignment.create",
        "iam_position_assignment",
        id.clone(),
        || json!({ "organizationId": organization_id, "positionId": position_id, "userId": user_id }),
        |tx| {
            let id = id.clone();
            let tenant_id = tenant_id.clone();
            let organization_id = organization_id.clone();
            let department_assignment_id = department_assignment_id.clone();
            let position_id = position_id.clone();
            let user_id = user_id.clone();
            let membership_id = membership_id.clone();
            Box::pin(async move {
                let membership = lock_assignment_membership(
                    &mut *tx,
                    &tenant_id,
                    &membership_id,
                    true,
                )
                .await?;
                validate_assignment_membership(&membership, &organization_id, &user_id)?;
                let department_assignment = lock_assignment_department_record(
                    &mut *tx,
                    &tenant_id,
                    &department_assignment_id,
                    &membership,
                    true,
                )
                .await?;
                if department_assignment.organization_membership_id != membership_id {
                    return Err(AssignmentMutationError::Conflict(
                        "iam_department_assignment_changed",
                        "department assignment membership changed before the row lock was acquired",
                    ));
                }
                let headcount = lock_assignment_position(
                    &mut *tx,
                    &tenant_id,
                    &position_id,
                    &organization_id,
                    true,
                )
                .await?;
                if let Some(headcount) = headcount.filter(|headcount| *headcount > 0) {
                    let active: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM iam_position_assignment \
                         WHERE tenant_id = $1 AND organization_id = $2 AND position_id = $3 \
                           AND status = 'active'",
                    )
                    .bind(&tenant_id)
                    .bind(&organization_id)
                    .bind(&position_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(AssignmentMutationError::Database)?;
                    if active >= i64::from(headcount) {
                        return Err(AssignmentMutationError::Conflict(
                            "iam_position_headcount_exceeded",
                            "the position has no remaining headcount",
                        ));
                    }
                }
                let now = Utc::now().to_rfc3339();
                sqlx::query("INSERT INTO iam_position_assignment (id, tenant_id, organization_id, department_assignment_id, position_id, user_id, is_primary, effective_from, status, created_at, updated_at) VALUES ($1,$2,$3,$4,$5,$6,0,$7,'active',$7,$7)")
                    .bind(id)
                    .bind(tenant_id)
                    .bind(organization_id)
                    .bind(department_assignment_id)
                    .bind(position_id)
                    .bind(user_id)
                    .bind(now)
                    .execute(&mut **tx)
                    .await
                    .map_err(AssignmentMutationError::Database)?;
                Ok(())
            })
        },
        |_| true,
    )
    .await
    {
        Ok(()) => appbase_ok(json!({ "assignmentId": id })),
        Err(error) => error.into_response("iam_position_assignment_create_failed"),
    }
}

async fn update_position_assignment(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(assignment_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let assignments = patch_fields(&body);
    let requested_organization_id =
        read_string_field(&body, &["organizationId", "organization_id"]);
    let requested_status = read_string_field(&body, &["status"]);
    let current: Option<(String, String, String, String, String)> = match sqlx::query_as(
        "SELECT department_assignment_id, status, organization_id, user_id, position_id \
         FROM iam_position_assignment WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&assignment_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => {
            return internal_handler_error("iam_position_assignment_update_failed", error)
        }
    };
    let Some((department_assignment_id, current_status, current_organization_id, _, _)) = current
    else {
        return AssignmentMutationError::NotFound("iam_position_assignment_not_found")
            .into_response("iam_position_assignment_update_failed");
    };
    let require_active = requested_status.as_deref().unwrap_or(&current_status) == "active";
    let membership_id: Option<String> = match sqlx::query_scalar(
        "SELECT organization_membership_id FROM iam_department_assignment \
         WHERE tenant_id = $1 AND organization_id = $3 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&department_assignment_id)
    .bind(&current_organization_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => {
            return internal_handler_error("iam_position_assignment_update_failed", error)
        }
    };
    let Some(membership_id) = membership_id else {
        return AssignmentMutationError::NotFound("iam_department_assignment_not_found")
            .into_response("iam_position_assignment_update_failed");
    };
    match execute_assignment_mutation(
        pg,
        &ctx,
        "iam_position_assignment.update",
        "iam_position_assignment",
        assignment_id.clone(),
        || assignment_audit_detail(&assignments),
        |tx| {
            let tenant_id = tenant_id.clone();
            let assignment_id = assignment_id.clone();
            let department_assignment_id = department_assignment_id.clone();
            let membership_id = membership_id.clone();
            let assignments = assignments.clone();
            let requested_organization_id = requested_organization_id.clone();
            Box::pin(async move {
                let membership = lock_assignment_membership(
                    &mut *tx,
                    &tenant_id,
                    &membership_id,
                    require_active,
                )
                .await?;
                let department_assignment = lock_assignment_department_record(
                    &mut *tx,
                    &tenant_id,
                    &department_assignment_id,
                    &membership,
                    require_active,
                )
                .await?;
                if department_assignment.organization_membership_id != membership_id {
                    return Err(AssignmentMutationError::Conflict(
                        "iam_department_assignment_changed",
                        "department assignment membership changed before the row lock was acquired",
                    ));
                }
                let locked: Option<(String, String, String, String, String)> = sqlx::query_as(
                    "SELECT department_assignment_id, status, organization_id, user_id, position_id \
                     FROM iam_position_assignment WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(&tenant_id)
                .bind(&assignment_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(AssignmentMutationError::Database)?;
                let Some((locked_department_assignment_id, _, organization_id, user_id, position_id)) = locked else {
                    return Ok(false);
                };
                if locked_department_assignment_id != department_assignment_id {
                    return Err(AssignmentMutationError::Conflict(
                        "iam_position_assignment_changed",
                        "position assignment department changed before the row lock was acquired",
                    ));
                }
                let effective_organization_id = requested_organization_id
                    .as_deref()
                    .unwrap_or(&organization_id)
                    .to_owned();
                validate_assignment_membership(&membership, &effective_organization_id, &user_id)?;
                lock_assignment_position(
                    &mut *tx,
                    &tenant_id,
                    &position_id,
                    &effective_organization_id,
                    require_active,
                )
                .await?;
                let mut attempt_assignments = assignments;
                attempt_assignments.push((
                    "updated_at".to_owned(),
                    PatchValue::Text(Utc::now().to_rfc3339()),
                ));
                let updated = patch_tenant_row_tx(
                    &mut **tx,
                    &tenant_id,
                    "iam_position_assignment",
                    &assignment_id,
                    &attempt_assignments,
                )
                .await
                .map_err(AssignmentMutationError::Database)?;
                Ok(updated)
            })
        },
        |updated| *updated,
    )
    .await
    {
        Ok(true) => appbase_ok(json!({ "assignmentId": assignment_id })),
        Ok(false) => AssignmentMutationError::NotFound("iam_position_assignment_not_found")
            .into_response("iam_position_assignment_update_failed"),
        Err(error) => error.into_response("iam_position_assignment_update_failed"),
    }
}

/// Tenant lifecycle states registered by `IAM_SPEC.md`: login, token
/// validation, and every protected request reject a non-active tenant, while
/// suspension stays separate from deletion so reactivation and audit remain
/// possible.
const TENANT_STATUSES: [&str; 4] = ["active", "suspended", "disabled", "terminated"];

fn read_tenant_status(body: &Value) -> Result<Option<String>, Response> {
    let Some(status) = read_string_field(body, &["status"]) else {
        return Ok(None);
    };
    let normalized = status.to_ascii_lowercase();
    if !TENANT_STATUSES.contains(&normalized.as_str()) {
        return Err(appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_tenant_invalid_status",
            "status must be one of active, suspended, disabled, terminated",
        ));
    }
    Ok(Some(normalized))
}

fn tenant_row_to_json(row: &sqlx::postgres::PgRow) -> Value {
    let logo: Option<Value> = row
        .get::<Option<String>, _>("logo_resource_snapshot")
        .and_then(|snapshot| serde_json::from_str::<Value>(&snapshot).ok())
        .filter(|value| value.is_object());
    json!({
        "address": row.get::<Option<String>, _>("address"),
        "code": row.get::<String, _>("code"),
        "contactEmail": row.get::<Option<String>, _>("contact_email"),
        "contactPhone": row.get::<Option<String>, _>("contact_phone"),
        "createdAt": row.get::<String, _>("created_at"),
        "description": row.get::<Option<String>, _>("description"),
        "id": row.get::<String, _>("id"),
        "industryCategory": row.get::<Option<String>, _>("industry_category"),
        "logo": logo,
        "logoUrl": logo.as_ref().and_then(media_delivery_url),
        "name": row.get::<String, _>("name"),
        "status": row.get::<String, _>("status"),
        "tenantId": row.get::<String, _>("id"),
        "updatedAt": row.get::<String, _>("updated_at"),
    })
}

/// Column allowlist accepted by tenants.update. Tenant-specific so a stray
/// organization-only field can never reach the tenant table, and profile
/// columns keep their explicit-clear semantics.
fn tenant_patch_fields(body: &Value) -> Result<Vec<(String, PatchValue)>, Response> {
    let mut assignments = Vec::new();
    for (column, keys) in [("code", ["code"].as_slice()), ("name", ["name"].as_slice())] {
        if let Some(value) = read_string_field(body, keys) {
            assignments.push((column.to_owned(), PatchValue::Text(value)));
        }
    }
    if let Some(status) = read_tenant_status(body)? {
        assignments.push(("status".to_owned(), PatchValue::Text(status)));
    }
    for (column, keys) in [
        (
            "industry_category",
            ["industryCategory", "industry_category"].as_slice(),
        ),
        ("description", ["description"].as_slice()),
        (
            "contact_phone",
            ["contactPhone", "contact_phone"].as_slice(),
        ),
        (
            "contact_email",
            ["contactEmail", "contact_email"].as_slice(),
        ),
        ("address", ["address"].as_slice()),
    ] {
        if let Some(value) = read_patch_text(body, keys) {
            assignments.push((
                column.to_owned(),
                value.map_or(PatchValue::NullText, PatchValue::Text),
            ));
        }
    }
    let clears_logo = body.get("logo").map(Value::is_null).unwrap_or(false)
        && read_string_field(body, &["logoUrl", "logo_url"]).is_none();
    if clears_logo {
        assignments.push(("logo_resource_snapshot".to_owned(), PatchValue::NullText));
    } else if let Some(snapshot) = read_tenant_logo_snapshot(body)? {
        assignments.push((
            "logo_resource_snapshot".to_owned(),
            PatchValue::Text(snapshot),
        ));
    }
    Ok(assignments)
}

async fn list_tenants(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, code, name, status, logo_resource_snapshot, industry_category, description, \
                contact_phone, contact_email, address, created_at, updated_at, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_tenant \
         WHERE id = $1 \
           AND ($4::text IS NULL OR LOWER(code) LIKE $4 OR LOWER(name) LIKE $4) \
         LIMIT $2 OFFSET $3"
    )))
    .bind(&tenant_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg)
    .await
    {
        Ok(rows) => appbase_ok(page_json_from_rows(rows, &params, tenant_row_to_json)),
        Err(error) => internal_handler_error("iam_tenants_list_failed", error),
    }
}

async fn create_tenant(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let code = read_string_field(&body, &["code"]);
    let name = read_string_field(&body, &["name"]);
    if code.as_deref().unwrap_or("").is_empty() || name.as_deref().unwrap_or("").is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_tenant_invalid",
            "code and name are required",
        );
    }
    let logo_snapshot = match read_tenant_logo_snapshot(&body) {
        Ok(snapshot) => snapshot,
        Err(response) => return response,
    };
    let industry_category = read_string_field(&body, &["industryCategory", "industry_category"]);
    let description = read_string_field(&body, &["description"]);
    let contact_phone = read_string_field(&body, &["contactPhone", "contact_phone"]);
    let contact_email = read_string_field(&body, &["contactEmail", "contact_email"]);
    let address = read_string_field(&body, &["address"]);
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    let insert_id = id.clone();
    let code_value = code.as_ref().expect("validated").clone();
    let name_value = name.as_ref().expect("validated").clone();
    match directory_create_with_audit(
        pg,
        &ctx,
        "iam_tenant",
        id.clone(),
        json!({ "code": code, "name": name }),
        |tx| Box::pin(async move {
            let code_value = code_value.clone();
            let name_value = name_value.clone();
            let now = now.clone();

                sqlx::query(
                    "INSERT INTO iam_tenant \
                     (id, code, name, status, logo_resource_snapshot, industry_category, description, \
                      contact_phone, contact_email, address, created_at, updated_at) \
                     VALUES ($1, $2, $3, 'active', $4, $5, $6, $7, $8, $9, $10, $10)",
                )
                .bind(&insert_id)
                .bind(&code_value)
                .bind(&name_value)
                .bind(&logo_snapshot)
                .bind(&industry_category)
                .bind(&description)
                .bind(&contact_phone)
                .bind(&contact_email)
                .bind(&address)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await {
        Ok(_) => {
            if let Err(error) = sdkwork_iam_bootstrap::ensure_postgres_tenant_signing_key(pg, &id).await {
                return internal_handler_error("iam_tenant_signing_key_provision_failed", error);
            }
            retrieve_tenant(State(state), ctx, Path(id)).await
        }
        Err(error) => appbase_error(StatusCode::INTERNAL_SERVER_ERROR, "iam_tenant_create_failed", &error),
    }
}

async fn retrieve_tenant(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(tenant_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    match sqlx::query(
        "SELECT id, code, name, status, logo_resource_snapshot, industry_category, description, \
                contact_phone, contact_email, address, created_at, updated_at \
         FROM iam_tenant WHERE id = $1 LIMIT 1",
    )
    .bind(&tenant_id)
    .fetch_optional(pg)
    .await
    {
        Ok(Some(row)) => appbase_ok(tenant_row_to_json(&row)),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_tenant_not_found",
            "tenant not found",
        ),
        Err(error) => internal_handler_error("iam_tenant_retrieve_failed", &error),
    }
}

async fn update_tenant(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(tenant_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    let mut assignments = match tenant_patch_fields(&body) {
        Ok(assignments) => assignments,
        Err(response) => return response,
    };
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));
    if assignments.len() == 1 {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_tenant_invalid",
            "no updatable fields provided",
        );
    }
    let mut set_clause = String::new();
    for (index, (column, _)) in assignments.iter().enumerate() {
        if index > 0 {
            set_clause.push_str(", ");
        }
        set_clause.push_str(column);
        set_clause.push_str(" = $");
        set_clause.push_str(&(index + 2).to_string());
    }
    let sql = format!("UPDATE iam_tenant SET {set_clause} WHERE id = $1");
    let audit_detail = json!({
        "updatedFields": assignments
            .iter()
            .map(|(column, _)| column.as_str())
            .filter(|column| *column != "updated_at")
            .collect::<Vec<_>>()
    });
    let tenant_id_owned = tenant_id.clone();
    let assignments_owned = assignments.clone();
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam_tenant.update",
        "iam_tenant",
        tenant_id_owned.clone(),
        audit_detail,
        |tx| {
            Box::pin(async move {
                let sql = sql.clone();
                let tenant_id = tenant_id_owned.clone();
                let assignments = assignments_owned.clone();

                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str())).bind(&tenant_id);
                for (_, value) in &assignments {
                    query = match value {
                        PatchValue::Text(text) => query.bind(text),
                        PatchValue::Int(int) => query.bind(*int),
                        PatchValue::NullText => query.bind(Option::<String>::None),
                    };
                }
                query
                    .execute(&mut **tx)
                    .await
                    .map(|result| result.rows_affected())
            })
        },
        |rows_affected| *rows_affected > 0,
    )
    .await
    {
        Ok(rows_affected) if rows_affected > 0 => {
            retrieve_tenant(State(state), ctx, Path(tenant_id)).await
        }
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_tenant_not_found",
            "tenant not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_tenant_update_failed",
            &error,
        ),
    }
}

async fn delete_tenant(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(tenant_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    let now = Utc::now().to_rfc3339();
    let tenant_id_owned = tenant_id.clone();
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam_tenant.delete",
        "iam_tenant",
        tenant_id_owned.clone(),
        json!({ "deleted": true }),
        |tx| Box::pin(async move {
let tenant_id = tenant_id_owned.clone();
            let now = now.clone();
            
                sqlx::query(
                    "UPDATE iam_tenant SET status = 'disabled', updated_at = $2 WHERE id = $1 AND status <> 'disabled'",
                )
                .bind(&tenant_id)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|result| result.rows_affected())
            }),
        |rows_affected| *rows_affected > 0,
    )
    .await {
        Ok(rows_affected) if rows_affected > 0 => StatusCode::NO_CONTENT.into_response(),
        Ok(_) => appbase_error(StatusCode::NOT_FOUND, "iam_tenant_not_found", "tenant not found"),
        Err(error) => appbase_error(StatusCode::INTERNAL_SERVER_ERROR, "iam_tenant_delete_failed", &error),
    }
}

async fn list_tenant_members(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(tenant_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, user_id, member_kind, status, joined_at, created_at, updated_at, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_tenant_member \
         WHERE tenant_id = $1 AND status = 'active' \
           AND ($4::text IS NULL OR LOWER(user_id) LIKE $4) \
         ORDER BY joined_at DESC \
         LIMIT $2 OFFSET $3"
    )))
    .bind(&tenant_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg)
    .await
    {
        Ok(rows) => appbase_ok(page_json_from_rows(
            rows,
            &params,
            |row| json!({"id": row.get::<String,_>(0), "memberKind": row.get::<String,_>(3), "status": row.get::<String,_>(4), "tenantId": row.get::<String,_>(1), "userId": row.get::<String,_>(2)}),
        )),
        Err(error) => internal_handler_error("iam_tenant_members_list_failed", &error),
    }
}

async fn create_tenant_member(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(tenant_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    // Never attach a member to a tenant that does not exist: the foreign key
    // would answer with a generic 500 instead of naming the missing tenant.
    match tenant_exists(pg, &tenant_id).await {
        Ok(true) => {}
        Ok(false) => return tenant_not_found_response(),
        Err(error) => return internal_handler_error("iam_tenant_member_create_failed", error),
    }
    let user_id = read_string_field(&body, &["userId", "user_id"]);
    if user_id.as_deref().unwrap_or("").is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_tenant_member_invalid",
            "userId is required",
        );
    }
    let user_id = user_id.expect("validated");
    // The member must be an account of this tenant. An unknown or already
    // deleted user is a `404`, and one that already holds an ACTIVE membership
    // is a `409` — both named the way the console renders them, instead of the
    // 500 a duplicate-key violation would produce.
    match tenant_user_state(pg, &tenant_id, &user_id).await {
        Ok(TenantUserState::Active) => {}
        Ok(TenantUserState::Missing) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_user_not_found",
                "user not found in this tenant",
            )
        }
        Ok(TenantUserState::Inactive) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_user_inactive",
                "the user account is not active and cannot join the tenant",
            )
        }
        Err(error) => return internal_handler_error("iam_tenant_member_create_failed", error),
    }
    match active_tenant_member_exists(pg, &tenant_id, &user_id).await {
        Ok(true) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_tenant_member_exists",
                "the user is already an active member of this tenant",
            )
        }
        Ok(false) => {}
        Err(error) => return internal_handler_error("iam_tenant_member_create_failed", error),
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    let member_kind = read_string_field(&body, &["memberKind", "member_kind"])
        .unwrap_or_else(|| "member".to_owned());
    let id_insert = id.clone();
    let tenant_id_insert = tenant_id.clone();
    let user_id_insert = user_id.clone();
    let member_kind_insert = member_kind.clone();
    match directory_create_with_audit(
        pg,
        &ctx,
        "iam_tenant_member",
        id.clone(),
        json!({ "tenantId": tenant_id, "userId": user_id }),
        |tx| Box::pin(async move {
            sqlx::query("INSERT INTO iam_tenant_member (id, tenant_id, user_id, member_kind, status, joined_at, created_at, updated_at) VALUES ($1,$2,$3,$4,'active',$5,$5,$5)")
                .bind(id_insert)
                .bind(tenant_id_insert)
                .bind(user_id_insert)
                .bind(member_kind_insert)
                .bind(now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
        }),
    ).await {
        Ok(()) => appbase_ok(json!({ "id": id, "tenantId": tenant_id, "userId": user_id })),
        Err(error) => appbase_error(StatusCode::INTERNAL_SERVER_ERROR, "iam_tenant_member_create_failed", &error),
    }
}

async fn update_tenant_member(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((tenant_id, user_id)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    let mut assignments = patch_fields(&body);
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));
    let mut set_clause = String::new();
    for (index, (column, _)) in assignments.iter().enumerate() {
        if index > 0 {
            set_clause.push_str(", ");
        }
        set_clause.push_str(column);
        set_clause.push_str(" = $");
        set_clause.push_str(&(index + 3).to_string());
    }
    let sql =
        format!("UPDATE iam_tenant_member SET {set_clause} WHERE tenant_id = $1 AND user_id = $2");
    let tenant_id_update = tenant_id.clone();
    let user_id_update = user_id.clone();
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam_tenant_member.update",
        "iam_tenant_member",
        user_id.clone(),
        json!({ "userId": user_id }),
        |tx| {
            Box::pin(async move {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                    .bind(tenant_id_update)
                    .bind(user_id_update);
                for (_, value) in assignments {
                    query = match value {
                        PatchValue::Text(text) => query.bind(text),
                        PatchValue::Int(int) => query.bind(int),
                        PatchValue::NullText => query.bind(Option::<String>::None),
                    };
                }
                query
                    .execute(&mut **tx)
                    .await
                    .map(|result| result.rows_affected())
            })
        },
        |rows_affected| *rows_affected > 0,
    )
    .await
    {
        Ok(result) if result > 0 => appbase_ok(json!({ "tenantId": tenant_id, "userId": user_id })),
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_tenant_member_not_found",
            "tenant member not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_tenant_member_update_failed",
            &error,
        ),
    }
}

async fn delete_tenant_member(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((tenant_id, user_id)): Path<(String, String)>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_target_tenant_access(&ctx, &tenant_id) {
        return response;
    }
    // Taking the last tenant owner away would leave the tenant without an
    // administrator who can manage it, so the membership update is refused
    // while another active owner exists.
    match active_tenant_owner_ids(pg, &tenant_id).await {
        Ok(owners) if owners.iter().any(|owner| owner == &user_id) && owners.len() == 1 => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_tenant_owner_required",
                "the tenant must keep at least one active owner member",
            )
        }
        Ok(_) => {}
        Err(error) => return internal_handler_error("iam_tenant_member_delete_failed", error),
    }
    let now = Utc::now().to_rfc3339();
    let tenant_id_owned = tenant_id.clone();
    let user_id_owned = user_id.clone();
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam_tenant_member.delete",
        "iam_tenant_member",
        user_id.clone(),
        json!({ "userId": user_id }),
        |tx| Box::pin(async move {
            sqlx::query("UPDATE iam_tenant_member SET status = 'disabled', updated_at = $3 WHERE tenant_id = $1 AND user_id = $2 AND status <> 'disabled'")
                .bind(tenant_id_owned)
                .bind(user_id_owned)
                .bind(now)
                .execute(&mut **tx)
                .await
                .map(|result| result.rows_affected())
        }),
        |rows_affected| *rows_affected > 0,
    ).await {
        Ok(rows_affected) if rows_affected > 0 => StatusCode::NO_CONTENT.into_response(),
        Ok(_) => appbase_error(StatusCode::NOT_FOUND, "iam_tenant_member_not_found", "tenant member not found"),
        Err(error) => appbase_error(StatusCode::INTERNAL_SERVER_ERROR, "iam_tenant_member_delete_failed", &error),
    }
}

async fn revoke_api_key(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(api_key_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let now = Utc::now().to_rfc3339();
    let tenant_id_update = tenant_id.clone();
    let api_key_id_update = api_key_id.clone();
    let scope_organization_id =
        organization_id_from_context(&ctx).unwrap_or_else(|| "0".to_string());
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam_api_key.revoke",
        "iam_api_key",
        api_key_id.clone(),
        json!({}),
        |tx| {
            Box::pin(async move {
                sqlx::query(
                    "UPDATE iam_api_key SET status = 'revoked', revoked_at = $3, updated_at = $3 \
                         WHERE tenant_id = $1 AND id = $2 AND status <> 'revoked' \
                           AND organization_id = $4",
                )
                .bind(tenant_id_update)
                .bind(api_key_id_update)
                .bind(now)
                .bind(scope_organization_id)
                .execute(&mut **tx)
                .await
                .map(|result| result.rows_affected())
            })
        },
        |rows_affected| *rows_affected > 0,
    )
    .await
    {
        Ok(result) if result > 0 => {
            appbase_ok(json!({ "apiKeyId": api_key_id, "status": "revoked" }))
        }
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_api_key_not_found",
            "api key not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_api_key_revoke_failed",
            &error,
        ),
    }
}

fn permission_within_assigner_scope(permission: &str, granted: &[String]) -> bool {
    granted.iter().any(|candidate| {
        candidate == "*"
            || candidate == permission
            || candidate
                .strip_suffix(".*")
                .is_some_and(|prefix| permission.starts_with(&format!("{prefix}.")))
    })
}

async fn create_api_key(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Some(user_id) = actor_user_id_from_context(&ctx) else {
        return appbase_error(
            StatusCode::UNAUTHORIZED,
            "iam_api_key_actor_required",
            "API key creation requires an authenticated user",
        );
    };
    let name = read_string_field(&body, &["name"]).unwrap_or_default();
    let app_id = read_string_field(&body, &["appId", "app_id"]).unwrap_or_default();
    let organization_id = read_string_field(&body, &["organizationId", "organization_id"])
        .or_else(|| organization_id_from_context(&ctx))
        .unwrap_or_else(|| "0".to_string());
    if name.trim().is_empty() || app_id.trim().is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_api_key_invalid",
            "name and appId are required",
        );
    }
    if let Some(context_organization_id) = organization_id_from_context(&ctx) {
        if context_organization_id != "0" && context_organization_id != organization_id {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_api_key_organization_scope_denied",
                "API key organization must match the caller's organization scope",
            );
        }
    }
    let permission_scope: Vec<String> = body
        .get("permissionScope")
        .or_else(|| body.get("permission_scope"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if permission_scope.is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_api_key_invalid",
            "permissionScope must be a non-empty array",
        );
    }
    let assigner_scope = match assigner_permission_scope(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    if !permission_scope
        .iter()
        .all(|permission| permission_within_assigner_scope(permission, &assigner_scope))
    {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_api_key_scope_exceeds_assigner",
            "permissionScope must not exceed the caller's permission scope",
        );
    }
    if organization_id != "0" {
        let organization_active = sqlx::query(
            "SELECT 1 FROM iam_organization WHERE tenant_id = $1 AND id = $2 AND status = 'active' LIMIT 1",
        )
        .bind(&tenant_id)
        .bind(&organization_id)
        .fetch_optional(pg)
        .await;
        match organization_active {
            Ok(Some(_)) => {}
            Ok(None) => {
                return appbase_error(
                    StatusCode::NOT_FOUND,
                    "iam_api_key_organization_not_found",
                    "organization was not found or is inactive",
                );
            }
            Err(error) => {
                return appbase_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "iam_api_key_organization_lookup_failed",
                    &error.to_string(),
                );
            }
        }
    }
    // `appId` is the installation's deploy application anchor: the key is stored
    // and looked up under that identity, so an IAM runtime app id is rejected
    // here instead of producing a key the anchor gate can never resolve.
    if let Err(error) =
        sdkwork_iam_web_adapter::validate_enabled_tenant_runtime_app(pg, &tenant_id, &app_id).await
    {
        return appbase_error(StatusCode::BAD_REQUEST, "iam_api_key_app_invalid", &error);
    }
    let user_active = sqlx::query(
        "SELECT 1 FROM iam_user WHERE tenant_id = $1 AND id = $2 AND status = 'active' AND is_deleted = 0 LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&user_id)
    .fetch_optional(pg)
    .await;
    match user_active {
        Ok(Some(_)) => {}
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_api_key_user_not_found",
                "API key subject user was not found or is inactive",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_api_key_user_lookup_failed",
                &error.to_string(),
            );
        }
    }

    let environment =
        read_string_field(&body, &["environment"]).unwrap_or_else(|| "prod".to_string());
    let deployment_mode = read_string_field(&body, &["deploymentMode", "deployment_mode"])
        .unwrap_or_else(|| "saas".to_string());
    let expires_at = body
        .get("expiresAt")
        .or_else(|| body.get("expires_at"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let api_key_id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let raw_api_key = format!(
        "sdkwork-ak-{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    let key_hash = sdkwork_iam_web_adapter::hash_api_key_secret(&raw_api_key);
    let key_prefix: String = raw_api_key.chars().take(18).collect();
    let permission_scope_json =
        serde_json::to_string(&permission_scope).unwrap_or_else(|_| "[]".to_string());
    let now = Utc::now().to_rfc3339();
    if let Err(error) = sqlx::query(
        "INSERT INTO iam_api_key (id, tenant_id, organization_id, user_id, app_id, environment, \
         deployment_mode, name, key_hash, key_prefix, permission_scope_json, status, expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'active', $12, $13, $13)",
    )
    .bind(&api_key_id)
    .bind(&tenant_id)
    .bind(&organization_id)
    .bind(&user_id)
    .bind(&app_id)
    .bind(&environment)
    .bind(&deployment_mode)
    .bind(&name)
    .bind(&key_hash)
    .bind(&key_prefix)
    .bind(&permission_scope_json)
    .bind(&expires_at)
    .bind(&now)
    .execute(pg)
    .await
    {
        return appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_api_key_create_failed",
            &error.to_string(),
        );
    }

    appbase_ok(json!({
        "apiKeyId": api_key_id,
        "apiKey": raw_api_key,
        "keyPrefix": key_prefix,
        "name": name,
        "tenantId": tenant_id,
        "organizationId": organization_id,
        "appId": app_id,
        "environment": environment,
        "expiresAt": expires_at,
        "permissionScope": permission_scope,
    }))
}

async fn rotate_api_key(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(api_key_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let row = sqlx::query(
        "SELECT status, organization_id FROM iam_api_key WHERE tenant_id = $1 AND id = $2 LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&api_key_id)
    .fetch_optional(pg)
    .await;
    let row = match row {
        Ok(Some(row)) => row,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_api_key_not_found",
                "api key not found",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_api_key_lookup_failed",
                &error.to_string(),
            );
        }
    };
    let status: String = row.get(0);
    let key_organization_id: String = row.get(1);
    if status != "active" {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_api_key_not_active",
            "only an active API key can be rotated",
        );
    }
    if let Some(context_organization_id) = organization_id_from_context(&ctx) {
        if context_organization_id != "0" && context_organization_id != key_organization_id {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_api_key_not_found",
                "api key not found in the caller's organization scope",
            );
        }
    }
    let raw_api_key = format!(
        "sdkwork-ak-{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    let key_hash = sdkwork_iam_web_adapter::hash_api_key_secret(&raw_api_key);
    let key_prefix: String = raw_api_key.chars().take(18).collect();
    let now = Utc::now().to_rfc3339();
    match sqlx::query(
        "UPDATE iam_api_key SET key_hash = $3, key_prefix = $4, updated_at = $5 \
         WHERE tenant_id = $1 AND id = $2 AND status = 'active' AND organization_id = $6",
    )
    .bind(&tenant_id)
    .bind(&api_key_id)
    .bind(&key_hash)
    .bind(&key_prefix)
    .bind(&now)
    .bind(&key_organization_id)
    .execute(pg)
    .await
    {
        Ok(result) if result.rows_affected() == 1 => appbase_ok(json!({
            "apiKeyId": api_key_id,
            "apiKey": raw_api_key,
            "keyPrefix": key_prefix,
            "organizationId": key_organization_id,
            "rotatedAt": now,
        })),
        Ok(_) => appbase_error(
            StatusCode::CONFLICT,
            "iam_api_key_rotation_conflict",
            "API key changed while it was being rotated",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_api_key_rotate_failed",
            &error.to_string(),
        ),
    }
}

async fn fetch_group_row<'e>(
    pg: &'e PgPool,
    tenant_id: &str,
    group_ref: &str,
) -> Result<Option<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(
        "SELECT id, tenant_id, organization_id, code, name, group_kind, status \
         FROM iam_group \
         WHERE tenant_id = $1 AND (id = $2 OR code = $2) AND status <> 'disabled' \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(group_ref)
    .fetch_optional(pg)
    .await
}

async fn resolve_group_id(pg: &PgPool, tenant_id: &str, group_ref: &str) -> Option<String> {
    fetch_group_row(pg, tenant_id, group_ref)
        .await
        .ok()
        .flatten()
        .map(|row| row.get::<String, _>(0))
}

async fn fetch_service_account_row<'e>(
    pg: &'e PgPool,
    tenant_id: &str,
    service_account_ref: &str,
) -> Result<Option<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(
        "SELECT id, tenant_id, organization_id, code, name, status, credential_kind \
         FROM iam_service_account \
         WHERE tenant_id = $1 AND (id = $2 OR code = $2) AND status <> 'disabled' \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(service_account_ref)
    .fetch_optional(pg)
    .await
}

const GROUP_MEMBER_PRINCIPAL_KINDS: &[&str] =
    &["user", "service_account", "organization_membership"];

fn group_member_principal_kind_allowed(kind: &str) -> bool {
    GROUP_MEMBER_PRINCIPAL_KINDS.contains(&kind)
}

async fn list_groups(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    // Groups are organization-owned: an ORGANIZATION session lists only its
    // own organization's groups, a TENANT session the tenant-level sentinel.
    let organization_id = role_binding_organization_id(&ctx).unwrap_or_else(|| "0".to_owned());
    match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, organization_id, code, name, group_kind, status, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_group \
         WHERE tenant_id = $1 AND status <> 'disabled' \
           AND organization_id = $5 \
           AND ($4::text IS NULL OR LOWER(code) LIKE $4 OR LOWER(name) LIKE $4) \
         ORDER BY code, id \
         LIMIT $2 OFFSET $3"
    )))
    .bind(&tenant_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .bind(&organization_id)
    .fetch_all(pg)
    .await
    {
        Ok(rows) => appbase_ok(page_json_from_rows(rows, &params, group_row_to_json)),
        Err(error) => internal_handler_error("iam_groups_list_failed", error),
    }
}

async fn create_group(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let code = read_string_field(&body, &["code"]);
    let name = read_string_field(&body, &["name"]);
    if code.as_deref().unwrap_or("").is_empty() || name.as_deref().unwrap_or("").is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_group_invalid",
            "code and name are required",
        );
    }
    let organization_id = match guard_organization_scope(
        &ctx,
        read_string_field(&body, &["organizationId", "organization_id"])
            .or_else(|| crate::handlers::organization_id_from_context(&ctx)),
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let group_kind = read_string_field(&body, &["groupKind", "group_kind"])
        .unwrap_or_else(|| "general".to_owned());
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let code_value = code.as_ref().expect("validated").clone();
    let name_value = name.as_ref().expect("validated").clone();
    let tenant_id_insert = tenant_id.clone();
    match directory_create_with_audit(
        pg,
        &ctx,
        "iam_group",
        id.clone(),
        json!({ "code": code }),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let code_value = code_value.clone();
            let name_value = name_value.clone();
            let group_kind = group_kind.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_group \
                     (id, tenant_id, organization_id, code, name, group_kind, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, 'active', $7, $7)",
                )
                .bind(&insert_id)
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&code_value)
                .bind(&name_value)
                .bind(&group_kind)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await
    {
        Ok(_) => match fetch_group_row(pg, &tenant_id, &id).await {
            Ok(Some(row)) => appbase_ok(group_row_to_json(&row)),
            _ => appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_group_create_failed",
                "group created but could not be loaded",
            ),
        },
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_group_create_failed",
            &error,
        ),
    }
}

async fn retrieve_group(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(group_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    match fetch_group_row(pg, &tenant_id, &group_id).await {
        Ok(Some(row)) => appbase_ok(group_row_to_json(&row)),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_group_not_found",
            "group not found",
        ),
        Err(error) => internal_handler_error("iam_group_retrieve_failed", error),
    }
}

async fn update_group(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(group_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let group_id = resolve_group_id(pg, &tenant_id, &group_id)
        .await
        .unwrap_or(group_id);
    let mut assignments = patch_fields(&body);
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));
    match patch_directory_row(pg, &ctx, &tenant_id, "iam_group", &group_id, &assignments).await {
        Ok(true) => retrieve_group(State(state), ctx, Path(group_id)).await,
        Ok(false) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_group_not_found",
            "group not found",
        ),
        Err(error) => internal_handler_error("iam_group_update_failed", error),
    }
}

async fn delete_group(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(group_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let group_id = resolve_group_id(pg, &tenant_id, &group_id)
        .await
        .unwrap_or(group_id);
    soft_delete(
        &state,
        &ctx,
        "iam_group",
        &group_id,
        "iam_group_not_found",
        "iam_group_delete_failed",
    )
    .await
}

async fn list_group_members(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(group_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Some(group_id) = resolve_group_id(pg, &tenant_id, &group_id).await else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_group_not_found",
            "group not found",
        );
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, group_id, principal_kind, principal_id, joined_at, status, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_group_member \
         WHERE tenant_id = $1 AND group_id = $2 AND status <> 'disabled' \
           AND ($5::text IS NULL OR LOWER(principal_id) LIKE $5) \
         ORDER BY joined_at, id \
         LIMIT $3 OFFSET $4"
    )))
    .bind(&tenant_id)
    .bind(&group_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg)
    .await
    {
        Ok(rows) => appbase_ok(page_json_from_rows(rows, &params, group_member_row_to_json)),
        Err(error) => internal_handler_error("iam_group_members_list_failed", error),
    }
}

async fn create_group_member(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(group_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Some(group_id) = resolve_group_id(pg, &tenant_id, &group_id).await else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_group_not_found",
            "group not found",
        );
    };
    let principal_kind =
        read_string_field(&body, &["principalKind", "principal_kind"]).unwrap_or_default();
    let principal_id =
        read_string_field(&body, &["principalId", "principal_id"]).unwrap_or_default();
    if principal_kind.is_empty() || principal_id.is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_group_member_invalid",
            "principalKind and principalId are required",
        );
    }
    if !group_member_principal_kind_allowed(&principal_kind) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_group_member_invalid",
            "principalKind must be user, service_account, or organization_membership",
        );
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    let id_insert = id.clone();
    let tenant_id_insert = tenant_id.clone();
    let group_id_insert = group_id.clone();
    let principal_kind_insert = principal_kind.clone();
    let principal_id_insert = principal_id.clone();
    match execute_mutation_with_audit(
        pg,
        &ctx,
        "iam_group_member.create",
        "iam_group_member",
        format!("{group_id}:{principal_kind}:{principal_id}"),
        json!({ "groupId": group_id, "principalKind": principal_kind, "principalId": principal_id }),
        |tx| Box::pin(async move {
            sqlx::query(
                "INSERT INTO iam_group_member \
                 (id, tenant_id, group_id, principal_kind, principal_id, status, joined_at, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, 'active', $6, $6, $6) \
                 ON CONFLICT (tenant_id, group_id, principal_kind, principal_id) DO UPDATE SET \
                   status = 'active', updated_at = excluded.updated_at",
            )
            .bind(id_insert)
            .bind(tenant_id_insert)
            .bind(group_id_insert)
            .bind(principal_kind_insert)
            .bind(principal_id_insert)
            .bind(now)
            .execute(&mut **tx)
            .await?;
            Ok(())
        }),
    )
    .await
    {
        Ok(_) => match sqlx::query(
            "SELECT id, tenant_id, group_id, principal_kind, principal_id, joined_at, status \
             FROM iam_group_member \
             WHERE tenant_id = $1 AND group_id = $2 AND principal_kind = $3 AND principal_id = $4 \
             LIMIT 1",
        )
        .bind(&tenant_id)
        .bind(&group_id)
        .bind(&principal_kind)
        .bind(&principal_id)
        .fetch_optional(pg)
        .await
        {
            Ok(Some(row)) => appbase_ok(group_member_row_to_json(&row)),
            _ => appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_group_member_create_failed",
                "member created but could not be loaded",
            ),
        },
        Err(error) => appbase_error(StatusCode::INTERNAL_SERVER_ERROR, "iam_group_member_create_failed", &error),
    }
}

async fn delete_group_member(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path((group_id, member_id)): Path<(String, String)>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Some(group_id) = resolve_group_id(pg, &tenant_id, &group_id).await else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_group_not_found",
            "group not found",
        );
    };
    let now = Utc::now().to_rfc3339();
    let tenant_id_update = tenant_id.clone();
    let group_id_update = group_id.clone();
    let member_id_update = member_id.clone();
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam_group_member.delete",
        "iam_group_member",
        member_id.clone(),
        json!({ "groupId": group_id }),
        |tx| {
            Box::pin(async move {
                let result = sqlx::query(
                    "UPDATE iam_group_member SET status = 'disabled', updated_at = $4 \
                 WHERE tenant_id = $1 AND group_id = $2 AND id = $3 AND status <> 'disabled'",
                )
                .bind(tenant_id_update)
                .bind(group_id_update)
                .bind(member_id_update)
                .bind(now)
                .execute(&mut **tx)
                .await?;
                Ok::<u64, sqlx::Error>(result.rows_affected())
            })
        },
        |rows_affected| *rows_affected > 0,
    )
    .await
    {
        Ok(result) if result > 0 => StatusCode::NO_CONTENT.into_response(),
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_group_member_not_found",
            "group member not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_group_member_delete_failed",
            &error,
        ),
    }
}

async fn list_service_accounts(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    // Service accounts are organization-owned: an ORGANIZATION session lists
    // only its own organization's accounts, a TENANT session the sentinel.
    let organization_id = role_binding_organization_id(&ctx).unwrap_or_else(|| "0".to_owned());
    match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, tenant_id, organization_id, code, name, status, credential_kind, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_service_account \
         WHERE tenant_id = $1 AND status <> 'disabled' \
           AND organization_id = $5 \
           AND ($4::text IS NULL OR LOWER(code) LIKE $4 OR LOWER(name) LIKE $4) \
         ORDER BY code, id \
         LIMIT $2 OFFSET $3"
    )))
    .bind(&tenant_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .bind(&organization_id)
    .fetch_all(pg)
    .await
    {
        Ok(rows) => appbase_ok(page_json_from_rows(
            rows,
            &params,
            service_account_row_to_json,
        )),
        Err(error) => internal_handler_error("iam_service_accounts_list_failed", error),
    }
}

async fn create_service_account(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let code = read_string_field(&body, &["code"]);
    let name = read_string_field(&body, &["name"]);
    if code.as_deref().unwrap_or("").is_empty() || name.as_deref().unwrap_or("").is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_service_account_invalid",
            "code and name are required",
        );
    }
    let organization_id = match guard_organization_scope(
        &ctx,
        read_string_field(&body, &["organizationId", "organization_id"])
            .or_else(|| crate::handlers::organization_id_from_context(&ctx)),
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let credential_kind = read_string_field(&body, &["credentialKind", "credential_kind"])
        .unwrap_or_else(|| "api_key".to_owned());
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let code_value = code.as_ref().expect("validated").clone();
    let name_value = name.as_ref().expect("validated").clone();
    let tenant_id_insert = tenant_id.clone();
    match directory_create_with_audit(
        pg,
        &ctx,
        "iam_service_account",
        id.clone(),
        json!({ "code": code }),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let code_value = code_value.clone();
            let name_value = name_value.clone();
            let credential_kind = credential_kind.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_service_account \
                     (id, tenant_id, organization_id, code, name, status, credential_kind, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, 'active', $6, $7, $7)",
                )
                .bind(&insert_id)
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&code_value)
                .bind(&name_value)
                .bind(&credential_kind)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await
    {
        Ok(_) => match fetch_service_account_row(pg, &tenant_id, &id).await {
            Ok(Some(row)) => appbase_ok(service_account_row_to_json(&row)),
            _ => appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_service_account_create_failed",
                "service account created but could not be loaded",
            ),
        },
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_service_account_create_failed",
            &error,
        ),
    }
}

async fn retrieve_service_account(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(service_account_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    match fetch_service_account_row(pg, &tenant_id, &service_account_id).await {
        Ok(Some(row)) => appbase_ok(service_account_row_to_json(&row)),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_service_account_not_found",
            "service account not found",
        ),
        Err(error) => internal_handler_error("iam_service_account_retrieve_failed", error),
    }
}

async fn update_service_account(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(service_account_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let service_account_id = fetch_service_account_row(pg, &tenant_id, &service_account_id)
        .await
        .ok()
        .flatten()
        .map(|row| row.get::<String, _>(0))
        .unwrap_or(service_account_id);
    let mut assignments = patch_fields(&body);
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));
    match patch_directory_row(
        pg,
        &ctx,
        &tenant_id,
        "iam_service_account",
        &service_account_id,
        &assignments,
    )
    .await
    {
        Ok(true) => retrieve_service_account(State(state), ctx, Path(service_account_id)).await,
        Ok(false) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_service_account_not_found",
            "service account not found",
        ),
        Err(error) => internal_handler_error("iam_service_account_update_failed", error),
    }
}

async fn delete_service_account(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(service_account_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let service_account_id = fetch_service_account_row(pg, &tenant_id, &service_account_id)
        .await
        .ok()
        .flatten()
        .map(|row| row.get::<String, _>(0))
        .unwrap_or(service_account_id);
    soft_delete(
        &state,
        &ctx,
        "iam_service_account",
        &service_account_id,
        "iam_service_account_not_found",
        "iam_service_account_delete_failed",
    )
        .await
}

/// Standard organization-surface administrator role (`PERMISSION_STANDARD_SPEC`
/// organization actor). Assigned alongside the `owner` membership so the
/// organization login session resolves an organization-management permission
/// scope instead of the fail-closed `iam:self` fallback.
const ORGANIZATION_SUPER_ADMIN_ROLE_CODE: &str = "org_admin";

/// The appointment transaction must stay `sqlx::Error`-typed, so the role
/// validators' rejections travel as message prefixes and are turned back into
/// the matching problem-detail status after the transaction ends.
const SUPER_ADMIN_SOD_REJECTION_PREFIX: &str = "iam_super_admin_sod_rejected: ";
const SUPER_ADMIN_ASSIGNER_REJECTION_PREFIX: &str =
    "iam_super_admin_assigner_forbidden: ";

/// Columns read by [`super_admin_json`], in the order that builder expects.
const SUPER_ADMIN_SELECT_COLUMNS: &str =
    "m.id, m.organization_id, m.membership_kind, m.user_id, u.username, \
     COALESCE(u.display_name, u.username), u.email, u.phone";

fn super_admin_json(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "assigned": true,
        "displayName": row.get::<String, _>(5),
        "email": row.get::<Option<String>, _>(6),
        "membershipId": row.get::<String, _>(0),
        "membershipKind": row.get::<String, _>(2),
        "organizationId": row.get::<String, _>(1),
        "phone": row.get::<Option<String>, _>(7),
        "userId": row.get::<String, _>(3),
        "username": row.get::<String, _>(4),
    })
}

/// "No super administrator yet" projection for an existing organization.
///
/// The retrieve contract answers one resource envelope even when nothing is
/// assigned, so the console never has to treat `data.item` as optional.
fn organization_without_super_admin_json(organization_id: &str) -> Value {
    json!({
        "assigned": false,
        "displayName": Value::Null,
        "email": Value::Null,
        "membershipId": Value::Null,
        "membershipKind": Value::Null,
        "organizationId": organization_id,
        "phone": Value::Null,
        "userId": Value::Null,
        "username": Value::Null,
    })
}

/// Reads the organization's active `owner` membership.
///
/// `owner` outranks `admin` and `member` in the app-api directory ranking, and
/// it is the organization membership that `IAM_SPEC.md` section 5.1 turns into
/// a `LOGIN_CONTEXT_SELECTION` organization option, so it is the persisted
/// carrier of the organization super administrator.
async fn fetch_organization_super_admin(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
) -> Result<Option<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SUPER_ADMIN_SELECT_COLUMNS} \
         FROM iam_organization_membership m \
         JOIN iam_user u ON u.tenant_id = m.tenant_id AND u.id = m.user_id \
         WHERE m.tenant_id = $1 AND m.organization_id = $2 \
           AND m.membership_kind = 'owner' AND m.status = 'active' \
         ORDER BY m.is_primary DESC, m.joined_at, m.id \
         LIMIT 1"
    )))
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_optional(pg)
    .await
}

async fn retrieve_organization_super_admin(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(organization_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    match fetch_organization_row(pg, &tenant_id, &organization_id).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_organization_not_found",
                "organization not found",
            )
        }
        Err(error) => return internal_handler_error("iam_organization_retrieve_failed", error),
    }
    match fetch_organization_super_admin(pg, &tenant_id, &organization_id).await {
        Ok(Some(row)) => appbase_ok(json!({ "item": super_admin_json(&row) })),
        Ok(None) => appbase_ok(json!({
            "item": organization_without_super_admin_json(&organization_id)
        })),
        Err(error) => internal_handler_error(
            "iam_organization_super_admin_retrieve_failed",
            error,
        ),
    }
}

/// Turns a super-admin appointment rejection back into the matching status.
///
/// A separation-of-duties clash is a conflict the operator resolves by changing
/// the assignment; an insufficient assigner scope is a forbidden action. Every
/// other failure is an internal storage failure and stays a 500.
fn super_admin_mutation_error_response(text: &str) -> Response {
    if let Some(detail) = text
        .split_once(SUPER_ADMIN_SOD_REJECTION_PREFIX)
        .map(|(_, detail)| detail)
    {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_organization_super_admin_role_conflict",
            detail,
        );
    }
    if let Some(detail) = text
        .split_once(SUPER_ADMIN_ASSIGNER_REJECTION_PREFIX)
        .map(|(_, detail)| detail)
    {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_organization_super_admin_assigner_forbidden",
            detail,
        );
    }
    internal_handler_error("iam_organization_super_admin_update_failed", text)
}

/// Promotes `user_id` to the organization's super administrator.
///
/// One transaction performs the whole handover so the organization never ends
/// up with two `owner` rows or none: existing owners other than the target are
/// demoted to `admin` (they keep organization access, they lose the
/// super-administrator rank), the target gets exactly one active `owner`
/// membership, and the standard `org_admin` role is bound to that membership at
/// organization scope. Re-running with the same user is idempotent.
async fn update_organization_super_admin(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(organization_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let certification = match body.get("certified") {
        Some(_) if matches!(&body, Value::Object(fields) if fields.contains_key("userId") || fields.contains_key("user_id")) => {
            return appbase_error(StatusCode::BAD_REQUEST, "iam_organization_certification_invalid", "certified cannot be combined with a user handover");
        }
        Some(value) => match value.as_bool() {
            Some(certified) => Some(certified),
            None => return appbase_error(StatusCode::BAD_REQUEST, "iam_organization_certification_invalid", "certified must be a boolean"),
        },
        None => None,
    };
    let permission_scope = match crate::handlers::assigner_permission_scope(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
        let certification_scope = permission_scope.iter().any(|code| code == "*") && sdkwork_iam_context_service::has_permission_in_scope(&permission_scope, "iam.organization_enterprise_console.manage") && ctx.login_scope() != Some(sdkwork_web_core::WebLoginScope::Organization);
    if certification.is_some() && !certification_scope {
        return appbase_error(StatusCode::FORBIDDEN, "iam_organization_certification_forbidden", "changing certification requires iam.organizations.update");
    }
    let user_id = read_string_field(&body, &["userId", "user_id"]);
    if user_id.is_none() && certification.is_none() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_organization_super_admin_user_required",
            "userId is required",
        );
    }
    match fetch_organization_row(pg, &tenant_id, &organization_id).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_organization_not_found",
                "organization not found",
            )
        }
        Err(error) => return internal_handler_error("iam_organization_retrieve_failed", error),
    }
    // The super administrator is an organization member, so the person must be
    // an active user of the same tenant. Cross-tenant and disabled accounts fail
    // closed instead of being silently enrolled.
    let user_is_active: Option<i32> = if user_id.is_some() { sqlx::query_scalar(
        "SELECT 1 FROM iam_user \
         WHERE tenant_id = $1 AND id = $2 AND status = 'active' AND COALESCE(is_deleted, 0) = 0 \
         LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&user_id)
    .fetch_optional(pg)
    .await
    .unwrap_or(None) } else { Some(1) };
    if user_is_active.is_none() {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_organization_super_admin_user_invalid",
            "the selected user is not an active user of this tenant",
        );
    }
    // The appointed account exists to sign in with the enterprise identity.
    // `login-eligible` organizations are the active, verified ones
    // (`active_organization_memberships_for_user` in the app-api), so an
    // appointment on any other organization would succeed and then never appear
    // as a login option — refuse it instead of reporting a false success.
    let organization_is_login_eligible: Option<i32> = if user_id.is_some() { sqlx::query_scalar(
        "SELECT 1 FROM iam_organization \
         WHERE tenant_id = $1 AND id = $2 AND status = 'active' \
           AND verification_status = 'verified' \
         LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&organization_id)
    .fetch_optional(pg)
    .await
    .unwrap_or(None) } else { Some(1) };
    if organization_is_login_eligible.is_none() {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_organization_super_admin_organization_ineligible",
            "the organization must be active and verified before it can have a super administrator",
        );
    }
    let role_id: Option<String> = if user_id.is_some() { sqlx::query_scalar(
        "SELECT id FROM iam_role \
         WHERE tenant_id = $1 AND code = $2 AND status = 'active' LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(ORGANIZATION_SUPER_ADMIN_ROLE_CODE)
    .fetch_optional(pg)
    .await
    .unwrap_or(None) } else { None };
    if user_id.is_some() && role_id.is_none() {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_organization_super_admin_role_missing",
            "the standard organization administrator role is not materialized for this tenant",
        );
    }
    let Ok(assigner_scope) = assigner_permission_scope(&ctx) else {
        return appbase_error(
            StatusCode::FORBIDDEN,
            "iam_organization_super_admin_assigner_forbidden",
            "the caller permission scope is unavailable",
        );
    };
    // The console status is read from the organization, not inferred from the
    // request: a handover to a user can also return a currently certified org.
    let certification_at_start: Option<bool> = if certification.is_none() {
        match sqlx::query_scalar::<_, String>(
            "SELECT COALESCE(verification_status, 'unverified') FROM iam_organization \
             WHERE tenant_id = $1 AND id = $2",
        ).bind(&tenant_id).bind(&organization_id).fetch_optional(pg).await {
            Ok(Some(status)) => Some(status.eq_ignore_ascii_case("verified")),
            Ok(None) => None,
            Err(error) => return internal_handler_error("iam_organization_super_admin_retrieve_failed", error),
        }
    } else { certification };

    // The mutation closure owns its inputs; the retrieve after commit needs the
    // originals, so the identity tuple is cloned once here instead of borrowed.
    let tx_tenant_id = tenant_id.clone();
    let tx_organization_id = organization_id.clone();
    let audit_detail = json!({
        "organizationId": organization_id.clone(),
        "userId": user_id,
        "certified": certification,
    });
    let result = execute_conditional_mutation_with_audit_typed(
        pg,
        &ctx,
        "iam_organization.super_admin.update",
        "iam_organization",
        organization_id.clone(),
        audit_detail,
        move |tx| {
            Box::pin(async move {
                let now = Utc::now().to_rfc3339();
                if let Some(certified) = certification {
                    let owner_id: Option<String> = sqlx::query_scalar(
                        "SELECT id FROM iam_organization_membership \
                         WHERE tenant_id = $1 AND organization_id = $2 \
                           AND membership_kind = 'owner' AND status = 'active' \
                         ORDER BY is_primary DESC, joined_at, id LIMIT 1 FOR UPDATE",
                    ).bind(&tx_tenant_id).bind(&tx_organization_id).fetch_optional(&mut **tx).await?;
                    let status = if certified { "verified" } else { "revoked" };
                    let updated = sqlx::query(
                        "UPDATE iam_organization SET verification_status = $3, updated_at = $4 \
                         WHERE tenant_id = $1 AND id = $2 \
                           AND status IN ('active', 'disabled') AND COALESCE(verification_status, 'unverified') <> $3",
                    ).bind(&tx_tenant_id).bind(&tx_organization_id).bind(status)
                     .bind(&now).execute(&mut **tx).await?;
                    if updated.rows_affected() != 1 {
                        return Err(sqlx::Error::Protocol("iam_organization_certification_state_conflict: organization is disabled or already has this certification state".to_owned()));
                    }
                    if !certified {
                        sqlx::query("UPDATE iam_session SET revoked_at = $3, updated_at = $3 \
                           WHERE tenant_id = $1 AND organization_id = $2 AND revoked_at IS NULL \
                             AND (login_scope = 'ORGANIZATION' OR (login_scope = 'TENANT' \
                               AND EXISTS (SELECT 1 FROM iam_role_binding b JOIN iam_role r ON r.tenant_id = b.tenant_id \
                                 AND r.id = b.role_id WHERE b.tenant_id = iam_session.tenant_id AND b.organization_id = $2 \
                                   AND b.principal_kind = 'organization_membership' AND b.principal_id IN \
                                     (SELECT m.id FROM iam_organization_membership m WHERE m.tenant_id = $1 \
                                       AND m.organization_id = $2 AND m.user_id = iam_session.user_id AND m.status = 'active') \
                                   AND b.status = 'active' AND r.code = 'org_enterprise_console_admin')))")
                           .bind(&tx_tenant_id).bind(&tx_organization_id).bind(&now)
                           .execute(&mut **tx).await?;
                        sqlx::query("UPDATE iam_enterprise_certification SET status = 'revoked', updated_at = CURRENT_TIMESTAMP \
                           WHERE tenant_id = $1 AND organization_id = $2 AND status = 'verified'")
                           .bind(&tx_tenant_id).bind(&tx_organization_id).execute(&mut **tx).await?;
                    }
                    if let Some(membership_id) = owner_id {
                        crate::organization_enterprise_console::sync_organization_enterprise_console_tx(
                            tx, &tx_tenant_id, &tx_organization_id, &membership_id, certified,
                        ).await.map_err(sqlx::Error::Protocol)?;
                    } else if certified {
                        return Err(sqlx::Error::Protocol("iam_organization_super_admin_required: assign a super administrator before certifying the organization".to_owned()));
                    }
                }
                if let (Some(user_id), Some(role_id)) = (user_id, role_id) {
                // Lock the organization's owner rows first: two concurrent
                // handovers must serialize instead of each demoting the other.
                let current_owners: Vec<(String, String)> = sqlx::query_as(
                    "SELECT id, user_id FROM iam_organization_membership \
                     WHERE tenant_id = $1 AND organization_id = $2 \
                       AND membership_kind = 'owner' AND status = 'active' \
                     FOR UPDATE",
                )
                .bind(&tx_tenant_id)
                .bind(&tx_organization_id)
                .fetch_all(&mut **tx)
                .await?;
                for (membership_id, owner_user_id) in &current_owners {
                    if owner_user_id == &user_id {
                        continue;
                    }
                    sqlx::query(
                        "UPDATE iam_organization_membership \
                         SET membership_kind = 'admin', updated_at = $3 \
                         WHERE tenant_id = $1 AND id = $2",
                    )
                    .bind(&tx_tenant_id)
                    .bind(membership_id)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;
                }

                let existing_owner_id = current_owners
                    .iter()
                    .find(|(_, owner_user_id)| owner_user_id == &user_id)
                    .map(|(membership_id, _)| membership_id.clone());
                let membership_id = match existing_owner_id {
                    Some(membership_id) => membership_id,
                    None => {
                        // Promote the person's existing active membership when
                        // one exists, so their departments, positions, and role
                        // bindings stay attached to the same membership row.
                        let promotable: Option<String> = sqlx::query_scalar(
                            "SELECT id FROM iam_organization_membership \
                             WHERE tenant_id = $1 AND organization_id = $2 AND user_id = $3 \
                               AND status = 'active' \
                             ORDER BY CASE membership_kind \
                                 WHEN 'admin' THEN 0 WHEN 'member' THEN 1 ELSE 2 END, id \
                             LIMIT 1",
                        )
                        .bind(&tx_tenant_id)
                        .bind(&tx_organization_id)
                        .bind(&user_id)
                        .fetch_optional(&mut **tx)
                        .await?;
                        match promotable {
                            Some(membership_id) => {
                                sqlx::query(
                                    "UPDATE iam_organization_membership \
                                     SET membership_kind = 'owner', updated_at = $3 \
                                     WHERE tenant_id = $1 AND id = $2",
                                )
                                .bind(&tx_tenant_id)
                                .bind(&membership_id)
                                .bind(&now)
                                .execute(&mut **tx)
                                .await?;
                                membership_id
                            }
                            None => {
                                let membership_id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
                                sqlx::query(
                                    "INSERT INTO iam_organization_membership \
                                     (id, tenant_id, organization_id, user_id, membership_kind, \
                                      is_primary, status, joined_at, created_at, updated_at) \
                                     VALUES ($1, $2, $3, $4, 'owner', 0, 'active', $5, $5, $5) \
                                     ON CONFLICT (tenant_id, organization_id, user_id, membership_kind) \
                                     DO UPDATE SET status = 'active', updated_at = EXCLUDED.updated_at",
                                )
                                .bind(&membership_id)
                                .bind(&tx_tenant_id)
                                .bind(&tx_organization_id)
                                .bind(&user_id)
                                .bind(&now)
                                .execute(&mut **tx)
                                .await?;
                                membership_id
                            }
                        }
                    }
                };

                // Organization-scoped administrator grant. The separation-of-
                // duties and assigner-scope checks mirror `roleBindings.create`
                // so this shortcut can never grant more than the caller holds.
                sdkwork_iam_bootstrap::ensure_role_assignment_allowed_tx(
                    &mut *tx,
                    &tx_tenant_id,
                    "organization_membership",
                    &membership_id,
                    "organization",
                    &tx_organization_id,
                    ORGANIZATION_SUPER_ADMIN_ROLE_CODE,
                )
                .await
                .map_err(|error| {
                    let (message, source) = error.into_parts();
                    source.unwrap_or_else(|| {
                        sqlx::Error::Protocol(format!(
                            "{SUPER_ADMIN_SOD_REJECTION_PREFIX}{message}"
                        ))
                    })
                })?;
                sdkwork_iam_bootstrap::ensure_role_grant_within_assigner_scope_tx(
                    &mut *tx,
                    &tx_tenant_id,
                    &role_id,
                    &assigner_scope,
                )
                .await
                .map_err(|error| {
                    let (message, source) = error.into_parts();
                    source.unwrap_or_else(|| {
                        sqlx::Error::Protocol(format!(
                            "{SUPER_ADMIN_ASSIGNER_REJECTION_PREFIX}{message}"
                        ))
                    })
                })?;
                sqlx::query(
                    "INSERT INTO iam_role_binding \
                        (id, tenant_id, organization_id, role_id, principal_kind, principal_id, \
                         scope_kind, scope_id, effect, data_scope_kind, effective_from, effective_to, \
                         status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, 'organization_membership', $5, \
                         'organization', $3, 'allow', 'scope', '', '', 'active', $6, $6) \
                     ON CONFLICT (tenant_id, role_id, principal_kind, principal_id, scope_kind, scope_id) \
                     DO UPDATE SET organization_id = EXCLUDED.organization_id, \
                         effect = EXCLUDED.effect, data_scope_kind = EXCLUDED.data_scope_kind, \
                         status = 'active', updated_at = EXCLUDED.updated_at",
                )
                .bind(sdkwork_iam_bootstrap::new_iam_snowflake_id())
                .bind(&tx_tenant_id)
                .bind(&tx_organization_id)
                .bind(&role_id)
                .bind(&membership_id)
                .bind(&now)
                .execute(&mut **tx)
                .await?;
                }
                Ok(true)
            })
        },
        |_| true,
    )
    .await;
    if let Err(error) = result {
        return if error.to_string().contains("iam_organization_super_admin_required") {
            appbase_error(StatusCode::CONFLICT, "iam_organization_super_admin_required", "assign a super administrator before certifying the organization")
        } else if error.to_string().contains("iam_organization_certification_state_conflict") {
            appbase_error(StatusCode::CONFLICT, "iam_organization_certification_state_conflict", "organization is disabled or already has this certification state")
        } else {
            super_admin_mutation_error_response(&error.to_string())
        };
    }
    match fetch_organization_super_admin(pg, &tenant_id, &organization_id).await {
        Ok(Some(row)) => appbase_ok(json!({ "item": {
            "certified": if certification.is_some() { certification.unwrap_or(false) } else {
                match sqlx::query_scalar::<_, String>("SELECT COALESCE(verification_status, 'unverified') \
                  FROM iam_organization WHERE tenant_id = $1 AND id = $2")
                    .bind(&tenant_id).bind(&organization_id).fetch_optional(pg).await {
                        Ok(Some(status)) => status.eq_ignore_ascii_case("verified"),
                        _ => certification_at_start.unwrap_or(false),
                    }
            },
            "assigned": true,
            "displayName": row.get::<String, _>(5),
            "email": row.get::<Option<String>, _>(6),
            "membershipId": row.get::<String, _>(0),
            "membershipKind": row.get::<String, _>(2),
            "organizationId": row.get::<String, _>(1),
            "phone": row.get::<Option<String>, _>(7),
            "userId": row.get::<String, _>(3),
            "username": row.get::<String, _>(4),
        } })),
        Ok(None) if certification.is_some() => {
            let mut item = organization_without_super_admin_json(&organization_id);
            appbase_ok(json!({ "item": item }))
        }
        Ok(None) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_organization_super_admin_update_failed",
            "the super administrator was assigned but could not be loaded",
        ),
        Err(error) => {
            if certification.is_none() { return internal_handler_error(
                "iam_organization_super_admin_retrieve_failed", error,
            ); }
            let mut item = organization_without_super_admin_json(&organization_id);
            item["certified"] = json!(certification == Some(true));
            appbase_ok(json!({ "item": item }))
        },
    }
}

#[cfg(test)]
mod tenant_membership_contract_tests {
    use super::{fnv1a64, hex_u64, tenant_member_id_for, TENANT_MEMBER_KIND_MEMBER};

    /// Operator-created accounts must be login capable in the same transaction
    /// that creates them: login joins `iam_tenant_member` with
    /// `status = 'active'`, so a user + credential pair without that row fails
    /// every sign-in even though the password verifies.
    #[test]
    fn create_user_writes_the_active_tenant_membership_login_joins() {
        let source = include_str!("directory_crud.impl.rs");
        let handler = source
            .split_once("async fn create_user(")
            .expect("user create handler")
            .1
            .split_once("fn user_create_conflict_response")
            .map(|(handler, _)| handler)
            .expect("user create handler boundary");

        assert!(
            handler.contains("INSERT INTO iam_tenant_member"),
            "create_user must write the tenant membership in the same transaction"
        );
        assert!(
            handler.contains("TENANT_MEMBER_KIND_MEMBER"),
            "the created membership must be a regular `member` row"
        );
        assert!(
            handler.contains("ON CONFLICT (tenant_id, user_id, member_kind) DO NOTHING"),
            "a pre-existing membership must be adopted instead of failing the create"
        );
        assert!(
            handler.contains("tenant_member_id_for("),
            "the membership id must use the directory's deterministic form"
        );
        // The membership is written through the audit-scoped transaction handle,
        // so a credential or membership failure rolls the whole create back.
        let membership_write = handler
            .split_once("INSERT INTO iam_tenant_member")
            .expect("tenant membership write")
            .1;
        assert!(
            membership_write.contains(".execute(&mut **tx)"),
            "the membership write must join the user-create transaction"
        );
    }

    #[test]
    fn tenant_member_ids_match_the_app_api_directory_form() {
        assert_eq!(
            "iamtenantmember_100001_iamu_c61c22a7_9c38_4c1a_9b76_fdda3d9a4dce_member",
            tenant_member_id_for(
                "100001",
                "iamu-c61c22a7-9c38-4c1a-9b76-fdda3d9a4dce",
                TENANT_MEMBER_KIND_MEMBER
            )
        );
        // Purely numeric ids stay bare, exactly like the backfill rows.
        assert_eq!(
            "iamtenantmember_100001_388745419775021056_member",
            tenant_member_id_for("100001", "388745419775021056", TENANT_MEMBER_KIND_MEMBER)
        );
    }

    #[test]
    fn tenant_member_ids_are_stable_and_bounded() {
        let long_user = "u".repeat(400);
        let id = tenant_member_id_for("100001", &long_user, TENANT_MEMBER_KIND_MEMBER);
        assert!(
            id.len() <= 128,
            "membership ids must fit the 128-char bound: {}",
            id.len()
        );
        assert!(id.starts_with("iamtenantmember_100001_"));
        assert!(id.ends_with(&hex_u64(fnv1a64(
            format!("iamtenantmember_100001_{long_user}_member").as_bytes()
        ))));
        // Deterministic: a retried create computes the same id.
        assert_eq!(
            id,
            tenant_member_id_for("100001", &long_user, TENANT_MEMBER_KIND_MEMBER)
        );
    }
}

#[cfg(test)]
mod organization_super_admin_contract_tests {
    /// The super-administrator handover is one transaction with three
    /// invariants: the organization keeps exactly one active `owner`, the new
    /// owner gets the standard organization-administrator role bound at
    /// organization scope (so their `login_scope = "ORGANIZATION"` session
    /// resolves a management permission scope), and the appointment is audited.
    #[test]
    fn super_admin_handover_demotes_the_previous_owner_and_binds_org_admin() {
        let source = include_str!("directory_crud.impl.rs");
        let handler = source
            .split_once("async fn update_organization_super_admin")
            .expect("super administrator update handler")
            .1
            .split_once("async fn delete_service_account")
            .map(|(handler, _)| handler)
            .unwrap_or_else(|| {
                source
                    .split_once("async fn update_organization_super_admin")
                    .expect("super administrator update handler")
                    .1
            });

        // Exactly one owner: the previous owner is demoted, never deleted.
        assert!(handler.contains("SET membership_kind = 'admin'"));
        assert!(handler.contains("AND membership_kind = 'owner' AND status = 'active'"));
        assert!(handler.contains("FOR UPDATE"));
        // The promoted membership is reused so departments and role bindings
        // stay attached to the same row.
        assert!(handler.contains("SET membership_kind = 'owner'"));
        // The administrator grant is the standard organization role, bound to
        // the membership principal at organization scope.
        assert!(handler.contains("ORGANIZATION_SUPER_ADMIN_ROLE_CODE"));
        assert!(handler.contains("'organization_membership'"));
        assert!(handler.contains("'organization', $3, 'allow', 'scope'"));
        // Privilege escalation is closed twice: separation of duties and the
        // assigner's own grant scope.
        assert!(handler.contains("ensure_role_assignment_allowed_tx"));
        assert!(handler.contains("ensure_role_grant_within_assigner_scope_tx"));
        // A cross-tenant or disabled account is refused before any write.
        assert!(handler.contains("iam_user \\"));
        assert!(handler.contains("user_is_active"));
        // An organization that would not become a login option is refused too,
        // so the appointment can never report a success the login screen cannot
        // honour.
        assert!(handler.contains("organization_is_login_eligible"));
        assert!(handler.contains("verification_status = 'verified'"));
        // The appointment is audited on the organization aggregate.
        assert!(handler.contains("\"iam_organization.super_admin.update\""));
    }

    #[test]
    fn super_admin_read_reports_an_unassigned_organization() {
        let source = include_str!("directory_crud.impl.rs");
        let projection = source
            .split_once("fn organization_without_super_admin_json")
            .expect("unassigned super administrator projection")
            .1
            .split_once("async fn fetch_organization_super_admin")
            .expect("super administrator read query")
            .0;
        assert!(projection.contains("\"assigned\": false"));
        assert!(projection.contains("\"organizationId\": organization_id"));
    }
}

#[cfg(test)]
mod membership_roster_scope_tests {
    #[test]
    fn roster_binds_the_requested_organization_to_live_authorization() {
        // `include_str!` preserves the checkout's line endings; normalize CRLF
        // so the source assertions match on both Windows and Linux checkouts.
        let source = include_str!("directory_crud.impl.rs").replace("\r\n", "\n");
        let roster = source
            .split_once("async fn organization_membership_roster")
            .expect("membership roster")
            .1
            .split_once("async fn update_organization_membership")
            .expect("next handler")
            .0;
        assert!(roster.contains(".filter(|value| !value.is_empty() && value != \"0\")"));
        assert!(roster.contains("context_organization_id != organization_id"));
        assert!(roster.contains("\"iam.memberships.read\",\n        &organization_id,"));
        assert!(roster.contains("b.organization_id = $3"));
        assert!(roster.contains("b.scope_kind = 'department'"));
        assert!(roster.contains("da.organization_id = $3"));
        assert!(roster.contains("da.user_id = $2"));
        assert!(roster.contains("da.department_id = b.scope_id"));
        assert!(roster.contains("da.status = 'active'"));
        assert!(roster.contains("d.status = 'active'"));
        assert!(roster.contains("dm.id = da.organization_membership_id"));
        assert!(roster.contains("dm.organization_id = $3"));
        assert!(roster.contains("dm.user_id = $2"));
        assert!(roster.contains("dm.status = 'active'"));
        assert!(!roster.contains("b.scope_id = $3"));
    }
}

#[cfg(test)]
mod role_crud_error_tests {
    use super::{role_crud_error_response, RoleCrudError};
    use axum::http::StatusCode;
    use http_body_util::BodyExt;

    #[tokio::test]
    async fn database_diagnostics_are_redacted_from_role_crud_failures() {
        let diagnostic = "password=secret-host-value database=iam_production";
        for failure_code in [
            "iam_role_create_failed",
            "iam_role_update_failed",
            "iam_role_delete_failed",
        ] {
            let response = role_crud_error_response(
                RoleCrudError::Database(sqlx::Error::Protocol(diagnostic.into())),
                failure_code,
            );
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

            let body = BodyExt::collect(response.into_body())
                .await
                .expect("collect error response")
                .to_bytes();
            let payload: serde_json::Value =
                serde_json::from_slice(&body).expect("valid problem JSON");
            assert_eq!(payload["detail"], "An internal error occurred");
            assert!(!String::from_utf8_lossy(&body).contains(diagnostic));
            assert!(!String::from_utf8_lossy(&body).contains("secret-host-value"));
        }
    }

    #[tokio::test]
    async fn duplicate_role_name_maps_to_a_distinct_conflict() {
        let response = role_crud_error_response(
            RoleCrudError::DuplicateName,
            "iam_role_create_failed",
        );
        assert_eq!(response.status(), StatusCode::CONFLICT);

        let body = BodyExt::collect(response.into_body())
            .await
            .expect("collect error response")
            .to_bytes();
        let payload: serde_json::Value =
            serde_json::from_slice(&body).expect("valid problem JSON");
        // Both role conflicts share the platform conflict result code
        // (40901); the wire code (`iam_role_name_exists`) selects it and
        // the detail names the field. Clients must not parse the detail:
        // the console distinguishes code vs name duplicates through its
        // own pre-submit uniqueness check and reserves this conflict for
        // the race it loses.
        assert_eq!(payload["code"], 40901);
        assert_eq!(payload["detail"], "role name already exists");
    }
}

#[cfg(test)]
mod role_bilingual_name_tests {
    use super::{is_valid_role_code, is_valid_role_locale, role_labels_from_body};
    use serde_json::json;

    #[test]
    fn role_codes_follow_the_generated_shape() {
        assert!(is_valid_role_code("department_admin"));
        assert!(is_valid_role_code("department_admin_a1b2c3d4"));
        assert!(is_valid_role_code("ab"));
        assert!(!is_valid_role_code("a"));
        assert!(!is_valid_role_code("Department_Admin"));
        assert!(!is_valid_role_code("1department_admin"));
        assert!(!is_valid_role_code("department-admin"));
        assert!(!is_valid_role_code("department admin"));
        assert!(!is_valid_role_code(""));
        assert!(!is_valid_role_code(&"a".repeat(65)));
    }

    #[test]
    fn role_locales_follow_the_translation_table_check() {
        assert!(is_valid_role_locale("en-US"));
        assert!(is_valid_role_locale("zh-CN"));
        assert!(is_valid_role_locale("en"));
        assert!(!is_valid_role_locale("e"));
        assert!(!is_valid_role_locale("english-US"));
        assert!(!is_valid_role_locale("en_US"));
        assert!(!is_valid_role_locale("en-U"));
        assert!(!is_valid_role_locale(""));
    }

    #[test]
    fn role_labels_are_trimmed_sorted_and_validated() {
        let labels = role_labels_from_body(&json!({
            "labels": { "zh-CN": " 部门管理员 ", "en-US": "Department Admin" }
        }))
        .expect("valid labels");
        assert_eq!(
            labels,
            vec![
                ("en-US".to_owned(), "Department Admin".to_owned()),
                ("zh-CN".to_owned(), "部门管理员".to_owned()),
            ]
        );

        assert!(role_labels_from_body(&json!({ "code": "department_admin" }))
            .expect("legacy body")
            .is_empty());
        assert!(role_labels_from_body(&json!({ "labels": {} }))
            .expect("empty labels")
            .is_empty());
        assert!(role_labels_from_body(&json!({ "labels": { "zh-CN": "  " } })).is_err());
        assert!(role_labels_from_body(&json!({ "labels": { "zh_CN": "部门管理员" } })).is_err());
        assert!(role_labels_from_body(&json!({ "labels": "部门管理员" })).is_err());
    }

    #[test]
    fn role_create_and_update_write_translations_with_unique_mapping() {
        let source = include_str!("directory_crud.impl.rs");
        let create = source
            .split_once("async fn create_role_record")
            .expect("role create record")
            .1
            .split_once("async fn revoke_role_bindings_tx")
            .expect("next helper")
            .0;
        assert!(create.contains("INSERT INTO iam_role_translation"));
        assert!(create.contains("role_unique_violation(&error)"));

        let update = source
            .split_once("async fn update_role_record")
            .expect("role update record")
            .1
            .split_once("async fn soft_delete_role_record")
            .expect("next helper")
            .0;
        assert!(update.contains("INSERT INTO iam_role_translation"));
        assert!(update.contains("ON CONFLICT (role_id, locale)"));
        assert!(update.contains("role_unique_violation(&error)"));

        assert!(source.contains("uk_iam_role_translation_tenant_org_locale_label"));
        assert!(source.contains("uk_iam_role_tenant_org_name"));
    }
}

#[cfg(test)]
mod role_permission_error_tests {
    use super::{
        role_permission_mutation_error_response, RolePermissionMutationError,
        ROLE_PERMISSION_PERMISSION_LOCK_SQL,
    };
    use axum::http::StatusCode;
    use http_body_util::BodyExt;

    #[test]
    fn role_permission_mutations_use_locked_canonical_ids_and_tenant_scope() {
        let source = include_str!("directory_crud.impl.rs");
        assert!(!ROLE_PERMISSION_PERMISSION_LOCK_SQL.contains("tenant_id"));
        assert!(source.contains("mutate(&mut tx, locked_role_id.clone()).await?"));
        let create = source
            .split_once("async fn create_role_permission")
            .expect("role permission create")
            .1
            .split_once("async fn delete_role_permission")
            .expect("role permission delete")
            .0;
        let delete = source
            .split_once("async fn delete_role_permission")
            .expect("role permission delete")
            .1
            .split_once("async fn list_policies")
            .expect("next handler")
            .0;
        assert!(create.contains(".bind(locked_role_id)"));
        assert!(delete.contains(".bind(locked_role_id)"));
    }

    #[tokio::test]
    async fn database_diagnostics_are_redacted_from_permission_mutation_failures() {
        let diagnostic = "password=secret-host-value database=iam_production";
        let response = role_permission_mutation_error_response(
            RolePermissionMutationError::Database(sqlx::Error::Protocol(diagnostic.into())),
            "iam_role_permission_create_failed",
        );
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let body = BodyExt::collect(response.into_body())
            .await
            .expect("collect error response")
            .to_bytes();
        let payload: serde_json::Value = serde_json::from_slice(&body).expect("valid problem JSON");
        assert_eq!(payload["detail"], "An internal error occurred");
        assert!(!String::from_utf8_lossy(&body).contains(diagnostic));
    }
}

#[cfg(test)]
mod organization_create_conflict_tests {
    use super::{organization_code_conflict_response, unique_violation_detail};
    use axum::http::{header, StatusCode};
    use http_body_util::BodyExt;

    /// Regression for trace `fb1b26cd`: re-creating an existing
    /// `(tenant_id, code)` pair answered `500 / 50001` nine times in a row,
    /// because the INSERT's unique violation was never classified.
    #[tokio::test]
    async fn existing_organization_code_is_reported_as_a_conflict() {
        let response = organization_code_conflict_response();
        assert_eq!(StatusCode::CONFLICT, response.status());
        assert_eq!(
            Some("application/problem+json"),
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
        );

        let payload = read_problem(response).await;
        assert_eq!(40901, payload["code"]);
        assert_eq!(409, payload["status"]);
        assert_eq!(
            "an organization with this code already exists",
            payload["detail"]
        );
        assert_eq!("errors.result.40901", payload["i18nKey"]);
    }

    #[test]
    fn organization_duplicate_key_is_classified_as_a_code_conflict() {
        let error = duplicate_key("iam_organization_tenant_id_code_key");

        let detail = unique_violation_detail(&error, "an organization with this code already exists");

        assert_eq!(
            detail.as_deref(),
            Some(
                "an organization with this code already exists \
                 (unique key iam_organization_tenant_id_code_key on iam_organization)"
            )
        );
    }

    #[test]
    fn other_database_errors_stay_internal_failures() {
        for code in ["23503", "42P01", "08006"] {
            let error = sqlx::Error::Database(Box::new(TestDatabaseError {
                code: code.to_owned(),
                table: Some("iam_organization".to_owned()),
                constraint: Some("iam_organization_parent_organization_id_fkey".to_owned()),
            }));
            assert_eq!(
                None,
                unique_violation_detail(&error, "an organization with this code already exists"),
                "SQLSTATE {code} must not be reported as a duplicate-code conflict"
            );
        }
        assert_eq!(
            None,
            unique_violation_detail(
                &sqlx::Error::Protocol("connection closed".to_owned()),
                "an organization with this code already exists",
            )
        );
    }

    fn duplicate_key(index: &str) -> sqlx::Error {
        sqlx::Error::Database(Box::new(TestDatabaseError {
            code: "23505".to_owned(),
            table: Some("iam_organization".to_owned()),
            constraint: Some(index.to_owned()),
        }))
    }

    async fn read_problem(response: axum::response::Response) -> serde_json::Value {
        let body = BodyExt::collect(response.into_body())
            .await
            .expect("collect problem body")
            .to_bytes();
        serde_json::from_slice(&body).expect("valid problem JSON")
    }

    #[derive(Debug)]
    struct TestDatabaseError {
        code: String,
        table: Option<String>,
        constraint: Option<String>,
    }

    impl std::fmt::Display for TestDatabaseError {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(formatter, "database error: {}", self.code)
        }
    }

    impl std::error::Error for TestDatabaseError {}

    impl sqlx::error::DatabaseError for TestDatabaseError {
        fn message(&self) -> &str {
            "database error"
        }

        fn code(&self) -> Option<std::borrow::Cow<'_, str>> {
            Some(std::borrow::Cow::Borrowed(self.code.as_str()))
        }

        fn table(&self) -> Option<&str> {
            self.table.as_deref()
        }

        fn constraint(&self) -> Option<&str> {
            self.constraint.as_deref()
        }

        fn kind(&self) -> sqlx::error::ErrorKind {
            match self.code.as_str() {
                "23505" => sqlx::error::ErrorKind::UniqueViolation,
                "23503" => sqlx::error::ErrorKind::ForeignKeyViolation,
                _ => sqlx::error::ErrorKind::Other,
            }
        }

        fn as_error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
            self
        }

        fn as_error_mut(&mut self) -> &mut (dyn std::error::Error + Send + Sync + 'static) {
            self
        }

        fn into_error(self: Box<Self>) -> Box<dyn std::error::Error + Send + Sync + 'static> {
            self
        }
    }
}

#[cfg(test)]
mod policy_json_tests {
    use super::read_policy_json;
    use serde_json::json;

    #[test]
    fn structured_sdk_policy_is_serialized_for_database_storage() {
        let body = json!({
            "policy": {
                "policyCategory": "code-engine-sandbox",
                "scopeType": "tenant",
                "scopeId": "tenant-1",
                "accessMode": "all-drives",
                "allowedDirectories": []
            }
        });

        let stored = read_policy_json(&body).expect("serialize structured SDK policy");
        let value: serde_json::Value = serde_json::from_str(&stored).expect("valid policy JSON");

        assert_eq!(value["accessMode"], "all-drives");
        assert_eq!(value["scopeId"], "tenant-1");
    }
}

/// Database-backed regression for trace `fb1b26cd`.
///
/// The production cluster already held `(tenant_id, code) = (100001, 'ceshi')`,
/// and every retried `POST .../iam/organizations` answered `500 / 50001`
/// because the INSERT's unique violation was never classified. The classifier
/// below must read the real constraint exactly as PostgreSQL reports it, so the
/// handler answers `409 / iam_organization_code_conflict` instead.
///
/// Skips when no PostgreSQL is reachable so the workspace unit-test run stays
/// portable (`RUST_CODE_SPEC` section 12).
#[cfg(test)]
mod organization_code_constraint_tests {
    use super::unique_violation_detail;
    use chrono::Utc;
    use sqlx::PgPool;
    use std::time::Duration;

    /// Disposable tenant for this test; never the shared seeded tenant.
    const TEST_TENANT_ID: &str = "iam-test-org-code-conflict";

    #[tokio::test]
    async fn duplicate_organization_code_is_classified_from_the_live_constraint() {
        let app_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        sdkwork_iam_database_host::unified_postgres_env::apply_workspace_postgres_env(&app_root);
        let Ok(url) = std::env::var("SDKWORK_DATABASE_URL") else {
            return;
        };
        if url.trim().is_empty() {
            return;
        }
        let pool = match sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&url)
            .await
        {
            Ok(pool) => pool,
            Err(error) => {
                eprintln!(
                    "SKIP duplicate_organization_code_is_classified_from_the_live_constraint: {error}"
                );
                return;
            }
        };

        let now = Utc::now().to_rfc3339();
        // `iam_organization_tenant_fk` requires a real tenant row; seed a
        // disposable one instead of writing into the shared seeded tenant.
        sqlx::query(
            "INSERT INTO iam_tenant (id, code, name, status, created_at, updated_at) \
             VALUES ($1, $1, 'Organization Code Conflict Fixture', 'active', $2, $2) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(TEST_TENANT_ID)
        .bind(&now)
        .execute(&pool)
        .await
        .expect("seed the disposable fixture tenant");
        let inserted = insert_organization(&pool, "iamorg-conflict-a", "ceshi", &now).await;
        if let Err(error) = inserted {
            eprintln!(
                "SKIP duplicate_organization_code_is_classified_from_the_live_constraint: {error}"
            );
            pool.close().await;
            return;
        }

        let duplicate = insert_organization(&pool, "iamorg-conflict-b", "ceshi", &now)
            .await
            .expect_err("the unique key must reject a second row with the same code");
        match unique_violation_detail(&duplicate, "an organization with this code already exists") {
            Some(detail) => assert_eq!(
                "an organization with this code already exists \
                 (unique key iam_organization_tenant_id_code_key on iam_organization)",
                detail
            ),
            None => panic!("duplicate organization code must classify as a conflict: {duplicate}"),
        }

        // A different failure on the same statement (missing column) must stay
        // an internal failure instead of being reported as a code clash.
        let unrelated = sqlx::query("INSERT INTO iam_organization (id, tenant_id) VALUES ($1, $2)")
            .bind("iamorg-conflict-c")
            .bind(TEST_TENANT_ID)
            .execute(&pool)
            .await
            .expect_err("an incomplete INSERT must fail");
        assert_eq!(
            None,
            unique_violation_detail(&unrelated, "an organization with this code already exists"),
            "a non-unique database error must stay an internal failure"
        );

        sqlx::query("DELETE FROM iam_organization_closure WHERE tenant_id = $1")
            .bind(TEST_TENANT_ID)
            .execute(&pool)
            .await
            .expect("clean closure rows");
        sqlx::query("DELETE FROM iam_organization WHERE tenant_id = $1")
            .bind(TEST_TENANT_ID)
            .execute(&pool)
            .await
            .expect("clean organization rows");
        sqlx::query("DELETE FROM iam_tenant WHERE id = $1")
            .bind(TEST_TENANT_ID)
            .execute(&pool)
            .await
            .expect("clean fixture tenant");
        pool.close().await;
    }

    async fn insert_organization(
        pool: &PgPool,
        id: &str,
        code: &str,
        now: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO iam_organization \
             (id, tenant_id, code, name, organization_kind, tenant_boundary_kind, \
              data_boundary_kind, verification_status, path, status, created_at, updated_at) \
             VALUES ($1, $2, $3, 'Conflict Fixture', 'enterprise', 'shared', 'organization', \
                     'verified', $4, 'active', $5, $5)",
        )
        .bind(id)
        .bind(TEST_TENANT_ID)
        .bind(code)
        .bind(format!("/{code}"))
        .bind(now)
        .execute(pool)
        .await
        .map(|_| ())
    }
}
