# `iam-account`

Server-only account operations for SDKWork deployments.

Authority: `sdkwork-specs/IAM_ACCOUNT_OPERATIONS_SPEC.md`.

## Commands

```bash
# Create an account or idempotently resolve an existing one, bind its roles,
# and verify a real login. Repeating the command never replaces an existing
# password.
./iam-account register \
  --profile /etc/sdkwork/iam-account.production.json \
  --actor admin \
  --user developer \
  --account-type developer \
  --password-stdin /run/secrets/iam-account-password \
  --actor-password-stdin /run/secrets/iam-admin-password

# Explicit password replacement through the IAM user-update authority.
./iam-account reset-password \
  --profile /etc/sdkwork/iam-account.production.json \
  --actor admin \
  --user developer \
  --password-stdin /run/secrets/iam-account-password \
  --actor-password-stdin /run/secrets/iam-admin-password

# Resolve active role codes and grant them idempotently.
./iam-account assign-role \
  --profile /etc/sdkwork/iam-account.production.json \
  --actor admin \
  --user developer \
  --role platform_developer \
  --role app_user \
  --actor-password-stdin /run/secrets/iam-admin-password

# Print the effective declarative account-type catalog.
./iam-account list-account-types
```

Passwords are never accepted in argv. Non-interactive runs read protected files
(`chmod 0600`) or stdin (`-`); interactive runs use a hidden prompt without
echo. Output contains only safe ids, states, role codes, counts, and deployment
evidence.

## Operation profile

Mutating commands require a non-secret deployment profile (or equivalent flags)
that names the target evidence and the IAM HTTP endpoint:

```json
{
  "schemaVersion": 1,
  "kind": "sdkwork.iam.account-operation-profile",
  "environment": "production",
  "databaseName": "sdkwork_ai_prod",
  "iamBaseUrl": "http://127.0.0.1:3905",
  "publicHost": "api.example.com",
  "oem": { "domain": "example.com" },
  "appId": "sdkwork-iam",
  "tenantId": "100001",
  "organizationId": "0"
}
```

Backend adapters map their deployed configuration onto this profile; the
command never reads database connection details and never issues SQL. It uses
the IAM app-api and backend-api HTTP authorities only.

## Account-type catalog overlay

The built-in catalog is `account-types.json` (`schemaVersion: 1` plus
`accountTypes`, mapping each type to a non-empty role-code array). A deployment
merges future account types with `--account-types-overlay <file>` or
`SDKWORK_IAM_ACCOUNT_TYPES_OVERLAY`; the same validation rejects invalid schemas,
invalid type names, empty role lists, non-string roles, and the retired
`operator` type.

Core account types provisioned by default: `admin`, `manager`, `developer`,
`open_developer`, `ops`, `finance`, `content_operator`, `publisher`.

Commercial platform extension account types available for explicit opt-in via
`iam-account register --account-type <type>` (not provisioned by default):

| Account type | Role code(s) |
| --- | --- |
| `security_admin` | `platform_security_admin`, `app_user` |
| `auditor` | `platform_auditor`, `app_user` |
| `support` | `platform_support`, `app_user` |
| `commerce_operator` | `platform_commerce_operator`, `app_user` |
| `media_operator` | `platform_media_operator`, `app_user` |
| `moderator` | `platform_moderator`, `app_user` |
| `ai_operator` | `platform_ai_operator`, `app_user` |
| `analyst` | `platform_data_analyst`, `app_user` |
| `creator` | `app_creator`, `app_user` |

Partner/organization roles (`org_merchant_admin`, `org_commerce_operator`,
`org_marketing_operator`, `org_customer_service`, `org_content_creator`,
`org_live_host`, `org_moderator`, `org_ai_operator`, `org_data_analyst`) are
bound to an active organization membership with `--organization-id` and an
organization-scoped `--role`, and `app_guest` is available for guest
read-only sessions.

## Verification

```bash
node tools/account-operations/iam-account/iam-account.test.mjs
```
