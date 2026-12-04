use std::{fs, path::Path};

use proc_macro2::{TokenStream, TokenTree};
use syn::{ext::IdentExt, visit::Visit, UseTree};

// Each row names a module (a directory or file, relative to apps/backend) and the
// path prefixes its files may not use. `crate::` is the crate the module belongs
// to: `common/src` is the shared domain crate, `src` the entry-point crate. Cargo
// already stops `common` from using the entry points, because it does not depend
// on them. Add a row here when a module needs another restriction.
const RULES: &[(&str, &[&str])] = &[
    (
        "common/src/platform",
        &["crate::repositories", "crate::services"],
    ),
    ("common/src/repositories.rs", &["crate::services"]),
    ("common/src/services", &["sqlx"]),
    // Entry points use common's repositories but never declare their own.
    ("src/discord", &["crate::http", "common::repository"]),
    ("src/http", &["crate::discord", "common::repository"]),
    (
        "src/http/services",
        &[
            "axum",
            "sqlx",
            "crate::http::mcp",
            "crate::http::oauth",
            "crate::http::routes",
            "crate::http::state",
        ],
    ),
    (
        "src/http/platform",
        &[
            "axum",
            "crate::http::services",
            "crate::http::routes",
            "common::repositories",
            "common::services",
        ],
    ),
    (
        "src/http/mcp",
        &[
            "crate::http::oauth",
            "crate::http::routes",
            "crate::http::state",
            "common::repositories",
            "sqlx",
        ],
    ),
];

/// Dependencies `common` may not declare, so it stays free of any entry point's framework.
const COMMON_FORBIDDEN_DEPENDENCIES: &[&str] = &["axum", "axum_typed_multipart", "tower-http"];

fn rule(directory: &str) -> &'static [&'static str] {
    RULES.iter().find(|rule| rule.0 == directory).unwrap().1
}

struct Dependencies {
    depth: usize,
    forbidden: &'static [&'static str],
    violations: Vec<String>,
}

impl Dependencies {
    fn crate_path(&self, segments: &[String]) -> Option<usize> {
        match segments.first().map(String::as_str) {
            Some("crate") => Some(1),
            Some("super") if self.depth > 0 => {
                let parents = segments.iter().take_while(|part| *part == "super").count();
                (parents == self.depth).then_some(parents)
            }
            _ => None,
        }
    }

    fn path(&mut self, segments: &[String]) {
        let path = match self.crate_path(segments) {
            Some(offset) => std::iter::once("crate")
                .chain(segments[offset..].iter().map(String::as_str))
                .collect::<Vec<_>>(),
            None if matches!(segments.first().map(String::as_str), Some("super")) => return,
            None => segments.iter().map(String::as_str).collect(),
        };
        for forbidden in self.forbidden {
            let prefix: Vec<_> = forbidden.split("::").collect();
            if path.starts_with(&prefix) {
                self.violations.push((*forbidden).into());
            }
        }
    }

    /// Whether a macro token could start a path this checker cares about.
    fn starts_path(&self, ident: &str) -> bool {
        matches!(ident, "crate" | "super")
            || self
                .forbidden
                .iter()
                .any(|forbidden| forbidden.split("::").next() == Some(ident))
    }

    fn imported_path(&mut self, segments: &[String]) {
        let crate_root = self
            .crate_path(segments)
            .is_some_and(|offset| segments.get(offset).is_none_or(|segment| segment == "self"));
        if crate_root {
            self.violations
                .push("crate root (use an explicit module)".into());
        } else {
            self.path(segments);
        }
    }

    fn macro_paths(&mut self, tokens: TokenStream) {
        let tokens: Vec<_> = tokens.into_iter().collect();
        let mut index = 0;
        while let Some(token) = tokens.get(index) {
            match token {
                TokenTree::Group(group) => self.macro_paths(group.stream()),
                TokenTree::Ident(ident) if self.starts_path(&ident.unraw().to_string()) => {
                    let mut path = vec![ident.unraw().to_string()];
                    while let [TokenTree::Punct(first), TokenTree::Punct(second), TokenTree::Ident(next), ..] =
                        &tokens[index + 1..]
                    {
                        if first.as_char() != ':' || second.as_char() != ':' {
                            break;
                        }
                        path.push(next.unraw().to_string());
                        index += 3;
                    }
                    if path.len() > 1 {
                        self.path(&path);
                    }
                }
                _ => {}
            }
            index += 1;
        }
    }

    fn use_tree(&mut self, tree: &UseTree, prefix: &mut Vec<String>) {
        match tree {
            UseTree::Path(path) => {
                prefix.push(path.ident.unraw().to_string());
                self.use_tree(&path.tree, prefix);
                prefix.pop();
            }
            UseTree::Group(group) => {
                for tree in &group.items {
                    self.use_tree(tree, prefix);
                }
            }
            UseTree::Name(name) => {
                prefix.push(name.ident.unraw().to_string());
                self.imported_path(prefix);
                prefix.pop();
            }
            UseTree::Rename(rename) => {
                prefix.push(rename.ident.unraw().to_string());
                self.imported_path(prefix);
                prefix.pop();
            }
            UseTree::Glob(_) => self.imported_path(prefix),
        }
    }
}

impl<'ast> Visit<'ast> for Dependencies {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.use_tree(&item.tree, &mut Vec::new());
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let segments: Vec<_> = path
            .segments
            .iter()
            .map(|s| s.ident.unraw().to_string())
            .collect();
        self.path(&segments);
        syn::visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, invocation: &'ast syn::Macro) {
        self.visit_path(&invocation.path);
        self.macro_paths(invocation.tokens.clone());
    }

    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        self.depth += 1;
        syn::visit::visit_item_mod(self, module);
        self.depth -= 1;
    }
}

fn violations(source: &str, depth: usize, forbidden: &'static [&'static str]) -> Vec<String> {
    let source = syn::parse_file(source).expect("parse Rust source");
    let mut dependencies = Dependencies {
        depth,
        forbidden,
        violations: Vec::new(),
    };
    dependencies.visit_file(&source);
    dependencies.violations.sort();
    dependencies.violations.dedup();
    dependencies.violations
}

fn check_file(
    path: &Path,
    depth: usize,
    forbidden: &'static [&'static str],
    errors: &mut Vec<String>,
) {
    for target in violations(&fs::read_to_string(path).unwrap(), depth, forbidden) {
        errors.push(format!(
            "{} imports {target}, which this layer disallows",
            path.display()
        ));
    }
}

fn check_directory(
    directory: &Path,
    depth: usize,
    forbidden: &'static [&'static str],
    errors: &mut Vec<String>,
) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            check_directory(&path, depth + 1, forbidden, errors);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let file_depth = depth + usize::from(path.file_name().unwrap() != "mod.rs");
            check_file(&path, file_depth, forbidden, errors);
        }
    }
}

#[test]
fn layers_only_depend_in_the_allowed_direction() {
    let backend = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut errors = Vec::new();
    for (directory, forbidden) in RULES {
        let depth = directory
            .split('/')
            .skip_while(|part| *part != "src")
            .count()
            - 1;
        let module = backend.join(directory);
        if module.is_dir() {
            check_directory(&module, depth, forbidden, &mut errors);
        } else {
            check_file(&module, depth, forbidden, &mut errors);
        }
    }
    errors.sort();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn common_does_not_depend_on_an_entry_point_framework() {
    let manifest =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("common/Cargo.toml"))
            .unwrap();
    let declared: Vec<_> = manifest
        .lines()
        .filter_map(|line| line.split(['=', '.', ' ']).next())
        .collect();
    for dependency in COMMON_FORBIDDEN_DEPENDENCIES {
        assert!(
            !declared.contains(dependency),
            "common must not depend on {dependency}"
        );
    }
}

#[test]
fn dependency_rules_detect_grouped_imports_aliases_and_qualified_paths() {
    assert_eq!(
        violations(
            "use crate::{r#services as s, repositories::{self as r}};",
            1,
            rule("common/src/platform")
        ),
        ["crate::repositories", "crate::services"]
    );
    assert_eq!(
        violations(
            "mod child { pub use super::super::services::*; }",
            1,
            rule("common/src/repositories.rs")
        ),
        ["crate::services"]
    );
    assert_eq!(
        violations(
            "fn handler() -> (crate::http::routes::Type, sqlx::PgPool) { todo!() }",
            2,
            rule("src/http/mcp")
        ),
        ["crate::http::routes", "sqlx"]
    );
    assert!(violations(
        "use crate::{platform::discord::Client, repositories::Store};",
        1,
        rule("common/src/services")
    )
    .is_empty());
}

#[test]
fn dependency_rules_handle_macros_and_crate_root_imports() {
    let services = rule("common/src/services");
    assert_eq!(violations("use sqlx::PgPool;", 1, services), ["sqlx"]);
    assert_eq!(
        violations(
            "const _: () = { dbg!(sqlx::query(\"SELECT 1\")); };",
            2,
            services
        ),
        ["sqlx"]
    );
    assert_eq!(
        violations(
            "const _: () = { dbg!(crate::r#discord::THING); };",
            2,
            rule("src/http")
        ),
        ["crate::discord"]
    );
    for import in [
        "use crate as backend;",
        "use crate::*;",
        "use super::{self as backend};",
    ] {
        assert_eq!(
            violations(import, 1, services),
            ["crate root (use an explicit module)"]
        );
    }
    assert!(violations("use discord::dispatch_sprint_reminders;", 2, services).is_empty());
}

#[test]
fn entry_points_use_common_repositories_but_never_declare_their_own() {
    for entry_point in ["src/discord", "src/http"] {
        assert_eq!(
            violations(
                "common::repository! { pub struct Store; impl { fn get() -> anyhow::Result<()> { query execute \"SELECT 1\" } } }",
                2,
                rule(entry_point)
            ),
            ["common::repository"]
        );
        assert!(violations(
            "use common::repositories::{PgDiscordNotificationRepository, PgOAuthRepository};",
            2,
            rule(entry_point)
        )
        .is_empty());
    }
}

#[test]
fn repositories_never_reach_up_to_services() {
    let repositories = rule("common/src/repositories.rs");
    assert_eq!(
        violations("use crate::services::tasks::Tasks;", 1, repositories),
        ["crate::services"]
    );
    assert!(violations(
        "crate::repository! { pub struct Store; impl { fn get() -> AppResult<()> { query execute \"SELECT 1\" } } }",
        1,
        repositories
    )
    .is_empty());
}

#[test]
fn http_services_and_platform_stay_below_the_handlers() {
    assert_eq!(
        violations(
            "use axum::Json; use crate::http::{routes::oauth, state::AppState};",
            3,
            rule("src/http/services")
        ),
        ["axum", "crate::http::routes", "crate::http::state"]
    );
    assert!(violations(
        "use common::repositories::OAuthRepository; use crate::http::platform::client_metadata::fetch;",
        3,
        rule("src/http/services")
    )
    .is_empty());
    assert_eq!(
        violations(
            "use crate::http::services::oauth::OAuth; use common::repositories::PgOAuthRepository;",
            3,
            rule("src/http/platform")
        ),
        ["common::repositories", "crate::http::services"]
    );
}

#[test]
fn http_and_discord_never_reach_into_each_other() {
    assert_eq!(
        violations("use crate::discord::router;", 1, rule("src/http")),
        ["crate::discord"]
    );
    assert_eq!(
        violations("use crate::http::state::AppState;", 1, rule("src/discord")),
        ["crate::http"]
    );
}

#[test]
fn mcp_shares_oauth_with_the_rest_of_http_only_through_services() {
    let mcp = rule("src/http/mcp");
    assert_eq!(
        violations(
            "use crate::http::{oauth::router, routes::projects, state::AppState};",
            2,
            mcp
        ),
        [
            "crate::http::oauth",
            "crate::http::routes",
            "crate::http::state"
        ]
    );
    assert_eq!(
        violations("use common::repositories::PgOAuthRepository;", 2, mcp),
        ["common::repositories"]
    );
    assert_eq!(violations("use sqlx::PgPool;", 2, mcp), ["sqlx"]);
    assert!(violations(
        "use crate::http::{ApiError, Json}; use crate::http::services::oauth::OAuth;",
        2,
        mcp
    )
    .is_empty());
}
