//! `repository!` declares a Postgres repository from its SQL, so an entry point
//! (HTTP or Discord) implements a service's repository trait without writing the
//! struct, constructor, binds or fetch calls by hand.

/// Declares a repository struct that holds a `PgPool` and implements one or more
/// repository traits, one SQL statement per method.
///
/// ```
/// use common::{
///     error::AppResult, repositories::membership::member_role, vocabulary::MemberRole,
/// };
/// use uuid::Uuid;
///
/// #[async_trait::async_trait]
/// pub trait AlertSettingsRepository: Send + Sync {
///     async fn stalled_task_days(&self, project_id: Uuid) -> AppResult<i32>;
///     async fn set_stalled_task_days(&self, project_id: Uuid, days: i32) -> AppResult<()>;
///     async fn claim(&self, kind: &str, key: &str) -> AppResult<bool>;
///     async fn member_role(&self, project: Uuid, user: Uuid) -> AppResult<Option<MemberRole>>;
/// }
///
/// common::repository! {
///     /// Stores alert settings on the project row.
///     pub struct PgAlertSettingsRepository;
///
///     #[async_trait::async_trait]
///     impl AlertSettingsRepository {
///         fn stalled_task_days(project_id: Uuid) -> AppResult<i32> {
///             query_scalar fetch_one "SELECT stalled_task_days FROM projects WHERE id = $1"
///         }
///
///         fn set_stalled_task_days(project_id: Uuid, days: i32) -> AppResult<()> {
///             query execute "UPDATE projects SET stalled_task_days = $2 WHERE id = $1"
///         }
///
///         fn claim(kind: &str, key: &str) -> AppResult<bool> {
///             query execute "INSERT INTO claims (kind, key) VALUES ($1, $2) ON CONFLICT DO NOTHING"
///                 => |done| done.rows_affected() > 0
///         }
///
///         fn member_role(project: Uuid, user: Uuid) -> AppResult<Option<MemberRole>> {
///             |db| Ok(member_role(db, project, user).await?)
///         }
///     }
/// }
/// ```
///
/// The struct derives `Clone` and gets `new(db: PgPool)`. Each method becomes an
/// `async fn(&self, ..)` of the trait, and its body is one of:
///
/// - `<query> <fetch> "SQL"`: runs `sqlx::<query>("SQL")`, binds the arguments in
///   order as `$1, $2, ..`, calls `.<fetch>(&db)` and returns the result.
///   `<query>` is `query`, `query_as` or `query_scalar`; `<fetch>` is `fetch_one`,
///   `fetch_optional`, `fetch_all` or `execute`. Rows decode into the return type.
/// - `query execute "SQL"`: runs the statement and returns `()`.
/// - Either of the above followed by `=> |value| ..`, which maps the fetched value.
/// - `|db| ..`: arbitrary code with `db: &PgPool`, for methods that are not one query.
///
/// The return type must be a `Result` whose error converts from `sqlx::Error`
/// (`AppResult` or `anyhow::Result`). Attributes above `impl`, such as
/// `#[async_trait::async_trait]`, are applied to the generated impl.
#[macro_export]
macro_rules! repository {
    (
        $(#[$attr:meta])*
        $vis:vis struct $name:ident;

        $(
            $(#[$impl_attr:meta])*
            impl $trait:path {
                $(
                    $(#[$fn_attr:meta])*
                    fn $method:ident($($arg:ident: $ty:ty),* $(,)?) -> $ret:ty {
                        $($body:tt)+
                    }
                )*
            }
        )+
    ) => {
        $(#[$attr])*
        #[derive(Clone)]
        $vis struct $name {
            db: $crate::repositories::macros::__private::sqlx::PgPool,
        }

        impl $name {
            $vis fn new(db: $crate::repositories::macros::__private::sqlx::PgPool) -> Self {
                Self { db }
            }
        }

        $(
            $(#[$impl_attr])*
            impl $trait for $name {
                $(
                    $(#[$fn_attr])*
                    async fn $method(&self, $($arg: $ty),*) -> $ret {
                        $crate::repository!(@body (&self.db) [$($arg)*] $($body)+)
                    }
                )*
            }
        )+
    };

    (@body ($db:expr) [$($arg:ident)*] query execute $sql:literal) => {{
        $crate::repository!(@run ($db) [$($arg)*] query execute $sql);
        Ok(())
    }};

    (@body ($db:expr) [$($arg:ident)*] $query:ident $fetch:ident $sql:literal => $map:expr) => {
        Ok($crate::repositories::macros::__private::map(
            $crate::repository!(@run ($db) [$($arg)*] $query $fetch $sql),
            $map,
        ))
    };

    (@body ($db:expr) [$($arg:ident)*] $query:ident $fetch:ident $sql:literal) => {
        Ok($crate::repository!(@run ($db) [$($arg)*] $query $fetch $sql))
    };

    (@body ($db:expr) [$($arg:ident)*] |$pool:ident| $($code:tt)+) => {{
        let $pool: &$crate::repositories::macros::__private::sqlx::PgPool = $db;
        $($code)+
    }};

    (@run ($db:expr) [$($arg:ident)*] $query:ident $fetch:ident $sql:literal) => {
        $crate::repositories::macros::__private::sqlx::$query($sql)
            $(.bind($arg))*
            .$fetch($db)
            .await?
    };
}

#[doc(hidden)]
pub mod __private {
    pub use sqlx;

    /// Calls `map` on `value`; a function call lets the closure's argument type be inferred.
    pub fn map<T, R>(value: T, map: impl FnOnce(T) -> R) -> R {
        map(value)
    }
}
