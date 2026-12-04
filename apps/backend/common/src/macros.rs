//! `repository!` declares a Postgres repository from its SQL. Every repository is
//! declared with it in `crate::repositories`.

/// Declares a repository struct that holds a `PgPool`, plus either a trait it
/// implements (`pub trait Name { .. }`) or plain methods (`impl { .. }`), one SQL
/// statement per method.
///
/// ```
/// use common::error::AppResult;
/// use uuid::Uuid;
///
/// pub struct Claim<'a> {
///     pub kind: &'a str,
///     pub key: &'a str,
/// }
///
/// common::repository! {
///     /// Stores alert settings on the project row.
///     pub struct PgAlertSettingsRepository;
///
///     /// What the alert settings service needs from storage.
///     pub trait AlertSettingsRepository {
///         fn stalled_task_days(project_id: Uuid) -> AppResult<i32> {
///             query_scalar fetch_one "SELECT stalled_task_days FROM projects WHERE id = $1"
///         }
///
///         fn set_stalled_task_days(project_id: Uuid, days: i32) -> AppResult<()> {
///             query execute "UPDATE projects SET stalled_task_days = $2 WHERE id = $1"
///         }
///
///         fn claim(claim: &Claim<'_>) -> AppResult<bool> {
///             query execute "INSERT INTO claims (kind, key) VALUES ($1, $2) ON CONFLICT DO NOTHING"
///                 binds(claim.kind, claim.key)
///                 => |done| done.rows_affected() > 0
///         }
///
///         fn days_or_default(project_id: Uuid) -> AppResult<i32> {
///             |db| {
///                 let days: Option<i32> =
///                     sqlx::query_scalar("SELECT stalled_task_days FROM projects WHERE id = $1")
///                         .bind(project_id)
///                         .fetch_optional(db)
///                         .await?;
///                 Ok(days.unwrap_or(0))
///             }
///         }
///     }
/// }
///
/// common::repository! {
///     /// Plain methods, for repositories no test needs to fake.
///     pub struct ProjectNames;
///
///     impl {
///         fn names() -> AppResult<Vec<String>> {
///             query_scalar fetch_all "SELECT name FROM projects ORDER BY name"
///         }
///     }
/// }
/// ```
///
/// The struct derives `Clone` and gets `new(db: PgPool)`. A trait is declared with
/// `#[async_trait]` and `Send + Sync`, so services can hold it as `Arc<dyn Trait>`
/// and tests can implement it with fakes. Each method takes `&self` plus its
/// arguments, and its body is one of:
///
/// - `<query> <fetch> "SQL"`: runs `sqlx::<query>("SQL")`, binds the arguments in
///   order as `$1, $2, ..`, calls `.<fetch>(&db)` and returns the result.
///   `<query>` is `query`, `query_as` or `query_scalar`; `<fetch>` is `fetch_one`,
///   `fetch_optional`, `fetch_all` or `execute`. Rows decode into the return type.
/// - `query execute "SQL"`: runs the statement and returns `()`.
/// - Either of the above with `binds(a, b.c, ..)` after the SQL, to bind those
///   expressions instead of the arguments, and/or `=> |value| ..` to map the result.
/// - `|db| ..`: arbitrary code with `db: &PgPool`, for methods that are not one query.
///
/// The return type must be a `Result` whose error converts from `sqlx::Error`
/// (`AppResult` or `anyhow::Result`).
#[macro_export]
macro_rules! repository {
    (
        $(#[$attr:meta])*
        $vis:vis struct $name:ident;

        $(#[$trait_attr:meta])*
        $trait_vis:vis trait $trait:ident {
            $(
                $(#[$fn_attr:meta])*
                fn $method:ident($($arg:ident: $ty:ty),* $(,)?) -> $ret:ty {
                    $($body:tt)+
                }
            )*
        }
    ) => {
        $crate::repository!(@struct $(#[$attr])* $vis $name);

        #[$crate::macros::__private::async_trait]
        $(#[$trait_attr])*
        $trait_vis trait $trait: Send + Sync {
            $(
                $(#[$fn_attr])*
                async fn $method(&self, $($arg: $ty),*) -> $ret;
            )*
        }

        #[$crate::macros::__private::async_trait]
        impl $trait for $name {
            $(
                async fn $method(&self, $($arg: $ty),*) -> $ret {
                    $crate::repository!(@body (&self.db) [$($arg)*] $($body)+)
                }
            )*
        }
    };

    (
        $(#[$attr:meta])*
        $vis:vis struct $name:ident;

        impl {
            $(
                $(#[$fn_attr:meta])*
                fn $method:ident($($arg:ident: $ty:ty),* $(,)?) -> $ret:ty {
                    $($body:tt)+
                }
            )*
        }
    ) => {
        $crate::repository!(@struct $(#[$attr])* $vis $name);

        impl $name {
            $(
                $(#[$fn_attr])*
                $vis async fn $method(&self, $($arg: $ty),*) -> $ret {
                    $crate::repository!(@body (&self.db) [$($arg)*] $($body)+)
                }
            )*
        }
    };

    (@struct $(#[$attr:meta])* $vis:vis $name:ident) => {
        $(#[$attr])*
        #[derive(Clone)]
        $vis struct $name {
            db: $crate::macros::__private::sqlx::PgPool,
        }

        impl $name {
            $vis fn new(db: $crate::macros::__private::sqlx::PgPool) -> Self {
                Self { db }
            }
        }
    };

    (@body ($db:expr) [$($arg:ident)*] |$pool:ident| $($code:tt)+) => {{
        let $pool: &$crate::macros::__private::sqlx::PgPool = $db;
        $($code)+
    }};

    (@body ($db:expr) [$($arg:ident)*]
        $query:ident $fetch:ident $sql:literal binds($($bind:expr),* $(,)?) $($rest:tt)*
    ) => {
        $crate::repository!(@query ($db) [$($bind),*] $query $fetch $sql $($rest)*)
    };

    (@body ($db:expr) [$($arg:ident)*] $query:ident $fetch:ident $sql:literal $($rest:tt)*) => {
        $crate::repository!(@query ($db) [$($arg),*] $query $fetch $sql $($rest)*)
    };

    (@query ($db:expr) [$($bind:expr),*] query execute $sql:literal) => {{
        $crate::repository!(@run ($db) [$($bind),*] query execute $sql);
        Ok(())
    }};

    (@query ($db:expr) [$($bind:expr),*] $query:ident $fetch:ident $sql:literal => $map:expr) => {
        Ok($crate::macros::__private::map(
            $crate::repository!(@run ($db) [$($bind),*] $query $fetch $sql),
            $map,
        ))
    };

    (@query ($db:expr) [$($bind:expr),*] $query:ident $fetch:ident $sql:literal) => {
        Ok($crate::repository!(@run ($db) [$($bind),*] $query $fetch $sql))
    };

    (@run ($db:expr) [$($bind:expr),*] $query:ident $fetch:ident $sql:literal) => {
        $crate::macros::__private::sqlx::$query($sql)
            $(.bind($bind))*
            .$fetch($db)
            .await?
    };
}

#[doc(hidden)]
pub mod __private {
    pub use async_trait::async_trait;
    pub use sqlx;

    /// Calls `map` on `value`; a function call lets the closure's argument type be inferred.
    pub fn map<T, R>(value: T, map: impl FnOnce(T) -> R) -> R {
        map(value)
    }
}
