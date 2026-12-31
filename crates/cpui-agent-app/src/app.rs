use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use cpui::{App, Appearance, Color, IconName, Ui};
use cpui_agent_orchestrator::{
    FleetSummary, NewTaskRequest, Orchestrator, OrchestratorConfig, OrchestratorEvent, RetryPolicy,
    TaskRecord,
};
use cpui_agent_persistence::{JsonFileStore, PersistedProject, WorkspaceSettings};
use cpui_agent_runtime::{AdapterInfo, AdapterRegistry};
use cpui_agent_workspace::{
    DemoRepoFixture, GitWorkspaceManager, WorkspaceService, default_demo_check_command,
};

use crate::views;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    FleetBoard,
    SessionDetail,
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
    Timeline,
    DiffReview,
    Checks,
    Workspace,
}

pub const DETAIL_TABS: [(DetailTab, &str); 4] = [
    (DetailTab::Timeline, "Timeline"),
    (DetailTab::DiffReview, "Diff Review"),
    (DetailTab::Checks, "Checks"),
    (DetailTab::Workspace, "Workspace"),
];

pub const APPEARANCE_OPTIONS: [(Appearance, &str); 3] = [
    (Appearance::System, "System"),
    (Appearance::Light, "Light"),
    (Appearance::Dark, "Dark"),
];

pub const CONCURRENCY_OPTIONS: [(usize, &str); 4] = [
    (1, "1 worker"),
    (2, "2 workers"),
    (3, "3 workers"),
    (4, "4 workers"),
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

pub struct CpuiAgentApp {
    pub data_dir: PathBuf,
    pub orchestrator: Orchestrator,
    pub workspace_mgr: Arc<GitWorkspaceManager>,
    event_rx: Receiver<OrchestratorEvent>,
    waker_registered: bool,

    pub projects: Vec<PersistedProject>,
    pub selected_project_id: Option<String>,
    pub tasks: Vec<TaskRecord>,
    pub selected_task_id: Option<String>,

    pub view_mode: ViewMode,
    pub session_filter: SessionFilter,
    pub session_search: String,
    pub timeline_filter: TimelineFilter,
    pub selected_diff_file: Option<String>,

    pub adapter_infos: Vec<AdapterInfo>,
    pub selected_worker_adapter: String,
    pub selected_reviewer_adapter: String,
    pub selected_dependency_task: Option<String>,
    pub max_concurrency: usize,
    pub repair_instruction_input: String,

    pub repo_path_input: String,
    pub task_title_input: String,
    pub task_prompt_input: String,
    pub check_command_input: String,

    pub active_tab: DetailTab,
    pub sidebar_width: f32,
    pub appearance: Appearance,
    pub step_delay_ms: u64,

    pub inline_error: Option<String>,
    pub pending_toasts: Vec<PendingToast>,
}

impl CpuiAgentApp {
    pub fn new(config: AppLaunchConfig) -> Self {
        let store_path = config.data_dir.join("workspace.json");
        let worktrees_root = config.data_dir.join("worktrees");
        let store = Arc::new(JsonFileStore::new(store_path));
        let loaded = store.load().unwrap_or_default();

        let appearance = match loaded.settings.appearance.as_str() {
            "light" => Appearance::Light,
            "dark" => Appearance::Dark,
            _ => Appearance::System,
        };
        let sidebar_width = loaded.settings.sidebar_width.clamp(260.0, 420.0);
        let max_concurrency = loaded.settings.max_concurrency.clamp(1, 8);
        let step_delay_ms = config.step_delay.as_millis() as u64;

        let projects = loaded.projects.clone();
        let selected_project_id = loaded.selected_project_id.clone();

        let (repo_path_input, check_command_input) = projects
            .iter()
            .find(|p| Some(&p.id) == selected_project_id.as_ref())
            .map(|p| (p.path.clone(), p.default_check_command.clone()))
            .unwrap_or_else(|| (String::new(), default_demo_check_command()));

        let workspace_mgr = Arc::new(GitWorkspaceManager::new());
        let adapters = AdapterRegistry::default_mvp(config.step_delay);
        let adapter_infos = adapters.list_infos();
        let default_adapter_id = adapter_infos
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_else(|| "scripted-mvp".to_string());
        let (event_tx, event_rx) = mpsc::channel();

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
        let selected_task_id = tasks.last().map(|t| t.id.clone());

        let mut app = Self {
            data_dir: config.data_dir,
            orchestrator,
            workspace_mgr,
            event_rx,
            waker_registered: false,
            projects,
            selected_project_id,
            tasks,
            selected_task_id,
            view_mode: ViewMode::FleetBoard,
            session_filter: SessionFilter::All,
            session_search: String::new(),
            timeline_filter: TimelineFilter::All,
            selected_diff_file: None,
            adapter_infos,
            selected_worker_adapter: default_adapter_id.clone(),
            selected_reviewer_adapter: default_adapter_id,
            selected_dependency_task: None,
            max_concurrency,
            repair_instruction_input: String::new(),
            repo_path_input,
            task_title_input: "Add discount cap and safe split_total validation".to_string(),
            task_prompt_input: "Enforce max_discount_cents cap in apply_discount and raise ValueError when parts <= 0 in split_total, with unit tests.".to_string(),
            check_command_input,
            active_tab: DetailTab::Timeline,
            sidebar_width,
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
            self.selected_project_id = Some(proj.id);
            self.repo_path_input = proj.path;
            self.check_command_input = proj.default_check_command;
            self.inline_error = None;
            self.sync_meta();
        }
    }

    pub fn select_task(&mut self, task_id: String) {
        self.selected_task_id = Some(task_id);
        self.selected_diff_file = None;
        self.timeline_filter = TimelineFilter::All;
        self.view_mode = ViewMode::SessionDetail;
    }

    pub fn init_demo_repo(&mut self) -> Result<PersistedProject, String> {
        let demo_dir = self.data_dir.join("demo-repo");
        let demo = DemoRepoFixture::create_or_reset(&demo_dir).map_err(|e| {
            let msg = format!("Failed to create demo repo: {e}");
            self.inline_error = Some(msg.clone());
            msg
        })?;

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
        self.selected_project_id = Some(project.id.clone());
        self.repo_path_input = project.path.clone();
        self.task_title_input = demo.default_task_title;
        self.task_prompt_input = demo.default_task_prompt;
        self.check_command_input = demo.default_check_command;
        self.inline_error = None;
        self.sync_meta();
        self.pending_toasts.push(PendingToast {
            message: format!("Initialized demo repo at {}", project.path),
            is_error: false,
        });
        Ok(project)
    }

    pub fn open_repo_from_input(&mut self) {
        let raw = self.repo_path_input.trim().to_string();
        if raw.is_empty() {
            self.inline_error = Some("Enter a local Git repository path first.".to_string());
            return;
        }
        let path = Path::new(&raw);
        match self.workspace_mgr.inspect_repo(path) {
            Ok(info) => {
                let name = info
                    .root_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("repository")
                    .to_string();
                let root_str = info.root_path.to_string_lossy().into_owned();
                let id = format!(
                    "repo-{name}-{}",
                    info.head_commit.chars().take(6).collect::<String>()
                );
                let project = PersistedProject {
                    id: id.clone(),
                    name,
                    path: root_str.clone(),
                    base_branch: info.current_branch,
                    default_check_command: self.check_command_input.trim().to_string(),
                    is_demo: false,
                };
                self.projects.retain(|p| p.path != root_str);
                self.projects.insert(0, project.clone());
                self.selected_project_id = Some(id);
                self.repo_path_input = root_str;
                self.inline_error = None;
                self.sync_meta();
                self.pending_toasts.push(PendingToast {
                    message: format!(
                        "Opened repository `{}` on `{}`",
                        project.name, project.base_branch
                    ),
                    is_error: false,
                });
            }
            Err(err) => {
                self.inline_error = Some(err.to_string());
            }
        }
    }

    pub fn start_task_from_composer(&mut self) -> Result<String, String> {
        let Some(project) = self.selected_project().cloned() else {
            let msg = "Open a repository or initialize the demo repo first.".to_string();
            self.inline_error = Some(msg.clone());
            return Err(msg);
        };
        let title = self.task_title_input.trim().to_string();
        if title.is_empty() {
            let msg = "Enter a task title.".to_string();
            self.inline_error = Some(msg.clone());
            return Err(msg);
        }
        let check_command = if self.check_command_input.trim().is_empty() {
            project.default_check_command.clone()
        } else {
            self.check_command_input.trim().to_string()
        };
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
                worker_adapter_id: Some(self.selected_worker_adapter.clone()),
                reviewer_adapter_id: Some(self.selected_reviewer_adapter.clone()),
                depends_on: self.selected_dependency_task.clone(),
            })
            .map_err(|e| {
                let msg = e.to_string();
                self.inline_error = Some(msg.clone());
                msg
            })?;

        self.selected_task_id = Some(task_id.clone());
        self.active_tab = DetailTab::Timeline;
        self.selected_diff_file = None;
        self.inline_error = None;
        Ok(task_id)
    }

    pub fn run_demo_mvp(&mut self) -> Result<String, String> {
        self.selected_worker_adapter = "scripted-mvp".to_string();
        self.selected_reviewer_adapter = "scripted-mvp".to_string();
        self.selected_dependency_task = None;
        self.init_demo_repo()?;
        let task_id = self.start_task_from_composer()?;
        self.view_mode = ViewMode::SessionDetail;
        Ok(task_id)
    }

    pub fn launch_demo_fleet(&mut self) -> Result<Vec<String>, String> {
        let project = if let Some(proj) = self.projects.iter().find(|p| p.is_demo).cloned() {
            self.select_project(&proj.id);
            proj
        } else {
            self.init_demo_repo()?
        };

        let base_repo = PathBuf::from(&project.path);
        let check_cmd = project.default_check_command.clone();

        let id1 = self
            .orchestrator
            .start_task(NewTaskRequest {
                project_id: project.id.clone(),
                repo_path: base_repo.clone(),
                base_branch: project.base_branch.clone(),
                title: "Add discount cap and safe split_total validation".to_string(),
                prompt: "Enforce max_discount_cents cap in apply_discount and raise ValueError when parts <= 0 in split_total, with unit tests.".to_string(),
                check_command: check_cmd.clone(),
                worker_adapter_id: Some("scripted-mvp".to_string()),
                reviewer_adapter_id: Some("scripted-mvp".to_string()),
                depends_on: None,
            })
            .map_err(|e| e.to_string())?;

        let id2 = self
            .orchestrator
            .start_task(NewTaskRequest {
                project_id: project.id.clone(),
                repo_path: base_repo.clone(),
                base_branch: project.base_branch.clone(),
                title: "Add receipt formatter module and tests".to_string(),
                prompt:
                    "Create receipt.py formatting totals and split shares with unittest coverage."
                        .to_string(),
                check_command: check_cmd.clone(),
                worker_adapter_id: Some("scripted-fast".to_string()),
                reviewer_adapter_id: Some("scripted-mvp".to_string()),
                depends_on: None,
            })
            .map_err(|e| e.to_string())?;

        let id3 = self
            .orchestrator
            .start_task(NewTaskRequest {
                project_id: project.id,
                repo_path: base_repo,
                base_branch: project.base_branch,
                title: "Add cap & guard report integration tests".to_string(),
                prompt: format!(
                    "After {id1} merges, verify discount cap and split_total guard via report.py."
                ),
                check_command: check_cmd,
                worker_adapter_id: Some("scripted-fast".to_string()),
                reviewer_adapter_id: Some("scripted-mvp".to_string()),
                depends_on: Some(id1.clone()),
            })
            .map_err(|e| e.to_string())?;

        self.selected_task_id = Some(id1.clone());
        self.view_mode = ViewMode::FleetBoard;
        self.inline_error = None;
        self.pending_toasts.push(PendingToast {
            message: format!("Launched demo fleet: {id1}, {id2}, {id3} (waiting on {id1})"),
            is_error: false,
        });
        Ok(vec![id1, id2, id3])
    }

    pub fn submit_human_repair(&mut self, task_id: &str) {
        let instructions = self.repair_instruction_input.trim().to_string();
        if instructions.is_empty() {
            return;
        }
        match self.orchestrator.request_repair(task_id, instructions) {
            Ok(()) => {
                self.repair_instruction_input.clear();
                self.active_tab = DetailTab::Timeline;
            }
            Err(err) => {
                self.pending_toasts.push(PendingToast {
                    message: err.to_string(),
                    is_error: true,
                });
            }
        }
    }

    pub fn sync_meta(&self) {
        let appearance_str = match self.appearance {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
            Appearance::System => "system",
        };
        let settings = WorkspaceSettings {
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
                    self.pending_toasts.push(PendingToast { message, is_error });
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

    fn render_top_bar(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        let summary = FleetSummary::from_tasks(&self.tasks);
        let project_label = self
            .selected_project()
            .map(|p| format!("{} ({})", p.name, p.base_branch));

        ui.row()
            .w_fill()
            .px(16)
            .py(10)
            .gap(12)
            .items_center()
            .bg(t.surface)
            .children(|ui| {
                ui.icon(IconName::Layers).size(18).text_color(t.accent);
                ui.heading("CPUI Agent");

                if let Some(label) = project_label {
                    ui.badge(label).icon(IconName::GitBranch);
                }

                let mut mode = self.view_mode;
                ui.segmented(&mut mode).small().children(|s| {
                    s.item(ViewMode::FleetBoard, "Fleet Board")
                        .icon(IconName::Layers);
                    s.item(ViewMode::SessionDetail, "Session Detail")
                        .icon(IconName::Terminal);
                });
                self.view_mode = mode;

                ui.spacer();

                if summary.running > 0 {
                    ui.badge(format!("{} running", summary.running)).primary();
                }
                let queued_total = summary.queued + summary.waiting;
                if queued_total > 0 {
                    ui.badge(format!("{queued_total} queued"));
                }
                if summary.awaiting_approval > 0 {
                    ui.badge(format!("{} awaiting review", summary.awaiting_approval))
                        .warning();
                }

                let mut appearance = self.appearance;
                if ui
                    .select(&mut appearance, &APPEARANCE_OPTIONS)
                    .w(108)
                    .small()
                    .changed()
                {
                    self.appearance = appearance;
                    ui.set_appearance(appearance);
                    self.sync_meta();
                }
            });
        ui.separator();
    }
}

impl App for CpuiAgentApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.waker_registered {
            let waker = ui.waker();
            self.orchestrator
                .set_wake_callback(Arc::new(move || waker.wake()));
            self.waker_registered = true;
        }

        self.drain_events(ui);

        let t = ui.theme();
        ui.column().fill().bg(t.background).children(|ui| {
            self.render_top_bar(ui);

            let mut sidebar_w = self.sidebar_width;
            ui.column().fill().children(|ui| {
                ui.resizable(&mut sidebar_w)
                    .min(260)
                    .max(420)
                    .first(|ui| {
                        views::sidebar::render_sidebar(self, ui);
                    })
                    .second(|ui| match self.view_mode {
                        ViewMode::FleetBoard => views::board::render_board(self, ui),
                        ViewMode::SessionDetail => views::workspace::render_workspace(self, ui),
                    });
            });
            self.sidebar_width = sidebar_w;
        });
    }
}

pub fn tinted(base: Color, tint: Color, amount: f32) -> Color {
    base.mix(tint, amount)
}
