use sdkwork_web_core::{
    AuthorizationPolicy, HttpRouteManifest, ManifestAuthorizationPolicy, WebFrameworkError,
    WebLoginScope, WebRequestContext,
};

/// IAM authorization policy: manifest principal + per-route permission checks,
/// plus the backend surface login-scope gate (PERMISSION_STANDARD_SPEC).
///
/// Backend APIs accept both organization logins and tenant-level logins
/// (`login_scope = TENANT` with `organization_id = 0` or absent) for
/// tenant/platform operations. Organization-scoped operations — routes
/// nested under an `{organizationId}` or carrying an organization-domain
/// write permission — additionally require an ORGANIZATION session (or a
/// platform wildcard grant): a personal session alone never authorizes
/// enterprise-console operations, even when the person holds the
/// membership persistently. Authorization stays principal- and
/// permission-driven; per-route `required_permission` (and host-level admin
/// boundaries such as `cloudrouter.admin.access`) gate the actual
/// operations.
#[derive(Clone, Debug)]
pub struct IamAuthorizationPolicy {
    manifest_policy: ManifestAuthorizationPolicy,
    manifest: HttpRouteManifest,
}

impl IamAuthorizationPolicy {
    pub fn new(manifest: HttpRouteManifest) -> Self {
        Self {
            manifest_policy: ManifestAuthorizationPolicy::new(manifest.clone()),
            manifest,
        }
    }
}

/// Organization-domain write permissions that only an organization session
/// (or a platform wildcard grant) may exercise.
const ORGANIZATION_WRITE_PERMISSION_PREFIXES: [&str; 8] = [
    "iam.organizations.",
    "iam.memberships.",
    "iam.departments.",
    "iam.positions.",
    "iam.assignments.",
    "iam.groups.",
    "iam.group_members.",
    "iam.role_bindings.",
];

fn is_organization_write_permission(permission: &str) -> bool {
    ORGANIZATION_WRITE_PERMISSION_PREFIXES
        .iter()
        .any(|prefix| permission.starts_with(prefix))
        && !permission.ends_with(".read")
}

fn has_platform_wildcard(ctx: &WebRequestContext) -> bool {
    ctx.principal.as_ref().is_some_and(|principal| {
        principal
            .scopes
            .permission_scope
            .iter()
            .any(|permission| permission == "*")
    })
}

impl AuthorizationPolicy for IamAuthorizationPolicy {
    fn authorize(
        &self,
        ctx: &WebRequestContext,
        operation_id: Option<&str>,
    ) -> Result<(), WebFrameworkError> {
        self.manifest_policy.authorize(ctx, operation_id)?;
        // Backend surface gate: organization-scoped operations require an
        // organization session. Personal (TENANT) sessions keep access to
        // tenant/platform operations and directory reads through their own
        // permission scope, but enterprise-console writes are denied.
        let Some(principal) = ctx.principal.as_ref() else {
            return Ok(());
        };
        if principal.login_scope() != WebLoginScope::Tenant || has_platform_wildcard(ctx) {
            return Ok(());
        }
        let Some(operation_id) = operation_id else {
            return Ok(());
        };
        let Some(route) = self
            .manifest
            .routes()
            .iter()
            .find(|route| route.operation_id == operation_id)
        else {
            return Ok(());
        };
        let organization_scoped = route.path.contains("{organizationId}")
            || route
                .required_permission
                .is_some_and(is_organization_write_permission);
        if organization_scoped {
            return Err(WebFrameworkError::forbidden(
                "organization login scope is required for this operation",
            ));
        }
        Ok(())
    }
}
