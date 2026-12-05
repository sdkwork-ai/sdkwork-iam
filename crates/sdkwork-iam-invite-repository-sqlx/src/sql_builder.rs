//! Audited SQL composition.
//!
//! `sqlx` 0.9 refuses an owned `String` — it can only prove safety for
//! `&'static str` — so any statement whose column list is assembled from a
//! shared constant must be wrapped in [`AssertSqlSafe`] after an explicit audit.
//!
//! The audit performed for every call site in this crate is: the assembled
//! fragment is one of the `const` column lists declared in [`crate::rows`] plus
//! fixed SQL text written at the call site. No caller-supplied value is ever
//! concatenated; every runtime value is bound as a parameter. [`audited`] exists
//! so that claim is made in exactly one place instead of being re-asserted
//! (and eventually mis-asserted) at each query.

use sqlx::AssertSqlSafe;

/// Marks an SQL string as audited and injection-safe.
///
/// # Panics
///
/// Never. This function does not validate at runtime: the guarantee comes from
/// construction, which is why every caller's assembled fragments are limited to
/// compile-time constants plus literal SQL.
#[must_use]
pub(crate) fn audited(sql: String) -> AssertSqlSafe<String> {
    AssertSqlSafe(sql)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audited_string_is_forwarded_unchanged() {
        let sql = audited("SELECT 1".to_owned());
        assert_eq!("SELECT 1", sql.0);
    }
}
