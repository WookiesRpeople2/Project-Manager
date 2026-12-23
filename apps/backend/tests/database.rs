mod support;

use chrono::{Duration, SubsecRound, Utc};
use project_manager::{
    email::{alerts as email, magic_links},
    github::{commits, repos},
    http::{
        entities::users,
        events::ProjectEvents,
        models::{
            CreateColumnRequest, CreateFeatureRequest, CreateObjectiveRequest,
            CreateProjectRequest, CreateRepoRequest, CreateSprintRequest, CreateTaskRequest,
            UpdateRepoRequest, UpdateTaskRequest,
        },
        services::{
            features::Features,
            notifications::claim,
            projects::{member_role, Projects},
            sprints::Sprints,
            tasks::TaskRepository,
        },
        vocabulary::{MemberRole, RepoKind, TaskPriority},
    },
    mcp::oauth::store::{
        AuthorizationCode, CleanupCutoffs, CodeClaim, Grant, OAuthClient, OAuthRepository,
    },
};
use sea_orm::{ActiveModelTrait, EntityTrait, IntoActiveModel, Set};
use serde_json::json;
use support::{database, user};
use uuid::Uuid;

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn projects_features_and_sprints_round_trip() {
    let db = database().await;
    let owner = user(&db, "Owner").await;
    let events = ProjectEvents::default();
    let projects = Projects::new(db.clone(), events.clone());

    let project = projects
        .create(
            owner,
            CreateProjectRequest {
                name: "Board".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        member_role(&db, project.id, owner).await.unwrap(),
        Some(MemberRole::Owner)
    );
    assert_eq!(
        member_role(&db, project.id, Uuid::new_v4()).await.unwrap(),
        None
    );
    assert!(projects
        .list(owner)
        .await
        .unwrap()
        .iter()
        .any(|listed| listed.id == project.id));
    let column = projects
        .create_column(owner, project.id, CreateColumnRequest { name: "QA".into() })
        .await
        .unwrap();
    let names: Vec<_> = projects
        .columns(owner, project.id)
        .await
        .unwrap()
        .into_iter()
        .map(|column| column.name)
        .collect();
    assert_eq!(
        names,
        [
            "Todo",
            "In progress",
            "Reviewing",
            "Validating",
            "QA",
            "Done"
        ]
    );
    assert!(projects
        .create_column(owner, project.id, CreateColumnRequest { name: "qa".into() })
        .await
        .is_err());
    assert_eq!(column.project_id, project.id);

    let features = Features::new(db.clone(), events.clone());
    let feature = features
        .create(
            owner,
            project.id,
            CreateFeatureRequest {
                name: "Search".into(),
                description: Some("Find things".into()),
                color: Some("#ff0000".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        features.list(owner, project.id).await.unwrap()[0].id,
        feature.id
    );

    let sprints = Sprints::new(db.clone(), events);
    let detail = sprints
        .create(
            owner,
            project.id,
            CreateSprintRequest {
                name: "Sprint 1".into(),
                goal: Some("Ship".into()),
                starts_on: None,
                ends_on: None,
                objectives: Some(vec!["First".into(), "  ".into()]),
            },
        )
        .await
        .unwrap();
    let second = sprints
        .create_objective(
            owner,
            project.id,
            detail.sprint.id,
            CreateObjectiveRequest {
                title: "Second".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(second.position, 1.0);
    let listed = sprints.list(owner, project.id).await.unwrap();
    assert_eq!(listed.len(), 1);
    let titles: Vec<_> = listed[0]
        .objectives
        .iter()
        .map(|objective| objective.title.as_str())
        .collect();
    assert_eq!(titles, ["First", "Second"]);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn tasks_are_created_found_changed_and_deleted() {
    let db = database().await;
    let owner = user(&db, "Owner").await;
    let project = Projects::new(db.clone(), ProjectEvents::default())
        .create(
            owner,
            CreateProjectRequest {
                name: "Tasks board".into(),
            },
        )
        .await
        .unwrap();
    let tasks = &db;
    let columns = tasks.columns(project.id, "".into()).await.unwrap();
    let (todo, done) = (columns[0].0, columns[4].0);

    let task = tasks
        .create(
            project.id,
            CreateTaskRequest {
                title: "Write tests".into(),
                column_id: todo,
                description: None,
                priority: Some(TaskPriority::High),
                story_points: Some(3),
                hidden_fields: None,
                feature_ids: None,
                assignee_id: Some(owner),
                sprint_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(task.priority, TaskPriority::High);
    assert_eq!(task.story_points, Some(3));
    assert_eq!(task.position, 0.0);
    assert_eq!(
        tasks.fetch_task(project.id, task.id).await.unwrap().title,
        "Write tests"
    );
    assert_eq!(
        tasks.task_id(project.id, task.task_number).await.unwrap(),
        task.id
    );
    assert_eq!(
        tasks.tasks(project.id, "write".into()).await.unwrap(),
        [(task.task_number, "Write tests".to_string())]
    );
    for prefix in ["#", "TASK-", "task-"] {
        assert_eq!(
            tasks
                .tasks(project.id, format!("{prefix}{}", task.task_number))
                .await
                .unwrap(),
            [(task.task_number, "Write tests".to_string())]
        );
    }
    assert_eq!(
        tasks.projects(owner, "tasks".into()).await.unwrap(),
        [(project.id, "Tasks board".to_string())]
    );
    assert_eq!(
        tasks.projects(owner, "%".into()).await.unwrap(),
        [],
        "query characters match literally"
    );
    assert_eq!(
        tasks.columns_named(project.id, "done").await.unwrap(),
        [(done, false)]
    );
    assert_eq!(
        tasks.columns_named(project.id, "Done").await.unwrap(),
        [(done, true)]
    );
    assert_eq!(
        tasks
            .columns_named(project.id, &done.to_string())
            .await
            .unwrap(),
        [(done, false)]
    );
    assert_eq!(tasks.active_sprint(project.id).await.unwrap(), None);
    assert!(tasks.linked_user("no-such-discord-user").await.is_err());

    let updated = tasks
        .update(
            project.id,
            task.id,
            UpdateTaskRequest {
                title: Some("Write more tests".into()),
                description: None,
                story_points: None,
                hidden_fields: None,
                priority: None,
                spec: None,
                column_id: None,
                feature_ids: None,
                assignee_id: Some(None),
                sprint_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.title, "Write more tests");
    assert_eq!(updated.assignee_id, None);
    assert_eq!(updated.priority, TaskPriority::High);
    let moved = tasks
        .move_to_column(project.id, task.id, done, None)
        .await
        .unwrap();
    assert_eq!(moved.column_id, done);
    assert_eq!(moved.position, 0.0);

    tasks.delete(project.id, task.id).await.unwrap();
    assert!(tasks.fetch_task(project.id, task.id).await.is_err());
    assert!(tasks.delete(project.id, task.id).await.is_err());
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn oauth_clients_codes_and_grants_round_trip() {
    let db = database().await;
    let owner = user(&db, "Owner").await;
    let oauth = &db;
    let now = Utc::now().trunc_subsecs(6);
    let client = OAuthClient {
        id: Uuid::new_v4().to_string(),
        name: "Claude".into(),
        redirect_uris: vec!["https://claude.ai/callback".into()],
        auth_method: "none".into(),
        secret_hash: None,
        created_at: now,
    };
    oauth.insert_client(&client).await.unwrap();
    oauth.ensure_metadata_client(&client).await.unwrap();
    assert_eq!(
        oauth.client(&client.id).await.unwrap(),
        Some(client.clone())
    );

    let code = AuthorizationCode {
        code_hash: Uuid::new_v4().to_string(),
        client_id: client.id.clone(),
        user_id: owner,
        redirect_uri: client.redirect_uris[0].clone(),
        code_challenge: "challenge".into(),
        scope: "mcp".into(),
        resource: "https://pm.example.com/api/mcp".into(),
        expires_at: now + Duration::minutes(5),
    };
    oauth.insert_code(&code).await.unwrap();
    let grant_id = Uuid::new_v4();
    let CodeClaim::Claimed(claimed) = oauth.claim_code(&code.code_hash, grant_id).await.unwrap()
    else {
        panic!("the first redemption claims the code");
    };
    assert_eq!(claimed.user_id, owner);
    assert!(matches!(
        oauth.claim_code(&code.code_hash, grant_id).await.unwrap(),
        CodeClaim::Reused
    ));
    assert!(matches!(
        oauth.claim_code("unknown", grant_id).await.unwrap(),
        CodeClaim::Unknown
    ));

    let mut grant = Grant {
        id: grant_id,
        client_id: client.id.clone(),
        user_id: owner,
        scope: code.scope.clone(),
        resource: code.resource.clone(),
        access_token_hash: Uuid::new_v4().to_string(),
        access_expires_at: now + Duration::hours(1),
        refresh_token_hash: Uuid::new_v4().to_string(),
        refresh_expires_at: now + Duration::days(30),
        previous_refresh_token_hash: None,
        created_at: now,
        refreshed_at: None,
    };
    assert!(oauth.insert_grant(&grant, &code.code_hash).await.unwrap());
    let stored = oauth
        .grant_by_access_token(&grant.access_token_hash)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.id, grant.id);

    let previous = grant.refresh_token_hash.clone();
    grant.previous_refresh_token_hash = Some(previous.clone());
    grant.refresh_token_hash = Uuid::new_v4().to_string();
    grant.refreshed_at = Some(now);
    assert!(oauth.rotate_grant(&previous, &grant).await.unwrap());
    assert!(!oauth.rotate_grant(&previous, &grant).await.unwrap());
    assert!(oauth
        .grant_by_refresh_token(&grant.refresh_token_hash)
        .await
        .unwrap()
        .is_some());

    let apps = oauth.connected_apps(owner, now).await.unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].client_name, "Claude");
    assert_eq!(apps[0].last_refreshed_at, Some(now));

    assert!(oauth.revoke_code(&code.code_hash).await.unwrap());
    assert!(
        !oauth.insert_grant(&grant, &code.code_hash).await.unwrap(),
        "a revoked code issues no grant"
    );
    assert!(!oauth.delete_user_grant(owner, grant.id).await.unwrap());
    assert!(!oauth
        .delete_grant_by_previous_refresh_token(&previous)
        .await
        .unwrap());
    assert!(!oauth
        .delete_client_grant_by_token(&client.id, &grant.access_token_hash)
        .await
        .unwrap());
    oauth
        .delete_stale(CleanupCutoffs {
            grants_expired_before: now,
            codes_expired_before: now + Duration::hours(1),
            clients_registered_before: now - Duration::days(1),
        })
        .await
        .unwrap();
    assert!(
        oauth
            .claim_code(&code.code_hash, grant_id)
            .await
            .is_ok_and(|claim| matches!(claim, CodeClaim::Unknown)),
        "the expired code without a grant is cleaned up"
    );
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn email_notification_queries_run_and_claims_happen_once() {
    let db = database().await;
    email::sprint_reminders(&db).await.unwrap();
    email::stalled_tasks(&db).await.unwrap();
    let key = format!("test:{}", Uuid::new_v4());
    assert!(claim(&db, "test", &key).await.unwrap());
    assert!(!claim(&db, "test", &key).await.unwrap());
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn repositories_keep_the_fields_of_their_kind() {
    let db = database().await;
    let owner = user(&db, "Owner").await;
    let project = Projects::new(db.clone(), ProjectEvents::default())
        .create(
            owner,
            CreateProjectRequest {
                name: "Repos".into(),
            },
        )
        .await
        .unwrap();
    let repo = repos::create(
        &db,
        project.id,
        CreateRepoRequest {
            name: "api".into(),
            kind: RepoKind::Github,
            github_repo: Some("acme/api".into()),
            local_path: Some("/ignored".into()),
        },
    )
    .await
    .unwrap();
    assert_eq!(repo.local_path, None);

    let renamed = repos::update(
        &db,
        project.id,
        repo.id,
        UpdateRepoRequest {
            name: Some("web".into()),
            github_repo: None,
            local_path: Some("/still-ignored".into()),
        },
    )
    .await
    .unwrap();
    assert_eq!(renamed.name, "web");
    assert_eq!(renamed.github_repo.as_deref(), Some("acme/api"));
    assert_eq!(renamed.local_path, None);

    assert_eq!(repos::list(&db, project.id).await.unwrap().len(), 1);
    assert!(commits::list(&db, project.id).await.unwrap().is_empty());
    assert!(commits::counts(&db, project.id).await.unwrap().is_empty());
    repos::delete(&db, project.id, repo.id).await.unwrap();
    assert!(repos::delete(&db, project.id, repo.id).await.is_err());
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn magic_links_are_rate_limited_single_use_and_verify_the_account() {
    let db = database().await;
    let id = user(&db, "Linked").await;
    let account = users::Entity::find_by_id(id)
        .one(&db)
        .await
        .unwrap()
        .unwrap();
    let mut unverified = account.clone().into_active_model();
    unverified.password_hash = Set(Some("chosen-before-proof".into()));
    unverified.update(&db).await.unwrap();

    assert!(magic_links::issue(&db, "http://app", "nobody@example.com")
        .await
        .unwrap()
        .is_none());
    let message = magic_links::issue(&db, "http://app/", &account.email.to_uppercase())
        .await
        .unwrap()
        .expect("a known address gets a link");
    assert_eq!(message.to, account.email);
    assert!(
        magic_links::issue(&db, "http://app", &account.email)
            .await
            .unwrap()
            .is_none(),
        "a second link within the cooldown is refused"
    );

    let token = message
        .text
        .split("http://app/magic-link?token=")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("the email carries the sign-in url");
    let signed_in = magic_links::consume(&db, token).await.unwrap();
    assert_eq!(signed_in.id, id);
    assert!(magic_links::consume(&db, token).await.is_err());

    let account = users::Entity::find_by_id(id)
        .one(&db)
        .await
        .unwrap()
        .unwrap();
    assert!(account.email_verified_at.is_some());
    assert_eq!(account.password_hash, None);
    assert_eq!(account.magic_link_token_hash, None);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn commits_link_by_task_key_and_not_by_pull_request_number() {
    let db = database().await;
    let owner = user(&db, "Owner").await;
    let events = ProjectEvents::default();
    let project = Projects::new(db.clone(), events.clone())
        .create(
            owner,
            CreateProjectRequest {
                name: "Links".into(),
            },
        )
        .await
        .unwrap();
    let column = db.columns(project.id, "".into()).await.unwrap()[0].0;
    let mut tasks = Vec::new();
    for title in ["Merged by number", "Named by key"] {
        let request = json!({ "title": title, "column_id": column });
        let request = serde_json::from_value(request).unwrap();
        tasks.push(db.create(project.id, request).await.unwrap());
    }
    let [by_number, by_key] = [&tasks[0], &tasks[1]];

    let path = std::env::temp_dir().join(format!("links-{}", Uuid::new_v4()));
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false", "-C"])
            .arg(&path)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success());
    };
    std::fs::create_dir(&path).unwrap();
    git(&["init", "-q"]);
    let message = format!(
        "fix: login (#{})\n\nCloses task-{}",
        by_number.task_number, by_key.task_number
    );
    git(&["commit", "-q", "--allow-empty", "-m", &message]);
    repos::create(
        &db,
        project.id,
        CreateRepoRequest {
            name: "local".into(),
            kind: RepoKind::Local,
            github_repo: None,
            local_path: Some(path.to_str().unwrap().into()),
        },
    )
    .await
    .unwrap();

    let synced = commits::sync(&db, &events, project.id, None).await.unwrap();
    std::fs::remove_dir_all(&path).unwrap();
    assert_eq!(synced.synced, 1);
    let linked = async |task| commits::for_task(&db, project.id, task).await.unwrap();
    assert_eq!(linked(by_key.id).await.len(), 1);
    assert!(
        linked(by_number.id).await.is_empty(),
        "(#n) is a pull request number"
    );
}
