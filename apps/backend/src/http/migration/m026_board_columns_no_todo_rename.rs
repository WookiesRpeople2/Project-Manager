use sea_orm_migration::prelude::*;

use super::m008_board_columns::SQL;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "008_board_columns_no_todo_rename"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
