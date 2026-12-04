# Project-manager

Multi-user project manager with Kanban, feature specs, playable mockups, git commit linking, and a document library.

**Stack:** React (Vite, TanStack Router / Query / Form, shadcn on Base UI) + Rust (Axum) + PostgreSQL + WebSockets

## Layout

```
apps/backend               Axum API, SQL migrations, OpenAPI contract (openapi.json)
apps/frontend              React app, organised with Feature-Sliced Design
apps/frontend/oxlint-plugin  Oxlint JS plugins: FSD boundaries and code style
packages/openapi-codegen   Contract → TypeScript types, as a CLI and a Vite plugin
```

One pnpm workspace and one Cargo workspace share the root. `pnpm install` installs npm packages, the crates and the pinned Rust toolchain ([pnpm cargo](https://pnpm.io/cargo)).

## Quick start

Requires Node 24+, pnpm 12.11+ and Docker.

```bash
pnpm install
cp .env.example .env
pnpm db:up
pnpm dev
```

Open http://localhost:5173 — register an account, create a project, drag tasks on the board.

Uploads go to **RustFS** (S3-compatible) on `:9000` (console `:9001`). If a port is taken, set `POSTGRES_PORT`, `RUSTFS_PORT` or `RUSTFS_CONSOLE_PORT` in `.env` and update `DATABASE_URL` / `RUSTFS_ENDPOINT_URL` to match.

## Commands

Run from the root for everything, or with `--filter @project-manager/backend|frontend` for one app.

| Command                        | What it does                                     |
| ------------------------------ | ------------------------------------------------ |
| `pnpm dev`                     | Backend (rebuild and restart on change) and Vite |
| `pnpm lint` / `pnpm lint:fix`  | oxlint (frontend), clippy (backend)                     |
| `pnpm format` / `format:check` | oxfmt (frontend), rustfmt (backend)                     |
| `pnpm test`                    | Frontend lint plugin tests and Rust tests       |
| `pnpm check`                   | All of the above                                 |
| `pnpm build`                   | Production builds                                |
| `pnpm openapi`                 | Regenerate the contract and the frontend types   |
| `pnpm add crate:<name>`        | Add a crate, from `apps/backend`                 |

## API contract

The contract is derived from the handler signatures: `Json`, `Query`, `Form`, `Binary` and `Redirect` from `apps/backend/src/http/mod.rs` describe themselves, and annotations only carry the method, path and tag. Handlers are registered once in `apps/backend/src/http/router.rs`. WebSocket messages are the `ProjectEvent` enum, also part of the contract. During `pnpm dev`, every successful backend build rewrites `apps/backend/openapi.json`; Vite picks the change up, regenerates `src/shared/api/generated/schema.d.ts` and type errors show immediately. `$api` in `src/shared/api` exposes typed TanStack Query hooks on top of it.

The contract is never public: the server has no route for it (covered by a test), the exporter is a separate binary left out of the production image, and the frontend only imports types, which are erased at build time. CI fails when the committed contract or types are stale.

## Backend architecture

HTTP handlers live in `apps/backend/src/http`. Discord commands and notification delivery live in
`apps/backend/src/discord`. Shared task and notification services call repositories for
PostgreSQL queries. The `platform` directory holds migrations and clients for
external systems. The server wires the repository and delivery dependencies in
`main.rs`.

`cargo test --test architecture` checks dependency direction in Rust source before
macro expansion. Add restrictions to `RULES` in `apps/backend/tests/architecture.rs` and add a fixture that violates
the new rule. Use explicit module imports in each checked layer. For new shared
features, put policy in services and SQL in repositories.

## Frontend architecture

`apps/frontend/src` follows [Feature-Sliced Design](https://fsd.how): `app → pages → features → entities → shared`. `apps/frontend/oxlint-plugin` enforces it, along with arrow functions only, no `switch` and no comments. Add shadcn components with `pnpm dlx shadcn@latest add <name>` from `apps/frontend`, then run `pnpm lint:fix` and turn its function declarations into arrow functions.

## Features

- **Kanban** — drag tasks between columns; live sync via WebSockets
- **Specs** — goal, acceptance criteria checklist, Markdown details per task
- **Mockups** — HTML previews, Figma/iframe embeds, image/PDF uploads
- **Git** — connect GitHub via OAuth; link repos/local paths; sync commits; auto-link `TASK-123` / `#123`
- **Documents** — store PDFs, Markdown, READMEs; pin and preview in-app
- **Multi-user** — invite members by email; shared realtime board

### Discord task commands

To enable slash commands, configure `DISCORD_BOT_TOKEN`, `DISCORD_CLIENT_ID`,
and `DISCORD_INTERACTIONS_PUBLIC_KEY` with the values from the Discord application.
In the Discord Developer Portal, set the Interactions Endpoint URL to
`https://<your-app-host>/api/discord/interactions`.
On startup, the backend replaces the application’s global commands with `/task` and `/help`.
Install the bot in your server using its Project Manager integration invite.

In Project Manager, connect your Discord account and join the project you want
to update. Type `/task` in Discord and select an action. Choose a project by name
first, then use Discord's suggestions to select a column or find a task by title
or number.

- `/help` lists the task commands in a private reply. It does not change the board.
- `/task create` adds a task to the end of the selected column in the active sprint. Enter a title and an optional description.
- `/task edit` updates the selected task's title, description, or both.
- `/task move` moves the selected task to the end of the destination column.
