use std::{fs, path::Path};

use proc_macro2::{TokenStream, TokenTree};
use syn::{ext::IdentExt, visit::Visit, UseTree};

// Each row names a module (a directory or file, relative to apps/backend) and the
// path prefixes its files may not use. `crate::http` is the core domain (models,
// entities, services, platform) plus the REST surface (routes, router, state);
// `discord`, `email`, `github` and `mcp` are integrations built on that core. Integrations
// use the core but never each other or the REST surface, and the core never
// reaches back up into an integration. Add a row when a module needs another
// restriction.
const INTEGRATIONS: &[&str] = &[
    "crate::discord",
    "crate::email",
    "crate::github",
    "crate::mcp",
];
const SURFACE: &[&str] = &[
    "crate::http::routes",
    "crate::http::router",
    "crate::http::state",
];

const RULES: &[(&str, &[&str])] = &[
    (
        "src/discord",
        &[
            "crate::email",
            "crate::github",
            "crate::mcp",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/email",
        &[
            "axum",
            "crate::discord",
            "crate::github",
            "crate::mcp",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/github",
        &[
            "axum",
            "crate::discord",
            "crate::email",
            "crate::mcp",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/mcp",
        &[
            "crate::discord",
            "crate::email",
            "crate::github",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/http/services",
        &[
            "axum",
            "crate::discord",
            "crate::email",
            "crate::github",
            "crate::mcp",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/http/entities",
        &[
            "axum",
            "crate::discord",
            "crate::email",
            "crate::github",
            "crate::mcp",
            "crate::http::services",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/http/platform",
        &[
            "axum",
            "crate::discord",
            "crate::email",
            "crate::github",
            "crate::mcp",
            "crate::http::services",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/http/migration",
        &[
            "crate::discord",
            "crate::email",
            "crate::github",
            "crate::mcp",
            "crate::http::services",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/http/models.rs",
        &[
            "crate::discord",
            "crate::email",
            "crate::github",
            "crate::mcp",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/http/vocabulary.rs",
        &[
            "crate::discord",
            "crate::email",
            "crate::github",
            "crate::mcp",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/http/error.rs",
        &[
            "crate::discord",
            "crate::email",
            "crate::github",
            "crate::mcp",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
    (
        "src/http/events.rs",
        &[
            "crate::discord",
            "crate::email",
            "crate::github",
            "crate::mcp",
            "crate::http::routes",
            "crate::http::router",
            "crate::http::state",
        ],
    ),
];

/// Top-level modules of the crate; anything else under `src/` is a file the
/// composition root owns. See the README's "Top-level modules".
const TOP_LEVEL_MODULES: &[&str] = &[
    "app", "bin", "discord", "email", "github", "http", "lib", "main", "mcp",
];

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
fn rules_cover_every_integration_and_the_core_surface() {
    for integration in INTEGRATIONS {
        let module = format!("src/{}", integration.trim_start_matches("crate::"));
        let forbidden = rule(&module);
        for other in INTEGRATIONS.iter().filter(|other| *other != integration) {
            assert!(forbidden.contains(other), "{module} may use {other}");
        }
        for surface in SURFACE {
            assert!(forbidden.contains(surface), "{module} may use {surface}");
        }
    }
    for (module, forbidden) in RULES.iter().filter(|rule| rule.0.starts_with("src/http")) {
        for integration in INTEGRATIONS {
            assert!(
                forbidden.contains(integration),
                "{module} may use {integration}"
            );
        }
    }
}

#[test]
fn the_crate_has_only_the_documented_top_level_modules() {
    let backend = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !backend.join("common").exists(),
        "the common crate was folded into http"
    );
    let mut modules: Vec<_> = fs::read_dir(backend.join("src"))
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            path.file_stem().unwrap().to_string_lossy().into_owned()
        })
        .collect();
    modules.sort();
    assert_eq!(modules, TOP_LEVEL_MODULES);
}

#[test]
fn dependency_rules_detect_grouped_imports_aliases_and_qualified_paths() {
    assert_eq!(
        violations(
            "use crate::{r#github as g, mcp::{self as m}};",
            1,
            rule("src/discord")
        ),
        ["crate::github", "crate::mcp"]
    );
    assert_eq!(
        violations(
            "mod child { pub use super::super::http::services::*; }",
            1,
            rule("src/http/entities")
        ),
        ["crate::http::services"]
    );
    assert_eq!(
        violations(
            "fn handler() -> (crate::http::routes::Type, axum::Json<()>) { todo!() }",
            1,
            rule("src/github")
        ),
        ["axum", "crate::http::routes"]
    );
    assert!(violations(
        "use crate::http::{entities::tasks, services::projects::Projects, error::AppResult};",
        1,
        rule("src/mcp")
    )
    .is_empty());
}

#[test]
fn dependency_rules_handle_macros_and_crate_root_imports() {
    let services = rule("src/http/services");
    assert_eq!(violations("use axum::Json;", 3, services), ["axum"]);
    assert_eq!(
        violations(
            "const _: () = { dbg!(crate::r#discord::THING); };",
            3,
            services
        ),
        ["crate::discord"]
    );
    for import in [
        "use crate as backend;",
        "use crate::*;",
        "use super::{self as backend};",
    ] {
        assert_eq!(
            violations(import, 1, rule("src/discord")),
            ["crate root (use an explicit module)"]
        );
    }
    assert!(violations("use discord::dispatch_sprint_reminders;", 3, services).is_empty());
}

#[test]
fn integrations_never_reach_into_each_other() {
    assert_eq!(
        violations("use crate::github::commits::sync;", 1, rule("src/discord")),
        ["crate::github"]
    );
    assert_eq!(
        violations("use crate::discord::destinations;", 1, rule("src/github")),
        ["crate::discord"]
    );
    assert_eq!(
        violations(
            "use crate::discord::account; use crate::github::repos;",
            1,
            rule("src/mcp")
        ),
        ["crate::discord", "crate::github"]
    );
}

#[test]
fn integrations_stay_below_the_rest_surface() {
    for integration in ["src/discord", "src/email", "src/github", "src/mcp"] {
        assert_eq!(
            violations(
                "use crate::http::{routes::projects, router::app, state::AppState};",
                1,
                rule(integration)
            ),
            [
                "crate::http::router",
                "crate::http::routes",
                "crate::http::state"
            ]
        );
    }
}

#[test]
fn the_core_never_reaches_up_into_integrations_or_handlers() {
    assert_eq!(
        violations(
            "use axum::Json; use crate::http::{routes::oauth, state::AppState}; use crate::mcp::oauth;",
            3,
            rule("src/http/services")
        ),
        [
            "axum",
            "crate::http::routes",
            "crate::http::state",
            "crate::mcp"
        ]
    );
    assert_eq!(
        violations(
            "use crate::http::services::projects::Projects; use crate::github::repos;",
            3,
            rule("src/http/platform")
        ),
        ["crate::github", "crate::http::services"]
    );
    assert_eq!(
        violations("use crate::discord::alerts;", 2, rule("src/http/models.rs")),
        ["crate::discord"]
    );
    assert_eq!(
        violations(
            "use crate::email::client::EmailClient;",
            2,
            rule("src/http/platform")
        ),
        ["crate::email"]
    );
    assert!(violations(
        "use crate::http::{entities::tasks, platform::tokens::hash_token, vocabulary::MemberRole};",
        3,
        rule("src/http/services")
    )
    .is_empty());
}
