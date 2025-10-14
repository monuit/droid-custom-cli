use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::Utc;
use serde_json::{self, Value};
use uuid::Uuid;

use crate::db::DbPool;
use crate::diff::DiffArtifact;
use crate::fs_guard::FileChange;
use crate::models::{ApprovalDecision, RunStatus, StepStatus};

#[derive(Clone)]
pub struct RunRecorder {
    pool: DbPool,
}

impl RunRecorder {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    pub async fn start_run(
        &self,
        target_cli_cmdline: &str,
        agent_mode: &str,
        plan_hash: Option<String>,
    ) -> Result<RunContext> {
        let run_id = Uuid::new_v4();
        let client = self.pool.get().await?;
        let status = RunStatus::Running.as_str();
        client
            .execute(
                "INSERT INTO runs (id, created_at, status, target_cli_cmdline, agent_mode, plan_hash)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                &[&run_id, &Utc::now(), &status, &target_cli_cmdline, &agent_mode, &plan_hash],
            )
            .await
            .context("failed to insert run row")?;

        Ok(RunContext::new(self.pool.clone(), run_id))
    }
}

#[derive(Clone)]
pub struct RunContext {
    inner: Arc<RunContextInner>,
}

struct RunContextInner {
    pool: DbPool,
    run_id: Uuid,
    step_counter: AtomicU32,
}

impl RunContext {
    fn new(pool: DbPool, run_id: Uuid) -> Self {
        Self {
            inner: Arc::new(RunContextInner {
                pool,
                run_id,
                step_counter: AtomicU32::new(0),
            }),
        }
    }

    pub fn run_id(&self) -> Uuid {
        self.inner.run_id
    }

    pub async fn finish(&self, status: RunStatus) -> Result<()> {
        let client = self.inner.pool.get().await?;
        client
            .execute(
                "UPDATE runs SET status = $1 WHERE id = $2",
                &[&status.as_str(), &self.inner.run_id],
            )
            .await
            .context("failed to update run status")?;
        Ok(())
    }

    pub async fn record_event(
        &self,
        step_id: Option<Uuid>,
        level: &str,
        message: Value,
    ) -> Result<()> {
        let client = self.inner.pool.get().await?;
        client
            .execute(
                "INSERT INTO events (id, run_id, step_id, ts, level, message_json)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                &[
                    &Uuid::new_v4(),
                    &self.inner.run_id,
                    &step_id,
                    &Utc::now(),
                    &level,
                    &message,
                ],
            )
            .await
            .context("failed to insert event")?;
        Ok(())
    }

    pub async fn record_step_start(&self, name: &str) -> Result<Uuid> {
        let idx = self.inner.step_counter.fetch_add(1, Ordering::SeqCst) + 1;
        let step_id = Uuid::new_v4();
        let client = self.inner.pool.get().await?;
        client
            .execute(
                "INSERT INTO steps (id, run_id, idx, name, status, started_at)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                &[
                    &step_id,
                    &self.inner.run_id,
                    &(idx as i32),
                    &name,
                    &StepStatus::Running.as_str(),
                    &Utc::now(),
                ],
            )
            .await
            .context("failed to insert step start")?;
        Ok(step_id)
    }

    pub async fn record_step_finish(
        &self,
        step_id: Uuid,
        status: StepStatus,
        stdout_ref: Option<&str>,
        stderr_ref: Option<&str>,
        artifacts_ref: Option<&str>,
    ) -> Result<()> {
        let client = self.inner.pool.get().await?;
        client
            .execute(
                "UPDATE steps SET status = $1, finished_at = $2, stdout_ref = $3, stderr_ref = $4, artifacts_ref = $5 WHERE id = $6",
                &[&status.as_str(), &Utc::now(), &stdout_ref, &stderr_ref, &artifacts_ref, &step_id],
            )
            .await
            .context("failed to update step")?;
        Ok(())
    }

    pub async fn record_artifact(
        &self,
        step_id: Option<Uuid>,
        kind: &str,
        path_or_blob: &str,
        meta_json: Value,
    ) -> Result<()> {
        let client = self.inner.pool.get().await?;
        client
            .execute(
                "INSERT INTO artifacts (id, run_id, step_id, kind, path_or_blob, meta_json)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                &[
                    &Uuid::new_v4(),
                    &self.inner.run_id,
                    &step_id,
                    &kind,
                    &path_or_blob,
                    &meta_json,
                ],
            )
            .await
            .context("failed to insert artifact")?;
        Ok(())
    }

    pub async fn record_diff(&self, step_id: Option<Uuid>, artifact: &DiffArtifact) -> Result<()> {
        let client = self.inner.pool.get().await?;
        let summary_json = serde_json::to_value(&artifact.summary).context("serialize summary")?;
        let path_str = artifact.path.to_string_lossy().to_string();
        client
            .execute(
                "INSERT INTO artifacts (id, run_id, step_id, kind, path_or_blob, meta_json)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                &[
                    &Uuid::new_v4(),
                    &self.inner.run_id,
                    &step_id,
                    &"diff_summary",
                    &path_str,
                    &summary_json,
                ],
            )
            .await
            .context("failed to insert diff summary artifact")?;

        client
            .execute(
                "INSERT INTO artifacts (id, run_id, step_id, kind, path_or_blob, meta_json)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                &[
                    &Uuid::new_v4(),
                    &self.inner.run_id,
                    &step_id,
                    &"diff_patch",
                    &path_str,
                    &serde_json::json!({ "patch": artifact.patch }),
                ],
            )
            .await
            .context("failed to insert diff patch artifact")?;
        Ok(())
    }

    pub async fn record_file_changes(&self, step_id: Uuid, changes: &[FileChange]) -> Result<()> {
        let client = self.inner.pool.get().await?;
        for change in changes {
            client
                .execute(
                    "INSERT INTO artifacts (id, run_id, step_id, kind, path_or_blob, meta_json)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                    &[
                        &Uuid::new_v4(),
                        &self.inner.run_id,
                        &step_id,
                        &"file_change",
                        &change.path.to_string_lossy().to_string(),
                        &serde_json::json!({
                            "kind": format!("{:?}", change.kind),
                            "before": change.hash_before,
                            "after": change.hash_after,
                        }),
                    ],
                )
                .await
                .context("failed to insert file change artifact")?;
        }
        Ok(())
    }

    pub async fn record_approval_request(&self, gate: &str, message: &str) -> Result<Uuid> {
        let client = self.inner.pool.get().await?;
        let approval_id = Uuid::new_v4();
        let decision = ApprovalDecision::Pending.as_str();
        let step_id: Option<Uuid> = None;
        let decided_by: Option<&str> = None;
        let decided_at: Option<chrono::DateTime<chrono::Utc>> = None;
        let reason: Option<&str> = None;
        let metadata = serde_json::json!({
            "prompt": message,
        });

        client
            .execute(
                "INSERT INTO approvals (id, run_id, step_id, gate, decision, decided_by, decided_at, reason, metadata)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                &[&approval_id, &self.inner.run_id, &step_id, &gate, &decision, &decided_by, &decided_at, &reason, &metadata],
            )
            .await
            .context("failed to insert approval request")?;

        Ok(approval_id)
    }

    pub async fn resolve_approval(
        &self,
        approval_id: Uuid,
        decision: ApprovalDecision,
        decided_by: &str,
        note: Option<&str>,
    ) -> Result<()> {
        let client = self.inner.pool.get().await?;
        let decided_at = chrono::Utc::now();
        let reason: Option<String> = note.map(|s| s.to_string());

        client
            .execute(
                "UPDATE approvals SET decision = $1, decided_by = $2, decided_at = $3, reason = $4 WHERE id = $5",
                &[&decision.as_str(), &decided_by, &decided_at, &reason, &approval_id],
            )
            .await
            .context("failed to resolve approval decision")?;

        Ok(())
    }
}
