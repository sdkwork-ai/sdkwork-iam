//! Repairs legacy opaque IAM user ids (`iamu_*`, UUID strings) into numeric snowflake ids.

#[cfg(feature = "sqlite")]
use sqlx::SqlitePool;
use sqlx::{PgPool, Row};

use crate::iam_entity_ids::new_iam_user_id;
use crate::iam_sql_subject::is_legacy_opaque_iam_subject_id;
use crate::DEFAULT_BOOTSTRAP_ADMIN_USER_ID;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyIamSubjectRepairReport {
    pub repaired_users: u32,
}

pub async fn repair_postgres_legacy_opaque_iam_user_ids(
    pool: &PgPool,
) -> Result<LegacyIamSubjectRepairReport, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT tenant_id, id FROM iam_user WHERE status = 'active' AND is_deleted = 0",
    )
    .fetch_all(pool)
    .await?;

    let mut repaired_users = 0_u32;
    for row in rows {
        let tenant_id: String = row.get(0);
        let user_id: String = row.get(1);
        if user_id == DEFAULT_BOOTSTRAP_ADMIN_USER_ID || !is_legacy_opaque_iam_subject_id(&user_id)
        {
            continue;
        }
        let new_user_id = new_iam_user_id();
        repair_postgres_iam_user_id_references(pool, &tenant_id, &user_id, &new_user_id).await?;
        repaired_users += 1;
    }

    Ok(LegacyIamSubjectRepairReport { repaired_users })
}

#[cfg(feature = "sqlite")]
pub async fn repair_sqlite_legacy_opaque_iam_user_ids(
    pool: &SqlitePool,
) -> Result<LegacyIamSubjectRepairReport, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT tenant_id, id FROM iam_user WHERE status = 'active' AND is_deleted = 0",
    )
    .fetch_all(pool)
    .await?;

    let mut repaired_users = 0_u32;
    for row in rows {
        let tenant_id: String = row.get(0);
        let user_id: String = row.get(1);
        if user_id == DEFAULT_BOOTSTRAP_ADMIN_USER_ID || !is_legacy_opaque_iam_subject_id(&user_id)
        {
            continue;
        }
        let new_user_id = new_iam_user_id();
        repair_sqlite_iam_user_id_references(pool, &tenant_id, &user_id, &new_user_id).await?;
        repaired_users += 1;
    }

    Ok(LegacyIamSubjectRepairReport { repaired_users })
}

async fn repair_postgres_iam_user_id_references(
    pool: &PgPool,
    tenant_id: &str,
    old_user_id: &str,
    new_user_id: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    // PostgreSQL checks non-deferrable foreign keys immediately: child rows
    // cannot be re-pointed at a user id that does not exist yet, and iam_user
    // cannot be re-keyed while child rows still reference the old id. Drop the
    // inbound foreign keys for the duration of the transaction and restore
    // them afterwards with their exact catalog definitions.
    let inbound_foreign_keys = sqlx::query(
        "SELECT conrelid::regclass::text, conname, pg_get_constraintdef(oid) \
         FROM pg_constraint \
         WHERE contype = 'f' AND confrelid = 'iam_user'::regclass \
         ORDER BY conname",
    )
    .fetch_all(&mut *tx)
    .await?;

    for row in &inbound_foreign_keys {
        let child_table: String = row.get(0);
        let constraint_name: String = row.get(1);
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "ALTER TABLE {child_table} DROP CONSTRAINT \"{constraint_name}\""
        )))
        .execute(&mut *tx)
        .await?;
    }

    for sql in postgres_user_id_reference_updates() {
        sqlx::query(sql)
            .bind(new_user_id)
            .bind(tenant_id)
            .bind(old_user_id)
            .execute(&mut *tx)
            .await?;
    }

    for row in &inbound_foreign_keys {
        let child_table: String = row.get(0);
        let constraint_name: String = row.get(1);
        let constraint_definition: String = row.get(2);
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "ALTER TABLE {child_table} \
             ADD CONSTRAINT \"{constraint_name}\" {constraint_definition}"
        )))
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await
}

#[cfg(feature = "sqlite")]
async fn repair_sqlite_iam_user_id_references(
    pool: &SqlitePool,
    tenant_id: &str,
    old_user_id: &str,
    new_user_id: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    for sql in sqlite_user_id_reference_updates() {
        sqlx::query(sql)
            .bind(new_user_id)
            .bind(tenant_id)
            .bind(old_user_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

fn postgres_user_id_reference_updates() -> [&'static str; 10] {
    // The user row is re-keyed FIRST: inbound foreign keys are dropped for
    // the transaction, and the role-binding principal-integrity trigger
    // validates the new principal id against iam_user on every binding
    // update — updating child references first would fail validation
    // because the new user row does not exist yet.
    [
        "UPDATE iam_user SET id = $1 WHERE tenant_id = $2 AND id = $3",
        "UPDATE iam_session SET user_id = $1 WHERE tenant_id = $2 AND user_id = $3",
        "UPDATE iam_credential SET user_id = $1 WHERE tenant_id = $2 AND user_id = $3",
        "UPDATE iam_user_identity SET user_id = $1 WHERE tenant_id = $2 AND user_id = $3",
        "UPDATE iam_organization_membership SET user_id = $1 WHERE tenant_id = $2 AND user_id = $3",
        "UPDATE iam_department_assignment SET user_id = $1 WHERE tenant_id = $2 AND user_id = $3",
        "UPDATE iam_position_assignment SET user_id = $1 WHERE tenant_id = $2 AND user_id = $3",
        "UPDATE iam_tenant_member SET user_id = $1 WHERE tenant_id = $2 AND user_id = $3",
        "UPDATE iam_group_member SET principal_id = $1 WHERE tenant_id = $2 AND principal_kind = 'user' AND principal_id = $3",
        "UPDATE iam_role_binding SET principal_id = $1 WHERE tenant_id = $2 AND principal_kind = 'user' AND principal_id = $3",
    ]
}

#[cfg(feature = "sqlite")]
fn sqlite_user_id_reference_updates() -> [&'static str; 10] {
    // User row first, mirroring the Postgres ordering (principal triggers
    // validate against iam_user).
    [
        "UPDATE iam_user SET id = ?1 WHERE tenant_id = ?2 AND id = ?3",
        "UPDATE iam_session SET user_id = ?1 WHERE tenant_id = ?2 AND user_id = ?3",
        "UPDATE iam_credential SET user_id = ?1 WHERE tenant_id = ?2 AND user_id = ?3",
        "UPDATE iam_user_identity SET user_id = ?1 WHERE tenant_id = ?2 AND user_id = ?3",
        "UPDATE iam_organization_membership SET user_id = ?1 WHERE tenant_id = ?2 AND user_id = ?3",
        "UPDATE iam_department_assignment SET user_id = ?1 WHERE tenant_id = ?2 AND user_id = ?3",
        "UPDATE iam_position_assignment SET user_id = ?1 WHERE tenant_id = ?2 AND user_id = ?3",
        "UPDATE iam_tenant_member SET user_id = ?1 WHERE tenant_id = ?2 AND user_id = ?3",
        "UPDATE iam_group_member SET principal_id = ?1 WHERE tenant_id = ?2 AND principal_kind = 'user' AND principal_id = ?3",
        "UPDATE iam_role_binding SET principal_id = ?1 WHERE tenant_id = ?2 AND principal_kind = 'user' AND principal_id = ?3",
    ]
}

#[cfg(test)]
mod tests {
    use super::postgres_user_id_reference_updates;
    #[cfg(feature = "sqlite")]
    use super::sqlite_user_id_reference_updates;

    #[test]
    fn reference_updates_cover_directory_assignment_tables() {
        #[cfg(feature = "sqlite")]
        let engine_updates = [
            postgres_user_id_reference_updates(),
            sqlite_user_id_reference_updates(),
        ];
        #[cfg(not(feature = "sqlite"))]
        let engine_updates = [postgres_user_id_reference_updates()];
        for updates in engine_updates {
            let joined = updates.join("\n");
            assert!(
                joined.contains("iam_department_assignment"),
                "directory department assignments must follow user id migration"
            );
            assert!(
                joined.contains("iam_position_assignment"),
                "directory position assignments must follow user id migration"
            );
            assert!(
                updates
                    .first()
                    .is_some_and(|sql| sql.contains("iam_user SET id")),
                "user row must be updated first so principal triggers validate the new id"
            );
        }
    }
}
