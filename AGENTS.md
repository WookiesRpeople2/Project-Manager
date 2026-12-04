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

- The backend is a modular monolith of two crates. `apps/backend/common` holds
  the shared domain: models, services (policy), repositories (SQL), and platform
  (migrations and external clients). `apps/backend` holds the entry points,
  `src/http` (REST, OAuth, and MCP under `http/mcp`) and `src/discord`, which use
  `common` and never each other. `common` must not depend on axum.
- Keep startup wiring in `apps/backend/src/main.rs`. Put notification scheduling
  in `apps/backend/common/src/services/notifications/worker.rs`.
- Declare an entry point's repository with `common::repository!` in its
  `repositories` folder: one SQL statement per trait method, no hand-written
  struct or binds. Postgres tests are `#[ignore]`d; run them with
  `DATABASE_URL=… cargo test --workspace -- --ignored`.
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
