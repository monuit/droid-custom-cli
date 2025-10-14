# Droid Custom CLI Guard

Droid Guard is a local-first wrapper that places third-party CLIs inside a controlled envelope. Every run is catalogued in Postgres, evaluated against policy, optionally routed through a sandbox, and surfaced in a desktop UI so operators can grant or reject high-risk steps before they land.

## Project goals

- **Constrain blast radius** – force automation through a guard that records plans, diffs, approvals, and exit status for every invocation.
- **Keep data on the operator’s machine** – run Postgres and the sandbox worker locally via Docker Desktop; no cloud control plane required.
- **Make runs observable** – stream terminal output, approvals, and change budgets to a Tauri shell for the person on-call.

## Core capabilities

- **Guarded execution** – `app-cli` proxies the real CLI, captures stdout/stderr, and writes run metadata, rich events, unified diffs, and file-change manifests.
- **Policy enforcement** – YAML policies (see `docs/policies.sample.yml`) gate commands via deny rules, approval prompts, and change budgets.
- **Approvals workflow** – operators see prompts in the terminal (and soon the UI) before a risky command can continue; decisions are stored with auditor-friendly context.
- **Sandbox delegation** – the sandbox worker container performs isolated probes or destructive actions when a policy demands it.
- **Desktop telemetry** – the Tauri UI aggregates live logs, planned steps, diffs, and approval state so runs stay transparent.

## Architecture map

| Component | Role |
| --- | --- |
| `app-cli` | Rust CLI wrapper that loads config, enforces policy, prompts for approvals, and shells out to the trusted external command. |
| `app-core` | Shared library with config loading, Postgres client, diff engine, file guard, policy evaluator, and run recorder. |
| `app-db-cli` | Rust utility that runs migrations and resets the Postgres schema used by the guard. |
| `app-sandbox` / `app-sandbox-worker` | Library + worker binary that execute sandboxed steps over the network. |
| `app-ui` | Tauri + React desktop shell that visualises runs, approvals, and diffs. |
| `infra/docker` | Docker Compose definitions for Postgres and the sandbox worker. |
| `migrations/sql` | Declarative schema plus seed fixtures for the run/approval ledger. |

## Quick start

### Prerequisites

- Windows 10/11 with WSL2 (for Docker Desktop integration)
- Docker Desktop with the WSL2 backend enabled
- Rust stable toolchain (install via `rustup`)
- Node.js 20.x and npm (for the UI build)
- `just` (optional, but the recipes mirror the Makefile)

### Clone and install

```powershell
git clone https://github.com/monuit/droid-custom-cli.git
cd droid-custom-cli
rustup default stable
```

Install UI dependencies once:

```powershell
cd app-ui
npm install
cd ..
```

### Bring up infrastructure

Start Postgres and the sandbox worker (choose `just` or `make`):

```powershell
just dev:up
# or
make dev:up
```

Wait for the Postgres health check, then apply the schema:

```powershell
just db:migrate
# equivalent: cargo run --package app-db-cli -- migrate
```

Build the guard binary once so the Tauri shell can invoke it without spawning `cargo` on every run:

```powershell
cargo build --package app-cli
```

### Configure the guard

Create `%USERPROFILE%\.droid-guard\config.yml` (or set `APP_CONFIG`) to point at the Droid CLI binary and your policy file. Example:

```yaml
database:
  host: 127.0.0.1
  port: 5433
  user: guardian
  password: guardian
  name: guardian

workspace:
  root: C:\\workspaces\\their-cli
  artifacts_dir: C:\\workspaces\\their-cli\\artifacts

external_cli:
  # omit to auto-detect %USERPROFILE%\bin\droid.exe or any PATH entry
  command: C:\\Users\\you\\bin\\droid.exe
  default_args: []
  default_mode: assist

policies:
  default_path: C:\\path\\to\\policies.yml
  approvals_required: true

sandbox:
  service_url: http://127.0.0.1:8080
  network_allowed: false
```

Environment overrides follow the `APP__DATABASE__HOST` schema.

### Install the Factory Droid CLI

```powershell
irm https://app.factory.ai/cli/windows | iex
```

The installer places `droid.exe` in `%USERPROFILE%\bin` and ripgrep in `%USERPROFILE%\.factory\bin`. Ensure `%USERPROFILE%\bin` is on your `PATH` (the script prints the PowerShell to append it). Override the binary location with `APP__EXTERNAL_CLI__COMMAND` or the config snippet above if you install elsewhere.

You can also point the guard at an alternate binary by setting the environment variable `DROID_CLI_PATH` before running `app-cli`.

### Execute a guarded run

```powershell
cargo run --package app-cli -- exec --agent-mode assist -- project deploy
```

The wrapper will:

1. Load configuration and policies.
2. Prompt for any required approvals.
3. Stream the external CLI output.
4. Persist run metadata, diffs, approvals, and artifacts under the configured workspace.

Add `--json` to emit a machine-readable summary or `--raw` to silence guard logs. Use `--command` to override the detected binary for an individual run.

### Launch the desktop UI (optional)

```powershell
cd app-ui
npm run tauri:dev
```

The UI pulls run history from Postgres and shows terminal panes, step cards, diff drawers, and approval prompts.

#### Kick off guarded runs from the desktop shell

- The **Launch Droid Run** panel (top-right) now mirrors the terminal UX: start a guard session, watch stdout/stderr stream in real time, and respond to prompts without leaving the desktop.
- Provide the Droid arguments (for example `project deploy --env staging`) and choose an agent mode; the guard auto-detects `droid.exe` just like the terminal CLI.
- While a session is active you can send manual input (for example `yes`, `continue`, or additional sub-commands) or terminate the run from the UI. A live log keeps system messages, stdout, and stderr color-coded.
- Desktop-triggered runs still default to auto-approving guard prompts with the operator/name you supply, but you can override decisions mid-stream via the input box.
- When the guard finishes the session card summarizes the run (status, exit code, captured bytes) and the history list refreshes automatically, focusing the newest entry for deeper inspection.

## Policies and approvals

- Author policies in YAML; use `docs/policies.sample.yml` as a starting point.
- Matchers can target specific commands, substrings, regexes, or agent modes.
- Controls include hard denies, approval gates (with custom prompts/severity), and change budgets (max files/lines, allowed/denied roots).
- Approval decisions are recorded with operator name and optional note for audit trails.

## Sandbox workflow

Policies can direct risky steps to the sandbox worker. The worker container is built from `infra/docker/sandbox-worker.Dockerfile` and connects to the same Postgres instance to report results. Flip `sandbox.network_allowed` in config if the sandbox must reach internal services.

## Development workflow

- `just` / `make` mirror the same lifecycle commands (`dev:up`, `dev:down`, `db:migrate`, `db:reset`, `logs:tail`).
- Format Rust code with `cargo fmt` and check the workspace with `cargo check --workspace`.
- Run the migration CLI locally: `cargo run --package app-db-cli -- reset --seed` to rebuild the schema with fixtures.
- UI development uses `npm run dev` (Vite) and `npm run tauri:dev` for the desktop shell; build artifacts land in `app-ui/dist`.

## Non-interactive approvals

The guard still prompts for approvals at the CLI, but you can opt into automated decisions by setting environment variables before launching `app-cli`:

```powershell
$env:DROID_GUARD_APPROVAL_MODE = "auto-approve" # or "auto-reject"
$env:DROID_GUARD_APPROVAL_OPERATOR = "desktop-ui" # optional override for the operator name
$env:DROID_GUARD_APPROVAL_NOTE = "Auto decision via desktop shell" # optional audit note
```

The desktop shell sets these values for you (auto-approve by default). Clear or change them to return to manual prompts.

## Repository layout

```text
.
├── app-cli/              # Guard wrapper binary
├── app-core/             # Shared Rust library (config, policies, diffing, run logs)
├── app-db-cli/           # Database migration helper
├── app-sandbox*/         # Sandbox library + worker binary
├── app-ui/               # React + Tauri desktop shell
├── docs/                 # Reference material (sample policies, ADRs)
├── infra/docker/         # Local Docker stack for Postgres + sandbox worker
├── migrations/sql/       # Schema migrations and development seeds
├── justfile / Makefile   # Developer convenience commands
└── README.md
```

---

The guard is still evolving, but the core contract is in place: wrap your automation in `app-cli`, capture everything, and keep the blast radius small. Open issues and pull requests are welcome.
