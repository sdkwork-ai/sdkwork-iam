# sdkwork-iam-bootstrap

Shared IAM default subject and permission catalog bootstrap for SDKWork
applications. Seeds standard IAM permissions and default tenant/org/user records
for SQLite and PostgreSQL runtimes.

## Default System Accounts

Default PostgreSQL installation provisions every canonical system account declared by
`deployment_account_descriptors()`: `admin`, `manager`, `developer`, `open_developer`,
`ops`, `finance`, `content_operator`, and `publisher`, each with its declared role
bindings. Passwords are never stored in SQL seeds or committed files: the initializer
generates a per-account cryptographically random password when no explicit
`SDKWORK_IAM_<ACCOUNT>_PASSWORD` override is configured, stores only the Argon2id hash
in `iam_credential`, and appends the plaintext once to the restricted local credential
log `bootstrap-credentials.log` (under `SDKWORK_IAM_LOG_DIR`, or explicitly via
`SDKWORK_IAM_BOOTSTRAP_CREDENTIAL_LOG`; POSIX mode `0600` in a `0700` directory).
Redacted `iam_audit_event` and `iam_security_event` rows record each provisioning
without the password or hash. Re-running initialization never rotates an existing
password or writes a new credential-log record.

Operators read the local credential log during installation, change every generated
password on first login, and restrict or remove the file after handover. The file must
never be exposed through an API, shipped in an artifact, or included in diagnostic exports.

## Verification

- `pnpm run test:iam-standard-contracts`
- `cargo test -p sdkwork-iam-bootstrap` when crate tests exist
