use dashmap::DashMap;
use std::sync::Arc;
use tokio::sync::broadcast;

use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::http::models::{
    BoardColumn, DocFolder, Document, DocumentAttachment, Feature, SprintDetail, SprintObjective,
    Task, TaskComment, TaskMockup,
};

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "type")]
#[allow(clippy::large_enum_variant)]
pub enum ProjectEvent {
    #[serde(rename = "presence")]
    Presence {
        event: PresenceEvent,
        project_id: Uuid,
    },
    #[serde(rename = "column.created")]
    ColumnCreated { column: BoardColumn },
    #[serde(rename = "column.updated")]
    ColumnUpdated { column: BoardColumn },
    #[serde(rename = "column.deleted")]
    ColumnDeleted { column_id: Uuid },
    #[serde(rename = "comment.created")]
    CommentCreated { comment: TaskComment },
    #[serde(rename = "comment.deleted")]
    CommentDeleted { task_id: Uuid, comment_id: Uuid },
    #[serde(rename = "comment.updated")]
    CommentUpdated { comment: TaskComment },
    #[serde(rename = "commit.linked")]
    CommitLinked { task_id: Uuid, commit_id: Uuid },
    #[serde(rename = "commits.synced")]
    CommitsSynced { count: usize },
    #[serde(rename = "document.attachment.created")]
    DocumentAttachmentCreated {
        document_id: Uuid,
        attachment: DocumentAttachment,
    },
    #[serde(rename = "document.attachment.deleted")]
    DocumentAttachmentDeleted {
        document_id: Uuid,
        attachment_id: Uuid,
    },
    #[serde(rename = "document.created")]
    DocumentCreated { document: Document },
    #[serde(rename = "document.deleted")]
    DocumentDeleted { document_id: Uuid },
    #[serde(rename = "document.updated")]
    DocumentUpdated { document: Document },
    #[serde(rename = "feature.created")]
    FeatureCreated { feature: Feature },
    #[serde(rename = "feature.deleted")]
    FeatureDeleted { feature_id: Uuid },
    #[serde(rename = "feature.updated")]
    FeatureUpdated { feature: Feature },
    #[serde(rename = "folder.created")]
    FolderCreated { folder: DocFolder },
    #[serde(rename = "folder.deleted")]
    FolderDeleted { folder_id: Uuid },
    #[serde(rename = "folder.updated")]
    FolderUpdated { folder: DocFolder },
    #[serde(rename = "member.removed")]
    MemberRemoved { user_id: Uuid },
    #[serde(rename = "mockup.created")]
    MockupCreated { task_id: Uuid, mockup: TaskMockup },
    #[serde(rename = "mockup.deleted")]
    MockupDeleted { task_id: Uuid, mockup_id: Uuid },
    #[serde(rename = "sprint.created")]
    SprintCreated { sprint: SprintDetail },
    #[serde(rename = "sprint.deleted")]
    SprintDeleted { sprint_id: Uuid },
    #[serde(rename = "sprint.ended")]
    SprintEnded { sprint: SprintDetail },
    #[serde(rename = "sprint.objective.created")]
    SprintObjectiveCreated {
        sprint_id: Uuid,
        objective: SprintObjective,
    },
    #[serde(rename = "sprint.objective.deleted")]
    SprintObjectiveDeleted { sprint_id: Uuid, objective_id: Uuid },
    #[serde(rename = "sprint.objective.updated")]
    SprintObjectiveUpdated {
        sprint_id: Uuid,
        objective: SprintObjective,
    },
    #[serde(rename = "sprint.started")]
    SprintStarted { sprint: SprintDetail },
    #[serde(rename = "sprint.updated")]
    SprintUpdated { sprint: SprintDetail },
    #[serde(rename = "task.created")]
    TaskCreated { task: Task },
    #[serde(rename = "task.deleted")]
    TaskDeleted { task_id: Uuid },
    #[serde(rename = "task.document.linked")]
    TaskDocumentLinked { task_id: Uuid, document: Document },
    #[serde(rename = "task.document.unlinked")]
    TaskDocumentUnlinked { task_id: Uuid, document_id: Uuid },
    #[serde(rename = "task.moved")]
    TaskMoved { task: Task },
    #[serde(rename = "task.updated")]
    TaskUpdated { task: Task },
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresenceEvent {
    Joined,
}

#[derive(Clone, Default)]
pub struct ProjectEvents {
    hubs: Arc<DashMap<Uuid, broadcast::Sender<String>>>,
}

impl ProjectEvents {
    pub fn project_sender(&self, project_id: Uuid) -> broadcast::Sender<String> {
        self.hubs
            .entry(project_id)
            .or_insert_with(|| {
                let (tx, _) = broadcast::channel(256);
                tx
            })
            .clone()
    }

    pub fn broadcast(&self, project_id: Uuid, event: ProjectEvent) {
        let tx = self.project_sender(project_id);
        match serde_json::to_string(&event) {
            Ok(payload) => {
                let _ = tx.send(payload);
            }
            Err(error) => tracing::error!("event serialization failed: {error}"),
        }
    }
}
