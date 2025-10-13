use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileChangeBudget {
    pub max_files: Option<usize>,
    pub max_lines: Option<usize>,
    pub allowed_roots: Vec<PathBuf>,
    pub denied_roots: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct FileGuardBuilder {
    root: PathBuf,
    budget: FileChangeBudget,
    excludes: HashSet<PathBuf>,
}

impl FileGuardBuilder {
    pub fn new<P: AsRef<Path>>(root: P) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
            budget: FileChangeBudget::default(),
            excludes: HashSet::new(),
        }
    }

    pub fn budget(mut self, budget: FileChangeBudget) -> Self {
        self.budget = budget;
        self
    }

    pub fn exclude<P: AsRef<Path>>(mut self, path: P) -> Self {
        self.excludes.insert(path.as_ref().to_path_buf());
        self
    }

    pub fn build(self) -> FileGuard {
        FileGuard {
            root: self.root,
            budget: self.budget,
            excludes: self.excludes,
            baseline: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChange {
    pub path: PathBuf,
    pub kind: ChangeKind,
    pub hash_before: Option<String>,
    pub hash_after: Option<String>,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ChangeKind {
    Created,
    Modified,
    Deleted,
}

#[derive(Debug, Clone)]
pub struct FileGuard {
    root: PathBuf,
    budget: FileChangeBudget,
    excludes: HashSet<PathBuf>,
    baseline: HashMap<PathBuf, FileSnapshot>,
}

#[derive(Debug, Clone)]
struct FileSnapshot {
    digest: String,
    lines: usize,
    content: Option<String>,
}

impl FileGuard {
    pub fn snapshot(&mut self) -> Result<()> {
        self.baseline = self.scan()?;
        Ok(())
    }

    pub fn scan(&self) -> Result<HashMap<PathBuf, FileSnapshot>> {
        let mut map = HashMap::new();
        for entry in WalkDir::new(&self.root).into_iter().filter_map(|e| e.ok()) {
            if !entry.file_type().is_file() {
                continue;
            }

            let path = entry.path();
            if self.is_excluded(path) {
                continue;
            }

            let rel = path.strip_prefix(&self.root).unwrap_or(path).to_path_buf();
            let content = fs::read(path)
                .with_context(|| format!("failed to read file {}", path.display()))?;
            let lines = bytecount::count(&content, b'\n');
            let digest = Sha256::digest(&content);
            let content_str = String::from_utf8(content.clone()).ok();
            map.insert(
                rel,
                FileSnapshot {
                    digest: format!("{:x}", digest),
                    lines,
                    content: content_str,
                },
            );
        }
        Ok(map)
    }

    pub fn diff(&self, latest: &HashMap<PathBuf, FileSnapshot>) -> Vec<FileChange> {
        let mut changes = Vec::new();
        let mut seen = HashSet::new();

        for (path, snapshot) in latest {
            seen.insert(path.clone());
            match self.baseline.get(path) {
                Some(prev) if prev.digest != snapshot.digest => changes.push(FileChange {
                    path: path.clone(),
                    kind: ChangeKind::Modified,
                    hash_before: Some(prev.digest.clone()),
                    hash_after: Some(snapshot.digest.clone()),
                    before: prev.content.clone(),
                    after: snapshot.content.clone(),
                }),
                None => changes.push(FileChange {
                    path: path.clone(),
                    kind: ChangeKind::Created,
                    hash_before: None,
                    hash_after: Some(snapshot.digest.clone()),
                    before: None,
                    after: snapshot.content.clone(),
                }),
                _ => {}
            }
        }

        for (path, snapshot) in &self.baseline {
            if !seen.contains(path) {
                changes.push(FileChange {
                    path: path.clone(),
                    kind: ChangeKind::Deleted,
                    hash_before: Some(snapshot.digest.clone()),
                    hash_after: None,
                    before: snapshot.content.clone(),
                    after: None,
                });
            }
        }

        changes
    }

    pub fn enforce_budget(&self, changes: &[FileChange], total_lines: usize) -> Result<()> {
        if let Some(max_files) = self.budget.max_files {
            if changes.len() > max_files {
                anyhow::bail!(
                    "changed files {} exceeds budget {}",
                    changes.len(),
                    max_files
                );
            }
        }

        if let Some(max_lines) = self.budget.max_lines {
            if total_lines > max_lines {
                anyhow::bail!(
                    "changed lines {} exceeds budget {}",
                    total_lines,
                    max_lines
                );
            }
        }

        for change in changes {
            let allowed = self
                .budget
                .allowed_roots
                .iter()
                .any(|root| change.path.starts_with(root));
            let denied = self
                .budget
                .denied_roots
                .iter()
                .any(|root| change.path.starts_with(root));

            if denied {
                anyhow::bail!("change {:?} violates deny list", change.path);
            }

            if !self.budget.allowed_roots.is_empty() && !allowed {
                anyhow::bail!("change {:?} outside allowed scope", change.path);
            }
        }

        Ok(())
    }

    fn is_excluded(&self, path: &Path) -> bool {
        self.excludes.contains(path)
            || self
                .budget
                .denied_roots
                .iter()
                .any(|root| path.starts_with(root))
    }
}
