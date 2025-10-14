use std::collections::{BTreeMap, HashMap};
use std::env;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use app_core::{create_pool, AppConfig};
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{Mutex, RwLock};
use tokio::process::Command;
use tokio_postgres::Row;
use tauri::{AppHandle, Manager};
use which::which;

static GUARD_BINARY: OnceCell<PathBuf> = OnceCell::new();
static SESSION_REGISTRY: OnceCell<SessionRegistry> = OnceCell::new();

fn session_registry() -> &'static SessionRegistry {
    SESSION_REGISTRY.get_or_init(SessionRegistry::default)
}

#[derive(Default)]
struct SessionRegistry {
    sessions: RwLock<HashMap<uuid::Uuid, Arc<SessionData>>>,
}

impl SessionRegistry {
    async fn insert(&self, id: uuid::Uuid, session: Arc<SessionData>) {
        let mut guard = self.sessions.write().await;
        guard.insert(id, session);
    }

    async fn get(&self, id: &uuid::Uuid) -> Option<Arc<SessionData>> {
        let guard = self.sessions.read().await;
        guard.get(id).cloned()
    }

    async fn remove(&self, id: &uuid::Uuid) -> Option<Arc<SessionData>> {
        let mut guard = self.sessions.write().await;
        guard.remove(id)
    }
}

struct SessionData {
    stdin: Mutex<tokio::process::ChildStdin>,
    child: Arc<Mutex<Option<tokio::process::Child>>>,
    stdout_tail: Arc<Mutex<String>>,
}

#[tauri::command]
async fn list_runs() -> Result<Vec<RunSummary>, String> {
    let cfg = AppConfig::load_default().map_err(|e| e.to_string())?;
    let pool = create_pool(&cfg.database)
        .await
        .map_err(|e| e.to_string())?;
    let client = pool.get().await.map_err(|e| e.to_string())?;
    let rows = client
        .query(
            "SELECT id, created_at, status, target_cli_cmdline
             FROM runs
             ORDER BY created_at DESC
             LIMIT 50",
            &[],
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(RunSummary::from).collect())
}

#[tauri::command]
async fn run_details(run_id: String) -> Result<RunDetails, String> {
    let run_id = uuid::Uuid::parse_str(&run_id).map_err(|e| e.to_string())?;
    let cfg = AppConfig::load_default().map_err(|e| e.to_string())?;
    let pool = create_pool(&cfg.database)
        .await
        .map_err(|e| e.to_string())?;
    let client = pool.get().await.map_err(|e| e.to_string())?;

    let run_row = client
        .query_one(
            "SELECT id, created_at, status, target_cli_cmdline
             FROM runs
             WHERE id = $1",
            &[&run_id],
        )
        .await
        .map_err(|e| e.to_string())?;
    let summary = RunSummary::from(run_row);

    let steps_rows = client
        .query(
            "SELECT id, idx, name, status, started_at, finished_at, stdout_ref, stderr_ref
             FROM steps
             WHERE run_id = $1
             ORDER BY idx",
            &[&run_id],
        )
        .await
        .map_err(|e| e.to_string())?;
    let steps = steps_rows.into_iter().map(StepView::from).collect();

    let approvals_rows = client
        .query(
            "SELECT id, gate, decision, decided_by, decided_at, reason, metadata, step_id
             FROM approvals
             WHERE run_id = $1
             ORDER BY decided_at NULLS LAST, id",
            &[&run_id],
        )
        .await
        .map_err(|e| e.to_string())?;
    let approvals = approvals_rows.into_iter().map(ApprovalView::from).collect();

    let artifacts_rows = client
        .query(
            "SELECT step_id, kind, path_or_blob, meta_json
             FROM artifacts
             WHERE run_id = $1
             ORDER BY created_at",
            &[&run_id],
        )
        .await
        .map_err(|e| e.to_string())?;

    let mut diff_map: BTreeMap<String, DiffAccumulator> = BTreeMap::new();
    let mut file_changes = Vec::new();

    for row in artifacts_rows {
        let kind: String = row.get("kind");
        let path: String = row.get("path_or_blob");
        let meta: Value = row.get("meta_json");
        let step_id = row.get::<_, Option<uuid::Uuid>>("step_id");

        match kind.as_str() {
            "diff_summary" => {
                let summary = DiffSummaryView {
                    additions: meta
                        .get("additions")
                        .and_then(Value::as_u64)
                        .unwrap_or_default() as usize,
                    deletions: meta
                        .get("deletions")
                        .and_then(Value::as_u64)
                        .unwrap_or_default() as usize,
                    lines_changed: meta
                        .get("lines_changed")
                        .and_then(Value::as_u64)
                        .unwrap_or_default() as usize,
                };
                let entry = diff_map.entry(path).or_default();
                entry.summary = Some(summary);
                if entry.step_id.is_none() {
                    entry.step_id = step_id;
                }
            }
            "diff_patch" => {
                let patch = meta
                    .get("patch")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let entry = diff_map.entry(path).or_default();
                entry.patch = Some(patch);
                if entry.step_id.is_none() {
                    entry.step_id = step_id;
                }
            }
            "file_change" => {
                let kind_str = meta
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string();
                let hash_before = meta
                    .get("before")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string());
                let hash_after = meta
                    .get("after")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string());
                file_changes.push(FileChangeView {
                    path,
                    kind: kind_str,
                    hash_before,
                    hash_after,
                    source: "workspace".to_string(),
                    step_id,
                });
            }
            "sandbox_changed_files" => {
                if let Some(files) = meta.get("files").and_then(Value::as_array) {
                    for file in files {
                        if let Some(obj) = file.as_object() {
                            if let Some(path) = obj.get("path").and_then(Value::as_str) {
                                let kind = obj
                                    .get("kind")
                                    .and_then(Value::as_str)
                                    .unwrap_or("sandbox")
                                    .to_string();
                                let hash_before = obj
                                    .get("hash_before")
                                    .and_then(Value::as_str)
                                    .map(|s| s.to_string());
                                let hash_after = obj
                                    .get("hash_after")
                                    .and_then(Value::as_str)
                                    .map(|s| s.to_string());
                                file_changes.push(FileChangeView {
                                    path: path.to_string(),
                                    kind,
                                    hash_before,
                                    hash_after,
                                    source: "sandbox".to_string(),
                                    step_id,
                                });
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let diffs = diff_map
        .into_iter()
        .map(|(path, acc)| DiffView {
            path,
            summary: acc.summary,
            patch: acc.patch,
            step_id: acc.step_id,
        })
        .collect();

    let events_rows = client
        .query(
            "SELECT id, step_id, level, ts, message_json
             FROM events
             WHERE run_id = $1
             ORDER BY ts",
            &[&run_id],
        )
        .await
        .map_err(|e| e.to_string())?;
    let events = events_rows.into_iter().map(EventView::from).collect();

    Ok(RunDetails {
        summary,
        steps,
        approvals,
        diffs,
        file_changes,
        events,
    })
}

#[tauri::command]
async fn read_log_slice(path: String, offset: Option<u64>) -> Result<LogChunk, String> {
    let path = PathBuf::from(path);
    let metadata = tokio::fs::metadata(&path)
        .await
        .map_err(|e| format!("failed to read log metadata: {e}"))?;
    let file_size = metadata.len();
    let mut file = File::open(&path)
        .await
        .map_err(|e| format!("failed to open log file: {e}"))?;
    let start = offset.unwrap_or(0).min(file_size);
    file.seek(SeekFrom::Start(start))
        .await
        .map_err(|e| format!("failed to seek log file: {e}"))?;
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer)
        .await
        .map_err(|e| format!("failed to read log file: {e}"))?;
    let next_offset = start + buffer.len() as u64;
    let content = String::from_utf8_lossy(&buffer).to_string();
    Ok(LogChunk {
        content,
        next_offset,
        file_size,
    })
}

#[tauri::command]
async fn start_guard_session(
    payload: GuardSessionRequest,
    app: AppHandle,
) -> Result<GuardSessionStart, String> {
    let guard_path = locate_guard_binary()?;
    let external_args = parse_guard_args(&payload.command_line)?;
    let agent_mode = payload
        .agent_mode
        .as_ref()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string());
    let auto_approve = payload.auto_approve.unwrap_or(false);

    let mut command = Command::new(&guard_path);
    command.arg("exec");
    command.arg("--json");
    if let Some(mode) = agent_mode.as_ref() {
        command.arg("--agent-mode").arg(mode);
    }
    if !external_args.is_empty() {
        command.args(&external_args);
    }

    command.stdin(std::process::Stdio::piped());
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());

    if auto_approve {
        let operator = payload
            .operator
            .as_ref()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(|value| value.to_string())
            .unwrap_or_else(|| "desktop-ui".to_string());
        let note = payload
            .approval_note
            .as_ref()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(|value| value.to_string())
            .unwrap_or_else(|| "Auto-approved from Desktop UI".to_string());
        command.env("DROID_GUARD_APPROVAL_MODE", "auto-approve");
        command.env("DROID_GUARD_APPROVAL_OPERATOR", operator);
        command.env("DROID_GUARD_APPROVAL_NOTE", note);
    }

    let mut child = command
        .spawn()
        .map_err(|e| format!("failed to launch guard wrapper: {e}"))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "guard process missing stdin pipe".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "guard process missing stdout pipe".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "guard process missing stderr pipe".to_string())?;

    let child_ref = Arc::new(Mutex::new(Some(child)));
    let stdout_tail = Arc::new(Mutex::new(String::new()));
    let session = Arc::new(SessionData {
        stdin: Mutex::new(stdin),
        child: child_ref.clone(),
        stdout_tail: stdout_tail.clone(),
    });

    let session_id = uuid::Uuid::new_v4();
    session_registry().insert(session_id, session.clone()).await;

    spawn_stream_reader(
        stdout,
        StreamKind::Stdout,
        session_id,
        app.clone(),
        Some(stdout_tail.clone()),
    );
    spawn_stream_reader(
        stderr,
        StreamKind::Stderr,
        session_id,
        app.clone(),
        None,
    );

    spawn_waiter(child_ref, stdout_tail, session_id, app);

    Ok(GuardSessionStart {
        session_id,
    })
}

#[tauri::command]
async fn send_guard_input(session_id: String, line: String) -> Result<(), String> {
    let session_id = uuid::Uuid::parse_str(&session_id)
        .map_err(|e| format!("invalid session id: {e}"))?;
    if let Some(session) = session_registry().get(&session_id).await {
        let mut stdin = session.stdin.lock().await;
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| format!("failed to write to guard stdin: {e}"))?;
        stdin
            .write_all(b"\n")
            .await
            .map_err(|e| format!("failed to write newline to guard stdin: {e}"))?;
        stdin
            .flush()
            .await
            .map_err(|e| format!("failed to flush guard stdin: {e}"))?;
        Ok(())
    } else {
        Err("session not found".to_string())
    }
}

#[tauri::command]
async fn terminate_guard_session(session_id: String) -> Result<(), String> {
    let session_id = uuid::Uuid::parse_str(&session_id)
        .map_err(|e| format!("invalid session id: {e}"))?;
    if let Some(session) = session_registry().get(&session_id).await {
        let mut child_guard = session.child.lock().await;
        if let Some(child) = child_guard.as_mut() {
            child
                .kill()
                .await
                .map_err(|e| format!("failed to kill guard session: {e}"))?;
        }
        Ok(())
    } else {
        Err("session not found".to_string())
    }
}

#[derive(Debug, Deserialize)]
struct GuardSessionRequest {
    command_line: String,
    agent_mode: Option<String>,
    auto_approve: Option<bool>,
    operator: Option<String>,
    approval_note: Option<String>,
}

#[derive(Debug, Serialize)]
struct GuardSessionStart {
    session_id: uuid::Uuid,
}

#[derive(Debug, Serialize, Clone)]
struct GuardSessionEvent {
    session_id: uuid::Uuid,
    event: GuardSessionEventPayload,
}

#[derive(Debug, Serialize, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
enum GuardSessionEventPayload {
    Stdout { chunk: String },
    Stderr { chunk: String },
    Completed {
        success: bool,
        exit_code: Option<i32>,
        summary: Option<GuardExecSummary>,
    },
    Error { message: String },
}

#[derive(Clone, Copy)]
enum StreamKind {
    Stdout,
    Stderr,
}

fn spawn_stream_reader<R>(
    mut reader: R,
    kind: StreamKind,
    session_id: uuid::Uuid,
    app: AppHandle,
    stdout_tail: Option<Arc<Mutex<String>>>,
)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tauri::async_runtime::spawn(async move {
        let mut buffer = vec![0u8; 4096];
        loop {
            match reader.read(&mut buffer).await {
                Ok(0) => break,
                Ok(n) => {
                    let chunk = String::from_utf8_lossy(&buffer[..n]).to_string();
                    if let Some(tail) = stdout_tail.as_ref() {
                        let mut guard = tail.lock().await;
                        guard.push_str(&chunk);
                        const MAX_TAIL: usize = 65_536;
                        if guard.len() > MAX_TAIL {
                            let excess = guard.len() - MAX_TAIL;
                            guard.drain(..excess);
                        }
                    }
                    let event = match kind {
                        StreamKind::Stdout => GuardSessionEventPayload::Stdout { chunk },
                        StreamKind::Stderr => GuardSessionEventPayload::Stderr { chunk },
                    };
                    emit_session_event(&app, session_id, event);
                }
                Err(err) => {
                    emit_session_event(
                        &app,
                        session_id,
                        GuardSessionEventPayload::Error {
                            message: format!("failed to read {}: {err}", stream_label(kind)),
                        },
                    );
                    break;
                }
            }
        }
    });
}

fn spawn_waiter(
    child_ref: Arc<Mutex<Option<tokio::process::Child>>>,
    stdout_tail: Arc<Mutex<String>>,
    session_id: uuid::Uuid,
    app: AppHandle,
) {
    tauri::async_runtime::spawn(async move {
        let status_result = {
            let mut guard = child_ref.lock().await;
            if let Some(mut child) = guard.take() {
                child.wait().await
            } else {
                return;
            }
        };

        let (success, exit_code, status_message) = match status_result {
            Ok(status) => {
                let code = status.code();
                (status.success(), code, None)
            }
            Err(err) => (false, None, Some(err.to_string())),
        };

        if let Some(message) = status_message {
            emit_session_event(
                &app,
                session_id,
                GuardSessionEventPayload::Error { message },
            );
        }

        let stdout_snapshot = {
            let guard = stdout_tail.lock().await;
            guard.clone()
        };
        let summary = extract_exec_summary(&stdout_snapshot);

        emit_session_event(
            &app,
            session_id,
            GuardSessionEventPayload::Completed {
                success,
                exit_code,
                summary,
            },
        );

        let _ = session_registry().remove(&session_id).await;
    });
}

fn emit_session_event(app: &AppHandle, session_id: uuid::Uuid, event: GuardSessionEventPayload) {
    let payload = GuardSessionEvent { session_id, event };
    let _ = app.emit_all("guard://session-event", payload);
}

fn stream_label(kind: StreamKind) -> &'static str {
    match kind {
        StreamKind::Stdout => "stdout",
        StreamKind::Stderr => "stderr",
    }
}

#[derive(Debug, Deserialize, Serialize, Clone)]
struct GuardExecSummary {
    run_id: uuid::Uuid,
    status: String,
    exit_code: i32,
    stdout: String,
    stderr: String,
}

#[derive(Debug, Clone, Serialize)]
struct RunSummary {
    id: uuid::Uuid,
    created_at: chrono::DateTime<chrono::Utc>,
    status: String,
    command: String,
}

fn parse_guard_args(input: &str) -> Result<Vec<String>, String> {
    if input.trim().is_empty() {
        return Ok(Vec::new());
    }
    shlex::split(input).ok_or_else(|| {
        "unable to parse command arguments; check quoting for spaces or special characters"
            .to_string()
    })
}

fn extract_exec_summary(stdout: &str) -> Option<GuardExecSummary> {
    let start = stdout.find('{')?;
    let end = stdout.rfind('}')?;
    let slice = stdout.get(start..=end)?.trim();
    serde_json::from_str(slice).ok()
}

fn locate_guard_binary() -> Result<PathBuf, String> {
    if let Some(cached) = GUARD_BINARY.get() {
        return Ok(cached.clone());
    }
    let resolved = resolve_guard_binary()?;
    let _ = GUARD_BINARY.set(resolved.clone());
    Ok(resolved)
}

fn resolve_guard_binary() -> Result<PathBuf, String> {
    if let Ok(explicit) = env::var("DROID_GUARD_APP_CLI") {
        let path = PathBuf::from(explicit);
        if path.exists() {
            return Ok(path);
        }
        return Err(format!(
            "DROID_GUARD_APP_CLI pointed at '{}' but no file was found",
            path.display()
        ));
    }

    let exe_name = format!("app-cli{}", env::consts::EXE_SUFFIX);
    if let Some(root) = workspace_root() {
        let target_dir = root.join("target");
        let debug_candidate = target_dir.join("debug").join(&exe_name);
        if debug_candidate.exists() {
            return Ok(debug_candidate);
        }
        let release_candidate = target_dir.join("release").join(&exe_name);
        if release_candidate.exists() {
            return Ok(release_candidate);
        }
    }

    if let Ok(path) = which("app-cli") {
        return Ok(path);
    }

    Err("unable to locate the app-cli binary. Build it with `cargo build --package app-cli` or set DROID_GUARD_APP_CLI to the executable path".to_string())
}

fn workspace_root() -> Option<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.parent()?.parent().map(|p| p.to_path_buf())
}

#[derive(Debug, Serialize)]
struct LogChunk {
    content: String,
    next_offset: u64,
    file_size: u64,
}

#[derive(Debug, Clone, Serialize)]
struct RunDetails {
    summary: RunSummary,
    steps: Vec<StepView>,
    approvals: Vec<ApprovalView>,
    diffs: Vec<DiffView>,
    file_changes: Vec<FileChangeView>,
    events: Vec<EventView>,
}

#[derive(Debug, Clone, Serialize)]
struct StepView {
    id: uuid::Uuid,
    idx: i32,
    name: String,
    status: String,
    started_at: Option<chrono::DateTime<chrono::Utc>>,
    finished_at: Option<chrono::DateTime<chrono::Utc>>,
    stdout_ref: Option<String>,
    stderr_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ApprovalView {
    id: uuid::Uuid,
    gate: String,
    decision: String,
    decided_by: Option<String>,
    decided_at: Option<chrono::DateTime<chrono::Utc>>,
    reason: Option<String>,
    metadata: Value,
    step_id: Option<uuid::Uuid>,
}

#[derive(Debug, Clone, Serialize)]
struct DiffView {
    path: String,
    summary: Option<DiffSummaryView>,
    patch: Option<String>,
    step_id: Option<uuid::Uuid>,
}

#[derive(Debug, Clone, Serialize)]
struct DiffSummaryView {
    additions: usize,
    deletions: usize,
    lines_changed: usize,
}

#[derive(Debug, Clone, Serialize)]
struct FileChangeView {
    path: String,
    kind: String,
    hash_before: Option<String>,
    hash_after: Option<String>,
    source: String,
    step_id: Option<uuid::Uuid>,
}

#[derive(Debug, Clone, Serialize)]
struct EventView {
    id: uuid::Uuid,
    step_id: Option<uuid::Uuid>,
    level: String,
    ts: chrono::DateTime<chrono::Utc>,
    message_json: Value,
}

#[derive(Default)]
struct DiffAccumulator {
    summary: Option<DiffSummaryView>,
    patch: Option<String>,
    step_id: Option<uuid::Uuid>,
}

impl From<Row> for RunSummary {
    fn from(row: Row) -> Self {
        Self {
            id: row.get("id"),
            created_at: row.get("created_at"),
            status: row.get::<_, String>("status"),
            command: row.get::<_, String>("target_cli_cmdline"),
        }
    }
}

impl From<Row> for StepView {
    fn from(row: Row) -> Self {
        Self {
            id: row.get("id"),
            idx: row.get("idx"),
            name: row.get("name"),
            status: row.get::<_, String>("status"),
            started_at: row.get("started_at"),
            finished_at: row.get("finished_at"),
            stdout_ref: row.get("stdout_ref"),
            stderr_ref: row.get("stderr_ref"),
        }
    }
}

impl From<Row> for ApprovalView {
    fn from(row: Row) -> Self {
        Self {
            id: row.get("id"),
            gate: row.get("gate"),
            decision: row.get::<_, String>("decision"),
            decided_by: row.get("decided_by"),
            decided_at: row.get("decided_at"),
            reason: row.get("reason"),
            metadata: row.get("metadata"),
            step_id: row.get("step_id"),
        }
    }
}

impl From<Row> for EventView {
    fn from(row: Row) -> Self {
        Self {
            id: row.get("id"),
            step_id: row.get("step_id"),
            level: row.get("level"),
            ts: row.get("ts"),
            message_json: row.get("message_json"),
        }
    }
}

pub fn run() {
    tracing_subscriber::fmt::init();
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_runs,
            run_details,
            read_log_slice,
            start_guard_session,
            send_guard_input,
            terminate_guard_session
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
