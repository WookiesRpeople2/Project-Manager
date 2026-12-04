pub mod alert_settings;
pub mod features;
pub mod notifications;
pub mod projects;
pub mod sprints;
pub mod tasks;
pub mod template;
#[macro_export]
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
