use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use cpui_agent_persistence::{
    PersistedCheckRun, PersistedFileDiffStat, PersistedTask, PersistedTimelineEntry,
};
use cpui_agent_workspace::{FileChangeKind, FileDiffStat, WorkspaceDiff, WorktreeHandle};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryPolicy {
    pub max_worker_attempts: u32,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_worker_attempts: 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStatus {
    Queued,
    WaitingForDependency { dependency_id: String },
    CreatingWorktree,
    WorkerRunning { attempt: u32 },
    ChecksRunning { attempt: u32 },
    ReviewerRunning { attempt: u32 },
    Paused { resume_stage: String },
    AwaitingApproval,
    AwaitingReply,
    Merging,
    Merged { merge_commit: String },
    Rejected,
    Cancelled,
    Failed { reason: String },
    Interrupted { previous_stage: String },
}

impl TaskStatus {
    pub fn label(&self) -> &'static str {
        match self {
            TaskStatus::Queued => "Queued",
            TaskStatus::WaitingForDependency { .. } => "Waiting",
            TaskStatus::CreatingWorktree => "Creating Worktree",
            TaskStatus::WorkerRunning { .. } => "Worker Running",
            TaskStatus::ChecksRunning { .. } => "Running Checks",
            TaskStatus::ReviewerRunning { .. } => "Reviewer Running",
            TaskStatus::Paused { .. } => "Paused",
            TaskStatus::AwaitingApproval => "Awaiting Approval",
            TaskStatus::AwaitingReply => "Awaiting Reply",
            TaskStatus::Merging => "Merging",
            TaskStatus::Merged { .. } => "Merged",
            TaskStatus::Rejected => "Rejected",
            TaskStatus::Cancelled => "Cancelled",
            TaskStatus::Failed { .. } => "Failed",
            TaskStatus::Interrupted { .. } => "Interrupted",
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(
            self,
            TaskStatus::Queued
                | TaskStatus::CreatingWorktree
                | TaskStatus::WorkerRunning { .. }
                | TaskStatus::ChecksRunning { .. }
                | TaskStatus::ReviewerRunning { .. }
                | TaskStatus::Merging
        )
    }

    pub fn is_active(&self) -> bool {
        self.is_running()
            || matches!(
                self,
                TaskStatus::Paused { .. } | TaskStatus::WaitingForDependency { .. }
            )
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            TaskStatus::Merged { .. }
                | TaskStatus::Rejected
                | TaskStatus::Cancelled
                | TaskStatus::Failed { .. }
                | TaskStatus::Interrupted { .. }
        )
    }

    pub fn to_persisted(&self) -> (&'static str, Option<String>) {
        match self {
            TaskStatus::Queued => ("queued", None),
            TaskStatus::WaitingForDependency { dependency_id } => {
                ("waiting_for_dependency", Some(dependency_id.clone()))
            }
            TaskStatus::CreatingWorktree => ("creating_worktree", None),
            TaskStatus::WorkerRunning { attempt } => ("worker_running", Some(attempt.to_string())),
            TaskStatus::ChecksRunning { attempt } => ("checks_running", Some(attempt.to_string())),
            TaskStatus::ReviewerRunning { attempt } => {
                ("reviewer_running", Some(attempt.to_string()))
            }
            TaskStatus::Paused { resume_stage } => ("paused", Some(resume_stage.clone())),
            TaskStatus::AwaitingApproval => ("awaiting_approval", None),
            TaskStatus::AwaitingReply => ("awaiting_reply", None),
            TaskStatus::Merging => ("merging", None),
            TaskStatus::Merged { merge_commit } => ("merged", Some(merge_commit.clone())),
            TaskStatus::Rejected => ("rejected", None),
            TaskStatus::Cancelled => ("cancelled", None),
            TaskStatus::Failed { reason } => ("failed", Some(reason.clone())),
            TaskStatus::Interrupted { previous_stage } => {
                ("interrupted", Some(previous_stage.clone()))
            }
        }
    }

    pub fn from_persisted(status: &str, detail: Option<&str>, attempt: u32) -> Self {
        match status {
            "queued" => TaskStatus::Queued,
            "waiting_for_dependency" => TaskStatus::WaitingForDependency {
                dependency_id: detail.unwrap_or_default().to_string(),
            },
            "creating_worktree" => TaskStatus::CreatingWorktree,
            "worker_running" => TaskStatus::WorkerRunning {
                attempt: detail.and_then(|d| d.parse().ok()).unwrap_or(attempt),
            },
            "checks_running" => TaskStatus::ChecksRunning {
                attempt: detail.and_then(|d| d.parse().ok()).unwrap_or(attempt),
            },
            "reviewer_running" => TaskStatus::ReviewerRunning {
                attempt: detail.and_then(|d| d.parse().ok()).unwrap_or(attempt),
            },
            "paused" => TaskStatus::Paused {
                resume_stage: detail.unwrap_or("worker").to_string(),
            },
            "awaiting_approval" => TaskStatus::AwaitingApproval,
            "awaiting_reply" => TaskStatus::AwaitingReply,
            "merging" => TaskStatus::Merging,
            "merged" => TaskStatus::Merged {
                merge_commit: detail.unwrap_or_default().to_string(),
            },
            "rejected" => TaskStatus::Rejected,
            "cancelled" => TaskStatus::Cancelled,
            "failed" => TaskStatus::Failed {
                reason: detail.unwrap_or("Unknown failure").to_string(),
            },
            "interrupted" => TaskStatus::Interrupted {
                previous_stage: detail.unwrap_or("unknown").to_string(),
            },
            other => TaskStatus::Failed {
                reason: format!("Unknown persisted status: {other}"),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineKind {
    System,
    WorkerMessage,
    ToolCall,
    CheckRun,
    ReviewerMessage,
    ReviewVerdict,
    Approval,
    Error,
}

impl TimelineKind {
    pub fn label(self) -> &'static str {
        match self {
            TimelineKind::System => "System",
            TimelineKind::WorkerMessage => "Worker",
            TimelineKind::ToolCall => "Tool",
            TimelineKind::CheckRun => "Checks",
            TimelineKind::ReviewerMessage => "Reviewer",
            TimelineKind::ReviewVerdict => "Verdict",
            TimelineKind::Approval => "Approval",
            TimelineKind::Error => "Error",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TimelineKind::System => "system",
            TimelineKind::WorkerMessage => "worker_message",
            TimelineKind::ToolCall => "tool_call",
            TimelineKind::CheckRun => "check_run",
            TimelineKind::ReviewerMessage => "reviewer_message",
            TimelineKind::ReviewVerdict => "review_verdict",
            TimelineKind::Approval => "approval",
            TimelineKind::Error => "error",
        }
    }

    pub fn from_persisted(s: &str) -> Self {
        match s {
            "worker_message" => TimelineKind::WorkerMessage,
            "tool_call" => TimelineKind::ToolCall,
            "check_run" => TimelineKind::CheckRun,
            "reviewer_message" => TimelineKind::ReviewerMessage,
            "review_verdict" => TimelineKind::ReviewVerdict,
            "approval" => TimelineKind::Approval,
            "error" => TimelineKind::Error,
            _ => TimelineKind::System,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub attempt: u32,
    pub kind: TimelineKind,
    pub title: String,
    pub detail: String,
    pub passed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckRunRecord {
    pub attempt: u32,
    pub command: String,
    pub passed: bool,
    pub exit_code: i32,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewTaskRequest {
    pub project_id: String,
    pub repo_path: PathBuf,
    pub base_branch: String,
    pub title: String,
    pub prompt: String,
    pub check_command: String,
    #[serde(default)]
    pub worker_adapter_id: Option<String>,
    #[serde(default)]
    pub reviewer_adapter_id: Option<String>,
    #[serde(default)]
    pub depends_on: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub prompt: String,
    pub check_command: String,
    pub adapter_id: String,
    pub worker_adapter_id: String,
    pub reviewer_adapter_id: String,
    pub depends_on: Option<String>,
    pub status: TaskStatus,
    pub attempt: u32,
    pub max_attempts: u32,
    pub worktree: Option<WorktreeHandle>,
    pub repo_path: PathBuf,
    pub base_branch: String,
    pub merge_commit: Option<String>,
    pub timeline: Vec<TimelineEntry>,
    pub check_runs: Vec<CheckRunRecord>,
    pub diff: WorkspaceDiff,
    pub review_summary: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

impl TaskRecord {
    pub fn push_timeline(
        &mut self,
        attempt: u32,
        kind: TimelineKind,
        title: impl Into<String>,
        detail: impl Into<String>,
        passed: Option<bool>,
    ) {
        let now = now_ms();
        let next_id = self.timeline.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        self.timeline.push(TimelineEntry {
            id: next_id,
            timestamp_ms: now,
            attempt,
            kind,
            title: title.into(),
            detail: detail.into(),
            passed,
        });
        self.updated_at_ms = now;
    }

    pub fn to_persisted(&self) -> PersistedTask {
        let (status, status_detail) = self.status.to_persisted();
        PersistedTask {
            id: self.id.clone(),
            project_id: self.project_id.clone(),
            title: self.title.clone(),
            prompt: self.prompt.clone(),
            check_command: self.check_command.clone(),
            adapter_id: self.adapter_id.clone(),
            worker_adapter_id: self.worker_adapter_id.clone(),
            reviewer_adapter_id: self.reviewer_adapter_id.clone(),
            depends_on: self.depends_on.clone(),
            status: status.to_string(),
            status_detail,
            attempt: self.attempt,
            max_attempts: self.max_attempts,
            branch_name: self.worktree.as_ref().map(|w| w.branch_name.clone()),
            worktree_path: self
                .worktree
                .as_ref()
                .map(|w| w.worktree_path.to_string_lossy().into_owned()),
            repo_path: self.repo_path.to_string_lossy().into_owned(),
            base_branch: self.base_branch.clone(),
            base_commit: self.worktree.as_ref().map(|w| w.base_commit.clone()),
            merge_commit: self.merge_commit.clone(),
            timeline: self
                .timeline
                .iter()
                .map(|e| PersistedTimelineEntry {
                    id: e.id,
                    timestamp_ms: e.timestamp_ms,
                    attempt: e.attempt,
                    kind: e.kind.as_str().to_string(),
                    title: e.title.clone(),
                    detail: e.detail.clone(),
                    passed: e.passed,
                })
                .collect(),
            check_runs: self
                .check_runs
                .iter()
                .map(|c| PersistedCheckRun {
                    attempt: c.attempt,
                    command: c.command.clone(),
                    passed: c.passed,
                    exit_code: c.exit_code,
                    duration_ms: c.duration_ms,
                    stdout: c.stdout.clone(),
                    stderr: c.stderr.clone(),
                })
                .collect(),
            diff_files: self
                .diff
                .files
                .iter()
                .map(|f| PersistedFileDiffStat {
                    path: f.path.clone(),
                    kind: match f.kind {
                        FileChangeKind::Added => "added",
                        FileChangeKind::Modified => "modified",
                        FileChangeKind::Deleted => "deleted",
                        FileChangeKind::Renamed => "renamed",
                    }
                    .to_string(),
                    additions: f.additions,
                    deletions: f.deletions,
                })
                .collect(),
            total_additions: self.diff.total_additions,
            total_deletions: self.diff.total_deletions,
            unified_diff: self.diff.unified_diff.clone(),
            review_summary: self.review_summary.clone(),
            created_at_ms: self.created_at_ms,
            updated_at_ms: self.updated_at_ms,
        }
    }

    pub fn from_persisted(p: PersistedTask) -> Self {
        let worktree = match (p.branch_name, p.worktree_path, p.base_commit) {
            (Some(branch_name), Some(worktree_path), Some(base_commit)) => Some(WorktreeHandle {
                repo_path: PathBuf::from(&p.repo_path),
                worktree_path: PathBuf::from(worktree_path),
                branch_name,
                base_branch: p.base_branch.clone(),
                base_commit,
            }),
            _ => None,
        };
        let status = TaskStatus::from_persisted(&p.status, p.status_detail.as_deref(), p.attempt);
        let worker_adapter_id = if p.worker_adapter_id.is_empty() {
            p.adapter_id.clone()
        } else {
            p.worker_adapter_id
        };
        let reviewer_adapter_id = if p.reviewer_adapter_id.is_empty() {
            p.adapter_id.clone()
        } else {
            p.reviewer_adapter_id
        };
        Self {
            id: p.id,
            project_id: p.project_id,
            title: p.title,
            prompt: p.prompt,
            check_command: p.check_command,
            adapter_id: p.adapter_id,
            worker_adapter_id,
            reviewer_adapter_id,
            depends_on: p.depends_on,
            status,
            attempt: p.attempt,
            max_attempts: p.max_attempts,
            worktree,
            repo_path: PathBuf::from(p.repo_path),
            base_branch: p.base_branch,
            merge_commit: p.merge_commit,
            timeline: p
                .timeline
                .into_iter()
                .map(|e| TimelineEntry {
                    id: e.id,
                    timestamp_ms: e.timestamp_ms,
                    attempt: e.attempt,
                    kind: TimelineKind::from_persisted(&e.kind),
                    title: e.title,
                    detail: e.detail,
                    passed: e.passed,
                })
                .collect(),
            check_runs: p
                .check_runs
                .into_iter()
                .map(|c| CheckRunRecord {
                    attempt: c.attempt,
                    command: c.command,
                    passed: c.passed,
                    exit_code: c.exit_code,
                    duration_ms: c.duration_ms,
                    stdout: c.stdout,
                    stderr: c.stderr,
                })
                .collect(),
            diff: WorkspaceDiff {
                files: p
                    .diff_files
                    .into_iter()
                    .map(|f| FileDiffStat {
                        path: f.path,
                        kind: match f.kind.as_str() {
                            "added" => FileChangeKind::Added,
                            "deleted" => FileChangeKind::Deleted,
                            "renamed" => FileChangeKind::Renamed,
                            _ => FileChangeKind::Modified,
                        },
                        additions: f.additions,
                        deletions: f.deletions,
                    })
                    .collect(),
                total_additions: p.total_additions,
                total_deletions: p.total_deletions,
                unified_diff: p.unified_diff,
            },
            review_summary: p.review_summary,
            created_at_ms: p.created_at_ms,
            updated_at_ms: p.updated_at_ms,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FleetSummary {
    pub total: usize,
    pub running: usize,
    pub queued: usize,
    pub waiting: usize,
    pub paused: usize,
    pub awaiting_approval: usize,
    pub merged: usize,
    pub finished_other: usize,
}

impl FleetSummary {
    pub fn from_tasks(tasks: &[TaskRecord]) -> Self {
        let mut s = Self {
            total: tasks.len(),
            ..Self::default()
        };
        for t in tasks {
            match t.status {
                TaskStatus::Queued => s.queued += 1,
                TaskStatus::WaitingForDependency { .. } => s.waiting += 1,
                TaskStatus::CreatingWorktree
                | TaskStatus::WorkerRunning { .. }
                | TaskStatus::ChecksRunning { .. }
                | TaskStatus::ReviewerRunning { .. }
                | TaskStatus::Merging => s.running += 1,
                TaskStatus::Paused { .. } => s.paused += 1,
                TaskStatus::AwaitingApproval => s.awaiting_approval += 1,
                TaskStatus::Merged { .. } => s.merged += 1,
                TaskStatus::Rejected
                | TaskStatus::AwaitingReply
                | TaskStatus::Cancelled
                | TaskStatus::Failed { .. }
                | TaskStatus::Interrupted { .. } => s.finished_other += 1,
            }
        }
        s
    }
}

#[derive(Debug, Clone)]
pub enum OrchestratorEvent {
    TaskSnapshot(Box<TaskRecord>),
    Toast { message: String, is_error: bool },
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
