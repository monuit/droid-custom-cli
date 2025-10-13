pub mod config;
pub mod db;
pub mod diff;
pub mod fs_guard;
pub mod models;
pub mod runlog;
pub mod policy;

pub use config::AppConfig;
pub use db::{create_pool, DbPool, DbPoolError, Migrator};
pub use diff::{DiffArtifact, DiffEngine};
pub use fs_guard::{FileChangeBudget, FileGuard, FileGuardBuilder};
pub use models::{ArtifactRecord, EventRecord, RunStatus, StepStatus};
pub use runlog::{RunContext, RunRecorder};
pub use policy::{ApprovalGate, PolicyContext, PolicyEngine, PolicyEvaluation, PolicyViolation};
