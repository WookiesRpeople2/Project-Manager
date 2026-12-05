# Project Manager

Project Manager is a multi-user Kanban app with task specs, mockups, GitHub commit links, and a document library. The pnpm workspace contains a React/Vite frontend, a Rust/Axum backend backed by PostgreSQL, and a package that generates TypeScript types from the backend’s OpenAPI contract.

## Start development

Use Node.js 24 or later and Docker. From the repository root, run:

```sh
pnpm install
cp -n .env.example .env
pnpm db:up
pnpm dev
```

Open http://localhost:5173. For service port conflicts, see [README.md](README.md).

## Verify changes

Run `pnpm check` from the repository root to check formatting, lint, types, and tests. `pnpm install` installs a pre-push hook that runs the same check. Oxlint reports frontend TypeScript diagnostics during linting. After changing the API contract, run `pnpm openapi` and include the updated contract and generated types.

## Backend changes

- The backend is one crate, a modular monolith with the top-level modules
  `http`, `discord`, `email`, `github` and `mcp`; the README's "Top-level modules" says
  what qualifies. `src/http` owns the core: SeaORM entities (`entities`),
  migrations (`migration`), models, vocabulary, services (policy) and platform
  (files, secrets, tokens), plus the REST surface (`routes`, `router`, `state`).
  Each integration holds all its own logic (client, OAuth, storage rules,
  routes or workers it serves itself), uses the `http` core, and never uses
  another integration or the REST surface. The core never imports an
  integration. Core services and entities must not depend on axum.
- Keep startup wiring in `apps/backend/src/main.rs` and route composition in
  `apps/backend/src/app.rs`. Email alert scheduling lives in
  `apps/backend/src/email/alerts.rs` and Discord alert scheduling in
  `apps/backend/src/discord/alerts.rs`; the due-event queries and dedupe
  ledger they share are in `apps/backend/src/http/services/notifications`.
- Every query goes through SeaORM; there is no hand-written repository layer
  or direct sqlx. Query entities from the service or integration that owns the
  rule. When a service needs a fake in tests, declare a `pub trait` next to it
  and implement it for `DatabaseConnection` (see `TaskRepository` and
  `OAuthRepository`). Use row locks (`.lock(..)`) inside a transaction where
  ordering matters.
- Migrations are SeaORM migrations in `apps/backend/src/http/migration`,
  applied at startup by `Migrator` and tracked in `seaql_migrations`. Add one
  as a module next to `mod.rs` and append it to `Migrator::migrations()`; never
  edit one that has shipped. `m001`–`m026` are the former SQL migrations and
  keep their old ids as names; a migration that is plain SQL is one
  `sql_migration!("name", r#"..."#);` call (macro in `migration/mod.rs`). `legacy.rs` moves a database still on the old
  `schema_migrations` ledger onto `seaql_migrations` once and drops the old
  table. When every deployed database has started on this version, delete
  `legacy.rs` and the `legacy::adopt` call. After adding a migration, regenerate
  the entities against a migrated
  database with `sea-orm-cli generate entity -u $DATABASE_URL -o
  apps/backend/src/http/entities --with-serde none --ignore-tables
  seaql_migrations,schema_migrations` (sea-orm-cli needs the `sqlx-postgres`
  feature). Then point vocabulary columns back at their enums in
  `http/vocabulary.rs`, `tasks.spec` at `TaskSpec`, and restore the helpers at
  the end of `entities/mod.rs`.
- Postgres tests are `#[ignore]`d; run them with
  `DATABASE_URL=… cargo test --workspace -- --include-ignored`.
- Return `ApiResult` from HTTP handlers. `?` turns an `AppError` into `ApiError`,
  which maps it to a status code.
- When changing a dependency boundary, update `RULES` in
  `apps/backend/tests/architecture.rs` and add a fixture that violates the rule.
  Run `cargo test --test architecture`. The check reads paths before macro
  expansion.
- Register HTTP handlers in `apps/backend/src/http/router.rs`. Derive OpenAPI
  schemas from handler signatures using the types in `apps/backend/src/http/mod.rs`.
  Route annotations record the method, path, and tag. WebSocket schemas come
  from `ProjectEvent`. Keep the contract exporter separate from the server.

## Frontend changes

- Follow Feature-Sliced Design. The frontend Oxlint plugin checks imports and
  enforces arrow functions, no `switch`, and no comments.
- Run `pnpm dlx shadcn@latest add <name>` from `apps/frontend` for shadcn
  components. Run `pnpm lint:fix` and convert generated function declarations to
  arrows.
