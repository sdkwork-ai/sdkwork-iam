//! Backend-api mutation audit writers (SECURITY_SPEC §4).

use std::future::Future;
use std::pin::Pin;

use sdkwork_web_core::{WebEnvironment, WebRequestContext};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};

use crate::handlers::{
    actor_user_id_from_context, organization_id_from_context, tenant_id_from_context,
};

type TxMutationFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, sqlx::Error>> + Send + 'a>>;

pub(crate) async fn retry_postgres_transaction<T, F, Fut>(operation: F) -> Result<T, sqlx::Error>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, sqlx::Error>>,
{
    retry_postgres_transaction_result(operation, is_retryable_postgres_error).await
}

pub(crate) async fn retry_postgres_transaction_result<T, E, F, Fut>(
    mut operation: F,
    retryable: impl Fn(&E) -> bool,
) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let mut backoff_ms = 10_u64;
    for attempt in 0..=3 {
        match operation().await {
            Ok(value) => return Ok(value),
            Err(error) if retryable(&error) && attempt < 3 => {
                tokio::time::sleep(std::time::Duration::from_millis(backoff_ms)).await;
                backoff_ms *= 2;
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!("transaction retry loop returns on success or the final error")
}

fn is_retryable_postgres_error(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .is_some_and(|code| matches!(code.as_ref(), "40001" | "40P01"))
}

pub(crate) async fn execute_conditional_mutation_with_audit_typed<T, F>(
    pg: &PgPool,
    ctx: &WebRequestContext,
    action: &str,
    resource_type: &str,
    resource_id: String,
    detail: Value,
    mutate: F,
    should_audit: impl FnOnce(&T) -> bool,
) -> Result<T, sqlx::Error>
where
    F: for<'a> FnOnce(&'a mut Transaction<'_, Postgres>) -> TxMutationFuture<'a, T>,
{
    let mut tx = pg.begin().await?;
    let outcome = mutate(&mut tx).await?;
    if should_audit(&outcome) {
        record_backend_mutation_audit_tx(
            &mut *tx,
            ctx,
            action,
            resource_type,
            &resource_id,
            detail,
        )
        .await
        .map_err(sqlx::Error::Protocol)?;
    }
    tx.commit().await?;
    Ok(outcome)
}

pub(crate) async fn execute_mutation_with_audit<T, F>(
    pg: &PgPool,
    ctx: &WebRequestContext,
    action: &str,
    resource_type: &str,
    resource_id: String,
    detail: Value,
    mutate: F,
) -> Result<T, String>
where
    F: for<'a> FnOnce(&'a mut Transaction<'_, Postgres>) -> TxMutationFuture<'a, T>,
{
    let mut tx = pg.begin().await.map_err(|error| error.to_string())?;
    let outcome = mutate(&mut tx).await.map_err(|error| error.to_string())?;
    record_backend_mutation_audit_with_executor(
        &mut *tx,
        ctx,
        action,
        resource_type,
        &resource_id,
        detail,
    )
    .await?;
    tx.commit().await.map_err(|error| error.to_string())?;
    Ok(outcome)
}

pub(crate) async fn execute_conditional_mutation_with_audit<T, F>(
    pg: &PgPool,
    ctx: &WebRequestContext,
    action: &str,
    resource_type: &str,
    resource_id: String,
    detail: Value,
    mutate: F,
    should_audit: impl FnOnce(&T) -> bool,
) -> Result<T, String>
where
    F: for<'a> FnOnce(&'a mut Transaction<'_, Postgres>) -> TxMutationFuture<'a, T>,
{
    let mut tx = pg.begin().await.map_err(|error| error.to_string())?;
    let outcome = mutate(&mut tx).await.map_err(|error| error.to_string())?;
    if should_audit(&outcome) {
        record_backend_mutation_audit_with_executor(
            &mut *tx,
            ctx,
            action,
            resource_type,
            &resource_id,
            detail,
        )
        .await?;
    }
    tx.commit().await.map_err(|error| error.to_string())?;
    Ok(outcome)
}

pub(crate) async fn directory_create_with_audit<F>(
    pg: &PgPool,
    ctx: &WebRequestContext,
    table: &str,
    resource_id: String,
    detail: Value,
    insert: F,
) -> Result<(), String>
where
    F: for<'a> FnOnce(&'a mut Transaction<'_, Postgres>) -> TxMutationFuture<'a, ()>,
{
    execute_mutation_with_audit(
        pg,
        ctx,
        &format!("{table}.create"),
        table,
        resource_id,
        detail,
        insert,
    )
    .await
}

/// Same transaction and audit contract as [`directory_create_with_audit`], but
/// the database error stays typed.
///
/// Stringifying loses the SQLSTATE and index name, so a caller that must tell a
/// reportable duplicate-key clash (HTTP 409) from an internal failure has to
/// keep the `sqlx::Error`. The audit writer's own diagnostics are carried as
/// [`sqlx::Error::Protocol`].
pub(crate) async fn directory_create_with_audit_typed<F>(
    pg: &PgPool,
    ctx: &WebRequestContext,
    table: &str,
    resource_id: String,
    detail: Value,
    insert: F,
) -> Result<(), sqlx::Error>
where
    F: for<'a> FnOnce(&'a mut Transaction<'_, Postgres>) -> TxMutationFuture<'a, ()>,
{
    execute_conditional_mutation_with_audit_typed(
        pg,
        ctx,
        &format!("{table}.create"),
        table,
        resource_id,
        detail,
        insert,
        |_| true,
    )
    .await
}

pub(crate) async fn record_backend_mutation_audit_tx<'e, E>(
    executor: E,
    ctx: &WebRequestContext,
    action: &str,
    resource_type: &str,
    resource_id: &str,
    detail: Value,
) -> Result<(), String>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    record_backend_mutation_audit_with_executor(
        executor,
        ctx,
        action,
        resource_type,
        resource_id,
        detail,
    )
    .await
}

async fn record_backend_mutation_audit_with_executor<'e, E>(
    executor: E,
    ctx: &WebRequestContext,
    action: &str,
    resource_type: &str,
    resource_id: &str,
    detail: Value,
) -> Result<(), String>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let Ok(tenant_id) = tenant_id_from_context(ctx) else {
        tracing::warn!(
            action = %action,
            resource_type = %resource_type,
            resource_id = %resource_id,
            request_id = %ctx.request_id.0,
            "backend mutation audit skipped: tenant context missing"
        );
        return Ok(());
    };
    let environment = backend_environment_label(ctx);
    sdkwork_iam_web_adapter::record_audit_event_tx(
        executor,
        &tenant_id,
        organization_id_from_context(ctx).as_deref(),
        actor_user_id_from_context(ctx).as_deref(),
        action,
        resource_type,
        Some(resource_id),
        Some(ctx.request_id.0.as_str()),
        &environment,
        detail,
    )
    .await
    .map_err(|error| {
        tracing::error!(
            %error,
            tenant_id = %tenant_id,
            action = %action,
            resource_type = %resource_type,
            resource_id = %resource_id,
            "backend mutation audit write failed"
        );
        error
    })
}

fn backend_environment_label(ctx: &WebRequestContext) -> String {
    let label = ctx
        .principal()
        .map(|principal| match principal.app.environment {
            WebEnvironment::Dev => "dev",
            WebEnvironment::Test => "test",
            WebEnvironment::Prod => "prod",
        })
        .unwrap_or("prod");
    sdkwork_iam_web_adapter::backend_environment_from_context(Some(label))
}
