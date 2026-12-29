//! IAM re-exports the shared database OEM binding resolver.
//!
//! Authority: `OEM_DEPLOYMENT_SPEC.md` sections 3, 4, and 7.2 and
//! `DATABASE_FRAMEWORK_SPEC.md` section 8.5. Keeping one resolver in
//! `sdkwork-database-lifecycle` ensures every SDKWork database module selects
//! the same domain-bound OEM scope and capabilities.
pub use sdkwork_database_lifecycle::oem_binding::*;
