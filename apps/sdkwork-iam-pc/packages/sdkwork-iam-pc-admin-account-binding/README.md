# @sdkwork/iam-pc-admin-account-binding

IAM account binding policy admin configuration surfaces for PC React applications.

## OAuth login policy

The settings page exposes the tenant-wide gates that every OAuth surface obeys:

- `oauthLogin.enabled` and `wechatOfficialAccountEnabled` — master switch and
  the official-account entry switch.
- `oauthLogin.accountAssociation` — whether an inbound OAuth identity may link
  an existing account, the ownership-proof channel (`phone` or `email`), silent
  linking on a provider-verified contact, and whether an untrusted contact must
  be proven first.
- `oauthLogin.autoRegistrationEnabled` — whether an unmatched identity may
  create an account.

The App Center stores a per-application override on the Deploy binding; this
tenant policy remains the outer gate and the fallback when no application
binding policy exists. Legacy `phoneAssociation` documents are read as the
phone variant of `accountAssociation`.

## Verification

- `pnpm --filter @sdkwork/iam-pc-admin-account-binding typecheck`
