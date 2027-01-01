use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use cpui::i18n::Message;
use cpui::{App, Appearance, Color, IconName, Ui, t};
use cpui_agent_orchestrator::{
    NewTaskRequest, Orchestrator, OrchestratorConfig, OrchestratorEvent, RetryPolicy, TaskRecord,
};
use cpui_agent_persistence::{
    JsonFileStore, PersistedAgentProfile, PersistedNativeAgentConfig, PersistedProject, UiLanguage,
    WorkspaceSettings,
};
use cpui_agent_runtime::{
    AdapterInfo, AdapterRegistry, AgentProbeStatus, AgentProfile, AgentProtocol,
    ModelCapabilityTier, NativeAgentConfig, NativeStance, merge_with_builtin_catalog, probe_agent,
    run_install_command, split_args_template,
};
use cpui_agent_tools::{
    AiElementKind, BrowserAccessPolicy, BrowserError, BrowserPage, HttpMethod, ShellBlock,
    ShellGuardDecision, ShellPolicyMode, ShellRunOptions, ShellScope, evaluate_shell_policy,
    execute_shell_command, fetch_page, submit_form_url,
};
use cpui_agent_workspace::{
    DemoRepoFixture, GitWorkspaceManager, RepoInfo, WorkspaceError, WorkspaceService,
    default_demo_check_command,
};

use crate::i18n::{self, choices};
use crate::{brand, views};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    FleetBoard,
    SessionDetail,
    Agents,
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
    Terminal,
    DiffReview,
    Checks,
    Workspace,
}

pub const DETAIL_TABS: [(DetailTab, &str); 4] = [
    (DetailTab::DiffReview, "pane-diff"),
    (DetailTab::Terminal, "pane-shell"),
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

pub const CONCURRENCY_OPTIONS: [(usize, &str); 4] = [
    (1, "workers-one"),
    (2, "workers-two"),
    (3, "workers-three"),
    (4, "workers-four"),
];

pub const STANCE_OPTIONS: [(NativeStance, &str); 2] = [
    (NativeStance::LeadAdvisor, "stance-advisor"),
    (NativeStance::Deputy, "stance-deputy"),
];

pub const CAPABILITY_OPTIONS: [(ModelCapabilityTier, &str); 3] = [
    (ModelCapabilityTier::Frontier, "tier-frontier"),
    (ModelCapabilityTier::Standard, "tier-standard"),
    (ModelCapabilityTier::Guided, "tier-guided"),
];

pub const PROTOCOL_OPTIONS: [(AgentProtocol, &str); 2] = [
    (AgentProtocol::CliPrompt, "protocol-cli"),
    (AgentProtocol::PiJsonl, "protocol-pi"),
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
    AgentProbeCompleted {
        id: String,
        status: AgentProbeStatus,
    },
    AgentScanCompleted,
    AgentInstallChunk {
        id: String,
        line: String,
    },
    AgentInstallFinished {
        id: String,
        exit_code: Result<i32, String>,
        probe: Option<AgentProbeStatus>,
    },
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
struct ProjectDraft {
    title: String,
    prompt: String,
    check_command: String,
    dependency: Option<String>,
}

pub struct CpuiAgentApp {
    pub data_dir: PathBuf,
    pub orchestrator: Orchestrator,
    pub workspace_mgr: Arc<GitWorkspaceManager>,
    event_rx: Receiver<OrchestratorEvent>,
    workbench_tx: Sender<WorkbenchEvent>,
    workbench_rx: Receiver<WorkbenchEvent>,
    wake_cb: Option<WakeCallback>,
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

    pub adapter_infos: Vec<AdapterInfo>,
    pub selected_worker_adapter: String,
    pub selected_reviewer_adapter: String,
    pub selected_dependency_task: Option<String>,
    pub max_concurrency: usize,
    pub repair_instruction_input: String,

    // Native Agent & Adaptive Prompt Engine state
    pub native_agent_config: NativeAgentConfig,
    pub show_prompt_preview: bool,

    // BYO-Agent Hub state
    pub agent_profiles: Vec<AgentProfile>,
    pub agent_probes: HashMap<String, AgentProbeStatus>,
    pub agent_install_logs: HashMap<String, Vec<String>>,
    pub installing_agent_id: Option<String>,
    pub scanning_agents: bool,
    pub custom_agent_id: String,
    pub custom_agent_name: String,
    pub custom_agent_program: String,
    pub custom_agent_args: String,
    pub custom_agent_install_cmd: String,
    pub custom_agent_protocol: AgentProtocol,
    pub custom_agent_capability: ModelCapabilityTier,
    pub custom_agent_model_hint: String,
    pub custom_agent_stdin: bool,

    // AI Shell state
    pub shell_scope: ShellScope,
    pub shell_policy: ShellPolicyMode,
    pub shell_command_input: String,
    pub shell_blocks: Vec<ShellBlock>,
    pub shell_next_seq: u64,
    pub shell_running_id: Option<String>,
    pub shell_running_command: String,
    pub shell_running_output: Vec<String>,
    shell_cancel_flag: Option<Arc<AtomicBool>>,
    pub shell_pending_approval: Option<(String, String, String)>,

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
    pub show_session_filter: bool,
    pub show_task_options: bool,
    pub show_timeline: bool,
    pub collapsed_projects: HashSet<String>,
    project_drafts: HashMap<String, ProjectDraft>,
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

        let (repo_path_input, check_command_input) = projects
            .iter()
            .find(|p| Some(&p.id) == selected_project_id.as_ref())
            .map(|p| (p.path.clone(), p.default_check_command.clone()))
            .unwrap_or_else(|| (String::new(), default_demo_check_command()));

        let native_agent_config = persisted_to_native(&loaded.native_agent);
        let saved_profiles: Vec<AgentProfile> = loaded
            .agent_profiles
            .iter()
            .map(persisted_to_profile)
            .collect();
        let agent_profiles = merge_with_builtin_catalog(saved_profiles);

        let workspace_mgr = Arc::new(GitWorkspaceManager::new());
        let mut adapters = AdapterRegistry::default_mvp(config.step_delay);
        adapters.sync_native_agent(&native_agent_config);
        adapters.sync_profiles(&agent_profiles);
        let adapter_infos = adapters.list_infos();
        let default_adapter_id = adapter_infos
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_else(|| "scripted-mvp".to_string());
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
        let selected_task_id = tasks
            .iter()
            .rev()
            .find(|task| {
                selected_project_id.is_none() || task.repo_path == Path::new(&repo_path_input)
            })
            .map(|task| task.id.clone());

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
            adapter_infos,
            selected_worker_adapter: default_adapter_id.clone(),
            selected_reviewer_adapter: default_adapter_id,
            selected_dependency_task: None,
            max_concurrency,
            repair_instruction_input: String::new(),
            native_agent_config,
            show_prompt_preview: false,
            agent_profiles,
            agent_probes: HashMap::new(),
            agent_install_logs: HashMap::new(),
            installing_agent_id: None,
            scanning_agents: false,
            custom_agent_id: String::new(),
            custom_agent_name: String::new(),
            custom_agent_program: String::new(),
            custom_agent_args: "-p {prompt}".to_string(),
            custom_agent_install_cmd: String::new(),
            custom_agent_protocol: AgentProtocol::CliPrompt,
            custom_agent_capability: ModelCapabilityTier::Frontier,
            custom_agent_model_hint: "astra".to_string(),
            custom_agent_stdin: false,
            shell_scope: ShellScope::SelectedWorktree,
            shell_policy: ShellPolicyMode::WorkspaceScoped,
            shell_command_input: String::new(),
            shell_blocks: Vec::new(),
            shell_next_seq: 1,
            shell_running_id: None,
            shell_running_command: String::new(),
            shell_running_output: Vec::new(),
            shell_cancel_flag: None,
            shell_pending_approval: None,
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
            inspector_open: true,
            show_project_form: false,
            opening_project: false,
            raw_diff: false,
            show_session_filter: false,
            show_task_options: false,
            show_timeline: false,
            collapsed_projects: HashSet::new(),
            project_drafts: HashMap::new(),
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
        if self.selected_project_id.as_deref() != Some(&project.id) {
            if let Some(previous) = self.selected_project_id.take() {
                self.project_drafts.insert(
                    previous,
                    ProjectDraft {
                        title: std::mem::take(&mut self.task_title_input),
                        prompt: std::mem::take(&mut self.task_prompt_input),
                        check_command: std::mem::take(&mut self.check_command_input),
                        dependency: self.selected_dependency_task.take(),
                    },
                );
                let draft =
                    self.project_drafts
                        .remove(&project.id)
                        .unwrap_or_else(|| ProjectDraft {
                            check_command: project.default_check_command.clone(),
                            ..ProjectDraft::default()
                        });
                self.task_title_input = draft.title;
                self.task_prompt_input = draft.prompt;
                self.check_command_input = draft.check_command;
                self.selected_dependency_task = draft.dependency;
            }
            self.shell_pending_approval = None;
            self.selected_project_id = Some(project.id.clone());
        }
        self.repo_path_input = project.path.clone();
        self.inline_error = None;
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
            self.shell_pending_approval = None;
            self.selected_task_id = next;
        }
        self.selected_diff_file = None;
        self.timeline_filter = TimelineFilter::All;
        self.show_timeline = false;
        self.view_mode = ViewMode::SessionDetail;
    }

    pub fn select_task(&mut self, task_id: String) {
        if let Some(task) = self.tasks.iter().find(|t| t.id == task_id)
            && let Some(project) = self
                .projects
                .iter()
                .find(|p| task.repo_path == Path::new(&p.path))
            && Some(&project.id) != self.selected_project_id.as_ref()
        {
            let id = project.id.clone();
            self.select_project(&id);
        }
        self.focus_thread(Some(task_id));
    }

    pub fn new_thread(&mut self) {
        self.focus_thread(None);
        self.show_task_options = false;
        self.inline_error = None;
    }

    pub fn send_thread(&mut self) {
        let prompt = self.task_prompt_input.trim();
        if prompt.is_empty() {
            self.inline_error = Some(t!("prompt-empty"));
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
            self.selected_dependency_task = None;
            self.show_task_options = false;
            self.show_timeline = false;
            self.view_mode = ViewMode::SessionDetail;
            if let Some(project) = &self.selected_project_id {
                self.collapsed_projects.remove(project);
            }
        }
    }

    // ---- Native Agent & BYO-Agent Hub ----

    pub fn sync_native_to_orchestrator(&self) {
        let persisted = native_to_persisted(&self.native_agent_config);
        self.orchestrator
            .sync_native_agent(&self.native_agent_config, persisted);
    }

    pub fn refresh_adapter_infos(&mut self) {
        self.adapter_infos = self.orchestrator.adapter_infos();
        if !self
            .adapter_infos
            .iter()
            .any(|a| a.id == self.selected_worker_adapter)
        {
            self.selected_worker_adapter = "scripted-mvp".to_string();
        }
        if !self
            .adapter_infos
            .iter()
            .any(|a| a.id == self.selected_reviewer_adapter)
        {
            self.selected_reviewer_adapter = "scripted-mvp".to_string();
        }
    }

    pub fn sync_agents_to_orchestrator(&mut self) {
        let persisted: Vec<PersistedAgentProfile> = self
            .agent_profiles
            .iter()
            .map(profile_to_persisted)
            .collect();
        self.orchestrator
            .sync_agent_profiles(&self.agent_profiles, persisted);
        self.refresh_adapter_infos();
    }

    pub fn scan_agents(&mut self) {
        if self.scanning_agents {
            return;
        }
        self.scanning_agents = true;
        let profiles = self.agent_profiles.clone();
        let tx = self.workbench_tx.clone();
        let wake = self.wake_cb.clone();
        thread::spawn(move || {
            for profile in profiles {
                let status = probe_agent(&profile);
                let _ = tx.send(WorkbenchEvent::AgentProbeCompleted {
                    id: profile.id,
                    status,
                });
                if let Some(cb) = &wake {
                    cb();
                }
            }
            let _ = tx.send(WorkbenchEvent::AgentScanCompleted);
            if let Some(cb) = &wake {
                cb();
            }
        });
    }

    pub fn probe_single_agent(&mut self, id: &str) {
        let Some(profile) = self.agent_profiles.iter().find(|p| p.id == id).cloned() else {
            return;
        };
        let tx = self.workbench_tx.clone();
        let wake = self.wake_cb.clone();
        thread::spawn(move || {
            let status = probe_agent(&profile);
            let _ = tx.send(WorkbenchEvent::AgentProbeCompleted {
                id: profile.id,
                status,
            });
            if let Some(cb) = &wake {
                cb();
            }
        });
    }

    pub fn install_agent(&mut self, id: &str) {
        if self.installing_agent_id.is_some() {
            return;
        }
        let Some(profile) = self.agent_profiles.iter().find(|p| p.id == id).cloned() else {
            return;
        };
        let cmd = profile.install_command.trim().to_string();
        if cmd.is_empty() {
            self.pending_toasts.push(PendingToast {
                message: t!("install-required", id = id).to_string(),
                is_error: true,
            });
            return;
        }

        self.installing_agent_id = Some(id.to_string());
        self.agent_install_logs
            .insert(id.to_string(), vec![format!("$ {cmd}")]);
        let tx = self.workbench_tx.clone();
        let wake = self.wake_cb.clone();
        thread::spawn(move || {
            let id_clone = profile.id.clone();
            let res = run_install_command(&cmd, &mut |line| {
                let _ = tx.send(WorkbenchEvent::AgentInstallChunk {
                    id: id_clone.clone(),
                    line: line.to_string(),
                });
                if let Some(cb) = &wake {
                    cb();
                }
            })
            .map_err(|e| e.to_string());

            let probe = if matches!(res, Ok(0)) {
                Some(probe_agent(&profile))
            } else {
                None
            };
            let _ = tx.send(WorkbenchEvent::AgentInstallFinished {
                id: profile.id,
                exit_code: res,
                probe,
            });
            if let Some(cb) = &wake {
                cb();
            }
        });
    }

    pub fn toggle_agent_enabled(&mut self, id: &str) {
        if let Some(profile) = self.agent_profiles.iter_mut().find(|p| p.id == id) {
            profile.enabled = !profile.enabled;
            let message = if profile.enabled {
                t!("agent-enabled", id = id)
            } else {
                t!("agent-disabled", id = id)
            };
            self.pending_toasts.push(PendingToast {
                message: message.to_string(),
                is_error: false,
            });
            self.sync_agents_to_orchestrator();
        }
    }

    pub fn add_custom_agent(&mut self) {
        let id = self.custom_agent_id.trim().to_string();
        let program = self.custom_agent_program.trim().to_string();
        if id.is_empty() || program.is_empty() {
            self.pending_toasts.push(PendingToast {
                message: t!("agent-required").to_string(),
                is_error: true,
            });
            return;
        }
        if matches!(
            id.as_str(),
            "scripted-mvp" | "scripted-fast" | "native-agent"
        ) {
            self.pending_toasts.push(PendingToast {
                message: t!("agent-reserved", id = &id).to_string(),
                is_error: true,
            });
            return;
        }
        let display_name = if self.custom_agent_name.trim().is_empty() {
            id.clone()
        } else {
            self.custom_agent_name.trim().to_string()
        };
        let args_template = split_args_template(&self.custom_agent_args);
        let profile = AgentProfile {
            id: id.clone(),
            display_name,
            description: "User-registered custom agent CLI.".to_string(),
            program,
            args_template,
            protocol: self.custom_agent_protocol,
            prompt_via_stdin: self.custom_agent_stdin,
            install_command: self.custom_agent_install_cmd.trim().to_string(),
            homepage: String::new(),
            capability_tier: self.custom_agent_capability,
            model_hint: self.custom_agent_model_hint.trim().to_string(),
            enabled: true,
            builtin_catalog: false,
        };
        if let Some(existing) = self.agent_profiles.iter_mut().find(|p| p.id == id) {
            *existing = profile;
        } else {
            self.agent_profiles.push(profile);
        }
        self.custom_agent_id.clear();
        self.custom_agent_name.clear();
        self.custom_agent_program.clear();
        self.custom_agent_install_cmd.clear();
        self.sync_agents_to_orchestrator();
        self.pending_toasts.push(PendingToast {
            message: t!("agent-added", id = &id).to_string(),
            is_error: false,
        });
    }

    pub fn remove_agent_profile(&mut self, id: &str) {
        let before = self.agent_profiles.len();
        self.agent_profiles
            .retain(|p| p.id != id || p.builtin_catalog);
        if self.agent_profiles.len() < before {
            self.agent_probes.remove(id);
            self.agent_install_logs.remove(id);
            self.sync_agents_to_orchestrator();
            self.pending_toasts.push(PendingToast {
                message: t!("agent-removed", id = id).to_string(),
                is_error: false,
            });
        }
    }

    // ---- AI Shell ----

    pub fn resolved_shell_cwd(&self) -> (PathBuf, String) {
        if self.shell_scope == ShellScope::SelectedWorktree
            && let Some(task) = self.selected_task()
            && let Some(wt) = &task.worktree
            && wt.worktree_path.exists()
        {
            return (
                wt.worktree_path.clone(),
                t!("cwd-worktree", id = &task.id, branch = &wt.branch_name).to_string(),
            );
        }
        if let Some(proj) = self.selected_project() {
            let p = PathBuf::from(&proj.path);
            if p.exists() {
                return (
                    p,
                    t!("cwd-project", name = &proj.name, branch = &proj.base_branch).to_string(),
                );
            }
        }
        (self.data_dir.clone(), t!("cwd-data").to_string())
    }

    pub fn submit_shell_command(&mut self, bypass_policy: bool) {
        let command = self.shell_command_input.trim().to_string();
        if command.is_empty() || self.shell_running_id.is_some() {
            return;
        }
        self.execute_shell_string(command, bypass_policy);
    }

    pub fn run_shell_preset(&mut self, command: String) {
        if self.shell_running_id.is_some() {
            return;
        }
        self.shell_command_input = command.clone();
        self.execute_shell_string(command, false);
    }

    fn execute_shell_string(&mut self, command: String, bypass_policy: bool) {
        if !bypass_policy
            && let ShellGuardDecision::RequireApproval { reason, risk_level } =
                evaluate_shell_policy(&command, self.shell_policy)
        {
            self.shell_pending_approval = Some((command, reason, risk_level));
            return;
        }
        self.shell_pending_approval = None;

        let block_id = format!("cmd-{:03}", self.shell_next_seq);
        self.shell_next_seq += 1;
        let (cwd, scope_label) = self.resolved_shell_cwd();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.shell_cancel_flag = Some(Arc::clone(&cancel_flag));
        self.shell_running_id = Some(block_id.clone());
        self.shell_running_command = command.clone();
        self.shell_running_output.clear();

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
        if let Some((cmd, _, _)) = self.shell_pending_approval.take() {
            self.shell_command_input = cmd.clone();
            self.execute_shell_string(cmd, true);
        }
    }

    pub fn cancel_shell_command(&mut self) {
        if let Some(flag) = &self.shell_cancel_flag {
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
        self.sync_meta();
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
                        None if self.selected_project_id.is_some() => default_demo_check_command(),
                        None => self.check_command_input.trim().to_string(),
                    },
                    is_demo: existing.is_some_and(|p| p.is_demo),
                };
                self.projects.retain(|p| p.path != root_str);
                self.projects.insert(0, project.clone());
                self.activate_project(&project);
                self.show_project_form = false;
                self.new_thread();
                self.sync_meta();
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
            .map_err(|e| self.show_inline_error(i18n::task_error_message(e)))?;

        self.focus_thread(Some(task_id.clone()));
        self.active_tab = DetailTab::DiffReview;
        self.selected_diff_file = None;
        self.inline_error = None;
        Ok(task_id)
    }

    pub fn run_demo_mvp(&mut self) -> Result<String, String> {
        self.selected_worker_adapter = "scripted-mvp".to_string();
        self.selected_reviewer_adapter = "scripted-mvp".to_string();
        self.selected_dependency_task = None;
        self.init_demo_repo()?;
        let id = self.start_task_from_composer()?;
        self.task_title_input.clear();
        self.task_prompt_input.clear();
        Ok(id)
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
                title: t!("demo-title").to_string(),
                prompt: t!("demo-prompt").to_string(),
                check_command: check_cmd.clone(),
                worker_adapter_id: Some("scripted-mvp".to_string()),
                reviewer_adapter_id: Some("scripted-mvp".to_string()),
                depends_on: None,
            })
            .map_err(i18n::task_error)?;

        let id2 = self
            .orchestrator
            .start_task(NewTaskRequest {
                project_id: project.id.clone(),
                repo_path: base_repo.clone(),
                base_branch: project.base_branch.clone(),
                title: t!("demo-receipt-title").to_string(),
                prompt: t!("demo-receipt-prompt").to_string(),
                check_command: check_cmd.clone(),
                worker_adapter_id: Some("scripted-fast".to_string()),
                reviewer_adapter_id: Some("scripted-mvp".to_string()),
                depends_on: None,
            })
            .map_err(i18n::task_error)?;

        let id3 = self
            .orchestrator
            .start_task(NewTaskRequest {
                project_id: project.id,
                repo_path: base_repo,
                base_branch: project.base_branch,
                title: t!("demo-report-title").to_string(),
                prompt: t!("demo-report-prompt", id = &id1).to_string(),
                check_command: check_cmd,
                worker_adapter_id: Some("scripted-fast".to_string()),
                reviewer_adapter_id: Some("scripted-mvp".to_string()),
                depends_on: Some(id1.clone()),
            })
            .map_err(i18n::task_error)?;

        self.focus_thread(Some(id1.clone()));
        self.view_mode = ViewMode::FleetBoard;
        self.inline_error = None;
        self.pending_toasts.push(PendingToast {
            message: t!("fleet-launched", first = &id1, second = &id2, third = &id3).to_string(),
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
                self.show_timeline = false;
            }
            Err(err) => {
                self.pending_toasts.push(PendingToast {
                    message: i18n::task_error(err),
                    is_error: true,
                });
            }
        }
    }

    fn switch_language(&mut self, ui: &mut Ui<'_>) {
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
                WorkbenchEvent::AgentProbeCompleted { id, status } => {
                    self.agent_probes.insert(id, status);
                }
                WorkbenchEvent::AgentScanCompleted => {
                    self.scanning_agents = false;
                }
                WorkbenchEvent::AgentInstallChunk { id, line } => {
                    let logs = self.agent_install_logs.entry(id).or_default();
                    if logs.len() < 300 {
                        logs.push(line);
                    }
                }
                WorkbenchEvent::AgentInstallFinished {
                    id,
                    exit_code,
                    probe,
                } => {
                    if self.installing_agent_id.as_deref() == Some(id.as_str()) {
                        self.installing_agent_id = None;
                    }
                    let logs = self.agent_install_logs.entry(id.clone()).or_default();
                    match exit_code {
                        Ok(0) => {
                            logs.push(t!("install-ok").to_string());
                            if let Some(status) = probe {
                                let installed = status.installed;
                                self.agent_probes.insert(id.clone(), status);
                                if installed
                                    && let Some(p) =
                                        self.agent_profiles.iter_mut().find(|p| p.id == id)
                                {
                                    p.enabled = true;
                                }
                                self.sync_agents_to_orchestrator();
                            }
                            self.pending_toasts.push(PendingToast {
                                message: t!("installed-agent", id = &id).to_string(),
                                is_error: false,
                            });
                        }
                        Ok(code) => {
                            logs.push(t!("install-failed", code = code).to_string());
                            self.pending_toasts.push(PendingToast {
                                message: t!("install-exit", id = &id, code = code).to_string(),
                                is_error: true,
                            });
                        }
                        Err(err) => {
                            logs.push(t!("install-error", error = &err).to_string());
                            self.pending_toasts.push(PendingToast {
                                message: t!("install-agent-failed", id = &id, error = &err)
                                    .to_string(),
                                is_error: true,
                            });
                        }
                    }
                }
                WorkbenchEvent::ShellOutputChunk {
                    block_id,
                    line,
                    is_stderr,
                } => {
                    if self.shell_running_id.as_deref() == Some(block_id.as_str())
                        && self.shell_running_output.len() < 200
                    {
                        if is_stderr {
                            self.shell_running_output.push(format!("[stderr] {line}"));
                        } else {
                            self.shell_running_output.push(line);
                        }
                    }
                }
                WorkbenchEvent::ShellFinished { block } => {
                    let block = *block;
                    if self.shell_running_id.as_deref() == Some(block.id.as_str()) {
                        self.shell_running_id = None;
                        self.shell_running_command.clear();
                        self.shell_running_output.clear();
                        self.shell_cancel_flag = None;
                    }
                    self.shell_blocks.push(block);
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

    fn render_top_bar(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        let width = ui.window_size().0;
        ui.row()
            .w_fill()
            .px(12)
            .py(9)
            .gap(10)
            .items_center()
            .bg(t.surface)
            .children(|ui| {
                let sidebar = self.sidebar_visible(width);
                if ui
                    .button(t!("toggle-sidebar"))
                    .icon(if sidebar {
                        IconName::Sidebar
                    } else {
                        IconName::SidebarCollapsed
                    })
                    .icon_only()
                    .ghost()
                    .small()
                    .tooltip(t!("toggle-sidebar"))
                    .clicked()
                {
                    self.sidebar_open = !sidebar;
                    if self.sidebar_open && width < 1000.0 {
                        self.inspector_open = false;
                    }
                }
                let status = self
                    .selected_task()
                    .filter(|_| self.view_mode == ViewMode::SessionDetail)
                    .map(|task| &task.status);
                let (mark, label) = brand::toolbar_icon(status);
                ui.image(mark).size(24, 24).alt(&label).tooltip(label);
                ui.text(t!("app-title")).font_semibold().text_size(16);
                let mut mode = self.view_mode;
                ui.segmented(&mut mode).small().children(|s| {
                    s.item(ViewMode::SessionDetail, t!("thread-home"))
                        .icon(IconName::MessageSquare);
                    s.item(ViewMode::FleetBoard, t!("nav-board"))
                        .icon(IconName::Layers);
                    s.item(ViewMode::Agents, t!("nav-agents"))
                        .icon(IconName::Users);
                    s.item(ViewMode::AiBrowser, t!("nav-browser"))
                        .icon(IconName::Compass);
                });
                self.view_mode = mode;
                ui.spacer();
                if ui
                    .button(t!("switch-language"))
                    .icon(IconName::Globe)
                    .ghost()
                    .small()
                    .clicked()
                {
                    self.switch_language(ui);
                }
                let mut appearance = self.appearance;
                if ui
                    .select(&mut appearance, &choices(APPEARANCE_OPTIONS))
                    .w(102)
                    .small()
                    .changed()
                {
                    self.appearance = appearance;
                    ui.set_appearance(appearance);
                    self.sync_meta();
                }
                if mode == ViewMode::SessionDetail
                    && ui
                        .button(t!("toggle-inspector"))
                        .icon(if self.inspector_open {
                            IconName::PanelRight
                        } else {
                            IconName::PanelRightToEditor
                        })
                        .icon_only()
                        .ghost()
                        .small()
                        .tooltip(t!("toggle-inspector"))
                        .clicked()
                {
                    self.inspector_open = !self.inspector_open;
                }
            });
        ui.separator();
    }

    fn render_main(&mut self, ui: &mut Ui<'_>) {
        match self.view_mode {
            ViewMode::FleetBoard => views::board::render_board(self, ui),
            ViewMode::SessionDetail => views::workspace::render_workspace(self, ui),
            ViewMode::Agents => views::agents::render_agents(self, ui),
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
        self.drain_events(ui);
        if let Some([path]) = ui.file_dialog_result("choose-repo")
            && !self.opening_project
        {
            self.repo_path_input = path.to_string_lossy().into_owned();
            self.open_repo_from_input();
        }

        let t = ui.theme();
        ui.column().fill().bg(t.background).children(|ui| {
            self.render_top_bar(ui);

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

fn native_to_persisted(cfg: &NativeAgentConfig) -> PersistedNativeAgentConfig {
    PersistedNativeAgentConfig {
        stance: cfg.stance.as_str().to_string(),
        capability_tier: cfg.capability_tier.as_str().to_string(),
        model_hint: cfg.model_hint.clone(),
        custom_notes: cfg.custom_notes.clone(),
    }
}

fn persisted_to_native(p: &PersistedNativeAgentConfig) -> NativeAgentConfig {
    NativeAgentConfig {
        stance: NativeStance::from_persisted(&p.stance),
        capability_tier: ModelCapabilityTier::from_persisted(&p.capability_tier),
        model_hint: p.model_hint.clone(),
        custom_notes: p.custom_notes.clone(),
    }
}

fn profile_to_persisted(p: &AgentProfile) -> PersistedAgentProfile {
    PersistedAgentProfile {
        id: p.id.clone(),
        display_name: p.display_name.clone(),
        description: p.description.clone(),
        program: p.program.clone(),
        args_template: p.args_template.clone(),
        protocol: p.protocol.as_str().to_string(),
        prompt_via_stdin: p.prompt_via_stdin,
        install_command: p.install_command.clone(),
        homepage: p.homepage.clone(),
        capability_tier: p.capability_tier.as_str().to_string(),
        model_hint: p.model_hint.clone(),
        enabled: p.enabled,
        builtin_catalog: p.builtin_catalog,
    }
}

fn persisted_to_profile(p: &PersistedAgentProfile) -> AgentProfile {
    AgentProfile {
        id: p.id.clone(),
        display_name: p.display_name.clone(),
        description: p.description.clone(),
        program: p.program.clone(),
        args_template: p.args_template.clone(),
        protocol: AgentProtocol::from_persisted(&p.protocol),
        prompt_via_stdin: p.prompt_via_stdin,
        install_command: p.install_command.clone(),
        homepage: p.homepage.clone(),
        capability_tier: ModelCapabilityTier::from_persisted(&p.capability_tier),
        model_hint: p.model_hint.clone(),
        enabled: p.enabled,
        builtin_catalog: p.builtin_catalog,
    }
}
