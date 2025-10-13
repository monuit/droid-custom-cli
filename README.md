# Droid Custom CLI Guard – MVP Blueprint

This repository assembles a guarded execution environment for third-party CLIs on Windows. It wraps an external command with guardrails, capturing execution plans, policy approvals, diffs, and run metadata while keeping all data local.

## Project Goals

1. **Scope guard** for sensitive automation: run commands through a wrapper that records steps, diffs, and approvals before changes land.
2. **Local-first operations**: Docker Desktop hosts Postgres and a sandbox worker so risky actions run in isolation without cloud dependencies.
3. **Observable runs**: a Rust/Tauri desktop shell streams live logs, visualises steps, and prompts for approvals when a policy gate triggers.

## High-Level Components

- **app-cli** – Rust wrapper CLI that shells out to the target tool while persisting telemetry.
- **app-core** – shared orchestration logic (policies, diffing, Postgres client, plan capture).
- **app-ui** – Windows desktop UI (Tauri + web front-end) with terminals, step graph, and approval modals.
- **app-sandbox** – library for delegating high-risk steps into containerised sandbox workers.
- **infra/docker** – docker-compose, Dockerfiles, and helpers for Postgres + sandbox runtime.
- **migrations/sql** – schema migrations and seed fixtures.

## Roadmap (MVP)

The MVP checklist mirrors the acceptance criteria:

1. Dockerised Postgres + sandbox worker with make/just targets for lifecycle management.
2. Rust workspace bootstrap with lint/test tooling and a working passthrough CLI.
3. Session recording, artifacts storage, and diff capture for file system changes.
4. Policy gating with approval prompts and budget monitoring.
5. Windows desktop UI for live runs, diffs, and scope controls.
6. Installer and first-run wizard to configure the wrapper around an external CLI.

## Local Development (Preview)

> Full instructions will be completed as components land. For now, ensure the following prerequisites are installed:
>
> - Windows 10/11 with WSL2
> - Docker Desktop (WSL2 backend enabled)
> - Git
> - Node.js 20.x (for the Tauri UI build chain)
> - Rust stable toolchain (`rustup default stable`)

Upcoming docs will cover:

- `docker-compose` workflows for Postgres and sandbox worker.
- Database migrations and seed data commands.
- Cargo workspace layout and lint/test scripts.
- UI build process and live reload.
- Packaging/installer instructions.

## Repository Layout

```
.
├── docs/                 # Design notes, decision records, architecture docs
├── infra/
│   └── docker/           # Compose files, Dockerfiles, helper scripts
├── migrations/
│   └── sql/              # Database migrations and seeds
├── README.md
└── .gitignore
```

## Next Steps

- Scaffold Docker + ops tooling.
- Add SQL migrations and seed fixture.
- Bootstrap the Rust workspace and Tauri UI shell.
- Implement policy engine, sandbox integration, and installer flow.

Contributions are welcome once the core architecture is committed. Until then, expect rapid iteration on structure and interfaces.
