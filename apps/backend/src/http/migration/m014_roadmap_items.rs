use sea_orm_migration::prelude::*;

pub const SQL: &str = r#"
CREATE TABLE IF NOT EXISTS roadmap_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'planned'
        CHECK (status IN ('planned', 'in_progress', 'done')),
    starts_on DATE,
    ends_on DATE,
    color TEXT NOT NULL DEFAULT '#3ddc97',
    position DOUBLE PRECISION NOT NULL DEFAULT 0,
    sprint_id UUID REFERENCES sprints(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_roadmap_items_project
    ON roadmap_items(project_id, position, created_at);
"#;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "014_roadmap_items"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SQL).await?;
        Ok(())
    }
}
