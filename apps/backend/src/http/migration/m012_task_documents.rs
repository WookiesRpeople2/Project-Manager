sql_migration!(
    "012_task_documents",
    r#"
CREATE TABLE IF NOT EXISTS task_documents (
    task_id UUID NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    document_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, document_id)
);

CREATE INDEX IF NOT EXISTS idx_task_documents_document ON task_documents(document_id);
"#
);
