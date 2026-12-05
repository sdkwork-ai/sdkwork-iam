//! Invite program route contracts.
//!
//! These assert the *shape* of the invite surface, not the behaviour of the
//! database: which routes exist, which authentication profile each declares, and
//! which of them may be reached without a session. Those are the properties the
//! gateway and the SDK generators read, and getting them wrong either exposes an
//! invite operation anonymously or hides a public one behind a credential.

use sdkwork_routes_iam_app_api::{
    app_routes, HttpMethod, HttpRoute, IAM_CREDENTIAL_ENTRY_OPERATION_IDS,
};
use sdkwork_web_contract::RouteAuth;

/// The invite operations the App API publishes.
const INVITE_ROUTES: &[(&str, HttpMethod, &str, RouteAuth)] = &[
    (
        "/app/v3/api/iam/invite/policy",
        HttpMethod::Get,
        "invite.policy.retrieve",
        RouteAuth::CredentialEntryBootstrap,
    ),
    (
        "/app/v3/api/iam/invites/validate",
        HttpMethod::Post,
        "invites.validate.create",
        RouteAuth::CredentialEntryBootstrap,
    ),
    (
        "/app/v3/api/iam/invites/me",
        HttpMethod::Get,
        "invites.me.retrieve",
        RouteAuth::DualToken,
    ),
    (
        "/app/v3/api/iam/invites/claim",
        HttpMethod::Post,
        "invites.claim.create",
        RouteAuth::DualToken,
    ),
    (
        "/app/v3/api/iam/invites/statistics",
        HttpMethod::Get,
        "invites.statistics.retrieve",
        RouteAuth::DualToken,
    ),
    (
        "/app/v3/api/iam/invites/records",
        HttpMethod::Get,
        "invites.records.list",
        RouteAuth::DualToken,
    ),
    (
        "/app/v3/api/iam/invites/rewards",
        HttpMethod::Get,
        "invites.rewards.list",
        RouteAuth::DualToken,
    ),
];

#[test]
fn every_invite_operation_is_published_with_its_declared_auth_profile() {
    let routes = app_routes();
    for (path, method, operation_id, auth) in INVITE_ROUTES {
        let route = routes
            .iter()
            .find(|route| &route.path == path && route.method == *method)
            .unwrap_or_else(|| panic!("{operation_id} ({method:?} {path}) is not published"));
        assert_eq!(
            &route.operation_id, operation_id,
            "{path} must publish operation id {operation_id}"
        );
        assert_eq!(
            route.auth, *auth,
            "{operation_id} must declare its auth profile"
        );
    }
}

#[test]
fn invite_entry_operations_are_credential_entry_bootstrap() {
    // Registration and login ask the policy before a session exists, so these two
    // must be reachable with the tenant Access-Token alone. If they slipped to
    // `DualToken`, a sign-up form could never learn that a code is required.
    for operation_id in ["invite.policy.retrieve", "invites.validate.create"] {
        assert!(
            IAM_CREDENTIAL_ENTRY_OPERATION_IDS.contains(&operation_id),
            "{operation_id} must be listed as a credential-entry operation"
        );
    }
}

#[test]
fn invite_center_operations_require_a_dual_token_session() {
    // The invite centre reads and writes the caller's own relation, so an
    // anonymous caller must never reach it. Each of these binds the subject from
    // the verified session; a public profile would let one caller claim for
    // another.
    for (path, method, operation_id, _auth) in INVITE_ROUTES {
        if operation_id.starts_with("invite.policy") || operation_id.starts_with("invites.validate")
        {
            continue;
        }
        let route = app_routes()
            .into_iter()
            .find(|route| &route.path == path && route.method == *method)
            .expect("route published");
        assert_eq!(
            RouteAuth::DualToken,
            route.auth,
            "{operation_id} must require a session"
        );
    }
}

#[test]
fn invite_routes_never_declare_a_permission_that_does_not_exist_yet() {
    // The centre is self-service: a signed-in user reads their own code and
    // roster, so no permission gate is declared. A permission here would need a
    // seeded catalog code, and an unseeded one would make the invite centre
    // permanently forbidden on a fresh installation.
    for route in app_routes()
        .into_iter()
        .filter(|route| route.path.starts_with("/app/v3/api/iam/invite"))
    {
        assert!(
            route.required_permission.is_none(),
            "{} must not require a permission: {}",
            route.path,
            route
                .required_permission
                .unwrap_or_default()
        );
    }
}

#[test]
fn no_invite_route_accepts_a_client_supplied_tenant_selector() {
    // `API_SPEC.md` §10: the caller's tenant comes from the credential. An invite
    // path or query carrying a tenant id would create a second tenant authority.
    for route in app_routes()
        .into_iter()
        .filter(|route| route.path.starts_with("/app/v3/api/iam/invite"))
    {
        let lower = route.path.to_ascii_lowercase();
        for forbidden in ["tenant", "organization", "{tenantid}", "{organizationid}"] {
            assert!(
                !lower.contains(forbidden),
                "{} must not carry {forbidden}",
                route.path
            );
        }
    }
}

#[test]
fn the_invite_manifest_is_well_formed() {
    // Duplicate operation ids break SDK generation, and a duplicate
    // (method, path) silently shadows one handler.
    let routes: Vec<HttpRoute> = app_routes()
        .into_iter()
        .filter(|route| route.path.starts_with("/app/v3/api/iam/invite"))
        .collect();
    assert_eq!(INVITE_ROUTES.len(), routes.len(), "invite route count");
    let mut operation_ids = routes
        .iter()
        .map(|route| route.operation_id.clone())
        .collect::<Vec<_>>();
    operation_ids.sort();
    let total = operation_ids.len();
    operation_ids.dedup();
    assert_eq!(total, operation_ids.len(), "duplicate invite operation id");

    let mut keys = routes
        .iter()
        .map(|route| format!("{:?} {}", route.method, route.path))
        .collect::<Vec<_>>();
    keys.sort();
    let total = keys.len();
    keys.dedup();
    assert_eq!(total, keys.len(), "duplicate invite method/path");
}
