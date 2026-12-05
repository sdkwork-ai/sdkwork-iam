//! Redacted persistence errors.
//!
//! SQL failures are logged with their detail but surfaced to callers with a
//! stable operation label only, because a driver error can carry SQL text and
//! bound parameters (`SECURITY_SPEC.md`). The label is enough to correlate a
//! failure with a log line.

use std::sync::Arc;

use sdkwork_iam_invite_service::InviteDomainError;
use thiserror::Error;

/// A storage failure from an invite repository.
#[derive(Debug, Error)]
pub enum InviteRepositoryError {
    /// The database rejected or failed the statement.
    #[error("invite storage failure during {operation}")]
    Storage {
        /// Stable operation label containing no scope or payload data.
        operation: &'static str,
        /// Driver failure.
        #[source]
        source: Arc<sqlx::Error>,
    },
    /// A decoded row violated the domain's expectation.
    #[error("invite stored row is not decodable during {operation}")]
    Decode {
        /// Stable operation label.
        operation: &'static str,
        /// Canonical detail.
        detail: &'static str,
    },
}

impl InviteRepositoryError {
    /// Wraps a driver failure, logging the detail and keeping the label stable.
    #[must_use]
    pub fn storage(operation: &'static str, source: sqlx::Error) -> Self {
        // The driver message may contain SQL or bound values, so it is logged
        // with tracing for operators but never returned across the port.
        tracing::warn!(
            operation,
            error = %source,
            "invite repository statement failed"
        );
        Self::Storage {
            operation,
            source: Arc::new(source),
        }
    }

    /// Wraps a decode failure.
    #[must_use]
    pub const fn decode(operation: &'static str, detail: &'static str) -> Self {
        Self::Decode { operation, detail }
    }

    /// The stable operation label.
    #[must_use]
    pub const fn operation(&self) -> &'static str {
        match self {
            Self::Storage { operation, .. } | Self::Decode { operation, .. } => operation,
        }
    }
}

impl From<InviteRepositoryError> for InviteDomainError {
    fn from(error: InviteRepositoryError) -> Self {
        // Preserve the retryable classification: a storage failure is always
        // retryable, so the API layer can answer 503 rather than 400.
        Self::infrastructure(
            error.operation(),
            std::io::Error::other(error.to_string()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_error_reports_its_operation() {
        let error = InviteRepositoryError::decode("load_policy", "missing column");
        assert_eq!("load_policy", error.operation());
    }

    #[test]
    fn repository_error_becomes_retryable_domain_error() {
        let error = InviteRepositoryError::decode("load_policy", "missing column");
        let domain: InviteDomainError = error.into();
        assert!(domain.is_retryable());
        assert!(domain.reason().is_none());
    }

    #[test]
    fn storage_error_keeps_a_stable_operation_label() {
        let error = InviteRepositoryError::storage(
            "insert_code",
            sqlx::Error::Protocol("boom".to_owned()),
        );
        assert_eq!("insert_code", error.operation());
    }
}
