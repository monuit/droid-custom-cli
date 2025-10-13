#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::Result;
use app_core::{create_pool, AppConfig};
use serde::Serialize;
use tokio_postgres::Row;
use tracing::info;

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

#[derive(Debug, Clone, Serialize)]
struct RunSummary {
    id: uuid::Uuid,
    created_at: chrono::DateTime<chrono::Utc>,
    status: String,
    command: String,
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

fn main() {
    tracing_subscriber::fmt::init();
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![list_runs])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
