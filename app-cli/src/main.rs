use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::exit;

use anyhow::{bail, Context, Result};
use app_core::{
    create_pool, AppConfig, ApprovalDecision, ApprovalGate, DiffEngine, FileGuardBuilder,
    PolicyContext, PolicyEngine, PolicyEvaluation, RunRecorder, RunStatus, StepStatus,
};
use clap::{Parser, Subcommand};
use serde_json::json;
use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Parser, Debug)]
#[command(
    name = "app",
    version,
    about = "Guarded CLI wrapper",
    disable_help_subcommand = true
)]
struct Cli {
    /// Path to configuration file (defaults to APP_CONFIG env or ~/.droid-guard/config.yml)
    #[arg(long)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Execute the external CLI through the guard wrapper
    Exec(ExecCommand),
    /// Print the resolved configuration
    Config(ConfigCommand),
}

#[derive(Parser, Debug)]
struct ExecCommand {
    /// Agent mode: off, assist, auto
    #[arg(long, value_parser = agent_mode_validator)]
    agent_mode: Option<String>,

    /// Emit JSON summary after command completes
    #[arg(long)]
    json: bool,

    /// Forward raw output only (no wrapper logs)
    #[arg(long)]
    raw: bool,

    /// Override the external CLI binary (defaults to config external_cli.command)
    #[arg(long)]
    command: Option<String>,

    /// Trailing arguments passed to the external CLI
    #[arg(required = false, trailing_var_arg = true)]
    passthrough: Vec<String>,
}

#[derive(Parser, Debug)]
struct ConfigCommand {
    /// Output as JSON instead of YAML
    #[arg(long)]
    json: bool,
}

fn agent_mode_validator(mode: &str) -> Result<String, String> {
    match mode {
        "off" | "assist" | "auto" => Ok(mode.to_string()),
        other => Err(format!("invalid agent mode: {other}")),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();

    match cli.command {
        Commands::Exec(cmd) => exec(cli.config.as_deref(), cmd).await,
        Commands::Config(cmd) => show_config(cli.config.as_deref(), cmd).await,
    }
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .try_init();
}

async fn show_config(config_path: Option<&Path>, cmd: ConfigCommand) -> Result<()> {
    let cfg = load_config(config_path)?;
    if cmd.json {
        println!("{}", serde_json::to_string_pretty(&cfg)?);
    } else {
        println!("{}", serde_yaml::to_string(&cfg)?);
    }
    Ok(())
}

async fn exec(config_path: Option<&Path>, cmd: ExecCommand) -> Result<()> {
    let mut cfg = load_config(config_path)?;
    cfg.ensure_workspace()?;

    let policy_engine = PolicyEngine::try_from_path(cfg.policies.default_path.as_deref())?;

    let agent_mode = cmd.agent_mode.unwrap_or_else(|| cfg.external_cli_mode());
    let cmdline = build_cmdline(&cfg, &cmd)?;

    let pool = create_pool(&cfg.database).await?;
    let recorder = RunRecorder::new(pool.clone());

    let run_cmdline = cmdline.display_string();
    let plan_hash = None;
    let run_ctx = recorder
        .start_run(&run_cmdline, &agent_mode, plan_hash)
        .await?;

    let policy_evaluation: PolicyEvaluation = policy_engine
        .as_ref()
        .map(|engine| {
            engine.evaluate(&PolicyContext {
                command_line: &run_cmdline,
                agent_mode: &agent_mode,
                workspace_root: &cfg.workspace.root,
            })
        })
        .unwrap_or_default();

    if !policy_evaluation.denies.is_empty() {
        for violation in &policy_evaluation.denies {
            let policy_name = violation.policy.clone();
            let message_text = violation.message.clone();
            eprintln!(
                "Execution blocked by policy '{}' : {}",
                policy_name, message_text
            );
            run_ctx
                .record_event(
                    None,
                    "error",
                    json!({
                        "event": "policy_denied",
                        "policy": policy_name,
                        "message": message_text,
                    }),
                )
                .await?;
        }
        run_ctx.finish(RunStatus::Aborted).await?;
        bail!("execution blocked by policy");
    }

    let mut approvals_to_collect = policy_evaluation.approvals.clone();
    if cfg.policies.approvals_required && approvals_to_collect.is_empty() {
        approvals_to_collect.push(ApprovalGate {
            policy: "config".to_string(),
            gate: "manual_guard".to_string(),
            message: "Configuration requires a manual approval before execution".to_string(),
            severity: "info".to_string(),
        });
    }

    for gate in approvals_to_collect {
        let policy_name = gate.policy.clone();
        let gate_name = gate.gate.clone();
        let severity = gate.severity.clone();
        let message_text = gate.message.clone();
        let approval_id = run_ctx
            .record_approval_request(&gate_name, &message_text)
            .await?;

        run_ctx
            .record_event(
                None,
                "info",
                json!({
                    "event": "approval_requested",
                    "policy": policy_name.clone(),
                    "gate": gate_name.clone(),
                    "severity": severity.clone(),
                }),
            )
            .await?;

        let ApprovalPromptResult {
            approved,
            decided_by,
            note,
        } = prompt_for_approval(&gate)?;
        let decision = if approved {
            ApprovalDecision::Approved
        } else {
            ApprovalDecision::Rejected
        };

        run_ctx
            .resolve_approval(approval_id, decision, decided_by.as_str(), note.as_deref())
            .await?;

        run_ctx
            .record_event(
                None,
                "info",
                json!({
                    "event": "approval_resolved",
                    "policy": policy_name.clone(),
                    "decision": decision.as_str(),
                    "decided_by": decided_by,
                    "approved": approved,
                    "note": note,
                }),
            )
            .await?;

        if !approved {
            run_ctx.finish(RunStatus::Aborted).await?;
            bail!(
                "execution rejected by approval gate '{}' (policy '{}')",
                gate_name,
                policy_name
            );
        }
    }

    let artifacts_root = cfg.workspace.artifacts_root_for_run(run_ctx.run_id());
    tokio::fs::create_dir_all(&artifacts_root).await?;

    let mut guard_builder = FileGuardBuilder::new(&cfg.workspace.root);
    if let Some(budget) = policy_evaluation.budget.clone() {
        let allowed: Vec<String> = budget
            .allowed_roots
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        let denied: Vec<String> = budget
            .denied_roots
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();

        run_ctx
            .record_event(
                None,
                "info",
                json!({
                    "event": "change_budget_applied",
                    "max_files": budget.max_files,
                    "max_lines": budget.max_lines,
                    "allowed_roots": allowed,
                    "denied_roots": denied,
                }),
            )
            .await?;

        guard_builder = guard_builder.budget(budget);
    }

    let mut guard = guard_builder.build();
    guard.snapshot()?;

    let step_id = run_ctx.record_step_start("execute external CLI").await?;
    let exec_result = execute_process(&cfg, &cmdline, &artifacts_root, cmd.raw).await;

    let (status, exit_code) = match &exec_result {
        Ok(status) => {
            let code = status.code().unwrap_or(-1);
            (
                if status.success() {
                    StepStatus::Succeeded
                } else {
                    StepStatus::Failed
                },
                code,
            )
        }
        Err(_) => (StepStatus::Failed, -1),
    };

    let stdout_ref = artifacts_root.join("stdout.log");
    let stderr_ref = artifacts_root.join("stderr.log");

    let stdout_path_str = path_to_string(&stdout_ref)?;
    let stderr_path_str = path_to_string(&stderr_ref)?;

    run_ctx
        .record_step_finish(
            step_id,
            status,
            Some(stdout_path_str.as_str()),
            Some(stderr_path_str.as_str()),
            None,
        )
        .await?;

    let latest = guard.scan()?;
    let changes = guard.diff(&latest);
    let total_lines: usize = changes
        .iter()
        .map(|change| {
            change
                .after
                .as_ref()
                .map(|s| s.lines().count())
                .unwrap_or(0)
        })
        .sum();
    if let Err(e) = guard.enforce_budget(&changes, total_lines) {
        run_ctx
            .record_event(
                Some(step_id),
                "warn",
                json!({
                    "message": "change budget exceeded",
                    "error": e.to_string(),
                }),
            )
            .await?;
    }

    for change in &changes {
        if let (Some(before), Some(after)) = (&change.before, &change.after) {
            let artifact = DiffEngine::unified(before, after, change.path.clone());
            run_ctx.record_diff(Some(step_id), &artifact).await?;
        }
    }
    run_ctx.record_file_changes(step_id, &changes).await?;

    let run_status = if status == StepStatus::Succeeded {
        RunStatus::Succeeded
    } else {
        RunStatus::Failed
    };
    run_ctx.finish(run_status).await?;

    let summary = ExecSummary {
        run_id: run_ctx.run_id(),
        exit_code,
        status: run_status.as_str().to_string(),
        stdout: path_to_string(&stdout_ref)?,
        stderr: path_to_string(&stderr_ref)?,
    };

    if cmd.json {
        println!("{}", serde_json::to_string_pretty(&summary)?);
    } else if !cmd.raw {
        println!(
            "\nRun {} completed with status {} (exit code {exit_code})",
            summary.run_id, summary.status
        );
        println!("stdout saved to {}", summary.stdout);
        println!("stderr saved to {}", summary.stderr);
    }

    if let Err(err) = exec_result {
        eprintln!("External command failed: {err:?}");
        exit(1);
    }

    Ok(())
}

#[derive(Debug, serde::Serialize)]
struct ExecSummary {
    run_id: Uuid,
    status: String,
    exit_code: i32,
    stdout: String,
    stderr: String,
}

fn load_config(path: Option<&Path>) -> Result<AppConfig> {
    if let Some(path) = path {
        AppConfig::load_from_path(path)
    } else {
        AppConfig::load_default()
    }
}

struct CommandLine {
    program: String,
    args: Vec<String>,
}

impl CommandLine {
    fn display_string(&self) -> String {
        let mut parts = vec![self.program.clone()];
        parts.extend(self.args.iter().cloned());
        parts.join(" ")
    }
}

fn build_cmdline(cfg: &AppConfig, cmd: &ExecCommand) -> Result<CommandLine> {
    let program = if let Some(override_cmd) = &cmd.command {
        override_cmd.clone()
    } else if !cfg.external_cli.command.is_empty() {
        cfg.external_cli.command.clone()
    } else {
        bail!("external CLI command not provided");
    };
    let mut args = cfg.external_cli.default_args.clone();
    args.extend(cmd.passthrough.clone());
    Ok(CommandLine { program, args })
}

async fn execute_process(
    cfg: &AppConfig,
    cmdline: &CommandLine,
    artifacts_root: &Path,
    raw: bool,
) -> Result<std::process::ExitStatus> {
    let mut command = Command::new(&cmdline.program);
    command.args(&cmdline.args);
    if let Some(dir) = &cfg.external_cli.working_dir {
        command.current_dir(dir);
    }
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());

    let mut child = command.spawn().context("failed to spawn external CLI")?;
    let stdout = child.stdout.take().context("missing stdout pipe")?;
    let stderr = child.stderr.take().context("missing stderr pipe")?;

    let stdout_path = artifacts_root.join("stdout.log");
    let stderr_path = artifacts_root.join("stderr.log");

    let stdout_handle = tokio::spawn(capture_stream(stdout, stdout_path.clone(), !raw, true));
    let stderr_handle = tokio::spawn(capture_stream(stderr, stderr_path.clone(), !raw, false));

    let status = child.wait().await?;
    let _ = stdout_handle.await;
    let _ = stderr_handle.await;

    Ok(status)
}

async fn capture_stream<R>(reader: R, path: PathBuf, tee: bool, stdout_stream: bool) -> Result<()>
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    let mut reader = BufReader::new(reader);
    let mut file = File::create(&path).await?;
    let mut line = String::new();

    loop {
        line.clear();
        let bytes_read = reader.read_line(&mut line).await?;
        if bytes_read == 0 {
            break;
        }
        file.write_all(line.as_bytes()).await?;
        if tee {
            if stdout_stream {
                print!("{line}");
            } else {
                eprint!("{line}");
            }
            let _ = std::io::stdout().flush();
        }
    }

    file.flush().await?;
    Ok(())
}

fn path_to_string(path: &Path) -> Result<String> {
    Ok(path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_string())
}

struct ApprovalPromptResult {
    approved: bool,
    decided_by: String,
    note: Option<String>,
}

fn prompt_for_approval(gate: &ApprovalGate) -> Result<ApprovalPromptResult> {
    println!(
        "\nPolicy '{}' requires approval (severity: {}).",
        gate.policy, gate.severity
    );
    println!("{}", gate.message);

    let operator = current_operator();

    loop {
        print!("Approve? [y/n]: ");
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let normalized = input.trim().to_lowercase();

        match normalized.as_str() {
            "y" | "yes" => {
                return Ok(ApprovalPromptResult {
                    approved: true,
                    decided_by: operator.clone(),
                    note: None,
                });
            }
            "n" | "no" => {
                print!("Enter rejection reason (optional): ");
                io::stdout().flush()?;
                let mut reason = String::new();
                io::stdin().read_line(&mut reason)?;
                let reason = reason.trim();
                let note = if reason.is_empty() {
                    None
                } else {
                    Some(reason.to_string())
                };

                return Ok(ApprovalPromptResult {
                    approved: false,
                    decided_by: operator.clone(),
                    note,
                });
            }
            _ => {
                println!("Please respond with 'y' or 'n'.");
            }
        }
    }
}

fn current_operator() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "unknown".to_string())
}

trait ExternalCliConfigExt {
    fn external_cli_mode(&self) -> String;
    fn artifacts_root_for_run(&self, run_id: Uuid) -> PathBuf;
}

impl ExternalCliConfigExt for AppConfig {
    fn external_cli_mode(&self) -> String {
        self.external_cli
            .default_mode
            .clone()
            .unwrap_or_else(|| "off".to_string())
    }

    fn artifacts_root_for_run(&self, run_id: Uuid) -> PathBuf {
        self.workspace.artifacts_dir.join(run_id.to_string())
    }
}
