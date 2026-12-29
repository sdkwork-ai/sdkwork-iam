# IAM account operator

`iam-account.mjs` is the server-side, topology-neutral account provisioning
tool owned by `sdkwork-iam`.

It registers users, resets passwords, assigns one or more IAM roles, and proves
the resulting credential through the normal IAM login flow. It calls only the
IAM app-api and backend-api contracts. It never opens a network listener, never
accepts a password in argv, and never writes IAM tables or password hashes
directly.

The same executable works for:

- standalone deployments whose gateway listens on the same server;
- cloud deployments whose IAM or gateway is reachable on a private internal
  HTTPS/HTTP address;
- multi-instance gateways because the operations go through a normal IAM
  session and role-assignment transaction.

No PostgreSQL driver or database topology is part of this tool. A deployment
adapter resolves that deployment's IAM endpoint, public virtual host, console
origin, environment, and database name, then passes them to this executable.
The database name is retained in output as deployment evidence; it is never
used for SQL.

## Commands

Register a platform administrator and grant a role:

```sh
sudo ./iam-account register \
  --actor admin@example.com \
  --username admin@example.com \
  --display-name "Platform Admin" \
  --email admin@example.com \
  --account-type admin \
  --password-stdin < /root/.iam-new-password
```

Reset an existing account's password:

```sh
sudo ./iam-account reset-password \
  --actor admin@example.com \
  --user operator@example.com \
  --password-stdin < /root/.iam-new-password
```

Grant or repeat-grant roles:

```sh
sudo ./iam-account assign-role \
  --actor admin@example.com \
  --user operator@example.com \
  --role platform_system_admin \
  --role app_user
```

Without `--password-stdin`, the actor and new-account passwords are prompted
without terminal echo. `register` is idempotent on an existing identity: it
does not implicitly overwrite that account's password. Use `reset-password` for
an explicit password change. Repeating an existing role binding is reported as
`alreadyAssigned`; separation-of-duties and invalid-scope conflicts still fail.

## Extensible account types

The command core does not branch on account names. It reads a versioned,
secret-free account-type catalog and expands each declared type into ordinary
IAM role codes. The built-in catalog supports:

| Type | Default organization membership | Default roles |
| --- | --- | --- |
| `admin` | `100001` owner | `platform_super_admin`, `app_user` |
| `operator` | `100001` member | `platform_system_admin`, `app_user` |
| `ops` | `100001` member | `ops_support_agent`, `app_user` |

Types can be combined, and `--role` remains an additive low-level escape hatch:

```sh
sudo ./iam-account register --account-type operator --account-type ops \
  --role app_publisher ...
```

Deployments can add or override types without changing this executable:

```json
{
  "schemaVersion": 1,
  "accountTypes": {
    "warehouse_operator": {
      "displayName": "Warehouse operator",
      "description": "Inventory and dispatch operations.",
      "organizationId": "100001",
      "membershipKind": "member",
      "roles": ["inventory_operator", "app_user"]
    }
  }
}
```

Pass the file as `--account-types-file /etc/sdkwork/iam-account-types.json`.
An overlay is validated before login and merged over the built-in catalog.
`iam-account list-account-types --account-types-file ...` prints the effective
catalog, so adding a future account type never requires editing provisioning
logic or redeploying the executable.

The actor password can come from `--actor-password-file` or an interactive
prompt. The file must be a regular file inaccessible to group and other users.
A server deployment adapter may pass a root-held secret through a protected
file descriptor; do not place it in argv.

## Generic deployment profile

A deployment integration can write this secret-free JSON profile on the server:

```json
{
  "schemaVersion": 1,
  "deploymentEnvironment": "production",
  "databaseName": "sdkwork_ai_prod",
  "accountTypesFile": "/etc/sdkwork/iam-account-types.json",
  "apiBaseUrl": "http://127.0.0.1:3913",
  "consoleUrl": "https://platform.example.com/auth",
  "host": "api.example.com",
  "origin": "https://platform.example.com",
  "actor": "admin@example.com"
}
```

Invoke the tool with `--profile /path/to/profile.json`. Command-line connection
flags override profile fields. An application with no browser console
available can pass a short-lived `--bootstrap-token-file` instead of
`--console-url`.

The integration adapter belongs to the deployment package and must:

1. install this executable in a root-owned server-only operations directory;
2. resolve the profile from the deployment's own configuration;
3. avoid copying credentials into the profile or command line;
4. expose no HTTP route, CGI, web action, or agent tool that invokes it.

For this repository's generic gateway bundle, the bundle owner supplies the
thin adapter and runs the executable against loopback. Cloud backends supply an
internal HTTPS endpoint, or an internal HTTP endpoint with an explicit
`--allow-insecure-http` deployment policy. Plain HTTP to a public network is
rejected.

## IAM safety

- New passwords are limited to the IAM backend contract's 8-64 characters.
- An account type may declare `organizationId` and `membershipKind`; the
  provisioner creates or reactivates that organization membership before role
  binding, so enterprise login never receives a role-only orphan account.
- Account types are declarative data; unknown types fail closed before any
  user mutation.
- Actor and target passwords are never printed or included in JSON output.
- The bootstrap token only enters the documented credential-entry login call.
- Backend operations use a real dual-token IAM session.
- Role ids are resolved by exact active role code; ids are never hard-coded.
- Tenant roles bind the user at tenant scope. Organization roles first resolve
  or create an organization membership and bind that membership inside its own
  organization.
- The final proof performs a real target login and reads
  `/app/v3/api/auth/sessions/current`; `--skip-login-verification` exists only
  for constrained deployments and must be explicit.

Run the focused tests with:

```sh
node --test tools/operators/iam-account/iam-account.test.mjs
```
