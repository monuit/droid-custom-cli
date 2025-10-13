use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use itertools::Itertools;
use regex::Regex;
use serde::Deserialize;

use crate::fs_guard::FileChangeBudget;

#[derive(Debug, Clone)]
pub struct PolicyEngine {
    policies: Vec<ActivePolicy>,
}

#[derive(Debug, Clone)]
struct ActivePolicy {
    definition: Policy,
    command_regex: Option<Regex>,
}

impl PolicyEngine {
    pub fn try_from_path(path: Option<&Path>) -> Result<Option<Self>> {
        match path {
            Some(path) => {
                if !path.exists() {
                    return Ok(None);
                }
                let contents = fs::read_to_string(path)
                    .with_context(|| format!("failed to read policy file {}", path.display()))?;
                let policy_file: PolicyFile = serde_yaml::from_str(&contents)
                    .with_context(|| format!("failed to parse policy file {}", path.display()))?;
                let policies = policy_file
                    .policies
                    .into_iter()
                    .map(ActivePolicy::try_from_policy)
                    .collect::<Result<Vec<_>>>()?;
                Ok(Some(Self { policies }))
            }
            None => Ok(None),
        }
    }

    pub fn evaluate(&self, ctx: &PolicyContext) -> PolicyEvaluation {
        let mut evaluation = PolicyEvaluation::default();

        for policy in &self.policies {
            if !policy.definition.enabled {
                continue;
            }
            if !policy.matches(ctx) {
                continue;
            }

            let policy_name = policy.definition.name.clone();

            if let Some(deny) = policy.definition.controls.deny.clone() {
                evaluation.denies.push(PolicyViolation {
                    policy: policy_name.clone(),
                    message: deny,
                });
            }

            if let Some(require) = policy.definition.controls.require_approval.clone() {
                evaluation.approvals.push(ApprovalGate {
                    policy: policy_name.clone(),
                    gate: require
                        .gate
                        .unwrap_or_else(|| format!("policy:{}", policy_name)),
                    message: require
                        .prompt
                        .unwrap_or_else(|| "Approval required".to_string()),
                    severity: require.severity.unwrap_or_else(|| "info".to_string()),
                });
            }

            if let Some(budget_ctrl) = policy.definition.controls.change_budget.clone() {
                let budget = budget_ctrl.to_budget();
                evaluation.budget = Some(match evaluation.budget.take() {
                    Some(existing) => merge_budget(existing, &budget),
                    None => budget,
                });
            }
        }

        evaluation
    }
}

fn merge_budget(
    mut base: FileChangeBudget,
    override_budget: &FileChangeBudget,
) -> FileChangeBudget {
    if let Some(max_files) = override_budget.max_files {
        base.max_files = Some(match base.max_files {
            Some(existing) => existing.min(max_files),
            None => max_files,
        });
    }

    if let Some(max_lines) = override_budget.max_lines {
        base.max_lines = Some(match base.max_lines {
            Some(existing) => existing.min(max_lines),
            None => max_lines,
        });
    }

    base.allowed_roots = base
        .allowed_roots
        .into_iter()
        .chain(override_budget.allowed_roots.iter().cloned())
        .unique()
        .collect();

    base.denied_roots = base
        .denied_roots
        .into_iter()
        .chain(override_budget.denied_roots.iter().cloned())
        .unique()
        .collect();

    base
}

impl ActivePolicy {
    fn try_from_policy(definition: Policy) -> Result<Self> {
        let command_regex = match definition.matchers.command_regex.as_deref() {
            Some(pattern) => Some(Regex::new(pattern).with_context(|| {
                format!(
                    "invalid regex pattern '{}' in policy {}",
                    pattern, definition.name
                )
            })?),
            None => None,
        };

        Ok(Self {
            definition,
            command_regex,
        })
    }

    fn matches(&self, ctx: &PolicyContext) -> bool {
        let matcher = &self.definition.matchers;

        if let Some(equals) = matcher.command_equals.as_ref() {
            if ctx.command_line != equals {
                return false;
            }
        }

        if !matcher.command_contains_any.is_empty() {
            let haystack = ctx.command_line.to_lowercase();
            let contains_match = matcher
                .command_contains_any
                .iter()
                .any(|needle| haystack.contains(&needle.to_lowercase()));
            if !contains_match {
                return false;
            }
        }

        if let Some(regex) = &self.command_regex {
            if !regex.is_match(&ctx.command_line) {
                return false;
            }
        }

        if !matcher.agent_modes.is_empty() {
            if !matcher
                .agent_modes
                .iter()
                .any(|mode| mode.eq_ignore_ascii_case(ctx.agent_mode))
            {
                return false;
            }
        }

        true
    }
}

#[derive(Debug, Clone, Default)]
pub struct PolicyEvaluation {
    pub approvals: Vec<ApprovalGate>,
    pub denies: Vec<PolicyViolation>,
    pub budget: Option<FileChangeBudget>,
}

#[derive(Debug, Clone)]
pub struct PolicyViolation {
    pub policy: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct ApprovalGate {
    pub policy: String,
    pub gate: String,
    pub message: String,
    pub severity: String,
}

#[derive(Debug, Clone)]
pub struct PolicyContext<'a> {
    pub command_line: &'a str,
    pub agent_mode: &'a str,
    pub workspace_root: &'a Path,
}

#[derive(Debug, Clone, Deserialize)]
struct PolicyFile {
    pub policies: Vec<Policy>,
}

#[derive(Debug, Clone, Deserialize)]
struct Policy {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub matchers: Matchers,
    #[serde(default)]
    pub controls: Controls,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct Matchers {
    #[serde(default)]
    pub command_equals: Option<String>,
    #[serde(default)]
    pub command_contains_any: Vec<String>,
    #[serde(default)]
    pub command_regex: Option<String>,
    #[serde(default)]
    pub agent_modes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct Controls {
    #[serde(default)]
    pub deny: Option<String>,
    #[serde(default)]
    pub require_approval: Option<ApprovalControl>,
    #[serde(default)]
    pub change_budget: Option<BudgetControl>,
}

#[derive(Debug, Clone, Deserialize)]
struct ApprovalControl {
    #[serde(default)]
    pub gate: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct BudgetControl {
    #[serde(default)]
    pub max_files: Option<usize>,
    #[serde(default)]
    pub max_lines: Option<usize>,
    #[serde(default)]
    pub allowed_roots: Vec<PathBuf>,
    #[serde(default)]
    pub denied_roots: Vec<PathBuf>,
}

impl BudgetControl {
    fn to_budget(&self) -> FileChangeBudget {
        FileChangeBudget {
            max_files: self.max_files,
            max_lines: self.max_lines,
            allowed_roots: self.allowed_roots.clone(),
            denied_roots: self.denied_roots.clone(),
        }
    }
}

const fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn policy_matches_command_contains() {
        let policy = Policy {
            name: "test".into(),
            description: None,
            enabled: true,
            matchers: Matchers {
                command_equals: None,
                command_contains_any: vec!["deploy".into()],
                command_regex: None,
                agent_modes: vec![],
            },
            controls: Controls {
                deny: None,
                require_approval: Some(ApprovalControl {
                    gate: None,
                    prompt: Some("Approve deploy".into()),
                    severity: Some("high".into()),
                }),
                change_budget: None,
            },
        };

        let active = ActivePolicy::try_from_policy(policy).expect("compile");
        let ctx = PolicyContext {
            command_line: "their-cli.exe deploy",
            agent_mode: "assist",
            workspace_root: Path::new("."),
        };

        assert!(active.matches(&ctx));

        let evaluation = PolicyEvaluation::default();
        assert!(evaluation.denies.is_empty());
    }
}
