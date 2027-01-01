use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoInfo {
    pub root_path: PathBuf,
    pub current_branch: String,
    pub head_commit: String,
    pub is_clean: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeHandle {
    pub repo_path: PathBuf,
    pub worktree_path: PathBuf,
    pub branch_name: String,
    pub base_branch: String,
    pub base_commit: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiffStat {
    pub path: String,
    pub kind: FileChangeKind,
    pub additions: usize,
    pub deletions: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDiff {
    pub files: Vec<FileDiffStat>,
    pub total_additions: usize,
    pub total_deletions: usize,
    pub unified_diff: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeResult {
    pub task_commit: String,
    pub merge_commit: String,
    pub merged_into_branch: String,
}

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("not a valid Git repository: {0}")]
    InvalidRepository(String),
    #[error("main repository has uncommitted changes; commit or stash them before merging")]
    MainRepoDirty,
    #[error("git command failed (`{command}`): {stderr}")]
    GitFailed { command: String, stderr: String },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
