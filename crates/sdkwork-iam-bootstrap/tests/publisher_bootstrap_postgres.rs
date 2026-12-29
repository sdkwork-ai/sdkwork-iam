//! Focused Postgres coverage for the canonical `publisher` deployment account.
//!
//! Each test provisions an isolated schema from the committed baseline, runs the real
//! module-catalog materialization, and then exercises the publisher bootstrap / deployment
//! account path. `SDKWORK_IAM_APP_ROOT` points at a throwaway copy of `iam/` so the
//! materialization lock artifact never rewrites the tracked repository file.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use argon2::password_hash::{PasswordHash, PasswordVerifier};
use argon2::Argon2;
use sdkwork_iam_bootstrap::{
    deployment_account_descriptors, ensure_postgres_bootstrap_publisher_user,
    ensure_postgres_deployment_account, iam_baseline_postgres_sql,
    resolve_bootstrap_publisher_password_from_env, resolve_deployment_account, standard_role_id,
    BootstrapPublisherUserOutcome, DeploymentAccountBinding, DeploymentAccountCreateOutcome,
    APP_PUBLISHER_ROLE_CODE, SDKWORK_IAM_BOOTSTRAP_PASSWORD_ENV,
    SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV, SDKWORK_IAM_CONTENT_OPERATOR_PASSWORD_ENV,
    SDKWORK_IAM_DEVELOPER_PASSWORD_ENV, SDKWORK_IAM_FINANCE_PASSWORD_ENV,
    SDKWORK_IAM_MANAGER_PASSWORD_ENV, SDKWORK_IAM_OPEN_DEVELOPER_PASSWORD_ENV,
    SDKWORK_IAM_OPS_PASSWORD_ENV, SDKWORK_IAM_PUBLISHER_PASSWORD_ENV,
    SDKWORK_IAM_SUPER_ADMIN_PASSWORD_ENV,
};
use sqlx::postgres::PgConnectOptions;
use sqlx::PgPool;

static SCHEMA_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static TEST_LOCK: Mutex<()> = Mutex::new(());

const TENANT: &str = "100001";
const PUBLISHER_USER_ID: &str = "4";

fn database_url() -> String {
    std::env::var("SDKWORK_DATABASE_TEST_POSTGRES_URL")
        .or_else(|_| std::env::var("SDKWORK_DATABASE_URL"))
        .unwrap_or_else(|_| {
            "postgresql://sdkwork_ai_dev:sdkworkdev123@127.0.0.1:5432/sdkwork_ai_dev".to_owned()
        })
}

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_dir_all(source: &Path, target: &Path) {
    std::fs::create_dir_all(target).expect("create temp catalog directory");
    for entry in std::fs::read_dir(source).expect("read temp catalog source") {
        let entry = entry.expect("read temp catalog entry");
        let target_path = target.join(entry.file_name());
        if entry.file_type().expect("temp catalog file type").is_dir() {
            copy_dir_all(&entry.path(), &target_path);
        } else {
            std::fs::copy(entry.path(), &target_path).expect("copy temp catalog file");
        }
    }
}

struct TempCatalogRoot(PathBuf);

impl TempCatalogRoot {
    fn create() -> Self {
        let sequence = SCHEMA_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "sdkwork-iam-publisher-test-{}-{sequence}",
            std::process::id()
        ));
        copy_dir_all(&repository_root().join("iam"), &path.join("iam"));
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempCatalogRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct IsolatedSchema {
    admin: PgPool,
    pool: PgPool,
    name: String,
}

impl IsolatedSchema {
    async fn create() -> Self {
        let url = database_url();
        let sequence = SCHEMA_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let name = format!(
            "iam_publisher_bootstrap_{}_{}",
            std::process::id(),
            sequence
        );
        let admin = PgPool::connect(url.trim())
            .await
            .expect("connect test database");
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {name}")))
            .execute(&admin)
            .await
            .expect("create isolated schema");
        let options = PgConnectOptions::from_str(url.trim())
            .expect("parse database URL")
            .options([("search_path", name.as_str())]);
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .expect("connect isolated schema");
        sqlx::raw_sql(iam_baseline_postgres_sql())
            .execute(&pool)
            .await
            .expect("apply committed IAM baseline");
        Self { admin, pool, name }
    }

    async fn cleanup(self) {
        drop(self.pool);
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP SCHEMA IF EXISTS {} CASCADE",
            self.name
        )))
        .execute(&self.admin)
        .await
        .expect("drop isolated schema");
    }
}

async fn materialize_catalog(
    pool: &PgPool,
    root: &TempCatalogRoot,
) -> sdkwork_iam_module_registry::MaterializeReport {
    sdkwork_iam_module_registry::materialize_postgres_catalog(
        pool,
        Some(root.path()),
        "operational",
    )
    .await
    .expect("materialize IAM module catalog")
}

fn clear_publisher_password() {
    std::env::remove_var(SDKWORK_IAM_PUBLISHER_PASSWORD_ENV);
}

fn set_foreign_password_envs() {
    std::env::set_var(
        SDKWORK_IAM_SUPER_ADMIN_PASSWORD_ENV,
        "foreign-super-admin-secret",
    );
    std::env::set_var(
        SDKWORK_IAM_BOOTSTRAP_PASSWORD_ENV,
        "foreign-bootstrap-secret",
    );
    std::env::set_var(SDKWORK_IAM_MANAGER_PASSWORD_ENV, "foreign-manager-secret");
    std::env::set_var(SDKWORK_IAM_DEVELOPER_PASSWORD_ENV, "foreign-operator-secret");
    std::env::set_var(SDKWORK_IAM_OPEN_DEVELOPER_PASSWORD_ENV, "foreign-open-dev");
    std::env::set_var(SDKWORK_IAM_OPS_PASSWORD_ENV, "foreign-ops-secret");
    std::env::set_var(SDKWORK_IAM_FINANCE_PASSWORD_ENV, "foreign-finance-secret");
    std::env::set_var(
        SDKWORK_IAM_CONTENT_OPERATOR_PASSWORD_ENV,
        "foreign-content-secret",
    );
}

fn clear_password_envs() {
    clear_publisher_password();
    std::env::remove_var(SDKWORK_IAM_SUPER_ADMIN_PASSWORD_ENV);
    std::env::remove_var(SDKWORK_IAM_BOOTSTRAP_PASSWORD_ENV);
    std::env::remove_var(SDKWORK_IAM_MANAGER_PASSWORD_ENV);
    std::env::remove_var(SDKWORK_IAM_DEVELOPER_PASSWORD_ENV);
    std::env::remove_var(SDKWORK_IAM_OPEN_DEVELOPER_PASSWORD_ENV);
    std::env::remove_var(SDKWORK_IAM_OPS_PASSWORD_ENV);
    std::env::remove_var(SDKWORK_IAM_FINANCE_PASSWORD_ENV);
    std::env::remove_var(SDKWORK_IAM_CONTENT_OPERATOR_PASSWORD_ENV);
}

fn password_verifies(stored_hash: &str, password: &str) -> bool {
    PasswordHash::new(stored_hash)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

async fn publisher_binding_rows(
    pool: &PgPool,
) -> Vec<(String, String, String, String, String, String)> {
    sqlx::query_as(
        "SELECT r.code, b.scope_kind, b.scope_id, b.effect, b.status, b.principal_kind \
         FROM iam_role_binding b \
         JOIN iam_role r ON r.id = b.role_id AND r.tenant_id = b.tenant_id \
         WHERE b.tenant_id = $1 AND b.principal_kind = 'user' AND b.principal_id = $2 \
           AND b.status = 'active' \
         ORDER BY r.code",
    )
    .bind(TENANT)
    .bind(PUBLISHER_USER_ID)
    .fetch_all(pool)
    .await
    .expect("load publisher role bindings")
}

async fn publisher_permission_codes(pool: &PgPool) -> Vec<String> {
    let role_id = standard_role_id(TENANT, APP_PUBLISHER_ROLE_CODE);
    let mut codes: Vec<String> = sqlx::query_scalar(
        "SELECT p.code \
         FROM iam_role_permission rp \
         JOIN iam_permission p ON p.id = rp.permission_id \
         WHERE rp.tenant_id = $1 AND rp.role_id = $2 \
         ORDER BY p.code",
    )
    .bind(TENANT)
    .bind(&role_id)
    .fetch_all(pool)
    .await
    .expect("load app_publisher permission codes");
    codes.sort();
    codes
}

fn expected_publisher_permissions() -> Vec<String> {
    let mut expected = [
        "appstore.analytics.publisher",
        "appstore.listings.write",
        "appstore.moderation.appeal",
        "deploy.downloads.read",
        "deploy.downloads.write",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    expected.sort();
    expected
}

#[test]
fn publisher_descriptor_resolves_to_tenant_scoped_app_publisher_binding() {
    let descriptor = resolve_deployment_account("publisher").expect("publisher descriptor");
    assert_eq!(descriptor.kind, "publisher");
    assert_eq!(descriptor.user_id, PUBLISHER_USER_ID);
    assert_eq!(descriptor.username, "publisher");
    assert_eq!(descriptor.display_name, "App Publisher");
    assert_eq!(descriptor.email, "publisher@sdkwork.com");
    assert_eq!(descriptor.tenant_member_kind, "member");
    assert_eq!(descriptor.organization_membership_kind, "member");
    assert_eq!(descriptor.binding, DeploymentAccountBinding::Publisher);
    assert_eq!(deployment_account_descriptors().len(), 8);
    assert_eq!(APP_PUBLISHER_ROLE_CODE, "app_publisher");
}

#[tokio::test]
async fn publisher_bootstrap_skips_without_env_password_and_creates_then_verifies_with_it() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = TempCatalogRoot::create();
    std::env::set_var("SDKWORK_IAM_APP_ROOT", root.path());
    let schema = IsolatedSchema::create().await;
    let report = materialize_catalog(&schema.pool, &root).await;
    assert!(
        report.role_count >= 34,
        "app_publisher is part of the catalog"
    );

    // Without its dedicated env — even when every other bootstrap secret is set — the
    // publisher is skipped and nothing is created.
    // With its own password env the publisher is created and the stored credential verifies.
    clear_publisher_password();
    set_foreign_password_envs();
    assert_eq!(resolve_bootstrap_publisher_password_from_env(), None);
    std::env::set_var(SDKWORK_IAM_PUBLISHER_PASSWORD_ENV, "publisher-secret-2026");
    let outcome = ensure_postgres_bootstrap_publisher_user(&schema.pool)
        .await
        .expect("create publisher bootstrap");
    assert_eq!(outcome, BootstrapPublisherUserOutcome::Created);

    let user: (String, String, String, String, i32) = sqlx::query_as(
        "SELECT id, display_name, email, status, is_deleted FROM iam_user \
         WHERE tenant_id = $1 AND username = 'publisher'",
    )
    .bind(TENANT)
    .fetch_one(&schema.pool)
    .await
    .expect("load publisher user");
    assert_eq!(
        user,
        (
            "4".to_owned(),
            "App Publisher".to_owned(),
            "publisher@sdkwork.com".to_owned(),
            "active".to_owned(),
            0,
        )
    );
    let stored_hash: String = sqlx::query_scalar(
        "SELECT credential_hash FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password'",
    )
    .bind(TENANT)
    .bind(PUBLISHER_USER_ID)
    .fetch_one(&schema.pool)
    .await
    .expect("load publisher credential");
    assert!(password_verifies(&stored_hash, "publisher-secret-2026"));
    assert!(!password_verifies(&stored_hash, "foreign-bootstrap-secret"));

    let tenant_member: (String, String, String) = sqlx::query_as(
        "SELECT id, member_kind, status FROM iam_tenant_member \
         WHERE tenant_id = $1 AND user_id = $2",
    )
    .bind(TENANT)
    .bind(PUBLISHER_USER_ID)
    .fetch_one(&schema.pool)
    .await
    .expect("load publisher tenant membership");
    assert_eq!(
        tenant_member,
        (
            "iamtm_member_4".to_owned(),
            "member".to_owned(),
            "active".to_owned(),
        )
    );
    let organization_membership: (String, String, i32, String) = sqlx::query_as(
        "SELECT organization_id, membership_kind, is_primary, status FROM iam_organization_membership \
         WHERE tenant_id = $1 AND user_id = $2",
    )
    .bind(TENANT)
    .bind(PUBLISHER_USER_ID)
    .fetch_one(&schema.pool)
    .await
    .expect("load publisher organization membership");
    assert_eq!(
        organization_membership,
        ("0".to_owned(), "member".to_owned(), 1, "active".to_owned(),)
    );

    // Exactly one tenant-scoped binding: app_publisher.
    assert_eq!(
        publisher_binding_rows(&schema.pool).await,
        vec![(
            "app_publisher".to_owned(),
            "tenant".to_owned(),
            TENANT.to_owned(),
            "allow".to_owned(),
            "active".to_owned(),
            "user".to_owned(),
        )]
    );

    // The materialized role is the domain-standard appstore role with the minimal set.
    let role_id = standard_role_id(TENANT, APP_PUBLISHER_ROLE_CODE);
    assert_eq!(role_id, "iam-role-100001-app-publisher");
    let role: (String, String, String, String, String, i32, i32) = sqlx::query_as(
        "SELECT id, name, role_class, surface, module_id, standard, assignable \
         FROM iam_role WHERE tenant_id = $1 AND organization_id = '0' AND code = 'app_publisher'",
    )
    .bind(TENANT)
    .fetch_one(&schema.pool)
    .await
    .expect("load app_publisher role");
    assert_eq!(
        role,
        (
            role_id.clone(),
            "App Publisher".to_owned(),
            "domain_standard".to_owned(),
            "application".to_owned(),
            "appstore".to_owned(),
            1,
            1,
        )
    );
    assert_eq!(
        publisher_permission_codes(&schema.pool).await,
        expected_publisher_permissions()
    );

    // Re-running with the env still set is idempotent: existing account is reported and
    // the single binding is not duplicated.
    let outcome = ensure_postgres_bootstrap_publisher_user(&schema.pool)
        .await
        .expect("rerun publisher bootstrap");
    assert_eq!(
        outcome,
        BootstrapPublisherUserOutcome::SkippedExistingPublisher
    );
    assert_eq!(publisher_binding_rows(&schema.pool).await.len(), 1);

    clear_password_envs();
    std::env::remove_var("SDKWORK_IAM_APP_ROOT");
    schema.cleanup().await;
}

#[tokio::test]
async fn publisher_bootstrap_without_env_generates_password_logs_and_audits() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = TempCatalogRoot::create();
    std::env::set_var("SDKWORK_IAM_APP_ROOT", root.path());
    let schema = IsolatedSchema::create().await;
    materialize_catalog(&schema.pool, &root).await;

    let credential_log = std::env::temp_dir().join(format!(
        "sdkwork-iam-publisher-bootstrap-credentials-{}.log",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&credential_log);
    std::env::set_var(
        SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV,
        &credential_log,
    );
    clear_password_envs();
    set_foreign_password_envs();

    let outcome = ensure_postgres_bootstrap_publisher_user(&schema.pool)
        .await
        .expect("create publisher bootstrap with generated password");
    assert_eq!(outcome, BootstrapPublisherUserOutcome::Created);

    let log_text = std::fs::read_to_string(&credential_log).expect("read credential log");
    assert!(
        log_text.contains("publisher")
            && log_text.contains("iam.bootstrap.initial_credential")
            && log_text.contains("\"password\""),
        "generated initial credential must be written to the restricted credential log"
    );
    let log_record: serde_json::Value = serde_json::from_str(
        log_text
            .lines()
            .find(|line| line.contains("publisher"))
            .expect("publisher credential log line"),
    )
    .expect("credential log json");
    let generated_password = log_record["password"]
        .as_str()
        .expect("generated password in credential log");
    assert!(
        !generated_password.contains("foreign"),
        "generated password must not reuse another subject's secret"
    );
    let stored_hash: String = sqlx::query_scalar(
        "SELECT credential_hash FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password'",
    )
    .bind(TENANT)
    .bind(PUBLISHER_USER_ID)
    .fetch_one(&schema.pool)
    .await
    .expect("load generated publisher credential");
    assert!(stored_hash.starts_with("$argon2"));
    assert!(password_verifies(&stored_hash, generated_password));

    let audit_detail: String = sqlx::query_scalar(
        "SELECT detail_json FROM iam_audit_event \
         WHERE tenant_id = $1 AND resource_id = $2 \
           AND action = 'iam.bootstrap.system_account.provisioned' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(TENANT)
    .bind(PUBLISHER_USER_ID)
    .fetch_one(&schema.pool)
    .await
    .expect("bootstrap audit event");
    assert!(!audit_detail.contains(generated_password));
    assert!(audit_detail.contains("\"credentialGenerated\":true"));
    let security_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM iam_security_event \
         WHERE tenant_id = $1 AND user_id = $2 \
           AND event_type = 'bootstrap.system_account.provisioned'",
    )
    .bind(TENANT)
    .bind(PUBLISHER_USER_ID)
    .fetch_one(&schema.pool)
    .await
    .expect("bootstrap security event");
    assert_eq!(security_count, 1);

    // Re-running never rotates or re-logs the generated initial password.
    let rerun = ensure_postgres_bootstrap_publisher_user(&schema.pool)
        .await
        .expect("rerun publisher bootstrap");
    assert_eq!(
        rerun,
        BootstrapPublisherUserOutcome::SkippedExistingPublisher
    );
    let log_lines = std::fs::read_to_string(&credential_log)
        .expect("re-read credential log")
        .lines()
        .count();
    assert_eq!(log_lines, 1);

    clear_password_envs();
    std::env::remove_var(SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG_ENV);
    std::env::remove_var("SDKWORK_IAM_APP_ROOT");
    let _ = std::fs::remove_file(&credential_log);
    schema.cleanup().await;
}

#[tokio::test]
async fn publisher_deployment_account_creates_tenant_scoped_binding_and_does_not_rotate_password() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = TempCatalogRoot::create();
    std::env::set_var("SDKWORK_IAM_APP_ROOT", root.path());
    let schema = IsolatedSchema::create().await;
    materialize_catalog(&schema.pool, &root).await;

    let outcome = ensure_postgres_deployment_account(
        &schema.pool,
        "publisher",
        "deployment-publisher-secret",
    )
    .await
    .expect("create publisher deployment account");
    assert_eq!(outcome, DeploymentAccountCreateOutcome::Created);

    let stored_hash: String = sqlx::query_scalar(
        "SELECT credential_hash FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password'",
    )
    .bind(TENANT)
    .bind(PUBLISHER_USER_ID)
    .fetch_one(&schema.pool)
    .await
    .expect("load publisher credential");
    assert!(password_verifies(
        &stored_hash,
        "deployment-publisher-secret"
    ));

    assert_eq!(
        publisher_binding_rows(&schema.pool).await,
        vec![(
            "app_publisher".to_owned(),
            "tenant".to_owned(),
            TENANT.to_owned(),
            "allow".to_owned(),
            "active".to_owned(),
            "user".to_owned(),
        )]
    );
    assert_eq!(
        publisher_permission_codes(&schema.pool).await,
        expected_publisher_permissions()
    );

    // A second create with a different password is refused as already-exists and never
    // rewrites the stored credential.
    let outcome =
        ensure_postgres_deployment_account(&schema.pool, "publisher", "another-publisher-secret")
            .await
            .expect("repeat publisher deployment account create");
    assert_eq!(outcome, DeploymentAccountCreateOutcome::AlreadyExists);
    let stored_hash_after: String = sqlx::query_scalar(
        "SELECT credential_hash FROM iam_credential \
         WHERE tenant_id = $1 AND user_id = $2 AND credential_type = 'password'",
    )
    .bind(TENANT)
    .bind(PUBLISHER_USER_ID)
    .fetch_one(&schema.pool)
    .await
    .expect("load publisher credential after rerun");
    assert_eq!(stored_hash, stored_hash_after);
    assert!(password_verifies(
        &stored_hash_after,
        "deployment-publisher-secret"
    ));
    assert!(!password_verifies(
        &stored_hash_after,
        "another-publisher-secret"
    ));

    std::env::remove_var("SDKWORK_IAM_APP_ROOT");
    schema.cleanup().await;
}
