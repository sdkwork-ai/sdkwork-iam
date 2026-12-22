# Docs

IAM architecture notes, ADRs, runbooks, and operational documentation.

Owner: `sdkwork-iam` maintainers.

## Integration

Consumer applications must follow [`IAM_INTEGRATION.md`](IAM_INTEGRATION.md). IAM SQL, signing keys, scope resolution, and session/token logic belong in this repository only.

## Relationship To `sdkwork-appbase`

IAM domain code, tests, APIs, database module, and SDK families live in this repository. `sdkwork-appbase` only declares the external boundary and delegates verification.

| Topic | Canonical location |
| --- | --- |
| IAM boundary from appbase perspective | [`sdkwork-appbase/docs/architecture/tech/IAM_OWNERSHIP.md`](../../sdkwork-appbase/docs/architecture/tech/IAM_OWNERSHIP.md) |
| IAM contracts and route tests | `tests/static/` in this repo |
| IAM verification entrypoint | `pnpm run verify` (this repo) |
| Appbase delegate | `pnpm run verify:iam` from `sdkwork-appbase` root |

## Verification

```bash
pnpm run verify
pnpm run test:iam-standard-contracts
pnpm run test:user-center-standard-contracts
```

`pnpm verify` runs structure, database, composition, API envelope, gateway assembly, typecheck, API materialize, governance, and Rust workspace tests.

`pnpm run test:iam-standard-contracts` adds TypeScript surface contracts plus governed Rust HTTP and PostgreSQL integration suites. PostgreSQL app-api tests run with `--test-threads 1` and share a capped IAM SQLx pool via `tests/unified_database_env.rs`.

## OAuth / SSO

OAuth and SSO are IAM session extensions owned by this repository. Canonical contract: [`../sdkwork-specs/IAM_OAUTH_SPEC.md`](../sdkwork-specs/IAM_OAUTH_SPEC.md).

| Layer | Location |
| --- | --- |
| Rust routers (app/backend/open-api) | `crates/sdkwork-routes-iam-*`, `crates/sdkwork-iam-web-adapter` |
| Backend OAuth CRUD | `crates/sdkwork-routes-iam-backend-api/src/oauth_*` |
| TypeScript service and adapter | `apps/sdkwork-iam-common/packages/sdkwork-iam-service`, `sdkwork-iam-sdk-adapter` |
| PC admin UI | `@sdkwork/iam-pc-admin-oauth` — `SdkworkIamOauthAdminWorkspace` |
| Auth runtime discovery | `apps/sdkwork-iam-common/packages/sdkwork-iam-contracts/src/auth-runtime-metadata.ts` |

## Login Mode And Auth Surface Composition

Account-scope policy (`PERSONAL_ONLY` / `ENTERPRISE_ONLY` / `BOTH` /
`UNAVAILABLE`), decoupled personal/enterprise auth components, and the complete
login/registration/recovery/verification journey matrix are documented in
[`guides/AUTH_SURFACE_COMPOSITION.md`](guides/AUTH_SURFACE_COMPOSITION.md).

Integrators must read the `accountScopePolicy` returned by
`GET /app/v3/api/system/iam/runtime` through the generated IAM app SDK and use
the shared mode resolver in `@sdkwork/iam-contracts`. A host-supplied static
policy is only a fallback and must never widen a server-disabled channel. The
normative rules are in `IAM_LOGIN_INTEGRATION_SPEC.md` §5.0–§5.0.4 and
`IAM_SPEC.md` §5.1; the per-client package matrix is in
`APP_IDENTITY_SETTINGS_COMPOSITION_SPEC.md` §2.

## Commercial relying party onboarding (SDKWork AS)

Per `IAM_OAUTH_SPEC.md` section 4.2:

1. Enable the installation and set `runtimeConfig.oauth.relyingParty` (`enabled`, `clientId`, `redirectUris`, `allowedScopes`, `confidential`, `clientSecretHash`).
2. Use `@sdkwork/iam-pc-admin-oauth` for load/save relying-party config, or call `service.iam.installations.management.update` directly.
3. `client_id` is the registration's `clientId`, defaulting to the installation runtime `app_id`; a declared `clientId` must be unique across installations.
4. Third-party apps integrate via `@sdkwork/iam-open-sdk` with a separate OAuth bearer credential — not app login TokenManager state.
5. Register custom inbound providers in the provider catalog before tenant integrations when built-in codes are insufficient.
6. Inbound IdP login uses `@sdkwork/iam-app-sdk` OAuth sessions.
7. Disable misconfigured integrations via PC admin lifecycle actions to fail closed on inbound OAuth login.
8. Applications may declare the same registration under `oauth.relyingParty` in `agent.app.config.json`; the embedded bootstrap applies it only when `SDKWORK_IAM_OAUTH_AUTO_REGISTRATION` allows it for the lifecycle (development and test default to enabled, every other lifecycle fails closed).

## Phone / SMS Verification Codes

Phone registration, phone-code login, password reset by phone code, contact
binding and OAuth phone binding share one issuance contract
(`crates/sdkwork-iam-web-adapter/src/messaging_verification.rs`):

1. **Record first.** The code request commits the `messaging_outbound_message`
   send record and its `messaging_outbound_delivery` attempt in `queued`
   (sending) state — never pre-marked successful — together with the pending
   `messaging_verification_challenge`.
2. **Then dispatch.** The configured provider for the tenant is called next
   (`generic_http`, Aliyun and Tencent Cloud SMS dispatch for real, using the
   account's stored secret). When no usable provider is configured the record
   stays `queued` (sending) — never marked successful — with the reason in
   its send parameters (`providerConfigStatus`, for example
   `provider_not_configured`); a provider attempt that was made and rejected
   flips the record to `failed` with `error_code`/`error_message`. Either
   way the challenge stays pending, so the code remains verifiable and
   readable from the send-record detail body (message content, send
   parameters and delivery attempts in the messaging admin console).
3. **Verify once.** Registration (`SDKWORK_IAM_PHONE_VERIFICATION_REQUIRED`),
   phone-code login, password reset and binding consume the challenge
   atomically server-side; a challenge already marked `verified` by the
   messaging pre-check is accepted fresh (5 minutes) exactly once and burned.
   Consumption, lockout and supersession scrub the plaintext code from the
   durable send record (the pending window is the only time it is readable),
   and password-reset issuance dedupes within 60 seconds so the common
   double request from clients never sends — or invalidates — twice.

Email follows the same contract (`email_register_verification_required` /
`email_code_login_enabled`, code login and reset by email code): issuance
records first, then dispatch through `sdkwork-iam-web-adapter`'s email
delivery (`crates/.../email_delivery.rs` — SMTP-family providers over
implicit-TLS/STARTTLS/plain with AUTH LOGIN, plus SendGrid/Resend/Mailgun/
Postmark HTTP APIs). Unconfigured email providers likewise leave the
record queued with the reason in its send parameters, and the code
remains readable from the send-record detail body.

Self-service policy is advertised honestly:
`phoneRegisterVerificationRequired` in the verification policy reflects
`SDKWORK_IAM_PHONE_VERIFICATION_REQUIRED` instead of a hardcoded `false`, and
a production deployment with neither a messaging store nor a dev fixed code
fails closed (`503 iam_verification_unavailable`) instead of silently
accepting a code it could never verify.

## Canon Documents

| Document | Path |
| --- | --- |
| Product PRD | [product/prd/PRD.md](product/prd/PRD.md) |
| Technical architecture | [architecture/tech/TECH_ARCHITECTURE.md](architecture/tech/TECH_ARCHITECTURE.md) |
| Integration guide | [IAM_INTEGRATION.md](IAM_INTEGRATION.md) |
| Deployment | [../deployments/README.md](../deployments/README.md) |

## Layout

Add ADRs, runbooks, and architecture shards under this directory as IAM-owned documentation grows.
