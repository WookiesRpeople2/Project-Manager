use sea_orm::{
    sea_query::{ArrayType, ColumnType, Nullable, ValueType, ValueTypeErr},
    ColIdx, DbErr, QueryResult, TryGetError, TryGetable, Value,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

macro_rules! text_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $text:tt),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant),+
        }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }

        impl std::str::FromStr for $name {
            type Err = String;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                match text {
                    $($text => Ok(Self::$variant),)+
                    other => Err(format!(concat!("unknown ", stringify!($name), " {}"), other)),
                }
            }
        }

        impl From<$name> for Value {
            fn from(value: $name) -> Self {
                Value::String(Some(value.as_str().to_owned()))
            }
        }

        impl ValueType for $name {
            fn try_from(value: Value) -> Result<Self, ValueTypeErr> {
                match value {
                    Value::String(Some(text)) => text.parse().map_err(|_| ValueTypeErr),
                    _ => Err(ValueTypeErr),
                }
            }

            fn type_name() -> String {
                stringify!($name).to_owned()
            }

            fn array_type() -> ArrayType {
                ArrayType::String
            }

            fn column_type() -> ColumnType {
                ColumnType::Text
            }
        }

        impl Nullable for $name {
            fn null() -> Value {
                Value::String(None)
            }
        }

        impl TryGetable for $name {
            fn try_get_by<I: ColIdx>(row: &QueryResult, index: I) -> Result<Self, TryGetError> {
                String::try_get_by(row, index)?
                    .parse()
                    .map_err(|error: String| TryGetError::DbErr(DbErr::Type(error)))
            }
        }
    };
}

text_enum!(RepoKind { Github => "github", Local => "local" });
text_enum!(TaskPriority { Low => "low", Medium => "medium", High => "high", Urgent => "urgent" });
text_enum!(TaskField {
    Features => "features",
    StoryPoints => "story_points",
    Requirements => "requirements",
    Docs => "docs",
    Mockups => "mockups",
    Commits => "commits",
});
text_enum!(SprintStatus { Planned => "planned", Active => "active", Completed => "completed" });
text_enum!(RoadmapStatus { Planned => "planned", InProgress => "in_progress", Done => "done" });
text_enum!(MockupKind { Html => "html", Iframe => "iframe", File => "file" });
text_enum!(DocumentKind { Readme => "readme", Pdf => "pdf", Md => "md", Other => "other" });
text_enum!(MemberRole { Owner => "owner", Member => "member", Viewer => "viewer" });

impl MemberRole {
    pub fn can_edit(self) -> bool {
        self != Self::Viewer
    }
}

text_enum!(DiscordTargetKind { Channel => "channel", Dm => "dm" });
