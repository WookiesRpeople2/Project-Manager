# Project-manager

Multi-user project manager with Kanban, feature specs, playable mockups, git commit linking, and a document library.

**Stack:** React (Vite, TanStack Router / Query / Form, shadcn on Base UI) + Rust (Axum) + PostgreSQL + WebSockets

## Layout

```
apps/backend               Axum API, SeaORM migrations, OpenAPI contract (openapi.json)
apps/frontend              React app, organised with Feature-Sliced Design
apps/frontend/oxlint-plugin  Oxlint JS plugins: FSD boundaries and code style
packages/openapi-codegen   Contract → TypeScript types, as a CLI and a Vite plugin
```

One pnpm workspace and one Cargo workspace share the root. `pnpm install` installs npm packages, the crates and the pinned Rust toolchain ([pnpm cargo](https://pnpm.io/cargo)).

## Top-level modules

The backend (`apps/backend/src`) is a modular monolith. Its top-level modules are:

```
http      Core domain (entities, migrations, models, services, platform) and the REST API
discord   Discord account linking, alert destinations and delivery, slash commands
email     Resend client, templates, account verification, emailed reminders and alerts
github    GitHub account linking, project repositories, commit sync
mcp       Model Context Protocol endpoint and the OAuth server its clients use
```

`app.rs` composes them into one server and `main.rs` wires startup.

A module is top-level when it is an integration with an outside system or protocol and owns all of that integration's logic: its API client, its OAuth flow, the rules for what it stores, and any routes or workers it serves itself. An integration builds on the `http` core (entities, services, models, errors) and never on another integration or on the REST surface (`http::routes`, `http::router`, `http::state`). The core never imports an integration. The REST handlers for an integration stay thin: they check access and call the integration.

Code that only reshapes the core, such as a new resource, a new service, or a table, belongs in `http`. A helper that two integrations need belongs in the `http` core, not in either integration. `apps/backend/tests/architecture.rs` enforces these rules and the list of top-level modules.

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
| `pnpm test`                    | Git hook, frontend lint plugin, and Rust tests |
| `pnpm check`                   | All of the above                                 |
| `pnpm build`                   | Production builds                                |
| `pnpm openapi`                 | Regenerate the contract and the frontend types   |
| `pnpm add crate:<name>`        | Add a crate, from `apps/backend`                 |

`pnpm install` installs a `pre-push` hook that runs `pnpm check`. The push stops when format, lint, types, or tests fail. `git push --no-verify` skips the hook. Deleting a remote branch does not run the check.

## API contract

The backend’s [OpenAPI contract](apps/backend/openapi.json) describes the HTTP API
and WebSocket events. Run `pnpm openapi` to regenerate the contract and frontend
types.

## MCP

The backend serves a Streamable HTTP MCP endpoint at `{FRONTEND_ORIGIN}/api/mcp` (for example `https://pm.example.com/api/mcp`, or `http://localhost:5173/api/mcp` in development). Tools reuse the REST API's project membership checks.

| Tool | Purpose |
| --- | --- |
| `list_projects` / `create_project` | Projects you belong to / create one you own |
| `list_columns` / `create_column` | Board columns |
| `list_sprints` / `create_sprint` / `create_sprint_objective` | Sprints and objectives |
| `list_features` / `create_feature` | Feature labels |
| `create_task` | Create a task (`column_id` optional → first column; optional `sprint_id` / `feature_ids` / `story_points`) |

### Connecting an agent

MCP clients sign in with OAuth, as the [MCP authorization spec](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization) describes, so you only give them the URL:

- **Claude** (claude.ai or Claude Desktop): Settings → Connectors → Add custom connector → paste the MCP URL.
- **ChatGPT**: Settings → Connectors → Create (developer mode) → paste the MCP URL and choose OAuth.
- **Cursor**: add the server to `~/.cursor/mcp.json`, then click *Connect* in Cursor's MCP settings:

  ```json
  { "mcpServers": { "project-manager": { "url": "https://pm.example.com/api/mcp" } } }
  ```

- **Claude Code**: `claude mcp add --transport http project-manager https://pm.example.com/api/mcp`, then run `/mcp` to sign in.

The client opens a Project Manager page that asks you to sign in and approve access. Access tokens last one hour and refresh automatically for 30 days.

To see or revoke the apps you connected, open the account menu, choose **Account**, and find **Connected apps**. Revoking an app ends its access at once.

The OAuth endpoints that clients discover automatically:

| Endpoint | Purpose |
| --- | --- |
| `/.well-known/oauth-protected-resource/api/mcp` | Protected resource metadata (RFC 9728); also linked from the `WWW-Authenticate` header of a 401 from `/api/mcp` |
| `/.well-known/oauth-authorization-server` | Authorization server metadata (RFC 8414) |
| `/api/oauth/register` | Dynamic client registration (RFC 7591) |
| `/oauth/authorize` | Consent page (authorization code with S256 PKCE) |
| `/api/oauth/token` | Token endpoint (authorization code and rotating refresh tokens) |
| `/api/oauth/revoke` | Token revocation (RFC 7009); revoking either token ends the whole authorization |

`FRONTEND_ORIGIN` is the OAuth issuer and the base of the MCP resource URL, so it must be the public HTTPS origin users reach. The frontend's nginx proxies `/.well-known/oauth-*` and `/api/` to the backend.

## Features

- **Sign-in** — password or one-time emailed link (valid 15 minutes; needs `RESEND_API_KEY`); set or change your password on the account page
- **Kanban** — drag tasks between columns; choose which column means done; live sync via WebSockets
- **Story points** — estimate a task from 0 to 100
- **Specs** — goal, acceptance criteria checklist, Markdown details per task
- **Comments** — discuss a task in Markdown; authors can edit, authors and project owners can delete
- **Ticket fields** — choose which optional fields (requirements, mockups, commits…) a ticket shows
- **Mockups** — HTML previews, Figma/iframe embeds, image/PDF uploads
- **Git** — connect GitHub via OAuth; link repos/local paths; sync commits; auto-link commits that mention `TASK-123`
- **Documents** — write Markdown pages in a block editor (type `/`); ` ```mermaid ` blocks show as diagrams; store PDFs and files; pin and preview in-app
- **Watching** — watch a task to hear about its changes by email or Discord direct message; assignees watch automatically
- **Stats** — see tasks done per week, progress by sprint and feature, open work per person, and the sprint Gantt chart; export any graph as a PNG
- **Multi-user** — invite members by email as owners, members, or read-only viewers; shared realtime board
- **MCP** — create projects, sprints, features, and tasks from agent clients through the Rust API

### Discord task commands

To enable slash commands, configure `DISCORD_BOT_TOKEN`, `DISCORD_CLIENT_ID`,
and `INTERACTIONS_ENCRYPTION_KEY` with the values from the Discord application.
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
