use askama::Template;

use crate::http::error::{AppError, AppResult};

macro_rules! define_email {
    (
        $vis:vis $mod_name:ident as $Name:ident {
            html: $html:literal,
            text: $text:literal,
            $($field:ident : $ty:ty),+ $(,)?
        }
    ) => {
        mod $mod_name {
            use askama::Template;

            use super::render_pair;
            use $crate::http::error::AppResult;

            #[derive(Template)]
            #[template(path = $html)]
            struct Html<'a> {
                $($field: $ty),+
            }

            #[derive(Template)]
            #[template(path = $text)]
            struct Text<'a> {
                $($field: $ty),+
            }

            pub struct Mail<'a> {
                $(pub $field: $ty),+
            }

            impl<'a> Mail<'a> {
                pub fn render(self) -> AppResult<(String, String)> {
                    render_pair(
                        Html {
                            $($field: self.$field),+
                        },
                        Text {
                            $($field: self.$field),+
                        },
                    )
                }
            }
        }

        $vis type $Name<'a> = $mod_name::Mail<'a>;
    };
}

fn render_pair(html: impl Template, text: impl Template) -> AppResult<(String, String)> {
    let html = html
        .render()
        .map_err(|error| AppError::Internal(format!("email template failed: {error}")))?;
    let text = text
        .render()
        .map_err(|error| AppError::Internal(format!("email template failed: {error}")))?;
    Ok((html, text))
}

define_email! {
    pub verify_email as VerifyEmail {
        html: "email/verify.html",
        text: "email/verify.txt",
        name: &'a str,
        verify_url: &'a str,
    }
}

define_email! {
    pub magic_link as MagicLink {
        html: "email/magic_link.html",
        text: "email/magic_link.txt",
        name: &'a str,
        sign_in_url: &'a str,
        minutes: i64,
    }
}

define_email! {
    pub sprint_ending as SprintEnding {
        html: "email/sprint_ending.html",
        text: "email/sprint_ending.txt",
        name: &'a str,
        sprint: &'a str,
        project: &'a str,
        ends_on: chrono::NaiveDate,
        board_url: &'a str,
    }
}

define_email! {
    pub stalled_task_email as StalledTaskEmail {
        html: "email/stalled_task.html",
        text: "email/stalled_task.txt",
        recipient: &'a str,
        task_number: i32,
        title: &'a str,
        assignee: &'a str,
        column: &'a str,
        days: i64,
        project: &'a str,
        board_url: &'a str,
    }
}

define_email! {
    pub task_update as TaskUpdateEmail {
        html: "email/task_update.html",
        text: "email/task_update.txt",
        recipient: &'a str,
        task_number: i32,
        title: &'a str,
        changes: &'a [String],
        project: &'a str,
        task_url: &'a str,
    }
}
