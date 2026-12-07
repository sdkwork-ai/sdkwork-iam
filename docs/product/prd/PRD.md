# IAM Product Requirements

Status: active
Owner: SDKWork maintainers
Application: iam
Updated: 2026-07-14
Specs: REQUIREMENTS_SPEC.md, IAM_SPEC.md, IAM_OAUTH_SPEC.md, IAM_LOGIN_INTEGRATION_SPEC.md

## 1. Background And Problem

SDKWork applications require a centralized identity and access management domain for authentication, authorization, tenant isolation, organization structure, OAuth/SSO, and admin lifecycle. IAM must ship as an embeddable domain crate set and as a standalone HTTP gateway without forking session, token, or permission logic into consumer applications.

## 2. Target Users

| Persona | Need |
| --- | --- |
| Platform operators | Tenant/user/org/permission/OAuth admin, diagnostics, audit visibility |
| Application developers | `@sdkwork/iam-app-sdk`, bootstrap Access-Token, route guards |
| End users | Password/OAuth login, session refresh, contact binding, user center |
| Commercial relying parties | OAuth AS registration, redirect URI policy, scoped tokens |

## 3. Goals And Non-Goals

### Goals

- Multi-tenant authentication and session management with server-side token hashes and refresh rotation
- RBAC with tenant-scoped bindings, standard roles, and backend-admin CRUD
- OAuth authorization server and inbound IdP integrations per `IAM_OAUTH_SPEC.md`
- Verification-code delivery through `sdkwork-messaging`; IAM validates challenges from the shared `messaging_verification_challenge` store when `SDKWORK_IAM_MESSAGING_VERIFICATION_ENABLED=true`
- Generated SDK families (`iam-app-sdk`, `iam-backend-sdk`, `iam-open-sdk`) with SdkWorkApiResponse envelopes
- PC/H5/Flutter client surfaces sharing `@sdkwork/iam-contracts` and `@sdkwork/iam-runtime`
- Production hardening: fail-closed readiness, no dev auth shortcuts, tenant-scoped WeChat identity keys, XML/AES webhook verification, callback replay protection, and external provider probes

### Non-Goals

- Verification-code delivery routes (owned by `sdkwork-messaging`)
- Platform shell/workspace UI (owned by `sdkwork-appbase`)
- Duplicate IAM SQL or signing-key logic in consumer repositories

## 4. Scope

- Rust route crates: app-api, backend-api, open-api, gateway assembly
- Database module: `iam_*` PostgreSQL schemas, migrations, and lifecycle (`database.manifest.json`)
- SQLite remains limited to separately owned embedded adapters and tests; the IAM database lifecycle root contains PostgreSQL assets only
- TypeScript packages under `apps/sdkwork-iam-common` and surface roots (PC/H5/Flutter)
- IMF registry and generated SDK families under `sdks/`

## 5. User Scenarios

1. **Tenant admin** creates tenants, organizations, users, roles, and OAuth integrations via backend-admin SDK/UI.
2. **End user** logs in with password or OAuth, selects organization when required, refreshes session, binds email/phone through messaging-backed verification.
3. **Third-party RP** completes OAuth authorization code + PKCE flow against IAM AS using tenant application `app_id` as `client_id`.
4. **Operator** runs OAuth diagnostics that execute synchronously and return succeeded/failed outcomes (not queue-only placeholders).
5. **Official-account maintainer** associates an agent, configures welcome/keyword/default replies, and has slow agent answers delivered through WeChat customer-service messages (`REQ-2026-0113`).

## 6. Success Metrics

| Metric | Target |
| --- | --- |
| `pnpm run verify` | Green on every PR |
| Production hardening | No dev fallback/env bypass active when `SDKWORK_IM_ENVIRONMENT=production`; `SDKWORK_IAM_SIGNING_MASTER_SECRET` required |
| List/tree APIs | SQL-level pagination or documented node limits (`IAM_TREE_MAX_NODES`); invalid `page_size` returns `40003` |
| Audit/security list APIs | Offset and keyset cursor modes (`k:{created_at}\|{id}`) per `PAGINATION_SPEC.md` |
| OAuth inbound IdP | Provider-specific adapters; WeChat official-account OAuth, Open Platform QR OAuth, and Mini Program `jscode2session`; no unverified `id_token` trust |
| OAuth AS outbound | RS256 JWT signing with tenant-scoped keys; JWKS publishes RS256 public keys; HS256 fallback when RS256 key is absent |
| Backend 500 errors | Sanitized client messages; SQL/driver details logged server-side only |
| Tenant admin isolation | Path `tenantId` must match session tenant unless platform tenant (`100001`) |
| Permission catalog | Global `iam_permission` mutations restricted to platform tenant |
| OAuth webhook POST | Raw XML/JSON parsing, WeChat SHA-1 or `msg_signature`, AES-256-CBC safe-mode decryption, AppID validation, and MsgId deduplication before accept |
| Contact bind / password reset | Messaging `verificationCodes.*` delivery + IAM `messaging_verification_challenge` validation when `SDKWORK_IAM_MESSAGING_VERIFICATION_ENABLED` |
| Backend admin mutations | `iam_audit_event` writes transactional with directory CRUD and OAuth admin creates/updates/deletes |
| Operator audit visibility | PC admin `@sdkwork/iam-pc-admin-audit`: typed list/retrieve OpenAPI, debounced `q` search, `detailJson` via retrieve |
| Organization admin lists | `@sdkwork/iam-pc-admin-organization` and `@sdkwork/iam-pc-admin-user` use `createSdkWorkPagedListSession` for all interactive lists |
| Official-account messages | Verified callbacks are acknowledged within the 5s window; keyword/welcome/default replies are passive, agent answers are asynchronous customer-service messages, and duplicate deliveries are idempotent through `iam_official_account_message` |

## 7. Phases

| Phase | Status |
| --- | --- |
| L3 core auth/session/RBAC | Active |
| OAuth AS + admin CRUD + diagnostics | Active; provider-specific WeChat probes and typed Mini Program exchange included |
| Production gateway + deploy manifest | Active (standalone binary plus embeddable `gateway_mount`; production security baseline required) |
| RPC runnable servers | Planned (manifests only today) |
| Enterprise MFA/SCIM/SAML | Future |

## 8. Linked Requirements

- `../sdkwork-specs/IAM_SPEC.md`
- `../sdkwork-specs/IAM_OAUTH_SPEC.md`
- `../sdkwork-specs/IAM_LOGIN_INTEGRATION_SPEC.md`
- `../sdkwork-specs/API_SPEC.md` sections 4.5 and 14-16
- `../sdkwork-specs/PAGINATION_SPEC.md`
- `../sdkwork-specs/SECURITY_SPEC.md`
- `../requirements/REQ-2026-0113-official-account-message-automation.md`

## 9. Open Questions

- RPC server delivery timeline for service discovery integration
- Redis-backed distributed session/rate-limit store is required before multi-region SaaS; PostgreSQL remains the system of record.

## 10. Release Readiness Rules

- Production bootstrap fails closed when the database node lease, signing master secret, migration, or readiness dependency is unavailable.
- The standalone gateway binary binds through `SDKWORK_IAM_APPLICATION_PUBLIC_INGRESS_BIND`, exposes graceful shutdown, and uses bounded body size, request timeout, concurrency, CORS, CSRF, WAF, rate-limit, metrics, and tracing defaults.
- PostgreSQL is the only IAM database lifecycle authority. Any embedded SQLite adapter is non-authoritative and must own a separate client-local contract before production use.
- Directory writes, password lifecycle changes, signing-key provisioning, and audit events must commit in one transaction; cross-tenant references are rejected by composite database constraints.
- API authorities are generated from Rust route manifests; `DELETE` is `204` with no body, creates are `201`, and lists use SQL-level pagination under `PAGINATION_SPEC.md`.
