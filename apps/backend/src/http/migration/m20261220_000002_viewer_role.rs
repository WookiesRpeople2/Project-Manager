sql_migration!(
    "m20261220_000002_viewer_role",
    r#"
ALTER TABLE project_members
    DROP CONSTRAINT project_members_role_check,
    ADD CONSTRAINT project_members_role_check CHECK (role IN ('owner', 'member', 'viewer'));
"#
);
