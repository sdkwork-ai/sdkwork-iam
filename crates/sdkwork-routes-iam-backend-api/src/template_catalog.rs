//! Industry template catalog for directory departments and organization roles.
//!
//! The database owns the template catalog (`iam_industry`,
//! `iam_department_template*`, `iam_role_template*`). This module exposes the
//! maintenance surface used by the IAM admin console and the initialization
//! surface used by organization consoles:
//!
//! * department templates are read by the organization console and
//!   instantiated through the ordinary department API (one call per node, so
//!   the operator keeps progress and per-node error reporting);
//! * role templates are applied server-side in one transaction: every role in
//!   the template is created (or reused) inside the caller's resolved
//!   tenant/organization scope together with its localized labels and its
//!   permission grants. Permission patterns are expanded against the live
//!   permission catalog at apply time, so later module capabilities matching a
//!   pattern are granted automatically without editing templates.
//!
//! Template rows are platform catalog content (global reference data), like
//! `iam_permission_resource`: reads are tenant-neutral, writes require platform
//! catalog access (`ensure_platform_catalog_access`).

use std::collections::{BTreeSet, HashMap};

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Response,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use sdkwork_web_core::WebRequestContext;
use serde_json::{json, Value};
use sqlx::{postgres::PgRow, PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::backend_audit::record_backend_mutation_audit_tx;
use crate::backend_sql::{
    internal_handler_error, list_page_params_or_error, list_search_pattern, page_json,
    read_i32_field, read_string_field, unique_violation_detail,
};
use crate::handlers::{
    appbase_created, appbase_error, appbase_ok, ensure_platform_catalog_access,
    ensure_session_organization_matches, organization_id_from_context, postgres_pool_or_error,
    tenant_id_from_context, BackendIamState,
};

const DEPARTMENT_TEMPLATE_SELECT: &str = "\
    SELECT t.id, t.code, t.industry_code, i.name AS industry_name, i.name_en AS industry_name_en, \
           t.name, t.name_en, t.description, t.description_en, t.status, t.sort_order, \
           t.version, t.built_in, t.created_at, t.updated_at \
    FROM iam_department_template t \
    JOIN iam_industry i ON i.code = t.industry_code";

const ROLE_TEMPLATE_SELECT: &str = "\
    SELECT t.id, t.code, t.industry_code, i.name AS industry_name, i.name_en AS industry_name_en, \
           t.name, t.name_en, t.description, t.description_en, t.status, t.sort_order, \
           t.version, t.built_in, t.created_at, t.updated_at \
    FROM iam_role_template t \
    JOIN iam_industry i ON i.code = t.industry_code";

pub(crate) fn apply_template_catalog_routes(
    router: Router<BackendIamState>,
) -> Router<BackendIamState> {
    router
        .route(
            "/backend/v3/api/iam/department_templates",
            get(list_department_templates).post(create_department_template),
        )
        .route(
            "/backend/v3/api/iam/department_templates/{templateId}",
            get(retrieve_department_template)
                .patch(update_department_template)
                .delete(delete_department_template),
        )
        .route(
            "/backend/v3/api/iam/department_templates/{templateId}/apply",
            post(apply_department_template),
        )
        .route(
            "/backend/v3/api/iam/role_templates",
            get(list_role_templates).post(create_role_template),
        )
        .route(
            "/backend/v3/api/iam/role_templates/{templateId}",
            get(retrieve_role_template)
                .patch(update_role_template)
                .delete(delete_role_template),
        )
        .route(
            "/backend/v3/api/iam/role_templates/{templateId}/apply",
            post(apply_role_template),
        )
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn optional_text_field(body: &Value, keys: &[&str]) -> Option<Option<String>> {
    for key in keys {
        if let Some(value) = body.get(*key) {
            if value.is_null() {
                return Some(None);
            }
            return Some(
                value
                    .as_str()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    None
}

fn is_valid_template_code(code: &str) -> bool {
    let mut chars = code.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_lowercase())
        && code.len() >= 2
        && code.len() <= 64
        && chars.all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

fn is_valid_role_code(code: &str) -> bool {
    let mut chars = code.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_lowercase())
        && code.len() >= 2
        && code.len() <= 64
        && chars.all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        })
}

fn normalized_status(body: &Value) -> String {
    read_string_field(body, &["status"])
        .unwrap_or_else(|| "active".to_string())
        .to_ascii_lowercase()
}

fn is_valid_status(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

fn row_text(row: &PgRow, column: &str) -> String {
    row.try_get::<String, _>(column).unwrap_or_default()
}

fn row_optional_text(row: &PgRow, column: &str) -> Option<String> {
    row.try_get::<Option<String>, _>(column).ok().flatten()
}

fn row_i32(row: &PgRow, column: &str) -> i32 {
    row.try_get::<i32, _>(column).unwrap_or(0)
}

fn template_base_json(row: &PgRow) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    map.insert("id".into(), json!(row_text(row, "id")));
    map.insert("code".into(), json!(row_text(row, "code")));
    map.insert("industryCode".into(), json!(row_text(row, "industry_code")));
    map.insert("industryName".into(), json!(row_text(row, "industry_name")));
    map.insert(
        "industryNameEn".into(),
        json!(row_optional_text(row, "industry_name_en")),
    );
    map.insert("name".into(), json!(row_text(row, "name")));
    map.insert("nameEn".into(), json!(row_optional_text(row, "name_en")));
    map.insert(
        "description".into(),
        json!(row_optional_text(row, "description")),
    );
    map.insert(
        "descriptionEn".into(),
        json!(row_optional_text(row, "description_en")),
    );
    map.insert("status".into(), json!(row_text(row, "status")));
    map.insert("sortOrder".into(), json!(row_i32(row, "sort_order")));
    map.insert("version".into(), json!(row_i32(row, "version")));
    map.insert(
        "builtIn".into(),
        json!(row.try_get::<bool, _>("built_in").unwrap_or(false)),
    );
    map.insert(
        "createdAt".into(),
        json!(row_optional_text(row, "created_at")),
    );
    map.insert(
        "updatedAt".into(),
        json!(row_optional_text(row, "updated_at")),
    );
    map
}

async fn fetch_department_template_row(
    pg: &PgPool,
    template_id: &str,
) -> Result<Option<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "{DEPARTMENT_TEMPLATE_SELECT} WHERE t.id = $1 OR t.code = $1 LIMIT 1"
    )))
    .bind(template_id)
    .fetch_optional(pg)
    .await
}

async fn fetch_department_nodes(
    pg: &PgPool,
    template_id: &str,
) -> Result<Vec<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(
        "SELECT id, template_id, parent_id, name, name_en, sort_order \
         FROM iam_department_template_node WHERE template_id = $1 \
         ORDER BY sort_order, id",
    )
    .bind(template_id)
    .fetch_all(pg)
    .await
}

fn department_node_json(
    nodes: &[sqlx::postgres::PgRow],
    template_id: &str,
    parent_id: Option<&str>,
) -> Vec<Value> {
    nodes
        .iter()
        .filter(|row| row_text(row, "template_id") == template_id)
        .filter(|row| match parent_id {
            Some(parent) => row_optional_text(row, "parent_id").as_deref() == Some(parent),
            None => row_optional_text(row, "parent_id").is_none(),
        })
        .map(|row| {
            let id = row_text(row, "id");
            json!({
                "id": id,
                "name": row_text(row, "name"),
                "nameEn": row_optional_text(row, "name_en"),
                "sortOrder": row_i32(row, "sort_order"),
                "children": department_node_json(nodes, template_id, Some(&id)),
            })
        })
        .collect()
}

fn department_template_json(row: &sqlx::postgres::PgRow, nodes: &[sqlx::postgres::PgRow]) -> Value {
    let mut map = template_base_json(row);
    let template_id = row_text(row, "id");
    let roots = department_node_json(nodes, &template_id, None);
    map.insert(
        "root".into(),
        roots.into_iter().next().unwrap_or(Value::Null),
    );
    Value::Object(map)
}

#[derive(Clone, Debug)]
struct DepartmentTemplateNodeData {
    name: String,
    name_en: Option<String>,
    children: Vec<DepartmentTemplateNodeData>,
}

fn department_template_node_data(
    nodes: &[sqlx::postgres::PgRow],
    template_id: &str,
    parent_id: Option<&str>,
) -> Vec<DepartmentTemplateNodeData> {
    nodes
        .iter()
        .filter(|row| row_text(row, "template_id") == template_id)
        .filter(|row| match parent_id {
            Some(parent) => row_optional_text(row, "parent_id").as_deref() == Some(parent),
            None => row_optional_text(row, "parent_id").is_none(),
        })
        .map(|row| {
            let id = row_text(row, "id");
            DepartmentTemplateNodeData {
                name: row_text(row, "name"),
                name_en: row_optional_text(row, "name_en"),
                children: department_template_node_data(nodes, template_id, Some(&id)),
            }
        })
        .collect()
}

fn uses_chinese_locale(locale: &str) -> bool {
    locale.trim().to_ascii_lowercase().starts_with("zh")
}

fn localized_department_name(node: &DepartmentTemplateNodeData, locale: &str) -> String {
    let name = node.name.trim();
    if uses_chinese_locale(locale) {
        return name.to_owned();
    }
    node.name_en
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(name)
        .to_owned()
}

fn excluded_top_level_indexes(body: &Value) -> Result<BTreeSet<usize>, String> {
    let Some(value) = body
        .get("excludedTopLevelIndexes")
        .or_else(|| body.get("excluded_top_level_indexes"))
    else {
        return Ok(BTreeSet::new());
    };
    if value.is_null() {
        return Ok(BTreeSet::new());
    }
    let Some(items) = value.as_array() else {
        return Err("excludedTopLevelIndexes must be an array".to_owned());
    };
    let mut indexes = BTreeSet::new();
    for item in items {
        let Some(index) = item.as_u64().and_then(|value| usize::try_from(value).ok()) else {
            return Err("excludedTopLevelIndexes must contain non-negative integers".to_owned());
        };
        indexes.insert(index);
    }
    Ok(indexes)
}

#[derive(Clone)]
struct ExistingDepartmentNode {
    id: String,
    parent_id: Option<String>,
    name: String,
    path: String,
    status: String,
}

struct PendingDepartmentNode {
    name: String,
    children: Vec<DepartmentTemplateNodeData>,
    parent_id: Option<String>,
    parent_path: Option<String>,
    sort_order: i32,
    is_template_root: bool,
}

async fn fetch_existing_department_nodes(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
) -> Result<Vec<ExistingDepartmentNode>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, parent_department_id, name, path, status \
         FROM iam_department WHERE tenant_id = $1 AND organization_id = $2",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .fetch_all(pg)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ExistingDepartmentNode {
            id: row_text(&row, "id"),
            parent_id: row_optional_text(&row, "parent_department_id"),
            name: row_text(&row, "name"),
            path: row_optional_text(&row, "path").unwrap_or_default(),
            status: row_text(&row, "status"),
        })
        .collect())
}

/// Applies one industry department template in a single server-side pass.
///
/// This is the managed counterpart of the old per-node console loop: the
/// template tree, duplicate-root / mount-conflict validation, generated
/// department codes, paths, sort order, closure rows and audit record are all
/// resolved inside the owning IAM backend, so any client can initialize the
/// same organization structure without reimplementing those rules.
async fn apply_department_template(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(template_id): Path<String>,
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
    let caller_org =
        organization_id_from_context(&ctx).filter(|value| !value.is_empty() && value != "0");
    let requested_org = read_string_field(&body, &["organizationId", "organization_id"]);
    let organization_id = match (caller_org.as_deref(), requested_org.as_deref()) {
        (Some(caller), Some(requested)) if requested != "0" && requested != caller => {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_department_template_cross_organization_forbidden",
                "organization sessions may only apply department templates to their own organization",
            );
        }
        (Some(caller), _) => caller.to_string(),
        (None, Some(requested)) if requested != "0" => requested.to_string(),
        _ => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_template_invalid_organization",
                "organizationId is required for department template initialization",
            );
        }
    };
    if let Err(response) = ensure_session_organization_matches(&ctx, &organization_id) {
        return response;
    }
    match sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM iam_organization \
         WHERE tenant_id = $1 AND id = $2 AND status = 'active')",
    )
    .bind(&tenant_id)
    .bind(&organization_id)
    .fetch_one(pg)
    .await
    {
        Ok(true) => {}
        Ok(false) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_template_invalid_organization",
                "organizationId does not identify an active organization in this tenant",
            );
        }
        Err(error) => return internal_handler_error("iam_department_template_apply_failed", error),
    }

    let template = match fetch_department_template_row(pg, &template_id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_department_template_not_found",
                "department template not found",
            );
        }
        Err(error) => return internal_handler_error("iam_department_template_apply_failed", error),
    };
    let resolved_template_id = row_text(&template, "id");
    if row_text(&template, "status") != "active" {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_department_template_disabled",
            "department template is disabled and cannot be applied",
        );
    }
    let node_rows = match fetch_department_nodes(pg, &resolved_template_id).await {
        Ok(rows) => rows,
        Err(error) => return internal_handler_error("iam_department_template_apply_failed", error),
    };
    let root = department_template_node_data(&node_rows, &resolved_template_id, None)
        .into_iter()
        .next();
    let Some(root) = root else {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_department_template_empty",
            "department template has no department nodes",
        );
    };
    let locale = read_string_field(&body, &["locale"]).unwrap_or_else(|| "en-US".to_owned());
    let root_name = read_string_field(&body, &["rootName", "root_name"])
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| localized_department_name(&root, &locale));
    if root_name.is_empty() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_template_invalid",
            "rootName must not be empty",
        );
    }
    let excluded = match excluded_top_level_indexes(&body) {
        Ok(indexes) => indexes,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_template_invalid",
                &message,
            );
        }
    };
    if excluded.iter().any(|index| *index >= root.children.len()) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_template_invalid",
            "excludedTopLevelIndexes contains an index outside the template root children",
        );
    }
    let included_children: Vec<DepartmentTemplateNodeData> = root
        .children
        .iter()
        .enumerate()
        .filter(|(index, _)| !excluded.contains(index))
        .map(|(_, child)| child.clone())
        .collect();
    let existing = match fetch_existing_department_nodes(pg, &tenant_id, &organization_id).await {
        Ok(items) => items,
        Err(error) => return internal_handler_error("iam_department_template_apply_failed", error),
    };
    let mount_parent_id = read_string_field(&body, &["mountParentId", "mount_parent_id"]);
    let mount_parent = match mount_parent_id.as_deref() {
        Some(parent_id) => {
            let Some(parent) = existing
                .iter()
                .find(|department| department.id == parent_id)
            else {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_department_template_invalid",
                    "mountParentId does not identify a department in the target organization",
                );
            };
            if parent.status == "disabled" {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_department_template_invalid",
                    "mountParentId must identify an active department",
                );
            }
            for child in &included_children {
                let child_name = localized_department_name(child, &locale);
                if existing.iter().any(|department| {
                    department.parent_id.as_deref() == Some(parent_id)
                        && department.name.trim() == child_name.trim()
                }) {
                    return appbase_error(
                        StatusCode::CONFLICT,
                        "iam_department_template_mount_conflict",
                        "a department with this name already exists under the target department",
                    );
                }
            }
            Some(parent.clone())
        }
        None => {
            if existing.iter().any(|department| {
                department.parent_id.is_none() && department.name.trim() == root_name.trim()
            }) {
                return appbase_error(
                    StatusCode::CONFLICT,
                    "iam_department_template_root_exists",
                    "a root department with this name already exists",
                );
            }
            None
        }
    };

    let mut stack: Vec<PendingDepartmentNode> = Vec::new();
    let mut root_department_id: Option<String> = None;
    if let Some(parent) = &mount_parent {
        root_department_id = Some(parent.id.clone());
        for (index, child) in included_children.iter().enumerate().rev() {
            stack.push(PendingDepartmentNode {
                name: localized_department_name(child, &locale),
                children: child.children.clone(),
                parent_id: Some(parent.id.clone()),
                parent_path: Some(parent.path.clone()),
                sort_order: i32::try_from(index).unwrap_or(i32::MAX),
                is_template_root: false,
            });
        }
    } else {
        stack.push(PendingDepartmentNode {
            name: root_name.clone(),
            children: included_children,
            parent_id: None,
            parent_path: None,
            sort_order: 0,
            is_template_root: true,
        });
    }

    let now = Utc::now();
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => return internal_handler_error("iam_department_template_apply_failed", error),
    };
    let mut created: Vec<Value> = Vec::new();
    while let Some(pending) = stack.pop() {
        let department_id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
        let code = format!("dept-{}", Uuid::new_v4());
        let path = match &pending.parent_path {
            Some(parent_path) => format!("{parent_path}/{code}"),
            None => format!("/{organization_id}/{code}"),
        };
        if let Err(error) = sqlx::query(
            "INSERT INTO iam_department (id, tenant_id, organization_id, parent_department_id, code, name, department_kind, path, sort_order, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, 'standard', $7, $8, 'active', $9, $9)",
        )
        .bind(&department_id)
        .bind(&tenant_id)
        .bind(&organization_id)
        .bind(&pending.parent_id)
        .bind(&code)
        .bind(&pending.name)
        .bind(&path)
        .bind(pending.sort_order)
        .bind(now)
        .execute(&mut *tx)
        .await
        {
            return internal_handler_error("iam_department_template_apply_failed", error);
        }
        if let Err(error) = sdkwork_iam_module_registry::ensure_department_closure_postgres_tx(
            &mut tx,
            &tenant_id,
            &organization_id,
            &department_id,
            pending.parent_id.as_deref(),
            now,
        )
        .await
        {
            return internal_handler_error("iam_department_template_apply_failed", error);
        }
        if pending.is_template_root {
            root_department_id = Some(department_id.clone());
        }
        created.push(json!({
            "departmentId": department_id.clone(),
            "name": pending.name.clone(),
            "parentDepartmentId": pending.parent_id.clone(),
            "sortOrder": pending.sort_order,
        }));
        for (index, child) in pending.children.iter().enumerate().rev() {
            stack.push(PendingDepartmentNode {
                name: localized_department_name(child, &locale),
                children: child.children.clone(),
                parent_id: Some(department_id.clone()),
                parent_path: Some(path.clone()),
                sort_order: i32::try_from(index).unwrap_or(i32::MAX),
                is_template_root: false,
            });
        }
    }
    let created_count = created.len();
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_department_template.apply",
        "iam_department_template",
        &resolved_template_id,
        json!({
            "templateCode": row_text(&template, "code"),
            "organizationId": organization_id,
            "rootDepartmentId": root_department_id.clone(),
            "createdCount": created_count,
        }),
    )
    .await
    {
        return internal_handler_error("iam_department_template_apply_failed", error);
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_department_template_apply_failed", error);
    }
    appbase_created(json!({
        "templateId": resolved_template_id,
        "templateCode": row_text(&template, "code"),
        "organizationId": organization_id,
        "rootDepartmentId": root_department_id,
        "createdCount": created_count,
        "created": created,
    }))
}

async fn fetch_role_template_row(
    pg: &PgPool,
    template_id: &str,
) -> Result<Option<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "{ROLE_TEMPLATE_SELECT} WHERE t.id = $1 OR t.code = $1 LIMIT 1"
    )))
    .bind(template_id)
    .fetch_optional(pg)
    .await
}

async fn fetch_role_template_items(
    pg: &PgPool,
    template_id: &str,
) -> Result<Vec<sqlx::postgres::PgRow>, sqlx::Error> {
    sqlx::query(
        "SELECT id, role_code, name, name_en, description, description_en, sort_order, \
                permission_patterns \
         FROM iam_role_template_item WHERE template_id = $1 \
         ORDER BY sort_order, role_code",
    )
    .bind(template_id)
    .fetch_all(pg)
    .await
}

fn role_item_json(row: &sqlx::postgres::PgRow) -> Value {
    let patterns: Vec<String> = row
        .try_get::<Value, _>("permission_patterns")
        .ok()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    json!({
        "roleCode": row_text(row, "role_code"),
        "name": row_text(row, "name"),
        "nameEn": row_optional_text(row, "name_en"),
        "description": row_optional_text(row, "description"),
        "descriptionEn": row_optional_text(row, "description_en"),
        "sortOrder": row_i32(row, "sort_order"),
        "permissionPatterns": patterns,
    })
}

fn role_template_json(row: &sqlx::postgres::PgRow, items: &[sqlx::postgres::PgRow]) -> Value {
    let mut map = template_base_json(row);
    map.insert(
        "items".into(),
        Value::Array(items.iter().map(role_item_json).collect()),
    );
    Value::Object(map)
}

// ---------------------------------------------------------------------------
// Department template handlers
// ---------------------------------------------------------------------------

async fn list_department_templates(
    State(state): State<BackendIamState>,
    _ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    let industry = read_query(&query, &["industry", "industry_code", "industryCode"]);
    let status = read_query(&query, &["status"]);
    let rows = sqlx::query(
        "SELECT t.id, t.code, t.industry_code, i.name AS industry_name, i.name_en AS industry_name_en, \
                t.name, t.name_en, t.description, t.description_en, t.status, t.sort_order, \
                t.version, t.built_in, t.created_at, t.updated_at, \
                COUNT(*) OVER() AS total \
         FROM iam_department_template t \
         JOIN iam_industry i ON i.code = t.industry_code \
         WHERE ($1::text IS NULL OR t.industry_code = $1) \
           AND ($2::text IS NULL OR t.status = $2) \
           AND ($3::text IS NULL OR LOWER(t.name) LIKE $3 OR LOWER(t.code) LIKE $3 \
                OR LOWER(COALESCE(t.name_en, '')) LIKE $3 OR LOWER(i.name) LIKE $3) \
         ORDER BY i.sort_order, t.sort_order, t.code \
         LIMIT $4 OFFSET $5",
    )
    .bind(&industry)
    .bind(&status)
    .bind(&search_pattern)
    .bind(params.page_size)
    .bind(params.offset)
    .fetch_all(pg)
    .await;
    match rows {
        Ok(rows) => {
            let total = rows
                .first()
                .and_then(|row| row.try_get::<i64, _>("total").ok())
                .unwrap_or(0);
            let mut items = Vec::with_capacity(rows.len());
            for row in &rows {
                let template_id = row_text(row, "id");
                match fetch_department_nodes(pg, &template_id).await {
                    Ok(nodes) => items.push(department_template_json(row, &nodes)),
                    Err(error) => {
                        return internal_handler_error(
                            "iam_department_templates_list_failed",
                            error,
                        )
                    }
                }
            }
            appbase_ok(page_json(items, total, &params))
        }
        Err(error) => internal_handler_error("iam_department_templates_list_failed", error),
    }
}

async fn retrieve_department_template(
    State(state): State<BackendIamState>,
    _ctx: WebRequestContext,
    Path(template_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    match fetch_department_template_row(pg, &template_id).await {
        Ok(Some(row)) => {
            let id = row_text(&row, "id");
            match fetch_department_nodes(pg, &id).await {
                Ok(nodes) => appbase_ok(department_template_json(&row, &nodes)),
                Err(error) => {
                    internal_handler_error("iam_department_template_retrieve_failed", error)
                }
            }
        }
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_department_template_not_found",
            "department template not found",
        ),
        Err(error) => internal_handler_error("iam_department_template_retrieve_failed", error),
    }
}

struct DepartmentNodeInput {
    parent: Option<usize>,
    name: String,
    name_en: Option<String>,
    sort_order: i32,
}

fn parse_department_node(
    value: &Value,
    parent: Option<usize>,
    depth: usize,
    out: &mut Vec<DepartmentNodeInput>,
) -> Result<(), String> {
    if depth > 8 {
        return Err("department template depth exceeds 8 levels".to_string());
    }
    let Some(object) = value.as_object() else {
        return Err("department template node must be an object".to_string());
    };
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "department template node name is required".to_string())?
        .to_string();
    let name_en = object
        .get("nameEn")
        .or_else(|| object.get("name_en"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    let sort_order = object
        .get("sortOrder")
        .or_else(|| object.get("sort_order"))
        .and_then(Value::as_i64)
        .map(|value| value as i32)
        .unwrap_or(out.len() as i32);
    let index = out.len();
    out.push(DepartmentNodeInput {
        parent,
        name,
        name_en,
        sort_order,
    });
    if out.len() > 300 {
        return Err("department template exceeds 300 nodes".to_string());
    }
    if let Some(children) = object.get("children") {
        let Some(children) = children.as_array() else {
            return Err("department template children must be an array".to_string());
        };
        for child in children {
            parse_department_node(child, Some(index), depth + 1, out)?;
        }
    }
    Ok(())
}

fn parse_department_root(body: &Value) -> Result<Vec<DepartmentNodeInput>, String> {
    let root = body
        .get("root")
        .ok_or_else(|| "root is required for a department template".to_string())?;
    let mut nodes = Vec::new();
    parse_department_node(root, None, 0, &mut nodes)?;
    if nodes.is_empty() {
        return Err("a department template must have a root node".to_string());
    }
    if nodes.iter().filter(|node| node.parent.is_none()).count() != 1 {
        return Err("a department template must have exactly one root node".to_string());
    }
    Ok(nodes)
}

async fn insert_department_nodes(
    tx: &mut Transaction<'_, Postgres>,
    template_id: &str,
    nodes: &[DepartmentNodeInput],
) -> Result<(), sqlx::Error> {
    let ids: Vec<String> = nodes
        .iter()
        .map(|_| sdkwork_iam_bootstrap::new_iam_snowflake_id())
        .collect();
    for (index, node) in nodes.iter().enumerate() {
        let parent_id = node.parent.map(|parent| ids[parent].clone());
        sqlx::query(
            "INSERT INTO iam_department_template_node \
             (id, template_id, parent_id, name, name_en, sort_order) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&ids[index])
        .bind(template_id)
        .bind(&parent_id)
        .bind(&node.name)
        .bind(&node.name_en)
        .bind(node.sort_order)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn create_department_template(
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
    let Some(code) = read_string_field(&body, &["code"]) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_template_invalid",
            "code is required",
        );
    };
    if !is_valid_template_code(&code) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_template_invalid",
            "code must be 2-64 characters: a lowercase letter followed by lowercase letters, digits, or hyphens",
        );
    }
    let Some(industry_code) = read_string_field(&body, &["industryCode", "industry_code"]) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_template_invalid",
            "industryCode is required",
        );
    };
    let Some(name) = read_string_field(&body, &["name"]) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_template_invalid",
            "name is required",
        );
    };
    let status = normalized_status(&body);
    if !is_valid_status(&status) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_template_invalid",
            "status must be active or disabled",
        );
    }
    let name_en = optional_text_field(&body, &["nameEn", "name_en"]).unwrap_or(None);
    let description = optional_text_field(&body, &["description"]).unwrap_or(None);
    let description_en =
        optional_text_field(&body, &["descriptionEn", "description_en"]).unwrap_or(None);
    let sort_order = read_i32_field(&body, &["sortOrder", "sort_order"]).unwrap_or(10);
    let nodes = match parse_department_root(&body) {
        Ok(nodes) => nodes,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_template_invalid",
                &message,
            )
        }
    };
    let conflict = sqlx::query_scalar::<_, i32>(
        "SELECT 1 FROM iam_department_template WHERE code = $1 LIMIT 1",
    )
    .bind(&code)
    .fetch_optional(pg)
    .await;
    match conflict {
        Ok(Some(_)) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_department_template_code_conflict",
                "a department template with this code already exists",
            )
        }
        Ok(None) => {}
        Err(error) => {
            return internal_handler_error("iam_department_template_create_failed", error)
        }
    }
    let industry_exists =
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM iam_industry WHERE code = $1)")
            .bind(&industry_code)
            .fetch_one(pg)
            .await;
    match industry_exists {
        Ok(true) => {}
        Ok(false) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_template_invalid_industry",
                "industryCode does not identify a known industry",
            )
        }
        Err(error) => {
            return internal_handler_error("iam_department_template_create_failed", error)
        }
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    let insert_id = id.clone();
    let insert_code = code.clone();
    let insert_industry = industry_code.clone();
    let insert_name = name.clone();
    let insert_name_en = name_en.clone();
    let insert_description = description.clone();
    let insert_description_en = description_en.clone();
    let insert_status = status.clone();
    let insert_now = now.clone();
    let nodes_for_insert = nodes;
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => {
            return internal_handler_error("iam_department_template_create_failed", error)
        }
    };
    let result = sqlx::query(
        "INSERT INTO iam_department_template \
         (id, code, industry_code, name, name_en, description, description_en, status, sort_order, version, built_in, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 1, FALSE, $10, $10)",
    )
    .bind(&insert_id)
    .bind(&insert_code)
    .bind(&insert_industry)
    .bind(&insert_name)
    .bind(&insert_name_en)
    .bind(&insert_description)
    .bind(&insert_description_en)
    .bind(&insert_status)
    .bind(sort_order)
    .bind(&insert_now)
    .execute(&mut *tx)
    .await;
    if let Err(error) = result {
        if let Some(detail) = unique_violation_detail(
            &error,
            "a department template with this code already exists",
        ) {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_department_template_code_conflict",
                &detail,
            );
        }
        return internal_handler_error("iam_department_template_create_failed", error);
    }
    if let Err(error) = insert_department_nodes(&mut tx, &id, &nodes_for_insert).await {
        return internal_handler_error("iam_department_template_create_failed", error);
    }
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_department_template.create",
        "iam_department_template",
        &id,
        json!({ "code": code, "industryCode": industry_code, "nodes": nodes_for_insert.len() }),
    )
    .await
    {
        return internal_handler_error("iam_department_template_create_failed", error);
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_department_template_create_failed", error);
    }
    match fetch_department_template_row(pg, &id).await {
        Ok(Some(row)) => match fetch_department_nodes(pg, &id).await {
            Ok(nodes) => appbase_created(department_template_json(&row, &nodes)),
            Err(error) => internal_handler_error("iam_department_template_create_failed", error),
        },
        Ok(None) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_department_template_create_failed",
            "department template created but could not be loaded",
        ),
        Err(error) => internal_handler_error("iam_department_template_create_failed", error),
    }
}

async fn update_department_template(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(template_id): Path<String>,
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
    let existing = match fetch_department_template_row(pg, &template_id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_department_template_not_found",
                "department template not found",
            )
        }
        Err(error) => {
            return internal_handler_error("iam_department_template_update_failed", error)
        }
    };
    let id = row_text(&existing, "id");
    let name = read_string_field(&body, &["name"]);
    if body.get("name").is_some() && name.is_none() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_department_template_invalid",
            "name must not be blank",
        );
    }
    let name_en = optional_text_field(&body, &["nameEn", "name_en"]);
    let description = optional_text_field(&body, &["description"]);
    let description_en = optional_text_field(&body, &["descriptionEn", "description_en"]);
    let industry_code = read_string_field(&body, &["industryCode", "industry_code"]);
    if let Some(industry) = industry_code.as_deref() {
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM iam_industry WHERE code = $1)",
        )
        .bind(industry)
        .fetch_one(pg)
        .await;
        match exists {
            Ok(true) => {}
            Ok(false) => {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_department_template_invalid_industry",
                    "industryCode does not identify a known industry",
                )
            }
            Err(error) => {
                return internal_handler_error("iam_department_template_update_failed", error)
            }
        }
    }
    let status = if body.get("status").is_some() {
        let status = normalized_status(&body);
        if !is_valid_status(&status) {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_department_template_invalid",
                "status must be active or disabled",
            );
        }
        Some(status)
    } else {
        None
    };
    let sort_order = read_i32_field(&body, &["sortOrder", "sort_order"]);
    let nodes = if body.get("root").is_some() {
        match parse_department_root(&body) {
            Ok(nodes) => Some(nodes),
            Err(message) => {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_department_template_invalid",
                    &message,
                )
            }
        }
    } else {
        None
    };
    let now = Utc::now().to_rfc3339();
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => {
            return internal_handler_error("iam_department_template_update_failed", error)
        }
    };
    let update = sqlx::query(
        "UPDATE iam_department_template SET \
           name = COALESCE($2, name), \
           name_en = CASE WHEN $3 THEN $4 ELSE name_en END, \
           description = CASE WHEN $5 THEN $6 ELSE description END, \
           description_en = CASE WHEN $7 THEN $8 ELSE description_en END, \
           industry_code = COALESCE($9, industry_code), \
           status = COALESCE($10, status), \
           sort_order = COALESCE($11, sort_order), \
           version = version + 1, \
           updated_at = $12 \
         WHERE id = $1",
    )
    .bind(&id)
    .bind(&name)
    .bind(name_en.is_some())
    .bind(name_en.clone().flatten())
    .bind(description.is_some())
    .bind(description.clone().flatten())
    .bind(description_en.is_some())
    .bind(description_en.clone().flatten())
    .bind(&industry_code)
    .bind(&status)
    .bind(sort_order)
    .bind(&now)
    .execute(&mut *tx)
    .await;
    if let Err(error) = update {
        return internal_handler_error("iam_department_template_update_failed", error);
    }
    if let Some(nodes) = &nodes {
        if let Err(error) =
            sqlx::query("DELETE FROM iam_department_template_node WHERE template_id = $1")
                .bind(&id)
                .execute(&mut *tx)
                .await
        {
            return internal_handler_error("iam_department_template_update_failed", error);
        }
        if let Err(error) = insert_department_nodes(&mut tx, &id, nodes).await {
            return internal_handler_error("iam_department_template_update_failed", error);
        }
    }
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_department_template.update",
        "iam_department_template",
        &id,
        json!({ "rootReplaced": nodes.is_some() }),
    )
    .await
    {
        return internal_handler_error("iam_department_template_update_failed", error);
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_department_template_update_failed", error);
    }
    match fetch_department_template_row(pg, &id).await {
        Ok(Some(row)) => match fetch_department_nodes(pg, &id).await {
            Ok(nodes) => appbase_ok(department_template_json(&row, &nodes)),
            Err(error) => internal_handler_error("iam_department_template_update_failed", error),
        },
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_department_template_not_found",
            "department template not found",
        ),
        Err(error) => internal_handler_error("iam_department_template_update_failed", error),
    }
}

async fn delete_department_template(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(template_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_platform_catalog_access(&ctx) {
        return response;
    }
    let existing = match fetch_department_template_row(pg, &template_id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_department_template_not_found",
                "department template not found",
            )
        }
        Err(error) => {
            return internal_handler_error("iam_department_template_delete_failed", error)
        }
    };
    let id = row_text(&existing, "id");
    if existing.try_get::<bool, _>("built_in").unwrap_or(false) {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_department_template_built_in",
            "built-in department templates cannot be deleted; disable the template instead",
        );
    }
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => {
            return internal_handler_error("iam_department_template_delete_failed", error)
        }
    };
    if let Err(error) = sqlx::query("DELETE FROM iam_department_template WHERE id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await
    {
        return internal_handler_error("iam_department_template_delete_failed", error);
    }
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_department_template.delete",
        "iam_department_template",
        &id,
        json!({ "code": row_text(&existing, "code") }),
    )
    .await
    {
        return internal_handler_error("iam_department_template_delete_failed", error);
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_department_template_delete_failed", error);
    }
    appbase_ok(json!({ "id": id, "deleted": true }))
}

// ---------------------------------------------------------------------------
// Role template handlers
// ---------------------------------------------------------------------------

struct RoleItemInput {
    role_code: String,
    name: String,
    name_en: Option<String>,
    description: Option<String>,
    description_en: Option<String>,
    sort_order: i32,
    permission_patterns: Vec<String>,
}

fn parse_role_items(body: &Value) -> Result<Vec<RoleItemInput>, String> {
    let Some(items) = body.get("items").and_then(Value::as_array) else {
        return Err("items must be an array for a role template".to_string());
    };
    if items.len() > 100 {
        return Err("a role template may not contain more than 100 roles".to_string());
    }
    let mut parsed = Vec::with_capacity(items.len());
    let mut seen = std::collections::HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let Some(object) = item.as_object() else {
            return Err("role template items must be objects".to_string());
        };
        let role_code = object
            .get("roleCode")
            .or_else(|| object.get("role_code"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| "role template item roleCode is required".to_string())?
            .to_string();
        if !is_valid_role_code(&role_code) {
            return Err(format!(
                "role template item {role_code} must be 2-64 characters: a lowercase letter followed by lowercase letters, digits, or underscores"
            ));
        }
        if !seen.insert(role_code.clone()) {
            return Err(format!("role template item {role_code} is duplicated"));
        }
        let name = object
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| format!("role template item {role_code} name is required"))?
            .to_string();
        let text = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| object.get(*key))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let name_en = text(&["nameEn", "name_en"]);
        let description = text(&["description"]);
        let description_en = text(&["descriptionEn", "description_en"]);
        let sort_order = object
            .get("sortOrder")
            .or_else(|| object.get("sort_order"))
            .and_then(Value::as_i64)
            .map(|value| value as i32)
            .unwrap_or(index as i32);
        let Some(patterns) = object
            .get("permissionPatterns")
            .or_else(|| object.get("permission_patterns"))
        else {
            return Err(format!(
                "role template item {role_code} permissionPatterns is required"
            ));
        };
        let Some(patterns) = patterns.as_array() else {
            return Err(format!(
                "role template item {role_code} permissionPatterns must be an array"
            ));
        };
        let mut permission_patterns = Vec::with_capacity(patterns.len());
        for pattern in patterns {
            let Some(pattern) = pattern.as_str() else {
                return Err(format!(
                    "role template item {role_code} permission patterns must be strings"
                ));
            };
            let pattern = pattern.trim();
            if pattern.is_empty()
                || !pattern.chars().all(|character| {
                    character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '*' | '-')
                })
            {
                return Err(format!(
                    "role template item {role_code} has an invalid permission pattern"
                ));
            }
            if !permission_patterns
                .iter()
                .any(|existing| existing == pattern)
            {
                permission_patterns.push(pattern.to_string());
            }
        }
        if permission_patterns.is_empty() {
            return Err(format!(
                "role template item {role_code} must grant at least one permission pattern"
            ));
        }
        parsed.push(RoleItemInput {
            role_code,
            name,
            name_en,
            description,
            description_en,
            sort_order,
            permission_patterns,
        });
    }
    if parsed.is_empty() {
        return Err("a role template must contain at least one role".to_string());
    }
    Ok(parsed)
}

async fn replace_role_items(
    tx: &mut Transaction<'_, Postgres>,
    template_id: &str,
    items: &[RoleItemInput],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM iam_role_template_item WHERE template_id = $1")
        .bind(template_id)
        .execute(&mut **tx)
        .await?;
    for item in items {
        sqlx::query(
            "INSERT INTO iam_role_template_item \
             (id, template_id, role_code, name, name_en, description, description_en, sort_order, permission_patterns) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(sdkwork_iam_bootstrap::new_iam_snowflake_id())
        .bind(template_id)
        .bind(&item.role_code)
        .bind(&item.name)
        .bind(&item.name_en)
        .bind(&item.description)
        .bind(&item.description_en)
        .bind(item.sort_order)
        .bind(json!(item.permission_patterns))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn list_role_templates(
    State(state): State<BackendIamState>,
    _ctx: WebRequestContext,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(params) = list_page_params_or_error(&query) else {
        return list_page_params_or_error(&query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(&query);
    let industry = read_query(&query, &["industry", "industry_code", "industryCode"]);
    let status = read_query(&query, &["status"]);
    let rows = sqlx::query(
        "SELECT t.id, t.code, t.industry_code, i.name AS industry_name, i.name_en AS industry_name_en, \
                t.name, t.name_en, t.description, t.description_en, t.status, t.sort_order, \
                t.version, t.built_in, t.created_at, t.updated_at, \
                COUNT(*) OVER() AS total \
         FROM iam_role_template t \
         JOIN iam_industry i ON i.code = t.industry_code \
         WHERE ($1::text IS NULL OR t.industry_code = $1) \
           AND ($2::text IS NULL OR t.status = $2) \
           AND ($3::text IS NULL OR LOWER(t.name) LIKE $3 OR LOWER(t.code) LIKE $3 \
                OR LOWER(COALESCE(t.name_en, '')) LIKE $3 OR LOWER(i.name) LIKE $3) \
         ORDER BY i.sort_order, t.sort_order, t.code \
         LIMIT $4 OFFSET $5",
    )
    .bind(&industry)
    .bind(&status)
    .bind(&search_pattern)
    .bind(params.page_size)
    .bind(params.offset)
    .fetch_all(pg)
    .await;
    match rows {
        Ok(rows) => {
            let total = rows
                .first()
                .and_then(|row| row.try_get::<i64, _>("total").ok())
                .unwrap_or(0);
            let mut items = Vec::with_capacity(rows.len());
            for row in &rows {
                let template_id = row_text(row, "id");
                match fetch_role_template_items(pg, &template_id).await {
                    Ok(role_items) => items.push(role_template_json(row, &role_items)),
                    Err(error) => {
                        return internal_handler_error("iam_role_templates_list_failed", error)
                    }
                }
            }
            appbase_ok(page_json(items, total, &params))
        }
        Err(error) => internal_handler_error("iam_role_templates_list_failed", error),
    }
}

async fn retrieve_role_template(
    State(state): State<BackendIamState>,
    _ctx: WebRequestContext,
    Path(template_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    match fetch_role_template_row(pg, &template_id).await {
        Ok(Some(row)) => {
            let id = row_text(&row, "id");
            match fetch_role_template_items(pg, &id).await {
                Ok(items) => appbase_ok(role_template_json(&row, &items)),
                Err(error) => internal_handler_error("iam_role_template_retrieve_failed", error),
            }
        }
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_role_template_not_found",
            "role template not found",
        ),
        Err(error) => internal_handler_error("iam_role_template_retrieve_failed", error),
    }
}

async fn create_role_template(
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
    let Some(code) = read_string_field(&body, &["code"]) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_template_invalid",
            "code is required",
        );
    };
    if !is_valid_template_code(&code) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_template_invalid",
            "code must be 2-64 characters: a lowercase letter followed by lowercase letters, digits, or hyphens",
        );
    }
    let Some(industry_code) = read_string_field(&body, &["industryCode", "industry_code"]) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_template_invalid",
            "industryCode is required",
        );
    };
    let Some(name) = read_string_field(&body, &["name"]) else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_template_invalid",
            "name is required",
        );
    };
    let status = normalized_status(&body);
    if !is_valid_status(&status) {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_template_invalid",
            "status must be active or disabled",
        );
    }
    let name_en = optional_text_field(&body, &["nameEn", "name_en"]).unwrap_or(None);
    let description = optional_text_field(&body, &["description"]).unwrap_or(None);
    let description_en =
        optional_text_field(&body, &["descriptionEn", "description_en"]).unwrap_or(None);
    let sort_order = read_i32_field(&body, &["sortOrder", "sort_order"]).unwrap_or(10);
    let items = match parse_role_items(&body) {
        Ok(items) => items,
        Err(message) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_role_template_invalid",
                &message,
            )
        }
    };
    let conflict =
        sqlx::query_scalar::<_, i32>("SELECT 1 FROM iam_role_template WHERE code = $1 LIMIT 1")
            .bind(&code)
            .fetch_optional(pg)
            .await;
    match conflict {
        Ok(Some(_)) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_role_template_code_conflict",
                "a role template with this code already exists",
            )
        }
        Ok(None) => {}
        Err(error) => return internal_handler_error("iam_role_template_create_failed", error),
    }
    let industry_exists =
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM iam_industry WHERE code = $1)")
            .bind(&industry_code)
            .fetch_one(pg)
            .await;
    match industry_exists {
        Ok(true) => {}
        Ok(false) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_role_template_invalid_industry",
                "industryCode does not identify a known industry",
            )
        }
        Err(error) => return internal_handler_error("iam_role_template_create_failed", error),
    }
    let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
    let now = Utc::now().to_rfc3339();
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => return internal_handler_error("iam_role_template_create_failed", error),
    };
    let insert = sqlx::query(
        "INSERT INTO iam_role_template \
         (id, code, industry_code, name, name_en, description, description_en, status, sort_order, version, built_in, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 1, FALSE, $10, $10)",
    )
    .bind(&id)
    .bind(&code)
    .bind(&industry_code)
    .bind(&name)
    .bind(&name_en)
    .bind(&description)
    .bind(&description_en)
    .bind(&status)
    .bind(sort_order)
    .bind(&now)
    .execute(&mut *tx)
    .await;
    if let Err(error) = insert {
        if let Some(detail) =
            unique_violation_detail(&error, "a role template with this code already exists")
        {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_role_template_code_conflict",
                &detail,
            );
        }
        return internal_handler_error("iam_role_template_create_failed", error);
    }
    if let Err(error) = replace_role_items(&mut tx, &id, &items).await {
        return internal_handler_error("iam_role_template_create_failed", error);
    }
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_role_template.create",
        "iam_role_template",
        &id,
        json!({ "code": code, "industryCode": industry_code, "roles": items.len() }),
    )
    .await
    {
        return internal_handler_error("iam_role_template_create_failed", error);
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_role_template_create_failed", error);
    }
    match fetch_role_template_row(pg, &id).await {
        Ok(Some(row)) => match fetch_role_template_items(pg, &id).await {
            Ok(items) => appbase_created(role_template_json(&row, &items)),
            Err(error) => internal_handler_error("iam_role_template_create_failed", error),
        },
        Ok(None) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_role_template_create_failed",
            "role template created but could not be loaded",
        ),
        Err(error) => internal_handler_error("iam_role_template_create_failed", error),
    }
}

async fn update_role_template(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(template_id): Path<String>,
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
    let existing = match fetch_role_template_row(pg, &template_id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_role_template_not_found",
                "role template not found",
            )
        }
        Err(error) => return internal_handler_error("iam_role_template_update_failed", error),
    };
    let id = row_text(&existing, "id");
    let name = read_string_field(&body, &["name"]);
    if body.get("name").is_some() && name.is_none() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_role_template_invalid",
            "name must not be blank",
        );
    }
    let name_en = optional_text_field(&body, &["nameEn", "name_en"]);
    let description = optional_text_field(&body, &["description"]);
    let description_en = optional_text_field(&body, &["descriptionEn", "description_en"]);
    let industry_code = read_string_field(&body, &["industryCode", "industry_code"]);
    if let Some(industry) = industry_code.as_deref() {
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM iam_industry WHERE code = $1)",
        )
        .bind(industry)
        .fetch_one(pg)
        .await;
        match exists {
            Ok(true) => {}
            Ok(false) => {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_role_template_invalid_industry",
                    "industryCode does not identify a known industry",
                )
            }
            Err(error) => return internal_handler_error("iam_role_template_update_failed", error),
        }
    }
    let status = if body.get("status").is_some() {
        let status = normalized_status(&body);
        if !is_valid_status(&status) {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_role_template_invalid",
                "status must be active or disabled",
            );
        }
        Some(status)
    } else {
        None
    };
    let sort_order = read_i32_field(&body, &["sortOrder", "sort_order"]);
    let items = if body.get("items").is_some() {
        match parse_role_items(&body) {
            Ok(items) => Some(items),
            Err(message) => {
                return appbase_error(
                    StatusCode::BAD_REQUEST,
                    "iam_role_template_invalid",
                    &message,
                )
            }
        }
    } else {
        None
    };
    let now = Utc::now().to_rfc3339();
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => return internal_handler_error("iam_role_template_update_failed", error),
    };
    let update = sqlx::query(
        "UPDATE iam_role_template SET \
           name = COALESCE($2, name), \
           name_en = CASE WHEN $3 THEN $4 ELSE name_en END, \
           description = CASE WHEN $5 THEN $6 ELSE description END, \
           description_en = CASE WHEN $7 THEN $8 ELSE description_en END, \
           industry_code = COALESCE($9, industry_code), \
           status = COALESCE($10, status), \
           sort_order = COALESCE($11, sort_order), \
           version = version + 1, \
           updated_at = $12 \
         WHERE id = $1",
    )
    .bind(&id)
    .bind(&name)
    .bind(name_en.is_some())
    .bind(name_en.clone().flatten())
    .bind(description.is_some())
    .bind(description.clone().flatten())
    .bind(description_en.is_some())
    .bind(description_en.clone().flatten())
    .bind(&industry_code)
    .bind(&status)
    .bind(sort_order)
    .bind(&now)
    .execute(&mut *tx)
    .await;
    if let Err(error) = update {
        return internal_handler_error("iam_role_template_update_failed", error);
    }
    if let Some(items) = &items {
        if let Err(error) = replace_role_items(&mut tx, &id, items).await {
            return internal_handler_error("iam_role_template_update_failed", error);
        }
    }
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_role_template.update",
        "iam_role_template",
        &id,
        json!({ "itemsReplaced": items.is_some() }),
    )
    .await
    {
        return internal_handler_error("iam_role_template_update_failed", error);
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_role_template_update_failed", error);
    }
    match fetch_role_template_row(pg, &id).await {
        Ok(Some(row)) => match fetch_role_template_items(pg, &id).await {
            Ok(items) => appbase_ok(role_template_json(&row, &items)),
            Err(error) => internal_handler_error("iam_role_template_update_failed", error),
        },
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_role_template_not_found",
            "role template not found",
        ),
        Err(error) => internal_handler_error("iam_role_template_update_failed", error),
    }
}

async fn delete_role_template(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(template_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    if let Err(response) = ensure_platform_catalog_access(&ctx) {
        return response;
    }
    let existing = match fetch_role_template_row(pg, &template_id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_role_template_not_found",
                "role template not found",
            )
        }
        Err(error) => return internal_handler_error("iam_role_template_delete_failed", error),
    };
    let id = row_text(&existing, "id");
    if existing.try_get::<bool, _>("built_in").unwrap_or(false) {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_role_template_built_in",
            "built-in role templates cannot be deleted; disable the template instead",
        );
    }
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => return internal_handler_error("iam_role_template_delete_failed", error),
    };
    if let Err(error) = sqlx::query("DELETE FROM iam_role_template WHERE id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await
    {
        return internal_handler_error("iam_role_template_delete_failed", error);
    }
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_role_template.delete",
        "iam_role_template",
        &id,
        json!({ "code": row_text(&existing, "code") }),
    )
    .await
    {
        return internal_handler_error("iam_role_template_delete_failed", error);
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_role_template_delete_failed", error);
    }
    appbase_ok(json!({ "id": id, "deleted": true }))
}

async fn apply_role_template(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(template_id): Path<String>,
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
    // Resolve the target organization exactly like role creation: an
    // organization session always writes inside its own organization; a tenant
    // session may name an organization target or fall back to the tenant-level
    // sentinel `0`.
    // `organization_id_from_context` returns the tenant-level sentinel `"0"`
    // for a TENANT session; normalize it away so TENANT keeps its explicit
    // organization target semantics while an ORGANIZATION session stays
    // pinned to its own organization.
    let caller_org =
        organization_id_from_context(&ctx).filter(|value| !value.is_empty() && value != "0");
    let requested_org = read_string_field(&body, &["organizationId", "organization_id"]);
    let organization_id = match (caller_org.as_deref(), requested_org.as_deref()) {
        (Some(caller), Some(requested)) if requested != "0" && requested != caller => {
            return appbase_error(
                StatusCode::FORBIDDEN,
                "iam_role_template_cross_organization_forbidden",
                "organization sessions may only apply role templates to their own organization",
            )
        }
        (Some(caller), _) => caller.to_string(),
        (None, Some(requested)) => requested.to_string(),
        (None, None) => "0".to_string(),
    };
    if organization_id != "0" {
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM iam_organization \
             WHERE tenant_id = $1 AND id = $2 AND status = 'active')",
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
                    "iam_role_template_invalid_organization",
                    "organizationId does not identify an active organization in this tenant",
                )
            }
            Err(error) => return internal_handler_error("iam_role_template_apply_failed", error),
        }
    }

    let template = match fetch_role_template_row(pg, &template_id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_role_template_not_found",
                "role template not found",
            )
        }
        Err(error) => return internal_handler_error("iam_role_template_apply_failed", error),
    };
    let resolved_template_id = row_text(&template, "id");
    if row_text(&template, "status") != "active" {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_role_template_disabled",
            "role template is disabled and cannot be applied",
        );
    }
    let items = match fetch_role_template_items(pg, &resolved_template_id).await {
        Ok(items) => items,
        Err(error) => return internal_handler_error("iam_role_template_apply_failed", error),
    };
    if items.is_empty() {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_role_template_empty",
            "role template has no roles to apply",
        );
    }

    // The live permission catalog drives pattern expansion, so capabilities
    // added by future modules are picked up by existing wildcard patterns.
    let catalog_rows = match sqlx::query("SELECT code FROM iam_permission WHERE status = 'active'")
        .fetch_all(pg)
        .await
    {
        Ok(rows) => rows,
        Err(error) => return internal_handler_error("iam_role_template_apply_failed", error),
    };
    let catalog_codes: Vec<String> = catalog_rows
        .iter()
        .map(|row| row_text(row, "code"))
        .filter(|code| !code.is_empty())
        .collect();
    let catalog_refs: Vec<&str> = catalog_codes.iter().map(String::as_str).collect();

    let now = Utc::now().to_rfc3339();
    let mut tx = match pg.begin().await {
        Ok(tx) => tx,
        Err(error) => return internal_handler_error("iam_role_template_apply_failed", error),
    };
    let mut created: Vec<Value> = Vec::new();
    let mut existing: Vec<Value> = Vec::new();
    let mut granted_total: i64 = 0;
    for item in &items {
        let role_code = row_text(item, "role_code");
        let name_zh = row_text(item, "name");
        let name_en = row_optional_text(item, "name_en").unwrap_or_else(|| name_zh.clone());
        let existing_role = sqlx::query(
            "SELECT id, name FROM iam_role \
             WHERE tenant_id = $1 AND organization_id = $2 AND code = $3 LIMIT 1",
        )
        .bind(&tenant_id)
        .bind(&organization_id)
        .bind(&role_code)
        .fetch_optional(&mut *tx)
        .await;
        let existing_role = match existing_role {
            Ok(row) => row,
            Err(error) => return internal_handler_error("iam_role_template_apply_failed", error),
        };
        let (role_id, role_name, was_created) = match existing_role {
            Some(row) => (row_text(&row, "id"), row_text(&row, "name"), false),
            None => {
                let id = sdkwork_iam_bootstrap::new_iam_snowflake_id();
                let inserted = sqlx::query(
                    "INSERT INTO iam_role \
                     (id, tenant_id, organization_id, code, name, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, 'active', $6, $6)",
                )
                .bind(&id)
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&role_code)
                .bind(&name_en)
                .bind(&now)
                .execute(&mut *tx)
                .await;
                if let Err(error) = inserted {
                    if let Some(detail) = unique_violation_detail(
                        &error,
                        "a role with the same code or name already exists in this organization",
                    ) {
                        return appbase_error(
                            StatusCode::CONFLICT,
                            "iam_role_template_apply_conflict",
                            &detail,
                        );
                    }
                    return internal_handler_error("iam_role_template_apply_failed", error);
                }
                let translations = [("en-US", name_en.clone()), ("zh-CN", name_zh.clone())];
                for (locale, label) in translations {
                    let translation = sqlx::query(
                        "INSERT INTO iam_role_translation \
                         (role_id, locale, label, version, created_at, updated_at, tenant_id, organization_id) \
                         VALUES ($1, $2, $3, 0, $4, $4, $5, $6)",
                    )
                    .bind(&id)
                    .bind(locale)
                    .bind(&label)
                    .bind(&now)
                    .bind(&tenant_id)
                    .bind(&organization_id)
                    .execute(&mut *tx)
                    .await;
                    if let Err(error) = translation {
                        if let Some(detail) = unique_violation_detail(
                            &error,
                            "a role with the same display name already exists in this organization",
                        ) {
                            return appbase_error(
                                StatusCode::CONFLICT,
                                "iam_role_template_apply_conflict",
                                &detail,
                            );
                        }
                        return internal_handler_error("iam_role_template_apply_failed", error);
                    }
                }
                (id, name_en, true)
            }
        };

        let patterns: Vec<String> = item
            .try_get::<Value, _>("permission_patterns")
            .ok()
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default();
        let pattern_refs: Vec<&str> = patterns.iter().map(String::as_str).collect();
        let expanded =
            sdkwork_iam_context_service::expand_permission_patterns(&pattern_refs, &catalog_refs);
        if !expanded.is_empty() {
            let permissions = sqlx::query(
                "SELECT id FROM iam_permission WHERE code = ANY($1) AND status = 'active'",
            )
            .bind(&expanded)
            .fetch_all(&mut *tx)
            .await;
            let permissions = match permissions {
                Ok(rows) => rows,
                Err(error) => {
                    return internal_handler_error("iam_role_template_apply_failed", error)
                }
            };
            for permission in &permissions {
                let grant = sqlx::query(
                    "INSERT INTO iam_role_permission (id, tenant_id, role_id, permission_id, created_at) \
                     VALUES ($1, $2, $3, $4, $5) \
                     ON CONFLICT (tenant_id, role_id, permission_id) DO NOTHING",
                )
                .bind(format!("iamrp-{}", Uuid::new_v4()))
                .bind(&tenant_id)
                .bind(&role_id)
                .bind(row_text(permission, "id"))
                .bind(&now)
                .execute(&mut *tx)
                .await;
                match grant {
                    Ok(result) => granted_total += result.rows_affected() as i64,
                    Err(error) => {
                        return internal_handler_error("iam_role_template_apply_failed", error)
                    }
                }
            }
        }

        let role_json = json!({
            "roleId": role_id,
            "roleCode": role_code,
            "name": role_name,
            "permissionPatterns": patterns,
        });
        if was_created {
            created.push(role_json);
        } else {
            existing.push(role_json);
        }
    }
    let mut created_codes: Vec<String> = Vec::new();
    let mut existing_codes: Vec<String> = Vec::new();
    for value in &created {
        if let Some(code) = value.get("roleCode").and_then(Value::as_str) {
            created_codes.push(code.to_string());
        }
    }
    for value in &existing {
        if let Some(code) = value.get("roleCode").and_then(Value::as_str) {
            existing_codes.push(code.to_string());
        }
    }
    if let Err(error) = record_backend_mutation_audit_tx(
        &mut *tx,
        &ctx,
        "iam_role_template.apply",
        "iam_role_template",
        &resolved_template_id,
        json!({
            "templateCode": row_text(&template, "code"),
            "organizationId": organization_id,
            "created": created_codes,
            "existing": existing_codes,
            "permissionGrants": granted_total,
        }),
    )
    .await
    {
        return internal_handler_error("iam_role_template_apply_failed", error);
    }
    if let Err(error) = tx.commit().await {
        return internal_handler_error("iam_role_template_apply_failed", error);
    }
    appbase_created(json!({
        "templateId": resolved_template_id,
        "templateCode": row_text(&template, "code"),
        "organizationId": organization_id,
        "created": created,
        "existing": existing,
        "permissionGrants": granted_total,
    }))
}

fn read_query(query: &HashMap<String, String>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        query
            .get(*key)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_valid_template_and_role_codes() {
        assert!(is_valid_template_code("general-enterprise"));
        assert!(is_valid_template_code("bank"));
        assert!(!is_valid_template_code("General"));
        assert!(!is_valid_template_code("a"));
        assert!(!is_valid_template_code("bad_code"));
        assert!(is_valid_role_code("general_manager"));
        assert!(!is_valid_role_code("general-manager"));
        assert!(!is_valid_role_code("1role"));
    }

    #[test]
    fn parses_department_root_into_parent_first_rows() {
        let body = json!({
            "root": {
                "name": "公司总部",
                "nameEn": "Head Office",
                "children": [
                    { "name": "产品部", "nameEn": "Product", "children": [{ "name": "设计组", "nameEn": "Design" }] }
                ]
            }
        });
        let nodes = parse_department_root(&body).expect("valid root");
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[0].parent, None);
        assert_eq!(nodes[1].parent, Some(0));
        assert_eq!(nodes[2].parent, Some(1));
        assert_eq!(nodes[1].name_en.as_deref(), Some("Product"));
    }

    #[test]
    fn rejects_department_roots_without_a_single_named_root() {
        assert!(parse_department_root(&json!({})).is_err());
        assert!(parse_department_root(&json!({ "root": [] })).is_err());
        assert!(parse_department_root(&json!({ "root": { "name": " " } })).is_err());
    }

    #[test]
    fn parses_role_items_and_rejects_invalid_patterns_or_duplicate_codes() {
        let valid = parse_role_items(&json!({
            "items": [{
                "roleCode": "finance_manager",
                "name": "财务负责人",
                "nameEn": "Finance Manager",
                "permissionPatterns": ["finance.*", "commerce.orders.read"]
            }]
        }))
        .expect("valid role template");
        assert_eq!(valid.len(), 1);
        assert_eq!(valid[0].permission_patterns.len(), 2);

        assert!(parse_role_items(&json!({
            "items": [
                { "roleCode": "finance_manager", "name": "财务负责人", "permissionPatterns": ["finance.*"] },
                { "roleCode": "finance_manager", "name": "财务负责人二", "permissionPatterns": ["finance.*"] }
            ]
        }))
        .is_err());
        assert!(parse_role_items(&json!({
            "items": [{ "roleCode": "finance_manager", "name": "财务负责人", "permissionPatterns": ["finance.*; drop table"] }]
        }))
        .is_err());
        assert!(parse_role_items(&json!({ "items": [] })).is_err());
    }
}
