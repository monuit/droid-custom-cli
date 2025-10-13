use anyhow::Result;
use app_sandbox::{ExecuteRequest, ExecuteResponse};
use axum::{extract::State, http::StatusCode, routing::{get, post}, Json, Router};
use std::net::SocketAddr;
use tokio::process::Command;
use tracing::{info, Level};
use tracing_subscriber::FmtSubscriber;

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
    axum::Server::bind(&addr)
        .serve(app.into_make_service())
        .await?;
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
    let mut command_iter = payload.command.iter();
    let program = command_iter
        .next()
        .cloned()
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "missing program".to_string()))?;
    let args: Vec<String> = command_iter.cloned().collect();

    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(dir) = payload.working_dir.as_ref() {
        cmd.current_dir(dir);
    }
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());

    let output = cmd
        .output()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("failed to spawn command: {e}")))?;
    let response = ExecuteResponse {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        changed_files: Vec::new(),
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
