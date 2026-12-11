use sdkwork_iam_web_adapter::IamAuthorizationPolicy;
use sdkwork_web_core::{
    AuthorizationPolicy, HttpMethod, HttpRoute, HttpRouteManifest, RouteAuth, ServerRequestId,
    WebApiSurface, WebAuthMode, WebLoginScope, WebRequestContext, WebRequestPrincipal,
    WebTransportFacts,
};

fn backend_context(login_scope: WebLoginScope, organization_id: Option<&str>) -> WebRequestContext {
    WebRequestContext {
        request_id: ServerRequestId("req-login-scope".to_owned()),
        api_surface: WebApiSurface::BackendApi,
        auth_mode: WebAuthMode::DualToken,
        principal: Some(
            WebRequestPrincipal::builder()
                .tenant_id("100001")
                .user_id("1")
                .login_scope(login_scope)
                .organization_id(organization_id.map(str::to_string))
                .app_id("app-1")
                .build(),
        ),
        transport: WebTransportFacts {
            path: "/backend/v3/api/iam/users".to_owned(),
            method: "GET".to_owned(),
            auth_token_present: true,
            access_token_present: true,
            api_key_present: false,
            ingress_token_present: false,
            oauth_bearer_present: false,
            agent_token_present: false,
        },
        locale: None,
        client_kind: None,
        operation: None,
        trace_id: None,
        idempotency_key: None,
    }
}

fn app_context(login_scope: WebLoginScope, organization_id: Option<&str>) -> WebRequestContext {
    WebRequestContext {
        request_id: ServerRequestId("req-app-login-scope".to_owned()),
        api_surface: WebApiSurface::AppApi,
        auth_mode: WebAuthMode::DualToken,
        principal: Some(
            WebRequestPrincipal::builder()
                .tenant_id("100001")
                .user_id("1")
                .login_scope(login_scope)
                .organization_id(organization_id.map(str::to_string))
                .app_id("app-1")
                .build(),
        ),
        transport: WebTransportFacts {
            path: "/app/v3/api/iam/users/current".to_owned(),
            method: "GET".to_owned(),
            auth_token_present: true,
            access_token_present: true,
            api_key_present: false,
            ingress_token_present: false,
            oauth_bearer_present: false,
            agent_token_present: false,
        },
        locale: None,
        client_kind: None,
        operation: None,
        trace_id: None,
        idempotency_key: None,
    }
}

#[test]
fn backend_api_allows_personal_tenant_login_scope() {
    let policy = IamAuthorizationPolicy::new(HttpRouteManifest::new(&[]));
    policy
        .authorize(
            &backend_context(WebLoginScope::Tenant, None),
            Some("iam.users.list"),
        )
        .expect("tenant login scope must pass backend gate");
}

#[test]
fn backend_api_allows_organization_scope_without_active_organization_id() {
    let policy = IamAuthorizationPolicy::new(HttpRouteManifest::new(&[]));

    for organization_id in [None, Some(""), Some("0")] {
        policy
            .authorize(
                &backend_context(WebLoginScope::Organization, organization_id),
                Some("iam.users.list"),
            )
            .expect("organization scope without org id must pass backend gate");
    }
}

#[test]
fn backend_api_allows_organization_login_context() {
    let policy = IamAuthorizationPolicy::new(HttpRouteManifest::new(&[]));

    policy
        .authorize(
            &backend_context(WebLoginScope::Organization, Some("org-1")),
            Some("iam.users.list"),
        )
        .expect("organization login context should pass backend gate");
}

fn org_scoped_manifest() -> HttpRouteManifest {
    HttpRouteManifest::new(&[
        HttpRoute::new(
            HttpMethod::Post,
            "/backend/v3/api/iam/organizations/{organizationId}/memberships",
            "iam",
            "iam.memberships.create",
            RouteAuth::DualToken,
        )
        .with_required_permission("iam.memberships.create"),
        HttpRoute::new(
            HttpMethod::Get,
            "/backend/v3/api/iam/tenants",
            "iam",
            "iam.tenants.list",
            RouteAuth::DualToken,
        )
        .with_required_permission("iam.tenants.read"),
    ])
}

fn backend_context_with_permissions(
    login_scope: WebLoginScope,
    organization_id: Option<&str>,
    permissions: &[&str],
) -> WebRequestContext {
    let mut ctx = backend_context(login_scope, organization_id);
    if let Some(principal) = ctx.principal.as_mut() {
        principal.scopes.permission_scope = permissions.iter().map(|p| p.to_string()).collect();
    }
    ctx
}

#[test]
fn personal_session_is_denied_organization_scoped_writes() {
    let policy = IamAuthorizationPolicy::new(org_scoped_manifest());
    let ctx = backend_context_with_permissions(
        WebLoginScope::Tenant,
        None,
        &["iam.memberships.create"],
    );
    assert!(
        policy.authorize(&ctx, Some("iam.memberships.create")).is_err(),
        "personal sessions must not exercise organization-scoped writes"
    );
}

#[test]
fn organization_session_may_exercise_organization_scoped_writes() {
    let policy = IamAuthorizationPolicy::new(org_scoped_manifest());
    let ctx = backend_context_with_permissions(
        WebLoginScope::Organization,
        Some("org-1"),
        &["iam.memberships.create"],
    );
    policy
        .authorize(&ctx, Some("iam.memberships.create"))
        .expect("organization session with the route permission must pass");
}

#[test]
fn platform_wildcard_personal_session_bypasses_organization_gate() {
    let policy = IamAuthorizationPolicy::new(org_scoped_manifest());
    let ctx = backend_context_with_permissions(
        WebLoginScope::Tenant,
        None,
        &["*", "iam.memberships.create"],
    );
    policy
        .authorize(&ctx, Some("iam.memberships.create"))
        .expect("platform wildcard grant must pass the organization gate");
}

#[test]
fn personal_session_keeps_tenant_scoped_operations() {
    let policy = IamAuthorizationPolicy::new(org_scoped_manifest());
    let ctx =
        backend_context_with_permissions(WebLoginScope::Tenant, None, &["iam.tenants.read"]);
    policy
        .authorize(&ctx, Some("iam.tenants.list"))
        .expect("tenant-scoped operations stay available to personal sessions");
}

#[test]
fn app_api_allows_personal_tenant_login_scope() {
    let policy = IamAuthorizationPolicy::new(HttpRouteManifest::new(&[]));

    policy
        .authorize(
            &app_context(WebLoginScope::Tenant, None),
            Some("users.current.retrieve"),
        )
        .expect("personal login scope should remain valid on app api");
}
