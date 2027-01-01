use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use cpui_agent_persistence::{
    JsonFileStore, PersistedAgentProfile, PersistedNativeAgentConfig, PersistedProject,
    PersistedWorkspace, SCHEMA_VERSION, WorkspaceSettings,
};
use cpui_agent_runtime::{
    AdapterRegistry, AgentAdapter, AgentEvent, AgentRole, AgentTurnRequest, CheckEvidence,
    ExecutionControl, NATIVE_AGENT_ID, NativeAgentConfig, ReviewOutcome, RuntimeError,
};
use cpui_agent_workspace::{WorkspaceService, WorktreeHandle};
use thiserror::Error;

use crate::model::{
    CheckRunRecord, NewTaskRequest, OrchestratorEvent, RetryPolicy, TaskRecord, TaskStatus,
    TimelineKind, now_ms,
};

#[derive(Debug, Error)]
pub enum OrchestratorError {
    #[error("task not found: {0}")]
    TaskNotFound(String),
    #[error("invalid task state `{status}` for action `{action}`")]
    InvalidState {
        status: &'static str,
        action: &'static str,
    },
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("missing worktree for task: {0}")]
    MissingWorktree(String),
    #[error("workspace error: {0}")]
    Workspace(#[from] cpui_agent_workspace::WorkspaceError),
}

// Bind inference to the model selected at send time, including while queued.
// The only reviewer path left belongs to the isolated demonstration fixtures.
struct BoundTask {
    request: NewTaskRequest,
    worker: Arc<dyn AgentAdapter>,
    demo_reviewer: Option<Arc<dyn AgentAdapter>>,
}

impl BoundTask {
    fn native(&self) -> bool {
        self.demo_reviewer.is_none()
    }
}

pub struct OrchestratorConfig {
    pub worktrees_root: PathBuf,
    pub retry_policy: RetryPolicy,
    pub adapters: AdapterRegistry,
    pub max_concurrency: usize,
    pub workspace: Arc<dyn WorkspaceService>,
    pub store: Option<Arc<JsonFileStore>>,
}

#[derive(Default)]
struct WorkspaceMeta {
    projects: Vec<PersistedProject>,
    selected_project_id: Option<String>,
    settings: WorkspaceSettings,
    agent_profiles: Vec<PersistedAgentProfile>,
    native_agent: PersistedNativeAgentConfig,
}

struct SchedulerState {
    running: usize,
    limit: usize,
}

struct SlotGuard {
    scheduler: Arc<(Mutex<SchedulerState>, Condvar)>,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.scheduler;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.running = state.running.saturating_sub(1);
        cvar.notify_all();
    }
}

type WakeFn = Arc<dyn Fn() + Send + Sync>;

struct Inner {
    config: OrchestratorConfig,
    adapters: RwLock<AdapterRegistry>,
    tasks: Mutex<HashMap<String, TaskRecord>>,
    task_order: Mutex<Vec<String>>,
    controls: Mutex<HashMap<String, ExecutionControl>>,
    next_seq: Mutex<u64>,
    event_tx: Mutex<Sender<OrchestratorEvent>>,
    wake: Mutex<Option<WakeFn>>,
    meta: Mutex<WorkspaceMeta>,
    save_lock: Mutex<()>,
    scheduler: Arc<(Mutex<SchedulerState>, Condvar)>,
    dep_notify: Arc<(Mutex<u64>, Condvar)>,
}

#[derive(Clone)]
pub struct Orchestrator {
    inner: Arc<Inner>,
}

impl Orchestrator {
    pub fn new(config: OrchestratorConfig, event_tx: Sender<OrchestratorEvent>) -> Self {
        Self::with_initial_workspace(config, event_tx, None)
    }

    pub fn with_initial_workspace(
        config: OrchestratorConfig,
        event_tx: Sender<OrchestratorEvent>,
        initial: Option<PersistedWorkspace>,
    ) -> Self {
        let mut tasks_map = HashMap::new();
        let mut order = Vec::new();
        let mut max_seq = 0u64;
        let mut meta = WorkspaceMeta::default();
        let mut limit = config.max_concurrency.clamp(1, 8);

        if let Some(ws) = initial {
            limit = ws.settings.max_concurrency.clamp(1, 8);
            meta.projects = ws.projects;
            meta.selected_project_id = ws.selected_project_id;
            meta.settings = ws.settings;
            meta.settings.max_concurrency = limit;
            meta.agent_profiles = ws.agent_profiles;
            meta.native_agent = ws.native_agent;
            for pt in ws.tasks {
                if let Some(num) = pt
                    .id
                    .strip_prefix("task-")
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    max_seq = max_seq.max(num);
                }
                let record = TaskRecord::from_persisted(pt);
                order.push(record.id.clone());
                tasks_map.insert(record.id.clone(), record);
            }
        } else {
            meta.settings.max_concurrency = limit;
        }

        let adapters = RwLock::new(config.adapters.clone());

        Self {
            inner: Arc::new(Inner {
                config,
                adapters,
                tasks: Mutex::new(tasks_map),
                task_order: Mutex::new(order),
                controls: Mutex::new(HashMap::new()),
                next_seq: Mutex::new(max_seq + 1),
                event_tx: Mutex::new(event_tx),
                wake: Mutex::new(None),
                meta: Mutex::new(meta),
                save_lock: Mutex::new(()),
                scheduler: Arc::new((
                    Mutex::new(SchedulerState { running: 0, limit }),
                    Condvar::new(),
                )),
                dep_notify: Arc::new((Mutex::new(0), Condvar::new())),
            }),
        }
    }

    pub fn set_wake_callback(&self, wake: WakeFn) {
        let mut guard = self.inner.wake.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(wake);
    }

    pub fn sync_native_agent(
        &self,
        runtime_config: &NativeAgentConfig,
        persisted: PersistedNativeAgentConfig,
    ) {
        {
            let mut reg = self
                .inner
                .adapters
                .write()
                .unwrap_or_else(|e| e.into_inner());
            reg.sync_native_agent(runtime_config);
        }
        {
            let mut meta = self.inner.meta.lock().unwrap_or_else(|e| e.into_inner());
            meta.native_agent = persisted;
        }
        self.persist_all();
    }

    pub fn native_agent_config(&self) -> PersistedNativeAgentConfig {
        self.inner
            .meta
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .native_agent
            .clone()
    }

    pub fn max_concurrency(&self) -> usize {
        let (lock, _) = &*self.inner.scheduler;
        lock.lock().unwrap_or_else(|e| e.into_inner()).limit
    }

    pub fn set_max_concurrency(&self, limit: usize) {
        let clamped = limit.clamp(1, 8);
        {
            let (lock, cvar) = &*self.inner.scheduler;
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            state.limit = clamped;
            cvar.notify_all();
        }
        {
            let mut meta = self.inner.meta.lock().unwrap_or_else(|e| e.into_inner());
            meta.settings.max_concurrency = clamped;
        }
        self.persist_all();
    }

    pub fn sync_workspace_meta(
        &self,
        projects: Vec<PersistedProject>,
        selected_project_id: Option<String>,
        mut settings: WorkspaceSettings,
    ) {
        let clamped = settings.max_concurrency.clamp(1, 8);
        settings.max_concurrency = clamped;
        {
            let (lock, cvar) = &*self.inner.scheduler;
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            state.limit = clamped;
            cvar.notify_all();
        }
        {
            let mut meta = self.inner.meta.lock().unwrap_or_else(|e| e.into_inner());
            meta.projects = projects;
            meta.selected_project_id = selected_project_id;
            meta.settings = settings;
        }
        self.persist_all();
    }

    pub fn list_tasks(&self) -> Vec<TaskRecord> {
        let order = self
            .inner
            .task_order
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
        order
            .iter()
            .filter_map(|id| tasks.get(id).cloned())
            .collect()
    }

    pub fn get_task(&self, task_id: &str) -> Option<TaskRecord> {
        let tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
        tasks.get(task_id).cloned()
    }

    fn bind(&self, request: NewTaskRequest) -> Result<BoundTask, OrchestratorError> {
        let registry = self
            .inner
            .adapters
            .read()
            .unwrap_or_else(|e| e.into_inner());
        let retired =
            || OrchestratorError::InvalidInput("Archived agent. Start a new Yi chat.".into());
        let worker = registry
            .resolve(request.worker_adapter_id.as_deref())
            .ok_or_else(retired)?;
        let demo_reviewer = if worker.id() == NATIVE_AGENT_ID {
            if request
                .reviewer_adapter_id
                .as_deref()
                .is_some_and(|id| id != NATIVE_AGENT_ID && !id.is_empty())
            {
                return Err(retired());
            }
            None
        } else {
            let reviewer = registry
                .resolve(Some(
                    request
                        .reviewer_adapter_id
                        .as_deref()
                        .unwrap_or("scripted-mvp"),
                ))
                .ok_or_else(retired)?;
            if reviewer.id() == NATIVE_AGENT_ID {
                return Err(retired());
            }
            Some(reviewer)
        };
        Ok(BoundTask {
            request,
            worker,
            demo_reviewer,
        })
    }

    fn bind_existing(&self, task_id: &str) -> Result<BoundTask, OrchestratorError> {
        let task = self
            .get_task(task_id)
            .ok_or_else(|| OrchestratorError::TaskNotFound(task_id.to_string()))?;
        self.bind(NewTaskRequest {
            project_id: task.project_id,
            repo_path: task.repo_path,
            base_branch: task.base_branch,
            title: task.title,
            prompt: task.prompt,
            check_command: task.check_command,
            worker_adapter_id: Some(task.worker_adapter_id),
            reviewer_adapter_id: Some(task.reviewer_adapter_id),
            depends_on: task.depends_on,
        })
    }

    pub fn start_task(&self, req: NewTaskRequest) -> Result<String, OrchestratorError> {
        let bound = self.bind(req)?;
        let req = &bound.request;
        let task_id = {
            let mut seq = self
                .inner
                .next_seq
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let id = format!("task-{:03}", *seq);
            *seq += 1;
            id
        };

        let worker_adapter_id = bound.worker.id().to_string();
        let reviewer_adapter_id = bound
            .demo_reviewer
            .as_ref()
            .map_or(NATIVE_AGENT_ID, |a| a.id())
            .to_string();
        let depends_on = req
            .depends_on
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let now = now_ms();
        let initial_status = match &depends_on {
            Some(dep) => TaskStatus::WaitingForDependency {
                dependency_id: dep.clone(),
            },
            None => TaskStatus::Queued,
        };

        let mut record = TaskRecord {
            id: task_id.clone(),
            project_id: req.project_id.clone(),
            title: req.title.clone(),
            prompt: req.prompt.clone(),
            check_command: req.check_command.clone(),
            adapter_id: worker_adapter_id.clone(),
            worker_adapter_id: worker_adapter_id.clone(),
            reviewer_adapter_id: reviewer_adapter_id.clone(),
            depends_on: depends_on.clone(),
            status: initial_status,
            attempt: 0,
            max_attempts: self.inner.config.retry_policy.max_worker_attempts.max(1),
            worktree: None,
            repo_path: req.repo_path.clone(),
            base_branch: req.base_branch.clone(),
            merge_commit: None,
            timeline: Vec::new(),
            check_runs: Vec::new(),
            diff: Default::default(),
            review_summary: None,
            created_at_ms: now,
            updated_at_ms: now,
        };

        let dep_note = depends_on
            .as_deref()
            .map(|d| format!("; waiting on `{d}` merge"))
            .unwrap_or_default();
        record.push_timeline(
            0,
            TimelineKind::System,
            if depends_on.is_some() {
                "Task waiting on dependency"
            } else {
                "Task queued"
            },
            if bound.native(){req.repo_path.display().to_string()} else {
                format!("Worker `{worker_adapter_id}`, reviewer `{reviewer_adapter_id}` on `{}` (base `{}`){dep_note}.", req.repo_path.display(), req.base_branch)
            },
            None,
        );

        let control = ExecutionControl::new();
        {
            let mut tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
            tasks.insert(task_id.clone(), record.clone());
        }
        {
            let mut order = self
                .inner
                .task_order
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            order.push(task_id.clone());
        }
        {
            let mut controls = self
                .inner
                .controls
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            controls.insert(task_id.clone(), control.clone());
        }

        self.emit_snapshot(&record);
        self.persist_all();

        let orch = self.clone();
        let tid = task_id.clone();
        thread::spawn(move || {
            orch.run_task_thread(&tid, bound, control, None, 1, None);
        });

        Ok(task_id)
    }

    pub fn pause_task(&self, task_id: &str) -> Result<(), OrchestratorError> {
        let control = self
            .inner
            .controls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(task_id)
            .cloned()
            .ok_or_else(|| OrchestratorError::TaskNotFound(task_id.to_string()))?;
        control.pause();
        Ok(())
    }

    pub fn resume_task(&self, task_id: &str) -> Result<(), OrchestratorError> {
        let control = self
            .inner
            .controls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(task_id)
            .cloned()
            .ok_or_else(|| OrchestratorError::TaskNotFound(task_id.to_string()))?;
        control.resume();
        Ok(())
    }

    pub fn pause_all(&self) -> usize {
        let ids: Vec<String> = {
            let tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
            tasks
                .values()
                .filter(|t| t.status.is_running() && !matches!(t.status, TaskStatus::Merging))
                .map(|t| t.id.clone())
                .collect()
        };
        let mut count = 0usize;
        for id in ids {
            if self.pause_task(&id).is_ok() {
                count += 1;
            }
        }
        count
    }

    pub fn resume_all(&self) -> usize {
        let ids: Vec<String> = {
            let tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
            tasks
                .values()
                .filter(|t| matches!(t.status, TaskStatus::Paused { .. }))
                .map(|t| t.id.clone())
                .collect()
        };
        let mut count = 0usize;
        for id in ids {
            if self.resume_task(&id).is_ok() {
                count += 1;
            }
        }
        count
    }

    pub fn cancel_task(&self, task_id: &str) -> Result<(), OrchestratorError> {
        let control = self
            .inner
            .controls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(task_id)
            .cloned()
            .ok_or_else(|| OrchestratorError::TaskNotFound(task_id.to_string()))?;
        control.cancel();
        Ok(())
    }

    pub fn request_repair(
        &self,
        task_id: &str,
        instructions: String,
    ) -> Result<(), OrchestratorError> {
        let trimmed = instructions.trim().to_string();
        if trimmed.is_empty() {
            return Err(OrchestratorError::InvalidInput(
                "Repair instructions cannot be empty.".to_string(),
            ));
        }

        let bound = self.bind_existing(task_id)?;
        let (handle, next_attempt) = {
            let mut tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
            let task = tasks
                .get_mut(task_id)
                .ok_or_else(|| OrchestratorError::TaskNotFound(task_id.to_string()))?;
            let allowed = matches!(
                task.status,
                TaskStatus::AwaitingApproval
                    | TaskStatus::AwaitingReply
                    | TaskStatus::Failed { .. }
            );
            if !allowed {
                return Err(OrchestratorError::InvalidState {
                    status: task.status.label(),
                    action: "request_repair",
                });
            }
            let handle = task
                .worktree
                .clone()
                .filter(|w| w.worktree_path.exists())
                .ok_or_else(|| OrchestratorError::MissingWorktree(task_id.to_string()))?;

            let next_attempt = task.attempt + 1;
            task.max_attempts = task.max_attempts.max(next_attempt);
            task.status = TaskStatus::Queued;
            task.push_timeline(
                next_attempt,
                TimelineKind::Approval,
                "Human requested targeted repair",
                trimmed.clone(),
                None,
            );
            let snap = task.clone();
            drop(tasks);
            self.emit_snapshot(&snap);
            (handle, next_attempt)
        };

        let control = ExecutionControl::new();
        {
            let mut controls = self
                .inner
                .controls
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            controls.insert(task_id.to_string(), control.clone());
        }
        self.persist_all();

        let orch = self.clone();
        let tid = task_id.to_string();
        thread::spawn(move || {
            orch.run_task_thread(
                &tid,
                bound,
                control,
                Some(handle),
                next_attempt,
                Some(trimmed),
            );
        });

        Ok(())
    }

    pub fn resume_interrupted_task(&self, task_id: &str) -> Result<(), OrchestratorError> {
        let bound = self.bind_existing(task_id)?;
        let (existing_wt, start_attempt) = {
            let mut tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
            let task = tasks
                .get_mut(task_id)
                .ok_or_else(|| OrchestratorError::TaskNotFound(task_id.to_string()))?;
            if !matches!(task.status, TaskStatus::Interrupted { .. }) {
                return Err(OrchestratorError::InvalidState {
                    status: task.status.label(),
                    action: "resume_interrupted_task",
                });
            }
            let start_attempt = (task.attempt + 1).max(1);
            task.max_attempts = task.max_attempts.max(start_attempt);
            let existing_wt = task.worktree.clone().filter(|w| w.worktree_path.exists());
            task.status = match &task.depends_on {
                Some(dep) => TaskStatus::WaitingForDependency {
                    dependency_id: dep.clone(),
                },
                None => TaskStatus::Queued,
            };
            task.push_timeline(
                start_attempt,
                TimelineKind::System,
                "Resuming interrupted session",
                if existing_wt.is_some() {
                    "Reusing existing isolated worktree from previous session."
                } else {
                    "Creating a fresh isolated worktree to resume execution."
                },
                None,
            );
            let snap = task.clone();
            drop(tasks);
            self.emit_snapshot(&snap);
            (existing_wt, start_attempt)
        };

        let control = ExecutionControl::new();
        {
            let mut controls = self
                .inner
                .controls
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            controls.insert(task_id.to_string(), control.clone());
        }
        self.persist_all();

        let orch = self.clone();
        let tid = task_id.to_string();
        thread::spawn(move || {
            orch.run_task_thread(&tid, bound, control, existing_wt, start_attempt, None);
        });

        Ok(())
    }

    pub fn approve_and_merge(&self, task_id: &str) -> Result<(), OrchestratorError> {
        let (handle, title) = {
            let mut tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
            let task = tasks
                .get_mut(task_id)
                .ok_or_else(|| OrchestratorError::TaskNotFound(task_id.to_string()))?;
            if task.status != TaskStatus::AwaitingApproval {
                return Err(OrchestratorError::InvalidState {
                    status: task.status.label(),
                    action: "approve_and_merge",
                });
            }
            let handle = task
                .worktree
                .clone()
                .ok_or_else(|| OrchestratorError::MissingWorktree(task_id.to_string()))?;
            let title = task.title.clone();
            task.status = TaskStatus::Merging;
            task.push_timeline(
                task.attempt,
                TimelineKind::Approval,
                "Approval granted",
                format!(
                    "Committing worktree changes and merging `{}` into `{}`.",
                    handle.branch_name, handle.base_branch
                ),
                Some(true),
            );
            let snap = task.clone();
            drop(tasks);
            self.emit_snapshot(&snap);
            (handle, title)
        };
        self.persist_all();

        let orch = self.clone();
        let tid = task_id.to_string();
        thread::spawn(move || {
            let commit_msg = format!("feat({tid}): {title}");
            match orch
                .inner
                .config
                .workspace
                .commit_and_merge(&handle, &commit_msg)
            {
                Ok(result) => {
                    let short = result.merge_commit.chars().take(10).collect::<String>();
                    orch.mutate_and_emit(&tid, |task| {
                        task.merge_commit = Some(result.merge_commit.clone());
                        task.status = TaskStatus::Merged {
                            merge_commit: result.merge_commit.clone(),
                        };
                        task.push_timeline(
                            task.attempt,
                            TimelineKind::Approval,
                            "Merged to base branch",
                            format!(
                                "Merged `{}` into `{}` at commit `{}` and cleaned up worktree.",
                                handle.branch_name, result.merged_into_branch, short
                            ),
                            Some(true),
                        );
                    });
                    orch.notify_dep_change();
                    orch.emit_toast(
                        format!("Merged {tid} into {}", result.merged_into_branch),
                        false,
                    );
                }
                Err(err) => {
                    let msg = err.to_string();
                    orch.mutate_and_emit(&tid, |task| {
                        task.status = TaskStatus::AwaitingApproval;
                        task.push_timeline(
                            task.attempt,
                            TimelineKind::Error,
                            "Merge failed — changes kept in worktree",
                            msg.clone(),
                            Some(false),
                        );
                    });
                    orch.emit_toast(format!("Merge failed for {tid}: {msg}"), true);
                }
            }
        });

        Ok(())
    }

    pub fn reject_task(&self, task_id: &str) -> Result<(), OrchestratorError> {
        let handle = {
            let tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
            let task = tasks
                .get(task_id)
                .ok_or_else(|| OrchestratorError::TaskNotFound(task_id.to_string()))?;
            let allowed = matches!(
                task.status,
                TaskStatus::AwaitingApproval
                    | TaskStatus::AwaitingReply
                    | TaskStatus::Failed { .. }
                    | TaskStatus::Interrupted { .. }
            );
            if !allowed {
                return Err(OrchestratorError::InvalidState {
                    status: task.status.label(),
                    action: "reject_task",
                });
            }
            task.worktree.clone()
        };

        let orch = self.clone();
        let tid = task_id.to_string();
        thread::spawn(move || {
            let mut cleanup_note = "Rejected by user; no worktree remained.".to_string();
            if let Some(wt) = handle {
                match orch.inner.config.workspace.discard_worktree(&wt) {
                    Ok(()) => {
                        cleanup_note = format!(
                            "Rejected by user. Discarded worktree `{}` and branch `{}`; base branch untouched.",
                            wt.worktree_path.display(),
                            wt.branch_name
                        );
                    }
                    Err(err) => {
                        cleanup_note =
                            format!("Rejected by user. Warning while discarding worktree: {err}");
                    }
                }
            }
            orch.mutate_and_emit(&tid, |task| {
                task.status = TaskStatus::Rejected;
                task.push_timeline(
                    task.attempt,
                    TimelineKind::Approval,
                    "Changes rejected",
                    cleanup_note.clone(),
                    Some(false),
                );
            });
            orch.notify_dep_change();
            orch.emit_toast(format!("Rejected and discarded {tid}"), false);
        });

        Ok(())
    }

    fn run_task_thread(
        &self,
        task_id: &str,
        bound: BoundTask,
        control: ExecutionControl,
        existing_worktree: Option<WorktreeHandle>,
        start_attempt: u32,
        initial_feedback: Option<String>,
    ) {
        let outcome = self.execute_workflow(
            task_id,
            &bound,
            &control,
            existing_worktree,
            start_attempt,
            initial_feedback,
        );
        if let Err(err) = outcome {
            match err {
                WorkflowError::Cancelled(handle) => {
                    if let Some(wt) = handle {
                        let _ = self.inner.config.workspace.discard_worktree(&wt);
                    }
                    self.mutate_and_emit(task_id, |task| {
                        task.status = TaskStatus::Cancelled;
                        task.push_timeline(
                            task.attempt,
                            TimelineKind::System,
                            "Task cancelled",
                            "Execution cancelled by user and worktree discarded.",
                            None,
                        );
                    });
                    self.notify_dep_change();
                    self.emit_toast(format!("Cancelled {task_id}"), false);
                }
                WorkflowError::Failed(reason) => {
                    self.mutate_and_emit(task_id, |task| {
                        task.status = TaskStatus::Failed {
                            reason: reason.clone(),
                        };
                        task.push_timeline(
                            task.attempt,
                            TimelineKind::Error,
                            "Task failed",
                            reason.clone(),
                            Some(false),
                        );
                    });
                    self.notify_dep_change();
                    self.emit_toast(format!("Task {task_id} failed: {reason}"), true);
                }
            }
        }
        {
            let mut controls = self
                .inner
                .controls
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            // A new turn may have been submitted as soon as the reply was displayed.
            if controls
                .get(task_id)
                .is_some_and(|current| current.same_turn(&control))
            {
                controls.remove(task_id);
            }
        }
    }

    fn execute_workflow(
        &self,
        task_id: &str,
        bound: &BoundTask,
        control: &ExecutionControl,
        existing_worktree: Option<WorktreeHandle>,
        start_attempt: u32,
        initial_feedback: Option<String>,
    ) -> Result<(), WorkflowError> {
        let req = &bound.request;
        if let Some(dep_id) = &req.depends_on {
            self.wait_for_dependency(task_id, dep_id, control)?;
            self.mutate_and_emit(task_id, |task| {
                task.status = TaskStatus::Queued;
                task.push_timeline(
                    task.attempt,
                    TimelineKind::System,
                    format!("Dependency `{dep_id}` merged"),
                    "Proceeding to queue for an execution slot on the updated base branch.",
                    Some(true),
                );
            });
            self.persist_all();
        }

        let _slot = self.acquire_slot(task_id, existing_worktree.as_ref(), control)?;

        self.checkpoint_stage(
            task_id,
            "creating_worktree",
            existing_worktree.as_ref(),
            control,
        )?;

        let worktree = if let Some(wt) = existing_worktree {
            wt
        } else {
            self.mutate_and_emit(task_id, |task| {
                task.status = TaskStatus::CreatingWorktree;
                task.push_timeline(
                    0,
                    TimelineKind::System,
                    "Creating isolated Git worktree",
                    format!("Branching from `{}`.", req.base_branch),
                    None,
                );
            });

            let wt = self
                .inner
                .config
                .workspace
                .create_worktree(
                    &req.repo_path,
                    &self.inner.config.worktrees_root,
                    task_id,
                    &req.base_branch,
                )
                .map_err(|e| WorkflowError::Failed(e.to_string()))?;

            self.mutate_and_emit(task_id, |task| {
                task.worktree = Some(wt.clone());
                task.push_timeline(
                    0,
                    TimelineKind::System,
                    "Worktree ready",
                    format!(
                        "Branch `{}` at `{}`",
                        wt.branch_name,
                        wt.worktree_path.display()
                    ),
                    Some(true),
                );
            });
            self.persist_all();
            wt
        };

        self.run_attempts_loop(
            task_id,
            bound,
            &worktree,
            control,
            start_attempt,
            initial_feedback,
        )
    }

    fn wait_for_dependency(
        &self,
        task_id: &str,
        dep_id: &str,
        control: &ExecutionControl,
    ) -> Result<(), WorkflowError> {
        loop {
            if control.is_cancelled() {
                return Err(WorkflowError::Cancelled(None));
            }
            let dep_status = self.get_task(dep_id).map(|t| t.status);
            match dep_status {
                Some(TaskStatus::Merged { .. }) => return Ok(()),
                Some(
                    TaskStatus::Rejected
                    | TaskStatus::Cancelled
                    | TaskStatus::Failed { .. }
                    | TaskStatus::Interrupted { .. },
                ) => {
                    let status = dep_status.unwrap();
                    return Err(WorkflowError::Failed(format!(
                        "Dependency `{dep_id}` ended without merging ({}).",
                        status.label()
                    )));
                }
                None => {
                    return Err(WorkflowError::Failed(format!(
                        "Dependency `{dep_id}` was not found."
                    )));
                }
                Some(_) => {
                    let needs_update = self.get_task(task_id).is_some_and(|t| {
                        !matches!(
                            t.status,
                            TaskStatus::WaitingForDependency { ref dependency_id } if dependency_id == dep_id
                        )
                    });
                    if needs_update {
                        self.mutate_and_emit(task_id, |task| {
                            task.status = TaskStatus::WaitingForDependency {
                                dependency_id: dep_id.to_string(),
                            };
                        });
                    }
                    let (lock, cvar) = &*self.inner.dep_notify;
                    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = cvar
                        .wait_timeout(guard, Duration::from_millis(40))
                        .unwrap_or_else(|e| e.into_inner());
                }
            }
        }
    }

    fn acquire_slot(
        &self,
        task_id: &str,
        existing_wt: Option<&WorktreeHandle>,
        control: &ExecutionControl,
    ) -> Result<SlotGuard, WorkflowError> {
        let mut logged_queue = false;
        loop {
            if control.is_cancelled() {
                return Err(WorkflowError::Cancelled(existing_wt.cloned().map(Box::new)));
            }
            if control.is_paused() {
                self.checkpoint_stage(task_id, "queued", existing_wt, control)?;
                continue;
            }
            let (lock, cvar) = &*self.inner.scheduler;
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            if state.running < state.limit {
                state.running += 1;
                return Ok(SlotGuard {
                    scheduler: Arc::clone(&self.inner.scheduler),
                });
            }
            if !logged_queue {
                let running = state.running;
                let limit = state.limit;
                drop(state);
                logged_queue = true;
                self.mutate_and_emit(task_id, |task| {
                    task.status = TaskStatus::Queued;
                    task.push_timeline(
                        task.attempt,
                        TimelineKind::System,
                        "Queued for concurrency slot",
                        format!("Waiting for an execution slot ({running}/{limit} active)."),
                        None,
                    );
                });
                let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                let _ = cvar
                    .wait_timeout(guard, Duration::from_millis(40))
                    .unwrap_or_else(|e| e.into_inner());
                continue;
            }
            let _ = cvar
                .wait_timeout(state, Duration::from_millis(40))
                .unwrap_or_else(|e| e.into_inner());
        }
    }

    fn finish_native(&self, task_id: &str, attempt: u32, changes: bool) {
        self.mutate_and_emit(task_id, |task| {
            task.review_summary = None;
            task.status = if changes {
                TaskStatus::AwaitingApproval
            } else {
                TaskStatus::AwaitingReply
            };
            if changes {
                task.push_timeline(
                    attempt,
                    TimelineKind::Approval,
                    "Ready for human review — approve to merge or reject to discard",
                    String::new(),
                    None,
                );
            }
        });
    }

    fn native_context(&self, task_id: &str, request: &mut AgentTurnRequest) {
        let Some(task) = self.get_task(task_id) else {
            return;
        };
        request.changed_files = task.diff.files.iter().map(|f| f.path.clone()).collect();
        request.history = task
            .timeline
            .iter()
            .filter_map(|e| match e.kind {
                TimelineKind::WorkerMessage => Some(("assistant".into(), e.detail.clone())),
                TimelineKind::Approval if e.title == "Human requested targeted repair" => {
                    Some(("user".into(), e.detail.clone()))
                }
                _ => None,
            })
            .collect();
        if let Some(check) = task.check_runs.last() {
            request.last_check = Some(CheckEvidence {
                command: check.command.clone(),
                passed: check.passed,
                exit_code: check.exit_code,
                duration_ms: check.duration_ms,
                stdout: check.stdout.clone(),
                stderr: check.stderr.clone(),
            });
        }
    }

    fn run_attempts_loop(
        &self,
        task_id: &str,
        bound: &BoundTask,
        worktree: &WorktreeHandle,
        control: &ExecutionControl,
        start_attempt: u32,
        initial_feedback: Option<String>,
    ) -> Result<(), WorkflowError> {
        let req = &bound.request;
        let worker_adapter = &bound.worker;
        let max_attempts = self
            .get_task(task_id)
            .map(|t| t.max_attempts)
            .unwrap_or_else(|| self.inner.config.retry_policy.max_worker_attempts.max(1))
            .max(start_attempt);
        let mut review_feedback = initial_feedback;

        for attempt in start_attempt..=max_attempts {
            self.checkpoint_stage(task_id, "worker", Some(worktree), control)?;

            // Worker turn.
            self.mutate_and_emit(task_id, |task| {
                task.attempt = attempt;
                task.status = TaskStatus::WorkerRunning { attempt };
            });

            let mut worker_req = AgentTurnRequest {
                history: Vec::new(),
                task_id: task_id.to_string(),
                task_title: req.title.clone(),
                prompt: req.prompt.clone(),
                role: AgentRole::Worker,
                attempt,
                worktree_path: worktree.worktree_path.clone(),
                changed_files: Vec::new(),
                unified_diff: String::new(),
                last_check: None,
                review_feedback: review_feedback.clone(),
            };

            if bound.native() {
                self.native_context(task_id, &mut worker_req);
            }
            let resume_status = TaskStatus::WorkerRunning { attempt };
            let mut emit_worker = |ev: AgentEvent| {
                self.record_agent_event(task_id, attempt, &resume_status, ev);
            };
            worker_adapter
                .run_turn(&worker_req, control, &mut emit_worker)
                .map_err(|e| map_runtime_err(e, Some(worktree)))?;

            // Inspect real worktree diff.
            let diff = self
                .inner
                .config
                .workspace
                .inspect_diff(worktree)
                .map_err(|e| WorkflowError::Failed(e.to_string()))?;
            let changed_files: Vec<String> = diff.files.iter().map(|f| f.path.clone()).collect();
            self.mutate_and_emit(task_id, |task| {
                task.diff = diff.clone();
            });
            self.persist_all();

            self.checkpoint_stage(task_id, "checks", Some(worktree), control)?;
            if bound.native() && (req.check_command.trim().is_empty() || changed_files.is_empty()) {
                self.finish_native(task_id, attempt, !changed_files.is_empty());
                return Ok(());
            }

            // Run real verification command inside worktree.
            self.mutate_and_emit(task_id, |task| {
                task.status = TaskStatus::ChecksRunning { attempt };
                task.push_timeline(
                    attempt,
                    TimelineKind::CheckRun,
                    format!("Running checks (attempt {attempt})"),
                    req.check_command.clone(),
                    None,
                );
            });

            let check = run_check_command(&worktree.worktree_path, &req.check_command)
                .map_err(|e| WorkflowError::Failed(e.to_string()))?;
            let check_record = CheckRunRecord {
                attempt,
                command: check.command.clone(),
                passed: check.passed,
                exit_code: check.exit_code,
                duration_ms: check.duration_ms,
                stdout: check.stdout.clone(),
                stderr: check.stderr.clone(),
            };
            let check_detail = format_check_detail(&check);
            self.mutate_and_emit(task_id, |task| {
                task.check_runs.push(check_record.clone());
                task.push_timeline(
                    attempt,
                    TimelineKind::CheckRun,
                    if check.passed {
                        format!(
                            "Checks PASSED (attempt {attempt}, {} ms)",
                            check.duration_ms
                        )
                    } else {
                        format!(
                            "Checks FAILED (attempt {attempt}, exit {})",
                            check.exit_code
                        )
                    },
                    check_detail,
                    Some(check.passed),
                );
            });
            self.persist_all();

            let Some(reviewer_adapter) = &bound.demo_reviewer else {
                self.checkpoint_stage(task_id, "checks", Some(worktree), control)?;
                if check.passed {
                    self.finish_native(task_id, attempt, true);
                    return Ok(());
                }
                if attempt >= max_attempts {
                    return Err(WorkflowError::Failed("Verification failed".into()));
                }
                review_feedback=Some("The configured check failed. Inspect last_check, fix the failure and verify the change.".into());
                continue;
            };
            self.checkpoint_stage(task_id, "reviewer", Some(worktree), control)?;

            // Reviewer turn.
            self.mutate_and_emit(task_id, |task| {
                task.status = TaskStatus::ReviewerRunning { attempt };
            });

            let reviewer_req = AgentTurnRequest {
                history: Vec::new(),
                task_id: task_id.to_string(),
                task_title: req.title.clone(),
                prompt: req.prompt.clone(),
                role: AgentRole::Reviewer,
                attempt,
                worktree_path: worktree.worktree_path.clone(),
                changed_files,
                unified_diff: diff.unified_diff.clone(),
                last_check: Some(check),
                review_feedback: review_feedback.clone(),
            };
            let rev_resume_status = TaskStatus::ReviewerRunning { attempt };
            let mut emit_reviewer = |ev: AgentEvent| {
                self.record_agent_event(task_id, attempt, &rev_resume_status, ev);
            };
            let review_res = reviewer_adapter
                .run_turn(&reviewer_req, control, &mut emit_reviewer)
                .map_err(|e| map_runtime_err(e, Some(worktree)))?;

            match review_res.review_outcome {
                Some(ReviewOutcome::Approved { summary }) => {
                    let final_diff = self
                        .inner
                        .config
                        .workspace
                        .inspect_diff(worktree)
                        .unwrap_or(diff);
                    self.mutate_and_emit(task_id, |task| {
                        task.diff = final_diff;
                        task.review_summary = Some(summary.clone());
                        task.status = TaskStatus::AwaitingApproval;
                        task.push_timeline(
                            attempt,
                            TimelineKind::Approval,
                            "Ready for human review — approve to merge or reject to discard",
                            summary,
                            Some(true),
                        );
                    });
                    self.emit_toast(format!("Task {task_id} is ready for approval"), false);
                    return Ok(());
                }
                Some(ReviewOutcome::ChangesRequested {
                    summary,
                    targeted_instructions,
                }) => {
                    review_feedback = Some(targeted_instructions.clone());
                    self.mutate_and_emit(task_id, |task| {
                        task.review_summary = Some(summary.clone());
                        if attempt < max_attempts {
                            task.push_timeline(
                                attempt,
                                TimelineKind::ReviewVerdict,
                                format!(
                                    "Reviewer requested targeted repair — retrying (attempt {})",
                                    attempt + 1
                                ),
                                targeted_instructions,
                                Some(false),
                            );
                        }
                    });
                    if attempt >= max_attempts {
                        return Err(WorkflowError::Failed(format!(
                            "Exhausted {max_attempts} attempt(s). Last review: {summary}"
                        )));
                    }
                }
                None => {
                    return Err(WorkflowError::Failed(
                        "Reviewer adapter did not submit a ReviewOutcome".to_string(),
                    ));
                }
            }
        }

        Err(WorkflowError::Failed(format!(
            "Exhausted {max_attempts} attempt(s) without approval"
        )))
    }

    fn checkpoint_stage(
        &self,
        task_id: &str,
        stage_name: &str,
        worktree: Option<&WorktreeHandle>,
        control: &ExecutionControl,
    ) -> Result<(), WorkflowError> {
        let mut resume_status: Option<TaskStatus> = None;
        let mut emit = |ev: AgentEvent| match ev {
            AgentEvent::Paused => {
                self.mutate_and_emit(task_id, |task| {
                    resume_status = Some(task.status.clone());
                    task.status = TaskStatus::Paused {
                        resume_stage: stage_name.to_string(),
                    };
                    task.push_timeline(
                        task.attempt,
                        TimelineKind::System,
                        "Task paused",
                        format!("Paused at stage `{stage_name}`."),
                        None,
                    );
                });
                self.persist_all();
            }
            AgentEvent::Resumed => {
                self.mutate_and_emit(task_id, |task| {
                    if let Some(prev) = resume_status.take() {
                        task.status = prev;
                    }
                    task.push_timeline(
                        task.attempt,
                        TimelineKind::System,
                        "Task resumed",
                        format!("Resumed at stage `{stage_name}`."),
                        None,
                    );
                });
                self.persist_all();
            }
            _ => {}
        };
        control
            .checkpoint(&mut emit)
            .map_err(|e| map_runtime_err(e, worktree))
    }

    fn record_agent_event(
        &self,
        task_id: &str,
        attempt: u32,
        resume_status: &TaskStatus,
        event: AgentEvent,
    ) {
        self.mutate_and_emit(task_id, |task| match event {
            AgentEvent::TurnStarted {
                role,
                attempt,
                adapter_id,
            } => {
                task.push_timeline(
                    attempt,
                    TimelineKind::System,
                    format!("{role} turn started (attempt {attempt})"),
                    format!("Adapter: {adapter_id}"),
                    None,
                );
            }
            AgentEvent::AssistantMessage { role, content } => {
                let kind = match role {
                    AgentRole::Worker => TimelineKind::WorkerMessage,
                    AgentRole::Reviewer => TimelineKind::ReviewerMessage,
                };
                task.push_timeline(attempt, kind, format!("{role} message"), content, None);
            }
            AgentEvent::ToolExecutionStart {
                role,
                tool_name,
                arguments_summary,
                ..
            } => {
                task.push_timeline(
                    attempt,
                    TimelineKind::ToolCall,
                    format!("{role} tool start: {tool_name}"),
                    arguments_summary,
                    None,
                );
            }
            AgentEvent::ToolExecutionEnd {
                role,
                tool_name,
                success,
                output_summary,
                ..
            } => {
                task.push_timeline(
                    attempt,
                    TimelineKind::ToolCall,
                    format!("{role} tool end: {tool_name}"),
                    output_summary,
                    Some(success),
                );
            }
            AgentEvent::ReviewSubmitted { outcome } => match outcome {
                ReviewOutcome::Approved { summary } => {
                    task.push_timeline(
                        attempt,
                        TimelineKind::ReviewVerdict,
                        "Review verdict: Approved",
                        summary,
                        Some(true),
                    );
                }
                ReviewOutcome::ChangesRequested {
                    summary,
                    targeted_instructions,
                } => {
                    task.push_timeline(
                        attempt,
                        TimelineKind::ReviewVerdict,
                        "Review verdict: Changes Requested",
                        format!("{summary}\nNext step: {targeted_instructions}"),
                        Some(false),
                    );
                }
            },
            AgentEvent::Paused => {
                task.status = TaskStatus::Paused {
                    resume_stage: resume_status.label().to_string(),
                };
                task.push_timeline(
                    attempt,
                    TimelineKind::System,
                    "Task paused",
                    format!("Paused during `{}`.", resume_status.label()),
                    None,
                );
            }
            AgentEvent::Resumed => {
                task.status = resume_status.clone();
                task.push_timeline(
                    attempt,
                    TimelineKind::System,
                    "Task resumed",
                    format!("Resumed `{}`.", resume_status.label()),
                    None,
                );
            }
            AgentEvent::TurnFinished { role, summary } => {
                task.push_timeline(
                    attempt,
                    TimelineKind::System,
                    format!("{role} turn finished"),
                    summary,
                    Some(true),
                );
            }
            AgentEvent::TurnFailed { role, error } => {
                task.push_timeline(
                    attempt,
                    TimelineKind::Error,
                    format!("{role} turn failed"),
                    error,
                    Some(false),
                );
            }
        });
    }

    fn mutate_and_emit(&self, task_id: &str, f: impl FnOnce(&mut TaskRecord)) {
        let snap = {
            let mut tasks = self.inner.tasks.lock().unwrap_or_else(|e| e.into_inner());
            let Some(task) = tasks.get_mut(task_id) else {
                return;
            };
            f(task);
            task.clone()
        };
        // A user may close the window as soon as the reply appears. Publish
        // every settled state to disk before waking the desktop, with no task
        // lock held during I/O. No later cleanup write should race a restart.
        if !snap.status.is_active() {
            self.persist_all();
            if self.get_task(task_id).is_none_or(|current| {
                current.status != snap.status || current.attempt != snap.attempt
            }) {
                return;
            }
        }
        self.emit_snapshot(&snap);
    }

    fn notify_dep_change(&self) {
        let (lock, cvar) = &*self.inner.dep_notify;
        let mut epoch = lock.lock().unwrap_or_else(|e| e.into_inner());
        *epoch = epoch.wrapping_add(1);
        cvar.notify_all();
    }

    fn emit_snapshot(&self, record: &TaskRecord) {
        let _ = self
            .inner
            .event_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(OrchestratorEvent::TaskSnapshot(Box::new(record.clone())));
        self.wake();
    }

    fn emit_toast(&self, message: String, is_error: bool) {
        let _ = self
            .inner
            .event_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(OrchestratorEvent::Toast { message, is_error });
        self.wake();
    }

    fn wake(&self) {
        if let Some(cb) = self
            .inner
            .wake
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            cb();
        }
    }

    fn persist_all(&self) {
        let Some(store) = &self.inner.config.store else {
            return;
        };
        // Take the snapshot and publish it in order. A slower older snapshot
        // must not replace a later one after two sessions finish together.
        let _save = self
            .inner
            .save_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let meta = self.inner.meta.lock().unwrap_or_else(|e| e.into_inner());
        let tasks = self
            .list_tasks()
            .into_iter()
            .map(|t| t.to_persisted())
            .collect();
        let ws = PersistedWorkspace {
            schema_version: SCHEMA_VERSION,
            projects: meta.projects.clone(),
            selected_project_id: meta.selected_project_id.clone(),
            tasks,
            settings: meta.settings.clone(),
            agent_profiles: meta.agent_profiles.clone(),
            native_agent: meta.native_agent.clone(),
        };
        drop(meta);
        let saved = store.save(&ws);
        drop(_save);
        if let Err(error) = saved {
            self.emit_toast(format!("Workspace save failed: {error}"), true);
        }
    }
}

enum WorkflowError {
    Cancelled(Option<Box<WorktreeHandle>>),
    Failed(String),
}

fn map_runtime_err(err: RuntimeError, worktree: Option<&WorktreeHandle>) -> WorkflowError {
    match err {
        RuntimeError::Cancelled => WorkflowError::Cancelled(worktree.cloned().map(Box::new)),
        other => WorkflowError::Failed(other.to_string()),
    }
}

fn run_check_command(cwd: &Path, command: &str) -> Result<CheckEvidence, std::io::Error> {
    let start = Instant::now();
    #[cfg(unix)]
    let output = Command::new("sh")
        .args(["-c", command])
        .current_dir(cwd)
        .output()?;
    #[cfg(windows)]
    let output = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // cmd /S /C strips the outer quotes. Preserve inner quotes such as -p "test_*.py".
        Command::new("cmd.exe")
            .args(["/D", "/S", "/C"])
            .raw_arg(format!("\"{command}\""))
            .current_dir(cwd)
            .creation_flags(CREATE_NO_WINDOW)
            .output()?
    };
    let duration_ms = start.elapsed().as_millis() as u64;

    Ok(CheckEvidence {
        command: command.to_string(),
        passed: output.status.success(),
        exit_code: output.status.code().unwrap_or(-1),
        duration_ms,
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn format_check_detail(check: &CheckEvidence) -> String {
    let mut parts = vec![format!(
        "$ {}\nexit={} duration={}ms",
        check.command, check.exit_code, check.duration_ms
    )];
    if !check.stdout.trim().is_empty() {
        parts.push(format!("stdout:\n{}", check.stdout.trim()));
    }
    if !check.stderr.trim().is_empty() {
        parts.push(format!("stderr:\n{}", check.stderr.trim()));
    }
    parts.join("\n\n")
}
