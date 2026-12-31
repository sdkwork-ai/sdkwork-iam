# SDKWork IAM Open SDK

This SDK family is generated from the `sdkwork-iam-open-api` authority contract for `/iam/v3/api`.

## Contract

- SDK family: `sdkwork-iam-open-sdk`
- API authority: `sdkwork-iam-open-api`
- API prefix: `/iam/v3/api`
- Audience: public OAuth provider callbacks and open ingress integrations
- Auth mode: anonymous for provider callback ingress; server middleware still resolves request context
- Request context: server middleware resolves `WebRequestContext`; clients must not send `X-Request-Id`

## Generation

Run from `sdkwork-iam`:

```bash
pnpm run sdk:generate:open
```

Cross-platform entrypoint:

```bash
node sdks/sdkwork-iam-open-sdk/bin/generate-sdk.mjs
```

Materialize contract authorities first when route manifests change:

```bash
pnpm run api:materialize
```

OpenAPI authority inputs are written to both `apis/open-api/iam/` and this family's `openapi/` directory.

## Verification

- `pnpm run verify`
- `pnpm run api:materialize`
- `node sdks/sdkwork-iam-open-sdk/bin/generate-sdk.mjs`

<!-- sdkwork:sdk-docs:start -->
<!-- sdkwork-docs:hash=1e4a2e35d2709494bd18ea03b3610198a8b4f6d6885702cd5cad418355282bfb template=1 -->
## SDK Capability Reference (Generated)

> Generated from `sdk-manifest.json`, `specs/component.spec.json`, and the family OpenAPI contract by `sdkwork-specs/tools/sync-sdk-docs.mjs`. Do not edit this block by hand; run the sync command after regenerating the SDK.

### Contract

| Fact | Value |
| --- | --- |
| Title | SDKWork IAM Open API SDK |
| SDK family | `sdkwork-iam-open-sdk` |
| SDK owner | `sdkwork-iam` |
| API authority | `sdkwork-iam-open-api` |
| Surface | `open-api` |
| API prefix | `/iam/v3/api` |
| Protocol | `http-openapi` |
| Auth | anonymous, open-api-flexible |
| Primary client | `see generated README` |
| License | `AGPL-3.0-or-later` |

### Resource Operations

| Resource | Action | HTTP | Auth | Call path | Summary |
| --- | --- | --- | --- | --- | --- |
| `iamOauth.iam.oauth.officialAccounts.wechatNotify` | `verify` | `GET /iam/v3/api/iam/oauth/official_accounts/{accountId}/wechat/notify` | anonymous | `iamOauth.iam.oauth.officialAccounts.wechatNotify.verify` | Iam oauth official Accounts wechat Notify verify. |
| `iamOauth.iam.oauth.officialAccounts.wechatNotify` | `receive` | `POST /iam/v3/api/iam/oauth/official_accounts/{accountId}/wechat/notify` | anonymous | `iamOauth.iam.oauth.officialAccounts.wechatNotify.receive` | Iam oauth official Accounts wechat Notify receive. |
| `iamOauth.iam.oauth.wechatAuthorizerCallbacks` | `verify` | `GET /iam/v3/api/iam/oauth/wechat/authorizer_callbacks/{callbackPublicId}/{authorizerAppId}` | anonymous | `iamOauth.iam.oauth.wechatAuthorizerCallbacks.verify` | Iam oauth wechat Authorizer Callbacks verify. |
| `iamOauth.iam.oauth.wechatAuthorizerCallbacks` | `receive` | `POST /iam/v3/api/iam/oauth/wechat/authorizer_callbacks/{callbackPublicId}/{authorizerAppId}` | anonymous | `iamOauth.iam.oauth.wechatAuthorizerCallbacks.receive` | Iam oauth wechat Authorizer Callbacks receive. |
| `iamOauth.iam.oauth.wechatComponentCallbacks` | `verify` | `GET /iam/v3/api/iam/oauth/wechat/component_callbacks/{callbackPublicId}` | anonymous | `iamOauth.iam.oauth.wechatComponentCallbacks.verify` | Iam oauth wechat Component Callbacks verify. |
| `iamOauth.iam.oauth.wechatComponentCallbacks` | `receive` | `POST /iam/v3/api/iam/oauth/wechat/component_callbacks/{callbackPublicId}` | anonymous | `iamOauth.iam.oauth.wechatComponentCallbacks.receive` | Iam oauth wechat Component Callbacks receive. |
| `iamOauth.iam.oauth.authorize` | `handleGet` | `GET /iam/v3/api/oauth/authorize` | anonymous | `iamOauth.iam.oauth.authorize.handleGet` | Iam oauth authorize handle Get. |
| `iamOauth.iam.oauth.introspect` | `create` | `POST /iam/v3/api/oauth/introspect` | anonymous | `iamOauth.iam.oauth.introspect.create` | Iam oauth introspect create. |
| `iamOauth.iam.oauth.jwks` | `retrieve` | `GET /iam/v3/api/oauth/jwks` | anonymous | `iamOauth.iam.oauth.jwks.retrieve` | Iam oauth jwks retrieve. |
| `iamOauth.iam.oauth.providerCallbacks` | `retrieve` | `GET /iam/v3/api/oauth/provider_callbacks/{callbackPublicId}` | open-api-flexible | `iamOauth.iam.oauth.providerCallbacks.retrieve` | Iam oauth provider Callbacks retrieve. |
| `iamOauth.iam.oauth.providerCallbacks` | `create` | `POST /iam/v3/api/oauth/provider_callbacks/{callbackPublicId}` | open-api-flexible | `iamOauth.iam.oauth.providerCallbacks.create` | Iam oauth provider Callbacks create. |
| `iamOauth.iam.oauth.revoke` | `create` | `POST /iam/v3/api/oauth/revoke` | anonymous | `iamOauth.iam.oauth.revoke.create` | Iam oauth revoke create. |
| `iamOauth.iam.oauth.token` | `create` | `POST /iam/v3/api/oauth/token` | anonymous | `iamOauth.iam.oauth.token.create` | Iam oauth token create. |
| `iamOauth.iam.oauth.userinfo` | `retrieve` | `GET /iam/v3/api/oauth/userinfo` | open-api-flexible | `iamOauth.iam.oauth.userinfo.retrieve` | Iam oauth userinfo retrieve. |
| `iamOauth.iam.oauth.authorizationServerMetadata` | `retrieve` | `GET /iam/v3/api/system/oauth/authorization_server_metadata` | anonymous | `iamOauth.iam.oauth.authorizationServerMetadata.retrieve` | Iam oauth authorization Server Metadata retrieve. |
| `iamOauth.iam.oauth.openidConfiguration` | `retrieve` | `GET /iam/v3/api/system/oauth/openid_configuration` | anonymous | `iamOauth.iam.oauth.openidConfiguration.retrieve` | Iam oauth openid Configuration retrieve. |

### Language Packages

| Language | Package | Install | Workspace | Status |
| --- | --- | --- | --- | --- |
| TypeScript | `@sdkwork/iam-open-sdk` | `npm install @sdkwork/iam-open-sdk` | `sdkwork-iam-open-sdk-typescript` | materialized |
| Python | `sdkwork-iam-open-sdk` | `pip install sdkwork-iam-open-sdk` | `sdkwork-iam-open-sdk-python` | materialized |
| Go | `github.com/sdkwork/sdkwork-iam-open-sdk` | `go get github.com/sdkwork/sdkwork-iam-open-sdk` | `sdkwork-iam-open-sdk-go` | materialized |
| Java | `com.sdkwork:sdkwork-iam-open-sdk` | `mvn dependency:get -Dartifact=com.sdkwork:sdkwork-iam-open-sdk:LATEST` | `sdkwork-iam-open-sdk-java` | materialized |
| Kotlin | `com.sdkwork:sdkwork-iam-open-sdk` | `implementation("com.sdkwork:sdkwork-iam-open-sdk:LATEST")` | `sdkwork-iam-open-sdk-kotlin` | materialized |
| Rust | `sdkwork-iam-open-sdk` | `cargo add sdkwork-iam-open-sdk` | `sdkwork-iam-open-sdk-rust` | materialized |
| C# | `SDKWork.Iam.OpenSdk` | `dotnet add package SDKWork.Iam.OpenSdk` | `sdkwork-iam-open-sdk-csharp` | materialized |
| Swift | `sdkwork-iam-open-sdk` | `# Add package dependency: sdkwork-iam-open-sdk` | `sdkwork-iam-open-sdk-swift` | materialized |
| Dart | `sdkwork_iam_open_sdk` | `dart pub add sdkwork_iam_open_sdk` | `sdkwork-iam-open-sdk-dart` | materialized |
| Flutter | `sdkwork_iam_open_sdk` | `flutter pub add sdkwork_iam_open_sdk` | `sdkwork-iam-open-sdk-flutter` | materialized |
| PHP | `sdkwork/iam-open-sdk` | `composer require sdkwork/iam-open-sdk` | `sdkwork-iam-open-sdk-php` | materialized |
| Ruby | `sdkwork-iam-open-sdk` | `gem install sdkwork-iam-open-sdk` | `sdkwork-iam-open-sdk-ruby` | materialized |

### Dependency SDKs

No dependency SDKs declared (`sdkDependencies: []`).

### Agent And Machine Entrypoints

- [AGENTS.md](AGENTS.md) — agent integration guide
- [sdk-capabilities.json](sdk-capabilities.json) — machine-readable capability index
- [iam-open-sdk-integration/SKILL.md](skills/iam-open-sdk-integration/SKILL.md) — integration skill (declared in [skills/README.md](skills/README.md))
- Generated language READMEs: `sdkwork-iam-open-sdk-typescript/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-python/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-go/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-java/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-kotlin/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-rust/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-csharp/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-swift/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-dart/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-flutter/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-php/generated/server-openapi/README.md`, `sdkwork-iam-open-sdk-ruby/generated/server-openapi/README.md`

### Regenerate And Verify

Run from the repository root:

```bash
node sdks/sdkwork-iam-open-sdk/bin/generate-sdk.mjs
node ../sdkwork-specs/tools/sync-sdk-docs.mjs --repo .
node ../sdkwork-specs/tools/check-sdk-docs-standard.mjs --repo .
```

### License

`AGPL-3.0-or-later` — see repository [LICENSE](../../LICENSE).
<!-- sdkwork:sdk-docs:end -->
