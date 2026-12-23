use sdkwork_iam_web_adapter::{
    AuthorizationEntryRequest, CAPABILITY_MP_AUDIT_STATUS, CAPABILITY_MP_AUDIT_SUBMIT,
    CAPABILITY_MP_CODE_COMMIT, CAPABILITY_MP_DOMAINS_MODIFY, CAPABILITY_MP_GRAY_RELEASE,
    CAPABILITY_MP_PRIVACY_SET, CAPABILITY_MP_RELEASE, CAPABILITY_MP_ROLLBACK,
    CAPABILITY_OA_MENU_PUBLISH, CAPABILITY_OA_MENU_RETRIEVE, ComponentPlatformConfigReader,
    PgAuthorizerTokenService, PgComponentPlatformConfigReader, PgComponentTokenCache,
    ReqwestWechatComponentTransport, WechatAuthorizerCapabilityService, WechatCapabilityError,
    WechatComponentApi, WechatComponentAuthorizationError, WechatComponentAuthorizationScope,
    WechatComponentAuthorizationSurface, WechatComponentAuthorizerError,
    WechatComponentTokenService, begin_authorization, is_supported_capability, now_epoch_seconds,
    record_audit_event,
};

const RESOURCE_ACCOUNT_CLIENT_BINDING_CONFLICT: &str =
    "oauth resource account client binding is missing, ambiguous, or inconsistent";
const RESOURCE_ACCOUNT_IDENTITY_CONFLICT: &str =
    "oauth resource account provider identity already exists";
const INTEGRATION_CREDENTIAL_BINDING_CONFLICT: &str =
    "oauth integration credentials require exactly one active client";
const RESOURCE_ACCOUNT_INTEGRATION_NOT_FOUND: &str =
    "oauth integration is not available in the resolved organization scope";

fn oauth_mutation_error(default_code: &str, error: String) -> Response {
    if error.contains(RESOURCE_ACCOUNT_INTEGRATION_NOT_FOUND) {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_integration_not_found",
            "integration not found",
        );
    }
    if error.contains(RESOURCE_ACCOUNT_CLIENT_BINDING_CONFLICT)
        || error.contains("OAuth resource account client binding")
    {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_resource_account_client_binding_conflict",
            "the resource account is not bound to exactly one matching OAuth client; repair the integration before retrying",
        );
    }
    if error.contains(RESOURCE_ACCOUNT_IDENTITY_CONFLICT) {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_resource_account_identity_conflict",
            "a resource account with this provider identity already exists",
        );
    }
    if error.contains(INTEGRATION_CREDENTIAL_BINDING_CONFLICT) {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_integration_client_binding_conflict",
            "integration credentials can only be edited when exactly one active OAuth client is bound",
        );
    }
    internal_handler_error(default_code, error)
}

fn oauth_list_search_columns(table: &str) -> &'static [&'static str] {
    match table {
        "iam_oauth_integration" => &["provider_code", "integration_code", "display_name"],
        "iam_oauth_client" => &["provider_code", "client_code", "display_name"],
        "iam_oauth_secret" => &["secret_owner_id", "secret_kind"],
        "iam_oauth_surface" => &["surface_code", "display_name"],
        "iam_oauth_account_link" => &["provider_code", "integration_id"],
        "iam_oauth_grant" => &["provider_code", "integration_id"],
        "iam_oauth_callback_event" => &["provider_code", "integration_id", "flow_kind"],
        "iam_oauth_diagnostic_run" => &["provider_code", "integration_id", "run_kind"],
        "iam_oauth_policy" => &["policy_code", "display_name"],
        // Flow configurations have no provider_code column; their searchable
        // operator-facing fields are the flow kind and purpose. Falling through
        // to `provider_code` made every list fail at SQL parse time with 50001.
        "iam_oauth_flow_config" => &["flow_kind", "flow_purpose"],
        // Account search covers the operator-facing identity fields: the
        // display name, the AppID (provider_account_id), the account code and
        // the WeChat original id (gh_xxx).
        "iam_oauth_resource_account" => &[
            "display_name",
            "provider_account_id",
            "resource_account_code",
            "provider_account_original_id",
        ],
        _ if table.starts_with("iam_oauth_") => &["provider_code"],
        _ => &[],
    }
}

/// The developer-management admin resources that are partitioned by the
/// verified organization scope. Other OAuth admin tables keep their existing
/// tenant-level contract until their owning contract declares the same scope.
fn oauth_table_is_organization_scoped(table: &str) -> bool {
    matches!(
        table,
        "iam_oauth_resource_account" | "iam_oauth_integration"
    )
}

async fn tenant_list(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    query: &HashMap<String, String>,
    spec: &TenantResourceSpec,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(ctx) else {
        return tenant_id_from_context(ctx).err().expect("error response");
    };
    let organization_scope = match resolved_organization_scope_from_context(ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };

    let Ok(params) = list_page_params_or_error(query) else {
        return list_page_params_or_error(query)
            .err()
            .expect("error response");
    };
    let search_pattern = list_search_pattern(query);
    let search_columns = oauth_list_search_columns(spec.table);
    let filters = collect_oauth_list_filters(query, spec.table);
    let provider_client_id = if spec.table == "iam_oauth_integration" {
        query
            .get("providerClientId")
            .or_else(|| query.get("provider_client_id"))
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    } else {
        None
    };
    let listed = if oauth_table_is_organization_scoped(spec.table) {
        if let Some(provider_client_id) = provider_client_id.as_deref() {
            list_oauth_integration_rows_with_client_filter(
                pg,
                &tenant_id,
                &organization_scope,
                spec,
                &params,
                search_pattern,
                search_columns,
                &filters,
                provider_client_id,
            )
            .await
        } else {
            list_tenant_rows_in_organization(
                pg,
                &tenant_id,
                &organization_scope,
                spec.table,
                spec.list_select,
                spec.list_order,
                &params,
                search_pattern,
                search_columns,
                &filters,
            )
            .await
        }
    } else {
        list_tenant_rows(
            pg,
            &tenant_id,
            spec.table,
            spec.list_select,
            spec.list_order,
            &params,
            search_pattern,
            search_columns,
            &filters,
        )
        .await
    };
    match listed {
        Ok(rows) => {
            let mut page = page_json_from_rows(rows, &params, |row| {
                row_to_json_with_aliases(row, spec.columns, spec.id_aliases)
            });
            let enriched = match page.get_mut("items").and_then(Value::as_array_mut) {
                Some(items) => {
                    enrich_oauth_list_items(pg, &tenant_id, &organization_scope, spec.table, items)
                        .await
                }
                None => Ok(()),
            };
            match enriched {
                Ok(()) => appbase_ok(page),
                Err(error) => internal_handler_error(spec.list_error, error),
            }
        }
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            spec.list_error,
            &error.to_string(),
        ),
    }
}

/// Lists organization-scoped integrations whose bound OAuth client carries
/// the requested provider client id (AppID). Quick-setup account creation uses
/// this server-side filter instead of scanning a 200-row integration page and
/// matching the AppID in the browser.
#[allow(clippy::too_many_arguments)]
async fn list_oauth_integration_rows_with_client_filter(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    spec: &TenantResourceSpec,
    params: &crate::backend_sql::ListPageParams,
    search_pattern: Option<String>,
    search_columns: &[&str],
    filters: &[(&str, String)],
    provider_client_id: &str,
) -> Result<Vec<sqlx::postgres::PgRow>, sqlx::Error> {
    let mut where_sql = String::from("tenant_id = $1 AND organization_id = $2");
    let mut bind_count = 2usize;
    for (column, _) in filters {
        bind_count += 1;
        where_sql.push_str(&format!(" AND {column} = ${bind_count}"));
    }
    bind_count += 1;
    where_sql.push_str(&format!(
        " AND EXISTS (SELECT 1 FROM iam_oauth_client c \
          WHERE c.tenant_id = iam_oauth_integration.tenant_id \
            AND c.organization_id = iam_oauth_integration.organization_id \
            AND c.integration_id = iam_oauth_integration.id \
            AND c.provider_client_id = ${bind_count})"
    ));
    if !search_columns.is_empty() {
        bind_count += 1;
        let clause = list_search_sql_clause(search_columns, &format!("${bind_count}"));
        where_sql.push_str(&format!(" {clause}"));
    }
    let limit_bind = bind_count + 1;
    let offset_bind = bind_count + 2;
    let sql = format!(
        "SELECT {}, COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM {} WHERE {where_sql} ORDER BY {} LIMIT ${limit_bind} OFFSET ${offset_bind}",
        spec.list_select, spec.table, spec.list_order
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(organization_id);
    for (_, value) in filters {
        query = query.bind(value.as_str());
    }
    query = query.bind(provider_client_id);
    if !search_columns.is_empty() {
        query = query.bind(search_pattern);
    }
    query
        .bind(params.page_size)
        .bind(params.offset)
        .fetch_all(pg)
        .await
}

/// OAuth list filters (`enabled`, `authorizationStatus`, `accountType`,
/// `resourceAccountKind`, and integration provider filters). Column names come
/// from a fixed allowlist so user input never reaches the SQL text.
fn collect_oauth_list_filters(
    query: &HashMap<String, String>,
    table: &str,
) -> Vec<(&'static str, String)> {
    let mut filters: Vec<(&'static str, String)> = Vec::new();
    if table == "iam_oauth_integration" {
        for (key, column) in [
            ("providerCode", "provider_code"),
            ("provider_code", "provider_code"),
        ] {
            let Some(value) = query.get(key) else {
                continue;
            };
            let normalized = value.trim();
            if !normalized.is_empty()
                && !filters.iter().any(|(existing, _)| *existing == column)
            {
                filters.push((column, normalized.to_owned()));
            }
        }
    }
    if table == "iam_oauth_resource_account" {
        if let Some(value) = query.get("enabled") {
            if value == "0" || value == "1" {
                filters.push(("enabled", value.clone()));
            }
        }
        for (key, column) in [
            ("authorizationStatus", "authorization_status"),
            ("authorization_status", "authorization_status"),
            ("accountType", "provider_account_type"),
            ("account_type", "provider_account_type"),
            ("resourceAccountKind", "resource_account_kind"),
            ("resource_account_kind", "resource_account_kind"),
        ] {
            let Some(value) = query.get(key) else {
                continue;
            };
            let normalized = value.trim();
            if !normalized.is_empty()
                && !filters.iter().any(|(existing, _)| *existing == column)
            {
                filters.push((column, normalized.to_owned()));
            }
        }
    }
    filters
}

async fn oauth_create_response(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    id: &str,
    spec: &TenantResourceSpec,
) -> Response {
    tenant_retrieve(state, ctx, id, spec).await
}

async fn oauth_commit_create<F>(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    pg: &PgPool,
    id: &str,
    spec: &TenantResourceSpec,
    detail: Value,
    insert: F,
) -> Response
where
    F: for<'a> FnOnce(
        &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<(), sqlx::Error>> + Send + 'a>,
    >,
{
    match directory_create_with_audit(pg, ctx, spec.table, id.to_string(), detail, insert).await {
        Ok(_) => oauth_create_response(state, ctx, id, spec).await,
        Err(error) => oauth_mutation_error(spec.create_error, error),
    }
}

async fn upsert_oauth_client_secret_tx(
    connection: &mut sqlx::PgConnection,
    tenant_id: &str,
    organization_id: &str,
    oauth_client_id: &str,
    secret_value: &str,
    now: &str,
) -> Result<(), sqlx::Error> {
    let secret_ref = sdkwork_iam_bootstrap::encode_signing_secret_ref(secret_value.as_bytes());
    let secret_hash = sdkwork_iam_bootstrap::hash_secret_ref(&secret_ref);
    sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_oauth_client \
         WHERE tenant_id = $1 AND organization_id = $3 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(oauth_client_id)
    .bind(organization_id)
    .fetch_one(&mut *connection)
    .await?;
    let active_secret_ids = sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_oauth_secret \
         WHERE tenant_id = $1 AND organization_id = $3 AND oauth_client_id = $2 \
           AND secret_kind = 'client_secret' AND status = 'active' \
         ORDER BY active_from DESC, updated_at DESC, id DESC \
         FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(oauth_client_id)
    .bind(organization_id)
    .fetch_all(&mut *connection)
    .await?;

    if let Some(secret_id) = active_secret_ids.first() {
        sqlx::query(
            "UPDATE iam_oauth_secret SET secret_ref = $1, secret_hash = $2, \
                    version = version + 1, updated_at = $3 \
             WHERE tenant_id = $4 AND organization_id = $6 AND id = $5",
        )
        .bind(&secret_ref)
        .bind(&secret_hash)
        .bind(now)
        .bind(tenant_id)
        .bind(secret_id)
        .bind(organization_id)
        .execute(&mut *connection)
        .await?;
        sqlx::query(
            "UPDATE iam_oauth_secret \
             SET status = 'rotated', active_until = COALESCE(active_until, $1), \
                 rotated_at = COALESCE(rotated_at, $1), updated_at = $1, version = version + 1 \
             WHERE tenant_id = $2 AND organization_id = $5 AND oauth_client_id = $3 \
               AND secret_kind = 'client_secret' AND status = 'active' AND id <> $4",
        )
        .bind(now)
        .bind(tenant_id)
        .bind(oauth_client_id)
        .bind(secret_id)
        .bind(organization_id)
        .execute(&mut *connection)
        .await?;
    } else {
        let secret_id = format!("iamos-{}", Uuid::new_v4());
        sqlx::query(
            "INSERT INTO iam_oauth_secret \
                (id, uuid, tenant_id, organization_id, secret_owner_kind, secret_owner_id, oauth_client_id, \
                 secret_kind, secret_ref, secret_hash, active_from, status, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'oauth_client', $5, $5, 'client_secret', $6, $7, $8, \
                     'active', $8, $8)",
        )
        .bind(secret_id)
        .bind(Uuid::new_v4().to_string())
        .bind(tenant_id)
        .bind(organization_id)
        .bind(oauth_client_id)
        .bind(&secret_ref)
        .bind(&secret_hash)
        .bind(now)
        .execute(&mut *connection)
        .await?;
    }

    sqlx::query(
        "UPDATE iam_oauth_client SET secret_config_status = 'configured', updated_at = $1 \
         WHERE tenant_id = $2 AND organization_id = $4 AND id = $3",
    )
    .bind(now)
    .bind(tenant_id)
    .bind(oauth_client_id)
    .bind(organization_id)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

/// Provider message-push settings carried by the resource account's config
/// document. The webhook row is derived server-side so clients never scan the
/// tenant's webhook list to find the one bound to an account.
#[derive(Clone, Debug)]
struct ResourceAccountNotifyConfig {
    url: String,
    verification_token_status: String,
    encoding_aes_key_status: String,
}

fn resource_account_notify_config(config: Option<&Value>) -> Option<ResourceAccountNotifyConfig> {
    let notify = config?.get("notify")?;
    if !notify.is_object() {
        return None;
    }
    let url = notify
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())?
        .to_owned();
    let status = |keys: &[&str]| {
        if keys.iter().any(|key| {
            notify
                .get(*key)
                .and_then(Value::as_str)
                .map(str::trim)
                .is_some_and(|value| !value.is_empty())
        }) {
            "configured".to_owned()
        } else {
            "missing".to_owned()
        }
    };
    Some(ResourceAccountNotifyConfig {
        url,
        verification_token_status: status(&["token", "verificationToken", "verification_token"]),
        encoding_aes_key_status: status(&["encodingAesKey", "encoding_aes_key"]),
    })
}

async fn upsert_resource_account_notify_webhook_tx(
    connection: &mut sqlx::PgConnection,
    tenant_id: &str,
    organization_id: &str,
    resource_account_id: &str,
    integration_id: &str,
    provider_code: &str,
    display_name: &str,
    notify: &ResourceAccountNotifyConfig,
    now: &str,
) -> Result<(), sqlx::Error> {
    let callback_url_hash = sdkwork_iam_bootstrap::hash_secret_ref(&notify.url);
    let existing_id = sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_oauth_webhook_config \
         WHERE tenant_id = $1 AND organization_id = $3 AND resource_account_id = $2 \
           AND webhook_kind = 'message_push' AND status = 'active' \
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(resource_account_id)
    .bind(organization_id)
    .fetch_optional(&mut *connection)
    .await?;
    if let Some(webhook_config_id) = existing_id {
        sqlx::query(
            "UPDATE iam_oauth_webhook_config SET callback_url = $1, callback_url_hash = $2, \
                    verification_token_status = $3, encoding_aes_key_status = $4, updated_at = $5 \
             WHERE tenant_id = $6 AND organization_id = $8 AND id = $7",
        )
        .bind(&notify.url)
        .bind(&callback_url_hash)
        .bind(&notify.verification_token_status)
        .bind(&notify.encoding_aes_key_status)
        .bind(now)
        .bind(tenant_id)
        .bind(&webhook_config_id)
        .bind(organization_id)
        .execute(&mut *connection)
        .await?;
        return Ok(());
    }
    let webhook_config_id = format!("iamowh-{}", Uuid::new_v4());
    let display_name = {
        let trimmed = display_name.trim();
        if trimmed.is_empty() {
            "Official account message push"
        } else {
            trimmed
        }
    };
    sqlx::query(
        "INSERT INTO iam_oauth_webhook_config \
            (id, uuid, tenant_id, organization_id, integration_id, resource_account_id, provider_code, \
             webhook_code, webhook_kind, display_name, callback_url, callback_url_hash, callback_public_id, \
             verification_token_status, encoding_aes_key_status, encryption_mode, message_handling_mode, \
             status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'message_push', $9, $10, $11, $12, $13, $14, \
                 'plain', 'ack_only', 'active', $15, $15)",
    )
    .bind(&webhook_config_id)
    .bind(Uuid::new_v4().to_string())
    .bind(tenant_id)
    .bind(organization_id)
    .bind(integration_id)
    .bind(resource_account_id)
    .bind(provider_code)
    .bind(format!("oa-notify-{resource_account_id}"))
    .bind(display_name)
    .bind(&notify.url)
    .bind(&callback_url_hash)
    .bind(format!("cb-{}", Uuid::new_v4()))
    .bind(&notify.verification_token_status)
    .bind(&notify.encoding_aes_key_status)
    .bind(now)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ResourceAccountClientBinding {
    Bound { client_id: String, backfill: bool },
    Conflict,
}

async fn resolve_resource_account_client_binding_tx(
    connection: &mut sqlx::PgConnection,
    tenant_id: &str,
    organization_id: &str,
    integration_id: &str,
    provider_code: &str,
    provider_account_id: &str,
    stored_oauth_client_id: Option<&str>,
) -> Result<ResourceAccountClientBinding, sqlx::Error> {
    if let Some(stored_oauth_client_id) = stored_oauth_client_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let matches = sqlx::query_scalar::<_, String>(
            "SELECT c.id FROM iam_oauth_integration i \
             JOIN iam_oauth_client c \
               ON c.tenant_id = i.tenant_id AND c.organization_id = i.organization_id \
              AND c.integration_id = i.id \
              AND c.provider_code = i.provider_code \
             WHERE i.tenant_id = $1 AND i.organization_id = $2 AND i.id = $3 \
               AND i.provider_code = $4 \
               AND c.id = $5 AND c.provider_client_id = $6 \
             FOR SHARE",
        )
        .bind(tenant_id)
        .bind(organization_id)
        .bind(integration_id)
        .bind(provider_code)
        .bind(stored_oauth_client_id)
        .bind(provider_account_id)
        .fetch_optional(&mut *connection)
        .await?;
        return Ok(match matches {
            Some(client_id) => ResourceAccountClientBinding::Bound {
                client_id,
                backfill: false,
            },
            None => ResourceAccountClientBinding::Conflict,
        });
    }

    let matches = sqlx::query_scalar::<_, String>(
        "SELECT c.id FROM iam_oauth_integration i \
         JOIN iam_oauth_client c \
           ON c.tenant_id = i.tenant_id AND c.organization_id = i.organization_id \
          AND c.integration_id = i.id \
          AND c.provider_code = i.provider_code \
         WHERE i.tenant_id = $1 AND i.organization_id = $2 AND i.id = $3 \
           AND i.provider_code = $4 \
           AND c.provider_client_id = $5 \
         ORDER BY CASE WHEN c.enabled = 1 THEN 0 ELSE 1 END, c.id \
         LIMIT 2 FOR SHARE",
    )
    .bind(tenant_id)
    .bind(organization_id)
    .bind(integration_id)
    .bind(provider_code)
    .bind(provider_account_id)
    .fetch_all(&mut *connection)
    .await?;
    Ok(match matches.as_slice() {
        [client_id] => ResourceAccountClientBinding::Bound {
            client_id: client_id.clone(),
            backfill: true,
        },
        _ => ResourceAccountClientBinding::Conflict,
    })
}

async fn load_resource_account_exchange_context(
    pg: &PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
    resource_account_id: &str,
    integration_id: &str,
    provider_code: &str,
    provider_account_id: &str,
    stored_oauth_client_id: Option<&str>,
) -> Result<Option<sdkwork_iam_web_adapter::OAuthIntegrationExchangeContext>, String> {
    let organization_scope = match resolved_organization_scope_from_context(ctx) {
        Ok(scope) => scope,
        Err(_) => {
            return Err("verified login organization scope is missing or inconsistent".to_owned());
        }
    };
    let mut tx = pg.begin().await.map_err(|error| error.to_string())?;
    let binding = resolve_resource_account_client_binding_tx(
        &mut *tx,
        tenant_id,
        &organization_scope,
        integration_id,
        provider_code,
        provider_account_id,
        stored_oauth_client_id,
    )
    .await
    .map_err(|error| error.to_string())?;
    let ResourceAccountClientBinding::Bound {
        client_id,
        backfill,
    } = binding
    else {
        return Err(RESOURCE_ACCOUNT_CLIENT_BINDING_CONFLICT.to_string());
    };
    if backfill {
        let updated = sqlx::query(
            "UPDATE iam_oauth_resource_account \
             SET oauth_client_id = $1, updated_at = $2, version = version + 1 \
             WHERE tenant_id = $3 AND organization_id = $8 AND id = $4 AND integration_id = $5 \
               AND provider_code = $6 AND provider_account_id = $7 AND oauth_client_id IS NULL",
        )
        .bind(&client_id)
        .bind(Utc::now().to_rfc3339())
        .bind(tenant_id)
        .bind(resource_account_id)
        .bind(integration_id)
        .bind(provider_code)
        .bind(provider_account_id)
        .bind(&organization_scope)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        if updated.rows_affected() != 1 {
            return Err(RESOURCE_ACCOUNT_CLIENT_BINDING_CONFLICT.to_string());
        }
        record_backend_mutation_audit_tx(
            &mut *tx,
            ctx,
            "iam.oauth.resourceAccounts.clientBindings.repair",
            "iam_oauth_resource_account",
            resource_account_id,
            json!({ "oauthClientId": client_id }),
        )
        .await?;
    }
    tx.commit().await.map_err(|error| error.to_string())?;

    sdkwork_iam_web_adapter::load_oauth_integration_exchange_context_for_client_any_state(
        pg,
        tenant_id,
        integration_id,
        &client_id,
        provider_code,
        provider_account_id,
    )
    .await
}

fn resource_account_binding_error(code: &str) -> Response {
    appbase_error(
        StatusCode::CONFLICT,
        code,
        "the resource account is not bound to exactly one matching OAuth client; repair the integration before retrying",
    )
}

async fn tenant_retrieve(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    id: &str,
    spec: &TenantResourceSpec,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(ctx) else {
        return tenant_id_from_context(ctx).err().expect("error response");
    };
    let organization_scope = match resolved_organization_scope_from_context(ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };

    let retrieved = if oauth_table_is_organization_scoped(spec.table) {
        retrieve_tenant_row_in_organization(
            pg,
            &tenant_id,
            &organization_scope,
            spec.table,
            spec.list_select,
            id,
        )
        .await
    } else {
        retrieve_tenant_row(pg, &tenant_id, spec.table, spec.list_select, id).await
    };
    match retrieved {
        Ok(Some(row)) => {
            let mut item = row_to_json_with_aliases(&row, spec.columns, spec.id_aliases);
            let enriched = enrich_oauth_list_items(
                pg,
                &tenant_id,
                &organization_scope,
                spec.table,
                std::slice::from_mut(&mut item),
            )
            .await;
            match enriched {
                Ok(()) => appbase_ok(item),
                Err(error) => appbase_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    spec.retrieve_error,
                    &error,
                ),
            }
        }
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            spec.retrieve_error,
            "resource not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            spec.retrieve_error,
            &error.to_string(),
        ),
    }
}

async fn tenant_delete(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    id: &str,
    table: &str,
    error_code: &str,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(ctx) else {
        return tenant_id_from_context(ctx).err().expect("error response");
    };
    let organization_scope = match resolved_organization_scope_from_context(ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let organization_scoped = oauth_table_is_organization_scoped(table);

    let table_owned = table.to_owned();
    let id_owned = id.to_owned();
    let organization_scope_owned = organization_scope.clone();
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        &format!("{table}.delete"),
        table,
        id_owned.clone(),
        json!({ "deleted": true }),
        |tx| {
            Box::pin(async move {
                if organization_scoped {
                    let sql = format!(
                        "DELETE FROM {table_owned} \
                         WHERE tenant_id = $1 AND organization_id = $3 AND id = $2"
                    );
                    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                        .bind(&tenant_id)
                        .bind(&id_owned)
                        .bind(&organization_scope_owned)
                        .execute(&mut **tx)
                        .await
                        .map(|result| result.rows_affected())
                } else {
                    let sql = format!("DELETE FROM {table_owned} WHERE tenant_id = $1 AND id = $2");
                    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                        .bind(&tenant_id)
                        .bind(&id_owned)
                        .execute(&mut **tx)
                        .await
                        .map(|result| result.rows_affected())
                }
            })
        },
        |rows_affected| *rows_affected > 0,
    )
    .await
    {
        Ok(rows_affected) if rows_affected > 0 => StatusCode::NO_CONTENT.into_response(),
        Ok(_) => appbase_error(StatusCode::NOT_FOUND, error_code, "resource not found"),
        Err(error) => appbase_error(StatusCode::INTERNAL_SERVER_ERROR, error_code, &error),
    }
}

/// Enriches resource-account rows with the decrypted provider client secret
/// from the linked OAuth client's active `client_secret` row. The admin edit
/// drawer shows the full saved record (AppID + AppSecret); the secret is only
/// stored encoded/encrypted and is decoded here for display, never on write.
/// Accounts without a matching active client/secret row keep no secret field.
async fn enrich_resource_account_client_secrets(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    items: &mut [Value],
) -> Result<(), String> {
    let account_ids: Vec<String> = items
        .iter()
        .filter_map(|item| {
            item.get("resourceAccountId")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect();
    if account_ids.is_empty() {
        return Ok(());
    }
    // One pass: join each account to the client matching its AppID and to the
    // client's most recent active secret row (ordered so the newest wins).
    let rows = sqlx::query(
        "SELECT ra.id, s.secret_ref \
         FROM iam_oauth_resource_account ra \
         JOIN iam_oauth_client c \
           ON c.tenant_id = ra.tenant_id AND c.organization_id = ra.organization_id \
          AND c.integration_id = ra.integration_id \
          AND c.id = COALESCE(ra.oauth_client_id, ( \
              SELECT MIN(c2.id) FROM iam_oauth_client c2 \
              WHERE c2.tenant_id = ra.tenant_id AND c2.organization_id = ra.organization_id \
                AND c2.integration_id = ra.integration_id \
                AND c2.provider_code = ra.provider_code \
                AND c2.provider_client_id = ra.provider_account_id \
              HAVING COUNT(*) = 1 \
          )) \
          AND c.provider_client_id = ra.provider_account_id AND c.provider_code = ra.provider_code \
         JOIN iam_oauth_secret s \
           ON s.tenant_id = ra.tenant_id AND s.organization_id = ra.organization_id \
          AND s.secret_owner_kind = 'oauth_client' \
          AND s.secret_owner_id = c.id AND s.secret_kind = 'client_secret' \
          AND s.status = 'active' \
         WHERE ra.tenant_id = $1 AND ra.organization_id = $3 AND ra.id = ANY($2) \
         ORDER BY ra.id, s.active_from DESC, s.updated_at DESC, s.id DESC",
    )
    .bind(tenant_id)
    .bind(&account_ids)
    .bind(organization_id)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load oauth client secrets failed: {error}"))?;

    let mut secrets_by_account: HashMap<String, String> = HashMap::new();
    for row in rows {
        let account_id: String = row.get(0);
        if secrets_by_account.contains_key(&account_id) {
            continue;
        }
        let secret_ref: String = row.get(1);
        if let Ok(decoded) = sdkwork_iam_web_adapter::decode_signing_secret_ref(&secret_ref) {
            if let Ok(secret) = String::from_utf8(decoded) {
                if !secret.trim().is_empty() {
                    secrets_by_account.insert(account_id, secret);
                }
            }
        }
    }
    for item in items.iter_mut() {
        let Some(account_id) = item.get("resourceAccountId").and_then(Value::as_str) else {
            continue;
        };
        if let (Some(secret), Value::Object(map)) = (secrets_by_account.get(account_id), item) {
            map.insert("providerClientSecret".to_owned(), json!(secret));
        }
    }
    // The provider callback lives on the web login surface; surface it on the
    // account row so the drawer can show the effective callback an operator may
    // later override or clear.
    let redirect_rows = sqlx::query(
        "SELECT ra.id, s.redirect_uri \
         FROM iam_oauth_resource_account ra \
         JOIN iam_oauth_surface s \
           ON s.tenant_id = ra.tenant_id AND s.organization_id = ra.organization_id \
          AND s.integration_id = ra.integration_id \
          AND s.surface_kind = 'web' AND s.status = 'active' \
         WHERE ra.tenant_id = $1 AND ra.organization_id = $3 AND ra.id = ANY($2) \
           AND s.redirect_uri IS NOT NULL AND s.redirect_uri <> '' \
         ORDER BY ra.id, s.updated_at DESC",
    )
    .bind(tenant_id)
    .bind(&account_ids)
    .bind(organization_id)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load oauth surface redirect uris failed: {error}"))?;
    let mut redirect_by_account: HashMap<String, String> = HashMap::new();
    for row in redirect_rows {
        let account_id: String = row.get(0);
        let redirect_uri: String = row.get(1);
        redirect_by_account
            .entry(account_id)
            .or_insert(redirect_uri);
    }
    for item in items.iter_mut() {
        let Some(account_id) = item.get("resourceAccountId").and_then(Value::as_str) else {
            continue;
        };
        if let (Some(redirect_uri), Value::Object(map)) =
            (redirect_by_account.get(account_id), item)
        {
            map.insert("redirectUri".to_owned(), json!(redirect_uri));
        }
    }
    Ok(())
}

/// Enriches resource-account rows with the human-readable owner labels the admin
/// list renders.
///
/// The base projection already carries the ownership ids (`organization_id`,
/// `maintainer_user_id`); resolving them per row in every host would be an N+1
/// against the IAM directory, so one pass resolves each organization name and
/// each maintainer's display name/username for the whole page and attaches them
/// as `organizationName`, `maintainerDisplayName`, and `maintainerUsername`.
/// A missing directory row leaves the label absent (the client falls back to the
/// id instead of inventing a name).
async fn enrich_resource_account_owners(
    pg: &PgPool,
    tenant_id: &str,
    items: &mut [Value],
) -> Result<(), String> {
    let mut user_ids: Vec<String> = Vec::new();
    let mut organization_ids: Vec<String> = Vec::new();
    for item in items.iter() {
        if let Some(user_id) = item.get("maintainerUserId").and_then(Value::as_str) {
            let user_id = user_id.trim();
            if !user_id.is_empty() && !user_ids.iter().any(|existing| existing == user_id) {
                user_ids.push(user_id.to_owned());
            }
        }
        if let Some(organization_id) = item.get("organizationId").and_then(Value::as_str) {
            let organization_id = organization_id.trim();
            if !organization_id.is_empty()
                && !organization_ids
                    .iter()
                    .any(|existing| existing == organization_id)
            {
                organization_ids.push(organization_id.to_owned());
            }
        }
    }
    if user_ids.is_empty() && organization_ids.is_empty() {
        return Ok(());
    }

    let mut maintainers: HashMap<String, (String, String)> = HashMap::new();
    if !user_ids.is_empty() {
        let rows = sqlx::query(
            "SELECT id, username, display_name FROM iam_user WHERE tenant_id = $1 AND id = ANY($2)",
        )
        .bind(tenant_id)
        .bind(&user_ids)
        .fetch_all(pg)
        .await
        .map_err(|error| format!("load resource account maintainers failed: {error}"))?;
        for row in rows {
            maintainers.insert(row.get(0), (row.get(1), row.get(2)));
        }
    }

    let mut organizations: HashMap<String, String> = HashMap::new();
    if !organization_ids.is_empty() {
        let rows = sqlx::query(
            "SELECT id, name FROM iam_organization WHERE tenant_id = $1 AND id = ANY($2)",
        )
        .bind(tenant_id)
        .bind(&organization_ids)
        .fetch_all(pg)
        .await
        .map_err(|error| format!("load resource account organizations failed: {error}"))?;
        for row in rows {
            organizations.insert(row.get(0), row.get(1));
        }
    }

    for item in items.iter_mut() {
        let Value::Object(map) = item else {
            continue;
        };
        let maintainer = map
            .get("maintainerUserId")
            .and_then(Value::as_str)
            .map(str::to_owned);
        if let Some((username, display_name)) =
            maintainer.and_then(|user_id| maintainers.get(&user_id).cloned())
        {
            map.insert("maintainerUsername".to_owned(), json!(username));
            map.insert("maintainerDisplayName".to_owned(), json!(display_name));
        }
        let organization = map
            .get("organizationId")
            .and_then(Value::as_str)
            .map(str::to_owned);
        if let Some(name) =
            organization.and_then(|organization_id| organizations.get(&organization_id).cloned())
        {
            map.insert("organizationName".to_owned(), json!(name));
        }
    }
    Ok(())
}

/// Enriches integration rows with the provider client id and the decrypted
/// client secret of their active OAuth client. The integration table has no
/// `provider_client_id`/secret columns — both live on the linked client and
/// secret rows — so the quick-setup controller can match an existing
/// integration by AppID (reuse instead of duplicate) and the edit drawer can
/// show the complete saved record.
async fn enrich_integration_client_ids(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    items: &mut [Value],
) -> Result<(), String> {
    let integration_ids: Vec<String> = items
        .iter()
        .filter_map(|item| item.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    if integration_ids.is_empty() {
        return Ok(());
    }
    let rows = sqlx::query(
        "SELECT c.integration_id, c.provider_client_id, s.secret_ref \
         FROM iam_oauth_client c \
         LEFT JOIN iam_oauth_secret s \
           ON s.tenant_id = c.tenant_id AND s.organization_id = c.organization_id \
          AND s.secret_owner_kind = 'oauth_client' \
          AND s.secret_owner_id = c.id AND s.secret_kind = 'client_secret' \
          AND s.status = 'active' \
         WHERE c.tenant_id = $1 AND c.organization_id = $3 \
           AND c.integration_id = ANY($2) AND c.status = 'active' \
         ORDER BY c.integration_id, CASE WHEN c.enabled = 1 THEN 0 ELSE 1 END, s.active_from DESC",
    )
    .bind(tenant_id)
    .bind(&integration_ids)
    .bind(organization_id)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load oauth integration client ids failed: {error}"))?;

    let mut client_id_by_integration: HashMap<String, String> = HashMap::new();
    let mut secret_by_integration: HashMap<String, String> = HashMap::new();
    for row in rows {
        let integration_id: String = row.get(0);
        let provider_client_id: String = row.get(1);
        let secret_ref: Option<String> = row.get(2);
        client_id_by_integration
            .entry(integration_id.clone())
            .or_insert(provider_client_id);
        if let Some(secret_ref) = secret_ref {
            if secret_by_integration.contains_key(&integration_id) {
                continue;
            }
            if let Ok(decoded) = sdkwork_iam_web_adapter::decode_signing_secret_ref(&secret_ref) {
                if let Ok(secret) = String::from_utf8(decoded) {
                    if !secret.trim().is_empty() {
                        secret_by_integration.insert(integration_id, secret);
                    }
                }
            }
        }
    }
    // The integration row has no callback column either; the redirect URI
    // lives on the web login surface, so surface it alongside the credentials
    // for the edit drawer.
    let surface_rows = sqlx::query(
        "SELECT integration_id, redirect_uri \
         FROM iam_oauth_surface \
         WHERE tenant_id = $1 AND organization_id = $3 \
           AND integration_id = ANY($2) AND surface_kind = 'web' \
           AND status = 'active' AND redirect_uri IS NOT NULL",
    )
    .bind(tenant_id)
    .bind(&integration_ids)
    .bind(organization_id)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("load oauth integration redirect uris failed: {error}"))?;
    let mut redirect_by_integration: HashMap<String, String> = HashMap::new();
    for row in surface_rows {
        let integration_id: String = row.get(0);
        let redirect_uri: String = row.get(1);
        redirect_by_integration
            .entry(integration_id)
            .or_insert(redirect_uri);
    }
    for item in items {
        let Some(integration_id) = item.get("id").and_then(Value::as_str).map(str::to_string)
        else {
            continue;
        };
        let Value::Object(map) = item else {
            continue;
        };
        if let Some(client_id) = client_id_by_integration.get(&integration_id) {
            map.insert("providerClientId".to_owned(), json!(client_id));
        }
        if let Some(secret) = secret_by_integration.get(&integration_id) {
            map.insert("providerClientSecret".to_owned(), json!(secret));
        }
        if let Some(redirect_uri) = redirect_by_integration.get(&integration_id) {
            map.insert("redirectUri".to_owned(), json!(redirect_uri));
        }
    }
    Ok(())
}

/// Applies per-table read enrichment to a list of row JSON objects so the
/// oauth quick-setup surface can show the complete saved record.
async fn enrich_oauth_list_items(
    pg: &PgPool,
    tenant_id: &str,
    organization_id: &str,
    table: &str,
    items: &mut [Value],
) -> Result<(), String> {
    match table {
        "iam_oauth_resource_account" => {
            enrich_resource_account_client_secrets(pg, tenant_id, organization_id, items).await?;
            enrich_resource_account_owners(pg, tenant_id, items).await
        }
        "iam_oauth_integration" => {
            enrich_integration_client_ids(pg, tenant_id, organization_id, items).await
        }
        _ => Ok(()),
    }
}

async fn tenant_patch(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    id: &str,
    body: &Value,
    spec: &TenantResourceSpec,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(ctx) else {
        return tenant_id_from_context(ctx).err().expect("error response");
    };
    let organization_scope = match resolved_organization_scope_from_context(ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let organization_scoped = oauth_table_is_organization_scoped(spec.table);

    let now = Utc::now().to_rfc3339();
    let is_resource_account = spec.table == "iam_oauth_resource_account";
    let cascade_enabled = if spec.table == "iam_oauth_integration" {
        read_i32_field(body, &["enabled"])
    } else {
        None
    };
    // The integration row has no redirect_uri column — a provider callback URL
    // belongs to the login surface. When the operator syncs the integration
    // callback (`PATCH .../integrations/{id}` with `redirectUri`), cascade it
    // to the integration's web login surface instead of writing a
    // non-existent column (which previously failed with "column does not
    // exist" and surfaced as a masked 500).
    let cascade_redirect_uri = if spec.table == "iam_oauth_integration" {
        read_string_field(body, &["redirectUri", "redirect_uri"])
    } else {
        None
    };
    // Provider credentials also live on the linked client/secret rows, not on
    // the integration row. Editing an integration's AppID/Secret cascades the
    // change to `iam_oauth_client.provider_client_id` and the encoded
    // `iam_oauth_secret` row so the provider connection stays in sync.
    let cascade_integration_client_id = if spec.table == "iam_oauth_integration" {
        read_string_field(body, &["providerClientId", "provider_client_id"])
    } else {
        None
    };
    let cascade_integration_client_secret = if spec.table == "iam_oauth_integration" {
        read_string_field(body, &["providerClientSecret", "provider_client_secret"])
    } else {
        None
    };
    // The operator-facing AppID lives on both the resource account row
    // (provider_account_id) and the linked OAuth client
    // (provider_client_id); the AppSecret lives as an encoded, hashed
    // `iam_oauth_secret` row. When the quick-setup edit drawer patches the
    // resource account with either credential, cascade the change to the
    // client/secret rows so the provider connection stays in sync.
    let cascade_provider_account_id = if is_resource_account {
        read_string_field(body, &["providerAccountId", "provider_account_id"])
    } else {
        None
    };
    let cascade_provider_client_secret = if is_resource_account {
        read_string_field(body, &["providerClientSecret", "provider_client_secret"])
    } else {
        None
    };
    // The web authorization domain of the account config mirrors onto the web
    // login surface so the surface row stays in sync with the account record.
    let cascade_web_domain = if is_resource_account {
        body.get("config")
            .and_then(|config| read_string_field(config, &["webDomain", "web_domain"]))
    } else {
        None
    };
    // The account's web-authorization domains are the domains WeChat is told to
    // return to. Saving them must also provision the provider callback: the
    // first domain owns `https://{domain}/oauth/callback`, and every configured
    // domain is an allowed callback host. This keeps "fill the domains later"
    // equivalent to filling them during creation.
    let cascade_domain_callback: Option<DomainCallbackPlan> = if is_resource_account {
        body.get("config")
            .filter(|value| value.is_object())
            .and_then(|config| {
                // An explicitly entered callback wins over the derived one; the
                // admin controller writes that value onto the login surface.
                if read_string_field(config, &["redirectUri", "redirect_uri"]).is_some() {
                    return None;
                }
                let values = config
                    .get("webAuthDomains")
                    .or_else(|| config.get("web_auth_domains"))
                    .and_then(Value::as_array)?;
                let mut domains = Vec::new();
                for value in values.iter().filter_map(Value::as_str) {
                    if let Some(domain) = normalize_official_domain(value) {
                        if !domains.contains(&domain) {
                            domains.push(domain);
                        }
                    }
                }
                if domains.is_empty() {
                    // The list was cleared: revert to the deployment default
                    // callback instead of keeping a callback whose domain the
                    // operator just removed.
                    Some(DomainCallbackPlan::Clear)
                } else {
                    Some(DomainCallbackPlan::Set(domains))
                }
            })
    } else {
        None
    };
    // Webhook callback URLs carry a one-way integrity hash; recalculate it
    // whenever the URL is patched so the fingerprint stays truthful.
    let cascade_webhook_callback_url = if spec.table == "iam_oauth_webhook_config" {
        read_string_field(body, &["callbackUrl", "callback_url"])
    } else {
        None
    };
    // Saving the developer configuration (`config` JSON) marks the account as
    // connected: the operator has completed the provider setup, so the pending
    // authorization status is promoted to `authorized` exactly once.
    let cascade_authorize = is_resource_account
        && body
            .get("config")
            .filter(|value| value.is_object())
            .is_some();
    let cascade_notify_config = if is_resource_account {
        resource_account_notify_config(
            body.get("config").filter(|value| value.is_object()),
        )
    } else {
        None
    };
    // Resource-account edits cascade the operator-facing profile and switch to
    // the linked login integration/surface in the same transaction, so clients
    // save with one account PATCH instead of a second integration PATCH.
    let cascade_account_display_name = if is_resource_account {
        read_string_field(body, &["displayName", "display_name"])
    } else {
        None
    };
    let cascade_account_enabled = if is_resource_account {
        read_i32_field(body, &["enabled"])
    } else {
        None
    };
    let cascade_account_redirect_uri = if is_resource_account {
        body.get("config")
            .filter(|value| value.is_object())
            .and_then(|config| read_string_field(config, &["redirectUri", "redirect_uri"]))
    } else {
        None
    };
    let mut assignments = collect_resource_patch_assignments(body, spec.table);
    assignments.push(("updated_at".to_owned(), PatchValue::Text(now.clone())));

    let mut updated_fields = assignments
        .iter()
        .map(|(column, _)| column.as_str())
        .filter(|column| *column != "updated_at")
        .collect::<Vec<_>>();
    if cascade_redirect_uri.is_some() {
        updated_fields.push("redirect_uri");
    }
    if cascade_domain_callback.is_some() {
        updated_fields.push("redirect_uri");
    }
    if cascade_provider_account_id.is_some() {
        updated_fields.push("provider_account_id");
    }
    if cascade_provider_client_secret.is_some() {
        updated_fields.push("provider_client_secret");
    }
    if cascade_authorize {
        updated_fields.push("authorization_status");
    }
    if cascade_account_display_name.is_some() {
        updated_fields.push("display_name");
    }
    if cascade_account_enabled.is_some() {
        updated_fields.push("enabled");
    }
    if cascade_account_redirect_uri.is_some() {
        updated_fields.push("redirect_uri");
    }
    let audit_detail = json!({ "updatedFields": updated_fields });
    let table = spec.table.to_owned();
    let action = format!("{table}.update");
    let id_owned = id.to_owned();
    let tenant_id_owned = tenant_id.clone();
    let organization_scope_owned = organization_scope.clone();
    let cascade_notify_config_owned = cascade_notify_config.clone();

    let table_name = table.clone();
    match execute_conditional_mutation_with_audit(
        pg,
        ctx,
        &action,
        spec.table,
        id_owned.clone(),
        audit_detail,
        |tx| {
            Box::pin(async move {
                let tenant_id = tenant_id_owned.clone();
                let organization_scope = organization_scope_owned.clone();
                let table = table_name.clone();
                let id = id_owned.clone();
                let assignments = assignments.clone();
                let cascade_notify_config = cascade_notify_config_owned.clone();
                // Resolve the stable client binding before patching the AppID.
                // Legacy rows without oauth_client_id may be repaired only
                // when the previous AppID identifies exactly one client.
                let account_credentials = if is_resource_account
                    && (cascade_provider_account_id.is_some()
                        || cascade_provider_client_secret.is_some())
                {
                        sqlx::query(
                            "SELECT ra.integration_id, ra.provider_code, ra.provider_account_id, \
                                    ra.authorization_status, ra.oauth_client_id \
                             FROM iam_oauth_resource_account ra \
                             WHERE ra.tenant_id = $1 AND ra.organization_id = $2 AND ra.id = $3 \
                             LIMIT 1 FOR UPDATE",
                    )
                    .bind(&tenant_id)
                    .bind(&organization_scope)
                    .bind(&id)
                    .fetch_optional(&mut **tx)
                    .await?
                    .map(|row| {
                        (
                            row.get::<String, _>(0),
                            row.get::<String, _>(1),
                            row.get::<String, _>(2),
                            row.get::<String, _>(3),
                            row.get::<Option<String>, _>(4),
                        )
                    })
                } else {
                    None
                };
                let updated = if organization_scoped {
                    patch_tenant_row_in_organization_tx(
                        &mut **tx,
                        &tenant_id,
                        &organization_scope,
                        &table,
                        &id,
                        &assignments,
                    )
                    .await?
                } else {
                    patch_tenant_row_tx(&mut **tx, &tenant_id, &table, &id, &assignments).await?
                };
                if updated {
                    // Scan login picks the enabled account through
                    // `qr_default_enabled = 1`; enabling one official account
                    // clears the flag on every other one in the same
                    // transaction, so exactly one account is active at a time.
                    // The exclusivity window is per access mode: promoting a
                    // self-service channel must not switch off the
                    // operator-authorized account the tenant logs in with (and
                    // the other way round), so the scope is grouped by the
                    // patched row's own access mode.
                    if assignments.iter().any(|(column, value)| {
                        column == "qr_default_enabled" && matches!(value, PatchValue::Int(1))
                    }) {
                        sqlx::query(
                            "UPDATE iam_oauth_resource_account SET qr_default_enabled = 0, updated_at = $1 \
                             WHERE tenant_id = $2 AND organization_id = $4 \
                               AND resource_account_kind = 'official_account' \
                               AND id <> $3 AND qr_default_enabled = 1 \
                               AND access_mode = ( \
                                 SELECT access_mode FROM iam_oauth_resource_account \
                                 WHERE tenant_id = $2 AND organization_id = $4 AND id = $3 \
                               )",
                        )
                        .bind(&now)
                        .bind(&tenant_id)
                        .bind(&id)
                        .bind(&organization_scope)
                        .execute(&mut **tx)
                        .await?;
                    }
                    if let Some(enabled) = cascade_enabled {
                        sqlx::query(
                            "UPDATE iam_oauth_client SET enabled = $1, updated_at = $2 \
                             WHERE tenant_id = $3 AND organization_id = $5 AND integration_id = $4",
                        )
                        .bind(enabled)
                        .bind(&now)
                        .bind(&tenant_id)
                        .bind(&id)
                        .bind(&organization_scope)
                        .execute(&mut **tx)
                        .await?;
                        sqlx::query(
                            "UPDATE iam_oauth_surface SET enabled = $1, updated_at = $2 \
                             WHERE tenant_id = $3 AND organization_id = $5 AND integration_id = $4",
                        )
                        .bind(enabled)
                        .bind(&now)
                        .bind(&tenant_id)
                        .bind(&id)
                        .bind(&organization_scope)
                        .execute(&mut **tx)
                        .await?;
                    }
                    if let Some(redirect_uri) = cascade_redirect_uri {
                        sqlx::query(
                            "UPDATE iam_oauth_surface SET redirect_uri = $1, updated_at = $2 \
                             WHERE tenant_id = $3 AND organization_id = $5 \
                               AND integration_id = $4 AND surface_kind = 'web'",
                        )
                        .bind(&redirect_uri)
                        .bind(&now)
                        .bind(&tenant_id)
                        .bind(&id)
                        .bind(&organization_scope)
                        .execute(&mut **tx)
                        .await?;
                    }
                    if let Some(new_client_id) = cascade_integration_client_id {
                        let updated = sqlx::query(
                            "UPDATE iam_oauth_client SET provider_client_id = $1, updated_at = $2 \
                             WHERE tenant_id = $3 AND organization_id = $5 \
                               AND integration_id = $4 AND status = 'active'",
                        )
                        .bind(&new_client_id)
                        .bind(&now)
                        .bind(&tenant_id)
                        .bind(&id)
                        .bind(&organization_scope)
                        .execute(&mut **tx)
                        .await?;
                        if updated.rows_affected() != 1 {
                            return Err(sqlx::Error::Protocol(
                                INTEGRATION_CREDENTIAL_BINDING_CONFLICT.to_string(),
                            ));
                        }
                    }
                    if let Some(secret_value) = cascade_integration_client_secret {
                        let client_ids = sqlx::query_scalar::<_, String>(
                            "SELECT id FROM iam_oauth_client \
                             WHERE tenant_id = $1 AND organization_id = $3 \
                               AND integration_id = $2 AND status = 'active' \
                             ORDER BY id LIMIT 2 FOR SHARE",
                        )
                        .bind(&tenant_id)
                        .bind(&id)
                        .bind(&organization_scope)
                        .fetch_all(&mut **tx)
                        .await?;
                        let [client_id] = client_ids.as_slice() else {
                            return Err(sqlx::Error::Protocol(
                                INTEGRATION_CREDENTIAL_BINDING_CONFLICT.to_string(),
                            ));
                        };
                        upsert_oauth_client_secret_tx(
                            &mut **tx,
                            &tenant_id,
                            &organization_scope,
                            client_id,
                            &secret_value,
                            &now,
                        )
                        .await?;
                    }
                    if let Some((
                        integration_id,
                        provider_code,
                        previous_app_id,
                        authorization_status,
                        stored_oauth_client_id,
                    )) = account_credentials
                    {
                        let client_binding = resolve_resource_account_client_binding_tx(
                            &mut **tx,
                            &tenant_id,
                            &organization_scope,
                            &integration_id,
                            &provider_code,
                            &previous_app_id,
                            stored_oauth_client_id.as_deref(),
                        )
                        .await?;
                        let ResourceAccountClientBinding::Bound {
                            client_id: oauth_client_id,
                            backfill,
                        } = client_binding
                        else {
                            return Err(sqlx::Error::Protocol(
                                RESOURCE_ACCOUNT_CLIENT_BINDING_CONFLICT.to_string(),
                            ));
                        };
                        if backfill {
                            sqlx::query(
                                "UPDATE iam_oauth_resource_account SET oauth_client_id = $1 \
                                 WHERE tenant_id = $2 AND organization_id = $4 AND id = $3 \
                                   AND oauth_client_id IS NULL",
                            )
                            .bind(&oauth_client_id)
                            .bind(&tenant_id)
                            .bind(&id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                        }
                        if let Some(new_app_id) = cascade_provider_account_id {
                            sqlx::query(
                                "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
                            )
                            .bind(format!(
                                "iam_oauth_resource_account:{}:{}:{}:{}",
                                tenant_id, organization_scope, provider_code, new_app_id
                            ))
                            .execute(&mut **tx)
                            .await?;
                            let duplicate_account = sqlx::query_scalar::<_, String>(
                                "SELECT id FROM iam_oauth_resource_account \
                                 WHERE tenant_id = $1 AND organization_id = $5 AND provider_code = $2 \
                                   AND provider_account_id = $3 AND id <> $4 \
                                 LIMIT 1 FOR SHARE",
                            )
                            .bind(&tenant_id)
                            .bind(&provider_code)
                            .bind(&new_app_id)
                            .bind(&id)
                            .bind(&organization_scope)
                            .fetch_optional(&mut **tx)
                            .await?;
                            if duplicate_account.is_some() {
                                return Err(sqlx::Error::Protocol(
                                    RESOURCE_ACCOUNT_IDENTITY_CONFLICT.to_string(),
                                ));
                            }
                            let duplicate_client = sqlx::query_scalar::<_, String>(
                                "SELECT id FROM iam_oauth_client \
                                 WHERE tenant_id = $1 AND organization_id = $5 \
                                   AND integration_id = $2 \
                                   AND provider_client_id = $3 AND id <> $4 \
                                 LIMIT 1 FOR SHARE",
                            )
                            .bind(&tenant_id)
                            .bind(&integration_id)
                            .bind(&new_app_id)
                            .bind(&oauth_client_id)
                            .bind(&organization_scope)
                            .fetch_optional(&mut **tx)
                            .await?;
                            if duplicate_client.is_some() {
                                return Err(sqlx::Error::Protocol(
                                    RESOURCE_ACCOUNT_CLIENT_BINDING_CONFLICT.to_string(),
                                ));
                            }
                            sqlx::query(
                                "UPDATE iam_oauth_client SET provider_client_id = $1, updated_at = $2 \
                                 WHERE tenant_id = $3 AND organization_id = $5 AND id = $4",
                            )
                            .bind(&new_app_id)
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(&oauth_client_id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                            // Mirror the rotated AppID onto the mini program
                            // surface so the surface row keeps the account
                            // identity of the login entry.
                            sqlx::query(
                                "UPDATE iam_oauth_surface SET mini_program_app_id = $1, updated_at = $2 \
                                 WHERE tenant_id = $3 AND organization_id = $5 \
                                   AND integration_id = $4 AND surface_kind = 'mini_program'",
                            )
                            .bind(&new_app_id)
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(&integration_id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                        }
                        if let Some(secret_value) = cascade_provider_client_secret {
                            upsert_oauth_client_secret_tx(
                                &mut **tx,
                                &tenant_id,
                                &organization_scope,
                                &oauth_client_id,
                                &secret_value,
                                &now,
                            )
                            .await?;
                        }
                        // A completed developer configuration means the account
                        // is connected; promote a pending authorization once.
                        if cascade_authorize && authorization_status == "pending" {
                            sqlx::query(
                                "UPDATE iam_oauth_resource_account SET authorization_status = 'authorized', updated_at = $1 \
                                 WHERE tenant_id = $2 AND organization_id = $4 AND id = $3",
                            )
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(&id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                        }
                    }
                    // The resource account's integration anchors the surface
                    // rows; resolve it once so both the web domain and the
                    // provider callback land on the right integration.
                    let resource_account_integration_id =
                        if is_resource_account
                            && (cascade_web_domain.is_some()
                                || cascade_domain_callback.is_some()
                                || cascade_account_display_name.is_some()
                                || cascade_account_enabled.is_some()
                                || cascade_account_redirect_uri.is_some())
                        {
                            sqlx::query_scalar::<_, String>(
                                "SELECT integration_id FROM iam_oauth_resource_account \
                                 WHERE tenant_id = $1 AND organization_id = $3 AND id = $2",
                            )
                            .bind(&tenant_id)
                            .bind(&id)
                            .bind(&organization_scope)
                            .fetch_optional(&mut **tx)
                            .await?
                        } else {
                            None
                        };
                    if let Some(integration_id) = resource_account_integration_id.as_deref() {
                        if let Some(display_name) = cascade_account_display_name.as_deref() {
                            sqlx::query(
                                "UPDATE iam_oauth_integration SET display_name = $1, updated_at = $2 \
                                 WHERE tenant_id = $3 AND organization_id = $5 AND id = $4",
                            )
                            .bind(display_name)
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(integration_id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                        }
                        if let Some(enabled) = cascade_account_enabled {
                            sqlx::query(
                                "UPDATE iam_oauth_integration SET enabled = $1, updated_at = $2 \
                                 WHERE tenant_id = $3 AND organization_id = $5 AND id = $4",
                            )
                            .bind(enabled)
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(integration_id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                            sqlx::query(
                                "UPDATE iam_oauth_client SET enabled = $1, updated_at = $2 \
                                 WHERE tenant_id = $3 AND organization_id = $5 AND integration_id = $4",
                            )
                            .bind(enabled)
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(integration_id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                            sqlx::query(
                                "UPDATE iam_oauth_surface SET enabled = $1, updated_at = $2 \
                                 WHERE tenant_id = $3 AND organization_id = $5 AND integration_id = $4",
                            )
                            .bind(enabled)
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(integration_id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                        }
                        if let Some(redirect_uri) = cascade_account_redirect_uri.as_deref() {
                            sqlx::query(
                                "UPDATE iam_oauth_surface SET redirect_uri = $1, updated_at = $2 \
                                 WHERE tenant_id = $3 AND organization_id = $5 \
                                   AND integration_id = $4 AND surface_kind = 'web'",
                            )
                            .bind(redirect_uri)
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(integration_id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                        }
                    }
                    if let Some(plan) = cascade_domain_callback {
                        if let Some(integration_id) = resource_account_integration_id.as_deref() {
                            let (redirect_uri, allowed_hosts) = match plan {
                                DomainCallbackPlan::Set(domains) => (
                                    domains
                                        .first()
                                        .map(|domain| format!("https://{domain}/oauth/callback")),
                                    json!(domains).to_string(),
                                ),
                                DomainCallbackPlan::Clear => (
                                    sdkwork_iam_web_adapter::default_oauth_callback_uri(),
                                    "[]".to_string(),
                                ),
                            };
                            sqlx::query(
                                "UPDATE iam_oauth_surface SET redirect_uri = $1, \
                                        allowed_redirect_hosts_json = $2, updated_at = $3 \
                                 WHERE tenant_id = $4 AND organization_id = $6 \
                                   AND integration_id = $5 AND surface_kind = 'web'",
                            )
                            .bind(redirect_uri)
                            .bind(&allowed_hosts)
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(integration_id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                        }
                    }
                    if let Some(web_domain) = cascade_web_domain {
                        if let Some(integration_id) = resource_account_integration_id.as_deref() {
                            sqlx::query(
                                "UPDATE iam_oauth_surface SET web_domain = $1, updated_at = $2 \
                                 WHERE tenant_id = $3 AND organization_id = $5 \
                                   AND integration_id = $4 AND surface_kind = 'web'",
                            )
                            .bind(&web_domain)
                            .bind(&now)
                            .bind(&tenant_id)
                            .bind(integration_id)
                            .bind(&organization_scope)
                            .execute(&mut **tx)
                            .await?;
                        }
                    }
                    if let Some(callback_url) = cascade_webhook_callback_url {
                        let callback_url_hash =
                            sdkwork_iam_bootstrap::hash_secret_ref(&callback_url);
                        sqlx::query(
                            "UPDATE iam_oauth_webhook_config SET callback_url_hash = $1, updated_at = $2 \
                             WHERE tenant_id = $3 AND id = $4",
                        )
                        .bind(&callback_url_hash)
                        .bind(&now)
                        .bind(&tenant_id)
                        .bind(&id)
                        .execute(&mut **tx)
                        .await?;
                    }
                    if let Some(notify) = cascade_notify_config.as_ref() {
                        let account = sqlx::query(
                            "SELECT integration_id, provider_code, display_name \
                             FROM iam_oauth_resource_account \
                             WHERE tenant_id = $1 AND organization_id = $3 AND id = $2 \
                             LIMIT 1",
                        )
                        .bind(&tenant_id)
                        .bind(&id)
                        .bind(&organization_scope)
                        .fetch_optional(&mut **tx)
                        .await?;
                        if let Some(account) = account {
                            let integration_id: String = account.get(0);
                            let provider_code: String = account.get(1);
                            let display_name: String = account.get(2);
                            upsert_resource_account_notify_webhook_tx(
                                &mut **tx,
                                &tenant_id,
                                &organization_scope,
                                &id,
                                &integration_id,
                                &provider_code,
                                &display_name,
                                notify,
                                &now,
                            )
                            .await?;
                        }
                    }
                }
                Ok(if updated { 1_u64 } else { 0_u64 })
            })
        },
        |rows_affected| *rows_affected > 0,
    )
    .await
    {
        Ok(rows_affected) if rows_affected > 0 => tenant_retrieve(state, ctx, id, spec).await,
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            spec.retrieve_error,
            "resource not found",
        ),
        Err(error) => oauth_mutation_error(spec.retrieve_error, error),
    }
}

/// Base PATCH fields each oauth table actually declares in the baseline DDL.
/// A per-table allowlist keeps `tenant_patch` from writing columns that do
/// not exist on the target table — writing a missing column used to fail the
/// whole UPDATE with "column does not exist" and surface as a masked 500
/// (e.g. `iam_oauth_integration.redirect_uri` or
/// `iam_oauth_operational_resource.enabled`).
fn base_patch_columns(table: &str) -> &'static [(&'static str, &'static [&'static str])] {
    match table {
        "iam_oauth_integration" => &[
            ("display_name", &["displayName", "display_name"]),
            ("status", &["status"]),
            ("enabled", &["enabled"]),
            ("health_status", &["healthStatus", "health_status"]),
        ],
        "iam_oauth_client" => &[
            ("display_name", &["displayName", "display_name"]),
            ("status", &["status"]),
            ("enabled", &["enabled"]),
        ],
        "iam_oauth_surface" => &[
            ("display_name", &["displayName", "display_name"]),
            ("status", &["status"]),
            ("enabled", &["enabled"]),
        ],
        "iam_oauth_flow_config" => &[("status", &["status"]), ("enabled", &["enabled"])],
        "iam_oauth_scope_profile" => &[
            ("display_name", &["displayName", "display_name"]),
            ("status", &["status"]),
        ],
        "iam_oauth_claim_mapping" => &[("status", &["status"])],
        "iam_oauth_policy" => &[
            ("display_name", &["displayName", "display_name"]),
            ("status", &["status"]),
        ],
        "iam_oauth_tenant_binding" => &[("status", &["status"])],
        "iam_oauth_operator_platform" => &[
            ("display_name", &["displayName", "display_name"]),
            ("status", &["status"]),
            ("enabled", &["enabled"]),
            (
                "authorization_status",
                &["authorizationStatus", "authorization_status"],
            ),
        ],
        "iam_oauth_resource_account" => &[
            ("display_name", &["displayName", "display_name"]),
            ("status", &["status"]),
            ("enabled", &["enabled"]),
            (
                "authorization_status",
                &["authorizationStatus", "authorization_status"],
            ),
            (
                "verification_status",
                &["verificationStatus", "verification_status"],
            ),
        ],
        "iam_oauth_resource_authorization" => &[("status", &["status"])],
        "iam_oauth_webhook_config" => &[
            ("display_name", &["displayName", "display_name"]),
            ("status", &["status"]),
            ("enabled", &["enabled"]),
        ],
        "iam_oauth_operational_resource" => &[
            ("display_name", &["displayName", "display_name"]),
            ("status", &["status"]),
        ],
        "iam_oauth_account_link" => &[("status", &["status"])],
        // provider display names live on `provider_display_name` and are
        // handled by `update_provider_catalog` itself.
        "iam_oauth_provider_catalog" => &[("status", &["status"])],
        _ => &[],
    }
}

/// Normalizes one operator-entered domain (`App.Example.COM`, `https://x/y`)
/// into the bare lower-case host used by callbacks and allowlists.
/// What saving the account configuration says about the provider callback.
#[derive(Clone, Debug)]
enum DomainCallbackPlan {
    /// Configured web-authorization domains: the first owns the callback and
    /// every domain becomes an allowed callback host.
    Set(Vec<String>),
    /// The domain list was cleared: revert to the deployment default callback.
    Clear,
}

fn normalize_official_domain(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let host = without_scheme
        .split(['/', '?', '#'])
        .next()?
        .split(':')
        .next()?
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() || host.contains(' ') || host.contains('\\') {
        None
    } else {
        Some(host)
    }
}

fn collect_patch_assignments(body: &Value, table: &str) -> Vec<(String, PatchValue)> {
    let mut assignments = Vec::new();
    for (column, keys) in base_patch_columns(table) {
        if let Some(value) = read_string_field(body, keys) {
            assignments.push((column.to_string(), PatchValue::Text(value)));
        } else if let Some(value) = read_i32_field(body, keys) {
            assignments.push((column.to_string(), PatchValue::Int(value)));
        }
    }
    assignments
}

fn collect_resource_patch_assignments(body: &Value, table: &str) -> Vec<(String, PatchValue)> {
    let mut assignments = collect_patch_assignments(body, table);
    let fields: &[(&str, &[&str])] = match table {
        "iam_oauth_integration" => &[
            ("app_id", &["appId", "app_id"]),
            ("environment", &["environment"]),
            ("deployment_mode", &["deploymentMode", "deployment_mode"]),
        ],
        "iam_oauth_client" => &[
            (
                "provider_client_id",
                &["providerClientId", "provider_client_id"],
            ),
            ("provider_app_id", &["providerAppId", "provider_app_id"]),
            (
                "provider_tenant_id",
                &["providerTenantId", "provider_tenant_id"],
            ),
            (
                "provider_account_id",
                &["providerAccountId", "provider_account_id"],
            ),
        ],
        "iam_oauth_surface" => &[
            ("redirect_uri", &["redirectUri", "redirect_uri"]),
            ("callback_path", &["callbackPath", "callback_path"]),
            ("web_domain", &["webDomain", "web_domain"]),
            (
                "mini_program_app_id",
                &["miniProgramAppId", "mini_program_app_id"],
            ),
            (
                "mini_program_original_id",
                &["miniProgramOriginalId", "mini_program_original_id"],
            ),
            (
                "mini_program_environment",
                &["miniProgramEnvironment", "mini_program_environment"],
            ),
            (
                "mini_program_release_channel",
                &["miniProgramReleaseChannel", "mini_program_release_channel"],
            ),
        ],
        "iam_oauth_resource_account" => &[
            (
                "provider_account_id",
                &["providerAccountId", "provider_account_id"],
            ),
            (
                "provider_account_type",
                &["providerAccountType", "provider_account_type"],
            ),
            (
                "provider_account_original_id",
                &["providerAccountOriginalId", "provider_account_original_id"],
            ),
        ],
        "iam_oauth_webhook_config" => &[
            ("callback_url", &["callbackUrl", "callback_url"]),
            (
                "verification_token_status",
                &["verificationTokenStatus", "verification_token_status"],
            ),
            (
                "encoding_aes_key_status",
                &["encodingAesKeyStatus", "encoding_aes_key_status"],
            ),
        ],
        _ => &[],
    };
    for (column, keys) in fields {
        if let Some(value) = read_string_field(body, keys) {
            assignments.push(((*column).to_owned(), PatchValue::Text(value)));
        }
    }
    // The operator-facing account config (custom domains, domain verification
    // file, and message notification settings) is stored as one JSON document
    // in provider_config_json; unknown fields in `config` stay forward-compatible.
    if table == "iam_oauth_resource_account" {
        if let Some(config) = body.get("config").filter(|value| value.is_object()) {
            assignments.push((
                "provider_config_json".to_owned(),
                PatchValue::Text(config.to_string()),
            ));
        }
        // The scan-login "default official account" flag is an INTEGER column;
        // `setResourceAccountQrLogin` patches it through this allowlist.
        if let Some(value) = read_i32_field(body, &["qrDefaultEnabled", "qr_default_enabled"]) {
            assignments.push(("qr_default_enabled".to_owned(), PatchValue::Int(value)));
        }
        // `read_string_field` skips blank values, so an explicit empty string
        // would never clear a wrong account type or original id; detect the
        // blank keys directly and write the empty value.
        for (column, keys) in [
            (
                "provider_account_type",
                ["providerAccountType", "provider_account_type"].as_slice(),
            ),
            (
                "provider_account_original_id",
                ["providerAccountOriginalId", "provider_account_original_id"].as_slice(),
            ),
        ] {
            let explicitly_blank = keys.iter().any(|key| {
                body.get(*key)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .is_some_and(|value| value.is_empty())
            });
            if explicitly_blank {
                assignments.push((column.to_owned(), PatchValue::Text(String::new())));
            }
        }
    }
    assignments
}

async fn list_provider_catalog(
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
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, owner_tenant_id, provider_code, provider_name, provider_display_name, status, created_at, updated_at, \
                COUNT(*) OVER() AS {LIST_TOTAL_COLUMN} \
         FROM iam_oauth_provider_catalog \
         WHERE (owner_tenant_id = $1 OR owner_tenant_id = '0') \
           AND ($4::text IS NULL OR LOWER(provider_code) LIKE $4 OR LOWER(provider_name) LIKE $4 \
                OR LOWER(provider_display_name) LIKE $4) \
         ORDER BY sort_order, provider_code \
         LIMIT $2 OFFSET $3"
 )   ))
    .bind(&tenant_id)
    .bind(params.page_size)
    .bind(params.offset)
    .bind(&search_pattern)
    .fetch_all(pg)
    .await;

    match rows {
        Ok(rows) => appbase_ok(page_json_from_rows(rows, &params, |row| {
            row_to_json_with_aliases(
                row,
                &[
                    "id",
                    "owner_tenant_id",
                    "provider_code",
                    "provider_name",
                    "provider_display_name",
                    "status",
                    "created_at",
                    "updated_at",
                ],
                &[("providerCatalogId", "id")],
            )
        })),
        Err(error) => internal_handler_error("iam_oauth_provider_catalog_list_failed", error),
    }
}

async fn retrieve_provider_catalog(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(provider_code): Path<String>,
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
        "SELECT id, owner_tenant_id, provider_code, provider_name, provider_display_name, status, created_at, updated_at \
         FROM iam_oauth_provider_catalog \
         WHERE (owner_tenant_id = $1 OR owner_tenant_id = '0') \
           AND (id = $2 OR provider_code = $2) \
         LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(&provider_code)
    .fetch_optional(pg)
    .await;

    match row {
        Ok(Some(row)) => appbase_ok(row_to_json_with_aliases(
            &row,
            &[
                "id",
                "owner_tenant_id",
                "provider_code",
                "provider_name",
                "provider_display_name",
                "status",
                "created_at",
                "updated_at",
            ],
            &[
                ("providerCatalogId", "id"),
                ("providerCode", "provider_code"),
            ],
        )),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_provider_catalog_not_found",
            "provider catalog entry not found",
        ),
        Err(error) => internal_handler_error("iam_oauth_provider_catalog_retrieve_failed", error),
    }
}

async fn create_provider_catalog(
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

    let provider_code = read_string_field(&body, &["providerCode", "provider_code"]);
    let provider_name = read_string_field(&body, &["providerName", "provider_name"]);
    let display_name = read_string_field(&body, &["providerDisplayName", "provider_display_name"])
        .or(provider_name.clone());
    if provider_code.as_deref().unwrap_or("").is_empty()
        || provider_name.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_provider_catalog_invalid",
            "providerCode and providerName are required",
        );
    }

    let id = format!("iamopc-{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    let provider_code = provider_code.expect("validated");
    let provider_name = provider_name.expect("validated");
    let display_name = display_name.unwrap_or_else(|| provider_name.clone());

    let id_insert = id.clone();
    let uuid_insert = Uuid::new_v4().to_string();
    let tenant_id_insert = tenant_id.clone();
    let provider_code_insert = provider_code.clone();
    let provider_name_insert = provider_name.clone();
    let display_name_insert = display_name.clone();
    let result = directory_create_with_audit(
        pg,
        &ctx,
        "iam_oauth_provider_catalog",
        id.clone(),
        json!({ "providerCode": provider_code, "providerName": provider_name }),
        |tx| Box::pin(async move {
            sqlx::query(
                "INSERT INTO iam_oauth_provider_catalog \
                    (id, uuid, owner_tenant_id, provider_code, provider_family, provider_name, provider_display_name, \
                     region_group, protocol_family, status, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, 'oidc', $5, $6, 'global', 'oauth2', 'active', $7, $7)",
            )
            .bind(id_insert)
            .bind(uuid_insert)
            .bind(tenant_id_insert)
            .bind(provider_code_insert)
            .bind(provider_name_insert)
            .bind(display_name_insert)
            .bind(now)
            .execute(&mut **tx)
            .await
            .map(|_| ())
        }),
    )
    .await;

    match result {
        Ok(_) => retrieve_provider_catalog(State(state), ctx, Path(provider_code)).await,
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_oauth_provider_catalog_create_failed",
            &error,
        ),
    }
}

async fn update_provider_catalog(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(provider_catalog_id): Path<String>,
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

    let mut assignments = collect_patch_assignments(&body, "iam_oauth_provider_catalog");
    if let Some(name) = read_string_field(&body, &["providerName", "provider_name"]) {
        assignments.push(("provider_name".to_owned(), PatchValue::Text(name)));
    }
    if let Some(display_name) =
        read_string_field(&body, &["providerDisplayName", "provider_display_name"])
    {
        assignments.push((
            "provider_display_name".to_owned(),
            PatchValue::Text(display_name),
        ));
    }
    assignments.push((
        "updated_at".to_owned(),
        PatchValue::Text(Utc::now().to_rfc3339()),
    ));

    if assignments.len() == 1 {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_provider_catalog_invalid",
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
        set_clause.push_str(&(index + 3).to_string());
    }

    let sql = format!(
        "UPDATE iam_oauth_provider_catalog SET {set_clause} \
         WHERE (owner_tenant_id = $1 OR owner_tenant_id = '0') AND id = $2"
    );
    let tenant_id_update = tenant_id.clone();
    let provider_catalog_id_update = provider_catalog_id.clone();
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam_oauth_provider_catalog.update",
        "iam_oauth_provider_catalog",
        provider_catalog_id.clone(),
        json!({}),
        |tx| {
            Box::pin(async move {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                    .bind(tenant_id_update)
                    .bind(provider_catalog_id_update);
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
        Ok(result) if result > 0 => {
            retrieve_provider_catalog(State(state), ctx, Path(provider_catalog_id)).await
        }
        Ok(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_provider_catalog_not_found",
            "provider catalog entry not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_oauth_provider_catalog_update_failed",
            &error,
        ),
    }
}

macro_rules! oauth_list_handler {
    ($name:ident, $spec:ident) => {
        async fn $name(
            State(state): State<BackendIamState>,
            ctx: WebRequestContext,
            Query(query): Query<HashMap<String, String>>,
        ) -> Response {
            tenant_list(&state, &ctx, &query, &$spec).await
        }
    };
}

macro_rules! oauth_retrieve_handler {
    ($name:ident, $spec:ident, $param:ident) => {
        async fn $name(
            State(state): State<BackendIamState>,
            ctx: WebRequestContext,
            Path($param): Path<String>,
        ) -> Response {
            tenant_retrieve(&state, &ctx, &$param, &$spec).await
        }
    };
}

macro_rules! oauth_patch_handler {
    ($name:ident, $spec:ident, $param:ident) => {
        async fn $name(
            State(state): State<BackendIamState>,
            ctx: WebRequestContext,
            Path($param): Path<String>,
            Json(body): Json<Value>,
        ) -> Response {
            tenant_patch(&state, &ctx, &$param, &body, &$spec).await
        }
    };
}

macro_rules! oauth_delete_handler {
    ($name:ident, $spec:ident, $param:ident, $error:literal) => {
        async fn $name(
            State(state): State<BackendIamState>,
            ctx: WebRequestContext,
            Path($param): Path<String>,
        ) -> Response {
            tenant_delete(&state, &ctx, &$param, $spec.table, $error).await
        }
    };
}

oauth_list_handler!(list_integrations, INTEGRATIONS);
oauth_retrieve_handler!(retrieve_integration, INTEGRATIONS, integration_id);
oauth_patch_handler!(update_integration, INTEGRATIONS, integration_id);
oauth_delete_handler!(
    delete_integration,
    INTEGRATIONS,
    integration_id,
    "iam_oauth_integration_delete_failed"
);

oauth_list_handler!(list_clients, CLIENTS);
oauth_retrieve_handler!(retrieve_client, CLIENTS, oauth_client_id);
oauth_patch_handler!(update_client, CLIENTS, oauth_client_id);
oauth_delete_handler!(
    delete_client,
    CLIENTS,
    oauth_client_id,
    "iam_oauth_client_delete_failed"
);

oauth_list_handler!(list_secrets, SECRETS);
oauth_delete_handler!(
    delete_secret,
    SECRETS,
    secret_id,
    "iam_oauth_secret_delete_failed"
);

oauth_list_handler!(list_surfaces, SURFACES);
oauth_patch_handler!(update_surface, SURFACES, surface_id);
oauth_delete_handler!(
    delete_surface,
    SURFACES,
    surface_id,
    "iam_oauth_surface_delete_failed"
);

oauth_list_handler!(list_flow_configs, FLOW_CONFIGS);
oauth_patch_handler!(update_flow_config, FLOW_CONFIGS, flow_config_id);

oauth_list_handler!(list_scope_profiles, SCOPE_PROFILES);
oauth_patch_handler!(update_scope_profile, SCOPE_PROFILES, scope_profile_id);

oauth_list_handler!(list_claim_mappings, CLAIM_MAPPINGS);
oauth_patch_handler!(update_claim_mapping, CLAIM_MAPPINGS, mapping_id);

oauth_list_handler!(list_oauth_policies, OAUTH_POLICIES);
oauth_patch_handler!(update_oauth_policy, OAUTH_POLICIES, policy_id);

oauth_list_handler!(list_tenant_bindings, TENANT_BINDINGS);
oauth_patch_handler!(update_tenant_binding, TENANT_BINDINGS, binding_id);

oauth_list_handler!(list_operator_platforms, OPERATOR_PLATFORMS);
oauth_patch_handler!(
    update_operator_platform,
    OPERATOR_PLATFORMS,
    operator_platform_id
);

oauth_list_handler!(list_resource_accounts, RESOURCE_ACCOUNTS);
oauth_patch_handler!(
    update_resource_account,
    RESOURCE_ACCOUNTS,
    resource_account_id
);
oauth_delete_handler!(
    delete_resource_account,
    RESOURCE_ACCOUNTS,
    resource_account_id,
    "iam_oauth_resource_account_delete_failed"
);

oauth_list_handler!(list_resource_authorizations, RESOURCE_AUTHORIZATIONS);
oauth_patch_handler!(
    update_resource_authorization,
    RESOURCE_AUTHORIZATIONS,
    authorization_id
);

oauth_list_handler!(list_webhook_configs, WEBHOOK_CONFIGS);
oauth_patch_handler!(update_webhook_config, WEBHOOK_CONFIGS, webhook_config_id);
oauth_delete_handler!(
    delete_webhook_config,
    WEBHOOK_CONFIGS,
    webhook_config_id,
    "iam_oauth_webhook_config_delete_failed"
);

oauth_list_handler!(list_operational_resources, OPERATIONAL_RESOURCES);
oauth_patch_handler!(
    update_operational_resource,
    OPERATIONAL_RESOURCES,
    resource_id
);
oauth_delete_handler!(
    delete_operational_resource,
    OPERATIONAL_RESOURCES,
    resource_id,
    "iam_oauth_operational_resource_delete_failed"
);

oauth_list_handler!(list_account_links, ACCOUNT_LINKS);
oauth_patch_handler!(update_account_link, ACCOUNT_LINKS, account_link_id);

oauth_list_handler!(list_grants, GRANTS);
oauth_delete_handler!(
    delete_grant,
    GRANTS,
    grant_id,
    "iam_oauth_grant_delete_failed"
);

oauth_list_handler!(list_callback_events, CALLBACK_EVENTS);

oauth_list_handler!(list_diagnostic_runs, DIAGNOSTIC_RUNS);
oauth_retrieve_handler!(retrieve_diagnostic_run, DIAGNOSTIC_RUNS, diagnostic_run_id);

async fn create_integration(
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

    let provider_code = read_string_field(&body, &["providerCode", "provider_code"]);
    let provider_catalog_id =
        read_string_field(&body, &["providerCatalogId", "provider_catalog_id"]);
    let integration_code = read_string_field(&body, &["integrationCode", "integration_code"]);
    let display_name = read_string_field(&body, &["displayName", "display_name"]);
    if provider_code.as_deref().unwrap_or("").is_empty()
        || integration_code.as_deref().unwrap_or("").is_empty()
        || display_name.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_integration_invalid",
            "providerCode, integrationCode, and displayName are required",
        );
    }

    let organization_id = match resolved_organization_scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let environment =
        read_string_field(&body, &["environment"]).unwrap_or_else(|| "dev".to_owned());
    let deployment_mode = read_string_field(&body, &["deploymentMode", "deployment_mode"])
        .unwrap_or_else(|| "saas".to_owned());
    let app_id = read_string_field(&body, &["appId", "app_id"]).unwrap_or_else(|| "0".to_owned());
    // A pinned integration is filed under the installation's deploy application
    // anchor: it is the identity the login flows pass back when they look the
    // integration up, and `"0"` keeps meaning "any installation of the tenant".
    if app_id != "0" {
        if let Err(error) =
            sdkwork_iam_web_adapter::validate_enabled_tenant_runtime_app(pg, &tenant_id, &app_id)
                .await
        {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_oauth_integration_app_invalid",
                &error,
            );
        }
    }
    let enabled = read_i32_field(&body, &["enabled"]).unwrap_or(0);
    let provider_client_id = read_string_field(&body, &["providerClientId", "provider_client_id"]);
    let provider_client_secret =
        read_string_field(&body, &["providerClientSecret", "provider_client_secret"]);
    let provider_tenant_id = read_string_field(&body, &["providerTenantId", "provider_tenant_id"]);
    let redirect_uri = read_string_field(&body, &["redirectUri", "redirect_uri"]);
    let surface_kind = read_string_field(&body, &["surfaceKind", "surface_kind"])
        .unwrap_or_else(|| "web".to_owned());
    // Connection details are provisioning data, not a completeness gate: an
    // official account is created first and its AppSecret, web-authorization
    // domains, and callback are completed later from the same drawer. The only
    // combination that cannot be stored is a secret without its client id,
    // because nothing would own it.
    if provider_client_secret.is_some() && provider_client_id.is_none() {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_connection_invalid",
            "providerClientId is required when providerClientSecret is provided",
        );
    }
    // Provider redirects return to the IAM login entry's callback page, so an
    // omitted callback is filed under `<login origin>/oauth/callback` instead
    // of leaving the web surface without one.
    let redirect_uri = redirect_uri.or_else(sdkwork_iam_web_adapter::default_oauth_callback_uri);
    let catalog_row = sqlx::query(
        "SELECT id, region_group, protocol_family FROM iam_oauth_provider_catalog \
         WHERE provider_code = $1 AND status = 'active' \
           AND (owner_tenant_id = $2 OR owner_tenant_id = '0') \
           AND ($3::text IS NULL OR id = $3) \
         ORDER BY CASE WHEN owner_tenant_id = $2 THEN 0 ELSE 1 END LIMIT 1",
    )
    .bind(provider_code.as_ref().expect("validated"))
    .bind(&tenant_id)
    .bind(&provider_catalog_id)
    .fetch_optional(pg)
    .await;
    let (provider_catalog_id, region_group, protocol_family) = match catalog_row {
        Ok(Some(row)) => (
            row.get::<String, _>(0),
            row.get::<String, _>(1),
            row.get::<String, _>(2),
        ),
        Ok(None) => {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_oauth_provider_catalog_not_found",
                "provider catalog entry is unavailable for this tenant",
            );
        }
        Err(error) => {
            return internal_handler_error("iam_oauth_provider_catalog_retrieve_failed", error);
        }
    };
    let id = format!("iamoi-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let provider_code_value = provider_code.as_ref().expect("validated").clone();
    let provider_catalog_id_value = provider_catalog_id;
    let integration_code_value = integration_code.as_ref().expect("validated").clone();
    let display_name_value = display_name.as_ref().expect("validated").clone();
    let oauth_client_id = format!("iamoc-{}", Uuid::new_v4());
    let oauth_secret_id = format!("iamos-{}", Uuid::new_v4());
    let oauth_surface_id = format!("iamosurf-{}", Uuid::new_v4());
    let tenant_id_insert = tenant_id.clone();
    oauth_commit_create(
        &state,
        &ctx,
        pg,
        &id,
        &INTEGRATIONS,
        json!({ "providerCode": provider_code, "integrationCode": integration_code }),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let app_id = app_id.clone();
            let environment = environment.clone();
            let deployment_mode = deployment_mode.clone();
            let region_group = region_group.clone();
            let protocol_family = protocol_family.clone();
            let provider_code_value = provider_code_value.clone();
            let provider_catalog_id_value = provider_catalog_id_value.clone();
            let integration_code_value = integration_code_value.clone();
            let display_name_value = display_name_value.clone();
            let provider_client_id = provider_client_id.clone();
            let provider_client_secret = provider_client_secret.clone();
            let provider_tenant_id = provider_tenant_id.clone();
            let redirect_uri = redirect_uri.clone();
            let surface_kind = surface_kind.clone();
            let oauth_client_id = oauth_client_id.clone();
            let oauth_secret_id = oauth_secret_id.clone();
            let oauth_surface_id = oauth_surface_id.clone();
            let now = now.clone();

            sqlx::query(
                    "INSERT INTO iam_oauth_integration \
                        (id, uuid, tenant_id, organization_id, app_id, environment, deployment_mode, provider_code, \
                         provider_catalog_id, integration_code, display_name, region_group, protocol_family, enabled, health_status, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, 'unknown', 'active', $15, $15)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&app_id)
                .bind(&environment)
                .bind(&deployment_mode)
                .bind(&provider_code_value)
                .bind(&provider_catalog_id_value)
                .bind(&integration_code_value)
                .bind(&display_name_value)
                .bind(&region_group)
                .bind(&protocol_family)
                .bind(enabled)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())?;

            // A provider connection is provisioned incrementally: the client
            // exists as soon as an AppID is known, the secret arrives with (or
            // after) it, and the web surface always exists so the callback can
            // be filled in later.
            if let Some(provider_client_id) = provider_client_id {
                let secret_config_status = if provider_client_secret.is_some() {
                    "configured"
                } else {
                    "missing"
                };
                let client_auth_method = if provider_code_value == "twitter" {
                    "client_secret_basic"
                } else {
                    "client_secret_post"
                };
                let pkce_mode = if provider_code_value == "twitter" {
                    "required"
                } else {
                    "optional"
                };
                sqlx::query(
                    "INSERT INTO iam_oauth_client \
                        (id, uuid, tenant_id, organization_id, integration_id, provider_code, client_code, display_name, \
                         provider_client_id, provider_tenant_id, client_auth_method, pkce_default_mode, \
                         secret_config_status, enabled, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, \
                             $13, $14, 'active', $15, $15)",
                )
                .bind(&oauth_client_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&insert_id)
                .bind(&provider_code_value)
                .bind(format!("{}-client", integration_code_value))
                .bind(format!("{} client", display_name_value))
                .bind(&provider_client_id)
                .bind(provider_tenant_id)
                .bind(client_auth_method)
                .bind(pkce_mode)
                .bind(secret_config_status)
                .bind(enabled)
                .bind(&now)
                .execute(&mut **tx)
                .await?;

                if let Some(provider_client_secret) = provider_client_secret {
                    let secret_ref = sdkwork_iam_bootstrap::encode_signing_secret_ref(
                        provider_client_secret.as_bytes(),
                    );
                    let secret_hash = sdkwork_iam_bootstrap::hash_secret_ref(&secret_ref);
                    sqlx::query(
                        "INSERT INTO iam_oauth_secret \
                            (id, uuid, tenant_id, organization_id, secret_owner_kind, secret_owner_id, oauth_client_id, \
                             secret_kind, secret_ref, secret_hash, active_from, status, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4, 'oauth_client', $5, $5, 'client_secret', $6, $7, $8, \
                                 'active', $8, $8)",
                    )
                    .bind(&oauth_secret_id)
                    .bind(Uuid::new_v4().to_string())
                    .bind(&tenant_id)
                    .bind(&organization_id)
                    .bind(&oauth_client_id)
                    .bind(secret_ref)
                    .bind(secret_hash)
                    .bind(&now)
                    .execute(&mut **tx)
                    .await?;
                }

                sqlx::query(
                    "INSERT INTO iam_oauth_surface \
                        (id, uuid, tenant_id, organization_id, integration_id, oauth_client_id, surface_kind, surface_code, \
                         display_name, redirect_uri, redirect_validation_mode, pkce_mode, client_auth_method, mini_program_app_id, \
                         enabled, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'strict', $11, $12, $13, $14, \
                             'active', $15, $15)",
                )
                .bind(&oauth_surface_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&insert_id)
                .bind(&oauth_client_id)
                .bind(&surface_kind)
                .bind(format!("{}-{}", integration_code_value, surface_kind))
                .bind(format!("{} {}", display_name_value, surface_kind))
                .bind(redirect_uri)
                .bind(pkce_mode)
                .bind(client_auth_method)
                // Mirror the provider app id onto the mini program surface so
                // the surface row carries the account identity for future
                // app-id based lookups (NULL for web surfaces).
                .bind(if surface_kind == "mini_program" {
                    Some(provider_client_id.clone())
                } else {
                    None
                })
                .bind(enabled)
                .bind(&now)
                .execute(&mut **tx)
                .await?;
            }
            Ok(())
            }),
    )
    .await
}

async fn create_client(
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

    let integration_id = read_string_field(&body, &["integrationId", "integration_id"]);
    let provider_code = read_string_field(&body, &["providerCode", "provider_code"]);
    let client_code = read_string_field(&body, &["clientCode", "client_code"]);
    let display_name = read_string_field(&body, &["displayName", "display_name"]);
    let provider_client_id = read_string_field(&body, &["providerClientId", "provider_client_id"]);
    let provider_tenant_id = read_string_field(&body, &["providerTenantId", "provider_tenant_id"]);
    let provider_app_id = read_string_field(&body, &["providerAppId", "provider_app_id"]);
    let provider_account_id =
        read_string_field(&body, &["providerAccountId", "provider_account_id"]);
    let enabled = read_i32_field(&body, &["enabled"]).unwrap_or(0);
    if integration_id.as_deref().unwrap_or("").is_empty()
        || provider_code.as_deref().unwrap_or("").is_empty()
        || client_code.as_deref().unwrap_or("").is_empty()
        || display_name.as_deref().unwrap_or("").is_empty()
        || provider_client_id.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_client_invalid",
            "integrationId, providerCode, clientCode, displayName, and providerClientId are required",
        );
    }

    let organization_id = organization_id_from_context(&ctx).unwrap_or_else(|| "0".to_owned());
    let id = format!("iamoc-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let integration_id_value = integration_id.as_ref().expect("validated").clone();
    let provider_code_value = provider_code.as_ref().expect("validated").clone();
    let client_code_value = client_code.as_ref().expect("validated").clone();
    let display_name_value = display_name.as_ref().expect("validated").clone();
    let provider_client_id_value = provider_client_id.as_ref().expect("validated").clone();
    let provider_tenant_id_value = provider_tenant_id.clone();
    let provider_app_id_value = provider_app_id.clone();
    let provider_account_id_value = provider_account_id.clone();
    let tenant_id_insert = tenant_id.clone();

    oauth_commit_create(
        &state,
        &ctx,
        pg,
        &id,
        &CLIENTS,
        json!({}),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let integration_id_value = integration_id_value.clone();
            let provider_code_value = provider_code_value.clone();
            let client_code_value = client_code_value.clone();
            let display_name_value = display_name_value.clone();
            let provider_client_id_value = provider_client_id_value.clone();
            let provider_tenant_id_value = provider_tenant_id_value.clone();
            let provider_app_id_value = provider_app_id_value.clone();
            let provider_account_id_value = provider_account_id_value.clone();
            let now = now.clone();

            sqlx::query(
                "INSERT INTO iam_oauth_client \
                    (id, uuid, tenant_id, organization_id, integration_id, provider_code, client_code, display_name, \
                     provider_client_id, provider_app_id, provider_tenant_id, provider_account_id, client_auth_method, \
                     pkce_default_mode, secret_config_status, enabled, status, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 'client_secret_post', \
                         'required', 'missing', $13, 'active', $14, $14)",
            )
            .bind(&insert_id)
            .bind(Uuid::new_v4().to_string())
            .bind(&tenant_id)
            .bind(&organization_id)
            .bind(&integration_id_value)
            .bind(&provider_code_value)
            .bind(&client_code_value)
            .bind(&display_name_value)
            .bind(&provider_client_id_value)
            .bind(&provider_app_id_value)
            .bind(&provider_tenant_id_value)
            .bind(&provider_account_id_value)
            .bind(enabled)
            .bind(&now)
            .execute(&mut **tx)
            .await
            .map(|_| ())
            }),
    )
    .await
}

async fn create_secret(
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

    let secret_owner_kind = read_string_field(&body, &["secretOwnerKind", "secret_owner_kind"]);
    let secret_owner_id = read_string_field(&body, &["secretOwnerId", "secret_owner_id"]);
    let secret_kind = read_string_field(&body, &["secretKind", "secret_kind"]);
    let secret_value = read_string_field(&body, &["secretValue", "secret_value"]);
    let secret_ref = read_string_field(&body, &["secretRef", "secret_ref"]).or_else(|| {
        secret_value
            .as_deref()
            .map(|value| sdkwork_iam_bootstrap::encode_signing_secret_ref(value.as_bytes()))
    });
    if secret_owner_kind.as_deref().unwrap_or("").is_empty()
        || secret_owner_id.as_deref().unwrap_or("").is_empty()
        || secret_kind.as_deref().unwrap_or("").is_empty()
        || secret_ref.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_secret_invalid",
            "secretOwnerKind, secretOwnerId, secretKind, and secretValue or secretRef are required",
        );
    }

    let organization_id = organization_id_from_context(&ctx).unwrap_or_else(|| "0".to_owned());
    let id = format!("iamos-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let secret_ref = secret_ref.expect("validated");
    let secret_hash = sdkwork_iam_bootstrap::hash_secret_ref(&secret_ref);
    let secret_owner_kind_value = secret_owner_kind.as_ref().expect("validated").clone();
    let secret_owner_id_value = secret_owner_id.as_ref().expect("validated").clone();
    let oauth_client_id_value = if secret_owner_kind_value == "oauth_client" {
        Some(secret_owner_id_value.clone())
    } else {
        None
    };
    let secret_kind_value = secret_kind.as_ref().expect("validated").clone();
    let secret_ref_value = secret_ref.clone();
    let tenant_id_insert = tenant_id.clone();

    match directory_create_with_audit(
        pg,
        &ctx,
        SECRETS.table,
        id.clone(),
        json!({}),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let secret_owner_kind_value = secret_owner_kind_value.clone();
            let secret_owner_id_value = secret_owner_id_value.clone();
            let oauth_client_id_value = oauth_client_id_value.clone();
            let secret_kind_value = secret_kind_value.clone();
            let secret_ref_value = secret_ref_value.clone();
            let secret_hash = secret_hash.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_oauth_secret \
                        (id, uuid, tenant_id, organization_id, secret_owner_kind, secret_owner_id, oauth_client_id, \
                         secret_kind, secret_ref, secret_hash, active_from, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'active', $11, $11)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&secret_owner_kind_value)
                .bind(&secret_owner_id_value)
                .bind(&oauth_client_id_value)
                .bind(&secret_kind_value)
                .bind(&secret_ref_value)
                .bind(&secret_hash)
                .bind(&now)
                .execute(&mut **tx)
                .await?;
                if let Some(oauth_client_id) = oauth_client_id_value {
                    sqlx::query(
                        "UPDATE iam_oauth_client SET secret_config_status = 'configured', updated_at = $1 \
                         WHERE tenant_id = $2 AND id = $3",
                    )
                    .bind(&now)
                    .bind(&tenant_id)
                    .bind(oauth_client_id)
                    .execute(&mut **tx)
                    .await?;
                }
                Ok(())
            }),
    )
    .await
    {
        Ok(_) => match sqlx::query(
            "SELECT id, tenant_id, secret_owner_kind, secret_owner_id, secret_kind, status, active_from, active_until, created_at, updated_at \
             FROM iam_oauth_secret WHERE tenant_id = $1 AND id = $2",
        )
        .bind(&tenant_id)
        .bind(&id)
        .fetch_one(pg)
        .await
        {
            Ok(row) => appbase_ok(row_to_json_with_aliases(
                &row,
                SECRETS.columns,
                SECRETS.id_aliases,
            )),
            Err(error) => internal_handler_error("iam_oauth_secret_create_failed", error),
        },
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_oauth_secret_create_failed",
            &error,
        ),
    }
}

async fn create_diagnostic_run(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    insert_diagnostic_run(&state, &ctx, &body, "manual").await
}

async fn create_pre_authorization(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(operator_platform_id): Path<String>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let callback_url = match sqlx::query(
        "SELECT authorization_callback_url FROM iam_oauth_operator_platform \
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&operator_platform_id)
    .fetch_optional(pg)
    .await
    {
        Ok(Some(row)) => row.get::<Option<String>, _>(0),
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_oauth_operator_platform_not_found",
                "operator platform not found",
            );
        }
        Err(error) => {
            return internal_handler_error("iam_oauth_pre_authorization_failed", error.to_string());
        }
    };
    let Some(callback_url) = callback_url
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    else {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_operator_platform_callback_missing",
            "configure the operator platform authorization callback URL before creating an authorization entry",
        );
    };
    let token_transport = match ReqwestWechatComponentTransport::new() {
        Ok(transport) => transport,
        Err(error) => {
            return internal_handler_error("iam_oauth_pre_authorization_failed", error.to_string());
        }
    };
    let api_transport = match ReqwestWechatComponentTransport::new() {
        Ok(transport) => transport,
        Err(error) => {
            return internal_handler_error("iam_oauth_pre_authorization_failed", error.to_string());
        }
    };
    let tokens = WechatComponentTokenService::new(
        PgComponentTokenCache::new((*pg).clone()),
        WechatComponentApi::new(token_transport),
    );
    let api = WechatComponentApi::new(api_transport);
    let reader = PgComponentPlatformConfigReader::new((*pg).clone());
    let entry = match begin_authorization(
        &reader,
        &tokens,
        &api,
        &AuthorizationEntryRequest {
            platform_id: &operator_platform_id,
            redirect_uri: &callback_url,
            surface: WechatComponentAuthorizationSurface::PcScan,
            scope: WechatComponentAuthorizationScope::Both,
            now: now_epoch_seconds(),
        },
    )
    .await
    {
        Ok(entry) => entry,
        Err(error) => return pre_authorization_error(error),
    };
    let mut response = appbase_ok(json!({
        "item": {
            "url": entry.url,
            "expiresIn": entry.pre_auth_code_expires_in,
        }
    }));
    *response.status_mut() = StatusCode::CREATED;
    response
}

async fn create_operator_platform_component_credentials(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(operator_platform_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let Some(component_app_id) = read_string_field(&body, &["componentAppId", "component_appid"])
    else {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_operator_platform_component_invalid",
            "componentAppId is required",
        );
    };
    let Some(component_app_secret) =
        read_string_field(&body, &["componentAppSecret", "component_app_secret"])
    else {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_operator_platform_component_invalid",
            "componentAppSecret is required",
        );
    };
    let Some(encoding_aes_key) = read_string_field(&body, &["encodingAesKey", "encoding_aes_key"])
    else {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_operator_platform_component_invalid",
            "encodingAesKey is required",
        );
    };
    let Some(authorization_callback_url) = read_string_field(
        &body,
        &["authorizationCallbackUrl", "authorization_callback_url"],
    ) else {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_operator_platform_component_invalid",
            "authorizationCallbackUrl is required",
        );
    };
    if !matches!(encoding_aes_key.chars().count(), 43 | 44) {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_operator_platform_component_invalid",
            "encodingAesKey must be 43 base64 characters",
        );
    }
    if !authorization_callback_url.starts_with("https://")
        && !authorization_callback_url.starts_with("http://")
    {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_operator_platform_component_invalid",
            "authorizationCallbackUrl must be an absolute http(s) url",
        );
    }
    let event_callback_url = read_string_field(&body, &["eventCallbackUrl", "event_callback_url"]);
    let message_callback_url =
        read_string_field(&body, &["messageCallbackUrl", "message_callback_url"]);
    let callback_token = read_string_field(&body, &["callbackToken", "callback_token"]);
    let now = Utc::now().to_rfc3339();
    let generated_callback_public_id = format!("wxc{}", Uuid::new_v4().simple());
    let mut transaction = match pg.begin().await {
        Ok(transaction) => transaction,
        Err(error) => {
            return internal_handler_error(
                "iam_oauth_operator_platform_component_failed",
                error.to_string(),
            );
        }
    };
    let updated = match sqlx::query_scalar::<_, String>(
        "UPDATE iam_oauth_operator_platform SET \
            component_appid = $3, \
            platform_type = 'platform', \
            authorization_callback_url = $4, \
            event_callback_url = COALESCE($5, event_callback_url), \
            message_callback_url = COALESCE($6, message_callback_url), \
            callback_public_id = COALESCE(callback_public_id, $8), \
            updated_at = $7, \
            version = version + 1 \
         WHERE tenant_id = $1 AND id = $2 \
         RETURNING callback_public_id",
    )
    .bind(&tenant_id)
    .bind(&operator_platform_id)
    .bind(&component_app_id)
    .bind(&authorization_callback_url)
    .bind(&event_callback_url)
    .bind(&message_callback_url)
    .bind(&now)
    .bind(&generated_callback_public_id)
    .fetch_optional(&mut *transaction)
    .await
    {
        Ok(updated) => updated,
        Err(error) => {
            return internal_handler_error(
                "iam_oauth_operator_platform_component_failed",
                error.to_string(),
            );
        }
    };
    let Some(callback_public_id) = updated else {
        let _ = transaction.rollback().await;
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_operator_platform_not_found",
            "operator platform not found",
        );
    };
    let mut secrets: Vec<(&str, &str)> = vec![
        ("component_app_secret", component_app_secret.as_str()),
        ("encoding_aes_key", encoding_aes_key.as_str()),
    ];
    if let Some(callback_token) = callback_token.as_deref() {
        secrets.push(("component_callback_token", callback_token));
    }
    for (secret_kind, secret_value) in secrets {
        if let Err(error) = upsert_operator_platform_secret_tx(
            &mut transaction,
            &tenant_id,
            &operator_platform_id,
            secret_kind,
            secret_value,
            &now,
        )
        .await
        {
            return internal_handler_error(
                "iam_oauth_operator_platform_component_failed",
                error.to_string(),
            );
        }
    }
    if let Err(error) = transaction.commit().await {
        return internal_handler_error(
            "iam_oauth_operator_platform_component_failed",
            error.to_string(),
        );
    }
    let mut configured_secret_kinds = vec!["component_app_secret", "encoding_aes_key"];
    if callback_token.is_some() {
        configured_secret_kinds.push("component_callback_token");
    }
    let mut response = appbase_ok(json!({
        "item": {
            "operatorPlatformId": operator_platform_id,
            "componentAppId": component_app_id,
            "callbackPublicId": callback_public_id,
            "configuredSecretKinds": configured_secret_kinds,
        }
    }));
    *response.status_mut() = StatusCode::CREATED;
    response
}

async fn upsert_operator_platform_secret_tx(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: &str,
    platform_id: &str,
    secret_kind: &str,
    secret_value: &str,
    now: &str,
) -> Result<(), sqlx::Error> {
    let secret_ref = sdkwork_iam_bootstrap::encode_signing_secret_ref(secret_value.as_bytes());
    let secret_hash = sdkwork_iam_bootstrap::hash_secret_ref(&secret_ref);
    let active_secret_id = sqlx::query_scalar::<_, String>(
        "SELECT id FROM iam_oauth_secret \
         WHERE operator_platform_id = $1 AND secret_kind = $2 AND status = 'active' \
         ORDER BY active_from DESC, updated_at DESC, id DESC \
         LIMIT 1 FOR UPDATE",
    )
    .bind(platform_id)
    .bind(secret_kind)
    .fetch_optional(&mut **transaction)
    .await?;
    match active_secret_id {
        Some(secret_id) => {
            sqlx::query(
                "UPDATE iam_oauth_secret SET secret_ref = $1, secret_hash = $2, \
                        version = version + 1, updated_at = $3 \
                 WHERE tenant_id = $4 AND id = $5",
            )
            .bind(&secret_ref)
            .bind(&secret_hash)
            .bind(now)
            .bind(tenant_id)
            .bind(&secret_id)
            .execute(&mut **transaction)
            .await?;
        }
        None => {
            sqlx::query(
                "INSERT INTO iam_oauth_secret \
                    (id, uuid, tenant_id, secret_owner_kind, secret_owner_id, \
                     operator_platform_id, secret_kind, secret_ref, secret_hash, \
                     active_from, status, created_at, updated_at) \
                 VALUES ($1, $2, $3, 'operator_platform', $4, $4, $5, $6, $7, $8, 'active', $8, $8)",
            )
            .bind(format!("iamos-{}", Uuid::new_v4()))
            .bind(Uuid::new_v4().to_string())
            .bind(tenant_id)
            .bind(platform_id)
            .bind(secret_kind)
            .bind(&secret_ref)
            .bind(&secret_hash)
            .bind(now)
            .execute(&mut **transaction)
            .await?;
        }
    }
    Ok(())
}

type BackendWechatCapabilityService = WechatAuthorizerCapabilityService<
    PgAuthorizerTokenService<ReqwestWechatComponentTransport>,
    ReqwestWechatComponentTransport,
>;

async fn create_resource_authorization_capability_invocation(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(authorization_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let active: bool = match sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM iam_oauth_resource_authorization \
         WHERE tenant_id = $1 AND id = $2 AND status = 'active')",
    )
    .bind(&tenant_id)
    .bind(&authorization_id)
    .fetch_one(pg)
    .await
    {
        Ok(active) => active,
        Err(error) => {
            return internal_handler_error("iam_oauth_channel_capability_failed", error.to_string());
        }
    };
    if !active {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_authorization_not_active",
            "resource authorization is not active",
        );
    }
    let Some(capability) = read_string_field(&body, &["capability"]) else {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_channel_capability_invalid",
            "capability is required",
        );
    };
    if !is_supported_capability(&capability) {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_channel_capability_invalid",
            &format!("capability {capability} is not supported"),
        );
    }
    let payload = body.get("payload").cloned().unwrap_or_else(|| json!({}));
    let token_transport = match ReqwestWechatComponentTransport::new() {
        Ok(transport) => transport,
        Err(error) => {
            return internal_handler_error("iam_oauth_channel_capability_failed", error.to_string());
        }
    };
    let authorizer_transport = match ReqwestWechatComponentTransport::new() {
        Ok(transport) => transport,
        Err(error) => {
            return internal_handler_error("iam_oauth_channel_capability_failed", error.to_string());
        }
    };
    let capability_transport = match ReqwestWechatComponentTransport::new() {
        Ok(transport) => transport,
        Err(error) => {
            return internal_handler_error("iam_oauth_channel_capability_failed", error.to_string());
        }
    };
    let tokens = WechatComponentTokenService::new(
        PgComponentTokenCache::new((*pg).clone()),
        WechatComponentApi::new(token_transport),
    );
    let authorizer_tokens = PgAuthorizerTokenService::new(
        (*pg).clone(),
        tokens,
        WechatComponentApi::new(authorizer_transport),
    );
    let service = WechatAuthorizerCapabilityService::new(
        authorizer_tokens,
        WechatComponentApi::new(capability_transport),
    );
    match invoke_authorizer_capability(
        &service,
        &authorization_id,
        &capability,
        &payload,
        now_epoch_seconds(),
    )
    .await
    {
        Ok(result) => {
            audit_capability_invocation(
                pg,
                &ctx,
                &tenant_id,
                &authorization_id,
                &capability,
                json!({ "status": "SUCCEEDED", "result": &result }),
            )
            .await;
            appbase_ok(json!({
                "item": {
                    "capability": capability,
                    "result": result,
                }
            }))
        }
        Err(error) => {
            audit_capability_invocation(
                pg,
                &ctx,
                &tenant_id,
                &authorization_id,
                &capability,
                json!({ "status": "FAILED", "error": error.to_string() }),
            )
            .await;
            capability_error_response(error)
        }
    }
}

/// Records one paid-channel capability invocation for operations and billing
/// reconciliation. A failed audit write must not fail the provider call that
/// already happened, so it is logged and swallowed.
async fn audit_capability_invocation(
    pg: &sqlx::PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
    authorization_id: &str,
    capability: &str,
    detail: Value,
) {
    if let Err(error) = record_audit_event(
        pg,
        tenant_id,
        None,
        None,
        "wechat_channel_capability.invoke",
        "iam_oauth_resource_authorization",
        Some(authorization_id),
        Some(ctx.request_id.0.as_str()),
        "prod",
        detail,
    )
    .await
    {
        tracing::warn!(error = %error, capability, "wechat capability audit failed");
    }
}

async fn invoke_authorizer_capability(
    service: &BackendWechatCapabilityService,
    authorization_id: &str,
    capability: &str,
    payload: &Value,
    now: i64,
) -> Result<Value, WechatCapabilityError> {
    match capability {
        CAPABILITY_OA_MENU_PUBLISH => {
            let menu = payload
                .get("menu")
                .cloned()
                .ok_or_else(|| invalid_capability_payload("menu is required"))?;
            service
                .publish_official_account_menu(authorization_id, menu, now)
                .await?;
            Ok(json!({ "published": true }))
        }
        CAPABILITY_OA_MENU_RETRIEVE => service.official_account_menu(authorization_id, now).await,
        CAPABILITY_MP_CODE_COMMIT => {
            let template_id = capability_string(payload, &["templateId", "template_id"])
                .ok_or_else(|| invalid_capability_payload("templateId is required"))?;
            let user_version = capability_string(payload, &["userVersion", "providerVersion"])
                .ok_or_else(|| invalid_capability_payload("userVersion is required"))?;
            let user_desc = capability_string(payload, &["userDesc", "description"])
                .unwrap_or_else(|| user_version.clone());
            let ext_json = capability_string(payload, &["extJson"]);
            service
                .commit_mini_program_code(
                    authorization_id,
                    &template_id,
                    ext_json.as_deref(),
                    &user_version,
                    &user_desc,
                    now,
                )
                .await?;
            Ok(json!({
                "committed": true,
                "commitId": format!("{template_id}:{user_version}"),
            }))
        }
        CAPABILITY_MP_AUDIT_SUBMIT => {
            let items: Vec<Value> = payload
                .get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let feedback = capability_string(payload, &["feedback"]);
            let audit_id = service
                .submit_mini_program_audit(authorization_id, items, feedback.as_deref(), now)
                .await?;
            Ok(json!({ "auditId": audit_id }))
        }
        CAPABILITY_MP_AUDIT_STATUS => {
            let audit_id = capability_string(payload, &["auditId", "audit_id"])
                .ok_or_else(|| invalid_capability_payload("auditId is required"))?;
            let status = service
                .mini_program_audit_status(authorization_id, &audit_id, now)
                .await?;
            Ok(json!({ "status": status }))
        }
        CAPABILITY_MP_RELEASE => {
            service
                .release_mini_program_code(authorization_id, now)
                .await?;
            Ok(json!({ "released": true }))
        }
        CAPABILITY_MP_ROLLBACK => {
            let app_version = capability_string(payload, &["appVersion", "app_version"]);
            let result = service
                .revert_mini_program_code(authorization_id, app_version.as_deref(), now)
                .await?;
            Ok(json!({ "result": result }))
        }
        CAPABILITY_MP_GRAY_RELEASE => {
            let percentage = payload
                .get("grayPercentage")
                .and_then(Value::as_u64)
                .unwrap_or(100);
            let percentage = u16::try_from(percentage)
                .map_err(|_| invalid_capability_payload("grayPercentage is out of range"))?;
            let debuger_first = payload
                .get("supportDebugerFirst")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let experiencer_first = payload
                .get("supportExperiencerFirst")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            service
                .gray_release_mini_program_code(
                    authorization_id,
                    percentage,
                    debuger_first,
                    experiencer_first,
                    now,
                )
                .await?;
            Ok(json!({ "grayPercentage": percentage }))
        }
        CAPABILITY_MP_DOMAINS_MODIFY => {
            let action = capability_string(payload, &["action"])
                .ok_or_else(|| invalid_capability_payload("action is required"))?;
            let domains: Vec<String> = payload
                .get("requestDomains")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            service
                .modify_request_domains(authorization_id, &action, &domains, now)
                .await?;
            Ok(json!({ "modified": domains.len() }))
        }
        CAPABILITY_MP_PRIVACY_SET => {
            let privacy = payload
                .get("privacy")
                .cloned()
                .ok_or_else(|| invalid_capability_payload("privacy is required"))?;
            service
                .set_mini_program_privacy(authorization_id, privacy, now)
                .await?;
            Ok(json!({ "updated": true }))
        }
        other => Err(invalid_capability_payload(&format!(
            "capability {other} is not supported"
        ))),
    }
}

fn capability_string(payload: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        payload
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

fn invalid_capability_payload(detail: &str) -> WechatCapabilityError {
    WechatCapabilityError::InvalidRequest(detail.to_string())
}

fn capability_error_response(error: WechatCapabilityError) -> Response {
    match error {
        WechatCapabilityError::InvalidRequest(detail) => appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_channel_capability_invalid",
            &detail,
        ),
        WechatCapabilityError::Token(WechatComponentAuthorizerError::NotFound(_)) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_authorization_not_found",
            "resource authorization not found",
        ),
        WechatCapabilityError::Token(WechatComponentAuthorizerError::NotActive {
            status, ..
        }) => appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_resource_authorization_inactive",
            &format!("resource authorization is {status}"),
        ),
        WechatCapabilityError::Token(error) => appbase_error(
            StatusCode::BAD_GATEWAY,
            "iam_oauth_provider_unavailable",
            &error.to_string(),
        ),
        WechatCapabilityError::Api(error) => appbase_error(
            StatusCode::BAD_GATEWAY,
            "iam_oauth_provider_unavailable",
            &error.to_string(),
        ),
    }
}

async fn create_operator_platform_connectivity_check(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(operator_platform_id): Path<String>,
) -> Response {
    let pg = match postgres_pool_or_error(&state) {
        Ok(pg) => pg,
        Err(response) => return response,
    };
    let tenant_id = match tenant_id_from_context(&ctx) {
        Ok(tenant_id) => tenant_id,
        Err(response) => return response,
    };
    let row = match sqlx::query(
        "SELECT component_appid, platform_type, callback_public_id, ticket_status, \
                ticket_expires_at, authorization_callback_url \
         FROM iam_oauth_operator_platform WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&operator_platform_id)
    .fetch_optional(pg)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_oauth_operator_platform_not_found",
                "operator platform not found",
            );
        }
        Err(error) => {
            return internal_handler_error("iam_oauth_connectivity_check_failed", error.to_string());
        }
    };
    let component_app_id: Option<String> = row.try_get("component_appid").ok().flatten();
    let platform_type: String = row.try_get("platform_type").unwrap_or_default();
    let callback_public_id: Option<String> = row.try_get("callback_public_id").ok().flatten();
    let ticket_status: String = row.try_get("ticket_status").unwrap_or_default();
    let ticket_expires_at: Option<String> = row.try_get("ticket_expires_at").ok().flatten();
    let authorization_callback_url: Option<String> =
        row.try_get("authorization_callback_url").ok().flatten();
    let Some(component_app_id) = component_app_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    else {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_operator_platform_component_missing",
            "configure the component AppID before running a connectivity check",
        );
    };
    if platform_type == "customized" {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_operator_platform_not_authorizable",
            "a customized-type operator platform cannot acquire a component token",
        );
    }
    let secret_kinds: Vec<String> = match sqlx::query_scalar(
        "SELECT secret_kind FROM iam_oauth_secret \
         WHERE operator_platform_id = $1 AND tenant_id = $3 AND status = 'active' \
           AND secret_kind = ANY($2)",
    )
    .bind(&operator_platform_id)
    .bind(
        [
            "component_app_secret",
            "component_verify_ticket",
            "encoding_aes_key",
            "component_callback_token",
        ]
        .as_slice(),
    )
    .bind(&tenant_id)
    .fetch_all(pg)
    .await
    {
        Ok(kinds) => kinds,
        Err(error) => {
            return internal_handler_error("iam_oauth_connectivity_check_failed", error.to_string());
        }
    };
    let reader = PgComponentPlatformConfigReader::new((*pg).clone());
    let config = match reader.load(&operator_platform_id).await {
        Ok(Some(config)) => config,
        Ok(None) => {
            return appbase_error(
                StatusCode::NOT_FOUND,
                "iam_oauth_operator_platform_not_found",
                "operator platform not found",
            );
        }
        Err(error) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_operator_platform_secret_missing",
                &error.to_string(),
            );
        }
    };
    let token_transport = match ReqwestWechatComponentTransport::new() {
        Ok(transport) => transport,
        Err(error) => {
            return internal_handler_error("iam_oauth_connectivity_check_failed", error.to_string());
        }
    };
    let tokens = WechatComponentTokenService::new(
        PgComponentTokenCache::new((*pg).clone()),
        WechatComponentApi::new(token_transport),
    );
    match tokens
        .resolve_single_flight(
            &config.component_app_id,
            &config.component_app_secret,
            &config.component_verify_ticket,
            now_epoch_seconds(),
        )
        .await
    {
        Ok(token) => appbase_ok(json!({
            "item": {
                "operatorPlatformId": operator_platform_id,
                "componentAppId": component_app_id,
                "callbackPublicId": callback_public_id,
                "authorizationCallbackUrl": authorization_callback_url,
                "ticketStatus": ticket_status,
                "ticketExpiresAt": ticket_expires_at,
                "configuredSecretKinds": secret_kinds,
                "componentTokenAcquired": true,
                "componentTokenExpiresIn": token.expires_in,
            }
        })),
        Err(error) => appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_operator_platform_token_unavailable",
            &error.to_string(),
        ),
    }
}

fn pre_authorization_error(error: WechatComponentAuthorizationError) -> Response {
    match error {
        WechatComponentAuthorizationError::PlatformNotFound(_) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_operator_platform_not_found",
            "operator platform not found",
        ),
        WechatComponentAuthorizationError::CustomizedPlatform(_) => appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_operator_platform_not_authorizable",
            "a customized-type operator platform cannot authorize accounts",
        ),
        WechatComponentAuthorizationError::MissingSecret(kind) => appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_operator_platform_secret_missing",
            &format!("operator platform is missing the {kind} secret"),
        ),
        WechatComponentAuthorizationError::InvalidRedirect(detail) => appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_operator_platform_callback_invalid",
            &detail,
        ),
        WechatComponentAuthorizationError::Api(provider) => appbase_error(
            StatusCode::BAD_GATEWAY,
            "iam_oauth_provider_unavailable",
            &provider.to_string(),
        ),
        WechatComponentAuthorizationError::Token(token) => appbase_error(
            StatusCode::BAD_GATEWAY,
            "iam_oauth_provider_unavailable",
            &token.to_string(),
        ),
        WechatComponentAuthorizationError::Store(detail) => {
            internal_handler_error("iam_oauth_pre_authorization_failed", detail)
        }
    }
}

async fn create_resource_account_verification(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_account_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let mut payload = body;
    if let Value::Object(ref mut map) = payload {
        map.insert("resourceAccountId".to_owned(), json!(resource_account_id));
    }
    insert_diagnostic_run(&state, &ctx, &payload, "resource_account_verification").await
}

async fn create_mini_program_login_check(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_account_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let mut payload = body;
    if let Value::Object(ref mut map) = payload {
        map.insert("resourceAccountId".to_owned(), json!(resource_account_id));
    }
    insert_diagnostic_run(&state, &ctx, &payload, "mini_program_login_check").await
}

async fn create_authorization_refresh(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_account_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let mut payload = body;
    if let Value::Object(ref mut map) = payload {
        map.insert("resourceAccountId".to_owned(), json!(resource_account_id));
    }
    insert_diagnostic_run(&state, &ctx, &payload, "authorization_refresh").await
}

/// A generated WeChat permanent follow QR of one official account.
struct FollowQrCode {
    account_name: String,
    image_url: String,
    scene: String,
    ticket: String,
}

/// Generates the WeChat permanent parameterized follow QR
/// (`QR_LIMIT_STR_SCENE`) of one official account. The scene is pinned to
/// `follow:{accountId}` so the QR stays stable for long-term distribution;
/// scanning it subscribes the user to the account and the `subscribe` event
/// carries the scene back through the message webhook.
async fn create_follow_qr_for_resource_account(
    pg: &PgPool,
    ctx: &WebRequestContext,
    tenant_id: &str,
    resource_account_id: &str,
) -> Result<FollowQrCode, Response> {
    let row = match sqlx::query(
        "SELECT ra.integration_id, ra.provider_code, ra.resource_account_kind, \
                ra.provider_account_id, ra.oauth_client_id, ra.display_name \
         FROM iam_oauth_resource_account ra \
         WHERE ra.tenant_id = $1 AND ra.id = $2",
    )
    .bind(tenant_id)
    .bind(resource_account_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => {
            return Err(internal_handler_error(
                "iam_oauth_follow_qr_code_failed",
                error,
            ));
        }
    };
    let Some(row) = row else {
        return Err(appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "resource account not found",
        ));
    };
    let integration_id: String = row.get(0);
    let provider_code: String = row.get(1);
    let resource_account_kind: String = row.get(2);
    if provider_code != "wechat" || resource_account_kind != "official_account" {
        return Err(appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_follow_qr_code_unavailable",
            "follow QR codes are only available for WeChat official accounts",
        ));
    }
    let provider_account_id: Option<String> = row.get(3);
    let oauth_client_id: Option<String> = row.get(4);
    let display_name: String = row.get(5);
    let Some(app_id) = provider_account_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Err(appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_follow_qr_code_unavailable",
            "official account credentials are not configured; fill in AppID and AppSecret first",
        ));
    };

    // Generating a follow QR only needs valid provider credentials; the
    // account's enabled switch and lifecycle status are deliberately not
    // checked here — the credentials are loaded even for a disabled or
    // non-active account, and the WeChat API validates their authenticity.
    let exchange = match load_resource_account_exchange_context(
        pg,
        ctx,
        tenant_id,
        resource_account_id,
        &integration_id,
        &provider_code,
        app_id,
        oauth_client_id.as_deref(),
    )
    .await
    {
        Ok(Some(exchange)) => exchange,
        Ok(None) => {
            return Err(appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_follow_qr_code_unavailable",
                "official account credentials are not configured; fill in AppID and AppSecret first",
            ));
        }
        Err(_) => {
            return Err(resource_account_binding_error(
                "iam_oauth_follow_qr_code_unavailable",
            ));
        }
    };

    // One stable scene per account keeps the permanent QR constant and under
    // WeChat's 64-character `scene_str` limit.
    let scene = format!("follow:{resource_account_id}");
    let qr = match sdkwork_iam_web_adapter::create_wechat_mp_permanent_qr_code(
        pg,
        app_id,
        &exchange.client_secret,
        &scene,
    )
    .await
    {
        Ok(value) => value,
        Err(error) => {
            return Err(internal_handler_error(
                "iam_oauth_follow_qr_code_failed",
                error,
            ));
        }
    };
    Ok(FollowQrCode {
        account_name: display_name,
        image_url: qr.image_url,
        scene: qr.scene,
        ticket: qr.ticket,
    })
}

async fn create_resource_account_follow_qr_code(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_account_id): Path<String>,
    Json(_body): Json<Value>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    match create_follow_qr_for_resource_account(pg, &ctx, &tenant_id, &resource_account_id).await {
        Ok(qr) => appbase_ok(json!({
            "expireSeconds": 0,
            "permanent": true,
            "qrCode": qr.image_url,
            "qrContent": qr.image_url,
            "qrMode": "official_account",
            "scene": qr.scene,
            "ticket": qr.ticket,
        })),
        Err(response) => response,
    }
}

// ── Login-success follow QR ───────────────────────────────────────

/// Reads the tenant's login-success follow QR configuration.
///
/// The hosted desktop login-success page renders exactly this QR: the operator
/// pins one official account in the OAuth admin surface, the update path
/// generates that account's permanent follow QR once, and this row keeps the
/// image URL so the page never has to hold the account AppSecret.
async fn login_follow_qr_settings_json(pg: &PgPool, tenant_id: &str) -> Result<Value, String> {
    let row = sqlx::query(
        "SELECT login_follow_qr_enabled, login_follow_qr_account_id, login_follow_qr_account_name, \
                login_follow_qr_image_url, login_follow_qr_scene, login_follow_qr_updated_at \
         FROM iam_oauth_scan_login_config WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load login follow QR config failed: {error}"))?;
    let Some(row) = row else {
        return Ok(json!({
            "accountName": "",
            "enabled": false,
            "qrCode": "",
            "resourceAccountId": "",
            "scene": "",
            "updatedAt": "",
        }));
    };
    let enabled: i32 = row.get(0);
    let account_id: String = row.get(1);
    let account_name: String = row.get(2);
    let image_url: String = row.get(3);
    let scene: String = row.get(4);
    let updated_at: String = row.get(5);
    Ok(json!({
        "accountName": account_name,
        "enabled": enabled != 0 && !image_url.trim().is_empty(),
        "qrCode": image_url,
        "resourceAccountId": account_id,
        "scene": scene,
        "updatedAt": updated_at,
    }))
}

async fn retrieve_login_follow_qr_settings(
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
    match login_follow_qr_settings_json(pg, &tenant_id).await {
        Ok(settings) => appbase_ok(settings),
        Err(error) => internal_handler_error("iam_oauth_login_follow_qr_retrieve_failed", error),
    }
}

/// Pins the official account whose follow QR the login-success page shows.
///
/// Enabling with a different account (or with no QR generated yet) generates
/// the account's permanent follow QR and stores the image URL; disabling keeps
/// the stored account and image so re-enabling is one switch. Only the
/// follow-QR columns are written, so the scan-login settings stored on the same
/// tenant row keep their values.
async fn update_login_follow_qr_settings(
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

    let existing = match sqlx::query(
        "SELECT login_follow_qr_enabled, login_follow_qr_account_id, login_follow_qr_account_name, \
                login_follow_qr_image_url, login_follow_qr_scene \
         FROM iam_oauth_scan_login_config WHERE tenant_id = $1",
    )
    .bind(&tenant_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => {
            return internal_handler_error("iam_oauth_login_follow_qr_update_failed", error);
        }
    };
    let (mut enabled, mut account_id, mut account_name, mut image_url, mut scene) = match existing {
        Some(row) => {
            let enabled: i32 = row.get(0);
            let account_id: String = row.get(1);
            let account_name: String = row.get(2);
            let image_url: String = row.get(3);
            let scene: String = row.get(4);
            (enabled != 0, account_id, account_name, image_url, scene)
        }
        None => (
            false,
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ),
    };

    let previous_account_id = account_id.trim().to_string();
    if let Some(value) = read_i32_field(&body, &["enabled"]) {
        enabled = value != 0;
    }
    if let Some(value) = read_string_field(&body, &["resourceAccountId", "resource_account_id"]) {
        account_id = value.trim().to_string();
    }
    let pin_changed = account_id.trim() != previous_account_id;
    let refresh_requested = body
        .get("refreshQrCode")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if enabled {
        if account_id.is_empty() {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_login_follow_qr_unavailable",
                "select the WeChat official account whose follow QR the login-success page shows",
            );
        }
        // Regenerate only when the pin moved, the operator asked to refresh,
        // or no QR was generated yet: a no-op save must not depend on the
        // WeChat API being reachable.
        if pin_changed || refresh_requested || image_url.trim().is_empty() {
            match create_follow_qr_for_resource_account(pg, &ctx, &tenant_id, &account_id).await {
                Ok(qr) => {
                    account_name = qr.account_name;
                    image_url = qr.image_url;
                    scene = qr.scene;
                }
                Err(response) => return response,
            }
        }
    }

    let now = Utc::now().to_rfc3339();
    match sqlx::query(
        "INSERT INTO iam_oauth_scan_login_config \
         (tenant_id, login_follow_qr_enabled, login_follow_qr_account_id, \
          login_follow_qr_account_name, login_follow_qr_image_url, \
          login_follow_qr_scene, login_follow_qr_updated_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (tenant_id) DO UPDATE SET \
           login_follow_qr_enabled = EXCLUDED.login_follow_qr_enabled, \
           login_follow_qr_account_id = EXCLUDED.login_follow_qr_account_id, \
           login_follow_qr_account_name = EXCLUDED.login_follow_qr_account_name, \
           login_follow_qr_image_url = EXCLUDED.login_follow_qr_image_url, \
           login_follow_qr_scene = EXCLUDED.login_follow_qr_scene, \
           login_follow_qr_updated_at = EXCLUDED.login_follow_qr_updated_at, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&tenant_id)
    .bind(if enabled { 1 } else { 0 })
    .bind(&account_id)
    .bind(&account_name)
    .bind(&image_url)
    .bind(&scene)
    .bind(&now)
    .bind(&now)
    .execute(pg)
    .await
    {
        Ok(_) => {}
        Err(error) => {
            return internal_handler_error("iam_oauth_login_follow_qr_update_failed", error);
        }
    };

    match login_follow_qr_settings_json(pg, &tenant_id).await {
        Ok(settings) => appbase_ok(settings),
        Err(error) => internal_handler_error("iam_oauth_login_follow_qr_update_failed", error),
    }
}

fn persisted_custom_menu(config: &Value) -> Option<&Value> {
    config
        .get("customMenu")
        .filter(|menu| menu.get("buttons").is_some_and(Value::is_array))
}

/// Number of earlier menu revisions retained for conflict resolution/rollback.
const CUSTOM_MENU_HISTORY_LIMIT: usize = 20;

/// Monotonic version of one stored menu document (legacy documents are version 0).
fn custom_menu_version(menu: &Value) -> i64 {
    menu.get("version").and_then(Value::as_i64).unwrap_or(0)
}

/// Earlier revisions of one stored menu document, newest first.
fn custom_menu_history(menu: &Value) -> Vec<Value> {
    menu.get("history")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Snapshot one menu document as a history entry.
fn custom_menu_snapshot(menu: &Value) -> Value {
    json!({
        "version": custom_menu_version(menu),
        "buttons": menu.get("buttons").cloned().unwrap_or_else(|| json!([])),
        "savedAt": menu.get("updatedAt").cloned().unwrap_or(Value::Null),
        "publishedAt": menu.get("publishedAt").cloned().unwrap_or(Value::Null),
        "source": menu.get("source").cloned().unwrap_or_else(|| json!("database")),
    })
}

/// Build the next menu document, moving the current one into the bounded history.
///
/// Every write path (save, publish, sync, rollback) goes through this function,
/// so the live `version` always increases and a stale `baseVersion` can be
/// detected before a concurrent edit is overwritten.
fn next_custom_menu(
    buttons: Value,
    source: &str,
    published_at: Option<&str>,
    current: Option<&Value>,
) -> Value {
    let current_version = current.map(custom_menu_version).unwrap_or(0);
    let mut history = current.map(custom_menu_history).unwrap_or_default();
    if let Some(current) = current {
        history.insert(0, custom_menu_snapshot(current));
    }
    history.truncate(CUSTOM_MENU_HISTORY_LIMIT);
    let published = published_at
        .map(|value| json!(value))
        .or_else(|| current.and_then(|menu| menu.get("publishedAt").cloned()))
        .unwrap_or(Value::Null);
    json!({
        "buttons": buttons,
        "version": current_version + 1,
        "updatedAt": Utc::now().to_rfc3339(),
        "source": source,
        "publishedAt": published,
        "history": history,
    })
}

/// Outcome of a versioned menu mutation. A conflict is reported by code only:
/// the HTTP layer never returns the live document, and the UI reloads the
/// context after a conflict.
enum MenuMutationOutcome {
    Saved { display_name: String, menu: Value },
    Conflict,
    NotFound,
}

fn custom_menu_context(display_name: &str, menu: &Value, source: &str) -> Value {
    json!({
        "displayName": display_name,
        "menu": menu,
        "source": source,
        "version": custom_menu_version(menu),
    })
}

fn persisted_custom_menu_source(menu: &Value) -> &'static str {
    match menu.get("source").and_then(Value::as_str) {
        Some("wechat") => "wechat",
        _ => "database",
    }
}

enum InitialCustomMenuMerge {
    Existing(Value),
    Imported { config: Value, menu: Value },
}

fn merge_initial_custom_menu(
    config_text: &str,
    synced_menu: Value,
) -> Result<InitialCustomMenuMerge, String> {
    let mut config = parse_custom_menu_account_config(config_text)?;
    if let Some(menu) = persisted_custom_menu(&config).cloned() {
        return Ok(InitialCustomMenuMerge::Existing(menu));
    }
    config["customMenu"] = synced_menu.clone();
    Ok(InitialCustomMenuMerge::Imported {
        config,
        menu: synced_menu,
    })
}

enum PublishedCustomMenuMerge {
    Updated { config: Value, menu: Value },
    Superseded(Value),
}

fn merge_published_custom_menu(
    config_text: &str,
    published_buttons: &Value,
    published_at: &str,
) -> Result<PublishedCustomMenuMerge, String> {
    let mut config = parse_custom_menu_account_config(config_text)?;
    let Some(latest_menu) = persisted_custom_menu(&config).cloned() else {
        return Ok(PublishedCustomMenuMerge::Superseded(json!({
            "buttons": []
        })));
    };
    if latest_menu.get("buttons") != Some(published_buttons) {
        return Ok(PublishedCustomMenuMerge::Superseded(latest_menu));
    }
    // Publication is a new revision: bump the version, keep the previous
    // document in history, and record when WeChat accepted it. The draft's
    // `updatedAt` stays the moment the operator saved it, so publishing does
    // not look like a content edit.
    let mut menu = next_custom_menu(
        published_buttons.clone(),
        "wechat",
        Some(published_at),
        Some(&latest_menu),
    );
    if let Some(updated_at) = latest_menu.get("updatedAt") {
        menu["updatedAt"] = updated_at.clone();
    }
    config["customMenu"] = menu.clone();
    Ok(PublishedCustomMenuMerge::Updated { config, menu })
}

/// Returns the persisted custom menu. If the account has never stored a menu
/// and has complete WeChat credentials, the provider menu is imported once and
/// atomically persisted into `provider_config_json` before being returned.
async fn retrieve_resource_account_custom_menu(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_account_id): Path<String>,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(&state) else {
        return postgres_pool_or_error(&state)
            .err()
            .expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(&ctx) else {
        return tenant_id_from_context(&ctx).err().expect("error response");
    };
    let row = match sqlx::query(
        "SELECT provider_code, resource_account_kind, display_name, integration_id, \
                provider_account_id, provider_config_json, oauth_client_id \
         FROM iam_oauth_resource_account WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&resource_account_id)
    .fetch_optional(pg)
    .await
    {
        Ok(row) => row,
        Err(error) => {
            return internal_handler_error("iam_oauth_custom_menu_retrieve_failed", error);
        }
    };
    let Some(row) = row else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "resource account not found",
        );
    };
    let provider_code: String = row.get(0);
    let resource_account_kind: String = row.get(1);
    let display_name: String = row.get(2);
    let integration_id: String = row.get(3);
    let provider_account_id: Option<String> = row.get(4);
    let original_config: String = row.get(5);
    let oauth_client_id: Option<String> = row.get(6);
    let config = match parse_custom_menu_account_config(&original_config) {
        Ok(config) => config,
        Err(error) => {
            tracing::error!(
                error = %error,
                resource_account_id = %resource_account_id,
                wire_code = "iam_oauth_custom_menu_retrieve_failed",
                "resource account provider config could not be parsed"
            );
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_oauth_custom_menu_retrieve_failed",
                &error,
            );
        }
    };
    if let Some(menu) = persisted_custom_menu(&config) {
        let source = persisted_custom_menu_source(menu);
        return custom_menu_ok(json!({
            "displayName": display_name,
            "menu": menu,
            "source": source,
        }));
    }
    if provider_code != "wechat" || resource_account_kind != "official_account" {
        return custom_menu_ok(json!({
            "displayName": display_name,
            "menu": { "buttons": [] },
            "source": "empty",
        }));
    }
    let Some(app_id) = provider_account_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return custom_menu_ok(json!({
            "displayName": display_name,
            "menu": { "buttons": [] },
            "source": "empty",
        }));
    };
    let exchange = match load_resource_account_exchange_context(
        pg,
        &ctx,
        &tenant_id,
        &resource_account_id,
        &integration_id,
        &provider_code,
        app_id,
        oauth_client_id.as_deref(),
    )
    .await
    {
        Ok(value) => value,
        Err(_) => return resource_account_binding_error("iam_oauth_custom_menu_sync_unavailable"),
    };
    let Some(exchange) = exchange else {
        return custom_menu_ok(json!({
            "displayName": display_name,
            "menu": { "buttons": [] },
            "source": "empty",
        }));
    };
    let remote_menu = match sdkwork_iam_web_adapter::retrieve_wechat_mp_custom_menu(
        pg,
        app_id,
        &exchange.client_secret,
    )
    .await
    {
        Ok(menu) => menu,
        Err(error) => {
            tracing::error!(
                error = %error,
                resource_account_id = %resource_account_id,
                provider_code = %provider_code,
                wire_code = "iam_oauth_custom_menu_sync_failed",
                "WeChat custom menu import failed"
            );
            return appbase_error(
                StatusCode::BAD_GATEWAY,
                "iam_oauth_custom_menu_sync_failed",
                &error,
            );
        }
    };
    let synced_menu = json!({
        "buttons": remote_menu.get("buttons").cloned().unwrap_or_else(|| json!([])),
        "updatedAt": Utc::now().to_rfc3339(),
        "source": "wechat",
    });
    let synced_menu_for_update = synced_menu.clone();
    let update_tenant_id = tenant_id.clone();
    let update_resource_account_id = resource_account_id.clone();
    let expected_provider_code = provider_code.clone();
    let expected_resource_account_kind = resource_account_kind.clone();
    let expected_integration_id = integration_id.clone();
    let expected_app_id = app_id.to_string();
    let expected_oauth_client_row_id = exchange.oauth_client_row_id.clone();
    let expected_client_secret_revision = exchange.client_secret_revision.clone();
    match execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam.oauth.resourceAccounts.customMenus.sync",
        "iam_oauth_resource_account",
        resource_account_id.clone(),
        json!({ "source": "wechat" }),
        move |tx| {
            Box::pin(async move {
                let row = sqlx::query(
                    "SELECT display_name, provider_config_json, provider_code, \
                            resource_account_kind, integration_id, provider_account_id, oauth_client_id \
                     FROM iam_oauth_resource_account \
                     WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(&update_tenant_id)
                .bind(&update_resource_account_id)
                .fetch_optional(&mut **tx)
                .await?;
                let Some(row) = row else {
                    return Ok(None);
                };
                let latest_name: String = row.get(0);
                let latest_config_text: String = row.get(1);
                let latest_provider_code: String = row.get(2);
                let latest_account_kind: String = row.get(3);
                let latest_integration_id: String = row.get(4);
                let latest_app_id: Option<String> = row.get(5);
                let latest_oauth_client_id: Option<String> = row.get(6);
                let identity_changed = latest_provider_code != expected_provider_code
                    || latest_account_kind != expected_resource_account_kind
                    || latest_integration_id != expected_integration_id
                    || latest_app_id.as_deref().map(str::trim) != Some(expected_app_id.as_str())
                    || latest_oauth_client_id.as_deref() != Some(expected_oauth_client_row_id.as_str());
                let credentials_changed = if identity_changed {
                    true
                } else {
                    !sdkwork_iam_web_adapter::oauth_integration_exchange_credentials_match(
                        &mut **tx,
                        &update_tenant_id,
                        &expected_integration_id,
                        &expected_provider_code,
                        &expected_app_id,
                        &expected_oauth_client_row_id,
                        &expected_client_secret_revision,
                    )
                    .await
                    .map_err(sqlx::Error::Protocol)?
                };
                if credentials_changed {
                    return Ok(Some((latest_name, json!({ "buttons": [] }), false, true)));
                }
                match merge_initial_custom_menu(&latest_config_text, synced_menu_for_update)
                    .map_err(sqlx::Error::Protocol)?
                {
                    InitialCustomMenuMerge::Existing(menu) => {
                        Ok(Some((latest_name, menu, false, false)))
                    }
                    InitialCustomMenuMerge::Imported { config, menu } => {
                        sqlx::query(
                            "UPDATE iam_oauth_resource_account SET provider_config_json = $1, updated_at = $2 \
                             WHERE tenant_id = $3 AND id = $4",
                        )
                        .bind(config.to_string())
                        .bind(Utc::now().to_rfc3339())
                        .bind(&update_tenant_id)
                        .bind(&update_resource_account_id)
                        .execute(&mut **tx)
                        .await?;
                        Ok(Some((latest_name, menu, true, false)))
                    }
                }
            })
        },
        |outcome| outcome.as_ref().is_some_and(|(_, _, imported, _)| *imported),
    )
    .await
    {
        Ok(Some((_latest_name, _menu, _imported, true))) => appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_sync_superseded",
            "the official account configuration changed while its WeChat menu was loading; retry the synchronization",
        ),
        Ok(Some((latest_name, menu, imported, false))) => custom_menu_ok(json!({
            "displayName": latest_name,
            "menu": menu,
            "source": if imported { "wechat" } else { "database" },
        })),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "resource account not found",
        ),
        Err(error) => {
            tracing::error!(
                error = %error,
                resource_account_id = %resource_account_id,
                wire_code = "iam_oauth_custom_menu_sync_failed",
                "persisting the imported WeChat custom menu failed"
            );
            appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_oauth_custom_menu_sync_failed",
                &error,
            )
        }
    }
}

/// Merges one validated custom-menu draft into the latest account config. The
/// read/modify/write runs under a row lock, so concurrent domain or webhook
/// edits cannot be lost by a stale frontend snapshot.
async fn update_resource_account_custom_menu(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_account_id): Path<String>,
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
    if !body.get("buttons").is_some_and(Value::is_array) {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_custom_menu_invalid",
            "custom menu buttons are required",
        );
    };
    let normalized = match sdkwork_iam_web_adapter::normalize_wechat_mp_custom_menu_draft(&body) {
        Ok(menu) => menu,
        Err(error) => {
            return appbase_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "iam_oauth_custom_menu_invalid",
                &error,
            );
        }
    };
    let base_version = body.get("baseVersion").and_then(Value::as_i64);
    let normalized_buttons = normalized
        .get("buttons")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let buttons_for_update = normalized_buttons.clone();
    let button_count = normalized_buttons.as_array().map(Vec::len).unwrap_or(0);
    let update_tenant_id = tenant_id.clone();
    let update_resource_account_id = resource_account_id.clone();
    let update_timestamp = Utc::now().to_rfc3339();
    let result = execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam.oauth.resourceAccounts.customMenus.update",
        "iam_oauth_resource_account",
        resource_account_id.clone(),
        json!({ "buttonCount": button_count, "baseVersion": base_version }),
        move |tx| {
            Box::pin(async move {
                let row = sqlx::query(
                    "SELECT provider_code, resource_account_kind, display_name, provider_config_json \
                     FROM iam_oauth_resource_account WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(&update_tenant_id)
                .bind(&update_resource_account_id)
                .fetch_optional(&mut **tx)
                .await?;
                let Some(row) = row else {
                    return Ok(Some(MenuMutationOutcome::NotFound));
                };
                let provider_code: String = row.get(0);
                let account_kind: String = row.get(1);
                let display_name: String = row.get(2);
                if provider_code != "wechat" || account_kind != "official_account" {
                    return Ok(Some(MenuMutationOutcome::NotFound));
                }
                let config_text: String = row.get(3);
                let mut config = parse_custom_menu_account_config(&config_text)
                    .map_err(sqlx::Error::Protocol)?;
                let current = persisted_custom_menu(&config).cloned();
                if let Some(expected) = base_version {
                    let live_version = current.as_ref().map(custom_menu_version).unwrap_or(0);
                    if live_version != expected {
                        return Ok(Some(MenuMutationOutcome::Conflict));
                    }
                }
                let menu = next_custom_menu(buttons_for_update.clone(), "database", None, current.as_ref());
                config["customMenu"] = menu.clone();
                sqlx::query(
                    "UPDATE iam_oauth_resource_account SET provider_config_json = $1, updated_at = $2 \
                     WHERE tenant_id = $3 AND id = $4",
                )
                .bind(config.to_string())
                .bind(&update_timestamp)
                .bind(&update_tenant_id)
                .bind(&update_resource_account_id)
                .execute(&mut **tx)
                .await?;
                Ok(Some(MenuMutationOutcome::Saved { display_name, menu }))
            })
        },
        Option::is_some,
    )
    .await;
    match result {
        Ok(Some(MenuMutationOutcome::Saved { display_name, menu })) => {
            custom_menu_ok(custom_menu_context(&display_name, &menu, "database"))
        }
        Ok(Some(MenuMutationOutcome::Conflict)) => appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_conflict",
            "the menu was updated elsewhere; reload it before saving",
        ),
        Ok(Some(MenuMutationOutcome::NotFound)) | Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "WeChat official account not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_oauth_custom_menu_update_failed",
            &error,
        ),
    }
}

/// Publishes the saved menu through WeChat's `menu/create` endpoint and
/// returns the latest persisted document. The provider credentials never cross
/// the HTTP/SDK boundary.
async fn publish_resource_account_custom_menu(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_account_id): Path<String>,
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
    let row = match sqlx::query(
        "SELECT provider_code, resource_account_kind, integration_id, provider_account_id, \
                provider_config_json, oauth_client_id \
         FROM iam_oauth_resource_account WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&resource_account_id)
    .fetch_optional(pg)
    .await
    {
        Ok(row) => row,
        Err(error) => return internal_handler_error("iam_oauth_custom_menu_publish_failed", error),
    };
    let Some(row) = row else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "resource account not found",
        );
    };
    let provider_code: String = row.get(0);
    let resource_account_kind: String = row.get(1);
    let integration_id: String = row.get(2);
    let provider_account_id: Option<String> = row.get(3);
    if provider_code != "wechat" || resource_account_kind != "official_account" {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_publish_unavailable",
            "custom menu publishing is only available for WeChat official accounts",
        );
    }
    let Some(app_id) = provider_account_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_publish_unavailable",
            "official account AppID is not configured",
        );
    };
    let oauth_client_id: Option<String> = row.get(5);
    let exchange = match load_resource_account_exchange_context(
        pg,
        &ctx,
        &tenant_id,
        &resource_account_id,
        &integration_id,
        &provider_code,
        app_id,
        oauth_client_id.as_deref(),
    )
    .await
    {
        Ok(Some(value)) => value,
        Ok(None) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_custom_menu_publish_unavailable",
                "official account AppSecret is not configured",
            );
        }
        Err(_) => {
            return resource_account_binding_error("iam_oauth_custom_menu_publish_unavailable");
        }
    };
    let existing_config: String = row.get(4);
    let config = match parse_custom_menu_account_config(&existing_config) {
        Ok(config) => config,
        Err(error) => {
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_oauth_custom_menu_publish_failed",
                &error,
            );
        }
    };
    let Some(menu) = persisted_custom_menu(&config).cloned() else {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_publish_unavailable",
            "save the custom menu before publishing",
        );
    };
    let base_version = body.get("baseVersion").and_then(Value::as_i64);
    if let Some(expected) = base_version {
        if custom_menu_version(&menu) != expected {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_custom_menu_conflict",
                "the menu was updated elsewhere; reload it before publishing",
            );
        }
    }
    let requested_buttons = match body.get("buttons").and_then(Value::as_array) {
        Some(buttons) => Value::Array(buttons.clone()),
        None => {
            return appbase_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "iam_oauth_custom_menu_invalid",
                "published custom menu buttons are required",
            );
        }
    };
    let normalized_requested = match sdkwork_iam_web_adapter::normalize_wechat_mp_custom_menu_draft(
        &json!({ "buttons": requested_buttons }),
    ) {
        Ok(menu) => menu,
        Err(error) => {
            return appbase_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "iam_oauth_custom_menu_invalid",
                &error,
            );
        }
    };
    if menu.get("buttons") != normalized_requested.get("buttons") {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_publish_superseded",
            "a newer database draft exists; reload and publish the latest menu",
        );
    }
    if let Err(error) = sdkwork_iam_web_adapter::validate_wechat_mp_custom_menu(&menu, true) {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_custom_menu_invalid",
            &error,
        );
    }
    if let Err(error) = sdkwork_iam_web_adapter::publish_wechat_mp_custom_menu(
        pg,
        app_id,
        &exchange.client_secret,
        &menu,
    )
    .await
    {
        return appbase_error(
            StatusCode::BAD_GATEWAY,
            "iam_oauth_custom_menu_publish_failed",
            &error,
        );
    }
    let published_buttons = menu.get("buttons").cloned().unwrap_or_else(|| json!([]));
    let published_buttons_for_update = published_buttons.clone();
    let update_tenant_id = tenant_id.clone();
    let update_resource_account_id = resource_account_id.clone();
    let expected_provider_code = provider_code.clone();
    let expected_resource_account_kind = resource_account_kind.clone();
    let expected_integration_id = integration_id.clone();
    let expected_app_id = app_id.to_string();
    let expected_oauth_client_row_id = exchange.oauth_client_row_id.clone();
    let expected_client_secret_revision = exchange.client_secret_revision.clone();
    let result = execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam.oauth.resourceAccounts.customMenus.publish",
        "iam_oauth_resource_account",
        resource_account_id.clone(),
        json!({ "provider": "wechat" }),
        move |tx| {
            Box::pin(async move {
                let row = sqlx::query(
                    "SELECT display_name, provider_config_json, provider_code, \
                            resource_account_kind, integration_id, provider_account_id, oauth_client_id \
                     FROM iam_oauth_resource_account \
                     WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(&update_tenant_id)
                .bind(&update_resource_account_id)
                .fetch_optional(&mut **tx)
                .await?;
                let Some(row) = row else {
                    return Ok(None);
                };
                let latest_name: String = row.get(0);
                let latest_config_text: String = row.get(1);
                let latest_provider_code: String = row.get(2);
                let latest_account_kind: String = row.get(3);
                let latest_integration_id: String = row.get(4);
                let latest_app_id: Option<String> = row.get(5);
                let latest_oauth_client_id: Option<String> = row.get(6);
                let identity_changed = latest_provider_code != expected_provider_code
                    || latest_account_kind != expected_resource_account_kind
                    || latest_integration_id != expected_integration_id
                    || latest_app_id.as_deref().map(str::trim) != Some(expected_app_id.as_str())
                    || latest_oauth_client_id.as_deref() != Some(expected_oauth_client_row_id.as_str());
                let credentials_changed = if identity_changed {
                    true
                } else {
                    !sdkwork_iam_web_adapter::oauth_integration_exchange_credentials_match(
                        &mut **tx,
                        &update_tenant_id,
                        &expected_integration_id,
                        &expected_provider_code,
                        &expected_app_id,
                        &expected_oauth_client_row_id,
                        &expected_client_secret_revision,
                    )
                    .await
                    .map_err(sqlx::Error::Protocol)?
                };
                if credentials_changed {
                    return Ok(Some((latest_name, json!({ "buttons": [] }), true)));
                }
                let published_at = Utc::now().to_rfc3339();
                match merge_published_custom_menu(
                    &latest_config_text,
                    &published_buttons_for_update,
                    &published_at,
                )
                .map_err(sqlx::Error::Protocol)?
                {
                    PublishedCustomMenuMerge::Superseded(menu) => {
                        Ok(Some((latest_name, menu, true)))
                    }
                    PublishedCustomMenuMerge::Updated { config, menu } => {
                        sqlx::query(
                            "UPDATE iam_oauth_resource_account SET provider_config_json = $1, updated_at = $2 \
                             WHERE tenant_id = $3 AND id = $4",
                        )
                        .bind(config.to_string())
                        .bind(&published_at)
                        .bind(&update_tenant_id)
                        .bind(&update_resource_account_id)
                        .execute(&mut **tx)
                        .await?;
                        Ok(Some((latest_name, menu, false)))
                    }
                }
            })
        },
        Option::is_some,
    )
    .await;
    match result {
        Ok(Some((_latest_name, _latest_menu, true))) => appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_publish_superseded",
            "the menu was published to WeChat, but a newer database draft now exists; review and publish the latest draft again",
        ),
        Ok(Some((latest_name, latest_menu, false))) => custom_menu_ok(json!({
            "displayName": latest_name,
            "menu": latest_menu,
            "published": true,
            "source": "wechat",
        })),
        Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "resource account not found after the menu was published",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_oauth_custom_menu_publish_failed",
            &error,
        ),
    }
}

/// Pulls the live WeChat menu into the stored draft as a new version.
///
/// Refresh is an explicit operator action: the provider menu is fetched with
/// the account's own credentials and replaces the draft only after the
/// versioned transaction commits, so a concurrent save is reported as a
/// conflict instead of being overwritten.
async fn sync_resource_account_custom_menu(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_account_id): Path<String>,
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
    let row = match sqlx::query(
        "SELECT provider_code, resource_account_kind, display_name, integration_id, \
                provider_account_id, provider_config_json, oauth_client_id \
         FROM iam_oauth_resource_account WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&resource_account_id)
    .fetch_optional(pg)
    .await
    {
        Ok(row) => row,
        Err(error) => return internal_handler_error("iam_oauth_custom_menu_sync_failed", error),
    };
    let Some(row) = row else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "resource account not found",
        );
    };
    let provider_code: String = row.get(0);
    let resource_account_kind: String = row.get(1);
    let integration_id: String = row.get(3);
    let provider_account_id: Option<String> = row.get(4);
    if provider_code != "wechat" || resource_account_kind != "official_account" {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_sync_unavailable",
            "custom menu sync is only available for WeChat official accounts",
        );
    }
    let Some(app_id) = provider_account_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_sync_unavailable",
            "official account AppID is not configured",
        );
    };
    let oauth_client_id: Option<String> = row.get(6);
    let exchange = match load_resource_account_exchange_context(
        pg,
        &ctx,
        &tenant_id,
        &resource_account_id,
        &integration_id,
        &provider_code,
        app_id,
        oauth_client_id.as_deref(),
    )
    .await
    {
        Ok(Some(value)) => value,
        Ok(None) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_custom_menu_sync_unavailable",
                "official account AppSecret is not configured",
            );
        }
        Err(_) => return resource_account_binding_error("iam_oauth_custom_menu_sync_unavailable"),
    };
    let remote_menu = match sdkwork_iam_web_adapter::retrieve_wechat_mp_custom_menu(
        pg,
        app_id,
        &exchange.client_secret,
    )
    .await
    {
        Ok(menu) => menu,
        Err(error) => {
            return appbase_error(
                StatusCode::BAD_GATEWAY,
                "iam_oauth_custom_menu_sync_failed",
                &error,
            );
        }
    };
    let normalized =
        match sdkwork_iam_web_adapter::normalize_wechat_mp_custom_menu_draft(&remote_menu) {
            Ok(menu) => menu,
            Err(error) => {
                return appbase_error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "iam_oauth_custom_menu_invalid",
                    &error,
                );
            }
        };
    let buttons = normalized
        .get("buttons")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let base_version = body.get("baseVersion").and_then(Value::as_i64);
    let update_tenant_id = tenant_id.clone();
    let update_resource_account_id = resource_account_id.clone();
    let update_timestamp = Utc::now().to_rfc3339();
    let result = execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam.oauth.resourceAccounts.customMenus.sync",
        "iam_oauth_resource_account",
        resource_account_id.clone(),
        json!({ "buttonCount": buttons.as_array().map(Vec::len).unwrap_or(0), "baseVersion": base_version }),
        move |tx| {
            Box::pin(async move {
                let row = sqlx::query(
                    "SELECT display_name, provider_config_json FROM iam_oauth_resource_account \
                     WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(&update_tenant_id)
                .bind(&update_resource_account_id)
                .fetch_optional(&mut **tx)
                .await?;
                let Some(row) = row else {
                    return Ok(Some(MenuMutationOutcome::NotFound));
                };
                let latest_name: String = row.get(0);
                let config_text: String = row.get(1);
                let mut config = parse_custom_menu_account_config(&config_text)
                    .map_err(sqlx::Error::Protocol)?;
                let current = persisted_custom_menu(&config).cloned();
                if let Some(expected) = base_version {
                    let live_version = current.as_ref().map(custom_menu_version).unwrap_or(0);
                    if live_version != expected {
                        return Ok(Some(MenuMutationOutcome::Conflict));
                    }
                }
                let menu = next_custom_menu(buttons.clone(), "wechat", None, current.as_ref());
                config["customMenu"] = menu.clone();
                sqlx::query(
                    "UPDATE iam_oauth_resource_account SET provider_config_json = $1, updated_at = $2 \
                     WHERE tenant_id = $3 AND id = $4",
                )
                .bind(config.to_string())
                .bind(&update_timestamp)
                .bind(&update_tenant_id)
                .bind(&update_resource_account_id)
                .execute(&mut **tx)
                .await?;
                Ok(Some(MenuMutationOutcome::Saved { display_name: latest_name, menu }))
            })
        },
        Option::is_some,
    )
    .await;
    match result {
        Ok(Some(MenuMutationOutcome::Saved { display_name, menu })) => {
            custom_menu_ok(custom_menu_context(&display_name, &menu, "wechat"))
        }
        Ok(Some(MenuMutationOutcome::Conflict)) => appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_conflict",
            "the menu was updated elsewhere; reload it before refreshing",
        ),
        Ok(Some(MenuMutationOutcome::NotFound)) | Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "WeChat official account not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_oauth_custom_menu_sync_failed",
            &error,
        ),
    }
}

/// Restores a stored menu revision and publishes it to WeChat immediately.
async fn rollback_resource_account_custom_menu(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_account_id): Path<String>,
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
    let Some(target_version) = body.get("version").and_then(Value::as_i64) else {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_custom_menu_invalid",
            "the version to restore is required",
        );
    };
    let row = match sqlx::query(
        "SELECT provider_code, resource_account_kind, integration_id, provider_account_id, \
                provider_config_json, oauth_client_id \
         FROM iam_oauth_resource_account WHERE tenant_id = $1 AND id = $2",
    )
    .bind(&tenant_id)
    .bind(&resource_account_id)
    .fetch_optional(pg)
    .await
    {
        Ok(row) => row,
        Err(error) => return internal_handler_error("iam_oauth_custom_menu_publish_failed", error),
    };
    let Some(row) = row else {
        return appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "resource account not found",
        );
    };
    let provider_code: String = row.get(0);
    let resource_account_kind: String = row.get(1);
    let integration_id: String = row.get(2);
    let provider_account_id: Option<String> = row.get(3);
    if provider_code != "wechat" || resource_account_kind != "official_account" {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_publish_unavailable",
            "custom menu publishing is only available for WeChat official accounts",
        );
    }
    let Some(app_id) = provider_account_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_publish_unavailable",
            "official account AppID is not configured",
        );
    };
    let oauth_client_id: Option<String> = row.get(5);
    let exchange = match load_resource_account_exchange_context(
        pg,
        &ctx,
        &tenant_id,
        &resource_account_id,
        &integration_id,
        &provider_code,
        app_id,
        oauth_client_id.as_deref(),
    )
    .await
    {
        Ok(Some(value)) => value,
        Ok(None) => {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_custom_menu_publish_unavailable",
                "official account AppSecret is not configured",
            );
        }
        Err(_) => {
            return resource_account_binding_error("iam_oauth_custom_menu_publish_unavailable");
        }
    };
    let existing_config: String = row.get(4);
    let config = match parse_custom_menu_account_config(&existing_config) {
        Ok(config) => config,
        Err(error) => {
            return appbase_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "iam_oauth_custom_menu_publish_failed",
                &error,
            );
        }
    };
    let Some(current) = persisted_custom_menu(&config).cloned() else {
        return appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_rollback_unavailable",
            "save the custom menu before rolling it back",
        );
    };
    let base_version = body.get("baseVersion").and_then(Value::as_i64);
    if let Some(expected) = base_version {
        if custom_menu_version(&current) != expected {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_custom_menu_conflict",
                "the menu was updated elsewhere; reload it before rolling back",
            );
        }
    }
    let Some(target) = custom_menu_history(&current)
        .into_iter()
        .find(|entry| custom_menu_version(entry) == target_version)
    else {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_custom_menu_rollback_unavailable",
            "the requested menu revision is no longer retained",
        );
    };
    let restored =
        json!({ "buttons": target.get("buttons").cloned().unwrap_or_else(|| json!([])) });
    let normalized = match sdkwork_iam_web_adapter::normalize_wechat_mp_custom_menu_draft(&restored)
    {
        Ok(menu) => menu,
        Err(error) => {
            return appbase_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "iam_oauth_custom_menu_invalid",
                &error,
            );
        }
    };
    if let Err(error) = sdkwork_iam_web_adapter::validate_wechat_mp_custom_menu(&normalized, true) {
        return appbase_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "iam_oauth_custom_menu_invalid",
            &error,
        );
    }
    if let Err(error) = sdkwork_iam_web_adapter::publish_wechat_mp_custom_menu(
        pg,
        app_id,
        &exchange.client_secret,
        &normalized,
    )
    .await
    {
        return appbase_error(
            StatusCode::BAD_GATEWAY,
            "iam_oauth_custom_menu_publish_failed",
            &error,
        );
    }
    let buttons = normalized
        .get("buttons")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let update_tenant_id = tenant_id.clone();
    let update_resource_account_id = resource_account_id.clone();
    let update_timestamp = Utc::now().to_rfc3339();
    let result = execute_conditional_mutation_with_audit(
        pg,
        &ctx,
        "iam.oauth.resourceAccounts.customMenus.rollback",
        "iam_oauth_resource_account",
        resource_account_id.clone(),
        json!({ "targetVersion": target_version, "baseVersion": base_version }),
        move |tx| {
            Box::pin(async move {
                let row = sqlx::query(
                    "SELECT display_name, provider_config_json FROM iam_oauth_resource_account \
                     WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(&update_tenant_id)
                .bind(&update_resource_account_id)
                .fetch_optional(&mut **tx)
                .await?;
                let Some(row) = row else {
                    return Ok(Some(MenuMutationOutcome::NotFound));
                };
                let latest_name: String = row.get(0);
                let config_text: String = row.get(1);
                let mut config = parse_custom_menu_account_config(&config_text)
                    .map_err(sqlx::Error::Protocol)?;
                let current = persisted_custom_menu(&config).cloned();
                if let Some(expected) = base_version {
                    let live_version = current.as_ref().map(custom_menu_version).unwrap_or(0);
                    if live_version != expected {
                        return Ok(Some(MenuMutationOutcome::Conflict));
                    }
                }
                let menu = next_custom_menu(buttons.clone(), "wechat", Some(&update_timestamp), current.as_ref());
                config["customMenu"] = menu.clone();
                sqlx::query(
                    "UPDATE iam_oauth_resource_account SET provider_config_json = $1, updated_at = $2 \
                     WHERE tenant_id = $3 AND id = $4",
                )
                .bind(config.to_string())
                .bind(&update_timestamp)
                .bind(&update_tenant_id)
                .bind(&update_resource_account_id)
                .execute(&mut **tx)
                .await?;
                Ok(Some(MenuMutationOutcome::Saved { display_name: latest_name, menu }))
            })
        },
        Option::is_some,
    )
    .await;
    match result {
        Ok(Some(MenuMutationOutcome::Saved { display_name, menu })) => {
            custom_menu_ok(custom_menu_context(&display_name, &menu, "wechat"))
        }
        Ok(Some(MenuMutationOutcome::Conflict)) => appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_custom_menu_conflict",
            "the menu was updated elsewhere; reload it before rolling back",
        ),
        Ok(Some(MenuMutationOutcome::NotFound)) | Ok(None) => appbase_error(
            StatusCode::NOT_FOUND,
            "iam_oauth_resource_account_not_found",
            "WeChat official account not found",
        ),
        Err(error) => appbase_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "iam_oauth_custom_menu_publish_failed",
            &error,
        ),
    }
}

fn parse_custom_menu_account_config(text: &str) -> Result<Value, String> {
    let config = serde_json::from_str::<Value>(text)
        .map_err(|error| format!("resource account provider config is invalid JSON: {error}"))?;
    if !config.is_object() {
        return Err("resource account provider config must be a JSON object".to_string());
    }
    Ok(config)
}

fn custom_menu_ok(item: Value) -> Response {
    appbase_ok(json!({ "item": item }))
}

async fn create_webhook_verification(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(webhook_config_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let mut payload = body;
    if let Value::Object(ref mut map) = payload {
        map.insert("webhookConfigId".to_owned(), json!(webhook_config_id));
    }
    insert_diagnostic_run(&state, &ctx, &payload, "webhook_verification").await
}

async fn create_operational_resource_publish(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Path(resource_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let mut payload = body;
    if let Value::Object(ref mut map) = payload {
        map.insert("resourceId".to_owned(), json!(resource_id));
    }
    insert_diagnostic_run(&state, &ctx, &payload, "operational_resource_publish").await
}

async fn execute_oauth_diagnostic(
    pg: &PgPool,
    tenant_id: &str,
    run_kind: &str,
    body: &Value,
) -> Result<String, String> {
    match run_kind {
        "webhook_verification" => verify_oauth_webhook_diagnostic(pg, tenant_id, body).await,
        "pre_authorization" | "authorization_refresh" => {
            verify_oauth_integration_diagnostic(pg, tenant_id, body).await
        }
        "resource_account_verification" => {
            verify_oauth_resource_account_diagnostic(pg, tenant_id, body).await
        }
        "mini_program_login_check" => verify_oauth_surface_diagnostic(pg, tenant_id, body).await,
        "operational_resource_publish" => {
            verify_oauth_operational_resource_diagnostic(pg, tenant_id, body).await
        }
        "manual" => {
            let notes = read_string_field(body, &["notes", "summary"])
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    "manual diagnostic requires notes describing what was verified".to_string()
                })?;
            Ok(format!("manual diagnostic recorded: {notes}"))
        }
        other => Err(format!("unsupported oauth diagnostic run kind: {other}")),
    }
}

async fn verify_oauth_integration_diagnostic(
    pg: &PgPool,
    tenant_id: &str,
    body: &Value,
) -> Result<String, String> {
    let integration_id = read_string_field(body, &["integrationId", "integration_id"])
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "integrationId is required".to_string())?;
    let row = sqlx::query(
        "SELECT i.id, i.provider_code, c.status AS catalog_status, c.provider_code AS catalog_provider_code \
         FROM iam_oauth_integration i \
         JOIN iam_oauth_provider_catalog c ON c.id = i.provider_catalog_id \
         WHERE i.tenant_id = $1 AND i.id = $2 AND i.enabled = 1 AND i.status = 'active' \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&integration_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("oauth integration diagnostic failed: {error}"))?
    .ok_or_else(|| "oauth integration is not active for this tenant".to_string())?;
    let provider_code: String = row.get(1);
    let catalog_status: String = row.get(2);
    let catalog_provider_code: String = row.get(3);
    if catalog_status != "active" {
        return Err("oauth provider catalog entry is not active".to_string());
    }
    if provider_code != catalog_provider_code {
        return Err("oauth integration providerCode does not match provider catalog".to_string());
    }
    Ok(format!(
        "integration {integration_id} is active with provider catalog {catalog_provider_code}"
    ))
}

async fn verify_oauth_webhook_diagnostic(
    pg: &PgPool,
    tenant_id: &str,
    body: &Value,
) -> Result<String, String> {
    let webhook_config_id = read_string_field(body, &["webhookConfigId", "webhook_config_id"])
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "webhookConfigId is required".to_string())?;
    let row = sqlx::query(
        "SELECT callback_public_id, verification_token_status \
         FROM iam_oauth_webhook_config \
         WHERE tenant_id = $1 AND id = $2 AND enabled = 1 AND status = 'active' \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&webhook_config_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("oauth webhook diagnostic failed: {error}"))?
    .ok_or_else(|| "oauth webhook configuration was not found".to_string())?;
    let callback_public_id: String = row.get(0);
    let verification_status: String = row.get(1);
    if callback_public_id.trim().is_empty() {
        return Err("oauth webhook callback public id is not configured".to_string());
    }
    if verification_status != "verified" {
        return Err("oauth webhook verification token is not verified".to_string());
    }
    Ok(format!(
        "webhook {webhook_config_id} is active and verified"
    ))
}

async fn verify_oauth_resource_account_diagnostic(
    pg: &PgPool,
    tenant_id: &str,
    body: &Value,
) -> Result<String, String> {
    let resource_account_id =
        read_string_field(body, &["resourceAccountId", "resource_account_id"])
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "resourceAccountId is required".to_string())?;
    // The readiness result is grouped by `access_mode`: a self-service channel
    // is reported as such instead of being counted as an operator-authorized
    // login resource, so an operator reading the diagnostic never mistakes one
    // for the other.
    let row = sqlx::query(
        "SELECT COUNT(1)::bigint, COALESCE(MIN(access_mode), '') \
         FROM iam_oauth_resource_account \
         WHERE tenant_id = $1 AND id = $2 AND status = 'active'",
    )
    .bind(tenant_id)
    .bind(&resource_account_id)
    .fetch_one(pg)
    .await
    .map_err(|error| format!("oauth resource account diagnostic failed: {error}"))?;
    let count: i64 = row.get(0);
    if count != 1 {
        return Err("oauth resource account is not active for this tenant".to_string());
    }
    let access_mode: String = row.get(1);
    Ok(format!(
        "resource account {resource_account_id} is active (access mode: {access_mode})"
    ))
}

async fn verify_oauth_surface_diagnostic(
    pg: &PgPool,
    tenant_id: &str,
    body: &Value,
) -> Result<String, String> {
    let resource_account_id =
        read_string_field(body, &["resourceAccountId", "resource_account_id"])
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "resourceAccountId is required".to_string())?;
    let row = sqlx::query(
        "SELECT r.integration_id, i.app_id \
         FROM iam_oauth_resource_account r \
         JOIN iam_oauth_integration i ON i.id = r.integration_id AND i.tenant_id = r.tenant_id \
         WHERE r.tenant_id = $1 AND r.id = $2 AND r.provider_code = 'wechat_mini_program' \
           AND r.enabled = 1 AND r.status = 'active' AND i.enabled = 1 AND i.status = 'active' \
           -- A self-service mini program is not a login channel unless an
           -- operator explicitly promoted it for scan login.
           AND (r.access_mode <> 'self_managed_account' OR r.qr_default_enabled = 1) \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&resource_account_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("oauth mini program diagnostic failed: {error}"))?
    .ok_or_else(|| "active WeChat mini program resource account was not found".to_string())?;
    let integration_id: String = row.get(0);
    let runtime_app_id: String = row.get(1);
    let surface_code = sqlx::query_scalar::<_, String>(
        "SELECT surface_code FROM iam_oauth_surface \
         WHERE tenant_id = $1 AND integration_id = $2 AND surface_kind = 'mini_program' \
           AND enabled = 1 AND status = 'active' \
         ORDER BY surface_code LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&integration_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load mini program diagnostic surface failed: {error}"))?
    .ok_or_else(|| "active WeChat mini program surface was not found".to_string())?;
    sdkwork_iam_web_adapter::probe_wechat_mini_program_configuration(
        pg,
        tenant_id,
        &runtime_app_id,
        Some(&surface_code),
    )
    .await?;
    Ok(format!(
        "WeChat mini program resource account {resource_account_id} passed external configuration probe"
    ))
}

async fn verify_oauth_operational_resource_diagnostic(
    pg: &PgPool,
    tenant_id: &str,
    body: &Value,
) -> Result<String, String> {
    let resource_id = read_string_field(body, &["resourceId", "resource_id"])
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "resourceId is required".to_string())?;
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(1)::bigint FROM iam_oauth_operational_resource \
         WHERE tenant_id = $1 AND id = $2 AND status = 'active'",
    )
    .bind(tenant_id)
    .bind(&resource_id)
    .fetch_one(pg)
    .await
    .map_err(|error| format!("oauth operational resource diagnostic failed: {error}"))?;
    if count != 1 {
        return Err("oauth operational resource is not active for this tenant".to_string());
    }
    Ok(format!("operational resource {resource_id} is active"))
}

async fn insert_diagnostic_run(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    body: &Value,
    default_run_kind: &str,
) -> Response {
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(ctx) else {
        return tenant_id_from_context(ctx).err().expect("error response");
    };

    let provider_code = read_string_field(body, &["providerCode", "provider_code"])
        .unwrap_or_else(|| "unknown".to_owned());
    let run_kind = read_string_field(body, &["runKind", "run_kind"])
        .unwrap_or_else(|| default_run_kind.to_owned());
    let integration_id = read_string_field(body, &["integrationId", "integration_id"]);
    let oauth_client_id = read_string_field(body, &["oauthClientId", "oauth_client_id"]);
    let surface_id = read_string_field(body, &["surfaceId", "surface_id"]);
    let organization_id = organization_id_from_context(ctx).unwrap_or_else(|| "0".to_owned());
    let id = format!("iamodr-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();

    let diagnostic_result = execute_oauth_diagnostic(pg, &tenant_id, &run_kind, body).await;
    let (status, result_code, result_summary, redacted_result_json) = match diagnostic_result {
        Ok(summary) => (
            "succeeded",
            "succeeded",
            summary,
            json!({ "runKind": run_kind, "outcome": "succeeded" }),
        ),
        Err(error) => (
            "failed",
            "failed",
            error.clone(),
            json!({ "runKind": run_kind, "outcome": "failed", "error": error }),
        ),
    };

    let tenant_id_insert = tenant_id.clone();
    let integration_id_insert = integration_id.clone();
    let oauth_client_id_insert = oauth_client_id.clone();
    let surface_id_insert = surface_id.clone();
    let provider_code_insert = provider_code.clone();
    let run_kind_insert = run_kind.clone();
    let status_insert = status.to_owned();
    let result_code_insert = result_code.to_owned();
    let result_summary_insert = result_summary.clone();
    let redacted_result_json_insert = redacted_result_json.to_string();

    oauth_commit_create(
        state,
        ctx,
        pg,
        &id,
        &DIAGNOSTIC_RUNS,
        json!({ "runKind": run_kind }),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let integration_id = integration_id_insert.clone();
            let oauth_client_id = oauth_client_id_insert.clone();
            let surface_id = surface_id_insert.clone();
            let provider_code = provider_code_insert.clone();
            let run_kind = run_kind_insert.clone();
            let status = status_insert.clone();
            let result_code = result_code_insert.clone();
            let result_summary = result_summary_insert.clone();
            let redacted_result_json = redacted_result_json_insert.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_oauth_diagnostic_run \
                        (id, uuid, tenant_id, organization_id, integration_id, oauth_client_id, surface_id, provider_code, \
                         run_kind, status, started_at, finished_at, result_code, result_summary, redacted_result_json, created_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $11, $12, $13, $14, $11)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(integration_id)
                .bind(oauth_client_id)
                .bind(surface_id)
                .bind(&provider_code)
                .bind(&run_kind)
                .bind(&status)
                .bind(&now)
                .bind(&result_code)
                .bind(&result_summary)
                .bind(&redacted_result_json)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await
}

#[cfg(test)]
mod oauth_account_patch_tests {
    use super::*;

    #[test]
    fn custom_menu_requires_a_buttons_array_to_count_as_persisted() {
        assert!(persisted_custom_menu(&json!({})).is_none());
        assert!(persisted_custom_menu(&json!({ "customMenu": {} })).is_none());
        assert!(persisted_custom_menu(&json!({ "customMenu": { "buttons": null } })).is_none());
        assert!(persisted_custom_menu(&json!({ "customMenu": { "buttons": {} } })).is_none());
    }

    #[test]
    fn explicitly_saved_empty_custom_menu_remains_database_authority() {
        let config = json!({ "customMenu": { "buttons": [], "source": "database" } });
        let menu = persisted_custom_menu(&config).expect("saved empty menu");

        assert_eq!(menu.get("buttons"), Some(&json!([])));
    }

    #[test]
    fn persisted_menu_source_tracks_provider_synchronization_state() {
        assert_eq!(
            persisted_custom_menu_source(&json!({ "buttons": [], "source": "wechat" })),
            "wechat"
        );
        assert_eq!(
            persisted_custom_menu_source(&json!({ "buttons": [], "source": "database" })),
            "database"
        );
        assert_eq!(
            persisted_custom_menu_source(&json!({ "buttons": [] })),
            "database"
        );
    }

    #[test]
    fn access_mode_accepts_the_retired_operator_spelling_and_rejects_unknown_values() {
        assert_eq!(
            canonical_access_mode("self_managed_account"),
            Some("self_managed_account")
        );
        assert_eq!(
            canonical_access_mode("operator_authorized_account"),
            Some("operator_authorized_account")
        );
        assert_eq!(
            canonical_access_mode("operator_managed"),
            Some("operator_authorized_account")
        );
        assert_eq!(
            canonical_access_mode(" operator_managed "),
            Some("operator_authorized_account")
        );
        assert_eq!(canonical_access_mode(""), None);
        assert_eq!(canonical_access_mode("platform_managed"), None);
    }

    #[test]
    fn initial_menu_sync_merges_into_the_latest_account_config() {
        let synced = json!({ "buttons": [], "source": "wechat" });
        let InitialCustomMenuMerge::Imported { config, menu } = merge_initial_custom_menu(
            r#"{"webDomain":"new.example.com","domains":{"request":["api.example.com"]}}"#,
            synced.clone(),
        )
        .expect("valid provider config") else {
            panic!("missing menu should be imported");
        };

        assert_eq!(menu, synced);
        assert_eq!(config["webDomain"], "new.example.com");
        assert_eq!(config["domains"]["request"][0], "api.example.com");
    }

    #[test]
    fn initial_menu_sync_never_overwrites_a_concurrently_saved_draft() {
        let existing = json!({
            "buttons": [{ "name": "新草稿", "type": "click", "message": "NEW" }],
            "source": "database"
        });
        let config = json!({ "customMenu": existing, "webDomain": "example.com" }).to_string();
        let InitialCustomMenuMerge::Existing(menu) =
            merge_initial_custom_menu(&config, json!({ "buttons": [{ "name": "微信旧菜单" }] }))
                .expect("valid provider config")
        else {
            panic!("saved database menu must remain authoritative");
        };

        assert_eq!(menu["buttons"][0]["name"], "新草稿");
    }

    #[test]
    fn publish_metadata_merge_preserves_unrelated_concurrent_config() {
        let buttons = json!([{ "name": "菜单", "type": "click", "message": "KEY" }]);
        let config = json!({
            "webDomain": "changed.example.com",
            "customMenu": { "buttons": buttons, "updatedAt": "draft-time", "source": "database" }
        })
        .to_string();
        let PublishedCustomMenuMerge::Updated { config, menu } =
            merge_published_custom_menu(&config, &buttons, "publish-time")
                .expect("valid provider config")
        else {
            panic!("unchanged buttons should accept publish metadata");
        };

        assert_eq!(config["webDomain"], "changed.example.com");
        assert_eq!(menu["updatedAt"], "draft-time");
        assert_eq!(menu["publishedAt"], "publish-time");
        assert_eq!(menu["source"], "wechat");
    }

    #[test]
    fn publish_metadata_merge_detects_a_newer_concurrent_draft() {
        let published = json!([{ "name": "旧菜单", "type": "click", "message": "OLD" }]);
        let latest = json!([{ "name": "新菜单", "type": "click", "message": "NEW" }]);
        let config =
            json!({ "customMenu": { "buttons": latest, "source": "database" } }).to_string();
        let PublishedCustomMenuMerge::Superseded(menu) =
            merge_published_custom_menu(&config, &published, "publish-time")
                .expect("valid provider config")
        else {
            panic!("newer buttons must supersede publish metadata");
        };

        assert_eq!(menu["buttons"][0]["name"], "新菜单");
        assert!(menu.get("publishedAt").is_none());
    }

    #[test]
    fn custom_menu_versions_advance_and_keep_bounded_history() {
        let first = next_custom_menu(json!([]), "database", None, None);
        assert_eq!(custom_menu_version(&first), 1);
        let second = next_custom_menu(
            json!([{ "name": "A", "type": "click", "message": "A" }]),
            "database",
            None,
            Some(&first),
        );
        assert_eq!(custom_menu_version(&second), 2);
        let history = custom_menu_history(&second);
        assert_eq!(history.len(), 1);
        assert_eq!(custom_menu_version(&history[0]), 1);

        let mut current = second;
        for _ in 0..30 {
            current = next_custom_menu(json!([]), "database", None, Some(&current));
        }
        assert_eq!(
            custom_menu_history(&current).len(),
            CUSTOM_MENU_HISTORY_LIMIT
        );
    }

    #[test]
    fn custom_menu_context_exposes_the_live_version() {
        let menu = next_custom_menu(json!([]), "wechat", Some("published"), None);
        let context = custom_menu_context("Account", &menu, "wechat");
        assert_eq!(context["displayName"], "Account");
        assert_eq!(context["source"], "wechat");
        assert_eq!(context["version"], 1);
        assert_eq!(context["menu"]["version"], 1);
        assert_eq!(context["menu"]["publishedAt"], "published");
    }

    #[test]
    fn custom_menu_config_parser_rejects_corrupt_or_non_object_documents() {
        assert!(parse_custom_menu_account_config("not-json").is_err());
        assert!(parse_custom_menu_account_config("[]").is_err());
        assert!(parse_custom_menu_account_config("{}").is_ok());
    }

    #[test]
    fn application_binding_fields_are_allowlisted_for_oauth_integrations() {
        let assignments = collect_resource_patch_assignments(
            &json!({
                "appId": "runtime-app",
                "deploymentMode": "saas",
                "environment": "production",
            }),
            "iam_oauth_integration",
        );

        assert!(assignments.contains(&(
            "app_id".to_owned(),
            PatchValue::Text("runtime-app".to_owned())
        )));
        assert!(assignments.contains(&(
            "environment".to_owned(),
            PatchValue::Text("production".to_owned())
        )));
        assert!(assignments.contains(&(
            "deployment_mode".to_owned(),
            PatchValue::Text("saas".to_owned())
        )));
    }

    #[test]
    fn mini_program_surface_fields_are_allowlisted_without_secret_fields() {
        let assignments = collect_resource_patch_assignments(
            &json!({
                "miniProgramAppId": "wx-app-id",
                "miniProgramOriginalId": "gh_demo",
                "miniProgramEnvironment": "release",
                "secretValue": "must-not-be-collected",
            }),
            "iam_oauth_surface",
        );

        assert!(assignments.contains(&(
            "mini_program_app_id".to_owned(),
            PatchValue::Text("wx-app-id".to_owned())
        )));
        assert!(assignments.contains(&(
            "mini_program_original_id".to_owned(),
            PatchValue::Text("gh_demo".to_owned())
        )));
        assert!(assignments.contains(&(
            "mini_program_environment".to_owned(),
            PatchValue::Text("release".to_owned())
        )));
        assert!(!assignments.iter().any(|(field, value)| {
            field.contains("secret")
                || matches!(value, PatchValue::Text(text) if text.contains("must-not-be-collected"))
        }));
    }

    #[test]
    fn integration_redirect_uri_is_not_written_to_the_integration_row() {
        // `redirectUri` on an integration PATCH must not become an UPDATE
        // assignment on `iam_oauth_integration` — the table has no
        // `redirect_uri` column (it lives on `iam_oauth_surface`), so writing
        // it fails with "column does not exist" and surfaces as a masked 500.
        let assignments = collect_resource_patch_assignments(
            &json!({ "redirectUri": "https://login.example.com/callback" }),
            "iam_oauth_integration",
        );

        assert!(!assignments.iter().any(|(field, _)| field == "redirect_uri"));
    }

    #[test]
    fn surface_redirect_uri_remains_allowlisted() {
        let assignments = collect_resource_patch_assignments(
            &json!({ "redirectUri": "https://login.example.com/callback" }),
            "iam_oauth_surface",
        );

        assert!(assignments.contains(&(
            "redirect_uri".to_owned(),
            PatchValue::Text("https://login.example.com/callback".to_owned())
        )));
    }

    #[test]
    fn operational_resource_patch_ignores_enabled_field() {
        // `iam_oauth_operational_resource` has no `enabled` column; the admin
        // UI toggle must fall back to `status`, and the allowlist must never
        // produce an UPDATE assignment for `enabled` here.
        let assignments = collect_resource_patch_assignments(
            &json!({ "enabled": 1, "status": "inactive" }),
            "iam_oauth_operational_resource",
        );

        assert!(!assignments.iter().any(|(field, _)| field == "enabled"));
        assert!(
            assignments.contains(&("status".to_owned(), PatchValue::Text("inactive".to_owned())))
        );
    }

    #[test]
    fn integration_patch_ignores_status_fields_without_columns() {
        let assignments = collect_resource_patch_assignments(
            &json!({
                "authorizationStatus": "authorized",
                "verificationStatus": "verified",
                "enabled": 1,
            }),
            "iam_oauth_integration",
        );

        assert!(!assignments
            .iter()
            .any(|(field, _)| field == "authorization_status" || field == "verification_status"));
        assert!(assignments.contains(&("enabled".to_owned(), PatchValue::Int(1))));
    }

    #[test]
    fn resource_account_binding_conflicts_are_machine_distinguishable() {
        assert!(RESOURCE_ACCOUNT_CLIENT_BINDING_CONFLICT.contains("missing"));
        assert!(RESOURCE_ACCOUNT_IDENTITY_CONFLICT.contains("already exists"));
        assert!(INTEGRATION_CREDENTIAL_BINDING_CONFLICT.contains("exactly one"));
    }

    #[test]
    fn server_ips_normalization_trims_blanks_and_duplicates() {
        // `server_ips` is JSONB; the decoded document is normalized exactly like
        // the TEXT compatibility fallback so both paths answer the same array.
        let decoded = json!([" 1.2.3.4 ", "", "1.2.3.4", "5.6.7.8", 42, null]);
        assert_eq!(
            json!(["1.2.3.4", "5.6.7.8"]),
            normalize_server_ips_value(&decoded)
        );
        assert_eq!(
            json!(["9.9.9.9"]),
            normalize_server_ips_json(r#"["9.9.9.9", " 9.9.9.9 "]"#)
        );
        assert_eq!(json!([]), normalize_server_ips_json("not-json"));
        assert_eq!(
            json!([]),
            normalize_server_ips_value(&json!({ "ip": "1.2.3.4" }))
        );
    }
}

async fn create_surface(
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

    let integration_id = read_string_field(&body, &["integrationId", "integration_id"]);
    let oauth_client_id = read_string_field(&body, &["oauthClientId", "oauth_client_id"]);
    let surface_kind = read_string_field(&body, &["surfaceKind", "surface_kind"]);
    let surface_code = read_string_field(&body, &["surfaceCode", "surface_code"]);
    let display_name = read_string_field(&body, &["displayName", "display_name"]);
    let redirect_uri = read_string_field(&body, &["redirectUri", "redirect_uri"]);
    let callback_path = read_string_field(&body, &["callbackPath", "callback_path"]);
    let web_domain = read_string_field(&body, &["webDomain", "web_domain"]);
    let mini_program_app_id =
        read_string_field(&body, &["miniProgramAppId", "mini_program_app_id"]);
    let mini_program_original_id = read_string_field(
        &body,
        &["miniProgramOriginalId", "mini_program_original_id"],
    );
    let mini_program_environment = read_string_field(
        &body,
        &["miniProgramEnvironment", "mini_program_environment"],
    );
    let mini_program_release_channel = read_string_field(
        &body,
        &["miniProgramReleaseChannel", "mini_program_release_channel"],
    );
    let enabled = read_i32_field(&body, &["enabled"]).unwrap_or(0);
    if integration_id.as_deref().unwrap_or("").is_empty()
        || oauth_client_id.as_deref().unwrap_or("").is_empty()
        || surface_kind.as_deref().unwrap_or("").is_empty()
        || surface_code.as_deref().unwrap_or("").is_empty()
        || display_name.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_surface_invalid",
            "integrationId, oauthClientId, surfaceKind, surfaceCode, and displayName are required",
        );
    }

    let organization_id = organization_id_from_context(&ctx).unwrap_or_else(|| "0".to_owned());
    let id = format!("iamosurf-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let integration_id_value = integration_id.as_ref().expect("validated").clone();
    let oauth_client_id_value = oauth_client_id.as_ref().expect("validated").clone();
    let surface_kind_value = surface_kind.as_ref().expect("validated").clone();
    let surface_code_value = surface_code.as_ref().expect("validated").clone();
    let display_name_value = display_name.as_ref().expect("validated").clone();
    let tenant_id_insert = tenant_id.clone();

    oauth_commit_create(
        &state,
        &ctx,
        pg,
        &id,
        &SURFACES,
        json!({}),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let integration_id_value = integration_id_value.clone();
            let oauth_client_id_value = oauth_client_id_value.clone();
            let surface_kind_value = surface_kind_value.clone();
            let surface_code_value = surface_code_value.clone();
            let display_name_value = display_name_value.clone();
            let redirect_uri = redirect_uri.clone();
            let callback_path = callback_path.clone();
            let web_domain = web_domain.clone();
            let mini_program_app_id = mini_program_app_id.clone();
            let mini_program_original_id = mini_program_original_id.clone();
            let mini_program_environment = mini_program_environment.clone();
            let mini_program_release_channel = mini_program_release_channel.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_oauth_surface \
                        (id, uuid, tenant_id, organization_id, integration_id, oauth_client_id, surface_kind, surface_code, \
                         display_name, redirect_uri, callback_path, web_domain, mini_program_app_id, mini_program_original_id, \
                         mini_program_environment, mini_program_release_channel, redirect_validation_mode, pkce_mode, \
                         client_auth_method, enabled, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                             'strict', 'required', 'client_secret_post', $17, 'active', $18, $18)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&integration_id_value)
                .bind(&oauth_client_id_value)
                .bind(&surface_kind_value)
                .bind(&surface_code_value)
                .bind(&display_name_value)
                .bind(redirect_uri)
                .bind(callback_path)
                .bind(web_domain)
                .bind(mini_program_app_id)
                .bind(mini_program_original_id)
                .bind(mini_program_environment)
                .bind(mini_program_release_channel)
                .bind(enabled)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await
}

async fn create_flow_config(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    generic_integration_child_create(
        &state, &ctx, &body, "iamofc", &FLOW_CONFIGS, 4,
        "integrationId, oauthClientId, flowKind, and flowPurpose are required",
        "INSERT INTO iam_oauth_flow_config \
            (id, uuid, tenant_id, organization_id, integration_id, oauth_client_id, flow_kind, flow_purpose, \
             provider_session_key_retention_policy, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'none', 'active', $9, $9)",
        |body| {
            (
                read_string_field(body, &["integrationId", "integration_id"]),
                read_string_field(body, &["oauthClientId", "oauth_client_id"]),
                read_string_field(body, &["flowKind", "flow_kind"]),
                read_string_field(body, &["flowPurpose", "flow_purpose"]),
                None,
            )
        },
    )
    .await
}

async fn create_scope_profile(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    generic_integration_child_create(
        &state, &ctx, &body, "iamosp", &SCOPE_PROFILES, 5,
        "integrationId, providerCode, scopeProfileCode, displayName, and purpose are required",
        "INSERT INTO iam_oauth_scope_profile \
            (id, uuid, tenant_id, organization_id, integration_id, provider_code, scope_profile_code, display_name, purpose, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'active', $10, $10)",
        |body| {
            (
                read_string_field(body, &["integrationId", "integration_id"]),
                read_string_field(body, &["providerCode", "provider_code"]),
                read_string_field(body, &["scopeProfileCode", "scope_profile_code"]),
                read_string_field(body, &["displayName", "display_name"]),
                read_string_field(body, &["purpose"]),
            )
        },
    )
    .await
}

async fn create_claim_mapping(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    generic_integration_child_create(
        &state, &ctx, &body, "iamocm", &CLAIM_MAPPINGS, 5,
        "integrationId, providerCode, externalClaim, targetKind, and targetField are required",
        "INSERT INTO iam_oauth_claim_mapping \
            (id, uuid, tenant_id, organization_id, integration_id, provider_code, external_claim, target_kind, target_field, transform_kind, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'direct', 'active', $10, $10)",
        |body| {
            (
                read_string_field(body, &["integrationId", "integration_id"]),
                read_string_field(body, &["providerCode", "provider_code"]),
                read_string_field(body, &["externalClaim", "external_claim"]),
                read_string_field(body, &["targetKind", "target_kind"]),
                read_string_field(body, &["targetField", "target_field"]),
            )
        },
    )
    .await
}

async fn create_oauth_policy(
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

    let policy_code = read_string_field(&body, &["policyCode", "policy_code"]);
    let display_name = read_string_field(&body, &["displayName", "display_name"]);
    if policy_code.as_deref().unwrap_or("").is_empty()
        || display_name.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_policies_list_failed",
            "policyCode and displayName are required",
        );
    }

    let organization_id = organization_id_from_context(&ctx).unwrap_or_else(|| "0".to_owned());
    let integration_id = read_string_field(&body, &["integrationId", "integration_id"]);
    let id = format!("iamoop-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let policy_code_value = policy_code.as_ref().expect("validated").clone();
    let display_name_value = display_name.as_ref().expect("validated").clone();
    let tenant_id_insert = tenant_id.clone();

    oauth_commit_create(
        &state,
        &ctx,
        pg,
        &id,
        &OAUTH_POLICIES,
        json!({}),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let integration_id = integration_id.clone();
            let policy_code_value = policy_code_value.clone();
            let display_name_value = display_name_value.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_oauth_policy \
                        (id, uuid, tenant_id, organization_id, integration_id, policy_code, display_name, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, 'active', $8, $8)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(integration_id)
                .bind(&policy_code_value)
                .bind(&display_name_value)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await
}

async fn create_tenant_binding(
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

    let provider_code = read_string_field(&body, &["providerCode", "provider_code"]);
    let integration_id = read_string_field(&body, &["integrationId", "integration_id"]);
    let binding_kind = read_string_field(&body, &["bindingKind", "binding_kind"]);
    if provider_code.as_deref().unwrap_or("").is_empty()
        || integration_id.as_deref().unwrap_or("").is_empty()
        || binding_kind.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_tenant_bindings_list_failed",
            "providerCode, integrationId, and bindingKind are required",
        );
    }

    let organization_id = organization_id_from_context(&ctx).unwrap_or_else(|| "0".to_owned());
    let id = format!("iamotb-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let provider_code_value = provider_code.as_ref().expect("validated").clone();
    let integration_id_value = integration_id.as_ref().expect("validated").clone();
    let binding_kind_value = binding_kind.as_ref().expect("validated").clone();
    let tenant_id_insert = tenant_id.clone();

    oauth_commit_create(
        &state,
        &ctx,
        pg,
        &id,
        &TENANT_BINDINGS,
        json!({}),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let provider_code_value = provider_code_value.clone();
            let integration_id_value = integration_id_value.clone();
            let binding_kind_value = binding_kind_value.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_oauth_tenant_binding \
                        (id, uuid, tenant_id, organization_id, provider_code, integration_id, binding_kind, mapped_tenant_id, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $3, 'active', $8, $8)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&provider_code_value)
                .bind(&integration_id_value)
                .bind(&binding_kind_value)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await
}

async fn create_operator_platform(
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

    let integration_id = read_string_field(&body, &["integrationId", "integration_id"]);
    let provider_code = read_string_field(&body, &["providerCode", "provider_code"]);
    let platform_code = read_string_field(&body, &["platformCode", "platform_code"]);
    let display_name = read_string_field(&body, &["displayName", "display_name"]);
    let operator_mode = read_string_field(&body, &["operatorMode", "operator_mode"]);
    let provider_platform_id =
        read_string_field(&body, &["providerPlatformId", "provider_platform_id"]);
    if integration_id.as_deref().unwrap_or("").is_empty()
        || provider_code.as_deref().unwrap_or("").is_empty()
        || platform_code.as_deref().unwrap_or("").is_empty()
        || display_name.as_deref().unwrap_or("").is_empty()
        || operator_mode.as_deref().unwrap_or("").is_empty()
        || provider_platform_id.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_operator_platforms_list_failed",
            "integrationId, providerCode, platformCode, displayName, operatorMode, and providerPlatformId are required",
        );
    }

    let organization_id = organization_id_from_context(&ctx).unwrap_or_else(|| "0".to_owned());
    let id = format!("iamoopl-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let integration_id_value = integration_id.as_ref().expect("validated").clone();
    let provider_code_value = provider_code.as_ref().expect("validated").clone();
    let platform_code_value = platform_code.as_ref().expect("validated").clone();
    let display_name_value = display_name.as_ref().expect("validated").clone();
    let operator_mode_value = operator_mode.as_ref().expect("validated").clone();
    let provider_platform_id_value = provider_platform_id.as_ref().expect("validated").clone();
    let tenant_id_insert = tenant_id.clone();

    oauth_commit_create(
        &state,
        &ctx,
        pg,
        &id,
        &OPERATOR_PLATFORMS,
        json!({}),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let integration_id_value = integration_id_value.clone();
            let provider_code_value = provider_code_value.clone();
            let platform_code_value = platform_code_value.clone();
            let display_name_value = display_name_value.clone();
            let operator_mode_value = operator_mode_value.clone();
            let provider_platform_id_value = provider_platform_id_value.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_oauth_operator_platform \
                        (id, uuid, tenant_id, organization_id, integration_id, provider_code, platform_code, display_name, operator_mode, \
                         provider_platform_id, authorization_status, webhook_verify_status, ticket_secret_status, token_secret_status, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'pending', 'pending', 'missing', 'missing', 'active', $11, $11)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&integration_id_value)
                .bind(&provider_code_value)
                .bind(&platform_code_value)
                .bind(&display_name_value)
                .bind(&operator_mode_value)
                .bind(&provider_platform_id_value)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await
}

/// Canonical `iam_oauth_resource_account.access_mode` vocabulary (`D1`).
///
/// A channel is either caller-maintained (`self_managed_account`) or
/// operator-managed (`operator_authorized_account`). Older admin clients still
/// send the retired `operator_managed` spelling; it maps onto the authorized
/// mode here so the database stores exactly one vocabulary and the `access_mode`
/// CHECK constraint added by migration 0036 can hold.
fn canonical_access_mode(value: &str) -> Option<&'static str> {
    match value.trim() {
        "self_managed_account" => Some("self_managed_account"),
        "operator_authorized_account" | "operator_managed" => Some("operator_authorized_account"),
        _ => None,
    }
}

async fn create_resource_account(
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

    let integration_id = read_string_field(&body, &["integrationId", "integration_id"]);
    let provider_code = read_string_field(&body, &["providerCode", "provider_code"]);
    let resource_account_code =
        read_string_field(&body, &["resourceAccountCode", "resource_account_code"]);
    let resource_account_kind =
        read_string_field(&body, &["resourceAccountKind", "resource_account_kind"]);
    let display_name = read_string_field(&body, &["displayName", "display_name"]);
    let provider_account_id =
        read_string_field(&body, &["providerAccountId", "provider_account_id"]);
    let access_mode = read_string_field(&body, &["accessMode", "access_mode"]);
    let account_type = read_string_field(&body, &["providerAccountType", "provider_account_type"]);
    let original_id = read_string_field(
        &body,
        &["providerAccountOriginalId", "provider_account_original_id"],
    );
    let config = body.get("config").filter(|value| value.is_object());
    let notify_config = resource_account_notify_config(config);
    // Creating an account against a reused login integration mirrors the
    // account's enabled flag and web callback onto that integration/client/
    // surface in the same transaction, so quick setup does not need a second
    // integration PATCH before creating the account.
    let cascade_account_enabled = read_i32_field(&body, &["enabled"]);
    let cascade_account_redirect_uri = read_string_field(&body, &["redirectUri", "redirect_uri"])
        .or_else(|| {
            config.and_then(|config| read_string_field(config, &["redirectUri", "redirect_uri"]))
        });
    if integration_id.as_deref().unwrap_or("").is_empty()
        || provider_code.as_deref().unwrap_or("").is_empty()
        || resource_account_code.as_deref().unwrap_or("").is_empty()
        || resource_account_kind.as_deref().unwrap_or("").is_empty()
        || display_name.as_deref().unwrap_or("").is_empty()
        || provider_account_id.as_deref().unwrap_or("").is_empty()
        || access_mode.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_resource_account_invalid",
            "integrationId, providerCode, resourceAccountCode, resourceAccountKind, displayName, providerAccountId, and accessMode are required",
        );
    }

    let organization_id = match resolved_organization_scope_from_context(&ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let id = format!("iamora-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    // `enabled` is an INTEGER column; quick-setup creation carries the drawer
    // checkbox state so a newly added account honors "enable immediately".
    let enabled = read_i32_field(&body, &["enabled"]).unwrap_or(0);
    let integration_id_value = integration_id.as_ref().expect("validated").clone();
    let provider_code_value = provider_code.as_ref().expect("validated").clone();
    let resource_account_code_value = resource_account_code.as_ref().expect("validated").clone();
    let resource_account_kind_value = resource_account_kind.as_ref().expect("validated").clone();
    let access_mode_value =
        canonical_access_mode(access_mode.as_deref().unwrap_or_default()).map(str::to_owned);
    let Some(access_mode_value) = access_mode_value else {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_resource_account_invalid",
            "accessMode must be self_managed_account or operator_authorized_account (operator_managed is accepted as the retired spelling)",
        );
    };
    let display_name_value = display_name.as_ref().expect("validated").clone();
    let provider_account_id_value = provider_account_id.as_ref().expect("validated").clone();
    let config_value = config
        .map(|value| value.to_string())
        .unwrap_or_else(|| "{}".to_owned());
    let notify_config_insert = notify_config.clone();
    let tenant_id_insert = tenant_id.clone();
    let cascade_account_redirect_uri_insert = cascade_account_redirect_uri.clone();

    oauth_commit_create(
        &state,
        &ctx,
        pg,
        &id,
        &RESOURCE_ACCOUNTS,
        json!({}),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let integration_id_value = integration_id_value.clone();
            let provider_code_value = provider_code_value.clone();
            let resource_account_code_value = resource_account_code_value.clone();
            let resource_account_kind_value = resource_account_kind_value.clone();
            let access_mode_value = access_mode_value.clone();
            let display_name_value = display_name_value.clone();
            let provider_account_id_value = provider_account_id_value.clone();
            let config_value = config_value.clone();
            let notify_config_value = notify_config_insert.clone();
            let cascade_account_redirect_uri_value = cascade_account_redirect_uri_insert.clone();
            let now = now.clone();
            let enabled_value = enabled;
            let cascade_account_enabled_value = cascade_account_enabled;
            let account_type_value = account_type.clone();
            let original_id_value = original_id.clone();

                sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
                    .bind(format!(
                        "iam_oauth_resource_account:{tenant_id}:{organization_id}:{provider_code_value}:{provider_account_id_value}"
                    ))
                    .execute(&mut **tx)
                    .await?;

                let integration = sqlx::query(
                    "SELECT provider_code FROM iam_oauth_integration \
                     WHERE tenant_id = $1 AND organization_id = $3 AND id = $2 FOR SHARE",
                )
                .bind(&tenant_id)
                .bind(&integration_id_value)
                .bind(&organization_id)
                .fetch_optional(&mut **tx)
                .await?;
                let Some(integration) = integration else {
                    return Err(sqlx::Error::Protocol(
                        RESOURCE_ACCOUNT_INTEGRATION_NOT_FOUND.to_string(),
                    ));
                };
                if integration.get::<String, _>(0) != provider_code_value {
                    return Err(sqlx::Error::Protocol(
                        RESOURCE_ACCOUNT_CLIENT_BINDING_CONFLICT.to_string(),
                    ));
                }
                let client_binding = resolve_resource_account_client_binding_tx(
                    &mut **tx,
                    &tenant_id,
                    &organization_id,
                    &integration_id_value,
                    &provider_code_value,
                    &provider_account_id_value,
                    None,
                )
                .await?;
                let ResourceAccountClientBinding::Bound {
                    client_id: oauth_client_id,
                    ..
                } = client_binding
                else {
                    return Err(sqlx::Error::Protocol(
                        RESOURCE_ACCOUNT_CLIENT_BINDING_CONFLICT.to_string(),
                    ));
                };
                let duplicate_exists = sqlx::query_scalar::<_, String>(
                    "SELECT id FROM iam_oauth_resource_account \
                     WHERE tenant_id = $1 AND organization_id = $4 \
                       AND provider_code = $2 AND provider_account_id = $3 \
                     LIMIT 1 FOR SHARE",
                )
                .bind(&tenant_id)
                .bind(&provider_code_value)
                .bind(&provider_account_id_value)
                .bind(&organization_id)
                .fetch_optional(&mut **tx)
                .await?
                .is_some();
                if duplicate_exists {
                    return Err(sqlx::Error::Protocol(
                        RESOURCE_ACCOUNT_IDENTITY_CONFLICT.to_string(),
                    ));
                }

                sqlx::query(
                    "INSERT INTO iam_oauth_resource_account \
                        (id, uuid, tenant_id, organization_id, integration_id, oauth_client_id, provider_code, resource_account_code, resource_account_kind, \
                         access_mode, display_name, provider_account_id, provider_account_type, provider_account_original_id, verification_status, \
                         authorization_status, self_managed_config_status, operator_authorization_status, webhook_verify_status, domain_verify_status, \
                         provider_config_json, enabled, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, 'pending', 'pending', 'missing', 'pending', 'pending', 'pending', $15, $16, 'active', $17, $17)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&integration_id_value)
                .bind(&oauth_client_id)
                .bind(&provider_code_value)
                .bind(&resource_account_code_value)
                .bind(&resource_account_kind_value)
                .bind(&access_mode_value)
                .bind(&display_name_value)
                .bind(&provider_account_id_value)
                .bind(account_type_value)
                .bind(original_id_value)
                .bind(&config_value)
                .bind(enabled_value)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())?;
                if let Some(enabled) = cascade_account_enabled_value {
                    sqlx::query(
                        "UPDATE iam_oauth_integration SET enabled = $1, updated_at = $2 \
                         WHERE tenant_id = $3 AND organization_id = $5 AND id = $4",
                    )
                    .bind(enabled)
                    .bind(&now)
                    .bind(&tenant_id)
                    .bind(&integration_id_value)
                    .bind(&organization_id)
                    .execute(&mut **tx)
                    .await?;
                    sqlx::query(
                        "UPDATE iam_oauth_client SET enabled = $1, updated_at = $2 \
                         WHERE tenant_id = $3 AND organization_id = $5 AND integration_id = $4",
                    )
                    .bind(enabled)
                    .bind(&now)
                    .bind(&tenant_id)
                    .bind(&integration_id_value)
                    .bind(&organization_id)
                    .execute(&mut **tx)
                    .await?;
                    sqlx::query(
                        "UPDATE iam_oauth_surface SET enabled = $1, updated_at = $2 \
                         WHERE tenant_id = $3 AND organization_id = $5 AND integration_id = $4",
                    )
                    .bind(enabled)
                    .bind(&now)
                    .bind(&tenant_id)
                    .bind(&integration_id_value)
                    .bind(&organization_id)
                    .execute(&mut **tx)
                    .await?;
                }
                if let Some(redirect_uri) = cascade_account_redirect_uri_value.as_deref() {
                    sqlx::query(
                        "UPDATE iam_oauth_surface SET redirect_uri = $1, updated_at = $2 \
                         WHERE tenant_id = $3 AND organization_id = $5 \
                           AND integration_id = $4 AND surface_kind = 'web'",
                    )
                    .bind(redirect_uri)
                    .bind(&now)
                    .bind(&tenant_id)
                    .bind(&integration_id_value)
                    .bind(&organization_id)
                    .execute(&mut **tx)
                    .await?;
                }
                if let Some(notify) = notify_config_value.as_ref() {
                    upsert_resource_account_notify_webhook_tx(
                        &mut **tx,
                        &tenant_id,
                        &organization_id,
                        &insert_id,
                        &integration_id_value,
                        &provider_code_value,
                        &display_name_value,
                        notify,
                        &now,
                    )
                    .await?;
                }
                Ok(())
            }),
    )
    .await
}

async fn create_resource_authorization(
    State(state): State<BackendIamState>,
    ctx: WebRequestContext,
    Json(body): Json<Value>,
) -> Response {
    generic_integration_child_create(
        &state, &ctx, &body, "iamorau", &RESOURCE_AUTHORIZATIONS, 4,
        "integrationId, resourceAccountId, providerCode, and authorizationMode are required",
        "INSERT INTO iam_oauth_resource_authorization \
            (id, uuid, tenant_id, organization_id, integration_id, resource_account_id, provider_code, authorization_mode, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending', $9, $9)",
        |body| {
            (
                read_string_field(body, &["integrationId", "integration_id"]),
                read_string_field(body, &["resourceAccountId", "resource_account_id"]),
                read_string_field(body, &["providerCode", "provider_code"]),
                read_string_field(body, &["authorizationMode", "authorization_mode"]),
                None,
            )
        },
    )
    .await
}

async fn create_webhook_config(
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

    let integration_id = read_string_field(&body, &["integrationId", "integration_id"]);
    let provider_code = read_string_field(&body, &["providerCode", "provider_code"]);
    let webhook_code = read_string_field(&body, &["webhookCode", "webhook_code"]);
    let webhook_kind = read_string_field(&body, &["webhookKind", "webhook_kind"]);
    let callback_url = read_string_field(&body, &["callbackUrl", "callback_url"]);
    let display_name = read_string_field(&body, &["displayName", "display_name"]);
    // Optional link to the resource account this webhook receives events for
    // (official-account message pushes); the scan-login settings surface joins
    // webhook rows to accounts through this column.
    let resource_account_id =
        read_string_field(&body, &["resourceAccountId", "resource_account_id"]);
    // Configuration-completeness status for the push token and AES key; the
    // quick-setup save marks them configured when the operator filled both.
    let verification_token_status = read_string_field(
        &body,
        &["verificationTokenStatus", "verification_token_status"],
    )
    .unwrap_or_else(|| "missing".to_owned());
    let encoding_aes_key_status =
        read_string_field(&body, &["encodingAesKeyStatus", "encoding_aes_key_status"])
            .unwrap_or_else(|| "missing".to_owned());
    if integration_id.as_deref().unwrap_or("").is_empty()
        || provider_code.as_deref().unwrap_or("").is_empty()
        || webhook_code.as_deref().unwrap_or("").is_empty()
        || webhook_kind.as_deref().unwrap_or("").is_empty()
        || callback_url.as_deref().unwrap_or("").is_empty()
        || display_name.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_webhook_config_invalid",
            "integrationId, providerCode, webhookCode, webhookKind, callbackUrl, and displayName are required",
        );
    }

    let organization_id = organization_id_from_context(&ctx).unwrap_or_else(|| "0".to_owned());
    let id = format!("iamowh-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let callback_url = callback_url.expect("validated");
    let callback_url_hash = sdkwork_iam_bootstrap::hash_secret_ref(&callback_url);
    let callback_public_id = format!("cb-{}", Uuid::new_v4());
    let integration_id_value = integration_id.as_ref().expect("validated").clone();
    let provider_code_value = provider_code.as_ref().expect("validated").clone();
    let webhook_code_value = webhook_code.as_ref().expect("validated").clone();
    let webhook_kind_value = webhook_kind.as_ref().expect("validated").clone();
    let display_name_value = display_name.as_ref().expect("validated").clone();
    let callback_url_value = callback_url.clone();
    let tenant_id_insert = tenant_id.clone();

    oauth_commit_create(
        &state,
        &ctx,
        pg,
        &id,
        &WEBHOOK_CONFIGS,
        json!({}),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let integration_id_value = integration_id_value.clone();
            let provider_code_value = provider_code_value.clone();
            let webhook_code_value = webhook_code_value.clone();
            let webhook_kind_value = webhook_kind_value.clone();
            let display_name_value = display_name_value.clone();
            let callback_url_value = callback_url_value.clone();
            let callback_url_hash = callback_url_hash.clone();
            let callback_public_id = callback_public_id.clone();
            let resource_account_id = resource_account_id.clone();
            let verification_token_status = verification_token_status.clone();
            let encoding_aes_key_status = encoding_aes_key_status.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_oauth_webhook_config \
                        (id, uuid, tenant_id, organization_id, integration_id, resource_account_id, provider_code, webhook_code, webhook_kind, display_name, \
                         callback_url, callback_url_hash, callback_public_id, verification_token_status, encoding_aes_key_status, \
                         encryption_mode, message_handling_mode, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, 'plain', 'ack_only', 'active', $16, $16)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&integration_id_value)
                .bind(resource_account_id)
                .bind(&provider_code_value)
                .bind(&webhook_code_value)
                .bind(&webhook_kind_value)
                .bind(&display_name_value)
                .bind(&callback_url_value)
                .bind(&callback_url_hash)
                .bind(&callback_public_id)
                .bind(&verification_token_status)
                .bind(&encoding_aes_key_status)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await
}

async fn create_operational_resource(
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

    let integration_id = read_string_field(&body, &["integrationId", "integration_id"]);
    let resource_account_id =
        read_string_field(&body, &["resourceAccountId", "resource_account_id"]);
    let provider_code = read_string_field(&body, &["providerCode", "provider_code"]);
    let resource_kind = read_string_field(&body, &["resourceKind", "resource_kind"]);
    let resource_code = read_string_field(&body, &["resourceCode", "resource_code"]);
    let display_name = read_string_field(&body, &["displayName", "display_name"]);
    if integration_id.as_deref().unwrap_or("").is_empty()
        || resource_account_id.as_deref().unwrap_or("").is_empty()
        || provider_code.as_deref().unwrap_or("").is_empty()
        || resource_kind.as_deref().unwrap_or("").is_empty()
        || resource_code.as_deref().unwrap_or("").is_empty()
        || display_name.as_deref().unwrap_or("").is_empty()
    {
        return appbase_error(
            StatusCode::BAD_REQUEST,
            "iam_oauth_operational_resource_invalid",
            "integrationId, resourceAccountId, providerCode, resourceKind, resourceCode, and displayName are required",
        );
    }

    let organization_id = organization_id_from_context(&ctx).unwrap_or_else(|| "0".to_owned());
    let id = format!("iamoor-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let integration_id_value = integration_id.as_ref().expect("validated").clone();
    let resource_account_id_value = resource_account_id.as_ref().expect("validated").clone();
    let provider_code_value = provider_code.as_ref().expect("validated").clone();
    let resource_kind_value = resource_kind.as_ref().expect("validated").clone();
    let resource_code_value = resource_code.as_ref().expect("validated").clone();
    let display_name_value = display_name.as_ref().expect("validated").clone();
    let tenant_id_insert = tenant_id.clone();

    oauth_commit_create(
        &state,
        &ctx,
        pg,
        &id,
        &OPERATIONAL_RESOURCES,
        json!({}),
        |tx| Box::pin(async move {
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let integration_id_value = integration_id_value.clone();
            let resource_account_id_value = resource_account_id_value.clone();
            let provider_code_value = provider_code_value.clone();
            let resource_kind_value = resource_kind_value.clone();
            let resource_code_value = resource_code_value.clone();
            let display_name_value = display_name_value.clone();
            let now = now.clone();
            
                sqlx::query(
                    "INSERT INTO iam_oauth_operational_resource \
                        (id, uuid, tenant_id, organization_id, integration_id, resource_account_id, provider_code, resource_kind, \
                         resource_code, display_name, sync_mode, publish_status, status, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'manual', 'draft', 'active', $11, $11)",
                )
                .bind(&insert_id)
                .bind(Uuid::new_v4().to_string())
                .bind(&tenant_id)
                .bind(&organization_id)
                .bind(&integration_id_value)
                .bind(&resource_account_id_value)
                .bind(&provider_code_value)
                .bind(&resource_kind_value)
                .bind(&resource_code_value)
                .bind(&display_name_value)
                .bind(&now)
                .execute(&mut **tx)
                .await
                .map(|_| ())
            }),
    )
    .await
}

async fn generic_integration_child_create<F>(
    state: &BackendIamState,
    ctx: &WebRequestContext,
    body: &Value,
    id_prefix: &str,
    spec: &TenantResourceSpec,
    required_count: usize,
    validation_message: &str,
    sql: &str,
    read_fields: F,
) -> Response
where
    F: Fn(
        &Value,
    ) -> (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ),
{
    let Ok(pg) = postgres_pool_or_error(state) else {
        return postgres_pool_or_error(state).err().expect("error response");
    };
    let Ok(tenant_id) = tenant_id_from_context(ctx) else {
        return tenant_id_from_context(ctx).err().expect("error response");
    };

    let values = {
        let (f1, f2, f3, f4, f5) = read_fields(body);
        [f1, f2, f3, f4, f5]
    };
    if values
        .iter()
        .take(required_count)
        .any(|value| value.as_deref().is_none_or(str::is_empty))
    {
        return appbase_error(StatusCode::BAD_REQUEST, spec.list_error, validation_message);
    }

    let (f1, f2, f3, f4, f5) = (
        values[0].clone(),
        values[1].clone(),
        values[2].clone(),
        values[3].clone(),
        values[4].clone(),
    );
    let organization_id = organization_id_from_context(ctx).unwrap_or_else(|| "0".to_owned());
    let integration_id = read_string_field(body, &["integrationId", "integration_id"]);
    let id = format!("{id_prefix}-{}", Uuid::new_v4());
    let insert_id = id.clone();
    let now = Utc::now().to_rfc3339();
    let sql_owned = sql.to_owned();
    let tenant_id_insert = tenant_id.clone();

    oauth_commit_create(state, ctx, pg, &id, spec, json!({}), |tx| {
        Box::pin(async move {
            let sql = sql_owned.clone();
            let tenant_id = tenant_id_insert.clone();
            let organization_id = organization_id.clone();
            let integration_id = integration_id.clone();
            let f1 = f1.clone();
            let f2 = f2.clone();
            let f3 = f3.clone();
            let f4 = f4.clone();
            let f5 = f5.clone();
            let now = now.clone();

            match sql.as_str() {
                s if s.contains("iam_oauth_scope_profile") => {
                    sqlx::query(sqlx::AssertSqlSafe(s))
                        .bind(&insert_id)
                        .bind(Uuid::new_v4().to_string())
                        .bind(&tenant_id)
                        .bind(&organization_id)
                        .bind(integration_id.as_ref().or(f1.as_ref()).expect("validated"))
                        .bind(f2.as_ref().expect("validated"))
                        .bind(f3.as_ref().expect("validated"))
                        .bind(f4.as_ref().expect("validated"))
                        .bind(f5.as_ref().expect("validated"))
                        .bind(&now)
                        .execute(&mut **tx)
                        .await
                }
                s if s.contains("iam_oauth_claim_mapping") => {
                    sqlx::query(sqlx::AssertSqlSafe(s))
                        .bind(&insert_id)
                        .bind(Uuid::new_v4().to_string())
                        .bind(&tenant_id)
                        .bind(&organization_id)
                        .bind(f1.as_ref().expect("validated"))
                        .bind(f2.as_ref().expect("validated"))
                        .bind(f3.as_ref().expect("validated"))
                        .bind(f4.as_ref().expect("validated"))
                        .bind(f5.as_ref().expect("validated"))
                        .bind(&now)
                        .execute(&mut **tx)
                        .await
                }
                _ => {
                    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                        .bind(&insert_id)
                        .bind(Uuid::new_v4().to_string())
                        .bind(&tenant_id)
                        .bind(&organization_id)
                        .bind(f1.as_ref().expect("validated"))
                        .bind(f2.as_ref().expect("validated"))
                        .bind(f3.as_ref().expect("validated"))
                        .bind(f4.as_ref().or(f5.as_ref()).expect("validated"))
                        .bind(&now)
                        .execute(&mut **tx)
                        .await
                }
            }
            .map(|_| ())
        })
    })
    .await
}

// ── Scan login settings & previews ─────────────────────────────────

/// Loads the scan-login configuration JSON for a tenant:
/// - `enabled`: tenant-level master switch for the whole QR surface
/// - `urlLogin`: H5 mobile login URL mode settings
/// - `defaultQrMode`: login page QR mode (`auto` = first enabled registry mode)
/// - `modes`: ordered scan-login mode registry (official_account / url /
///   provider:<code> entries with enabled + sortOrder + displayName)
/// - `officialAccounts`: wechat official accounts with QR login state and
///   message-callback (webhook) status for follow-to-login
async fn scan_login_settings_json(pg: &PgPool, tenant_id: &str) -> Result<Value, String> {
    let config_row = sqlx::query(
        "SELECT h5_login_origin, url_login_enabled, default_qr_mode, modes_json, scan_login_enabled, server_ips \
         FROM iam_oauth_scan_login_config WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(pg)
    .await
    .map_err(|error| format!("load scan login config failed: {error}"))?;
    let (
        h5_login_origin,
        url_login_enabled,
        default_qr_mode,
        modes_json,
        scan_login_enabled,
        server_ips,
    ) = match config_row {
        Some(row) => {
            let origin: String = row.get(0);
            let enabled: i32 = row.get(1);
            let mode: String = row.get(2);
            let modes: String = row.get(3);
            let scan_enabled: i32 = row.get(4);
            (
                origin,
                enabled != 0,
                mode,
                modes,
                scan_enabled != 0,
                decode_server_ips(&row, 5),
            )
        }
        None => (
            String::new(),
            true,
            "auto".to_string(),
            "[]".to_string(),
            true,
            json!([]),
        ),
    };
    let modes = serde_json::from_str::<Value>(&normalize_scan_login_modes_json(&modes_json))
        .unwrap_or_else(|_| json!([]));

    let accounts = sqlx::query(
        "SELECT ra.id, ra.display_name, ra.enabled, ra.qr_default_enabled, ra.verification_status, \
                ra.integration_id, \
                c.provider_client_id, \
                w.callback_url, w.verification_token_status, w.encoding_aes_key_status, \
                w.enabled AS webhook_enabled, w.callback_public_id, \
                ra.access_mode, ra.maintainer_user_id \
         FROM iam_oauth_resource_account ra \
         LEFT JOIN iam_oauth_client c \
           ON c.tenant_id = ra.tenant_id AND c.integration_id = ra.integration_id \
          AND c.id = ra.oauth_client_id AND c.provider_code = ra.provider_code \
          AND c.provider_client_id = ra.provider_account_id \
          AND c.enabled = 1 AND c.status = 'active' \
         LEFT JOIN LATERAL ( \
           SELECT w.callback_url, w.verification_token_status, w.encoding_aes_key_status, \
                  w.enabled, w.callback_public_id \
           FROM iam_oauth_webhook_config w \
           WHERE w.tenant_id = ra.tenant_id AND w.resource_account_id = ra.id \
             AND w.status = 'active' AND w.webhook_kind = 'message_push' \
           ORDER BY w.created_at DESC, w.id DESC \
           LIMIT 1 \
         ) w ON TRUE \
         WHERE ra.tenant_id = $1 AND ra.provider_code = 'wechat' \
           AND ra.resource_account_kind = 'official_account' \
           -- Scan login renders a WeChat parameterized QR (qrcode/create),
           -- which WeChat only grants to certified service accounts, so only
           -- service-type accounts can participate in scan login.
           AND ra.provider_account_type = 'service' \
         ORDER BY ra.display_name, ra.id",
    )
    .bind(tenant_id)
    .fetch_all(pg)
    .await
    .map_err(|error| format!("list official accounts for scan login failed: {error}"))?;

    let official_accounts: Vec<Value> = accounts
        .iter()
        .map(|row| {
            let id: String = row.get(0);
            let display_name: String = row.get(1);
            let enabled: i32 = row.get(2);
            let qr_login_enabled: i32 = row.get(3);
            let verification_status: String = row.get(4);
            let integration_id: String = row.get(5);
            let app_id: Option<String> = row.get(6);
            let callback_url: Option<String> = row.get(7);
            let verification_token_status: Option<String> = row.get(8);
            let encoding_aes_key_status: Option<String> = row.get(9);
            let webhook_enabled: Option<i32> = row.get(10);
            let callback_public_id: Option<String> = row.get(11);
            // Self-service channels are listed so an operator can see and
            // diagnose them, but the row carries its management mode and
            // maintainer so the console can label it as caller-maintained.
            let access_mode: String = row.get(12);
            let maintainer_user_id: Option<String> = row.get(13);
            json!({
                "accessMode": access_mode,
                "accountId": id,
                "appId": app_id,
                "displayName": display_name,
                "enabled": enabled != 0,
                "integrationId": integration_id,
                "maintainerUserId": maintainer_user_id,
                "qrLoginEnabled": qr_login_enabled != 0,
                "verificationStatus": verification_status,
                "webhook": {
                    "callbackPublicId": callback_public_id,
                    "callbackUrl": callback_url,
                    "enabled": webhook_enabled.map(|value| value != 0).unwrap_or(false),
                    "encodingAesKeyStatus": encoding_aes_key_status,
                    "verificationTokenStatus": verification_token_status,
                },
            })
        })
        .collect();

    let mini_programs = match sqlx::query(
        "SELECT ra.id, ra.display_name, ra.enabled, ra.qr_default_enabled, ra.verification_status, \
                ra.integration_id, c.provider_client_id, ra.access_mode, ra.maintainer_user_id \
         FROM iam_oauth_resource_account ra \
         LEFT JOIN iam_oauth_client c \
           ON c.tenant_id = ra.tenant_id AND c.integration_id = ra.integration_id \
          AND c.id = ra.oauth_client_id AND c.provider_code = ra.provider_code \
          AND c.provider_client_id = ra.provider_account_id \
          AND c.enabled = 1 AND c.status = 'active' \
         WHERE ra.tenant_id = $1 AND ra.provider_code = 'wechat_mini_program' \
           AND ra.resource_account_kind = 'mini_program' \
         ORDER BY ra.display_name, ra.id",
    )
    .bind(tenant_id)
    .fetch_all(pg)
    .await
    {
        Ok(rows) => rows
            .iter()
            .map(|row| {
                let access_mode: String = row.get(7);
                let maintainer_user_id: Option<String> = row.get(8);
                json!({
                    "accessMode": access_mode,
                    "accountId": row.get::<String, _>(0),
                    "appId": row.get::<Option<String>, _>(6),
                    "displayName": row.get::<String, _>(1),
                    "enabled": row.get::<i32, _>(2) != 0,
                    "integrationId": row.get::<String, _>(5),
                    "maintainerUserId": maintainer_user_id,
                    "qrLoginEnabled": row.get::<i32, _>(3) != 0,
                    "verificationStatus": row.get::<String, _>(4),
                })
            })
            .collect::<Vec<_>>(),
        Err(error) => {
            return Err(format!("list mini programs for scan login failed: {error}"));
        }
    };

    Ok(json!({
        "defaultQrMode": default_qr_mode,
        "enabled": scan_login_enabled,
        "miniPrograms": mini_programs,
        "modes": modes,
        "officialAccounts": official_accounts,
        "serverIps": server_ips,
        "urlLogin": {
            "enabled": url_login_enabled,
            "h5LoginOrigin": h5_login_origin,
        },
    }))
}

/// Decodes the stored server-IP allowlist from its JSONB column.
///
/// Migration `0037_iam_official_account_server_ips` declares
/// `iam_oauth_scan_login_config.server_ips` as JSONB, so reading it as
/// `String` panics inside sqlx (`String/TEXT` is not compatible with `JSONB`).
/// The web framework turns that panic into a `50301` for every
/// `iam.oauth.scanLoginSettings.retrieve` call, so this helper is the single
/// decode point: JSON first, TEXT as the compatibility fallback for a
/// deployment that has not applied migration 0037 yet.
fn decode_server_ips(row: &sqlx::postgres::PgRow, index: usize) -> Value {
    if let Ok(sqlx::types::Json(value)) = row.try_get::<sqlx::types::Json<Value>, _>(index) {
        return normalize_server_ips_value(&value);
    }
    if let Ok(text) = row.try_get::<String, _>(index) {
        return normalize_server_ips_json(&text);
    }
    json!([])
}

/// Normalizes the stored server-IP allowlist document into a string array.
fn normalize_server_ips_json(value: &str) -> Value {
    let parsed = serde_json::from_str::<Value>(value).unwrap_or_else(|_| json!([]));
    normalize_server_ips_value(&parsed)
}

/// Drops blank entries and duplicates from a decoded server-IP allowlist.
fn normalize_server_ips_value(value: &Value) -> Value {
    let Some(entries) = value.as_array() else {
        return json!([]);
    };
    let mut seen = std::collections::HashSet::new();
    let ips = entries
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .filter(|entry| seen.insert((*entry).to_string()))
        .map(|entry| json!(entry))
        .collect::<Vec<_>>();
    Value::Array(ips)
}

async fn retrieve_scan_login_settings(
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
    match scan_login_settings_json(pg, &tenant_id).await {
        Ok(settings) => appbase_ok(settings),
        Err(error) => {
            internal_handler_error("iam_oauth_scan_login_settings_retrieve_failed", error)
        }
    }
}

async fn update_scan_login_settings(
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

    let existing = match sqlx::query(
        "SELECT h5_login_origin, url_login_enabled, default_qr_mode, modes_json, scan_login_enabled, server_ips \
         FROM iam_oauth_scan_login_config WHERE tenant_id = $1",
    )
    .bind(&tenant_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => {
            return internal_handler_error("iam_oauth_scan_login_settings_update_failed", error);
        }
    };
    let (
        mut h5_login_origin,
        mut url_login_enabled,
        mut default_qr_mode,
        mut modes_json,
        mut scan_login_enabled,
        mut server_ips,
    ) = match existing {
        Some(row) => {
            let origin: String = row.get(0);
            let enabled: i32 = row.get(1);
            let mode: String = row.get(2);
            let modes: String = row.get(3);
            let scan_enabled: i32 = row.get(4);
            (
                origin,
                enabled != 0,
                mode,
                modes,
                scan_enabled != 0,
                decode_server_ips(&row, 5),
            )
        }
        None => (
            String::new(),
            true,
            "auto".to_string(),
            "[]".to_string(),
            true,
            json!([]),
        ),
    };

    if let Some(value) = read_i32_field(&body, &["enabled"]) {
        scan_login_enabled = value != 0;
    }
    if let Some(url_login) = body.get("urlLogin") {
        if let Some(value) = read_string_field(url_login, &["h5LoginOrigin", "h5_login_origin"]) {
            h5_login_origin = value.trim().to_string();
        }
        if let Some(value) = read_i32_field(url_login, &["enabled"]) {
            url_login_enabled = value != 0;
        }
    }
    if let Some(mode) = read_string_field(&body, &["defaultQrMode", "default_qr_mode"]) {
        let trimmed = mode.trim();
        default_qr_mode = if trimmed.is_empty() {
            "auto".to_string()
        } else {
            trimmed.to_string()
        };
    }
    if let Some(modes_value) = body.get("modes") {
        modes_json = normalize_scan_login_modes_json(&modes_value.to_string());
    }
    if let Some(server_ips_value) = body.get("serverIps") {
        server_ips = normalize_server_ips_value(server_ips_value);
    }

    let now = Utc::now().to_rfc3339();
    match sqlx::query(
        "INSERT INTO iam_oauth_scan_login_config \
         (tenant_id, h5_login_origin, url_login_enabled, default_qr_mode, modes_json, scan_login_enabled, server_ips, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (tenant_id) DO UPDATE SET \
           h5_login_origin = EXCLUDED.h5_login_origin, \
           url_login_enabled = EXCLUDED.url_login_enabled, \
           default_qr_mode = EXCLUDED.default_qr_mode, \
           modes_json = EXCLUDED.modes_json, \
           scan_login_enabled = EXCLUDED.scan_login_enabled, \
           server_ips = EXCLUDED.server_ips, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(&tenant_id)
    .bind(&h5_login_origin)
    .bind(if url_login_enabled { 1 } else { 0 })
    .bind(&default_qr_mode)
    .bind(&modes_json)
    .bind(if scan_login_enabled { 1 } else { 0 })
    // `server_ips` is JSONB (migration 0037); binding a `String` here fails the
    // write the same way the retrieve path used to panic on the read.
    .bind(sqlx::types::Json(server_ips))
    .bind(&now)
    .execute(pg)
    .await
    {
        Ok(_) => {}
        Err(error) => {
            return internal_handler_error("iam_oauth_scan_login_settings_update_failed", error);
        }
    };

    match scan_login_settings_json(pg, &tenant_id).await {
        Ok(settings) => appbase_ok(settings),
        Err(error) => internal_handler_error("iam_oauth_scan_login_settings_update_failed", error),
    }
}

/// Generates an admin preview QR for a scan-login mode without creating a
/// pollable login session:
/// - `official_account`: WeChat parameterized temp QR of the chosen account
/// - `provider:<code>`: third-party OAuth authorization URL
/// - `url`: QR content is the H5 mobile login page URL
async fn create_scan_login_preview(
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

    let qr_mode = match read_string_field(&body, &["qrMode", "qr_mode"]) {
        Some(mode) => mode.trim().to_string(),
        None => "url".to_string(),
    };

    if qr_mode == "app" {
        let scheme = read_string_field(&body, &["appScheme", "app_scheme"])
            .unwrap_or_else(|| "sdkwork-auth".to_string());
        let scheme = scheme.trim().trim_end_matches("://").trim_end_matches(':');
        let scene = sdkwork_iam_web_adapter::generate_wechat_mp_scene("qrpreview");
        return appbase_ok(json!({
            "expireSeconds": 300,
            "qrCode": Value::Null,
            "qrContent": format!(
                "{}://auth/qr?session_key={}&purpose=login&scan_source=app&scan_token=preview",
                if scheme.is_empty() { "sdkwork-auth" } else { scheme },
                urlencoding::encode(&scene),
            ),
            "qrMode": "app",
        }));
    }

    if qr_mode == "deeplink" {
        let h5_login_origin = match resolve_h5_login_origin(pg, &tenant_id).await {
            Ok(origin) => origin,
            Err(error) => return error,
        };
        let scene = sdkwork_iam_web_adapter::generate_wechat_mp_scene("qrpreview");
        return appbase_ok(json!({
            "expireSeconds": 300,
            "qrCode": Value::Null,
            "qrContent": format!(
                "{h5_login_origin}/auth/qr/{}?session_key={}&purpose=login&scan_source=app",
                urlencoding::encode(&scene),
                urlencoding::encode(&scene),
            ),
            "qrMode": "deeplink",
        }));
    }

    if qr_mode == "official_account_oauth" {
        let h5_login_origin = match resolve_h5_login_origin(pg, &tenant_id).await {
            Ok(origin) => origin,
            Err(error) => return error,
        };
        let scene = sdkwork_iam_web_adapter::generate_wechat_mp_scene("qrpreview");
        let account_id = read_string_field(&body, &["accountId", "account_id"]);
        let scope = read_string_field(&body, &["oauthScope", "oauth_scope"])
            .filter(|value| matches!(value.as_str(), "base" | "userinfo"))
            .unwrap_or_else(|| "userinfo".to_string());
        let mut qr_content = format!(
            "{h5_login_origin}/auth/login?session_key={}&purpose=login&scan_source=qr&scan_token=preview&mode=official_account_oauth&oauth_scope={scope}",
            urlencoding::encode(&scene),
        );
        if let Some(account_id) = account_id
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            qr_content.push_str("&oauth_account_id=");
            qr_content.push_str(&urlencoding::encode(&account_id));
        }
        return appbase_ok(json!({
            "expireSeconds": 300,
            "qrCode": Value::Null,
            "qrContent": qr_content,
            "qrMode": "official_account_oauth",
        }));
    }

    if qr_mode == "mini_program_code" || qr_mode == "mini_program_url" {
        let account_id = read_string_field(&body, &["accountId", "account_id"]);
        let row = match sqlx::query(
            "SELECT ra.id \
             FROM iam_oauth_resource_account ra \
             JOIN iam_oauth_integration i \
               ON i.id = ra.integration_id AND i.tenant_id = ra.tenant_id \
              AND i.enabled = 1 AND i.status = 'active' \
             WHERE ra.tenant_id = $1 AND ra.provider_code = 'wechat_mini_program' \
               AND ra.resource_account_kind = 'mini_program' \
               AND ra.enabled = 1 AND ra.status = 'active' \
               AND ($2::text IS NULL OR ra.id = $2) \
             ORDER BY ra.updated_at DESC LIMIT 1",
        )
        .bind(&tenant_id)
        .bind(account_id.as_deref())
        .fetch_optional(pg)
        .await
        {
            Ok(row) => row,
            Err(error) => {
                return internal_handler_error("iam_oauth_scan_login_preview_failed", error);
            }
        };
        let Some(row) = row else {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_mini_program_qr_unavailable",
                "WeChat mini program scan login is not configured; select an enabled mini program account first",
            );
        };
        let resource_account_id: String = row.get(0);
        let context = match sdkwork_iam_web_adapter::load_oauth_resource_account_exchange_context(
            pg,
            &tenant_id,
            &resource_account_id,
        )
        .await
        {
            Ok(Some(context)) => context,
            Ok(None) => {
                return appbase_error(
                    StatusCode::CONFLICT,
                    "iam_oauth_mini_program_qr_unavailable",
                    "WeChat mini program integration is not configured",
                );
            }
            Err(error) => {
                return internal_handler_error("iam_oauth_scan_login_preview_failed", error);
            }
        };
        let configured_page = read_string_field(&body, &["pagePath", "page_path"])
            .unwrap_or_else(|| "pages/login/index".to_string());
        let page_path = configured_page
            .split('?')
            .next()
            .unwrap_or(configured_page.as_str())
            .trim_start_matches('/')
            .to_string();
        let env_version = read_string_field(&body, &["envVersion", "env_version"]);
        if qr_mode == "mini_program_code" {
            // getwxacodeunlimit rejects a query string on `page` and limits
            // `scene` to 32 visible characters, so the preview mirrors the
            // production shape: `<L|R><sessionKey>` in scene, bare page path.
            let preview_id = format!("sdkwork-qr-{}", &Uuid::new_v4().simple().to_string()[..20]);
            let scene = format!("L{preview_id}");
            match sdkwork_iam_web_adapter::create_wechat_mini_program_code(
                pg,
                &context.provider_client_id,
                &context.client_secret,
                &scene,
                &page_path,
                env_version.as_deref(),
            )
            .await
            {
                Ok(code) => {
                    return appbase_ok(json!({
                        "expireSeconds": 300,
                        "qrCode": code.image_data_url,
                        "qrContent": code.image_data_url,
                        "qrMode": "mini_program_code",
                    }));
                }
                Err(error) => {
                    return appbase_error(
                        StatusCode::BAD_GATEWAY,
                        "iam_oauth_mini_program_qr_unavailable",
                        &error,
                    );
                }
            }
        }
        let scene = sdkwork_iam_web_adapter::generate_wechat_mp_scene("qrpreview");
        let query = format!(
            "session_key={}&scan_token=preview&purpose=login",
            urlencoding::encode(&scene),
        );
        match sdkwork_iam_web_adapter::create_wechat_mini_program_url_link(
            pg,
            &context.provider_client_id,
            &context.client_secret,
            &page_path,
            &query,
            env_version.as_deref(),
        )
        .await
        {
            Ok(link) => {
                return appbase_ok(json!({
                    "expireSeconds": 300,
                    "qrCode": Value::Null,
                    "qrContent": link.url_link,
                    "qrMode": "mini_program_url",
                }));
            }
            Err(error) => {
                return appbase_error(
                    StatusCode::BAD_GATEWAY,
                    "iam_oauth_mini_program_qr_unavailable",
                    &error,
                );
            }
        }
    }

    if qr_mode == "official_account" {
        let account_id = read_string_field(&body, &["accountId", "account_id"]);
        let row = match sqlx::query(
            "SELECT ra.id, ra.integration_id, ra.oauth_client_id, ra.provider_account_id \
             FROM iam_oauth_resource_account ra \
             WHERE ra.tenant_id = $1 AND ra.provider_code = 'wechat' \
               AND ra.resource_account_kind = 'official_account' \
               -- Scan login renders a WeChat parameterized QR, which only
               -- certified service accounts are allowed to create.
               AND ra.provider_account_type = 'service' \
               AND ra.enabled = 1 AND ra.status = 'active' \
               AND ($2::text IS NULL OR ra.id = $2) \
               AND ($2::text IS NOT NULL OR ra.qr_default_enabled = 1) \
               -- Implicit selection (no explicit account) never promotes a
               -- self-service channel into the tenant login QR.
               AND ($2::text IS NOT NULL OR ra.access_mode <> 'self_managed_account') \
             ORDER BY ra.updated_at DESC LIMIT 1",
        )
        .bind(&tenant_id)
        .bind(account_id)
        .fetch_optional(pg)
        .await
        {
            Ok(value) => value,
            Err(error) => {
                return internal_handler_error("iam_oauth_scan_login_preview_failed", error);
            }
        };
        let Some(row) = row else {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_official_account_qr_unavailable",
                "official account scan login is not configured; enable an official account first",
            );
        };
        let selected_account_id: String = row.get(0);
        let integration_id: String = row.get(1);
        let oauth_client_id: Option<String> = row.get(2);
        let provider_account_id: String = row.get(3);
        let exchange = match load_resource_account_exchange_context(
            pg,
            &ctx,
            &tenant_id,
            &selected_account_id,
            &integration_id,
            "wechat",
            &provider_account_id,
            oauth_client_id.as_deref(),
        )
        .await
        {
            Ok(Some(exchange)) => exchange,
            Ok(None) => {
                return appbase_error(
                    StatusCode::CONFLICT,
                    "iam_oauth_official_account_qr_unavailable",
                    "official account integration is not configured",
                );
            }
            Err(error) => {
                return internal_handler_error("iam_oauth_scan_login_preview_failed", error);
            }
        };
        let scene = sdkwork_iam_web_adapter::generate_wechat_mp_scene("qrpreview");
        let qr = match sdkwork_iam_web_adapter::create_wechat_mp_temp_qr_code(
            pg,
            &exchange.provider_client_id,
            &exchange.client_secret,
            &scene,
            300,
        )
        .await
        {
            Ok(value) => value,
            Err(error) => {
                return internal_handler_error("iam_oauth_scan_login_preview_failed", error);
            }
        };
        return appbase_ok(json!({
            "expireSeconds": qr.expire_seconds,
            "qrCode": qr.image_url,
            "qrContent": qr.image_url,
            "qrMode": "official_account",
        }));
    }

    // Provider mode: the QR content is the provider's OAuth authorization
    // URL; scanning opens it on the phone and the provider redirects to the
    // H5 callback screen (parameter format mirrors app-api oauth_login).
    if let Some(provider_code) = qr_mode.strip_prefix("provider:") {
        let provider_code = provider_code.trim();
        let Some(normalized) =
            sdkwork_iam_web_adapter::normalize_oauth_provider_code(provider_code)
        else {
            return appbase_error(
                StatusCode::BAD_REQUEST,
                "iam_oauth_scan_login_provider_invalid",
                "provider scan login requires a valid provider code",
            );
        };
        let row = match sqlx::query(
            "SELECT c.provider_client_id, \
                    COALESCE(c.authorization_endpoint_override, cat.authorization_endpoint), \
                    cat.default_scopes_json \
             FROM iam_oauth_integration i \
             JOIN iam_oauth_client c ON c.integration_id = i.id AND c.enabled = 1 AND c.status = 'active' \
             LEFT JOIN iam_oauth_provider_catalog cat \
               ON cat.provider_code = i.provider_code AND cat.status = 'active' \
             WHERE i.tenant_id = $1 AND i.provider_code = $2 \
               AND i.enabled = 1 AND i.status = 'active' \
             LIMIT 1",
        )
        .bind(&tenant_id)
        .bind(&normalized)
        .fetch_optional(pg)
        .await
        {
            Ok(value) => value,
            Err(error) => {
                return internal_handler_error("iam_oauth_scan_login_preview_failed", error);
            }
        };
        let Some(row) = row else {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_scan_login_provider_not_configured",
                "provider scan login requires an enabled integration and client",
            );
        };
        let client_id: String = row.get(0);
        let authorization_endpoint: Option<String> = row.get(1);
        let default_scopes_json: String = row.get(2);
        let Some(authorization_endpoint) = authorization_endpoint
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .or_else(|| {
                sdkwork_iam_web_adapter::builtin_authorization_endpoint(&normalized)
                    .map(str::to_string)
            })
        else {
            return appbase_error(
                StatusCode::CONFLICT,
                "iam_oauth_scan_login_provider_not_configured",
                "OAuth provider is missing authorization endpoint",
            );
        };
        let scope = serde_json::from_str::<Vec<String>>(&default_scopes_json)
            .unwrap_or_else(|_| sdkwork_iam_web_adapter::builtin_default_scopes(&normalized))
            .join(" ");

        let h5_login_origin = match resolve_h5_login_origin(pg, &tenant_id).await {
            Ok(origin) => origin,
            Err(error) => return error,
        };
        let scene = sdkwork_iam_web_adapter::generate_wechat_mp_scene("qrpreview");
        let redirect_uri = format!("{h5_login_origin}/oauth/callback");
        let oauth_state = format!("p:{normalized}:{scene}");
        let client_id_parameter = match normalized.as_str() {
            "wechat" | "wechat_open" => "appid",
            "douyin" | "tiktok" => "client_key",
            _ => "client_id",
        };
        let mut params = vec![
            ("response_type".to_string(), "code".to_string()),
            (client_id_parameter.to_string(), client_id),
            ("redirect_uri".to_string(), redirect_uri),
            ("state".to_string(), oauth_state),
        ];
        if !scope.is_empty() {
            params.push(("scope".to_string(), scope));
        }
        let mut qr_content = append_query_parameters(&authorization_endpoint, &params);
        if normalized == "wechat" {
            qr_content.push_str("#wechat_redirect");
        }
        return appbase_ok(json!({
            "expireSeconds": 300,
            "qrCode": Value::Null,
            "qrContent": qr_content,
            "qrMode": "provider",
        }));
    }

    // URL mode: H5 login page origin from settings, env override, or error.
    let h5_login_origin = match resolve_h5_login_origin(pg, &tenant_id).await {
        Ok(origin) => origin,
        Err(error) => return error,
    };
    let scene = sdkwork_iam_web_adapter::generate_wechat_mp_scene("qrpreview");
    let qr_content = format!(
        "{h5_login_origin}/auth/login?session_key={}&purpose=login&scan_source=qr",
        scene
    );
    appbase_ok(json!({
        "expireSeconds": 300,
        "qrCode": Value::Null,
        "qrContent": qr_content,
        "qrMode": "url",
    }))
}

/// Resolves the H5 login origin for scan-login previews: tenant config row,
/// env override, or an error response when unconfigured.
async fn resolve_h5_login_origin(pg: &PgPool, tenant_id: &str) -> Result<String, Response> {
    let config_row = match sqlx::query(
        "SELECT h5_login_origin FROM iam_oauth_scan_login_config WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(pg)
    .await
    {
        Ok(value) => value,
        Err(error) => {
            return Err(internal_handler_error(
                "iam_oauth_scan_login_preview_failed",
                error,
            ));
        }
    };
    let mut h5_login_origin = config_row
        .as_ref()
        .map(|row| row.get::<String, _>(0))
        .unwrap_or_default();
    if h5_login_origin.trim().is_empty() {
        h5_login_origin = std::env::var("SDKWORK_IAM_H5_LOGIN_ORIGIN")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_default();
    }
    let h5_login_origin = h5_login_origin.trim().trim_end_matches('/').to_string();
    if h5_login_origin.is_empty() {
        return Err(appbase_error(
            StatusCode::CONFLICT,
            "iam_oauth_h5_login_origin_missing",
            "H5 login page origin is not configured; set the H5 login URL first",
        ));
    }
    Ok(h5_login_origin)
}

/// Appends query parameters to a URL with percent encoding (mirrors the
/// app-api oauth_login builder so previews match the login page exactly).
fn append_query_parameters(url: &str, params: &[(String, String)]) -> String {
    let mut result = url.to_string();
    let mut separator = if result.contains('?') { '&' } else { '?' };
    for (key, value) in params {
        result.push(separator);
        result.push_str(&urlencoding::encode(key));
        result.push('=');
        result.push_str(&urlencoding::encode(value));
        separator = '&';
    }
    result
}

/// Normalizes a `modes` JSON document into the stored registry string.
/// Invalid entries (unknown kinds, provider modes without a provider code)
/// are dropped; ordering is preserved.
fn normalize_scan_login_modes_json(raw: &str) -> String {
    let value = match serde_json::from_str::<Value>(raw) {
        Ok(value) => value,
        Err(_) => return "[]".to_string(),
    };
    let Some(entries) = value.as_array() else {
        return "[]".to_string();
    };
    let normalized = entries
        .iter()
        .filter_map(|entry| {
            let entry = entry.as_object()?;
            let mode = entry.get("mode").and_then(Value::as_str)?.trim();
            if !matches!(
                mode,
                "official_account"
                    | "url"
                    | "provider"
                    | "app"
                    | "deeplink"
                    | "official_account_oauth"
                    | "mini_program_code"
                    | "mini_program_url"
            ) {
                return None;
            }
            let provider_code = entry
                .get("providerCode")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty());
            if mode == "provider" && provider_code.is_none() {
                return None;
            }
            let mut clean = serde_json::Map::new();
            clean.insert("mode".to_string(), json!(mode));
            if let Some(provider_code) = provider_code {
                clean.insert("providerCode".to_string(), json!(provider_code));
            }
            // The QR-mode value the login page sends to
            // `deviceAuthorizations.create`; mirrored from app-api
            // `scan_login_mode_to_json`.
            clean.insert(
                "qrMode".to_string(),
                json!(match (mode, provider_code) {
                    ("provider", Some(code)) => format!("provider:{code}"),
                    _ => mode.to_string(),
                }),
            );
            if let Some(enabled) = entry.get("enabled").and_then(Value::as_bool) {
                clean.insert("enabled".to_string(), json!(enabled));
            }
            if let Some(sort_order) = entry.get("sortOrder").and_then(Value::as_i64) {
                clean.insert("sortOrder".to_string(), json!(sort_order));
            }
            if let Some(display_name) = entry
                .get("displayName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                clean.insert("displayName".to_string(), json!(display_name));
            }
            for (field, aliases) in [
                ("accountId", &["accountId", "account_id"][..]),
                ("appScheme", &["appScheme", "app_scheme"][..]),
                ("envVersion", &["envVersion", "env_version"][..]),
                ("oauthScope", &["oauthScope", "oauth_scope"][..]),
                ("pagePath", &["pagePath", "page_path"][..]),
            ] {
                let value = aliases
                    .iter()
                    .find_map(|key| entry.get(*key).and_then(Value::as_str))
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                if let Some(value) = value {
                    clean.insert(field.to_string(), json!(value));
                }
            }
            Some(Value::Object(clean))
        })
        .collect::<Vec<_>>();
    serde_json::to_string(&normalized).unwrap_or_else(|_| "[]".to_string())
}

/// Database-backed regression for the JSONB `server_ips` read.
///
/// `iam_oauth_scan_login_config.server_ips` is JSONB (migration
/// `0037_iam_official_account_server_ips`); reading it as `String` panicked
/// inside sqlx, and the web framework turned that panic into `503 / 50301` for
/// every admin console load. Skips when no PostgreSQL is reachable so the
/// workspace unit-test run stays portable.
#[cfg(test)]
mod scan_login_settings_json_tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn reads_the_jsonb_server_ips_column_without_panicking() {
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
                eprintln!("SKIP reads_the_jsonb_server_ips_column_without_panicking: {error}");
                return;
            }
        };

        let tenant_id = sdkwork_iam_bootstrap::DEFAULT_IAM_TENANT_ID;
        let previous: Option<String> = sqlx::query_scalar(
            "SELECT server_ips::text FROM iam_oauth_scan_login_config WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_optional(&pool)
        .await
        .expect("read previous server_ips");

        sqlx::query(
            r#"INSERT INTO iam_oauth_scan_login_config
               (tenant_id, h5_login_origin, url_login_enabled, default_qr_mode, modes_json,
                scan_login_enabled, server_ips, updated_at)
               VALUES ($1, '', 1, 'auto', '[]', 1,
                       '["1.2.3.4", " 5.6.7.8 ", "1.2.3.4", ""]'::jsonb, 'seed')
               ON CONFLICT (tenant_id) DO UPDATE SET
                 scan_login_enabled = EXCLUDED.scan_login_enabled,
                 server_ips = EXCLUDED.server_ips"#,
        )
        .bind(tenant_id)
        .execute(&pool)
        .await
        .expect("seed JSONB server_ips row");

        let settings = scan_login_settings_json(&pool, tenant_id)
            .await
            .expect("scan-login settings must decode the JSONB allowlist");
        assert_eq!(
            json!(["1.2.3.4", "5.6.7.8"]),
            settings["serverIps"],
            "JSONB server_ips must be trimmed and deduplicated"
        );
        assert_eq!(json!(true), settings["enabled"]);

        match previous {
            Some(server_ips) => {
                sqlx::query(
                    "UPDATE iam_oauth_scan_login_config SET server_ips = $2::jsonb \
                     WHERE tenant_id = $1",
                )
                .bind(tenant_id)
                .bind(server_ips)
                .execute(&pool)
                .await
                .expect("restore previous server_ips");
            }
            None => {
                sqlx::query("DELETE FROM iam_oauth_scan_login_config WHERE tenant_id = $1")
                    .bind(tenant_id)
                    .execute(&pool)
                    .await
                    .expect("remove seeded scan-login settings row");
            }
        }
        pool.close().await;
    }
}

#[cfg(test)]
mod oauth_connection_detail_tests {
    use super::*;

    #[test]
    fn normalizes_operator_web_auth_domains() {
        assert_eq!(
            normalize_official_domain("App.Example.COM"),
            Some("app.example.com".to_string())
        );
        assert_eq!(
            normalize_official_domain("https://app.example.com/oauth"),
            Some("app.example.com".to_string())
        );
        assert_eq!(
            normalize_official_domain(" app.example.com:8443 "),
            Some("app.example.com".to_string())
        );
        assert_eq!(normalize_official_domain("   "), None);
        assert_eq!(normalize_official_domain("bad domain"), None);
    }
}
