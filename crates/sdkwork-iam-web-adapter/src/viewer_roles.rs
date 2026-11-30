//! Resolves the IAM role codes a request's subject holds.
//!
//! Role-based catalog visibility (`DATA_VISIBILITY_POLICY_SPEC.md`) must never
//! trust a role list supplied by the caller, so the authorization scope carried
//! on the framework principal is resolved here from the IAM role bindings of
//! the authenticated subject.
//!
//! ## Why a cache
//!
//! The role bindings of one subject change rarely, but every request of a
//! catalog surface needs them. The lookup is one indexed query over
//! `iam_role_binding` / `iam_role`; this module keeps a short-lived, bounded
//! in-process map so a burst of list requests costs one query per subject per
//! TTL instead of one query per request. The TTL bounds staleness after a role
//! change; revocation of the *session* is still decided by the session row on
//! every request and is not cached here.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use sqlx::PgPool;

const ROLE_CACHE_TTL: Duration = Duration::from_secs(5);
const ROLE_CACHE_MAX_ENTRIES: usize = 8192;

type RoleKey = (String, String, String);

#[derive(Default)]
struct ViewerRoleCache {
    entries: Mutex<HashMap<RoleKey, (Instant, Vec<String>)>>,
}

impl ViewerRoleCache {
    fn get(&self, key: &RoleKey) -> Option<Vec<String>> {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let now = Instant::now();
        if let Some((inserted_at, roles)) = entries.get(key) {
            if now.duration_since(*inserted_at) > ROLE_CACHE_TTL {
                entries.remove(key);
                return None;
            }
            return Some(roles.clone());
        }
        None
    }

    fn insert(&self, key: RoleKey, roles: Vec<String>) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if !entries.contains_key(&key) && entries.len() >= ROLE_CACHE_MAX_ENTRIES {
            // Bounded capacity: correctness beats clever eviction. Dropping the
            // whole cache only costs a re-read of the role bindings.
            entries.clear();
        }
        entries.insert(key, (Instant::now(), roles));
    }
}

fn shared_cache() -> &'static ViewerRoleCache {
    static CACHE: OnceLock<ViewerRoleCache> = OnceLock::new();
    CACHE.get_or_init(ViewerRoleCache::default)
}

/// Canonical role-code form used by every visibility predicate: trimmed,
/// lowercase, sorted, and de-duplicated.
pub fn normalize_role_codes(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut codes: Vec<String> = values
        .into_iter()
        .map(|code| code.trim().to_ascii_lowercase())
        .filter(|code| !code.is_empty())
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

/// Resolves the role codes of one subject, reading through the short-lived
/// cache.
///
/// A lookup failure is logged and treated as "no roles", which can only narrow
/// visibility: the caller then reaches records open to every role, never a
/// restricted record.
pub async fn resolve_viewer_role_codes(
    pg: &PgPool,
    tenant_id: &str,
    user_id: &str,
    organization_id: Option<&str>,
) -> Vec<String> {
    let key = (
        tenant_id.to_owned(),
        user_id.to_owned(),
        organization_id.unwrap_or("").to_owned(),
    );
    if let Some(roles) = shared_cache().get(&key) {
        return roles;
    }

    let roles = match sdkwork_iam_bootstrap::resolve_standard_role_codes(
        pg,
        tenant_id,
        user_id,
        organization_id,
    )
    .await
    {
        Ok(roles) => normalize_role_codes(roles),
        Err(error) => {
            tracing::warn!(
                tenant_id = %tenant_id,
                user_id = %user_id,
                error = %error,
                "viewer role resolution failed; visibility falls back to roles-open records",
            );
            Vec::new()
        }
    };
    shared_cache().insert(key, roles.clone());
    roles
}

#[cfg(test)]
mod tests {
    use super::normalize_role_codes;

    #[test]
    fn role_codes_are_canonicalized() {
        assert_eq!(
            normalize_role_codes(vec![
                " Org_Admin ".to_string(),
                String::new(),
                "org_auditor".to_string(),
                "ORG_ADMIN".to_string(),
            ]),
            vec!["org_admin".to_string(), "org_auditor".to_string()],
        );
    }
}
