use anyhow::Result;
use app_sandbox::{ExecuteRequest, ExecuteResponse, SandboxFileChange};
use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::task;
use tracing::{info, Level};
use tracing_subscriber::FmtSubscriber;
use walkdir::WalkDir;

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let state = AppState {};
    let app = Router::new()
        .route("/health", get(health))
        .route("/execute", post(execute))
        .with_state(state);

    let addr: SocketAddr = "0.0.0.0:8080".parse()?;
    info!(%addr, "sandbox worker listening");
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app.into_make_service()).await?;
    Ok(())
}

#[derive(Clone)]
struct AppState {}

async fn health() -> &'static str {
    "ok"
}

async fn execute(
    State(_state): State<AppState>,
    Json(payload): Json<ExecuteRequest>,
) -> Result<Json<ExecuteResponse>, (StatusCode, String)> {
    let working_dir = payload
        .working_dir
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to resolve working directory".to_string(),
            )
        })?;

    let before_snapshot = capture_snapshot(&working_dir)
        .await
        .map_err(int_err("failed to capture baseline snapshot"))?;

    let mut command_iter = payload.command.iter();
    let program = command_iter
        .next()
        .cloned()
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "missing program".to_string()))?;
    let args: Vec<String> = command_iter.cloned().collect();

    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd.current_dir(&working_dir);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());

    let output = cmd.output().await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("failed to spawn command: {e}"),
        )
    })?;

    let after_snapshot = capture_snapshot(&working_dir)
        .await
        .map_err(int_err("failed to capture post-run snapshot"))?;
    let changed_files = compute_changes(&before_snapshot, &after_snapshot);

    let response = ExecuteResponse {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        changed_files,
    };
    Ok(Json(response))
}

fn init_tracing() {
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .with_target(false)
        .finish();
    let _ = tracing::subscriber::set_global_default(subscriber);
}

type Snapshot = HashMap<PathBuf, String>;

async fn capture_snapshot(root: &Path) -> Result<Snapshot> {
    let root = root.to_path_buf();
    task::spawn_blocking(move || -> Result<Snapshot> {
        if !root.exists() {
            return Ok(HashMap::new());
        }
        let mut map = HashMap::new();
        for entry in WalkDir::new(&root).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.into_path();
            let rel = path
                .strip_prefix(&root)
                .unwrap_or(path.as_path())
                .to_path_buf();
            let data = std::fs::read(&path)?;
            let digest = Sha256::digest(&data);
            map.insert(rel, format!("{:x}", digest));
        }
        Ok(map)
    })
    .await
    .map_err(|e| anyhow::anyhow!("snapshot task cancelled: {e}"))?
}

fn compute_changes(before: &Snapshot, after: &Snapshot) -> Vec<SandboxFileChange> {
    let mut changes = Vec::new();

    for (path, hash_after) in after {
        match before.get(path) {
            Some(hash_before) if hash_before == hash_after => {}
            Some(hash_before) => changes.push(SandboxFileChange {
                path: normalize_path(path),
                kind: "modified".to_string(),
                hash_before: Some(hash_before.clone()),
                hash_after: Some(hash_after.clone()),
            }),
            None => changes.push(SandboxFileChange {
                path: normalize_path(path),
                kind: "created".to_string(),
                hash_before: None,
                hash_after: Some(hash_after.clone()),
            }),
        }
    }

    for (path, hash_before) in before {
        if !after.contains_key(path) {
            changes.push(SandboxFileChange {
                path: normalize_path(path),
                kind: "deleted".to_string(),
                hash_before: Some(hash_before.clone()),
                hash_after: None,
            });
        }
    }

    changes.sort_by(|a, b| a.path.cmp(&b.path));
    changes
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn int_err(ctx: &'static str) -> impl Fn(anyhow::Error) -> (StatusCode, String) {
    move |err| (StatusCode::INTERNAL_SERVER_ERROR, format!("{ctx}: {err}"))
}
