use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone)]
pub struct SandboxClient {
    http: Client,
    base_url: String,
}

impl SandboxClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            http: Client::new(),
            base_url: base_url.into(),
        }
    }

    pub async fn execute_step(&self, request: ExecuteRequest) -> Result<ExecuteResponse> {
        let url = format!("{}/execute", self.base_url.trim_end_matches('/'));
        let response = self.http.post(url).json(&request).send().await?;
        let status = response.status();
        if !status.is_success() {
            anyhow::bail!("sandbox worker error: {status}");
        }
        Ok(response.json::<ExecuteResponse>().await?)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteRequest {
    pub run_id: Uuid,
    pub step_id: Uuid,
    pub command: Vec<String>,
    pub working_dir: Option<String>,
    pub network_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxFileChange {
    pub path: String,
    pub kind: String,
    pub hash_before: Option<String>,
    pub hash_after: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteResponse {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub changed_files: Vec<SandboxFileChange>,
}
