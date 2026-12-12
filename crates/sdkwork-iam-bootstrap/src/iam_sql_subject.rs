//! Parse IAM / web-framework string subject ids into SQL BIGINT scopes.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IamSqlSubjectParseError {
    InvalidTenantId,
    InvalidOrganizationId,
    InvalidUserId,
}

/// Returns true when the id uses a legacy opaque prefix or UUID shape that cannot map to SQL BIGINT.
pub fn is_legacy_opaque_iam_subject_id(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.starts_with("iamu_")
        || trimmed.starts_with("iamt_")
        || trimmed.starts_with("org_")
        || trimmed.starts_with("tenant_")
    {
        return true;
    }
    trimmed.contains('-') && trimmed.parse::<i64>().is_err()
}

pub fn parse_iam_sql_tenant_id(value: &str) -> Result<i64, IamSqlSubjectParseError> {
    parse_positive_iam_sql_subject_id(value, IamSqlSubjectParseError::InvalidTenantId)
}

pub fn parse_iam_sql_user_id(value: &str) -> Result<i64, IamSqlSubjectParseError> {
    parse_positive_iam_sql_subject_id(value, IamSqlSubjectParseError::InvalidUserId)
}

/// Parse an organization id into its SQL BIGINT subject scope.
///
/// Numeric ids (tenant sentinel `0`, snowflake ids) pass through.
/// String-plane organization ids (`iamorg-<uuid>` legacy organizations)
/// project deterministically via the canonical
/// `sdkwork_utils_rust::organization_scope_id` mapping instead of being
/// rejected or collapsed to `0`, so SQL-scope consumers (cloudrouter
/// subject projection, scope resolvers) resolve an enterprise session to
/// its own organization's lane. Blank and negative values stay invalid.
pub fn parse_iam_sql_organization_id(value: &str) -> Result<i64, IamSqlSubjectParseError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(IamSqlSubjectParseError::InvalidOrganizationId);
    }
    if let Ok(parsed) = trimmed.parse::<i64>() {
        return if parsed < 0 {
            Err(IamSqlSubjectParseError::InvalidOrganizationId)
        } else {
            Ok(parsed)
        };
    }
    Ok(sdkwork_utils_rust::mapped_organization_scope_id(trimmed) as i64)
}

fn parse_positive_iam_sql_subject_id(
    value: &str,
    error: IamSqlSubjectParseError,
) -> Result<i64, IamSqlSubjectParseError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(error);
    }
    let parsed = trimmed.parse::<i64>().map_err(|_| error)?;
    if parsed <= 0 {
        return Err(error);
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numeric_snowflake_ids() {
        assert_eq!(100_001, parse_iam_sql_tenant_id("100001").expect("tenant"));
        assert_eq!(30, parse_iam_sql_user_id("30").expect("user"));
        assert_eq!(0, parse_iam_sql_organization_id("0").expect("org"));
        assert_eq!(
            200_001,
            parse_iam_sql_organization_id("200001").expect("org")
        );
    }

    #[test]
    fn projects_string_plane_organization_ids_deterministically() {
        let enterprise = "iamorg-25d391c8-2a37-41f4-8b66-5d03f235147e";
        let mapped = parse_iam_sql_organization_id(enterprise).expect("enterprise org");
        assert_eq!(
            mapped,
            sdkwork_utils_rust::mapped_organization_scope_id(enterprise) as i64
        );
        assert!(mapped > 0, "mapped scope is never the tenant sentinel");
        assert_ne!(
            mapped,
            parse_iam_sql_organization_id("iamorg-00000000-0000-4000-8000-000000000001")
                .expect("other enterprise org"),
            "distinct enterprises must not merge"
        );
        assert!(parse_iam_sql_organization_id("").is_err());
        assert!(parse_iam_sql_organization_id("-1").is_err());
    }

    #[test]
    fn rejects_legacy_opaque_ids() {
        assert!(is_legacy_opaque_iam_subject_id(
            "iamu_0192ab3c-4d5e-7890-abcd-ef1234567890"
        ));
        assert!(is_legacy_opaque_iam_subject_id(
            "550e8400-e29b-41d4-a716-446655440000"
        ));
        assert!(!is_legacy_opaque_iam_subject_id("40003"));
    }
}
