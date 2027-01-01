use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use crate::models::Models;
use cpui::i18n::Message;
use cpui::{App, Appearance, Color, Ui, t};
use cpui_agent_orchestrator::{
    NewTaskRequest, Orchestrator, OrchestratorConfig, OrchestratorEvent, RetryPolicy, TaskRecord,
};
use cpui_agent_persistence::{JsonFileStore, PersistedProject, UiLanguage, WorkspaceSettings};
use cpui_agent_runtime::{AdapterRegistry, ModelConnection, NATIVE_AGENT_ID};
use cpui_agent_tools::{
    AiElementKind, BrowserAccessPolicy, BrowserError, BrowserPage, HttpMethod, ShellBlock,
    ShellGuardDecision, ShellPolicyMode, ShellRunOptions, ShellScope, evaluate_shell_policy,
    execute_shell_command, fetch_page, submit_form_url,
};
use cpui_agent_workspace::{
    DemoRepoFixture, GitWorkspaceManager, RepoInfo, WorkspaceError, WorkspaceService,
};

use crate::i18n;
use crate::terminal::{Context as TerminalContext, Dock};
use crate::{brand, views};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    SessionDetail,
    Models,
    AiBrowser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionFilter {
    All,
    Active,
    Review,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineFilter {
    All,
    Worker,
    Tools,
    Checks,
    Reviewer,
    Approval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    DiffReview,
    Checks,
    Workspace,
}

pub const DETAIL_TABS: [(DetailTab, &str); 3] = [
    (DetailTab::DiffReview, "pane-diff"),
    (DetailTab::Checks, "checks"),
    (DetailTab::Workspace, "pane-info"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserViewTab {
    Reader,
    Elements,
    Snapshot,
    HeadersRaw,
}

pub const BROWSER_TABS: [(BrowserViewTab, &str); 4] = [
    (BrowserViewTab::Reader, "reader"),
    (BrowserViewTab::Elements, "elements"),
    (BrowserViewTab::Snapshot, "snapshot"),
    (BrowserViewTab::HeadersRaw, "headers-raw"),
];

pub const APPEARANCE_OPTIONS: [(Appearance, &str); 3] = [
    (Appearance::System, "theme-system"),
    (Appearance::Light, "theme-light"),
    (Appearance::Dark, "theme-dark"),
];

pub const SHELL_SCOPE_OPTIONS: [(ShellScope, &str); 2] = [
    (ShellScope::SelectedWorktree, "scope-worktree"),
    (ShellScope::ProjectRoot, "scope-root"),
];

pub const SHELL_POLICY_OPTIONS: [(ShellPolicyMode, &str); 3] = [
    (ShellPolicyMode::SafeReadOnly, "policy-safe"),
    (ShellPolicyMode::WorkspaceScoped, "policy-workspace"),
    (ShellPolicyMode::Unrestricted, "policy-unrestricted"),
];

pub const HTTP_METHOD_OPTIONS: [(HttpMethod, &str); 2] =
    [(HttpMethod::Get, "GET"), (HttpMethod::Post, "POST")];

pub const BROWSER_POLICY_OPTIONS: [(BrowserAccessPolicy, &str); 2] = [
    (BrowserAccessPolicy::AllowWeb, "browser-web"),
    (BrowserAccessPolicy::LocalhostOnly, "browser-local"),
];

#[derive(Debug, Clone)]
pub struct AppLaunchConfig {
    pub data_dir: PathBuf,
    pub step_delay: Duration,
    pub auto_run_demo: bool,
}

impl AppLaunchConfig {
    pub fn default_desktop() -> Self {
        Self {
            data_dir: JsonFileStore::default_data_dir(),
            step_delay: Duration::from_millis(200),
            auto_run_demo: false,
        }
    }
}

pub struct PendingToast {
    pub message: String,
    pub is_error: bool,
}

pub enum WorkbenchEvent {
    ModelProbed(ModelConnection, Result<(), String>),
    ShellOutputChunk {
        block_id: String,
        line: String,
        is_stderr: bool,
    },
    ShellFinished {
        block: Box<ShellBlock>,
    },
    ProjectInspected {
        requested_path: String,
        result: Result<RepoInfo, WorkspaceError>,
    },
    BrowserLoaded {
        result: Result<Box<BrowserPage>, BrowserError>,
        push_history: bool,
    },
}

type WakeCallback = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct ComposerDraft {
    title: String,
    prompt: String,
    check_command: String,
}

pub struct CpuiAgentApp {
    pub data_dir: PathBuf,
    pub orchestrator: Orchestrator,
    pub workspace_mgr: Arc<GitWorkspaceManager>,
    event_rx: Receiver<OrchestratorEvent>,
    workbench_tx: Sender<WorkbenchEvent>,
    workbench_rx: Receiver<WorkbenchEvent>,
    pub(crate) wake_cb: Option<WakeCallback>,
    window_initialized: bool,

    pub projects: Vec<PersistedProject>,
    pub selected_project_id: Option<String>,
    pub tasks: Vec<TaskRecord>,
    pub selected_task_id: Option<String>,

    pub view_mode: ViewMode,
    pub session_filter: SessionFilter,
    pub session_search: String,
    pub timeline_filter: TimelineFilter,
    pub selected_diff_file: Option<String>,

    pub models: Models,
    pub max_concurrency: usize,
    pub repair_instruction_input: String,

    // AI Shell state
    pub dock: Dock,
    pub shell_next_seq: u64,

    // AI Browser state
    pub browser_url_input: String,
    pub browser_method: HttpMethod,
    pub browser_post_body: String,
    pub browser_policy: BrowserAccessPolicy,
    pub browser_tab: BrowserViewTab,
    pub browser_search: String,
    pub browser_loading: bool,
    pub browser_error: Option<BrowserError>,
    pub browser_page: Option<BrowserPage>,
    pub browser_history: Vec<String>,
    pub browser_history_idx: Option<usize>,
    pub browser_form_values: HashMap<String, String>,

    pub repo_path_input: String,
    pub task_title_input: String,
    pub task_prompt_input: String,
    pub check_command_input: String,

    pub active_tab: DetailTab,
    pub sidebar_width: f32,
    pub inspector_width: f32,
    pub sidebar_open: bool,
    pub inspector_open: bool,
    pub show_project_form: bool,
    pub opening_project: bool,
    pub raw_diff: bool,
    pub show_task_options: bool,
    pub show_timeline: bool,
    pub(crate) jump_to_latest: bool,
    pub collapsed_projects: HashSet<String>,
    pub show_session_search: bool,
    // A new chat belongs to the chosen project. Follow-ups belong to the task.
    composer_drafts: HashMap<Option<String>, ComposerDraft>,
    repair_drafts: HashMap<String, String>,
    pub language: UiLanguage,
    pub appearance: Appearance,
    pub step_delay_ms: u64,

    pub inline_error: Option<Message<'static>>,
    pub pending_toasts: Vec<PendingToast>,
}

impl CpuiAgentApp {
    pub fn new(config: AppLaunchConfig) -> Self {
        let store_path = config.data_dir.join("workspace.json");
        let worktrees_root = config.data_dir.join("worktrees");
        let store = Arc::new(JsonFileStore::new(store_path));
        let loaded = store.load().unwrap_or_default();

        let language = loaded.settings.language;
        i18n::initialize(language);
        let appearance = match loaded.settings.appearance.as_str() {
            "light" => Appearance::Light,
            "dark" => Appearance::Dark,
            _ => Appearance::System,
        };
        let sidebar_width = loaded.settings.sidebar_width.clamp(210.0, 360.0);
        let max_concurrency = loaded.settings.max_concurrency.clamp(1, 8);
        let step_delay_ms = config.step_delay.as_millis() as u64;

        let projects = loaded.projects.clone();
        let selected_project_id = loaded.selected_project_id.clone();
        let saved_chat = loaded.settings.selected_chat_id.clone();
        let saved_agent = loaded.settings.selected_agent_id.clone();

        let (repo_path_input, check_command_input) = projects
            .iter()
            .find(|p| Some(&p.id) == selected_project_id.as_ref())
            .map(|p| (p.path.clone(), p.default_check_command.clone()))
            .unwrap_or_default();

        let models = Models::load(&loaded.native_agent);
        let workspace_mgr = Arc::new(GitWorkspaceManager::new());
        let adapters = AdapterRegistry::new(models.config(), config.step_delay);
        let (event_tx, event_rx) = mpsc::channel();
        let (workbench_tx, workbench_rx) = mpsc::channel();

        let orchestrator = Orchestrator::with_initial_workspace(
            OrchestratorConfig {
                worktrees_root,
                retry_policy: RetryPolicy::default(),
                adapters,
                max_concurrency,
                workspace: workspace_mgr.clone(),
                store: Some(store),
            },
            event_tx,
            Some(loaded),
        );

        let tasks = orchestrator.list_tasks();
        let composing = saved_chat.is_none() && saved_agent.is_some();
        let selected = if composing {
            None
        } else {
            tasks
                .iter()
                .filter(|task| {
                    selected_project_id.is_none() || task.repo_path == Path::new(&repo_path_input)
                })
                .max_by_key(|task| (saved_chat.as_ref() == Some(&task.id), task.updated_at_ms))
        };
        let selected_task_id = selected.map(|task| task.id.clone());
        let mut app = Self {
            data_dir: config.data_dir,
            orchestrator,
            workspace_mgr,
            event_rx,
            workbench_tx,
            workbench_rx,
            wake_cb: None,
            window_initialized: false,
            projects,
            selected_project_id,
            tasks,
            selected_task_id,
            view_mode: ViewMode::SessionDetail,
            session_filter: SessionFilter::All,
            session_search: String::new(),
            timeline_filter: TimelineFilter::All,
            selected_diff_file: None,
            models,
            max_concurrency,
            repair_instruction_input: String::new(),
            dock: Dock::default(),
            shell_next_seq: 1,
            browser_url_input: "http://127.0.0.1:3000".to_string(),
            browser_method: HttpMethod::Get,
            browser_post_body: String::new(),
            browser_policy: BrowserAccessPolicy::AllowWeb,
            browser_tab: BrowserViewTab::Reader,
            browser_search: String::new(),
            browser_loading: false,
            browser_error: None,
            browser_page: None,
            browser_history: Vec::new(),
            browser_history_idx: None,
            browser_form_values: HashMap::new(),
            repo_path_input,
            task_title_input: String::new(),
            task_prompt_input: String::new(),
            check_command_input,
            active_tab: DetailTab::DiffReview,
            sidebar_width,
            inspector_width: 364.0,
            sidebar_open: true,
            inspector_open: false,
            show_project_form: false,
            opening_project: false,
            raw_diff: false,
            show_task_options: false,
            show_timeline: false,
            jump_to_latest: true,
            collapsed_projects: HashSet::new(),
            show_session_search: false,
            composer_drafts: HashMap::new(),
            repair_drafts: HashMap::new(),
            language,
            appearance,
            step_delay_ms,
            inline_error: None,
            pending_toasts: Vec::new(),
        };

        if config.auto_run_demo {
            let _ = app.run_demo_mvp();
        }

        app
    }

    pub fn selected_project(&self) -> Option<&PersistedProject> {
        let id = self.selected_project_id.as_ref()?;
        self.projects.iter().find(|p| &p.id == id)
    }

    pub fn selected_task(&self) -> Option<&TaskRecord> {
        let id = self.selected_task_id.as_ref()?;
        self.tasks.iter().find(|t| &t.id == id)
    }

    pub fn select_project(&mut self, project_id: &str) {
        if let Some(proj) = self.projects.iter().find(|p| p.id == project_id).cloned() {
            self.activate_project(&proj);
            self.sync_meta();
        }
    }

    fn activate_project(&mut self, project: &PersistedProject) {
        self.set_composer_context(Some(project));
        self.repo_path_input = project.path.clone();
        self.inline_error = None;
    }

    fn set_composer_context(&mut self, project: Option<&PersistedProject>) {
        let next = project.map(|p| p.id.clone());
        if self.selected_project_id == next {
            return;
        }
        let previous = ComposerDraft {
            title: std::mem::take(&mut self.task_title_input),
            prompt: std::mem::take(&mut self.task_prompt_input),
            check_command: std::mem::take(&mut self.check_command_input),
        };
        self.composer_drafts
            .insert(self.selected_project_id.take(), previous);
        // A prompt entered before choosing the first project follows that project.
        let draft = self
            .composer_drafts
            .remove(&next)
            .or_else(|| self.composer_drafts.remove(&None))
            .unwrap_or_else(|| ComposerDraft {
                check_command: project
                    .map(|p| p.default_check_command.clone())
                    .unwrap_or_default(),
                ..Default::default()
            });
        self.task_title_input = draft.title;
        self.task_prompt_input = draft.prompt;
        self.check_command_input = draft.check_command;
        self.selected_project_id = next;
    }

    fn focus_thread(&mut self, next: Option<String>) {
        if self.selected_task_id != next {
            if let Some(previous) = self.selected_task_id.take() {
                let draft = std::mem::take(&mut self.repair_instruction_input);
                if !draft.is_empty() {
                    self.repair_drafts.insert(previous, draft);
                }
            }
            self.repair_instruction_input = next
                .as_ref()
                .and_then(|id| self.repair_drafts.remove(id))
                .unwrap_or_default();
            // An approval must never be carried over to a different worktree.
            self.dock.group.commands.pending_approval = None;
            self.selected_task_id = next;
            self.jump_to_latest = true;
        }
        self.selected_diff_file = None;
        self.timeline_filter = TimelineFilter::All;
        self.show_timeline = false;
        self.view_mode = ViewMode::SessionDetail;
    }

    pub fn select_task(&mut self, task_id: String) {
        let Some(task) = self.tasks.iter().find(|t| t.id == task_id) else {
            return;
        };
        let project = self
            .projects
            .iter()
            .find(|p| task.repo_path == Path::new(&p.path))
            .cloned();
        self.collapsed_projects.remove(&task.project_id);
        self.set_composer_context(project.as_ref());
        self.repo_path_input = project.map(|p| p.path).unwrap_or_default();
        self.inline_error = None;
        self.show_project_form = false;
        self.focus_thread(Some(task_id));
        self.sync_meta();
    }

    pub fn new_thread(&mut self) {
        self.focus_thread(None);
        self.session_search.clear();
        self.show_session_search = false;
        self.session_filter = SessionFilter::All;
        if let Some(id) = &self.selected_project_id {
            self.collapsed_projects.remove(id);
        }
        self.show_task_options = false;
        self.inline_error = None;
        self.sync_meta();
    }

    pub fn send_thread(&mut self) {
        let prompt = self.task_prompt_input.trim();
        if prompt.is_empty() {
            self.inline_error = Some(t!("prompt-empty"));
            return;
        }
        if let Some(goal) = crate::terminal::terminal_goal(prompt) {
            if self.prepare_terminal_goal(goal.to_owned()) {
                self.task_prompt_input.clear();
            }
            return;
        }
        if self.task_title_input.trim().is_empty() {
            self.task_title_input = prompt
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(64)
                .collect();
        }
        if self.start_task_from_composer().is_ok() {
            self.task_title_input.clear();
            self.task_prompt_input.clear();
            self.show_task_options = false;
            self.show_timeline = false;
            self.view_mode = ViewMode::SessionDetail;
            if let Some(id) = &self.selected_project_id {
                self.collapsed_projects.remove(id);
            }
        }
    }

    pub fn sync_models(&self) {
        self.orchestrator.sync_native_agent(
            &self.models.config(),
            self.models
                .persisted(self.orchestrator.native_agent_config()),
        );
    }

    pub fn choose_model(&mut self, index: usize) {
        if index >= self.models.connections.len() {
            return;
        }
        self.models.active = Some(index);
        self.models.edit(Some(index));
        self.sync_models();
        self.inline_error = None;
    }

    pub fn open_models(&mut self) {
        self.view_mode = ViewMode::Models;
        self.models.edit(self.models.active);
    }

    pub fn test_model(&mut self) {
        if self.models.testing {
            return;
        }
        let connection = match self.models.candidate() {
            Ok(connection) => connection,
            Err(error) => {
                self.models.result = Some(Err(error));
                return;
            }
        };
        self.models.testing = true;
        self.models.result = None;
        let tx = self.workbench_tx.clone();
        let wake = self.wake_cb.clone();
        thread::spawn(move || {
            let result = connection.probe();
            let _ = tx.send(WorkbenchEvent::ModelProbed(connection, result));
            if let Some(cb) = wake {
                cb();
            }
        });
    }

    fn ensure_model(&mut self) -> Result<(), String> {
        if self
            .models
            .current()
            .is_some_and(|model| model.ready().is_ok())
        {
            return Ok(());
        }
        self.open_models();
        let error = match self.models.current() {
            Some(model) => model.ready().err().unwrap_or_default(),
            None => t!("model-required").to_string(),
        };
        self.models.result = Some(Err(error.clone()));
        Err(error)
    }

    // ---- AI Shell ----

    pub(crate) fn sync_terminal_context(&mut self) {
        let key = if let Some(id) = self.selected_task_id.as_ref() {
            TerminalContext::Chat(id.clone())
        } else {
            TerminalContext::Draft(self.selected_project_id.clone())
        };
        self.dock.sync(key);
    }

    pub fn shell_target(&self, scope: ShellScope) -> Option<(PathBuf, String)> {
        if scope == ShellScope::SelectedWorktree && self.selected_task_id.is_some() {
            let task = self.selected_task()?;
            let wt = task.worktree.as_ref()?;
            return wt.worktree_path.is_dir().then(|| {
                (
                    wt.worktree_path.clone(),
                    t!("cwd-worktree", id = &task.id, branch = &wt.branch_name).to_string(),
                )
            });
        }
        if let Some(proj) = self.selected_project() {
            let path = PathBuf::from(&proj.path);
            return path.is_dir().then(|| {
                (
                    path,
                    t!("cwd-project", name = &proj.name, branch = &proj.base_branch).to_string(),
                )
            });
        }
        if self.selected_task_id.is_some() || self.selected_project_id.is_some() {
            return None;
        }
        std::env::home_dir()
            .filter(|path| path.is_dir())
            .map(|path| (path, t!("terminal-home").to_string()))
    }

    fn prepare_terminal_goal(&mut self, goal: String) -> bool {
        let reason = if goal.len() > 4096 {
            t!("term-goal-long")
        } else if self.open_terminal(
            ShellScope::SelectedWorktree,
            Some(goal.replace(['\n', '\r'], " ")),
        ) {
            return true;
        } else {
            t!("terminal-unavailable")
        };
        self.pending_toasts.push(PendingToast {
            message: reason.to_string(),
            is_error: true,
        });
        false
    }

    pub fn open_terminal(&mut self, scope: ShellScope, goal: Option<String>) -> bool {
        self.sync_terminal_context();
        let Some((path, _)) = self.shell_target(scope) else {
            return false;
        };
        let wake = self.wake_cb.clone().unwrap_or_else(|| Arc::new(|| {}));
        self.dock.open = true;
        self.dock.group.open(path, wake, goal);
        true
    }

    pub fn resolved_shell_cwd(&self) -> (PathBuf, String) {
        self.shell_target(self.dock.group.commands.scope)
            .unwrap_or_else(|| (PathBuf::new(), t!("terminal-unavailable").to_string()))
    }

    pub fn submit_shell_command(&mut self) {
        let command = self.dock.group.commands.command_input.trim().to_string();
        if command.is_empty() || self.dock.group.commands.running_id.is_some() {
            return;
        }
        self.execute_shell_string(command, false);
    }

    pub fn run_shell_preset(&mut self, command: String) {
        if self.dock.group.commands.running_id.is_some() {
            return;
        }
        self.dock.group.commands.command_input = command.clone();
        self.execute_shell_string(command, false);
    }

    fn execute_shell_string(&mut self, command: String, bypass_policy: bool) {
        let Some((cwd, scope_label)) = self.shell_target(self.dock.group.commands.scope) else {
            self.dock.group.commands.pending_approval = None;
            return;
        };
        if !bypass_policy
            && let ShellGuardDecision::RequireApproval { reason, risk_level } =
                evaluate_shell_policy(&command, self.dock.group.commands.policy)
        {
            self.dock.group.commands.pending_approval = Some((
                command,
                reason,
                risk_level,
                cwd,
                self.dock.group.commands.policy,
            ));
            return;
        }
        self.dock.group.commands.pending_approval = None;

        let block_id = format!("cmd-{:03}", self.shell_next_seq);
        self.shell_next_seq += 1;
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.dock.group.commands.cancel_flag = Some(Arc::clone(&cancel_flag));
        self.dock.group.commands.running_id = Some(block_id.clone());
        self.dock.group.commands.running_command = command.clone();
        self.dock.group.commands.running_output.clear();

        let tx = self.workbench_tx.clone();
        let wake = self.wake_cb.clone();
        thread::spawn(move || {
            let opts = ShellRunOptions::default();
            let block = execute_shell_command(
                &block_id,
                &command,
                &cwd,
                &scope_label,
                &opts,
                &cancel_flag,
                |line, is_stderr| {
                    let _ = tx.send(WorkbenchEvent::ShellOutputChunk {
                        block_id: block_id.clone(),
                        line: line.to_string(),
                        is_stderr,
                    });
                    if let Some(cb) = &wake {
                        cb();
                    }
                },
            );
            let _ = tx.send(WorkbenchEvent::ShellFinished {
                block: Box::new(block),
            });
            if let Some(cb) = &wake {
                cb();
            }
        });
    }

    pub fn approve_pending_shell_command(&mut self) {
        if let Some((cmd, _, _, approved_path, policy)) =
            self.dock.group.commands.pending_approval.take()
            && self.dock.group.commands.running_id.is_none()
            && self.dock.group.commands.policy == policy
            && self.resolved_shell_cwd().0 == approved_path
        {
            self.dock.group.commands.command_input = cmd.clone();
            self.execute_shell_string(cmd, true);
        }
    }

    pub fn cancel_shell_command(&mut self) {
        if let Some(flag) = &self.dock.group.commands.cancel_flag {
            flag.store(true, Ordering::Release);
        }
    }

    pub fn inject_context_to_prompt(&mut self, text: &str, label: &str) {
        self.new_thread();
        if !self.task_prompt_input.trim().is_empty() {
            self.task_prompt_input.push_str("\n\n");
        }
        self.task_prompt_input.push_str(text);
        self.pending_toasts.push(PendingToast {
            message: t!("context-prompt", label = label).to_string(),
            is_error: false,
        });
    }

    pub fn inject_context_to_repair(&mut self, text: &str, label: &str) {
        self.view_mode = ViewMode::SessionDetail;
        self.show_timeline = false;
        if !self.repair_instruction_input.trim().is_empty() {
            self.repair_instruction_input.push_str("\n\n");
        }
        self.repair_instruction_input.push_str(text);
        self.pending_toasts.push(PendingToast {
            message: t!("context-repair", label = label).to_string(),
            is_error: false,
        });
    }

    // ---- AI Browser ----

    pub fn browser_navigate(&mut self, url: String, push_history: bool) {
        let method = self.browser_method;
        let body = if method == HttpMethod::Post {
            Some(self.browser_post_body.clone())
        } else {
            None
        };
        let ct = if method == HttpMethod::Post {
            Some("application/x-www-form-urlencoded".to_string())
        } else {
            None
        };
        self.browser_submit_request(url, method, body, ct, push_history);
    }

    pub fn browser_submit_request(
        &mut self,
        url: String,
        method: HttpMethod,
        body: Option<String>,
        content_type: Option<String>,
        push_history: bool,
    ) {
        let trimmed = url.trim().to_string();
        if trimmed.is_empty() {
            self.browser_error = Some(BrowserError::InvalidUrl("URL is empty".to_string()));
            return;
        }
        self.browser_url_input = trimmed.clone();
        self.browser_loading = true;
        self.browser_error = None;
        let policy = self.browser_policy;
        let tx = self.workbench_tx.clone();
        let wake = self.wake_cb.clone();
        thread::spawn(move || {
            let res = fetch_page(
                &trimmed,
                method,
                body.as_deref(),
                content_type.as_deref(),
                policy,
            )
            .map(Box::new);
            let _ = tx.send(WorkbenchEvent::BrowserLoaded {
                result: res,
                push_history,
            });
            if let Some(cb) = &wake {
                cb();
            }
        });
    }

    pub fn browser_can_back(&self) -> bool {
        self.browser_history_idx.is_some_and(|i| i > 0)
    }

    pub fn browser_can_forward(&self) -> bool {
        self.browser_history_idx
            .is_some_and(|i| i + 1 < self.browser_history.len())
    }

    pub fn browser_back(&mut self) {
        if let Some(idx) = self.browser_history_idx
            && idx > 0
        {
            let next = idx - 1;
            self.browser_history_idx = Some(next);
            let url = self.browser_history[next].clone();
            self.browser_submit_request(url, HttpMethod::Get, None, None, false);
        }
    }

    pub fn browser_forward(&mut self) {
        if let Some(idx) = self.browser_history_idx
            && idx + 1 < self.browser_history.len()
        {
            let next = idx + 1;
            self.browser_history_idx = Some(next);
            let url = self.browser_history[next].clone();
            self.browser_submit_request(url, HttpMethod::Get, None, None, false);
        }
    }

    pub fn browser_reload(&mut self) {
        let url = self.browser_url_input.clone();
        self.browser_navigate(url, false);
    }

    pub fn browser_click_element(&mut self, ref_id: &str) {
        let target = self
            .browser_page
            .as_ref()
            .and_then(|p| p.elements.iter().find(|e| e.ref_id == ref_id))
            .and_then(|e| e.href.clone());
        if let Some(url) = target {
            self.browser_submit_request(url, HttpMethod::Get, None, None, true);
        }
    }

    pub fn browser_submit_form(&mut self, form_ref: &str) {
        let Some(page) = &self.browser_page else {
            return;
        };
        let Some(form) = page
            .elements
            .iter()
            .find(|e| e.ref_id == form_ref && e.kind == AiElementKind::Form)
        else {
            return;
        };
        let mut fields = Vec::new();
        for el in &page.elements {
            if el.kind == AiElementKind::Input
                && el.form_ref.as_deref() == Some(form_ref)
                && let Some(name) = &el.input_name
            {
                let key = format!("{form_ref}:{name}");
                let val = self
                    .browser_form_values
                    .get(&key)
                    .cloned()
                    .unwrap_or_default();
                fields.push((name.clone(), val));
            }
        }
        match submit_form_url(form, &fields) {
            Ok((url, method, body, ct)) => {
                self.browser_submit_request(url, method, body, ct, true);
            }
            Err(err) => {
                self.browser_error = Some(err);
            }
        }
    }

    // ---- Demo & Task Controls ----

    // Resolve the sidebar alert at draw time so switching languages also updates an open error.
    fn show_inline_error(&mut self, message: Message<'static>) -> String {
        let detail = message.to_string();
        self.inline_error = Some(message);
        detail
    }

    pub fn init_demo_repo(&mut self) -> Result<PersistedProject, String> {
        let demo_dir = self.data_dir.join("demo-repo");
        let demo = DemoRepoFixture::create_or_reset(&demo_dir)
            .map_err(|e| self.show_inline_error(t!("demo-failed", error = e.to_string())))?;

        let project = PersistedProject {
            id: "demo-mini-pricing".to_string(),
            name: "mini-pricing".to_string(),
            path: demo.repo_path.to_string_lossy().into_owned(),
            base_branch: "main".to_string(),
            default_check_command: demo.default_check_command.clone(),
            is_demo: true,
        };

        self.projects.retain(|p| p.id != project.id);
        self.projects.insert(0, project.clone());
        self.activate_project(&project);
        self.show_project_form = false;
        self.new_thread();
        self.task_title_input = t!("demo-title").to_string();
        self.task_prompt_input = t!("demo-prompt").to_string();
        self.check_command_input = demo.default_check_command;
        self.inline_error = None;
        self.pending_toasts.push(PendingToast {
            message: t!("demo-created", path = &project.path).to_string(),
            is_error: false,
        });
        Ok(project)
    }

    pub fn open_repo_from_input(&mut self) {
        let raw = self.repo_path_input.trim().to_string();
        if raw.is_empty() {
            self.inline_error = Some(t!("repo-required"));
            return;
        }
        if self.opening_project {
            return;
        }
        self.opening_project = true;
        self.inline_error = None;
        let manager = Arc::clone(&self.workspace_mgr);
        let tx = self.workbench_tx.clone();
        let wake = self.wake_cb.clone();
        thread::spawn(move || {
            let result = manager.inspect_repo(Path::new(&raw));
            let _ = tx.send(WorkbenchEvent::ProjectInspected {
                requested_path: raw,
                result,
            });
            if let Some(wake) = wake {
                wake();
            }
        });
    }

    fn finish_opening_project(&mut self, result: Result<RepoInfo, WorkspaceError>) {
        match result {
            Ok(info) => {
                let name = info
                    .root_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("repository")
                    .to_string();
                let root_str = info.root_path.to_string_lossy().into_owned();
                let existing = self.projects.iter().find(|p| p.path == root_str);
                let id = if let Some(project) = existing {
                    project.id.clone()
                } else {
                    // Clones may have both the same folder name and the same HEAD.
                    let base = format!(
                        "repo-{name}-{}",
                        info.head_commit.chars().take(6).collect::<String>()
                    );
                    let mut id = base.clone();
                    let mut suffix = 2;
                    while self.projects.iter().any(|p| p.id == id) {
                        id = format!("{base}-{suffix}");
                        suffix += 1;
                    }
                    id
                };
                let project = PersistedProject {
                    id,
                    name,
                    path: root_str.clone(),
                    base_branch: info.current_branch,
                    default_check_command: match existing {
                        Some(project) => project.default_check_command.clone(),
                        None if self.selected_project_id.is_some() => String::new(),
                        None => self.check_command_input.trim().to_string(),
                    },
                    is_demo: existing.is_some_and(|p| p.is_demo),
                };
                self.projects.retain(|p| p.path != root_str);
                self.projects.insert(0, project.clone());
                self.activate_project(&project);
                self.show_project_form = false;
                self.new_thread();
                self.pending_toasts.push(PendingToast {
                    message: t!(
                        "repo-opened",
                        name = &project.name,
                        branch = &project.base_branch
                    )
                    .to_string(),
                    is_error: false,
                });
            }
            Err(err) => {
                self.inline_error = Some(match err {
                    WorkspaceError::InvalidRepository(path) => {
                        t!("repo-invalid", path = path)
                    }
                    other => t!("workspace-error", error = other.to_string()),
                });
            }
        }
    }

    pub fn start_task_from_composer(&mut self) -> Result<String, String> {
        let Some(project) = self.selected_project().cloned() else {
            return Err(self.show_inline_error(t!("open-project-first")));
        };
        let title = self.task_title_input.trim().to_string();
        if title.is_empty() {
            return Err(self.show_inline_error(t!("title-required")));
        }
        if !project.is_demo {
            self.ensure_model()?;
        }
        let check_command = self.check_command_input.trim().to_string();
        let prompt = if self.task_prompt_input.trim().is_empty() {
            title.clone()
        } else {
            self.task_prompt_input.trim().to_string()
        };

        let task_id = self
            .orchestrator
            .start_task(NewTaskRequest {
                project_id: project.id,
                repo_path: PathBuf::from(project.path),
                base_branch: project.base_branch,
                title,
                prompt,
                check_command,
                worker_adapter_id: Some(
                    if project.is_demo {
                        "scripted-mvp"
                    } else {
                        NATIVE_AGENT_ID
                    }
                    .into(),
                ),
                reviewer_adapter_id: None,
                depends_on: None,
            })
            .map_err(|e| self.show_inline_error(i18n::task_error_message(e)))?;

        self.focus_thread(Some(task_id.clone()));
        self.sync_meta();
        self.active_tab = DetailTab::DiffReview;
        self.selected_diff_file = None;
        self.inline_error = None;
        Ok(task_id)
    }

    pub fn run_demo_mvp(&mut self) -> Result<String, String> {
        self.init_demo_repo()?;
        let id = self.start_task_from_composer()?;
        self.task_title_input.clear();
        self.task_prompt_input.clear();
        Ok(id)
    }

    pub fn launch_demo_chats(&mut self) -> Result<Vec<String>, String> {
        let project = if let Some(proj) = self.projects.iter().find(|p| p.is_demo).cloned() {
            self.select_project(&proj.id);
            proj
        } else {
            self.init_demo_repo()?
        };

        let start = |worker: &str, title: String, prompt: String, depends_on| {
            self.orchestrator
                .start_task(NewTaskRequest {
                    project_id: project.id.clone(),
                    repo_path: PathBuf::from(&project.path),
                    base_branch: project.base_branch.clone(),
                    title,
                    prompt,
                    check_command: project.default_check_command.clone(),
                    worker_adapter_id: Some(worker.to_owned()),
                    reviewer_adapter_id: Some("scripted-mvp".to_owned()),
                    depends_on,
                })
                .map_err(i18n::task_error)
        };
        let id1 = start(
            "scripted-mvp",
            t!("demo-title").to_string(),
            t!("demo-prompt").to_string(),
            None,
        )?;
        let id2 = start(
            "scripted-fast",
            t!("demo-receipt-title").to_string(),
            t!("demo-receipt-prompt").to_string(),
            None,
        )?;
        let id3 = start(
            "scripted-fast",
            t!("demo-summary-title").to_string(),
            t!("demo-summary-prompt").to_string(),
            None,
        )?;
        self.focus_thread(Some(id1.clone()));
        self.sync_meta();
        self.inline_error = None;
        self.task_title_input.clear();
        self.task_prompt_input.clear();
        Ok(vec![id1, id2, id3])
    }

    pub fn submit_human_repair(&mut self, task_id: &str) {
        let instructions = self.repair_instruction_input.trim().to_string();
        if instructions.is_empty() {
            return;
        }
        if let Some(goal) = crate::terminal::terminal_goal(&instructions) {
            if self.selected_task_id.as_deref() == Some(task_id)
                && self.prepare_terminal_goal(goal.to_owned())
            {
                self.repair_instruction_input.clear();
            }
            return;
        }
        if self
            .tasks
            .iter()
            .any(|t| t.id == task_id && t.worker_adapter_id == NATIVE_AGENT_ID)
            && self.ensure_model().is_err()
        {
            return;
        }
        match self.orchestrator.request_repair(task_id, instructions) {
            Ok(()) => {
                self.repair_instruction_input.clear();
                self.show_timeline = false;
                self.jump_to_latest = true;
            }
            Err(err) => {
                self.pending_toasts.push(PendingToast {
                    message: i18n::task_error(err),
                    is_error: true,
                });
            }
        }
    }

    pub(crate) fn switch_language(&mut self, ui: &mut Ui<'_>) {
        let next = match self.language {
            UiLanguage::SimplifiedChinese => UiLanguage::English,
            UiLanguage::English => UiLanguage::SimplifiedChinese,
        };
        // Refresh only untouched example values. A draft or a running task belongs to the user.
        let default_title = self.task_title_input == t!("demo-title").to_string();
        let default_prompt = self.task_prompt_input == t!("demo-prompt").to_string();
        if ui.set_language(next.tag()) {
            self.language = next;
            ui.set_title(brand::title());
            if default_title {
                self.task_title_input = t!("demo-title").to_string();
            }
            if default_prompt {
                self.task_prompt_input = t!("demo-prompt").to_string();
            }
            self.sync_meta();
        }
    }

    pub fn sync_meta(&self) {
        let appearance_str = match self.appearance {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
            Appearance::System => "system",
        };
        let settings = WorkspaceSettings {
            selected_chat_id: self.selected_task_id.clone(),
            selected_agent_id: Some(NATIVE_AGENT_ID.into()),
            language: self.language,
            appearance: appearance_str.to_string(),
            sidebar_width: self.sidebar_width,
            step_delay_ms: self.step_delay_ms,
            max_concurrency: self.max_concurrency,
        };
        self.orchestrator.sync_workspace_meta(
            self.projects.clone(),
            self.selected_project_id.clone(),
            settings,
        );
    }

    fn drain_events(&mut self, ui: &mut Ui<'_>) {
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                OrchestratorEvent::TaskSnapshot(snapshot) => {
                    let snapshot = *snapshot;
                    if let Some(existing) = self.tasks.iter_mut().find(|t| t.id == snapshot.id) {
                        *existing = snapshot;
                    } else {
                        self.tasks.push(snapshot);
                    }
                }
                OrchestratorEvent::Toast { message, is_error } => {
                    self.pending_toasts.push(PendingToast {
                        message: i18n::notification(&message),
                        is_error,
                    });
                }
            }
        }

        while let Ok(event) = self.workbench_rx.try_recv() {
            match event {
                WorkbenchEvent::ProjectInspected {
                    requested_path,
                    result,
                } => {
                    self.opening_project = false;
                    if self.repo_path_input.trim() == requested_path {
                        self.finish_opening_project(result);
                    }
                }
                WorkbenchEvent::ModelProbed(connection, result) => {
                    self.models.testing = false;
                    if self.models.candidate().as_ref() == Ok(&connection) {
                        self.models.result = Some(result);
                    }
                }
                WorkbenchEvent::ShellOutputChunk {
                    block_id,
                    line,
                    is_stderr,
                } => {
                    if let Some(commands) = self.dock.commands_for(&block_id)
                        && commands.running_output.len() < 200
                    {
                        let line = cpui_agent_tools::redact_secrets(&line).0;
                        commands.running_output.push(if is_stderr {
                            format!("[stderr] {line}")
                        } else {
                            line
                        });
                    }
                }
                WorkbenchEvent::ShellFinished { block } => {
                    if let Some(commands) = self.dock.commands_for(&block.id) {
                        commands.running_id = None;
                        commands.running_command.clear();
                        commands.running_output.clear();
                        commands.cancel_flag = None;
                        commands.blocks.push(*block);
                    }
                }
                WorkbenchEvent::BrowserLoaded {
                    result,
                    push_history,
                } => {
                    self.browser_loading = false;
                    match result {
                        Ok(page) => {
                            let page = *page;
                            self.browser_url_input = page.final_url.clone();
                            self.browser_error = None;
                            if push_history {
                                if let Some(idx) = self.browser_history_idx {
                                    self.browser_history.truncate(idx + 1);
                                }
                                let should_push = self
                                    .browser_history
                                    .last()
                                    .is_none_or(|last| last != &page.final_url);
                                if should_push {
                                    self.browser_history.push(page.final_url.clone());
                                }
                                self.browser_history_idx =
                                    Some(self.browser_history.len().saturating_sub(1));
                            }
                            self.browser_page = Some(page);
                            self.browser_form_values.clear();
                        }
                        Err(err) => {
                            self.browser_error = Some(err);
                        }
                    }
                }
            }
        }

        let toasts = std::mem::take(&mut self.pending_toasts);
        for toast in toasts {
            if toast.is_error {
                ui.toast(toast.message).danger();
            } else {
                ui.toast(toast.message);
            }
        }
    }

    pub(crate) fn sidebar_visible(&self, width: f32) -> bool {
        self.sidebar_open
            && (width >= 1000.0
                || self.view_mode != ViewMode::SessionDetail
                || !self.inspector_open)
    }

    fn render_main(&mut self, ui: &mut Ui<'_>) {
        match self.view_mode {
            ViewMode::SessionDetail => views::workspace::render_workspace(self, ui),
            ViewMode::Models => views::models::render_models(self, ui),
            ViewMode::AiBrowser => views::browser::render_browser(self, ui),
        }
    }
}

impl App for CpuiAgentApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.window_initialized {
            // Match Options::centered on the primary screen. Leave room for the native frame
            // and title bar on smaller displays, then respect all subsequent user resizes.
            let screens = ui.monitors();
            if !ui.window_maximized()
                && let Some(screen) = screens
                    .iter()
                    .find(|m| m.primary)
                    .or_else(|| screens.first())
            {
                let area = screen.work_area;
                let (width, height) = ui.window_size();
                let available = (area.w - 32.0, area.h - 56.0);
                if width > available.0 || height > available.1 {
                    ui.set_window_size(width.min(available.0), height.min(available.1));
                }
            }
            let waker = ui.waker();
            let cb: WakeCallback = Arc::new(move || waker.wake());
            self.orchestrator.set_wake_callback(Arc::clone(&cb));
            self.wake_cb = Some(cb);
            self.window_initialized = true;
        }

        // Keep notifications away from the terminal input and the approval controls.
        ui.set_toast_position(cpui::ToastPosition::TopCenter);
        ui.set_toast_insets(cpui::Edges {
            top: 92.0,
            ..cpui::Edges::default()
        });
        self.sync_terminal_context();
        self.drain_events(ui);
        if let Some([path]) = ui.file_dialog_result("choose-repo")
            && !self.opening_project
        {
            self.repo_path_input = path.to_string_lossy().into_owned();
            self.open_repo_from_input();
        }

        let t = ui.theme();
        ui.column().fill().bg(t.background).children(|ui| {
            views::titlebar::render(self, ui);
            self.dock.poll(self.view_mode == ViewMode::SessionDetail);

            if self.sidebar_visible(ui.window_size().0) {
                let mut sidebar_w = self.sidebar_width;
                let min_rest = if self.view_mode == ViewMode::SessionDetail && self.inspector_open {
                    708
                } else {
                    490
                };
                ui.column().fill().children(|ui| {
                    ui.resizable(&mut sidebar_w)
                        .min(210)
                        .max(360)
                        .min_rest(min_rest)
                        .first(|ui| views::sidebar::render_sidebar(self, ui))
                        .second(|ui| self.render_main(ui));
                });
                self.sidebar_width = sidebar_w;
            } else {
                self.render_main(ui);
            }
        });
    }
}

pub fn tinted(base: Color, tint: Color, amount: f32) -> Color {
    base.mix(tint, amount)
}
