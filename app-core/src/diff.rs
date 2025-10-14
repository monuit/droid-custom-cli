use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use similar::TextDiff;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffArtifact {
    pub path: PathBuf,
    pub summary: DiffSummary,
    pub patch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffSummary {
    pub additions: usize,
    pub deletions: usize,
    pub lines_changed: usize,
}

pub struct DiffEngine;

impl DiffEngine {
    pub fn unified(old: &str, new: &str, path: PathBuf) -> DiffArtifact {
        let diff = TextDiff::from_lines(old, new);

        let mut patch = String::new();
        let mut additions = 0;
        let mut deletions = 0;

        for group in diff.grouped_ops(3) {
            for op in group {
                for change in diff.iter_changes(&op) {
                    use similar::ChangeTag::*;
                    match change.tag() {
                        Delete => {
                            deletions += 1;
                            patch.push_str("-");
                        }
                        Insert => {
                            additions += 1;
                            patch.push_str("+");
                        }
                        Equal => {
                            patch.push_str(" ");
                        }
                    }
                    patch.push_str(change.value());
                }
            }
            patch.push_str("\n");
        }

        DiffArtifact {
            path,
            summary: DiffSummary {
                additions,
                deletions,
                lines_changed: additions + deletions,
            },
            patch,
        }
    }
}
