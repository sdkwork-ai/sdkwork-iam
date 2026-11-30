# Installation table identity: one name, no history

The IAM installation table has exactly one name: `iam_application_installation`.
It is born with that name in the baseline, and the retired pre-design identifier
must never appear again in a statement, filename, ledger entry, contract entry,
or document. This runbook records the decision, the change set, and the one-time
reconciliation an existing environment owes.

## Why this exists

Migration `0043` renamed the table, but a rename does not remove a name:

- the folded baseline created the table under the old name and renamed it later
  in the same file, so the old name stayed in the DDL chain;
- nine earlier migrations referred to the old name in their own SQL, and four
  filenames embedded it;
- the folded `0043` block stayed in the baseline as rename statements;
- the gateway's enterprise-authorization query was written against the
  pre-rename schema (including a `deleted_at` column the installation table
  never had), so every user credential was rejected with 403 and the hosted OAuth
  page answered the desktop callback with `error=server_error`
  (`provider-denied` in the hand-off card).

A rename converts one name into two facts that must stay in sync. That is the
debt this change removes.

## Terminal state

1. `database/ddl/baseline/postgres/0001_iam_baseline.sql` declares
   `iam_application_installation` directly, with its final index and constraint
   names. It carries no rename statement and no folded `0043` block.
2. Migration `0043` is deleted (`up` and `down`). Its effect is the baseline's
   birth name, so there is nothing left to migrate.
3. The migrations that predate the rename were rewritten to the final name, and
   the four filenames that embedded the old name were renamed with their `-- id:`
   headers.
4. `database/contract/sql-scope.json` classifies `iam_application_installation`.
   Two reviewed exceptions cover the statements that address one installation by
   its globally unique id and the cross-tenant OAuth client-id conflict probe.
5. `tests/static/governance/iam-retired-table-identity.test.mjs` fails on any
   authored occurrence of the retired identifier. It is registered in the
   governance catalog.
6. `scripts/check-sql-tenant-scope.mjs` still reports SQL that names a table the
   baseline renamed away, so a future rename cannot leave a stale statement
   behind even though this identifier is gone.

## History reconciliation

`ops_schema_migration_history` stores the checksum of every applied migration
file, and the lifecycle refuses to continue when a file no longer matches its row
(`checksum_mismatch`). A baseline-anchored fresh install records the current
checksums in one pass and needs nothing. An **existing** environment that applied
the pre-change migrations needs one reconciliation:

```sh
node tools/reconcile-migration-checksums.mjs --retire 0043 > /tmp/iam-reconcile.sql
# review /tmp/iam-reconcile.sql, then
psql "$SDKWORK_DATABASE_URL" -f /tmp/iam-reconcile.sql
```

The tool prints one `UPDATE` per migration on disk (current name and sha256) and
one `DELETE` for each `--retire` version. Each `UPDATE` is a no-op for a version
the environment never applied.

Do not run it against an environment that is still served by an image whose
`database/migrations` still contains `0043`: that image would see the row missing
and replay the rename. Run it only together with (or after) deploying an image
built from this tree.

## Environments that never applied the rename

Deleting `0043` means a database that still has the pre-design table cannot
converge by upgrading: the rename no longer exists. Such an environment must be
re-initialized on an empty database (`pnpm run db:init`) and re-seeded. List every
installation-named relation before deploying; a name other than
`iam_application_installation` means the environment predates the rename:

```sql
SELECT table_name
FROM information_schema.tables
WHERE table_schema = current_schema()
  AND table_name LIKE 'iam\_%installation%';
```

This is acceptable while the product is pre-release; after GA the equivalent
change needs a forward migration instead.

## Rollout order

1. Build and deploy a gateway image from this tree (the resolver no longer reads
   the retired name or `deleted_at`).
2. Run the reconciliation above on every environment that already applied the
   rename.
3. Drop the temporary database compatibility view that kept the previous image
   serving logins. The view recreated the retired name so the compiled resolver
   could read it; its DDL is recorded in the 2026-11-30 deployment artifact. It
   must not survive the first image built from this tree.
4. Confirm the desktop login completes and the gateway logs carry no
   `enterprise authorization rejected the credential` warning.

## Do not reintroduce

If a future change needs the installation table under another name, change the
DDL, the migrations, the contract, and the queries in one review, and update
`tests/static/governance/iam-retired-table-identity.test.mjs` only if the new
identifier is itself being retired later. Adding a rename migration recreates two
names, which is exactly the state this runbook removed.
