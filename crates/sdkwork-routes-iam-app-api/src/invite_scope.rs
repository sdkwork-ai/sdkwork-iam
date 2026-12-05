//! Shared helpers for the invite routes of both API surfaces.
//!
//! The App API and Backend API differ in authorization, not in invite
//! mechanics, so the organization-scope resolution, the identifier generator,
//! and the page bounds live here instead of being copied into each route crate.

use sdkwork_iam_invite_service::{InviteDomainError, InviteIdGenerator};

/// Resolves the organization scope of a request into its canonical form.
///
/// A tenant-level request carries the `"0"` sentinel, never an absent value, so
/// every invite row written at tenant level shares one representation and the
/// tenant-wide reward rules a console configures are the ones the runtime reads
/// (`API_SPEC.md` §10.4).
pub fn organization_scope(ctx: &sdkwork_web_core::WebRequestContext) -> String {
    sdkwork_iam_context_service::normalize_resolved_organization_scope(ctx.organization_id())
}

/// Clamps a list request to the platform bounds.
///
/// A crafted page size must not let one request pull the whole ledger, and a
/// zero or negative page must not become a negative SQL offset
/// (`PAGINATION_SPEC.md`).
#[must_use]
pub fn normalize_page(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.filter(|value| *value >= 1).unwrap_or(1).min(100_000);
    let page_size = page_size
        .filter(|value| *value >= 1)
        .unwrap_or(20)
        .min(200);
    (page, page_size)
}

/// Identifier generator for invite rows.
///
/// Invite rows use opaque UUIDv7 identifiers rather than sequential integers:
/// an invite code id leaks nothing (when it was created, how many came before
/// it), an opaque id is safe to expose in a share link, and it never needs a
/// numeric round-trip in a browser (`API_SPEC.md` §13.6).
#[derive(Debug, Clone, Copy, Default)]
pub struct InviteUuidGenerator;

impl InviteUuidGenerator {
    /// Builds the generator.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl InviteIdGenerator for InviteUuidGenerator {
    fn next_id(&self, resource: &'static str) -> Result<String, InviteDomainError> {
        let _ = resource;
        // UUIDv7 is time-ordered, so ids still sort by creation for an operator
        // scanning the ledger, without exposing a guessable sequence.
        Ok(uuid::Uuid::now_v7().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_produces_distinct_opaque_ids() {
        let generator = InviteUuidGenerator::new();
        let first = generator.next_id("iam_invite_code").expect("id");
        let second = generator.next_id("iam_invite_code").expect("id");
        assert_ne!(first, second);
        assert_eq!(36, first.len(), "uuid canonical form");
        assert!(first.contains('-'));
    }

    #[test]
    fn page_bounds_are_clamped() {
        assert_eq!((1, 20), normalize_page(None, None));
        // A zero/negative page becomes the first page, and a zero page size is
        // replaced by the default rather than clamped to 1: asking for "no rows"
        // is a client bug, and answering with an empty page hides it.
        assert_eq!((1, 20), normalize_page(Some(0), Some(0)));
        assert_eq!((1, 20), normalize_page(Some(-5), Some(-1)));
        assert_eq!((1, 200), normalize_page(Some(1), Some(10_000)));
        assert_eq!((3, 50), normalize_page(Some(3), Some(50)));
    }
}
