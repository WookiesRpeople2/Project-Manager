use sea_orm::entity::prelude::*;

use crate::http::vocabulary::DocumentKind;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "documents")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub project_id: Uuid,
    #[sea_orm(column_type = "Text")]
    pub name: String,
    #[sea_orm(column_type = "Text")]
    pub mime: String,
    #[sea_orm(column_type = "Text")]
    pub file_path: String,
    #[sea_orm(column_type = "Text")]
    pub kind: DocumentKind,
    pub pinned: bool,
    pub created_at: DateTimeUtc,
    pub folder_id: Option<Uuid>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::document_attachments::Entity")]
    DocumentAttachments,
    #[sea_orm(
        belongs_to = "super::document_folders::Entity",
        from = "Column::FolderId",
        to = "super::document_folders::Column::Id",
        on_update = "NoAction",
        on_delete = "SetNull"
    )]
    DocumentFolders,
    #[sea_orm(
        belongs_to = "super::projects::Entity",
        from = "Column::ProjectId",
        to = "super::projects::Column::Id",
        on_update = "NoAction",
        on_delete = "Cascade"
    )]
    Projects,
    #[sea_orm(has_many = "super::task_documents::Entity")]
    TaskDocuments,
}

impl Related<super::document_attachments::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::DocumentAttachments.def()
    }
}

impl Related<super::document_folders::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::DocumentFolders.def()
    }
}

impl Related<super::projects::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Projects.def()
    }
}

impl Related<super::task_documents::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TaskDocuments.def()
    }
}

impl Related<super::tasks::Entity> for Entity {
    fn to() -> RelationDef {
        super::task_documents::Relation::Tasks.def()
    }
    fn via() -> Option<RelationDef> {
        Some(super::task_documents::Relation::Documents.def().rev())
    }
}

impl ActiveModelBehavior for ActiveModel {}
