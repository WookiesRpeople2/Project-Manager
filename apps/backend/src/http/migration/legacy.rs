use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbErr, EntityTrait, Set, Statement, TransactionTrait,
};
use sea_orm_migration::{seaql_migrations, MigratorTrait, SchemaManager};

use super::Migrator;

pub async fn adopt(db: &DatabaseConnection) -> Result<(), DbErr> {
    if !SchemaManager::new(db)
        .has_table("schema_migrations")
        .await?
    {
        return Ok(());
    }
    Migrator::install(db).await?;
    let known: Vec<String> = Migrator::migrations()
        .iter()
        .map(|migration| migration.name().to_owned())
        .collect();
    let tx = db.begin().await?;
    let applied = tx
        .query_all_raw(Statement::from_string(
            tx.get_database_backend(),
            "SELECT id FROM schema_migrations",
        ))
        .await?;
    let now = chrono::Utc::now().timestamp();
    let rows: Vec<_> = applied
        .iter()
        .map(|row| row.try_get::<String>("", "id"))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|version| known.contains(version))
        .map(|version| seaql_migrations::ActiveModel {
            version: Set(version),
            applied_at: Set(now),
        })
        .collect();
    if !rows.is_empty() {
        seaql_migrations::Entity::insert_many(rows)
            .on_conflict_do_nothing_on([seaql_migrations::Column::Version])
            .exec(&tx)
            .await?;
    }
    tx.execute_unprepared("DROP TABLE schema_migrations")
        .await?;
    tx.commit().await
}
