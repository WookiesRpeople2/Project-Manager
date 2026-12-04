use std::{fs, path::Path};

use proc_macro2::{TokenStream, TokenTree};
use syn::{ext::IdentExt, visit::Visit, UseTree};

// Roots which are shared by all layers live at src/ (for example, models and error).
// Add a row here when a layer needs another dependency restriction.
const RULES: &[(&str, &[&str])] = &[
    (
        "platform",
        &[
            "repositories",
            "services",
            "http",
            "discord",
            "mcp",
            "oauth",
            "axum",
            "tower_http",
        ],
    ),
    (
        "repositories",
        &[
            "services",
            "http",
            "discord",
            "mcp",
            "oauth",
            "axum",
            "tower_http",
        ],
    ),
    (
        "services",
        &[
            "http",
            "discord",
            "mcp",
            "oauth",
            "axum",
            "tower_http",
            "sqlx",
        ],
    ),
    ("discord", &["http", "mcp", "oauth", "repositories"]),
    ("http", &["discord", "mcp", "oauth"]),
    ("mcp", &["http", "discord", "oauth", "repositories", "sqlx"]),
    ("oauth", &["http", "discord", "mcp", "repositories"]),
];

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
        let root = self
            .crate_path(segments)
            .and_then(|offset| segments.get(offset))
            .or_else(|| {
                segments
                    .first()
                    .filter(|name| matches!(name.as_str(), "axum" | "tower_http" | "sqlx"))
            });
        if let Some(root) = root.filter(|root| self.forbidden.contains(&root.as_str())) {
            self.violations.push(root.clone());
        }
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
                TokenTree::Ident(ident)
                    if matches!(
                        ident.unraw().to_string().as_str(),
                        "crate" | "super" | "axum" | "tower_http" | "sqlx"
                    ) =>
                {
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
            for target in violations(&fs::read_to_string(&path).unwrap(), file_depth, forbidden) {
                errors.push(format!(
                    "{} imports {target}, which this layer disallows",
                    path.display()
                ));
            }
        }
    }
}

#[test]
fn layers_only_depend_in_the_allowed_direction() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut errors = Vec::new();
    for (layer, forbidden) in RULES {
        check_directory(&src.join(layer), 1, forbidden, &mut errors);
    }
    errors.sort();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn dependency_rules_detect_grouped_imports_aliases_and_qualified_paths() {
    let forbidden = |layer| RULES.iter().find(|rule| rule.0 == layer).unwrap().1;

    assert_eq!(
        violations(
            "use crate::{r#services as s, repositories::{self as r}};",
            1,
            forbidden("platform")
        ),
        ["repositories", "services"]
    );
    assert_eq!(
        violations(
            "mod child { pub use super::super::services::*; }",
            1,
            forbidden("repositories")
        ),
        ["services"]
    );
    assert_eq!(
        violations(
            "fn handler() -> (crate::http::Type, crate::discord::Type) { todo!() }",
            2,
            forbidden("services")
        ),
        ["discord", "http"]
    );
    assert!(violations(
        "use crate::{platform::discord::Client, repositories::notifications::Store};",
        1,
        forbidden("services")
    )
    .is_empty());
}

#[test]
fn dependency_rules_handle_macros_and_crate_root_imports() {
    let services = RULES.iter().find(|rule| rule.0 == "services").unwrap().1;
    assert_eq!(violations("use sqlx::PgPool;", 1, services), ["sqlx"]);
    assert_eq!(
        violations(
            "const _: () = { dbg!(crate::r#http::THING); };",
            2,
            services
        ),
        ["http"]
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
fn discord_repositories_query_the_database_but_not_shared_repositories() {
    let discord = RULES.iter().find(|rule| rule.0 == "discord").unwrap().1;
    assert!(violations("use sqlx::{FromRow, PgPool};", 2, discord).is_empty());
    assert_eq!(
        violations(
            "use crate::repositories::notifications::PgNotificationRepository;",
            2,
            discord
        ),
        ["repositories"]
    );
}

#[test]
fn mcp_and_oauth_only_share_code_through_services() {
    let rule = |layer| RULES.iter().find(|rule| rule.0 == layer).unwrap().1;
    assert_eq!(
        violations(
            "use crate::{http::routes::projects, oauth::router, services::projects::Projects};",
            1,
            rule("mcp")
        ),
        ["http", "oauth"]
    );
    assert_eq!(violations("use sqlx::PgPool;", 1, rule("mcp")), ["sqlx"]);
    assert_eq!(
        violations(
            "use crate::{mcp::McpState, http::auth::AuthUser, services::oauth::OAuth};",
            1,
            rule("oauth")
        ),
        ["http", "mcp"]
    );
    assert!(violations("use sqlx::PgPool;", 2, rule("oauth")).is_empty());
    assert_eq!(
        violations("use crate::{mcp, oauth};", 1, rule("services")),
        ["mcp", "oauth"]
    );
}
