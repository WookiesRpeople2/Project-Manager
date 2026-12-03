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

The contract is derived from the handler signatures: `Json`, `Query`, `Form`, `Binary` and `Redirect` from `apps/backend/src/http.rs` describe themselves, and annotations only carry the method, path and tag. Handlers are registered once in `apps/backend/src/router.rs`. WebSocket messages are the `ProjectEvent` enum, also part of the contract. During `pnpm dev`, every successful backend build rewrites `apps/backend/openapi.json`; Vite picks the change up, regenerates `src/shared/api/generated/schema.d.ts` and type errors show immediately. `$api` in `src/shared/api` exposes typed TanStack Query hooks on top of it.

The contract is never public: the server has no route for it (covered by a test), the exporter is a separate binary left out of the production image, and the frontend only imports types, which are erased at build time. CI fails when the committed contract or types are stale.

## Frontend architecture

`apps/frontend/src` follows [Feature-Sliced Design](https://fsd.how): `app → pages → features → entities → shared`. `apps/frontend/oxlint-plugin` enforces it, along with arrow functions only, no `switch` and no comments. Add shadcn components with `pnpm dlx shadcn@latest add <name>` from `apps/frontend`, then run `pnpm lint:fix` and turn its function declarations into arrow functions.

## Features

- **Kanban** — drag tasks between columns; live sync via WebSockets
- **Specs** — goal, acceptance criteria checklist, Markdown details per task
- **Mockups** — HTML previews, Figma/iframe embeds, image/PDF uploads
- **Git** — connect GitHub via OAuth; link repos/local paths; sync commits; auto-link `TASK-123` / `#123`
- **Documents** — store PDFs, Markdown, READMEs; pin and preview in-app
- **Multi-user** — invite members by email; shared realtime board

## Create tasks from an MCP client

Run `pnpm install` in the repository and have a running Project Manager instance.
Use a login token from the `token` field returned by `POST /api/auth/login`
with your account email and password. Store it in your MCP client's secret or
environment configuration and refresh it by signing in again when it expires.

Configure a local stdio server in your MCP client using this example.

```json
{
  "mcpServers": {
    "project-manager": {
      "command": "node",
      "args": ["/absolute/path/to/Project-Manager/packages/mcp/server.ts"],
      "env": {
        "PROJECT_MANAGER_URL": "http://localhost:8080",
        "PROJECT_MANAGER_TOKEN": "<login token>"
      }
    }
  }
}
```

Set `PROJECT_MANAGER_URL` to the origin that serves the API. Use the HTTPS
origin for a deployed instance.

Call `list_task_destinations` to get your project IDs, then call it with
`project_id` to get that board's column IDs. Call `create_task` with
`project_id`, `column_id`, and `title`. You can also pass `description` and
`priority` (`low`, `medium`, `high`, or `urgent`). The result includes the ID
and number of the created task.
