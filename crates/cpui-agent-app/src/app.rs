use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use cpui::{App, Appearance, Color, IconName, Ui};
use cpui_agent_orchestrator::{
    NewTaskRequest, Orchestrator, OrchestratorConfig, OrchestratorEvent, RetryPolicy, TaskRecord,
    TaskStatus,
};
use cpui_agent_persistence::{JsonFileStore, PersistedProject, WorkspaceSettings};
use cpui_agent_runtime::ScriptedAdapter;
use cpui_agent_workspace::{
    DemoRepoFixture, GitWorkspaceManager, WorkspaceService, default_demo_check_command,
};

use crate::views;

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
        let step_delay_ms = config.step_delay.as_millis() as u64;

        let projects = loaded.projects.clone();
        let selected_project_id = loaded.selected_project_id.clone();

        let (repo_path_input, check_command_input) = projects
            .iter()
            .find(|p| Some(&p.id) == selected_project_id.as_ref())
            .map(|p| (p.path.clone(), p.default_check_command.clone()))
            .unwrap_or_else(|| (String::new(), default_demo_check_command()));

        let workspace_mgr = Arc::new(GitWorkspaceManager::new());
        let adapter = Arc::new(ScriptedAdapter::new(config.step_delay));
        let (event_tx, event_rx) = mpsc::channel();

        let orchestrator = Orchestrator::with_initial_workspace(
            OrchestratorConfig {
                worktrees_root,
                retry_policy: RetryPolicy::default(),
                adapter,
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
            })
            .map_err(|e| {
                let msg = e.to_string();
                self.inline_error = Some(msg.clone());
                msg
            })?;

        self.selected_task_id = Some(task_id.clone());
        self.active_tab = DetailTab::Timeline;
        self.inline_error = None;
        Ok(task_id)
    }

    pub fn run_demo_mvp(&mut self) -> Result<String, String> {
        self.init_demo_repo()?;
        self.start_task_from_composer()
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
        let active_count = self
            .tasks
            .iter()
            .filter(|task| task.status.is_active())
            .count();
        let approval_count = self
            .tasks
            .iter()
            .filter(|task| task.status == TaskStatus::AwaitingApproval)
            .count();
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

                ui.spacer();

                if active_count > 0 {
                    ui.badge(format!("{active_count} active")).primary();
                }
                if approval_count > 0 {
                    ui.badge(format!("{approval_count} awaiting review"))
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
                    .second(|ui| {
                        views::workspace::render_workspace(self, ui);
                    });
            });
            self.sidebar_width = sidebar_w;
        });
    }
}

pub fn tinted(base: Color, tint: Color, amount: f32) -> Color {
    base.mix(tint, amount)
}
