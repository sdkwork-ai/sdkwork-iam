use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use sdkwork_database_config::DatabaseEngine;
use sdkwork_database_spi::traits::DatabaseModuleDescriptorProvider;
use sdkwork_database_spi::{
    DatabaseAssetProvider, DatabaseContractProvider, DatabaseModule, DefaultDatabaseModule,
    DriftPolicyProvider, MigrationProvider, SeedManifest, SeedProvider, SpiError,
};
use sdkwork_database_spi::{
    DatabaseModuleDescriptor, DriftPolicy, LocaleTag, MigrationContext, MigrationSpec,
    OemSeedScope, SeedContext, SeedPlan, SeedProfile,
};
use sdkwork_database_sqlx::create_pool_from_env;

#[derive(Debug, Clone)]
pub struct IamDatabaseModule {
    inner: Arc<DefaultDatabaseModule>,
    app_root: PathBuf,
}

impl IamDatabaseModule {
    pub fn from_app_root(app_root: impl AsRef<Path>) -> Result<Self, SpiError> {
        let app_root = app_root.as_ref().to_path_buf();
        let inner = Arc::new(DefaultDatabaseModule::from_app_root(&app_root)?);
        Ok(Self { inner, app_root })
    }

    pub fn inner(&self) -> &DefaultDatabaseModule {
        &self.inner
    }

    pub fn manifest(&self) -> &sdkwork_database_spi::manifest::DatabaseManifest {
        self.inner.manifest()
    }

    pub fn module_root(&self) -> &Path {
        self.inner.module_root()
    }

    fn should_materialize_iam_catalog(profile: &SeedProfile) -> bool {
        !matches!(profile.0.as_str(), "minimal")
    }

    /// Re-apply the selected OEM seed scripts after catalog materialization.
    ///
    /// Materialization upserts the repository default tenant/role rows, so the
    /// OEM bootstrap and capability scripts run again to keep the OEM identity,
    /// brand, and feature-gated catalog state authoritative.
    pub(crate) async fn reapply_oem_seed_overlays(
        pg: &sqlx::PgPool,
        app_root: &Path,
        locale: &str,
        profile: &str,
        oem: Option<&OemSeedScope>,
    ) -> Result<(), SpiError> {
        let Some(oem) = oem else {
            return Ok(());
        };
        let seeds_dir = app_root.join("database/seeds");
        let manifest = SeedManifest::from_file(seeds_dir.join("seed.manifest.json"))?;
        manifest.validate()?;
        let plan = manifest.resolve_plan_with_oem(
            &seeds_dir,
            &LocaleTag(locale.to_string()),
            &SeedProfile(profile.to_string()),
            Some(oem),
        )?;
        apply_script_paths(pg, plan.oem_scripts.iter()).await
    }
}

impl DatabaseModuleDescriptorProvider for IamDatabaseModule {
    fn descriptor(&self) -> DatabaseModuleDescriptor {
        self.inner.descriptor()
    }
}

#[async_trait]
impl DatabaseAssetProvider for IamDatabaseModule {
    fn module_root(&self) -> &Path {
        self.inner.module_root()
    }

    fn manifest_path(&self) -> PathBuf {
        self.inner.manifest_path()
    }

    fn contract_path(&self) -> PathBuf {
        self.inner.contract_path()
    }

    fn migrations_dir(&self, engine: DatabaseEngine) -> PathBuf {
        self.inner.migrations_dir(engine)
    }

    fn seeds_dir(&self) -> PathBuf {
        self.inner.seeds_dir()
    }

    fn drift_policy_path(&self) -> PathBuf {
        self.inner.drift_policy_path()
    }
}

#[async_trait]
impl DatabaseContractProvider for IamDatabaseModule {
    async fn contract_version(&self) -> Result<String, SpiError> {
        self.inner.contract_version().await
    }
}

#[async_trait]
impl MigrationProvider for IamDatabaseModule {
    async fn list_migrations(
        &self,
        engine: DatabaseEngine,
    ) -> Result<Vec<MigrationSpec>, SpiError> {
        self.inner.list_migrations(engine).await
    }

    async fn before_migration(&self, ctx: &MigrationContext) -> Result<(), SpiError> {
        self.inner.before_migration(ctx).await
    }

    async fn after_migration(&self, ctx: &MigrationContext) -> Result<(), SpiError> {
        self.inner.after_migration(ctx).await
    }
}

#[async_trait]
impl SeedProvider for IamDatabaseModule {
    async fn resolve_seed_plan(
        &self,
        locale: &LocaleTag,
        profile: &SeedProfile,
    ) -> Result<SeedPlan, SpiError> {
        self.inner.resolve_seed_plan(locale, profile).await
    }

    async fn resolve_seed_plan_for_oem(
        &self,
        locale: &LocaleTag,
        profile: &SeedProfile,
        oem: Option<&OemSeedScope>,
    ) -> Result<SeedPlan, SpiError> {
        self.inner
            .resolve_seed_plan_for_oem(locale, profile, oem)
            .await
    }

    async fn before_seed(&self, ctx: &SeedContext) -> Result<(), SpiError> {
        self.inner.before_seed(ctx).await
    }

    async fn after_seed(&self, ctx: &SeedContext) -> Result<(), SpiError> {
        self.inner.after_seed(ctx).await?;
        if !Self::should_materialize_iam_catalog(&ctx.plan.profile) {
            return Ok(());
        }

        let service_code = self.inner.manifest().service_code.clone();
        let pool = create_pool_from_env(&service_code)
            .await
            .map_err(|error| SpiError::Seed(format!("create database pool failed: {error}")))?
            .ok_or_else(|| {
                SpiError::Seed(format!(
                    "database URL not configured for module {service_code}; set SDKWORK_DATABASE_*"
                ))
            })?;
        let pg = pool.as_postgres().ok_or_else(|| {
            SpiError::Seed("IAM IMF materialization requires a PostgreSQL pool".to_string())
        })?;

        let profile = ctx.plan.profile.0.as_str();
        let oem_scope = ctx.plan.oem.as_ref();
        sdkwork_iam_module_registry::materialize_postgres_catalog_for_oem(
            pg,
            Some(&self.app_root),
            profile,
            oem_scope.map(|scope| scope.modules.as_slice()),
            oem_scope.map(|scope| scope.tenant_id.as_str()),
        )
        .await
        .map_err(|error| {
            SpiError::Seed(format!("materialize iam module catalog failed: {error}"))
        })?;
        apply_locale_seed_overlays(pg, &self.app_root, &ctx.plan.locale.0, profile).await?;
        apply_script_paths(pg, ctx.plan.oem_scripts.iter()).await?;
        match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_admin_user(pg).await {
            Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap admin user seed finished"),
            Err(error) => {
                return Err(SpiError::Seed(format!(
                    "ensure bootstrap admin user failed: {error}"
                )));
            }
        }
        match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_manager_user(pg).await {
            Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap manager user seed finished"),
            Err(error) => {
                return Err(SpiError::Seed(format!(
                    "ensure bootstrap manager user failed: {error}"
                )));
            }
        }
        match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_developer_user(pg).await {
            Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap developer user seed finished"),
            Err(error) => {
                return Err(SpiError::Seed(format!(
                    "ensure bootstrap developer user failed: {error}"
                )));
            }
        }
        match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_publisher_user(pg).await {
            Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap publisher user seed finished"),
            Err(error) => {
                return Err(SpiError::Seed(format!(
                    "ensure bootstrap publisher user failed: {error}"
                )));
            }
        }
        match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_open_developer_user(pg).await {
            Ok(outcome) => tracing::info!(
                ?outcome,
                "IAM bootstrap open developer user seed finished"
            ),
            Err(error) => {
                return Err(SpiError::Seed(format!(
                    "ensure bootstrap open developer user failed: {error}"
                )));
            }
        }
        match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_ops_user(pg).await {
            Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap ops user seed finished"),
            Err(error) => {
                return Err(SpiError::Seed(format!(
                    "ensure bootstrap ops user failed: {error}"
                )));
            }
        }
        match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_finance_user(pg).await {
            Ok(outcome) => tracing::info!(?outcome, "IAM bootstrap finance user seed finished"),
            Err(error) => {
                return Err(SpiError::Seed(format!(
                    "ensure bootstrap finance user failed: {error}"
                )));
            }
        }
        match sdkwork_iam_bootstrap::ensure_postgres_bootstrap_content_operator_user(pg).await {
            Ok(outcome) => tracing::info!(
                ?outcome,
                "IAM bootstrap content operator user seed finished"
            ),
            Err(error) => {
                return Err(SpiError::Seed(format!(
                    "ensure bootstrap content operator user failed: {error}"
                )));
            }
        }
        let credential_log = sdkwork_iam_bootstrap::resolve_bootstrap_credential_log_path()
            .map_err(SpiError::Seed)?;
        tracing::info!(
            credential_log = %credential_log.display(),
            "IAM bootstrap system accounts initialized; generated initial passwords are delivered only to the restricted credential log"
        );
        Ok(())
    }
}

async fn apply_locale_seed_overlays(
    pg: &sqlx::PgPool,
    app_root: &Path,
    locale: &str,
    profile: &str,
) -> Result<(), SpiError> {
    let manifest_path = app_root.join("database/seeds/seed.manifest.json");
    let manifest_source = std::fs::read_to_string(&manifest_path).map_err(|error| {
        SpiError::Seed(format!(
            "read seed manifest {:?} failed: {error}",
            manifest_path
        ))
    })?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest_source)
        .map_err(|error| SpiError::Seed(format!("parse seed manifest failed: {error}")))?;
    let Some(scripts) = manifest
        .pointer(&format!("/profiles/{profile}/locales/{locale}"))
        .and_then(|value| value.as_array())
    else {
        return Ok(());
    };

    for script in scripts {
        let Some(relative_path) = script.as_str() else {
            continue;
        };
        let script_path = if relative_path.contains('/') || relative_path.contains('\\') {
            app_root.join("database/seeds").join(relative_path)
        } else {
            app_root
                .join("database/seeds/locales")
                .join(locale)
                .join(relative_path)
        };
        if !script_path.is_file() {
            continue;
        }
        let sql = std::fs::read_to_string(&script_path).map_err(|error| {
            SpiError::Seed(format!(
                "read locale seed {:?} failed: {error}",
                script_path
            ))
        })?;
        for statement in split_sql_statements(&sql) {
            sqlx::query(sqlx::AssertSqlSafe(statement.as_str()))
                .execute(pg)
                .await
                .map_err(|error| {
                    SpiError::Seed(format!(
                        "apply locale seed overlay {:?} failed: {error}",
                        script_path
                    ))
                })?;
        }
    }
    Ok(())
}

async fn apply_script_paths<'a>(
    pg: &sqlx::PgPool,
    paths: impl Iterator<Item = &'a PathBuf>,
) -> Result<(), SpiError> {
    for script_path in paths {
        if !script_path.is_file() {
            return Err(SpiError::Seed(format!(
                "seed overlay missing: {}",
                script_path.display()
            )));
        }
        let sql = std::fs::read_to_string(script_path).map_err(|error| {
            SpiError::Seed(format!(
                "read seed overlay {:?} failed: {error}",
                script_path
            ))
        })?;
        let security_report = sdkwork_database_lifecycle::validate_seed_content(&sql, script_path)
            .map_err(|error| {
                SpiError::Seed(format!(
                    "validate seed overlay {:?} failed: {error}",
                    script_path
                ))
            })?;
        if !security_report.is_safe {
            return Err(SpiError::Seed(format!(
                "Security violation in seed overlay '{}': {}",
                script_path.display(),
                security_report
                    .errors
                    .iter()
                    .map(|error| error.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            )));
        }
        for statement in split_sql_statements(&sql) {
            sqlx::query(sqlx::AssertSqlSafe(statement.as_str()))
                .execute(pg)
                .await
                .map_err(|error| {
                    SpiError::Seed(format!(
                        "apply seed overlay {:?} failed: {error}",
                        script_path
                    ))
                })?;
        }
    }
    Ok(())
}

#[async_trait]
impl DriftPolicyProvider for IamDatabaseModule {
    async fn load_policy(&self) -> Result<DriftPolicy, SpiError> {
        self.inner.load_policy().await
    }
}

#[async_trait]
impl DatabaseModule for IamDatabaseModule {}

fn split_sql_statements(script: &str) -> Vec<String> {
    let without_line_comments = script
        .lines()
        .map(|line| line.split("--").next().unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    without_line_comments
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| format!("{part};"))
        .collect()
}
