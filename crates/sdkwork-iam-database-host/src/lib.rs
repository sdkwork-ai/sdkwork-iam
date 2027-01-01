mod iam_database_module;
pub mod oem_binding;
pub mod unified_postgres_env;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

pub use iam_database_module::IamDatabaseModule;
use sdkwork_database_drift::DriftEngine;
use sdkwork_database_id::{NodeAllocatorConfig, SnowflakeNodeAllocator};
use sdkwork_database_lifecycle::{lifecycle_options_from_env, LifecycleOrchestrator};
use sdkwork_database_spi::{DatabaseAssetProvider, DatabaseManifest};
use sdkwork_database_sqlx::DatabasePool;
use sqlx::PgPool;
use unified_postgres_env::apply_workspace_postgres_env;

static IAM_DATABASE_HOST: OnceLock<Arc<IamDatabaseHost>> = OnceLock::new();

#[derive(Clone)]
pub struct IamDatabaseHost {
    pool: DatabasePool,
    module: Arc<IamDatabaseModule>,
}

impl IamDatabaseHost {
    pub fn pool(&self) -> &DatabasePool {
        &self.pool
    }

    pub fn module(&self) -> Arc<IamDatabaseModule> {
        self.module.clone()
    }

    pub fn postgres_pool(&self) -> Result<&PgPool, String> {
        self.pool
            .as_postgres()
            .ok_or_else(|| "IAM database pool must provide a PostgreSQL connection.".to_string())
    }
}

pub fn installed_iam_database_host() -> Option<Arc<IamDatabaseHost>> {
    IAM_DATABASE_HOST.get().cloned()
}

pub fn ensure_iam_database_host_installed(host: IamDatabaseHost) -> Arc<IamDatabaseHost> {
    IAM_DATABASE_HOST.get_or_init(|| Arc::new(host)).clone()
}

pub fn resolve_iam_app_root() -> PathBuf {
    // Env-provided roots may be workspace-relative (e.g. `../sdkwork-iam` from
    // the topology env). The database seeder rejects seed paths containing
    // `..` as traversal, so the root is canonicalized to an absolute path
    // before any seed file joins onto it.
    for key in ["SDKWORK_IAM_APP_ROOT", "SDKWORK_APPBASE_APP_ROOT"] {
        if let Ok(app_root) = std::env::var(key) {
            if app_root.trim().is_empty() {
                continue;
            }
            let path = PathBuf::from(app_root);
            return strip_verbatim_prefix(path.canonicalize().unwrap_or(path));
        }
    }
    strip_verbatim_prefix(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")),
    )
}

/// `std::fs::canonicalize` returns Windows verbatim paths (the device
/// prefix disables path normalization), so downstream joins with
/// forward-slash literals then fail at the syscall level (os error 5).
/// Strip the prefix for drive-letter paths; UNC paths keep their form
/// minus the device marker.
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path;
    };
    const DEVICE_PREFIX: &str = r"\\?\";
    const UNC_PREFIX: &str = r"\\?\\UNC\";
    if let Some(stripped) = text.strip_prefix(UNC_PREFIX) {
        return PathBuf::from(format!(r"\\{}", stripped));
    }
    if let Some(stripped) = text.strip_prefix(DEVICE_PREFIX) {
        return PathBuf::from(stripped);
    }
    path
}

pub async fn bootstrap_iam_database(pool: DatabasePool) -> Result<IamDatabaseHost, String> {
    let app_root = resolve_iam_app_root();
    let module = Arc::new(
        IamDatabaseModule::from_app_root(&app_root)
            .map_err(|error| format!("load IAM database module failed: {error}"))?,
    );
    let manifest = DatabaseManifest::from_file(module.manifest_path())
        .map_err(|error| format!("read IAM database manifest failed: {error}"))?;
    let options = lifecycle_options_from_env("IAM", &manifest);
    let oem_scope = oem_binding::resolve_oem_seed_scope_required(
        &app_root,
        None,
        sdkwork_iam_web_adapter::is_production_iam_deployment(),
    )
    .map_err(|error| format!("resolve IAM OEM seed scope failed: {error}"))?;
    let orchestrator =
        LifecycleOrchestrator::new(pool.clone(), module.clone()).with_applied_by("sdkwork-iam");

    orchestrator
        .init()
        .await
        .map_err(|error| format!("IAM database init failed: {error}"))?;

    if options.auto_migrate {
        orchestrator
            .migrate()
            .await
            .map_err(|error| format!("IAM database migrate failed: {error}"))?;
    }

    // `seedOnBoot: true` in database/database.manifest.json: a fresh database
    // needs the default tenant/organization/roles seed (and the platform
    // tenant application seed) before embedded application registration and the
    // bootstrap admin user can reference tenant 100001. Seeding is idempotent,
    // so every startup converges instead of failing on a missing tenant. When
    // an OEM catalog is present the selected binding's seed scope adds the OEM
    // bootstrap, capability-gated data, and tenant/module capability selection.
    if options.seed_on_boot {
        orchestrator
            .seed_with_oem(
                &options.seed_locale,
                &options.seed_profile,
                oem_scope.as_ref(),
            )
            .await
            .map_err(|error| format!("IAM database seed failed: {error}"))?;
    }

    // DATABASE_SPEC §35: readiness must fail when required migrations are
    // missing or the schema drifts from the contract. Drift is observation only
    // (DATABASE_FRAMEWORK_SPEC §4.2); repair runs `db:migrate`. This gate must
    // run before any side effect (node-id lease allocation, catalog seeding) so
    // a drifted schema fails startup instead of surfacing as a request-time
    // error against a table the composition layer already declared as served
    // (DATABASE_FRAMEWORK_SPEC §4.4.1).
    let drift = DriftEngine::new(pool.clone(), module.clone())
        .analyze()
        .await
        .map_err(|error| format!("IAM database drift check failed: {error}"))?;
    if drift.summary.error > 0 {
        let details = drift
            .diffs
            .iter()
            .filter(|diff| diff.severity == "error")
            .take(5)
            .map(|diff| diff.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!(
            "IAM database schema drift detected ({} error(s)): {details}. Run `pnpm db:migrate` and then `pnpm db:drift:check`",
            drift.summary.error
        ));
    }

    ensure_iam_id_generator_initialized(&pool).await?;
    run_post_bootstrap_hooks(&pool, &app_root, &options, oem_scope.as_ref()).await?;

    let _ = sdkwork_iam_web_adapter::install_iam_database_pool_for_process(pool.clone());
    if let Some(pg_pool) = pool.as_postgres() {
        let _ = sdkwork_iam_web_adapter::install_iam_postgres_pool_for_process(Arc::new(
            pg_pool.clone(),
        ));
    }

    Ok(
        ensure_iam_database_host_installed(IamDatabaseHost { pool, module })
            .as_ref()
            .clone(),
    )
}

pub async fn bootstrap_iam_database_from_env() -> Result<IamDatabaseHost, String> {
    if let Some(host) = installed_iam_database_host() {
        return Ok(host.as_ref().clone());
    }

    let app_root = resolve_iam_app_root();
    apply_workspace_postgres_env(&app_root);
    let pool = sdkwork_database_sqlx::create_pool_from_env("IAM")
        .await
        .map_err(|error| format!("create IAM database pool failed: {error}"))?
        .ok_or_else(|| {
            "PostgreSQL database configuration is required. Set SDKWORK_DATABASE_URL or the unified cloud-router profile.".to_string()
        })?;
    bootstrap_iam_database(pool).await
}

pub async fn materialize_iam_application_modules(
    pool: &DatabasePool,
    manifest_paths: &[PathBuf],
) -> Result<(), String> {
    if manifest_paths.is_empty() {
        return Ok(());
    }
    let app_root = resolve_iam_app_root();
    let oem_scope = oem_binding::resolve_oem_seed_scope_required(
        &app_root,
        None,
        sdkwork_iam_web_adapter::is_production_iam_deployment(),
    )
    .map_err(|error| format!("resolve IAM OEM scope failed: {error}"))?;
    let pg = pool.as_postgres().ok_or_else(|| {
        "IAM module materialization requires an authoritative PostgreSQL pool".to_owned()
    })?;
    sdkwork_iam_module_registry::materialize_postgres_catalog_with_manifests_for_oem(
        pg,
        Some(&app_root),
        "operational",
        manifest_paths,
        oem_scope.as_ref().map(|scope| scope.modules.as_slice()),
        oem_scope.as_ref().map(|scope| scope.tenant_id.as_str()),
    )
    .await?;
    Ok(())
}

/// Allocate a Snowflake node_id from the database and initialize the IAM ID generator.
///
/// Node allocation is mandatory in production; a fallback is only permitted for development.
pub async fn ensure_iam_id_generator_initialized(pool: &DatabasePool) -> Result<(), String> {
    let config = NodeAllocatorConfig::from_service_name("iam-service");
    match SnowflakeNodeAllocator::allocate_process_generator(pool, &config).await {
        Ok((generator, lease)) => {
            let node_id = generator.node_id();
            tracing::info!(
                node_id,
                "IAM snowflake node_id allocated from database registry"
            );
            sdkwork_iam_bootstrap::init_iam_id_generator(generator, Some(lease));
            Ok(())
        }
        Err(error) if sdkwork_iam_web_adapter::is_production_iam_deployment() => {
            Err(format!("IAM snowflake node_id allocation failed: {error}"))
        }
        Err(error) => {
            tracing::warn!(%error, "continuing with development IAM snowflake fallback");
            Ok(())
        }
    }
}

async fn run_post_bootstrap_hooks(
    pool: &DatabasePool,
    app_root: &std::path::Path,
    options: &sdkwork_database_spi::LifecycleOptions,
    oem_scope: Option<&sdkwork_database_spi::OemSeedScope>,
) -> Result<(), String> {
    let pg = pool
        .as_postgres()
        .ok_or_else(|| "IAM database pool must provide a PostgreSQL connection".to_owned())?;
    run_postgres_bootstrap_hooks(pg, app_root, options, oem_scope).await
}

async fn run_postgres_bootstrap_hooks(
    pg: &PgPool,
    app_root: &std::path::Path,
    options: &sdkwork_database_spi::LifecycleOptions,
    oem_scope: Option<&sdkwork_database_spi::OemSeedScope>,
) -> Result<(), String> {
    sdkwork_iam_web_adapter::seed_builtin_oauth_provider_catalog(pg)
        .await
        .map_err(|error| format!("seed oauth provider catalog failed: {error}"))?;
    let profile = options.seed_profile.0.as_str();
    sdkwork_iam_module_registry::materialize_postgres_catalog_for_oem(
        pg,
        Some(app_root),
        profile,
        oem_scope.map(|scope| scope.modules.as_slice()),
        oem_scope.map(|scope| scope.tenant_id.as_str()),
    )
    .await
    .map_err(|error| format!("materialize iam module catalog failed: {error}"))?;
    IamDatabaseModule::reapply_oem_seed_overlays(
        pg,
        app_root,
        &options.seed_locale.0,
        profile,
        oem_scope,
    )
    .await
    .map_err(|error| format!("reapply IAM OEM seed overlays failed: {error}"))?;
    sdkwork_iam_embedded_application_bootstrap::ensure_tenant_application_from_app_root_if_configured(
        pg,
        None,
        &[],
    )
    .await
        .map_err(|error| format!("ensure embedded IAM tenant application bootstrap failed: {error}"))?;
    match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_admin_user(pg).await {
        Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap admin user seed finished"),
        Err(error) => return Err(format!("ensure bootstrap admin user failed: {error}")),
    }
    match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_manager_user(pg).await {
        Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap manager user seed finished"),
        Err(error) => return Err(format!("ensure bootstrap manager user failed: {error}")),
    }
    match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_developer_user(pg).await {
        Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap developer user seed finished"),
        Err(error) => return Err(format!("ensure bootstrap developer user failed: {error}")),
    }
    match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_publisher_user(pg).await {
        Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap publisher user seed finished"),
        Err(error) => return Err(format!("ensure bootstrap publisher user failed: {error}")),
    }
    match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_open_developer_user(pg).await {
        Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap open developer user seed finished"),
        Err(error) => {
            return Err(format!(
                "ensure bootstrap open developer user failed: {error}"
            ))
        }
    }
    match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_ops_user(pg).await {
        Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap ops user seed finished"),
        Err(error) => return Err(format!("ensure bootstrap ops user failed: {error}")),
    }
    match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_finance_user(pg).await {
        Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap finance user seed finished"),
        Err(error) => return Err(format!("ensure bootstrap finance user failed: {error}")),
    }
    match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_content_operator_user(pg).await {
        Ok(outcome) => tracing::info!(
            ?outcome,
            "IAM bootstrap content operator user seed finished"
        ),
        Err(error) => {
            return Err(format!(
                "ensure bootstrap content operator user failed: {error}"
            ))
        }
    }
    let credential_log = sdkwork_iam_bootstrap::resolve_bootstrap_credential_log_path()
        .map_err(|error| format!("resolve bootstrap credential log failed: {error}"))?;
    tracing::info!(
        credential_log = %credential_log.display(),
        "IAM bootstrap system accounts initialized; generated initial passwords are delivered only to the restricted credential log"
    );
    Ok(())
}
