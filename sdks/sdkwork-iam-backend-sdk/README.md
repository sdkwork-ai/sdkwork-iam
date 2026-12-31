# SDKWork IAM Backend SDK

This SDK family is generated from the `sdkwork-iam-backend-api` authority contract for `/backend/v3/api`.

## Contract

- SDK family: `sdkwork-iam-backend-sdk`
- API authority: `sdkwork-iam-backend-api`
- API prefix: `/backend/v3/api`
- Audience: backend consoles, operators, control-plane integrations, and admin automation
- Auth mode: `Authorization: Bearer <auth_token>` plus `Access-Token: <access_token>`
- Request context: server middleware resolves `AppRequestContext`; clients must not send `X-Request-Id`

Client responsibilities:

- Construct the generated backend SDK through backend/admin bootstrap.
- Set `auth_token` and `access_token` through generated SDK auth/bootstrap APIs.
- Call typed resource methods generated from `tag + dotted operationId`.
- Never parse tokens for tenant, organization, user, operator, or permission decisions.
- Never generate or send `X-Request-Id`.
- Never replace a missing appbase backend method with raw HTTP.

Server framework responsibilities:

- Classify `/backend/v3/api` as `backend-api`.
- Resolve `AppRequestContext` through `AuthTokenParser` and `AccessTokenParser`.
- Reject inconsistent tenant, organization, user, session, or app claims.
- Execute the standard interceptor chain for CORS, method guard, cross-site request protection, SQL injection request guard, request size, rate limit, idempotency, authentication, authorization, tenant isolation, logging, audit, secure response headers, and server request identity.

## Generation

Run from `sdkwork-iam`:

```bash
pnpm run api:materialize
pnpm run sdk:generate:backend
```

Cross-platform entrypoint:

```bash
node sdks/sdkwork-iam-backend-sdk/bin/generate-sdk.mjs
```

All generated language workspaces inherit the family name:

- `sdkwork-iam-backend-sdk-typescript`
- `sdkwork-iam-backend-sdk-dart`
- `sdkwork-iam-backend-sdk-python`
- `sdkwork-iam-backend-sdk-go`
- `sdkwork-iam-backend-sdk-java`
- `sdkwork-iam-backend-sdk-kotlin`
- `sdkwork-iam-backend-sdk-swift`
- `sdkwork-iam-backend-sdk-csharp`
- `sdkwork-iam-backend-sdk-flutter`
- `sdkwork-iam-backend-sdk-rust`
- `sdkwork-iam-backend-sdk-php`
- `sdkwork-iam-backend-sdk-ruby`

The wrapper calls `..\sdkwork-sdk-generator\bin\sdkgen.js` with `--standard-profile sdkwork-v3`.

## SDKWork Documentation Contract

Domain: platform
Capability: iam-backend-sdk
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
- `node sdks/sdkwork-iam-backend-sdk/bin/generate-sdk.mjs`

### Owner And Status

Owner and lifecycle status are tracked in `specs/component.spec.json`.

<!-- sdkwork:sdk-docs:start -->
<!-- sdkwork-docs:hash=b80469926b2504241d2c3e35002d1dd9645101f4b2cfedefdf913ccb092673f1 template=1 -->
## SDK Capability Reference (Generated)

> Generated from `sdk-manifest.json`, `specs/component.spec.json`, and the family OpenAPI contract by `sdkwork-specs/tools/sync-sdk-docs.mjs`. Do not edit this block by hand; run the sync command after regenerating the SDK.

### Contract

| Fact | Value |
| --- | --- |
| Title | SDKWork IAM Backend API SDK |
| SDK family | `sdkwork-iam-backend-sdk` |
| SDK owner | `sdkwork-iam` |
| API authority | `sdkwork-iam-backend-api` |
| Surface | `backend-api` |
| API prefix | `/backend/v3/api` |
| Protocol | `http-openapi` |
| Auth | bootstrap-body, dual-token |
| Primary client | `see generated README` |
| License | `AGPL-3.0-or-later` |

### Resource Operations

| Resource | Action | HTTP | Auth | Call path | Summary |
| --- | --- | --- | --- | --- | --- |
| `iam.accessCredentials` | `create` | `POST /backend/v3/api/iam/access_credentials` | bootstrap-body | `iam.accessCredentials.create` | Access Credentials create. |
| `iam.accountBindingPolicy` | `retrieve` | `GET /backend/v3/api/iam/account_binding_policy` | dual-token | `iam.accountBindingPolicy.retrieve` | Account Binding Policy retrieve. |
| `iam.accountBindingPolicy` | `update` | `PATCH /backend/v3/api/iam/account_binding_policy` | dual-token | `iam.accountBindingPolicy.update` | Account Binding Policy update. |
| `iam.apiKeys` | `list` | `GET /backend/v3/api/iam/api_keys` | dual-token | `iam.apiKeys.list` | Api Keys list. |
| `iam.apiKeys` | `create` | `POST /backend/v3/api/iam/api_keys` | dual-token | `iam.apiKeys.create` | Api Keys create. |
| `iam.apiKeys` | `revoke` | `POST /backend/v3/api/iam/api_keys/{apiKeyId}/revoke` | dual-token | `iam.apiKeys.revoke` | Api Keys revoke. |
| `iam.apiKeys` | `rotate` | `POST /backend/v3/api/iam/api_keys/{apiKeyId}/rotate` | dual-token | `iam.apiKeys.rotate` | Api Keys rotate. |
| `iam.applicationLoginPolicies` | `list` | `GET /backend/v3/api/iam/application_login_policies` | dual-token | `iam.applicationLoginPolicies.list` | Application Login Policies list. |
| `iam.applicationLoginPolicies` | `retrieve` | `GET /backend/v3/api/iam/application_login_policies/{applicationId}` | dual-token | `iam.applicationLoginPolicies.retrieve` | Application Login Policies retrieve. |
| `iam.applicationLoginPolicies` | `update` | `PUT /backend/v3/api/iam/application_login_policies/{applicationId}` | dual-token | `iam.applicationLoginPolicies.update` | Application Login Policies update. |
| `iam.applicationLoginPolicies` | `delete` | `DELETE /backend/v3/api/iam/application_login_policies/{applicationId}` | dual-token | `iam.applicationLoginPolicies.delete` | Application Login Policies delete. |
| `iam.applicationSsoLoginPolicies` | `retrieve` | `GET /backend/v3/api/iam/application_sso_login_policies/{applicationId}/{environment}` | dual-token | `iam.applicationSsoLoginPolicies.retrieve` | Application Sso Login Policies retrieve. |
| `iam.applicationSsoLoginPolicies` | `update` | `PUT /backend/v3/api/iam/application_sso_login_policies/{applicationId}/{environment}` | dual-token | `iam.applicationSsoLoginPolicies.update` | Application Sso Login Policies update. |
| `iam.applicationSsoLoginPolicies` | `reaccept` | `POST /backend/v3/api/iam/application_sso_login_policies/{applicationId}/{environment}/reaccept` | dual-token | `iam.applicationSsoLoginPolicies.reaccept` | Application Sso Login Policies reaccept. |
| `iam.auditEvents` | `list` | `GET /backend/v3/api/iam/audit_events` | dual-token | `iam.auditEvents.list` | Audit Events list. |
| `iam.auditEvents` | `retrieve` | `GET /backend/v3/api/iam/audit_events/{auditEventId}` | dual-token | `iam.auditEvents.retrieve` | Audit Events retrieve. |
| `iam.departmentAssignments` | `list` | `GET /backend/v3/api/iam/department_assignments` | dual-token | `iam.departmentAssignments.list` | Department Assignments list. |
| `iam.departmentAssignments` | `create` | `POST /backend/v3/api/iam/department_assignments` | dual-token | `iam.departmentAssignments.create` | Department Assignments create. |
| `iam.departmentAssignments` | `update` | `PATCH /backend/v3/api/iam/department_assignments/{assignmentId}` | dual-token | `iam.departmentAssignments.update` | Department Assignments update. |
| `iam.departmentTemplates` | `list` | `GET /backend/v3/api/iam/department_templates` | dual-token | `iam.departmentTemplates.list` | Department Templates list. |
| `iam.departmentTemplates` | `create` | `POST /backend/v3/api/iam/department_templates` | dual-token | `iam.departmentTemplates.create` | Department Templates create. |
| `iam.departmentTemplates` | `retrieve` | `GET /backend/v3/api/iam/department_templates/{templateId}` | dual-token | `iam.departmentTemplates.retrieve` | Department Templates retrieve. |
| `iam.departmentTemplates` | `update` | `PATCH /backend/v3/api/iam/department_templates/{templateId}` | dual-token | `iam.departmentTemplates.update` | Department Templates update. |
| `iam.departmentTemplates` | `delete` | `DELETE /backend/v3/api/iam/department_templates/{templateId}` | dual-token | `iam.departmentTemplates.delete` | Department Templates delete. |
| `iam.departmentTemplates` | `apply` | `POST /backend/v3/api/iam/department_templates/{templateId}/apply` | dual-token | `iam.departmentTemplates.apply` | Department Templates apply. |
| `iam.departments` | `list` | `GET /backend/v3/api/iam/departments` | dual-token | `iam.departments.list` | Departments list. |
| `iam.departments` | `create` | `POST /backend/v3/api/iam/departments` | dual-token | `iam.departments.create` | Departments create. |
| `iam.departments` | `retrieve` | `GET /backend/v3/api/iam/departments/{departmentId}` | dual-token | `iam.departments.retrieve` | Departments retrieve. |
| `iam.departments` | `update` | `PATCH /backend/v3/api/iam/departments/{departmentId}` | dual-token | `iam.departments.update` | Departments update. |
| `iam.departments` | `delete` | `DELETE /backend/v3/api/iam/departments/{departmentId}` | dual-token | `iam.departments.delete` | Departments delete. |
| `iam.departments.tree` | `retrieve` | `GET /backend/v3/api/iam/departments/tree` | dual-token | `iam.departments.tree.retrieve` | Departments tree retrieve. |
| `iam.enterpriseCertifications` | `list` | `GET /backend/v3/api/iam/enterprise_certifications` | dual-token | `iam.enterpriseCertifications.list` | Enterprise Certifications list. |
| `iam.enterpriseCertifications` | `retrieve` | `GET /backend/v3/api/iam/enterprise_certifications/{certificationId}` | dual-token | `iam.enterpriseCertifications.retrieve` | Enterprise Certifications retrieve. |
| `iam.enterpriseCertifications.approval` | `create` | `POST /backend/v3/api/iam/enterprise_certifications/{certificationId}/approval` | dual-token | `iam.enterpriseCertifications.approval.create` | Enterprise Certifications approval create. |
| `iam.enterpriseCertifications.rejection` | `create` | `POST /backend/v3/api/iam/enterprise_certifications/{certificationId}/rejection` | dual-token | `iam.enterpriseCertifications.rejection.create` | Enterprise Certifications rejection create. |
| `iam.groups` | `list` | `GET /backend/v3/api/iam/groups` | dual-token | `iam.groups.list` | Groups list. |
| `iam.groups` | `create` | `POST /backend/v3/api/iam/groups` | dual-token | `iam.groups.create` | Groups create. |
| `iam.groups` | `retrieve` | `GET /backend/v3/api/iam/groups/{groupId}` | dual-token | `iam.groups.retrieve` | Groups retrieve. |
| `iam.groups` | `update` | `PATCH /backend/v3/api/iam/groups/{groupId}` | dual-token | `iam.groups.update` | Groups update. |
| `iam.groups` | `delete` | `DELETE /backend/v3/api/iam/groups/{groupId}` | dual-token | `iam.groups.delete` | Groups delete. |
| `iam.groups.members` | `list` | `GET /backend/v3/api/iam/groups/{groupId}/members` | dual-token | `iam.groups.members.list` | Groups members list. |
| `iam.groups.members` | `create` | `POST /backend/v3/api/iam/groups/{groupId}/members` | dual-token | `iam.groups.members.create` | Groups members create. |
| `iam.groups.members` | `delete` | `DELETE /backend/v3/api/iam/groups/{groupId}/members/{memberId}` | dual-token | `iam.groups.members.delete` | Groups members delete. |
| `iam.installations` | `create` | `POST /backend/v3/api/iam/installations` | bootstrap-body | `iam.installations.create` | Installations create. |
| `iam.installations` | `retrieve` | `GET /backend/v3/api/iam/installations/{installationId}` | dual-token | `iam.installations.retrieve` | Installations retrieve. |
| `iam.installations` | `update` | `PATCH /backend/v3/api/iam/installations/{installationId}` | bootstrap-body | `iam.installations.update` | Installations update. |
| `iam.installations` | `enable` | `POST /backend/v3/api/iam/installations/{installationId}/enable` | bootstrap-body | `iam.installations.enable` | Installations enable. |
| `iam.installations.readiness` | `retrieve` | `GET /backend/v3/api/iam/installations/{installationId}/readiness` | dual-token | `iam.installations.readiness.retrieve` | Installations readiness retrieve. |
| `iam.installations` | `reconcile` | `POST /backend/v3/api/iam/installations/{installationId}/reconcile` | bootstrap-body | `iam.installations.reconcile` | Installations reconcile. |
| `iam.installations.management.byDeployApplication` | `disable` | `POST /backend/v3/api/iam/installations/by_deploy_application/{deployApplicationId}/disable` | bootstrap-body | `iam.installations.management.byDeployApplication.disable` | Installations management by Deploy Application disable. |
| `iam.inviteCodes` | `list` | `GET /backend/v3/api/iam/invite_codes` | dual-token | `iam.inviteCodes.list` | Invite Codes list. |
| `iam.inviteCodes` | `create` | `POST /backend/v3/api/iam/invite_codes` | dual-token | `iam.inviteCodes.create` | Invite Codes create. |
| `iam.inviteCodes` | `retrieve` | `GET /backend/v3/api/iam/invite_codes/{inviteCodeId}` | dual-token | `iam.inviteCodes.retrieve` | Invite Codes retrieve. |
| `iam.inviteCodes` | `disable` | `POST /backend/v3/api/iam/invite_codes/{inviteCodeId}/disable` | dual-token | `iam.inviteCodes.disable` | Invite Codes disable. |
| `iam.inviteCodes` | `enable` | `POST /backend/v3/api/iam/invite_codes/{inviteCodeId}/enable` | dual-token | `iam.inviteCodes.enable` | Invite Codes enable. |
| `iam.inviteCodes` | `revoke` | `POST /backend/v3/api/iam/invite_codes/{inviteCodeId}/revoke` | dual-token | `iam.inviteCodes.revoke` | Invite Codes revoke. |
| `iam.inviteRewardGrants` | `list` | `GET /backend/v3/api/iam/invite_reward_grants` | dual-token | `iam.inviteRewardGrants.list` | Invite Reward Grants list. |
| `iam.inviteRewardGrants` | `hold` | `POST /backend/v3/api/iam/invite_reward_grants/{grantId}/hold` | dual-token | `iam.inviteRewardGrants.hold` | Invite Reward Grants hold. |
| `iam.inviteRewardGrants` | `reverse` | `POST /backend/v3/api/iam/invite_reward_grants/{grantId}/reverse` | dual-token | `iam.inviteRewardGrants.reverse` | Invite Reward Grants reverse. |
| `iam.inviteRewardRules` | `list` | `GET /backend/v3/api/iam/invite_reward_rules` | dual-token | `iam.inviteRewardRules.list` | Invite Reward Rules list. |
| `iam.inviteRewardRules` | `create` | `POST /backend/v3/api/iam/invite_reward_rules` | dual-token | `iam.inviteRewardRules.create` | Invite Reward Rules create. |
| `iam.inviteRewardRules` | `retrieve` | `GET /backend/v3/api/iam/invite_reward_rules/{ruleId}` | dual-token | `iam.inviteRewardRules.retrieve` | Invite Reward Rules retrieve. |
| `iam.inviteRewardRules` | `update` | `PATCH /backend/v3/api/iam/invite_reward_rules/{ruleId}` | dual-token | `iam.inviteRewardRules.update` | Invite Reward Rules update. |
| `iam.inviteRewardRules` | `delete` | `DELETE /backend/v3/api/iam/invite_reward_rules/{ruleId}` | dual-token | `iam.inviteRewardRules.delete` | Invite Reward Rules delete. |
| `iam.inviteSettings` | `retrieve` | `GET /backend/v3/api/iam/invite_settings` | dual-token | `iam.inviteSettings.retrieve` | Invite Settings retrieve. |
| `iam.inviteSettings` | `update` | `PUT /backend/v3/api/iam/invite_settings` | dual-token | `iam.inviteSettings.update` | Invite Settings update. |
| `iamOauth.iam.oauth.accountLinks` | `list` | `GET /backend/v3/api/iam/oauth/account_links` | dual-token | `iamOauth.iam.oauth.accountLinks.list` | Iam oauth account Links list. |
| `iamOauth.iam.oauth.accountLinks` | `update` | `PATCH /backend/v3/api/iam/oauth/account_links/{accountLinkId}` | dual-token | `iamOauth.iam.oauth.accountLinks.update` | Iam oauth account Links update. |
| `iamOauth.iam.oauth.callbackEvents` | `list` | `GET /backend/v3/api/iam/oauth/callback_events` | dual-token | `iamOauth.iam.oauth.callbackEvents.list` | Iam oauth callback Events list. |
| `iamOauth.iam.oauth.claimMappings` | `list` | `GET /backend/v3/api/iam/oauth/claim_mappings` | dual-token | `iamOauth.iam.oauth.claimMappings.list` | Iam oauth claim Mappings list. |
| `iamOauth.iam.oauth.claimMappings` | `create` | `POST /backend/v3/api/iam/oauth/claim_mappings` | dual-token | `iamOauth.iam.oauth.claimMappings.create` | Iam oauth claim Mappings create. |
| `iamOauth.iam.oauth.claimMappings` | `update` | `PATCH /backend/v3/api/iam/oauth/claim_mappings/{mappingId}` | dual-token | `iamOauth.iam.oauth.claimMappings.update` | Iam oauth claim Mappings update. |
| `iamOauth.iam.oauth.clients` | `list` | `GET /backend/v3/api/iam/oauth/clients` | dual-token | `iamOauth.iam.oauth.clients.list` | Iam oauth clients list. |
| `iamOauth.iam.oauth.clients` | `create` | `POST /backend/v3/api/iam/oauth/clients` | dual-token | `iamOauth.iam.oauth.clients.create` | Iam oauth clients create. |
| `iamOauth.iam.oauth.clients` | `retrieve` | `GET /backend/v3/api/iam/oauth/clients/{oauthClientId}` | dual-token | `iamOauth.iam.oauth.clients.retrieve` | Iam oauth clients retrieve. |
| `iamOauth.iam.oauth.clients` | `update` | `PATCH /backend/v3/api/iam/oauth/clients/{oauthClientId}` | dual-token | `iamOauth.iam.oauth.clients.update` | Iam oauth clients update. |
| `iamOauth.iam.oauth.clients` | `delete` | `DELETE /backend/v3/api/iam/oauth/clients/{oauthClientId}` | dual-token | `iamOauth.iam.oauth.clients.delete` | Iam oauth clients delete. |
| `iamOauth.iam.oauth.diagnosticRuns` | `list` | `GET /backend/v3/api/iam/oauth/diagnostic_runs` | dual-token | `iamOauth.iam.oauth.diagnosticRuns.list` | Iam oauth diagnostic Runs list. |
| `iamOauth.iam.oauth.diagnosticRuns` | `create` | `POST /backend/v3/api/iam/oauth/diagnostic_runs` | dual-token | `iamOauth.iam.oauth.diagnosticRuns.create` | Iam oauth diagnostic Runs create. |
| `iamOauth.iam.oauth.diagnosticRuns` | `retrieve` | `GET /backend/v3/api/iam/oauth/diagnostic_runs/{diagnosticRunId}` | dual-token | `iamOauth.iam.oauth.diagnosticRuns.retrieve` | Iam oauth diagnostic Runs retrieve. |
| `iamOauth.iam.oauth.flowConfigs` | `list` | `GET /backend/v3/api/iam/oauth/flow_configs` | dual-token | `iamOauth.iam.oauth.flowConfigs.list` | Iam oauth flow Configs list. |
| `iamOauth.iam.oauth.flowConfigs` | `create` | `POST /backend/v3/api/iam/oauth/flow_configs` | dual-token | `iamOauth.iam.oauth.flowConfigs.create` | Iam oauth flow Configs create. |
| `iamOauth.iam.oauth.flowConfigs` | `update` | `PATCH /backend/v3/api/iam/oauth/flow_configs/{flowConfigId}` | dual-token | `iamOauth.iam.oauth.flowConfigs.update` | Iam oauth flow Configs update. |
| `iamOauth.iam.oauth.grants` | `list` | `GET /backend/v3/api/iam/oauth/grants` | dual-token | `iamOauth.iam.oauth.grants.list` | Iam oauth grants list. |
| `iamOauth.iam.oauth.grants` | `delete` | `DELETE /backend/v3/api/iam/oauth/grants/{grantId}` | dual-token | `iamOauth.iam.oauth.grants.delete` | Iam oauth grants delete. |
| `iamOauth.iam.oauth.integrations` | `list` | `GET /backend/v3/api/iam/oauth/integrations` | dual-token | `iamOauth.iam.oauth.integrations.list` | Iam oauth integrations list. |
| `iamOauth.iam.oauth.integrations` | `create` | `POST /backend/v3/api/iam/oauth/integrations` | dual-token | `iamOauth.iam.oauth.integrations.create` | Iam oauth integrations create. |
| `iamOauth.iam.oauth.integrations` | `retrieve` | `GET /backend/v3/api/iam/oauth/integrations/{integrationId}` | dual-token | `iamOauth.iam.oauth.integrations.retrieve` | Iam oauth integrations retrieve. |
| `iamOauth.iam.oauth.integrations` | `update` | `PATCH /backend/v3/api/iam/oauth/integrations/{integrationId}` | dual-token | `iamOauth.iam.oauth.integrations.update` | Iam oauth integrations update. |
| `iamOauth.iam.oauth.integrations` | `delete` | `DELETE /backend/v3/api/iam/oauth/integrations/{integrationId}` | dual-token | `iamOauth.iam.oauth.integrations.delete` | Iam oauth integrations delete. |
| `iamOauth.iam.oauth.loginFollowQr` | `retrieve` | `GET /backend/v3/api/iam/oauth/login_follow_qr` | dual-token | `iamOauth.iam.oauth.loginFollowQr.retrieve` | Iam oauth login Follow Qr retrieve. |
| `iamOauth.iam.oauth.loginFollowQr` | `update` | `PATCH /backend/v3/api/iam/oauth/login_follow_qr` | dual-token | `iamOauth.iam.oauth.loginFollowQr.update` | Iam oauth login Follow Qr update. |
| `iamOauth.iam.oauth.operationalResources` | `list` | `GET /backend/v3/api/iam/oauth/operational_resources` | dual-token | `iamOauth.iam.oauth.operationalResources.list` | Iam oauth operational Resources list. |
| `iamOauth.iam.oauth.operationalResources` | `create` | `POST /backend/v3/api/iam/oauth/operational_resources` | dual-token | `iamOauth.iam.oauth.operationalResources.create` | Iam oauth operational Resources create. |
| `iamOauth.iam.oauth.operationalResources` | `update` | `PATCH /backend/v3/api/iam/oauth/operational_resources/{resourceId}` | dual-token | `iamOauth.iam.oauth.operationalResources.update` | Iam oauth operational Resources update. |
| `iamOauth.iam.oauth.operationalResources` | `delete` | `DELETE /backend/v3/api/iam/oauth/operational_resources/{resourceId}` | dual-token | `iamOauth.iam.oauth.operationalResources.delete` | Iam oauth operational Resources delete. |
| `iamOauth.iam.oauth.operationalResources.publishes` | `create` | `POST /backend/v3/api/iam/oauth/operational_resources/{resourceId}/publishes` | dual-token | `iamOauth.iam.oauth.operationalResources.publishes.create` | Iam oauth operational Resources publishes create. |
| `iamOauth.iam.oauth.operatorPlatforms` | `list` | `GET /backend/v3/api/iam/oauth/operator_platforms` | dual-token | `iamOauth.iam.oauth.operatorPlatforms.list` | Iam oauth operator Platforms list. |
| `iamOauth.iam.oauth.operatorPlatforms` | `create` | `POST /backend/v3/api/iam/oauth/operator_platforms` | dual-token | `iamOauth.iam.oauth.operatorPlatforms.create` | Iam oauth operator Platforms create. |
| `iamOauth.iam.oauth.operatorPlatforms` | `update` | `PATCH /backend/v3/api/iam/oauth/operator_platforms/{operatorPlatformId}` | dual-token | `iamOauth.iam.oauth.operatorPlatforms.update` | Iam oauth operator Platforms update. |
| `iamOauth.iam.oauth.operatorPlatforms.componentCredentials` | `create` | `POST /backend/v3/api/iam/oauth/operator_platforms/{operatorPlatformId}/component_credentials` | dual-token | `iamOauth.iam.oauth.operatorPlatforms.componentCredentials.create` | Iam oauth operator Platforms component Credentials create. |
| `iamOauth.iam.oauth.operatorPlatforms.connectivityChecks` | `create` | `POST /backend/v3/api/iam/oauth/operator_platforms/{operatorPlatformId}/connectivity_checks` | dual-token | `iamOauth.iam.oauth.operatorPlatforms.connectivityChecks.create` | Iam oauth operator Platforms connectivity Checks create. |
| `iamOauth.iam.oauth.operatorPlatforms.preAuthorizations` | `create` | `POST /backend/v3/api/iam/oauth/operator_platforms/{operatorPlatformId}/pre_authorizations` | dual-token | `iamOauth.iam.oauth.operatorPlatforms.preAuthorizations.create` | Iam oauth operator Platforms pre Authorizations create. |
| `iamOauth.iam.oauth.policies` | `list` | `GET /backend/v3/api/iam/oauth/policies` | dual-token | `iamOauth.iam.oauth.policies.list` | Iam oauth policies list. |
| `iamOauth.iam.oauth.policies` | `create` | `POST /backend/v3/api/iam/oauth/policies` | dual-token | `iamOauth.iam.oauth.policies.create` | Iam oauth policies create. |
| `iamOauth.iam.oauth.policies` | `update` | `PATCH /backend/v3/api/iam/oauth/policies/{policyId}` | dual-token | `iamOauth.iam.oauth.policies.update` | Iam oauth policies update. |
| `iamOauth.iam.oauth.providerCatalog` | `list` | `GET /backend/v3/api/iam/oauth/provider_catalog` | dual-token | `iamOauth.iam.oauth.providerCatalog.list` | Iam oauth provider Catalog list. |
| `iamOauth.iam.oauth.providerCatalog` | `create` | `POST /backend/v3/api/iam/oauth/provider_catalog` | dual-token | `iamOauth.iam.oauth.providerCatalog.create` | Iam oauth provider Catalog create. |
| `iamOauth.iam.oauth.providerCatalog` | `retrieve` | `GET /backend/v3/api/iam/oauth/provider_catalog/{providerCatalogId}` | dual-token | `iamOauth.iam.oauth.providerCatalog.retrieve` | Iam oauth provider Catalog retrieve. |
| `iamOauth.iam.oauth.providerCatalog` | `update` | `PATCH /backend/v3/api/iam/oauth/provider_catalog/{providerCatalogId}` | dual-token | `iamOauth.iam.oauth.providerCatalog.update` | Iam oauth provider Catalog update. |
| `iamOauth.iam.oauth.resourceAccounts` | `list` | `GET /backend/v3/api/iam/oauth/resource_accounts` | dual-token | `iamOauth.iam.oauth.resourceAccounts.list` | Iam oauth resource Accounts list. |
| `iamOauth.iam.oauth.resourceAccounts` | `create` | `POST /backend/v3/api/iam/oauth/resource_accounts` | dual-token | `iamOauth.iam.oauth.resourceAccounts.create` | Iam oauth resource Accounts create. |
| `iamOauth.iam.oauth.resourceAccounts` | `update` | `PATCH /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}` | dual-token | `iamOauth.iam.oauth.resourceAccounts.update` | Iam oauth resource Accounts update. |
| `iamOauth.iam.oauth.resourceAccounts` | `delete` | `DELETE /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}` | dual-token | `iamOauth.iam.oauth.resourceAccounts.delete` | Iam oauth resource Accounts delete. |
| `iamOauth.iam.oauth.resourceAccounts.authorizationRefreshes` | `create` | `POST /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/authorization_refreshes` | dual-token | `iamOauth.iam.oauth.resourceAccounts.authorizationRefreshes.create` | Iam oauth resource Accounts authorization Refreshes create. |
| `iamOauth.iam.oauth.resourceAccounts.customMenus` | `retrieve` | `GET /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/custom_menus` | dual-token | `iamOauth.iam.oauth.resourceAccounts.customMenus.retrieve` | Iam oauth resource Accounts custom Menus retrieve. |
| `iamOauth.iam.oauth.resourceAccounts.customMenus` | `update` | `PATCH /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/custom_menus` | dual-token | `iamOauth.iam.oauth.resourceAccounts.customMenus.update` | Iam oauth resource Accounts custom Menus update. |
| `iamOauth.iam.oauth.resourceAccounts.customMenus` | `publish` | `POST /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/custom_menus/publish` | dual-token | `iamOauth.iam.oauth.resourceAccounts.customMenus.publish` | Iam oauth resource Accounts custom Menus publish. |
| `iamOauth.iam.oauth.resourceAccounts.customMenus` | `rollback` | `POST /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/custom_menus/rollback` | dual-token | `iamOauth.iam.oauth.resourceAccounts.customMenus.rollback` | Iam oauth resource Accounts custom Menus rollback. |
| `iamOauth.iam.oauth.resourceAccounts.customMenus` | `sync` | `POST /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/custom_menus/sync` | dual-token | `iamOauth.iam.oauth.resourceAccounts.customMenus.sync` | Iam oauth resource Accounts custom Menus sync. |
| `iamOauth.iam.oauth.resourceAccounts.followQrCodes` | `create` | `POST /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/follow_qr_codes` | dual-token | `iamOauth.iam.oauth.resourceAccounts.followQrCodes.create` | Iam oauth resource Accounts follow Qr Codes create. |
| `iamOauth.iam.oauth.resourceAccounts.miniProgramLoginChecks` | `create` | `POST /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/mini_program_login_checks` | dual-token | `iamOauth.iam.oauth.resourceAccounts.miniProgramLoginChecks.create` | Iam oauth resource Accounts mini Program Login Checks create. |
| `iamOauth.iam.oauth.resourceAccounts.verifications` | `create` | `POST /backend/v3/api/iam/oauth/resource_accounts/{resourceAccountId}/verifications` | dual-token | `iamOauth.iam.oauth.resourceAccounts.verifications.create` | Iam oauth resource Accounts verifications create. |
| `iamOauth.iam.oauth.resourceAuthorizations` | `list` | `GET /backend/v3/api/iam/oauth/resource_authorizations` | dual-token | `iamOauth.iam.oauth.resourceAuthorizations.list` | Iam oauth resource Authorizations list. |
| `iamOauth.iam.oauth.resourceAuthorizations` | `create` | `POST /backend/v3/api/iam/oauth/resource_authorizations` | dual-token | `iamOauth.iam.oauth.resourceAuthorizations.create` | Iam oauth resource Authorizations create. |
| `iamOauth.iam.oauth.resourceAuthorizations` | `update` | `PATCH /backend/v3/api/iam/oauth/resource_authorizations/{authorizationId}` | dual-token | `iamOauth.iam.oauth.resourceAuthorizations.update` | Iam oauth resource Authorizations update. |
| `iamOauth.iam.oauth.resourceAuthorizations.capabilityInvocations` | `create` | `POST /backend/v3/api/iam/oauth/resource_authorizations/{authorizationId}/capability_invocations` | dual-token | `iamOauth.iam.oauth.resourceAuthorizations.capabilityInvocations.create` | Iam oauth resource Authorizations capability Invocations create. |
| `iamOauth.iam.oauth.scanLoginPreviews` | `create` | `POST /backend/v3/api/iam/oauth/scan_login_previews` | dual-token | `iamOauth.iam.oauth.scanLoginPreviews.create` | Iam oauth scan Login Previews create. |
| `iamOauth.iam.oauth.scanLoginSettings` | `retrieve` | `GET /backend/v3/api/iam/oauth/scan_login_settings` | dual-token | `iamOauth.iam.oauth.scanLoginSettings.retrieve` | Iam oauth scan Login Settings retrieve. |
| `iamOauth.iam.oauth.scanLoginSettings` | `update` | `PATCH /backend/v3/api/iam/oauth/scan_login_settings` | dual-token | `iamOauth.iam.oauth.scanLoginSettings.update` | Iam oauth scan Login Settings update. |
| `iamOauth.iam.oauth.scopeProfiles` | `list` | `GET /backend/v3/api/iam/oauth/scope_profiles` | dual-token | `iamOauth.iam.oauth.scopeProfiles.list` | Iam oauth scope Profiles list. |
| `iamOauth.iam.oauth.scopeProfiles` | `create` | `POST /backend/v3/api/iam/oauth/scope_profiles` | dual-token | `iamOauth.iam.oauth.scopeProfiles.create` | Iam oauth scope Profiles create. |
| `iamOauth.iam.oauth.scopeProfiles` | `update` | `PATCH /backend/v3/api/iam/oauth/scope_profiles/{scopeProfileId}` | dual-token | `iamOauth.iam.oauth.scopeProfiles.update` | Iam oauth scope Profiles update. |
| `iamOauth.iam.oauth.secrets` | `list` | `GET /backend/v3/api/iam/oauth/secrets` | dual-token | `iamOauth.iam.oauth.secrets.list` | Iam oauth secrets list. |
| `iamOauth.iam.oauth.secrets` | `create` | `POST /backend/v3/api/iam/oauth/secrets` | dual-token | `iamOauth.iam.oauth.secrets.create` | Iam oauth secrets create. |
| `iamOauth.iam.oauth.secrets` | `delete` | `DELETE /backend/v3/api/iam/oauth/secrets/{secretId}` | dual-token | `iamOauth.iam.oauth.secrets.delete` | Iam oauth secrets delete. |
| `iamOauth.iam.oauth.surfaces` | `list` | `GET /backend/v3/api/iam/oauth/surfaces` | dual-token | `iamOauth.iam.oauth.surfaces.list` | Iam oauth surfaces list. |
| `iamOauth.iam.oauth.surfaces` | `create` | `POST /backend/v3/api/iam/oauth/surfaces` | dual-token | `iamOauth.iam.oauth.surfaces.create` | Iam oauth surfaces create. |
| `iamOauth.iam.oauth.surfaces` | `update` | `PATCH /backend/v3/api/iam/oauth/surfaces/{surfaceId}` | dual-token | `iamOauth.iam.oauth.surfaces.update` | Iam oauth surfaces update. |
| `iamOauth.iam.oauth.surfaces` | `delete` | `DELETE /backend/v3/api/iam/oauth/surfaces/{surfaceId}` | dual-token | `iamOauth.iam.oauth.surfaces.delete` | Iam oauth surfaces delete. |
| `iamOauth.iam.oauth.tenantBindings` | `list` | `GET /backend/v3/api/iam/oauth/tenant_bindings` | dual-token | `iamOauth.iam.oauth.tenantBindings.list` | Iam oauth tenant Bindings list. |
| `iamOauth.iam.oauth.tenantBindings` | `create` | `POST /backend/v3/api/iam/oauth/tenant_bindings` | dual-token | `iamOauth.iam.oauth.tenantBindings.create` | Iam oauth tenant Bindings create. |
| `iamOauth.iam.oauth.tenantBindings` | `update` | `PATCH /backend/v3/api/iam/oauth/tenant_bindings/{bindingId}` | dual-token | `iamOauth.iam.oauth.tenantBindings.update` | Iam oauth tenant Bindings update. |
| `iamOauth.iam.oauth.webhookConfigs` | `list` | `GET /backend/v3/api/iam/oauth/webhook_configs` | dual-token | `iamOauth.iam.oauth.webhookConfigs.list` | Iam oauth webhook Configs list. |
| `iamOauth.iam.oauth.webhookConfigs` | `create` | `POST /backend/v3/api/iam/oauth/webhook_configs` | dual-token | `iamOauth.iam.oauth.webhookConfigs.create` | Iam oauth webhook Configs create. |
| `iamOauth.iam.oauth.webhookConfigs` | `update` | `PATCH /backend/v3/api/iam/oauth/webhook_configs/{webhookConfigId}` | dual-token | `iamOauth.iam.oauth.webhookConfigs.update` | Iam oauth webhook Configs update. |
| `iamOauth.iam.oauth.webhookConfigs` | `delete` | `DELETE /backend/v3/api/iam/oauth/webhook_configs/{webhookConfigId}` | dual-token | `iamOauth.iam.oauth.webhookConfigs.delete` | Iam oauth webhook Configs delete. |
| `iamOauth.iam.oauth.webhookConfigs.verifications` | `create` | `POST /backend/v3/api/iam/oauth/webhook_configs/{webhookConfigId}/verifications` | dual-token | `iamOauth.iam.oauth.webhookConfigs.verifications.create` | Iam oauth webhook Configs verifications create. |
| `iam.organizationMemberships` | `list` | `GET /backend/v3/api/iam/organization_memberships` | dual-token | `iam.organizationMemberships.list` | Organization Memberships list. |
| `iam.organizationMemberships` | `create` | `POST /backend/v3/api/iam/organization_memberships` | dual-token | `iam.organizationMemberships.create` | Organization Memberships create. |
| `iam.organizationMemberships` | `update` | `PATCH /backend/v3/api/iam/organization_memberships/{membershipId}` | dual-token | `iam.organizationMemberships.update` | Organization Memberships update. |
| `iam.organizationMemberships` | `delete` | `DELETE /backend/v3/api/iam/organization_memberships/{membershipId}` | dual-token | `iam.organizationMemberships.delete` | Organization Memberships delete. |
| `iam.organizationMemberships.departments` | `update` | `PUT /backend/v3/api/iam/organization_memberships/{membershipId}/departments` | dual-token | `iam.organizationMemberships.departments.update` | Organization Memberships departments update. |
| `iam.organizationMemberships.roster` | `list` | `GET /backend/v3/api/iam/organization_memberships/roster` | dual-token | `iam.organizationMemberships.roster.list` | Organization Memberships roster list. |
| `iam.organizations` | `list` | `GET /backend/v3/api/iam/organizations` | dual-token | `iam.organizations.list` | Organizations list. |
| `iam.organizations` | `create` | `POST /backend/v3/api/iam/organizations` | dual-token | `iam.organizations.create` | Organizations create. |
| `iam.organizations` | `retrieve` | `GET /backend/v3/api/iam/organizations/{organizationId}` | dual-token | `iam.organizations.retrieve` | Organizations retrieve. |
| `iam.organizations` | `update` | `PATCH /backend/v3/api/iam/organizations/{organizationId}` | dual-token | `iam.organizations.update` | Organizations update. |
| `iam.organizations` | `delete` | `DELETE /backend/v3/api/iam/organizations/{organizationId}` | dual-token | `iam.organizations.delete` | Organizations delete. |
| `iam.organizations` | `initializeResources` | `POST /backend/v3/api/iam/organizations/{organizationId}/initialize_resources` | dual-token | `iam.organizations.initializeResources` | Organizations initialize Resources. |
| `iam.organizations.superAdmin` | `retrieve` | `GET /backend/v3/api/iam/organizations/{organizationId}/super_admin` | dual-token | `iam.organizations.superAdmin.retrieve` | Organizations super Admin retrieve. |
| `iam.organizations.superAdmin` | `update` | `PUT /backend/v3/api/iam/organizations/{organizationId}/super_admin` | dual-token | `iam.organizations.superAdmin.update` | Organizations super Admin update. |
| `iam.organizations.tree` | `retrieve` | `GET /backend/v3/api/iam/organizations/tree` | dual-token | `iam.organizations.tree.retrieve` | Organizations tree retrieve. |
| `iam.permissions` | `list` | `GET /backend/v3/api/iam/permissions` | dual-token | `iam.permissions.list` | Permissions list. |
| `iam.permissions` | `create` | `POST /backend/v3/api/iam/permissions` | dual-token | `iam.permissions.create` | Permissions create. |
| `iam.permissions` | `retrieve` | `GET /backend/v3/api/iam/permissions/{permissionId}` | dual-token | `iam.permissions.retrieve` | Permissions retrieve. |
| `iam.permissions` | `update` | `PATCH /backend/v3/api/iam/permissions/{permissionId}` | dual-token | `iam.permissions.update` | Permissions update. |
| `iam.permissions` | `delete` | `DELETE /backend/v3/api/iam/permissions/{permissionId}` | dual-token | `iam.permissions.delete` | Permissions delete. |
| `iam.permissions.resources` | `list` | `GET /backend/v3/api/iam/permissions/resources` | dual-token | `iam.permissions.resources.list` | Permissions resources list. |
| `iam.policies` | `list` | `GET /backend/v3/api/iam/policies` | dual-token | `iam.policies.list` | Policies list. |
| `iam.policies` | `create` | `POST /backend/v3/api/iam/policies` | dual-token | `iam.policies.create` | Policies create. |
| `iam.policies` | `retrieve` | `GET /backend/v3/api/iam/policies/{policyId}` | dual-token | `iam.policies.retrieve` | Policies retrieve. |
| `iam.policies` | `update` | `PATCH /backend/v3/api/iam/policies/{policyId}` | dual-token | `iam.policies.update` | Policies update. |
| `iam.policies` | `delete` | `DELETE /backend/v3/api/iam/policies/{policyId}` | dual-token | `iam.policies.delete` | Policies delete. |
| `iam.positionAssignments` | `list` | `GET /backend/v3/api/iam/position_assignments` | dual-token | `iam.positionAssignments.list` | Position Assignments list. |
| `iam.positionAssignments` | `create` | `POST /backend/v3/api/iam/position_assignments` | dual-token | `iam.positionAssignments.create` | Position Assignments create. |
| `iam.positionAssignments` | `update` | `PATCH /backend/v3/api/iam/position_assignments/{assignmentId}` | dual-token | `iam.positionAssignments.update` | Position Assignments update. |
| `iam.positions` | `list` | `GET /backend/v3/api/iam/positions` | dual-token | `iam.positions.list` | Positions list. |
| `iam.positions` | `create` | `POST /backend/v3/api/iam/positions` | dual-token | `iam.positions.create` | Positions create. |
| `iam.positions` | `update` | `PATCH /backend/v3/api/iam/positions/{positionId}` | dual-token | `iam.positions.update` | Positions update. |
| `iam.positions` | `delete` | `DELETE /backend/v3/api/iam/positions/{positionId}` | dual-token | `iam.positions.delete` | Positions delete. |
| `iam.providerAccounts` | `list` | `GET /backend/v3/api/iam/provider_accounts` | dual-token | `iam.providerAccounts.list` | Provider Accounts list. |
| `iam.providerAccounts` | `create` | `POST /backend/v3/api/iam/provider_accounts` | dual-token | `iam.providerAccounts.create` | Provider Accounts create. |
| `iam.providerAccounts` | `retrieve` | `GET /backend/v3/api/iam/provider_accounts/{providerAccountId}` | dual-token | `iam.providerAccounts.retrieve` | Provider Accounts retrieve. |
| `iam.providerAccounts` | `update` | `PATCH /backend/v3/api/iam/provider_accounts/{providerAccountId}` | dual-token | `iam.providerAccounts.update` | Provider Accounts update. |
| `iam.providerAccounts` | `delete` | `DELETE /backend/v3/api/iam/provider_accounts/{providerAccountId}` | dual-token | `iam.providerAccounts.delete` | Provider Accounts delete. |
| `iam.providerAccounts.credentials` | `list` | `GET /backend/v3/api/iam/provider_accounts/{providerAccountId}/credentials` | dual-token | `iam.providerAccounts.credentials.list` | Provider Accounts credentials list. |
| `iam.providerAccounts.credentials` | `create` | `POST /backend/v3/api/iam/provider_accounts/{providerAccountId}/credentials` | dual-token | `iam.providerAccounts.credentials.create` | Provider Accounts credentials create. |
| `iam.providerAccounts.credentials.reveal` | `retrieve` | `GET /backend/v3/api/iam/provider_accounts/{providerAccountId}/credentials/reveal` | dual-token | `iam.providerAccounts.credentials.reveal.retrieve` | Provider Accounts credentials reveal retrieve. |
| `iam.providerAccounts` | `default` | `POST /backend/v3/api/iam/provider_accounts/{providerAccountId}/default` | dual-token | `iam.providerAccounts.default` | Provider Accounts default. |
| `iam.providerAccounts.resolve` | `retrieve` | `GET /backend/v3/api/iam/provider_accounts/resolve` | dual-token | `iam.providerAccounts.resolve.retrieve` | Provider Accounts resolve retrieve. |
| `iam.providerCredentials` | `revoke` | `POST /backend/v3/api/iam/provider_credentials/{credentialId}/revoke` | dual-token | `iam.providerCredentials.revoke` | Provider Credentials revoke. |
| `iam.roleBindings` | `list` | `GET /backend/v3/api/iam/role_bindings` | dual-token | `iam.roleBindings.list` | Role Bindings list. |
| `iam.roleBindings` | `create` | `POST /backend/v3/api/iam/role_bindings` | dual-token | `iam.roleBindings.create` | Role Bindings create. |
| `iam.roleBindings` | `update` | `PATCH /backend/v3/api/iam/role_bindings/{roleBindingId}` | dual-token | `iam.roleBindings.update` | Role Bindings update. |
| `iam.roleBindings` | `delete` | `DELETE /backend/v3/api/iam/role_bindings/{roleBindingId}` | dual-token | `iam.roleBindings.delete` | Role Bindings delete. |
| `iam.roleTemplates` | `list` | `GET /backend/v3/api/iam/role_templates` | dual-token | `iam.roleTemplates.list` | Role Templates list. |
| `iam.roleTemplates` | `create` | `POST /backend/v3/api/iam/role_templates` | dual-token | `iam.roleTemplates.create` | Role Templates create. |
| `iam.roleTemplates` | `retrieve` | `GET /backend/v3/api/iam/role_templates/{templateId}` | dual-token | `iam.roleTemplates.retrieve` | Role Templates retrieve. |
| `iam.roleTemplates` | `update` | `PATCH /backend/v3/api/iam/role_templates/{templateId}` | dual-token | `iam.roleTemplates.update` | Role Templates update. |
| `iam.roleTemplates` | `delete` | `DELETE /backend/v3/api/iam/role_templates/{templateId}` | dual-token | `iam.roleTemplates.delete` | Role Templates delete. |
| `iam.roleTemplates` | `apply` | `POST /backend/v3/api/iam/role_templates/{templateId}/apply` | dual-token | `iam.roleTemplates.apply` | Role Templates apply. |
| `iam.roles` | `list` | `GET /backend/v3/api/iam/roles` | dual-token | `iam.roles.list` | Roles list. |
| `iam.roles` | `create` | `POST /backend/v3/api/iam/roles` | dual-token | `iam.roles.create` | Roles create. |
| `iam.roles` | `retrieve` | `GET /backend/v3/api/iam/roles/{roleId}` | dual-token | `iam.roles.retrieve` | Roles retrieve. |
| `iam.roles` | `update` | `PATCH /backend/v3/api/iam/roles/{roleId}` | dual-token | `iam.roles.update` | Roles update. |
| `iam.roles` | `delete` | `DELETE /backend/v3/api/iam/roles/{roleId}` | dual-token | `iam.roles.delete` | Roles delete. |
| `iam.roles.menuPolicy` | `retrieve` | `GET /backend/v3/api/iam/roles/{roleId}/menu_policy` | dual-token | `iam.roles.menuPolicy.retrieve` | Roles menu Policy retrieve. |
| `iam.roles.menuPolicy` | `update` | `PUT /backend/v3/api/iam/roles/{roleId}/menu_policy` | dual-token | `iam.roles.menuPolicy.update` | Roles menu Policy update. |
| `iam.roles.permissions` | `list` | `GET /backend/v3/api/iam/roles/{roleId}/permissions` | dual-token | `iam.roles.permissions.list` | Roles permissions list. |
| `iam.roles.permissions` | `create` | `POST /backend/v3/api/iam/roles/{roleId}/permissions` | dual-token | `iam.roles.permissions.create` | Roles permissions create. |
| `iam.roles.permissions` | `delete` | `DELETE /backend/v3/api/iam/roles/{roleId}/permissions/{permissionId}` | dual-token | `iam.roles.permissions.delete` | Roles permissions delete. |
| `iam.securityEvents` | `list` | `GET /backend/v3/api/iam/security_events` | dual-token | `iam.securityEvents.list` | Security Events list. |
| `iam.securityEvents` | `retrieve` | `GET /backend/v3/api/iam/security_events/{securityEventId}` | dual-token | `iam.securityEvents.retrieve` | Security Events retrieve. |
| `iam.serviceAccountCredentials` | `revoke` | `POST /backend/v3/api/iam/service_account_credentials/{credentialId}/revoke` | dual-token | `iam.serviceAccountCredentials.revoke` | Service Account Credentials revoke. |
| `iam.serviceAccountTokens` | `create` | `POST /backend/v3/api/iam/service_account_tokens` | bootstrap-body | `iam.serviceAccountTokens.create` | Service Account Tokens create. |
| `iam.serviceAccounts` | `list` | `GET /backend/v3/api/iam/service_accounts` | dual-token | `iam.serviceAccounts.list` | Service Accounts list. |
| `iam.serviceAccounts` | `create` | `POST /backend/v3/api/iam/service_accounts` | dual-token | `iam.serviceAccounts.create` | Service Accounts create. |
| `iam.serviceAccounts` | `retrieve` | `GET /backend/v3/api/iam/service_accounts/{serviceAccountId}` | dual-token | `iam.serviceAccounts.retrieve` | Service Accounts retrieve. |
| `iam.serviceAccounts` | `update` | `PATCH /backend/v3/api/iam/service_accounts/{serviceAccountId}` | dual-token | `iam.serviceAccounts.update` | Service Accounts update. |
| `iam.serviceAccounts` | `delete` | `DELETE /backend/v3/api/iam/service_accounts/{serviceAccountId}` | dual-token | `iam.serviceAccounts.delete` | Service Accounts delete. |
| `iam.serviceAccounts.credentials` | `create` | `POST /backend/v3/api/iam/service_accounts/{serviceAccountId}/credentials` | dual-token | `iam.serviceAccounts.credentials.create` | Service Accounts credentials create. |
| `iam.tenants` | `list` | `GET /backend/v3/api/iam/tenants` | dual-token | `iam.tenants.list` | Tenants list. |
| `iam.tenants` | `create` | `POST /backend/v3/api/iam/tenants` | dual-token | `iam.tenants.create` | Tenants create. |
| `iam.tenants` | `retrieve` | `GET /backend/v3/api/iam/tenants/{tenantId}` | dual-token | `iam.tenants.retrieve` | Tenants retrieve. |
| `iam.tenants` | `update` | `PATCH /backend/v3/api/iam/tenants/{tenantId}` | dual-token | `iam.tenants.update` | Tenants update. |
| `iam.tenants` | `delete` | `DELETE /backend/v3/api/iam/tenants/{tenantId}` | dual-token | `iam.tenants.delete` | Tenants delete. |
| `iam.enterpriseOrders` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/applications/{applicationId}/enterprise_orders` | dual-token | `iam.enterpriseOrders.list` | Enterprise Orders list. |
| `iam.enterpriseOrders` | `create` | `POST /backend/v3/api/iam/tenants/{tenantId}/applications/{applicationId}/enterprise_orders` | dual-token | `iam.enterpriseOrders.create` | Enterprise Orders create. |
| `iam.publisherEnterpriseOrders` | `retrieve` | `GET /backend/v3/api/iam/tenants/{tenantId}/applications/{applicationId}/enterprise_orders/{orderId}` | dual-token | `iam.publisherEnterpriseOrders.retrieve` | Publisher Enterprise Orders retrieve. |
| `iam.enterpriseOrders` | `cancel` | `POST /backend/v3/api/iam/tenants/{tenantId}/applications/{applicationId}/enterprise_orders/{orderId}/cancel` | dual-token | `iam.enterpriseOrders.cancel` | Enterprise Orders cancel. |
| `iam.enterpriseOrders.events` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/applications/{applicationId}/enterprise_orders/{orderId}/events` | dual-token | `iam.enterpriseOrders.events.list` | Enterprise Orders events list. |
| `iam.enterpriseOrders` | `terminate` | `POST /backend/v3/api/iam/tenants/{tenantId}/applications/{applicationId}/enterprise_orders/{orderId}/terminate` | dual-token | `iam.enterpriseOrders.terminate` | Enterprise Orders terminate. |
| `iam.enterpriseApplications` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/enterprise_applications` | dual-token | `iam.enterpriseApplications.list` | Enterprise Applications list. |
| `iam.enterpriseOrderAuthorizations` | `create` | `POST /backend/v3/api/iam/tenants/{tenantId}/enterprise_order_authorizations` | dual-token | `iam.enterpriseOrderAuthorizations.create` | Enterprise Order Authorizations create. |
| `iam.enterpriseOrderTerminations` | `create` | `POST /backend/v3/api/iam/tenants/{tenantId}/enterprise_order_terminations` | dual-token | `iam.enterpriseOrderTerminations.create` | Enterprise Order Terminations create. |
| `iam.enterpriseGrants` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders` | dual-token | `iam.enterpriseGrants.list` | Enterprise Grants list. |
| `iam.enterpriseOrders` | `retrieve` | `GET /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}` | dual-token | `iam.enterpriseOrders.retrieve` | Enterprise Orders retrieve. |
| `iam.enterpriseOrders` | `update` | `PATCH /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}` | dual-token | `iam.enterpriseOrders.update` | Enterprise Orders update. |
| `iam.enterpriseSeatBlacklist` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seat_blacklist` | dual-token | `iam.enterpriseSeatBlacklist.list` | Enterprise Seat Blacklist list. |
| `iam.enterpriseSeatBlacklist` | `create` | `POST /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seat_blacklist` | dual-token | `iam.enterpriseSeatBlacklist.create` | Enterprise Seat Blacklist create. |
| `iam.enterpriseSeatBlacklist` | `delete` | `DELETE /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seat_blacklist/{entryId}` | dual-token | `iam.enterpriseSeatBlacklist.delete` | Enterprise Seat Blacklist delete. |
| `iam.enterpriseSeatPolicies` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seat_policies` | dual-token | `iam.enterpriseSeatPolicies.list` | Enterprise Seat Policies list. |
| `iam.enterpriseSeatPolicies` | `create` | `POST /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seat_policies` | dual-token | `iam.enterpriseSeatPolicies.create` | Enterprise Seat Policies create. |
| `iam.enterpriseSeatPolicies` | `retrieve` | `GET /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seat_policies/{policyId}` | dual-token | `iam.enterpriseSeatPolicies.retrieve` | Enterprise Seat Policies retrieve. |
| `iam.enterpriseSeatPolicies` | `update` | `PATCH /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seat_policies/{policyId}` | dual-token | `iam.enterpriseSeatPolicies.update` | Enterprise Seat Policies update. |
| `iam.enterpriseSeatPolicies` | `delete` | `DELETE /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seat_policies/{policyId}` | dual-token | `iam.enterpriseSeatPolicies.delete` | Enterprise Seat Policies delete. |
| `iam.enterpriseSeats` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seats` | dual-token | `iam.enterpriseSeats.list` | Enterprise Seats list. |
| `iam.enterpriseSeats` | `create` | `POST /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seats` | dual-token | `iam.enterpriseSeats.create` | Enterprise Seats create. |
| `iam.enterpriseSeats` | `delete` | `DELETE /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seats/{seatId}` | dual-token | `iam.enterpriseSeats.delete` | Enterprise Seats delete. |
| `iam.enterpriseSeats` | `bulkRelease` | `POST /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seats/bulk_release` | dual-token | `iam.enterpriseSeats.bulkRelease` | Enterprise Seats bulk Release. |
| `iam.enterpriseSeats` | `export` | `POST /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/{orderId}/seats/export` | dual-token | `iam.enterpriseSeats.export` | Enterprise Seats export. |
| `iam.enterpriseOrders` | `subscribe` | `POST /backend/v3/api/iam/tenants/{tenantId}/enterprise_orders/subscribe` | dual-token | `iam.enterpriseOrders.subscribe` | Enterprise Orders subscribe. |
| `iam.installations` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/installations` | dual-token | `iam.installations.list` | Installations list. |
| `iam.installations.management` | `create` | `POST /backend/v3/api/iam/tenants/{tenantId}/installations` | dual-token | `iam.installations.management.create` | Installations management create. |
| `iam.installations.management` | `update` | `PATCH /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}` | dual-token | `iam.installations.management.update` | Installations management update. |
| `iam.installations.credentials` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/credentials` | dual-token | `iam.installations.credentials.list` | Installations credentials list. |
| `iam.installations.credentials` | `create` | `POST /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/credentials` | dual-token | `iam.installations.credentials.create` | Installations credentials create. |
| `iam.installations.credentials.policy` | `update` | `PUT /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/credentials/{credentialId}/policy` | dual-token | `iam.installations.credentials.policy.update` | Installations credentials policy update. |
| `iam.installations.credentials` | `revoke` | `POST /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/credentials/{credentialId}/revoke` | dual-token | `iam.installations.credentials.revoke` | Installations credentials revoke. |
| `iam.installations.credentials` | `rotate` | `POST /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/credentials/{credentialId}/rotate` | dual-token | `iam.installations.credentials.rotate` | Installations credentials rotate. |
| `iam.installations.management` | `disable` | `POST /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/disable` | dual-token | `iam.installations.management.disable` | Installations management disable. |
| `iam.installations.management` | `enable` | `POST /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/enable` | dual-token | `iam.installations.management.enable` | Installations management enable. |
| `iam.installations.environments` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/environments` | dual-token | `iam.installations.environments.list` | Installations environments list. |
| `iam.installations.environments` | `update` | `PUT /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/environments/{environmentKey}` | dual-token | `iam.installations.environments.update` | Installations environments update. |
| `iam.installations.environments` | `delete` | `DELETE /backend/v3/api/iam/tenants/{tenantId}/installations/{installationId}/environments/{environmentKey}` | dual-token | `iam.installations.environments.delete` | Installations environments delete. |
| `iam.installations.summary` | `retrieve` | `GET /backend/v3/api/iam/tenants/{tenantId}/installations/summary` | dual-token | `iam.installations.summary.retrieve` | Installations summary retrieve. |
| `iam.tenants.members` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/members` | dual-token | `iam.tenants.members.list` | Tenants members list. |
| `iam.tenants.members` | `create` | `POST /backend/v3/api/iam/tenants/{tenantId}/members` | dual-token | `iam.tenants.members.create` | Tenants members create. |
| `iam.tenants.members` | `update` | `PATCH /backend/v3/api/iam/tenants/{tenantId}/members/{userId}` | dual-token | `iam.tenants.members.update` | Tenants members update. |
| `iam.tenants.members` | `delete` | `DELETE /backend/v3/api/iam/tenants/{tenantId}/members/{userId}` | dual-token | `iam.tenants.members.delete` | Tenants members delete. |
| `iam.publisherEnterpriseOrders` | `list` | `GET /backend/v3/api/iam/tenants/{tenantId}/publisher_enterprise_orders` | dual-token | `iam.publisherEnterpriseOrders.list` | Publisher Enterprise Orders list. |
| `iam.users` | `list` | `GET /backend/v3/api/iam/users` | dual-token | `iam.users.list` | Users list. |
| `iam.users` | `create` | `POST /backend/v3/api/iam/users` | dual-token | `iam.users.create` | Users create. |
| `iam.users` | `retrieve` | `GET /backend/v3/api/iam/users/{userId}` | dual-token | `iam.users.retrieve` | Users retrieve. |
| `iam.users` | `update` | `PATCH /backend/v3/api/iam/users/{userId}` | dual-token | `iam.users.update` | Users update. |
| `iam.users` | `delete` | `DELETE /backend/v3/api/iam/users/{userId}` | dual-token | `iam.users.delete` | Users delete. |
| `iam.users` | `ban` | `POST /backend/v3/api/iam/users/{userId}/ban` | dual-token | `iam.users.ban` | Users ban. |
| `iam.users` | `unban` | `POST /backend/v3/api/iam/users/{userId}/unban` | dual-token | `iam.users.unban` | Users unban. |

### Language Packages

| Language | Package | Install | Workspace | Status |
| --- | --- | --- | --- | --- |
| TypeScript | `@sdkwork/iam-backend-sdk` | `npm install @sdkwork/iam-backend-sdk` | `sdkwork-iam-backend-sdk-typescript` | materialized |
| Python | `sdkwork-iam-backend-sdk` | `pip install sdkwork-iam-backend-sdk` | `sdkwork-iam-backend-sdk-python` | materialized |
| Go | `github.com/sdkwork/sdkwork-iam-backend-sdk` | `go get github.com/sdkwork/sdkwork-iam-backend-sdk` | `sdkwork-iam-backend-sdk-go` | materialized |
| Java | `com.sdkwork:sdkwork-iam-backend-sdk` | `mvn dependency:get -Dartifact=com.sdkwork:sdkwork-iam-backend-sdk:LATEST` | `sdkwork-iam-backend-sdk-java` | materialized |
| Kotlin | `com.sdkwork:sdkwork-iam-backend-sdk` | `implementation("com.sdkwork:sdkwork-iam-backend-sdk:LATEST")` | `sdkwork-iam-backend-sdk-kotlin` | materialized |
| Rust | `sdkwork-iam-backend-sdk` | `cargo add sdkwork-iam-backend-sdk` | `sdkwork-iam-backend-sdk-rust` | materialized |
| C# | `SDKWork.Iam.BackendSdk` | `dotnet add package SDKWork.Iam.BackendSdk` | `sdkwork-iam-backend-sdk-csharp` | materialized |
| Swift | `sdkwork-iam-backend-sdk` | `# Add package dependency: sdkwork-iam-backend-sdk` | `sdkwork-iam-backend-sdk-swift` | materialized |
| Dart | `sdkwork_iam_backend_sdk` | `dart pub add sdkwork_iam_backend_sdk` | `sdkwork-iam-backend-sdk-dart` | materialized |
| Flutter | `sdkwork_iam_backend_sdk` | `flutter pub add sdkwork_iam_backend_sdk` | `sdkwork-iam-backend-sdk-flutter` | materialized |
| PHP | `sdkwork/iam-backend-sdk` | `composer require sdkwork/iam-backend-sdk` | `sdkwork-iam-backend-sdk-php` | materialized |
| Ruby | `sdkwork-iam-backend-sdk` | `gem install sdkwork-iam-backend-sdk` | `sdkwork-iam-backend-sdk-ruby` | materialized |

### Dependency SDKs

No dependency SDKs declared (`sdkDependencies: []`).

### Agent And Machine Entrypoints

- [AGENTS.md](AGENTS.md) — agent integration guide
- [sdk-capabilities.json](sdk-capabilities.json) — machine-readable capability index
- [iam-backend-sdk-integration/SKILL.md](skills/iam-backend-sdk-integration/SKILL.md) — integration skill (declared in [skills/README.md](skills/README.md))
- Generated language READMEs: `sdkwork-iam-backend-sdk-typescript/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-python/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-go/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-java/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-kotlin/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-rust/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-csharp/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-swift/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-dart/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-flutter/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-php/generated/server-openapi/README.md`, `sdkwork-iam-backend-sdk-ruby/generated/server-openapi/README.md`

### Regenerate And Verify

Run from the repository root:

```bash
node sdks/sdkwork-iam-backend-sdk/bin/generate-sdk.mjs
node ../sdkwork-specs/tools/sync-sdk-docs.mjs --repo .
node ../sdkwork-specs/tools/check-sdk-docs-standard.mjs --repo .
```

### License

`AGPL-3.0-or-later` — see repository [LICENSE](../../LICENSE).
<!-- sdkwork:sdk-docs:end -->
