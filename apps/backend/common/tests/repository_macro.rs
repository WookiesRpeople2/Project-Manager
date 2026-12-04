//! `repository!` generates repositories from SQL. These tests declare one with every
//! body form, check the offline behaviour everywhere, and run the queries against
//! Postgres when `DATABASE_URL` is set (`cargo test -- --ignored`).

use std::time::Duration;

use common::error::{AppError, AppResult};
use sqlx::{postgres::PgPoolOptions, FromRow, PgPool};

#[derive(Debug, PartialEq, FromRow)]
pub struct Note {
    pub id: i32,
    pub body: String,
}

common::repository! {
    /// Notes kept in a temporary table.
    pub struct PgNotes;

    /// The trait the macro declares, so services can hold `Arc<dyn Notes>`.
    pub trait Notes {
        fn create_table() -> AppResult<()> {
            query execute "CREATE TEMP TABLE IF NOT EXISTS notes (id INT PRIMARY KEY, body TEXT NOT NULL)"
        }

        fn insert(id: i32, body: &str) -> AppResult<bool> {
            query execute "INSERT INTO notes (id, body) VALUES ($1, $2) ON CONFLICT DO NOTHING"
                => |done| done.rows_affected() > 0
        }

        fn insert_note(note: &Note) -> AppResult<()> {
            query execute "INSERT INTO notes (id, body) VALUES ($1, $2)"
                binds(note.id, &note.body)
        }

        fn body(id: i32) -> AppResult<String> {
            query_scalar fetch_one "SELECT body FROM notes WHERE id = $1"
        }

        fn find(id: i32) -> AppResult<Option<Note>> {
            query_as fetch_optional "SELECT id, body FROM notes WHERE id = $1"
        }

        fn all() -> AppResult<Vec<Note>> {
            query_as fetch_all "SELECT id, body FROM notes ORDER BY id"
        }

        fn rename(id: i32, body: String) -> AppResult<()> {
            query execute "UPDATE notes SET body = $2 WHERE id = $1"
        }

        fn count() -> AppResult<i64> {
            |db| {
                let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notes")
                    .fetch_one(db)
                    .await?;
                Ok(count)
            }
        }
    }
}

common::repository! {
    /// Plain methods on the struct, returning `anyhow` errors.
    pub struct PgBodies;

    impl {
        fn bodies() -> anyhow::Result<Vec<String>> {
            query_scalar fetch_all "SELECT body FROM notes ORDER BY id"
        }

        fn shout(id: i32) -> anyhow::Result<Option<String>> {
            query_scalar fetch_optional "SELECT body FROM notes WHERE id = $1"
                => |body: Option<String>| body.map(|body| body.to_uppercase())
        }
    }
}

/// A pool whose connections are refused, so every query fails fast with a pool error.
fn unreachable_pool() -> PgPool {
    PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap()
}

#[tokio::test]
async fn the_repository_is_a_cloneable_struct_built_from_a_pool() {
    let notes = PgNotes::new(unreachable_pool());
    let shared: std::sync::Arc<dyn Notes> = std::sync::Arc::new(notes.clone());
    drop(shared);
    let _bodies = PgBodies::new(unreachable_pool()).clone();
}

#[tokio::test]
async fn database_errors_convert_into_the_methods_error_type() {
    let notes = PgNotes::new(unreachable_pool());
    assert!(matches!(notes.body(1).await, Err(AppError::Sqlx(_))));
    assert!(matches!(notes.insert(1, "a").await, Err(AppError::Sqlx(_))));
    assert!(matches!(
        notes.rename(1, "b".into()).await,
        Err(AppError::Sqlx(_))
    ));
    assert!(matches!(notes.count().await, Err(AppError::Sqlx(_))));
    let error = PgBodies::new(unreachable_pool())
        .bodies()
        .await
        .unwrap_err();
    assert!(error.downcast_ref::<sqlx::Error>().is_some());
}

#[tokio::test]
#[ignore = "needs DATABASE_URL pointing at a Postgres database"]
async fn every_body_form_runs_its_query() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    // One connection, so the temporary table is visible to every query.
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let notes = PgNotes::new(pool.clone());
    let bodies = PgBodies::new(pool);
    notes.create_table().await.unwrap();

    assert!(notes.insert(2, "second").await.unwrap());
    assert!(notes.insert(1, "first").await.unwrap());
    assert!(!notes.insert(1, "duplicate").await.unwrap());
    notes
        .insert_note(&Note {
            id: 3,
            body: "third".into(),
        })
        .await
        .unwrap();

    assert_eq!(notes.body(1).await.unwrap(), "first");
    assert!(matches!(
        notes.body(9).await,
        Err(AppError::Sqlx(sqlx::Error::RowNotFound))
    ));
    assert_eq!(
        notes.find(2).await.unwrap(),
        Some(Note {
            id: 2,
            body: "second".into()
        })
    );
    assert_eq!(notes.find(9).await.unwrap(), None);

    notes.rename(2, "renamed".into()).await.unwrap();
    assert_eq!(
        notes.all().await.unwrap(),
        [
            Note {
                id: 1,
                body: "first".into()
            },
            Note {
                id: 2,
                body: "renamed".into()
            },
            Note {
                id: 3,
                body: "third".into()
            }
        ]
    );
    assert_eq!(notes.count().await.unwrap(), 3);
    assert_eq!(
        bodies.bodies().await.unwrap(),
        ["first", "renamed", "third"]
    );
    assert_eq!(bodies.shout(1).await.unwrap().as_deref(), Some("FIRST"));
    assert_eq!(bodies.shout(9).await.unwrap(), None);
}
