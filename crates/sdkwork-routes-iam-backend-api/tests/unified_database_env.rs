use std::path::PathBuf;

/// Load the IAM root's canonical workspace PostgreSQL profile for integration tests.
pub fn apply_workspace_postgres_env() {
    let iam_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    sdkwork_iam_database_host::unified_postgres_env::apply_workspace_postgres_env(&iam_root);
    // Integration suites run against the local development database; declare
    // the development posture explicitly so production hardening (which now
    // fails closed on an unset environment) does not abort test assembly.
    declare_development_environment();
}

fn declare_development_environment() {
    const ENVIRONMENT_KEYS: [&str; 5] = [
        "SDKWORK_IM_ENVIRONMENT",
        "SDKWORK_ENVIRONMENT",
        "SDKWORK_ENV",
        "SDKWORK_LIFECYCLE_ENVIRONMENT",
        "CRAW_CHAT_ENVIRONMENT",
    ];
    if ENVIRONMENT_KEYS
        .iter()
        .all(|key| std::env::var(key).is_err())
    {
        // SAFETY: test setup runs single-threaded under the IAM env mutex.
        unsafe { std::env::set_var("SDKWORK_IM_ENVIRONMENT", "development") };
    }
}
