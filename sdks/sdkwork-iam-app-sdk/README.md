# SDKWork IAM App SDK

This SDK family is generated from the `sdkwork-iam-app-api` authority contract for `/app/v3/api`.

## Contract

- SDK family: `sdkwork-iam-app-sdk`
- API authority: `sdkwork-iam-app-api`
- API prefix: `/app/v3/api`
- Audience: app, desktop, mobile, H5, and user-facing clients
- Auth mode: `Authorization: Bearer <auth_token>` plus `Access-Token: <access_token>` for protected operations
- Request context: server middleware resolves `AppRequestContext`; clients must not send `X-Request-Id`

Client responsibilities:

- Construct the generated SDK through application bootstrap.
- Set `auth_token` and `access_token` through generated SDK auth/bootstrap APIs.
- Call typed resource methods generated from `tag + dotted operationId`.
- Never parse tokens for tenant, organization, or user decisions.
- Never generate or send `X-Request-Id`.
- Never replace a missing appbase method with raw HTTP.

Server framework responsibilities:

- Classify `/app/v3/api` as `app-api`.
- Resolve `AppRequestContext` through `AuthTokenParser` and `AccessTokenParser`.
- Reject inconsistent tenant, organization, user, session, or app claims.
- Execute the standard interceptor chain for CORS, method guard, cross-site request protection, SQL injection request guard, request size, rate limit, idempotency, authentication, authorization, tenant isolation, logging, audit, secure response headers, and server request identity.

## Generation

Run from `sdkwork-iam`:

```bash
pnpm run api:materialize
pnpm run sdk:generate:app
```

Cross-platform entrypoint:

```bash
node sdks/sdkwork-iam-app-sdk/bin/generate-sdk.mjs
```

All generated language workspaces inherit the family name:

- `sdkwork-iam-app-sdk-typescript`
- `sdkwork-iam-app-sdk-dart`
- `sdkwork-iam-app-sdk-python`
- `sdkwork-iam-app-sdk-go`
- `sdkwork-iam-app-sdk-java`
- `sdkwork-iam-app-sdk-kotlin`
- `sdkwork-iam-app-sdk-swift`
- `sdkwork-iam-app-sdk-csharp`
- `sdkwork-iam-app-sdk-flutter`
- `sdkwork-iam-app-sdk-rust`
- `sdkwork-iam-app-sdk-php`
- `sdkwork-iam-app-sdk-ruby`

The wrapper calls `..\sdkwork-sdk-generator\bin\sdkgen.js` with `--standard-profile sdkwork-v3`.

## SDKWork Documentation Contract

Domain: platform
Capability: iam-app-sdk
Package type: sdk-family
Status: standard

### Public API

Public exports are declared in `specs/component.spec.json` under `contracts.publicExports`.

### Required SDK Surface

- None declared in `specs/component.spec.json`.

### Configuration

Configuration keys and runtime entrypoints are declared in `specs/component.spec.json`.

### SaaS/Private/Local Behavior

This module follows the canonical standards linked from `specs/component.spec.json`, including deployment and runtime configuration rules where applicable.

### Security

Do not add secrets, live tokens, manual auth headers, or app-local credential handling to this module.

### Extension Points

Extension points are limited to declared public exports, runtime entrypoints, SDK clients, events, and config keys.

### Verification

- `pnpm run verify`
- `node tools/generators/materialize-iam-v3-openapi-boundaries.mjs`
- `node sdks/sdkwork-iam-app-sdk/bin/generate-sdk.mjs`

### Owner And Status

Owner and lifecycle status are tracked in `specs/component.spec.json`.

<!-- sdkwork:sdk-docs:start -->
<!-- sdkwork-docs:hash=d6583af0f34cfa0b881e3b4779d11dbe2f8020b91ab186864d0720c403ccbb81 template=1 -->
## SDK Capability Reference (Generated)

> Generated from `sdk-manifest.json`, `specs/component.spec.json`, and the family OpenAPI contract by `sdkwork-specs/tools/sync-sdk-docs.mjs`. Do not edit this block by hand; run the sync command after regenerating the SDK.

### Contract

| Fact | Value |
| --- | --- |
| Title | SDKWork IAM App API SDK |
| SDK family | `sdkwork-iam-app-sdk` |
| SDK owner | `sdkwork-iam` |
| API authority | `sdkwork-iam-app-api` |
| Surface | `app-api` |
| API prefix | `/app/v3/api` |
| Protocol | `http-openapi` |
| Auth | anonymous, credential-entry-bootstrap, dual-token, refresh-token |
| Primary client | `see generated README` |
| License | `AGPL-3.0-or-later` |

### Resource Operations

| Resource | Action | HTTP | Auth | Call path | Summary |
| --- | --- | --- | --- | --- | --- |
| `auth.bindingSessions` | `create` | `POST /app/v3/api/auth/binding_sessions` | credential-entry-bootstrap | `auth.bindingSessions.create` | Binding Sessions create. |
| `auth.bindingSessions.verificationCodeRequests` | `create` | `POST /app/v3/api/auth/binding_sessions/verification_code_requests` | credential-entry-bootstrap | `auth.bindingSessions.verificationCodeRequests.create` | Binding Sessions verification Code Requests create. |
| `auth.passwordResetRequests` | `create` | `POST /app/v3/api/auth/password_reset_requests` | credential-entry-bootstrap | `auth.passwordResetRequests.create` | Password Reset Requests create. |
| `auth.passwordResets` | `create` | `POST /app/v3/api/auth/password_resets` | credential-entry-bootstrap | `auth.passwordResets.create` | Password Resets create. |
| `auth.registrations` | `create` | `POST /app/v3/api/auth/registrations` | credential-entry-bootstrap | `auth.registrations.create` | Registrations create. |
| `auth.sessions` | `create` | `POST /app/v3/api/auth/sessions` | credential-entry-bootstrap | `auth.sessions.create` | Sessions create. |
| `auth.sessions.current` | `retrieve` | `GET /app/v3/api/auth/sessions/current` | dual-token | `auth.sessions.current.retrieve` | Sessions current retrieve. |
| `auth.sessions.current` | `update` | `PATCH /app/v3/api/auth/sessions/current` | dual-token | `auth.sessions.current.update` | Sessions current update. |
| `auth.sessions.current` | `delete` | `DELETE /app/v3/api/auth/sessions/current` | dual-token | `auth.sessions.current.delete` | Sessions current delete. |
| `auth.sessions.current` | `logout` | `POST /app/v3/api/auth/sessions/current/logout` | anonymous | `auth.sessions.current.logout` | Sessions current logout. |
| `auth.sessions.loginContextSelection` | `create` | `POST /app/v3/api/auth/sessions/login_context_selection` | credential-entry-bootstrap | `auth.sessions.loginContextSelection.create` | Sessions login Context Selection create. |
| `auth.sessions.organizationSelection` | `create` | `POST /app/v3/api/auth/sessions/organization_selection` | credential-entry-bootstrap | `auth.sessions.organizationSelection.create` | Sessions organization Selection create. |
| `auth.sessions` | `refresh` | `POST /app/v3/api/auth/sessions/refresh` | refresh-token | `auth.sessions.refresh` | Sessions refresh. |
| `auth.verificationCodeRequests` | `create` | `POST /app/v3/api/auth/verification_code_requests` | credential-entry-bootstrap | `auth.verificationCodeRequests.create` | Verification Code Requests create. |
| `iam.appAccessTokens` | `create` | `POST /app/v3/api/iam/app_access_tokens` | dual-token | `iam.appAccessTokens.create` | App Access Tokens create. |
| `iam.departmentAssignments` | `list` | `GET /app/v3/api/iam/department_assignments` | dual-token | `iam.departmentAssignments.list` | Department Assignments list. |
| `iam.departments` | `list` | `GET /app/v3/api/iam/departments` | dual-token | `iam.departments.list` | Departments list. |
| `iam.departments.tree` | `retrieve` | `GET /app/v3/api/iam/departments/tree` | dual-token | `iam.departments.tree.retrieve` | Departments tree retrieve. |
| `iam.enterpriseCertificationProfiles` | `list` | `GET /app/v3/api/iam/enterprise_certification_profiles` | dual-token | `iam.enterpriseCertificationProfiles.list` | Enterprise Certification Profiles list. |
| `iam.enterpriseCertificationEvidence` | `create` | `POST /app/v3/api/iam/enterprise_certifications/evidence` | dual-token | `iam.enterpriseCertificationEvidence.create` | Enterprise Certification Evidence create. |
| `iam.invite.policy` | `retrieve` | `GET /app/v3/api/iam/invite/policy` | credential-entry-bootstrap | `iam.invite.policy.retrieve` | Invite policy retrieve. |
| `iam.invites.claim` | `create` | `POST /app/v3/api/iam/invites/claim` | dual-token | `iam.invites.claim.create` | Invites claim create. |
| `iam.invites.me` | `retrieve` | `GET /app/v3/api/iam/invites/me` | dual-token | `iam.invites.me.retrieve` | Invites me retrieve. |
| `iam.invites.records` | `list` | `GET /app/v3/api/iam/invites/records` | dual-token | `iam.invites.records.list` | Invites records list. |
| `iam.invites.rewards` | `list` | `GET /app/v3/api/iam/invites/rewards` | dual-token | `iam.invites.rewards.list` | Invites rewards list. |
| `iam.invites.statistics` | `retrieve` | `GET /app/v3/api/iam/invites/statistics` | dual-token | `iam.invites.statistics.retrieve` | Invites statistics retrieve. |
| `iam.invites.validate` | `create` | `POST /app/v3/api/iam/invites/validate` | credential-entry-bootstrap | `iam.invites.validate.create` | Invites validate create. |
| `iam.oauth.officialAccountSettings` | `retrieve` | `GET /app/v3/api/iam/oauth/official_account_settings` | dual-token | `iam.oauth.officialAccountSettings.retrieve` | Oauth official Account Settings retrieve. |
| `iam.oauth.officialAccounts` | `list` | `GET /app/v3/api/iam/oauth/official_accounts` | dual-token | `iam.oauth.officialAccounts.list` | Oauth official Accounts list. |
| `iam.oauth.officialAccounts` | `create` | `POST /app/v3/api/iam/oauth/official_accounts` | dual-token | `iam.oauth.officialAccounts.create` | Oauth official Accounts create. |
| `iam.oauth.officialAccounts` | `retrieve` | `GET /app/v3/api/iam/oauth/official_accounts/{officialAccountId}` | dual-token | `iam.oauth.officialAccounts.retrieve` | Oauth official Accounts retrieve. |
| `iam.oauth.officialAccounts` | `update` | `PATCH /app/v3/api/iam/oauth/official_accounts/{officialAccountId}` | dual-token | `iam.oauth.officialAccounts.update` | Oauth official Accounts update. |
| `iam.oauth.officialAccounts` | `delete` | `DELETE /app/v3/api/iam/oauth/official_accounts/{officialAccountId}` | dual-token | `iam.oauth.officialAccounts.delete` | Oauth official Accounts delete. |
| `iam.oauth.officialAccounts.customMenus` | `publish` | `POST /app/v3/api/iam/oauth/official_accounts/{officialAccountId}/custom_menus/publish` | dual-token | `iam.oauth.officialAccounts.customMenus.publish` | Oauth official Accounts custom Menus publish. |
| `iam.oauth.officialAccounts.customMenus` | `rollback` | `POST /app/v3/api/iam/oauth/official_accounts/{officialAccountId}/custom_menus/rollback` | dual-token | `iam.oauth.officialAccounts.customMenus.rollback` | Oauth official Accounts custom Menus rollback. |
| `iam.oauth.officialAccounts.customMenus` | `sync` | `POST /app/v3/api/iam/oauth/official_accounts/{officialAccountId}/custom_menus/sync` | dual-token | `iam.oauth.officialAccounts.customMenus.sync` | Oauth official Accounts custom Menus sync. |
| `iam.organizationMemberships` | `list` | `GET /app/v3/api/iam/organization_memberships` | dual-token | `iam.organizationMemberships.list` | Organization Memberships list. |
| `iam.organizations` | `list` | `GET /app/v3/api/iam/organizations` | dual-token | `iam.organizations.list` | Organizations list. |
| `iam.organizations.enterpriseCertification` | `retrieve` | `GET /app/v3/api/iam/organizations/{organizationId}/enterprise_certification` | dual-token | `iam.organizations.enterpriseCertification.retrieve` | Organizations enterprise Certification retrieve. |
| `iam.organizations.enterpriseCertification` | `create` | `POST /app/v3/api/iam/organizations/{organizationId}/enterprise_certification` | dual-token | `iam.organizations.enterpriseCertification.create` | Organizations enterprise Certification create. |
| `iam.organizations.enterpriseCertification.resubmissions` | `create` | `POST /app/v3/api/iam/organizations/{organizationId}/enterprise_certification/resubmissions` | dual-token | `iam.organizations.enterpriseCertification.resubmissions.create` | Organizations enterprise Certification resubmissions create. |
| `iam.organizations.members` | `list` | `GET /app/v3/api/iam/organizations/{organizationId}/members` | dual-token | `iam.organizations.members.list` | Organizations members list. |
| `iam.organizations.tree` | `retrieve` | `GET /app/v3/api/iam/organizations/tree` | dual-token | `iam.organizations.tree.retrieve` | Organizations tree retrieve. |
| `iam.personaCatalog` | `retrieve` | `GET /app/v3/api/iam/persona_catalog` | dual-token | `iam.personaCatalog.retrieve` | Persona Catalog retrieve. |
| `iam.positionAssignments` | `list` | `GET /app/v3/api/iam/position_assignments` | dual-token | `iam.positionAssignments.list` | Position Assignments list. |
| `iam.positions` | `list` | `GET /app/v3/api/iam/positions` | dual-token | `iam.positions.list` | Positions list. |
| `iam.roleBindings` | `list` | `GET /app/v3/api/iam/role_bindings` | dual-token | `iam.roleBindings.list` | Role Bindings list. |
| `iam.users.current` | `retrieve` | `GET /app/v3/api/iam/users/current` | dual-token | `iam.users.current.retrieve` | Users current retrieve. |
| `iam.users.current` | `update` | `PATCH /app/v3/api/iam/users/current` | dual-token | `iam.users.current.update` | Users current update. |
| `iam.users.current.emailBindings` | `create` | `POST /app/v3/api/iam/users/current/email_bindings` | dual-token | `iam.users.current.emailBindings.create` | Users current email Bindings create. |
| `iam.users.current.emailBindings` | `delete` | `DELETE /app/v3/api/iam/users/current/email_bindings` | dual-token | `iam.users.current.emailBindings.delete` | Users current email Bindings delete. |
| `iam.users.current.password` | `update` | `PATCH /app/v3/api/iam/users/current/password` | dual-token | `iam.users.current.password.update` | Users current password update. |
| `iam.users.current.persona` | `retrieve` | `GET /app/v3/api/iam/users/current/persona` | dual-token | `iam.users.current.persona.retrieve` | Users current persona retrieve. |
| `iam.users.current.persona` | `update` | `PUT /app/v3/api/iam/users/current/persona` | dual-token | `iam.users.current.persona.update` | Users current persona update. |
| `iam.users.current.persona` | `delete` | `DELETE /app/v3/api/iam/users/current/persona` | dual-token | `iam.users.current.persona.delete` | Users current persona delete. |
| `iam.users.current.phoneBindings` | `create` | `POST /app/v3/api/iam/users/current/phone_bindings` | dual-token | `iam.users.current.phoneBindings.create` | Users current phone Bindings create. |
| `iam.users.current.phoneBindings` | `delete` | `DELETE /app/v3/api/iam/users/current/phone_bindings` | dual-token | `iam.users.current.phoneBindings.delete` | Users current phone Bindings delete. |
| `oauth.accountLinks` | `list` | `GET /app/v3/api/oauth/account_links` | dual-token | `oauth.accountLinks.list` | Account Links list. |
| `oauth.accountLinks` | `delete` | `DELETE /app/v3/api/oauth/account_links/{accountLinkId}` | dual-token | `oauth.accountLinks.delete` | Account Links delete. |
| `oauth.authorizationUrls` | `create` | `POST /app/v3/api/oauth/authorization_urls` | credential-entry-bootstrap | `oauth.authorizationUrls.create` | Authorization Urls create. |
| `oauth.authorizations` | `create` | `POST /app/v3/api/oauth/authorizations` | anonymous | `oauth.authorizations.create` | Authorizations create. |
| `oauth.authorizations.completions` | `create` | `POST /app/v3/api/oauth/authorizations/{authorizationStateId}/completions` | dual-token | `oauth.authorizations.completions.create` | Authorizations completions create. |
| `oauth.callbacks` | `retrieve` | `GET /app/v3/api/oauth/callbacks/{providerCode}` | credential-entry-bootstrap | `oauth.callbacks.retrieve` | Callbacks retrieve. |
| `oauth.callbacks` | `create` | `POST /app/v3/api/oauth/callbacks/{providerCode}` | credential-entry-bootstrap | `oauth.callbacks.create` | Callbacks create. |
| `oauth.deviceAuthorizations` | `create` | `POST /app/v3/api/oauth/device_authorizations` | anonymous | `oauth.deviceAuthorizations.create` | Device Authorizations create. |
| `oauth.deviceAuthorizations` | `retrieve` | `GET /app/v3/api/oauth/device_authorizations/{deviceAuthorizationId}` | anonymous | `oauth.deviceAuthorizations.retrieve` | Device Authorizations retrieve. |
| `oauth.deviceAuthorizations.passwordCompletions` | `create` | `POST /app/v3/api/oauth/device_authorizations/{deviceAuthorizationId}/password_completions` | credential-entry-bootstrap | `oauth.deviceAuthorizations.passwordCompletions.create` | Device Authorizations password Completions create. |
| `oauth.deviceAuthorizations.scans` | `create` | `POST /app/v3/api/oauth/device_authorizations/{deviceAuthorizationId}/scans` | credential-entry-bootstrap | `oauth.deviceAuthorizations.scans.create` | Device Authorizations scans create. |
| `oauth.deviceAuthorizations.sessionCompletions` | `create` | `POST /app/v3/api/oauth/device_authorizations/{deviceAuthorizationId}/session_completions` | credential-entry-bootstrap | `oauth.deviceAuthorizations.sessionCompletions.create` | Device Authorizations session Completions create. |
| `oauth.deviceAuthorizations.sessionExchanges` | `create` | `POST /app/v3/api/oauth/device_authorizations/{deviceAuthorizationId}/session_exchanges` | anonymous | `oauth.deviceAuthorizations.sessionExchanges.create` | Device Authorizations session Exchanges create. |
| `oauth.grants` | `list` | `GET /app/v3/api/oauth/grants` | dual-token | `oauth.grants.list` | Grants list. |
| `oauth.grants` | `delete` | `DELETE /app/v3/api/oauth/grants/{grantId}` | dual-token | `oauth.grants.delete` | Grants delete. |
| `oauth.loginFollowQr` | `retrieve` | `GET /app/v3/api/oauth/login_follow_qr` | credential-entry-bootstrap | `oauth.loginFollowQr.retrieve` | Login Follow Qr retrieve. |
| `oauth.miniProgramSessions` | `create` | `POST /app/v3/api/oauth/mini_program_sessions` | credential-entry-bootstrap | `oauth.miniProgramSessions.create` | Mini Program Sessions create. |
| `oauth.phoneBindingSessions` | `create` | `POST /app/v3/api/oauth/phone_binding_sessions` | credential-entry-bootstrap | `oauth.phoneBindingSessions.create` | Phone Binding Sessions create. |
| `oauth.phoneBindingSessions.verificationCodeRequests` | `create` | `POST /app/v3/api/oauth/phone_binding_sessions/verification_code_requests` | credential-entry-bootstrap | `oauth.phoneBindingSessions.verificationCodeRequests.create` | Phone Binding Sessions verification Code Requests create. |
| `oauth.providers` | `list` | `GET /app/v3/api/oauth/providers` | credential-entry-bootstrap | `oauth.providers.list` | Providers list. |
| `oauth.scanLoginModes` | `list` | `GET /app/v3/api/oauth/scan_login_modes` | credential-entry-bootstrap | `oauth.scanLoginModes.list` | Scan Login Modes list. |
| `oauth.sessionExchanges` | `create` | `POST /app/v3/api/oauth/session_exchanges` | anonymous | `oauth.sessionExchanges.create` | Session Exchanges create. |
| `oauth.sessions` | `create` | `POST /app/v3/api/oauth/sessions` | credential-entry-bootstrap | `oauth.sessions.create` | Sessions create. |
| `oauth.wechatPaymentOauth` | `callback` | `GET /app/v3/api/oauth/wechat/payment/callback` | anonymous | `oauth.wechatPaymentOauth.callback` | Wechat Payment Oauth callback. |
| `oauth.wechatPaymentOauth` | `cashierStart` | `GET /app/v3/api/oauth/wechat/payment/cashier/start` | anonymous | `oauth.wechatPaymentOauth.cashierStart` | Wechat Payment Oauth cashier Start. |
| `oauth.wechatPaymentOauth` | `start` | `GET /app/v3/api/oauth/wechat/payment/start` | dual-token | `oauth.wechatPaymentOauth.start` | Wechat Payment Oauth start. |
| `system.iam.accountBindingPolicy` | `retrieve` | `GET /app/v3/api/system/iam/account_binding_policy` | credential-entry-bootstrap | `system.iam.accountBindingPolicy.retrieve` | Iam account Binding Policy retrieve. |
| `system.iam.runtime` | `retrieve` | `GET /app/v3/api/system/iam/runtime` | credential-entry-bootstrap | `system.iam.runtime.retrieve` | Iam runtime retrieve. |
| `system.iam.verificationPolicy` | `retrieve` | `GET /app/v3/api/system/iam/verification_policy` | credential-entry-bootstrap | `system.iam.verificationPolicy.retrieve` | Iam verification Policy retrieve. |

### Language Packages

| Language | Package | Install | Workspace | Status |
| --- | --- | --- | --- | --- |
| TypeScript | `@sdkwork/iam-app-sdk` | `npm install @sdkwork/iam-app-sdk` | `sdkwork-iam-app-sdk-typescript` | materialized |
| Python | `sdkwork-iam-app-sdk` | `pip install sdkwork-iam-app-sdk` | `sdkwork-iam-app-sdk-python` | materialized |
| Go | `github.com/sdkwork/sdkwork-iam-app-sdk` | `go get github.com/sdkwork/sdkwork-iam-app-sdk` | `sdkwork-iam-app-sdk-go` | materialized |
| Java | `com.sdkwork:sdkwork-iam-app-sdk` | `mvn dependency:get -Dartifact=com.sdkwork:sdkwork-iam-app-sdk:LATEST` | `sdkwork-iam-app-sdk-java` | materialized |
| Kotlin | `com.sdkwork:sdkwork-iam-app-sdk` | `implementation("com.sdkwork:sdkwork-iam-app-sdk:LATEST")` | `sdkwork-iam-app-sdk-kotlin` | materialized |
| Rust | `sdkwork-iam-app-sdk` | `cargo add sdkwork-iam-app-sdk` | `sdkwork-iam-app-sdk-rust` | materialized |
| C# | `SDKWork.Iam.AppSdk` | `dotnet add package SDKWork.Iam.AppSdk` | `sdkwork-iam-app-sdk-csharp` | materialized |
| Swift | `sdkwork-iam-app-sdk` | `# Add package dependency: sdkwork-iam-app-sdk` | `sdkwork-iam-app-sdk-swift` | materialized |
| Dart | `sdkwork_iam_app_sdk` | `dart pub add sdkwork_iam_app_sdk` | `sdkwork-iam-app-sdk-dart` | materialized |
| Flutter | `sdkwork_iam_app_sdk` | `flutter pub add sdkwork_iam_app_sdk` | `sdkwork-iam-app-sdk-flutter` | materialized |
| PHP | `sdkwork/iam-app-sdk` | `composer require sdkwork/iam-app-sdk` | `sdkwork-iam-app-sdk-php` | materialized |
| Ruby | `sdkwork-iam-app-sdk` | `gem install sdkwork-iam-app-sdk` | `sdkwork-iam-app-sdk-ruby` | materialized |

### Dependency SDKs

No dependency SDKs declared (`sdkDependencies: []`).

### Agent And Machine Entrypoints

- [AGENTS.md](AGENTS.md) — agent integration guide
- [sdk-capabilities.json](sdk-capabilities.json) — machine-readable capability index
- [iam-app-sdk-integration/SKILL.md](skills/iam-app-sdk-integration/SKILL.md) — integration skill (declared in [skills/README.md](skills/README.md))
- Generated language READMEs: `sdkwork-iam-app-sdk-typescript/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-python/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-go/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-java/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-kotlin/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-rust/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-csharp/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-swift/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-dart/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-flutter/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-php/generated/server-openapi/README.md`, `sdkwork-iam-app-sdk-ruby/generated/server-openapi/README.md`

### Regenerate And Verify

Run from the repository root:

```bash
node sdks/sdkwork-iam-app-sdk/bin/generate-sdk.mjs
node ../sdkwork-specs/tools/sync-sdk-docs.mjs --repo .
node ../sdkwork-specs/tools/check-sdk-docs-standard.mjs --repo .
```

### License

`AGPL-3.0-or-later` — see repository [LICENSE](../../LICENSE).
<!-- sdkwork:sdk-docs:end -->
