//! Shared PostgreSQL helpers for backend IAM handlers.

use std::collections::HashMap;

use axum::http::StatusCode;
use axum::response::Response;
use sdkwork_iam_web_adapter::iam_api_error;
use sdkwork_utils_rust::{
    cursor_list_page_data, offset_list_page_data, sdkwork_tree_resource_json,
    validated_list_page_params_from_map, CursorListPageParams, OffsetListPageParams,
    ResolvedListPageParams, SdkWorkResultCode, LIST_TOTAL_SQL_COLUMN,
};
use serde_json::{json, Value};
use sqlx::{postgres::PgRow, PgPool, Row};

pub(crate) use sdkwork_utils_rust::LIST_TOTAL_SQL_COLUMN as LIST_TOTAL_COLUMN;

pub(crate) type ListPageParams = OffsetListPageParams;

pub(crate) fn list_page_params_or_error(
    query: &HashMap<String, String>,
) -> Result<ListPageParams, Response> {
    match validated_list_page_params_from_map(query) {
        Ok(ResolvedListPageParams::Offset(params)) => Ok(params),
        Ok(ResolvedListPageParams::Cursor(_)) => Err(list_page_invalid_parameter_error()),
        Err(SdkWorkResultCode::InvalidParameter) => Err(list_page_invalid_parameter_error()),
        Err(_) => Err(list_page_invalid_parameter_error()),
    }
}

pub(crate) fn list_page_invalid_parameter_error() -> Response {
    iam_api_error(
        StatusCode::BAD_REQUEST,
        "iam_invalid_list_query",
        "invalid list pagination parameters",
    )
}

pub(crate) fn internal_handler_error(wire_code: &str, error: impl std::fmt::Display) -> Response {
    tracing::error!(%error, wire_code, "backend IAM handler failed");
    iam_api_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        wire_code,
        "internal server error",
    )
}

/// SQLSTATE PostgreSQL reports for a violated unique index or constraint.
const UNIQUE_VIOLATION_SQLSTATE: &str = "23505";

/// SQLSTATE PostgreSQL reports for a violated foreign key constraint.
const FOREIGN_KEY_VIOLATION_SQLSTATE: &str = "23503";

/// Classifies a write error as a duplicate-value conflict.
///
/// A unique violation is reportable: the caller submitted an identifier that
/// another row already owns, so only the caller (or a concurrent writer of the
/// same data) can resolve it. Every other database error stays an internal
/// failure and must not be reclassified.
///
/// `detail` is the client-facing sentence for that conflict; the unique key
/// name is appended so the response names exactly which constraint rejected
/// the write (`iam_organization_tenant_id_code_key`, and so on).
pub(crate) fn unique_violation_detail(error: &sqlx::Error, detail: &str) -> Option<String> {
    let sqlx::Error::Database(database_error) = error else {
        return None;
    };
    if database_error.code().as_deref() != Some(UNIQUE_VIOLATION_SQLSTATE) {
        return None;
    }
    let key = match (database_error.table(), database_error.constraint()) {
        (Some(table), Some(constraint)) => format!("unique key {constraint} on {table}"),
        (Some(table), None) => format!("unique key on {table}"),
        (None, Some(constraint)) => format!("unique key {constraint}"),
        (None, None) => "unique key".to_owned(),
    };
    Some(format!("{detail} ({key})"))
}

/// Recognises a foreign-key rejection and names what it means.
///
/// A missing referenced row is bad input (the caller named an id that does not
/// exist in this tenant), but the database is the only place that check happens,
/// so without this it is indistinguishable from an internal failure. Every other
/// database error stays internal and must not be reclassified.
pub(crate) fn foreign_key_violation_detail(error: &sqlx::Error, detail: &str) -> Option<String> {
    let sqlx::Error::Database(database_error) = error else {
        return None;
    };
    if database_error.code().as_deref() != Some(FOREIGN_KEY_VIOLATION_SQLSTATE) {
        return None;
    }
    let key = match database_error.constraint() {
        Some(constraint) => format!("foreign key {constraint}"),
        None => "foreign key".to_owned(),
    };
    Some(format!("{detail} ({key})"))
}

/// Keyset cursor for timeline feeds ordered by `(created_at DESC, id DESC)`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TimelineKeysetCursor {
    pub created_at: String,
    pub id: String,
}

pub(crate) fn encode_timeline_keyset_cursor(created_at: &str, id: &str) -> String {
    format!("k:{created_at}|{id}")
}

pub(crate) fn parse_timeline_keyset_cursor(
    cursor: Option<&str>,
) -> Result<Option<TimelineKeysetCursor>, SdkWorkResultCode> {
    let Some(cursor) = cursor.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let Some(rest) = cursor.strip_prefix("k:") else {
        return Err(SdkWorkResultCode::InvalidParameter);
    };
    let Some((created_at, id)) = rest.split_once('|') else {
        return Err(SdkWorkResultCode::InvalidParameter);
    };
    if created_at.is_empty() || id.is_empty() {
        return Err(SdkWorkResultCode::InvalidParameter);
    }
    Ok(Some(TimelineKeysetCursor {
        created_at: created_at.to_owned(),
        id: id.to_owned(),
    }))
}

pub(crate) fn cursor_page_json(
    items: Vec<Value>,
    page_size: usize,
    next_cursor: Option<String>,
    has_more: bool,
) -> Value {
    let page = cursor_list_page_data(items, page_size, next_cursor, has_more);
    serde_json::to_value(page).unwrap_or_else(|_| json!({ "items": [], "pageInfo": {} }))
}

/// Timeline feed pagination for audit/security event lists.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum TimelineListParams {
    Offset(OffsetListPageParams),
    CursorOffset(CursorListPageParams),
    CursorKeyset {
        page_size: usize,
        cursor: TimelineKeysetCursor,
    },
}

pub(crate) fn resolve_timeline_list_params(
    query: &HashMap<String, String>,
) -> Result<TimelineListParams, SdkWorkResultCode> {
    let has_page = query
        .get("page")
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
    let has_cursor = query
        .get("cursor")
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
    if has_page && has_cursor {
        return Err(SdkWorkResultCode::InvalidParameter);
    }

    let page_size_i32 = query
        .get("page_size")
        .and_then(|value| value.parse::<i32>().ok());

    if has_cursor {
        let cursor = query.get("cursor").map(String::as_str);
        if let Ok(Some(keyset)) = parse_timeline_keyset_cursor(cursor) {
            let page_size = page_size_i32.unwrap_or(sdkwork_utils_rust::DEFAULT_LIST_PAGE_SIZE);
            if page_size < 1 || page_size > sdkwork_utils_rust::MAX_LIST_PAGE_SIZE {
                return Err(SdkWorkResultCode::InvalidParameter);
            }
            return Ok(TimelineListParams::CursorKeyset {
                page_size: page_size as usize,
                cursor: keyset,
            });
        }
        return Ok(TimelineListParams::CursorOffset(
            sdkwork_utils_rust::validated_cursor_list_params(page_size_i32, cursor)?,
        ));
    }

    let page = query
        .get("page")
        .or_else(|| query.get("pageNo"))
        .or_else(|| query.get("page_no"))
        .and_then(|value| value.parse::<i64>().ok());
    Ok(TimelineListParams::Offset(
        sdkwork_utils_rust::validated_offset_list_params(page, page_size_i32.map(i64::from))?,
    ))
}

pub(crate) fn timeline_list_params_or_error(
    query: &HashMap<String, String>,
) -> Result<TimelineListParams, Response> {
    resolve_timeline_list_params(query).map_err(|_| list_page_invalid_parameter_error())
}

pub(crate) fn timeline_cursor_page_from_rows<F, C>(
    rows: Vec<PgRow>,
    page_size: usize,
    mut map_row: F,
    encode_cursor: C,
) -> Value
where
    F: FnMut(&PgRow) -> Value,
    C: Fn(&PgRow) -> String,
{
    let has_more = rows.len() > page_size;
    let page_rows = if has_more {
        &rows[..page_size]
    } else {
        rows.as_slice()
    };
    let items = page_rows.iter().map(&mut map_row).collect::<Vec<_>>();
    let next_cursor = if has_more {
        page_rows.last().map(encode_cursor)
    } else {
        None
    };
    cursor_page_json(items, page_size, next_cursor, has_more)
}

pub(crate) fn total_from_rows(rows: &[PgRow]) -> i64 {
    rows.first()
        .and_then(|row| row.try_get::<i64, _>(LIST_TOTAL_SQL_COLUMN).ok())
        .unwrap_or(0)
}

pub(crate) fn page_json(items: Vec<Value>, total_items: i64, params: &ListPageParams) -> Value {
    let page = offset_list_page_data(items, total_items, *params);
    serde_json::to_value(page).unwrap_or_else(|_| json!({ "items": [], "pageInfo": {} }))
}

pub(crate) fn page_json_from_rows<F>(rows: Vec<PgRow>, params: &ListPageParams, map_row: F) -> Value
where
    F: FnMut(&PgRow) -> Value,
{
    let total_items = total_from_rows(&rows);
    let items = rows.iter().map(map_row).collect();
    page_json(items, total_items, params)
}

pub(crate) fn list_search_pattern(query: &HashMap<String, String>) -> Option<String> {
    query
        .get("q")
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(|value| format!("%{}%", value.trim().to_ascii_lowercase()))
}

/// Optional exact-match query value, or `None` when missing or blank.
pub(crate) fn optional_query_value(query: &HashMap<String, String>, key: &str) -> Option<String> {
    query
        .get(key)
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Optional exact-match query value under any accepted spelling, or `None` when
/// every spelling is missing or blank.
///
/// Accepts legacy camelCase aliases while the published contract uses
/// lower_snake_case (`API_SPEC.md` section 13): an existing console that still
/// sends `principalKind` keeps working, and the OpenAPI/SDK surface advertises
/// only the canonical name.
pub(crate) fn optional_query_value_any(
    query: &HashMap<String, String>,
    keys: &[&str],
) -> Option<String> {
    keys.iter().find_map(|key| optional_query_value(query, key))
}

/// Role binding list filter columns in bind order; column SQL and values must
/// stay aligned through the shared constant.
const ROLE_BINDING_LIST_FILTER_COLUMNS: [(&str, &str, &str); 5] = [
    ("b.role_id", "role_id", "roleId"),
    ("b.principal_kind", "principal_kind", "principalKind"),
    ("b.principal_id", "principal_id", "principalId"),
    ("b.scope_kind", "scope_kind", "scopeKind"),
    ("b.scope_id", "scope_id", "scopeId"),
];

/// Exact-match `AND` clauses for role binding list filters, numbered from
/// `start_index` so callers can chain them after their fixed binds.
pub(crate) fn role_binding_list_filter_sql(
    query: &HashMap<String, String>,
    start_index: usize,
) -> String {
    let mut sql = String::new();
    let mut index = start_index;
    for (column, canonical, legacy) in ROLE_BINDING_LIST_FILTER_COLUMNS {
        if optional_query_value_any(query, &[canonical, legacy]).is_some() {
            sql.push_str(&format!(" AND {column} = ${index}"));
            index += 1;
        }
    }
    sql
}

/// Bind values for the role binding list filters in `ROLE_BINDING_LIST_FILTER_COLUMNS` order.
pub(crate) fn role_binding_list_filter_values(query: &HashMap<String, String>) -> Vec<String> {
    ROLE_BINDING_LIST_FILTER_COLUMNS
        .iter()
        .filter_map(|(_, canonical, legacy)| optional_query_value_any(query, &[canonical, legacy]))
        .collect()
}

/// SQL fragment: `AND ($N::text IS NULL OR LOWER(col) LIKE $N OR ...)`.
pub(crate) fn list_search_sql_clause(columns: &[&str], bind: &str) -> String {
    if columns.is_empty() {
        return String::new();
    }
    let conditions = columns
        .iter()
        .map(|column| format!("LOWER({column}) LIKE {bind}"))
        .collect::<Vec<_>>()
        .join(" OR ");
    format!("AND ({bind}::text IS NULL OR {conditions})")
}

pub(crate) fn read_string_field(body: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        body.get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    })
}

/// Reads a nullable text patch field with explicit-clear semantics.
///
/// - `None` — every key is absent: leave the column unchanged.
/// - `Some(None)` — the key is present but empty/whitespace: clear the column.
/// - `Some(Some(value))` — the key carries text: set the column to the trimmed
///   value.
///
/// `read_string_field` drops empty strings, which is right for required
/// identifiers but makes an operator's "clear this field" request
/// indistinguishable from "leave it alone". Profile columns use this reader so
/// the admin console can actually erase a description, phone number, or logo.
pub(crate) fn read_patch_text(body: &Value, keys: &[&str]) -> Option<Option<String>> {
    for key in keys {
        let Some(value) = body.get(*key) else {
            continue;
        };
        let Some(text) = value.as_str() else {
            continue;
        };
        let trimmed = text.trim();
        return Some(if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        });
    }
    None
}

pub(crate) fn read_i32_field(body: &Value, keys: &[&str]) -> Option<i32> {
    keys.iter().find_map(|key| {
        body.get(*key).and_then(|value| match value {
            Value::Number(number) => number.as_i64().map(|parsed| parsed as i32),
            Value::Bool(enabled) => Some(i32::from(*enabled)),
            Value::String(text) => text.parse::<i32>().ok(),
            _ => None,
        })
    })
}

pub(crate) fn snake_to_lower_camel(value: &str) -> String {
    let mut parts = value.split('_');
    let Some(first) = parts.next() else {
        return String::new();
    };

    let mut out = first.to_string();
    for part in parts {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(ch) = chars.next() {
            out.push(ch.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    out
}

pub(crate) fn row_to_json(row: &PgRow, columns: &[&str]) -> Value {
    let mut map = serde_json::Map::new();

    for column in columns {
        let key = snake_to_lower_camel(column);
        if let Ok(value) = row.try_get::<String, _>(*column) {
            map.insert(key, json!(value));
        } else if let Ok(value) = row.try_get::<Option<String>, _>(*column) {
            if let Some(text) = value {
                map.insert(key, json!(text));
            }
        } else if let Ok(value) = row.try_get::<i32, _>(*column) {
            map.insert(key, json!(value));
        } else if let Ok(value) = row.try_get::<i64, _>(*column) {
            map.insert(key, json!(value));
        }
    }

    if let Some(id) = map.get("id").cloned() {
        map.entry("id".to_owned()).or_insert_with(|| id.clone());
    }

    Value::Object(map)
}

pub(crate) fn row_to_json_with_aliases(
    row: &PgRow,
    columns: &[&str],
    aliases: &[(&str, &str)],
) -> Value {
    let mut value = row_to_json(row, columns);
    let Value::Object(ref mut map) = value else {
        return value;
    };

    for (alias, column) in aliases {
        if let Some(existing) = map.get(snake_to_lower_camel(column).as_str()).cloned() {
            map.insert((*alias).to_owned(), existing);
        } else if let Some(existing) = map.get(*column).cloned() {
            map.insert((*alias).to_owned(), existing);
        }
    }

    value
}

pub(crate) async fn list_tenant_rows(
    pg: &PgPool,
    tenant_id: &str,
    table: &str,
    select: &str,
    order_by: &str,
    params: &ListPageParams,
    search_pattern: Option<String>,
    search_columns: &[&str],
    filters: &[(&str, String)],
) -> Result<Vec<PgRow>, sqlx::Error> {
    // Compose the WHERE clause with positional parameters: tenant first,
    // then the fixed-column filters, then the search pattern, then the
    // paging bound. Filter column names are allowlisted by the caller, so
    // user input never reaches the SQL text.
    let mut where_sql = String::from("tenant_id = $1");
    let mut bind_count = 1usize;
    for (column, _) in filters {
        bind_count += 1;
        where_sql.push_str(&format!(" AND {column} = ${bind_count}"));
    }
    if !search_columns.is_empty() {
        bind_count += 1;
        let clause = list_search_sql_clause(search_columns, &format!("${bind_count}"));
        where_sql.push_str(&format!(" {clause}"));
    }
    let limit_bind = bind_count + 1;
    let offset_bind = bind_count + 2;
    let sql = format!(
        "SELECT {select}, COUNT(*) OVER() AS {LIST_TOTAL_SQL_COLUMN} \
         FROM {table} WHERE {where_sql} ORDER BY {order_by} LIMIT ${limit_bind} OFFSET ${offset_bind}"
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()));
    query = query.bind(tenant_id);
    for (_, value) in filters {
        query = query.bind(value.as_str());
    }
    // The search clause is present whenever `search_columns` is non-empty,
    // so its placeholder must always be bound. Bind NULL when no `q`
    // pattern was supplied — the clause is `$N::text IS NULL OR ...`
    // (NULL-safe), so an absent pattern matches every row.
    if !search_columns.is_empty() {
        query = query.bind(search_pattern);
    }
    query
        .bind(params.page_size)
        .bind(params.offset)
        .fetch_all(pg)
        .await
}

/// Lists tenant rows inside one resolved organization scope. The organization
/// predicate is added only when a scope is supplied, so the existing unscoped
/// directory helpers keep their contract while organization-owned OAuth admin
/// tables bind the verified login scope exactly.
pub(crate) async fn list_tenant_rows_in_organization(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    table: &str,
    select: &str,
    order_by: &str,
    params: &ListPageParams,
    search_pattern: Option<String>,
    search_columns: &[&str],
    filters: &[(&str, String)],
) -> Result<Vec<PgRow>, sqlx::Error> {
    let mut where_sql = String::from("tenant_id = $1 AND organization_id = $2");
    let mut bind_count = 2usize;
    for (column, _) in filters {
        bind_count += 1;
        where_sql.push_str(&format!(" AND {column} = ${bind_count}"));
    }
    if !search_columns.is_empty() {
        bind_count += 1;
        let clause = list_search_sql_clause(search_columns, &format!("${bind_count}"));
        where_sql.push_str(&format!(" {clause}"));
    }
    let limit_bind = bind_count + 1;
    let offset_bind = bind_count + 2;
    let sql = format!(
        "SELECT {select}, COUNT(*) OVER() AS {LIST_TOTAL_SQL_COLUMN} \
         FROM {table} WHERE {where_sql} ORDER BY {order_by} LIMIT ${limit_bind} OFFSET ${offset_bind}"
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()));
    query = query.bind(tenant_id).bind(organization_id);
    for (_, value) in filters {
        query = query.bind(value.as_str());
    }
    if !search_columns.is_empty() {
        query = query.bind(search_pattern);
    }
    query
        .bind(params.page_size)
        .bind(params.offset)
        .fetch_all(pg)
        .await
}

pub(crate) fn tree_resource_json(nodes: Vec<Value>) -> Value {
    sdkwork_tree_resource_json(nodes)
}

pub(crate) async fn retrieve_tenant_row(
    pg: &PgPool,
    tenant_id: &str,
    table: &str,
    select: &str,
    id: &str,
) -> Result<Option<PgRow>, sqlx::Error> {
    let sql = format!("SELECT {select} FROM {table} WHERE tenant_id = $1 AND id = $2 LIMIT 1");
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(pg)
        .await
}

pub(crate) async fn retrieve_tenant_row_in_organization(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    table: &str,
    select: &str,
    id: &str,
) -> Result<Option<PgRow>, sqlx::Error> {
    let sql = format!(
        "SELECT {select} FROM {table} \
         WHERE tenant_id = $1 AND organization_id = $2 AND id = $3 LIMIT 1"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(organization_id)
        .bind(id)
        .fetch_optional(pg)
        .await
}

/// Typed PATCH assignment value. Binding every value as TEXT broke INTEGER
/// columns (e.g. `enabled`) with "column is of type integer but expression is
/// of type text" because sqlx sends the parameter with an explicit type, so
/// PostgreSQL never applies its implicit unknown-literal cast.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PatchValue {
    Text(String),
    Int(i32),
    /// Explicit NULL for a nullable TEXT column (e.g. clearing an
    /// organization's parent link); `PatchValue::Text` only ever sets a value
    /// because empty request strings are dropped while reading fields.
    NullText,
}

pub(crate) async fn patch_tenant_row_tx<'e, E>(
    executor: E,
    tenant_id: &str,
    table: &str,
    id: &str,
    assignments: &[(String, PatchValue)],
) -> Result<bool, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    if assignments.is_empty() {
        return Ok(false);
    }

    let mut set_clause = String::new();
    for (index, (column, _)) in assignments.iter().enumerate() {
        if index > 0 {
            set_clause.push_str(", ");
        }
        set_clause.push_str(column);
        set_clause.push_str(" = $");
        set_clause.push_str(&(index + 3).to_string());
    }

    let sql = format!("UPDATE {table} SET {set_clause} WHERE tenant_id = $1 AND id = $2");
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(id);
    for (_, value) in assignments {
        query = match value {
            PatchValue::Text(text) => query.bind(text),
            PatchValue::Int(int) => query.bind(*int),
            PatchValue::NullText => query.bind(Option::<String>::None),
        };
    }

    let result = query.execute(executor).await?;
    Ok(result.rows_affected() > 0)
}

/// Organization-scoped PATCH: the row must belong to the resolved login scope
/// in addition to the verified tenant.
pub(crate) async fn patch_tenant_row_in_organization_tx<'e, E>(
    executor: E,
    tenant_id: &str,
    organization_id: &str,
    table: &str,
    id: &str,
    assignments: &[(String, PatchValue)],
) -> Result<bool, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    if assignments.is_empty() {
        return Ok(false);
    }

    let mut set_clause = String::new();
    for (index, (column, _)) in assignments.iter().enumerate() {
        if index > 0 {
            set_clause.push_str(", ");
        }
        set_clause.push_str(column);
        set_clause.push_str(" = $");
        set_clause.push_str(&(index + 3).to_string());
    }

    let organization_parameter = assignments.len() + 3;
    let sql = format!(
        "UPDATE {table} SET {set_clause} \
         WHERE tenant_id = $1 AND id = $2 AND organization_id = ${organization_parameter}"
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(id);
    for (_, value) in assignments {
        query = match value {
            PatchValue::Text(text) => query.bind(text),
            PatchValue::Int(int) => query.bind(*int),
            PatchValue::NullText => query.bind(Option::<String>::None),
        };
    }

    let result = query.bind(organization_id).execute(executor).await?;
    Ok(result.rows_affected() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_page_params_or_error_defaults_match_spec() {
        let params = list_page_params_or_error(&HashMap::new()).expect("defaults");
        assert_eq!(1, params.page);
        assert_eq!(20, params.page_size);
    }

    #[test]
    fn list_page_params_or_error_rejects_invalid_page_size() {
        let mut query = HashMap::new();
        query.insert("page_size".to_owned(), "201".to_owned());
        assert!(list_page_params_or_error(&query).is_err());
    }

    #[test]
    fn role_binding_list_filters_are_skipped_when_blank() {
        let query = HashMap::new();
        assert_eq!("", role_binding_list_filter_sql(&query, 6));
        assert!(role_binding_list_filter_values(&query).is_empty());
    }

    #[test]
    fn role_binding_list_filters_number_from_start_index() {
        let mut query = HashMap::new();
        query.insert("role_id".to_owned(), "role-1".to_owned());
        query.insert("scope_id".to_owned(), "scope-9".to_owned());
        query.insert("scope_kind".to_owned(), "  ".to_owned());
        assert_eq!(
            " AND b.role_id = $6 AND b.scope_id = $7",
            role_binding_list_filter_sql(&query, 6),
        );
        assert_eq!(
            vec!["role-1".to_owned(), "scope-9".to_owned()],
            role_binding_list_filter_values(&query),
        );
    }

    #[test]
    fn role_binding_list_filters_still_accept_legacy_camel_case_aliases() {
        let mut query = HashMap::new();
        query.insert("roleId".to_owned(), "role-1".to_owned());
        query.insert("principalKind".to_owned(), "user".to_owned());
        assert_eq!(
            " AND b.role_id = $1 AND b.principal_kind = $2",
            role_binding_list_filter_sql(&query, 1),
        );
        assert_eq!(
            vec!["role-1".to_owned(), "user".to_owned()],
            role_binding_list_filter_values(&query),
        );
    }

    #[test]
    fn list_page_invalid_parameter_error_returns_40003() {
        use sdkwork_iam_web_adapter::iam_wire_result_code;

        let response = list_page_invalid_parameter_error();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            iam_wire_result_code(StatusCode::BAD_REQUEST, "iam_invalid_list_query").as_i32(),
            40_003
        );
    }

    #[test]
    fn parse_timeline_keyset_cursor_round_trips() {
        let encoded = encode_timeline_keyset_cursor("2026-01-01T00:00:00Z", "audit-1");
        let parsed = parse_timeline_keyset_cursor(Some(&encoded))
            .expect("parsed")
            .expect("cursor");
        assert_eq!(parsed.created_at, "2026-01-01T00:00:00Z");
        assert_eq!(parsed.id, "audit-1");
    }

    #[test]
    fn page_json_uses_standard_page_info_fields() {
        let params = ListPageParams::parse(Some(2), Some(10));
        let payload = page_json(vec![json!({"id": "1"})], 25, &params);
        assert_eq!(
            payload["items"].as_array().map(|items| items.len()),
            Some(1)
        );
        assert_eq!(payload["pageInfo"]["mode"], "offset");
        assert_eq!(payload["pageInfo"]["page"], 2);
        assert_eq!(payload["pageInfo"]["pageSize"], 10);
        assert_eq!(payload["pageInfo"]["totalItems"], "25");
        assert_eq!(payload["pageInfo"]["hasMore"], true);
    }

    #[test]
    fn tree_resource_json_uses_standard_item_nodes_shape() {
        let payload = tree_resource_json(vec![json!({"organizationId": "org-1"})]);
        assert!(payload["item"]["nodes"].is_array());
        assert_eq!(payload["item"]["nodes"][0]["organizationId"], "org-1");
        assert!(payload.get("items").is_none());
    }

    #[test]
    fn unique_violation_detail_names_the_organization_code_key() {
        let error = unique_violation(
            "23505",
            Some("iam_organization"),
            Some("iam_organization_tenant_id_code_key"),
        );

        let detail =
            unique_violation_detail(&error, "an organization with this code already exists");

        assert_eq!(
            detail.as_deref(),
            Some(
                "an organization with this code already exists \
                 (unique key iam_organization_tenant_id_code_key on iam_organization)"
            )
        );
    }

    #[test]
    fn unique_violation_detail_ignores_non_unique_database_errors() {
        for code in ["23503", "23502", "42P01", "40001", "40P01"] {
            let error = unique_violation(code, Some("iam_organization"), None);
            assert_eq!(
                None,
                unique_violation_detail(&error, "conflict"),
                "SQLSTATE {code} is not a duplicate-value conflict"
            );
        }
    }

    #[test]
    fn unique_violation_detail_ignores_errors_that_are_not_database_errors() {
        let error = sqlx::Error::Protocol("connection reset".to_owned());
        assert_eq!(None, unique_violation_detail(&error, "conflict"));
    }

    /// Builds the `sqlx::Error` shape the PostgreSQL driver returns for a
    /// constraint violation, so classification is exercised without a server.
    fn unique_violation(code: &str, table: Option<&str>, constraint: Option<&str>) -> sqlx::Error {
        sqlx::Error::Database(Box::new(ConstraintViolation {
            code: code.to_owned(),
            table: table.map(str::to_owned),
            constraint: constraint.map(str::to_owned),
        }))
    }

    #[derive(Debug)]
    struct ConstraintViolation {
        code: String,
        table: Option<String>,
        constraint: Option<String>,
    }

    impl std::fmt::Display for ConstraintViolation {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(formatter, "database error: {}", self.code)
        }
    }

    impl std::error::Error for ConstraintViolation {}

    impl sqlx::error::DatabaseError for ConstraintViolation {
        fn message(&self) -> &str {
            "duplicate key value violates unique constraint"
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
                "23502" => sqlx::error::ErrorKind::NotNullViolation,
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
