use std::path::PathBuf;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use sdkwork_database_drift::DriftEngine;
use sdkwork_database_lifecycle::LifecycleOrchestrator;
use sdkwork_database_spi::{
    traits::SeedProvider, validate_module_layout, LocaleTag, OemSeedScope, SeedProfile,
};
use sdkwork_database_sqlx::{create_pool_from_env, DatabasePool};
use sdkwork_iam_database_host::oem_binding::resolve_oem_seed_scope_required;
use sdkwork_iam_database_host::unified_postgres_env::apply_workspace_postgres_env;
use sdkwork_iam_database_host::IamDatabaseModule;

#[derive(Parser)]
#[command(
    name = "sdkwork-iam-db",
    about = "SDKWork IAM database lifecycle CLI with IMF seed hooks"
)]
struct Cli {
    #[arg(long, default_value = ".")]
    app_root: PathBuf,
    #[arg(short, long, env = "SDKWORK_DATABASE_SERVICE_CODE")]
    service: Option<String>,
    /// OEM registrable domain (--oem-domain or SDKWORK_OEM_DOMAIN); selects the
    /// binding whose per-OEM seed set and capabilities initialize the database.
    #[arg(long, global = true, env = "SDKWORK_OEM_DOMAIN")]
    oem_domain: Option<String>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Validate,
    Init,
    Plan {
        #[arg(long)]
        locale: Option<String>,
        #[arg(long)]
        profile: Option<String>,
    },
    Migrate,
    Seed {
        #[arg(long, default_value = "zh-CN")]
        locale: String,
        #[arg(long, default_value = "operational")]
        profile: String,
    },
    Bootstrap {
        #[arg(long, default_value = "zh-CN")]
        locale: String,
        #[arg(long, default_value = "operational")]
        profile: String,
    },
    Status,
    Drift,
    DriftCheck,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let module = Arc::new(IamDatabaseModule::from_app_root(&cli.app_root)?);

    match cli.command {
        Commands::Validate => {
            if let Err(failures) = validate_module_layout(module.module_root()) {
                for failure in failures {
                    eprintln!("validate failed: {failure}");
                }
                std::process::exit(1);
            }
            println!("validate passed");
        }
        command => {
            apply_workspace_postgres_env(&cli.app_root);
            let service_code = cli
                .service
                .unwrap_or_else(|| module.manifest().service_code.clone());
            let pool = resolve_pool(&service_code).await?;
            let orchestrator = LifecycleOrchestrator::new(pool.clone(), module.clone());
            let seed_command = matches!(
                &command,
                Commands::Plan { .. } | Commands::Seed { .. } | Commands::Bootstrap { .. }
            );
            let oem_scope = if seed_command {
                resolve_oem_seed_scope_required(
                    &cli.app_root,
                    cli.oem_domain.as_deref(),
                    std::env::var("SDKWORK_ENVIRONMENT")
                        .map(|value| value.eq_ignore_ascii_case("production"))
                        .unwrap_or(false),
                )
                .map_err(anyhow::Error::msg)?
            } else {
                None
            };

            match command {
                Commands::Init => {
                    orchestrator.init().await?;
                    let count = orchestrator.migrate().await?;
                    println!("init complete: {} migration(s) applied", count);
                }
                Commands::Plan { locale, profile } => {
                    let manifest = module.manifest();
                    let locale = LocaleTag(
                        locale.unwrap_or_else(|| manifest.lifecycle.default_seed_locale.clone()),
                    );
                    let profile = SeedProfile(
                        profile.unwrap_or_else(|| manifest.lifecycle.default_seed_profile.clone()),
                    );
                    let pending = orchestrator.plan_migrations().await?;
                    let seed_plan = module
                        .resolve_seed_plan_for_oem(&locale, &profile, oem_scope.as_ref())
                        .await?;
                    let drift = DriftEngine::new(pool.clone(), module.clone())
                        .analyze()
                        .await?;
                    let output = serde_json::json!({
                        "pending_migrations": pending
                            .iter()
                            .map(|m| format!("{}_{}", m.version, m.name))
                            .collect::<Vec<_>>(),
                        "seed_plan": {
                            "locale": locale.0,
                            "profile": profile.0,
                            "oem": oem_scope.as_ref().map(seed_scope_json),
                            "common_scripts": seed_plan.common_scripts,
                            "locale_scripts": seed_plan.locale_scripts,
                            "oem_scripts": seed_plan.oem_scripts,
                        },
                        "drift_summary": {
                            "status": drift.status,
                            "error": drift.summary.error,
                            "warn": drift.summary.warn,
                            "info": drift.summary.info,
                        },
                    });
                    println!("{}", serde_json::to_string_pretty(&output)?);
                }
                Commands::Migrate => {
                    let count = orchestrator.migrate().await?;
                    println!("applied {} migration(s)", count);
                }
                Commands::Seed { locale, profile } => {
                    let count = orchestrator
                        .seed_with_oem(
                            &LocaleTag(locale),
                            &SeedProfile(profile),
                            oem_scope.as_ref(),
                        )
                        .await?;
                    println!(
                        "applied {} seed script(s) (oem={})",
                        count,
                        oem_scope
                            .as_ref()
                            .map(|scope| scope.key.as_str())
                            .unwrap_or("-")
                    );
                }
                Commands::Bootstrap { locale, profile } => {
                    let (migrations, seeds) = orchestrator
                        .bootstrap_with_oem(
                            &LocaleTag(locale),
                            &SeedProfile(profile),
                            oem_scope.as_ref(),
                        )
                        .await?;
                    println!(
                        "bootstrap complete: {} migration(s), {} seed script(s) (oem={})",
                        migrations,
                        seeds,
                        oem_scope
                            .as_ref()
                            .map(|scope| scope.key.as_str())
                            .unwrap_or("-")
                    );
                }
                Commands::Status => {
                    let drift = DriftEngine::new(pool, module).analyze().await?;
                    println!(
                        "module={} engine={} status={} pending_migrations={}",
                        drift.module_id,
                        drift.engine,
                        drift.status,
                        drift.pending_migrations.len()
                    );
                }
                Commands::Drift => {
                    let report = DriftEngine::new(pool, module).analyze().await?;
                    println!("{}", serde_json::to_string_pretty(&report)?);
                }
                Commands::DriftCheck => {
                    let report = DriftEngine::new(pool, module).analyze().await?;
                    if report.summary.error > 0 {
                        eprintln!(
                            "drift check failed: {} error-level diff(s)",
                            report.summary.error
                        );
                        std::process::exit(1);
                    }
                    println!("drift check passed");
                }
                Commands::Validate => unreachable!(),
            }
        }
    }

    Ok(())
}

fn seed_scope_json(scope: &OemSeedScope) -> serde_json::Value {
    serde_json::json!({
        "key": &scope.key,
        "domain": &scope.domain,
        "tenantId": &scope.tenant_id,
        "organizationId": &scope.organization_id,
        "modules": &scope.modules,
        "features": &scope.features,
    })
}

async fn resolve_pool(service_code: &str) -> anyhow::Result<DatabasePool> {
    match create_pool_from_env(service_code).await? {
        Some(pool) => Ok(pool),
        None => anyhow::bail!(
            "database URL not configured for module {service_code}; set SDKWORK_DATABASE_*"
        ),
    }
}
