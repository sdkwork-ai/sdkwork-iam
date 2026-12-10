# OAuth Resource Accounts For Content Publishing Providers

Status: proposed. Authority remains with the global specs (`IAM_OAUTH_SPEC.md`,
`IAM_LOGIN_INTEGRATION_SPEC.md`, `DATABASE_FRAMEWORK_SPEC.md`, `API_SPEC.md`).

## 1. Purpose

The IAM OAuth catalog already supports login with social providers and owns the
generic `iam_oauth_resource_account` / `iam_oauth_resource_authorization` tables.
What is missing is a user-facing, provider-agnostic **resource authorization**
flow that lets a tenant connect a publishing channel (LinkedIn member, Facebook
Page, Instagram Business, X account, YouTube channel, WordPress site) and lets a
consumer obtain a scoped token to publish on that channel.

This note records the provider assessment and the implementation shape.

## 2. Public publishing provider assessment (December 2026)

| Provider | Public publish API | Auth | Self-serve? | Reach | First wave |
| --- | --- | --- | --- | --- | --- |
| LinkedIn | `POST /rest/posts` (member), company pages via partner API | OAuth 2.0 | Member posts are self-serve (`w_member_social`); pages need partner approval | High professional | Yes |
| Facebook Pages | `POST /{page-id}/feed`, photos, videos | OAuth 2.0 (Facebook Login for Business) | App Review + business verification | 3.0B+ | Yes |
| Instagram Business | `/media` + `/media_publish` | OAuth 2.0 via Meta Graph | Same Meta app as Facebook; business/creator account | 3.0B | Yes |
| X | `POST /2/tweets` + media upload | OAuth 2.0 (PKCE user context) | Self-serve app; pay-per-use credits since Feb 2026 | High | Yes |
| YouTube | `videos.insert` | OAuth 2.0 (Google) | Self-serve; upload audit for public videos | 2.5B+ | Phase 2 |
| WordPress.com | `/wp/v2/sites/{site}/posts` | OAuth 2.0 | Self-serve app registration | High web CMS | Phase 2 |
| TikTok | Content Posting API | OAuth 2.0 | Mandatory app audit; unaudited posts are private | ~2B | Phase 2 |
| Pinterest | `POST /v5/pins` | OAuth 2.0 | Standard access review | High | Phase 2 |
| Reddit | `POST /api/submit` | OAuth 2.0 | Self-serve; commercial terms apply | High | Phase 2 |
| Weibo / Douyin / WeChat | Platform APIs | OAuth 2.0 | Verified entity / ISV / IP allowlist | Regional high | Separate China track |
| Medium | Closed to new integrations (Jan 2025) | — | No | Declining | Exclude |
| Zhihu / Toutiao / Xiaohongshu | No self-serve creator publishing API | — | No | Regional high | Exclude |

The catalog now advertises `content.publish` plus provider publish scopes for
`linkedin`, `facebook`, `twitter`, and `google` (YouTube). See
`oauth_provider_catalog::builtin_content_publish_scopes`.

## 3. Existing IAM primitives

- `iam_oauth_provider_catalog`: provider metadata, endpoints, default scopes,
  capability/resource-kind JSON.
- `iam_oauth_integration` / `iam_oauth_client` / `iam_oauth_secret`: tenant
  application credentials, encrypted secret references, rotation metadata.
- `iam_oauth_resource_account`: the connected channel (`provider_code`,
  `resource_account_kind`, `provider_account_id`, capability JSON, status).
- `iam_oauth_resource_authorization`: scopes, authorization/refresh secret
  references, expiry and refresh state.
- `iam_oauth_authorization_state`: short-lived state for an authorization
  round-trip (to be reused for resource authorization).
- Backend admin CRUD already exists for resource accounts/authorizations.

## 4. Proposed flow

### 4.1 Start (authenticated tenant member)

`POST /app/v3/api/oauth/resource_authorizations`

Input: `providerCode`, `integrationId`, `resourceAccountKind`, `redirectUri`,
requested `scopes`, optional `resourceAccountId` (re-authorize).

Behavior:

1. Resolve the tenant integration and OAuth client (never trust a client secret
   from the request).
2. Validate the provider capability `content.publish` and the requested scopes
   against the provider publish profile; default to the least-privilege set.
3. Create `iam_oauth_authorization_state` with a random `state`, PKCE verifier
   hash (where the provider supports PKCE), tenant/organization, redirect URI,
   and a short TTL.
4. Return the provider authorization URL and state id. The state row is the only
   authority; the browser never carries tenant or account ids.

### 4.2 Callback (anonymous, provider redirect)

`GET /app/v3/api/oauth/resource_callbacks/{providerCode}?code=...&state=...`

Behavior:

1. Consume the state exactly once and verify provider, redirect URI, and expiry.
2. Exchange the code with the tenant client credentials (reuse
   `exchange_oauth_authorization_code` where possible).
3. Fetch the provider account identity (`userinfo` / page / channel endpoint).
4. Upsert `iam_oauth_resource_account` by `(tenant, provider,
   provider_account_id)` and `iam_oauth_resource_authorization` with the granted
   scopes, expiry, and encrypted token references (`iam_oauth_secret`).
5. Emit an audit event and redirect to the tenant allow-listed return URL with a
   one-time result handle. Never put tokens or provider secrets in the URL.

### 4.3 Consumer access

- `GET /app/v3/api/iam/oauth/resource_accounts` lists connected channels with
  capability/status only; secret material is never returned.
- A server-to-server internal endpoint (or a scoped token lease) issues a
  short-lived access token for a specific resource account and capability. The
  consumer (Knowledgebase publish, content tool) must not read
  `iam_oauth_secret` directly.
- Revoke/refresh endpoints update the authorization and secret state.

## 5. Provider adapters

Each provider needs a small adapter behind a common trait:

```text
authorize_url(scopes, state, pkce) -> String
exchange_code(code, verifier) -> TokenSet
fetch_identity(token) -> ProviderAccount
publish(account, contentType, payload) -> PublishReceipt (consumer side)
```

First wave: LinkedIn member posts, Facebook Pages (+ Instagram Business via the
same Meta app), X posts. Phase 2: YouTube, WordPress.com, then TikTok/Pinterest
after audits. No adapter should be enabled in production until its developer app
review/verification is complete and live evidence is recorded.

## 6. Security and compliance

- PKCE S256 for public/browser clients; state is single-use and bound to the
  redirect URI.
- Requested scopes are least-privilege and validated server-side; login scopes
  are never reused for publishing.
- Tokens live only in the secret store; list APIs return status/capability, not
  tokens. Token hashes are never reversible.
- App Review/business verification and regional rules (WeChat/Weibo/Douyin)
  remain external gates; the adapter must fail closed when credentials or
  review status are absent.
- Publishing is an external side effect: consumers must enforce idempotency and
  per-target outcome recording (the WeChat publish path already does).

## 7. Delivery phases

1. Catalog capability metadata + provider scopes (this change).
2. Generic resource-authorization start/callback + secret storage + tests with a
   mock provider.
3. LinkedIn adapter end-to-end (self-serve; no app review).
4. Facebook Pages + Instagram Business (one Meta app review).
5. X adapter (pay-per-use budget/rate metering).
6. Consumer integration (Knowledgebase publish targets) and live evidence.
