use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum PersistenceError {
    #[error("persistence I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("persistence JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedProject {
    pub id: String,
    pub name: String,
    pub path: String,
    pub base_branch: String,
    pub default_check_command: String,
    pub is_demo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedFileDiffStat {
    pub path: String,
    pub kind: String,
    pub additions: usize,
    pub deletions: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedTimelineEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub attempt: u32,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub passed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedCheckRun {
    pub attempt: u32,
    pub command: String,
    pub passed: bool,
    pub exit_code: i32,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedTask {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub prompt: String,
    pub check_command: String,
    pub adapter_id: String,
    #[serde(default)]
    pub worker_adapter_id: String,
    #[serde(default)]
    pub reviewer_adapter_id: String,
    #[serde(default)]
    pub depends_on: Option<String>,
    pub status: String,
    pub status_detail: Option<String>,
    pub attempt: u32,
    pub max_attempts: u32,
    pub branch_name: Option<String>,
    pub worktree_path: Option<String>,
    pub repo_path: String,
    pub base_branch: String,
    pub base_commit: Option<String>,
    pub merge_commit: Option<String>,
    pub timeline: Vec<PersistedTimelineEntry>,
    pub check_runs: Vec<PersistedCheckRun>,
    pub diff_files: Vec<PersistedFileDiffStat>,
    pub total_additions: usize,
    pub total_deletions: usize,
    pub unified_diff: String,
    pub review_summary: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

fn default_max_concurrency() -> usize {
    2
}

fn default_native_stance() -> String {
    "lead_advisor".to_string()
}

fn default_native_tier() -> String {
    "frontier".to_string()
}

fn default_native_model_hint() -> String {
    "astra".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedNativeAgentConfig {
    #[serde(default = "default_native_stance")]
    pub stance: String,
    #[serde(default = "default_native_tier")]
    pub capability_tier: String,
    #[serde(default = "default_native_model_hint")]
    pub model_hint: String,
    #[serde(default)]
    pub custom_notes: String,
}

impl Default for PersistedNativeAgentConfig {
    fn default() -> Self {
        Self {
            stance: default_native_stance(),
            capability_tier: default_native_tier(),
            model_hint: default_native_model_hint(),
            custom_notes: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedAgentProfile {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    pub program: String,
    #[serde(default)]
    pub args_template: Vec<String>,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub prompt_via_stdin: bool,
    #[serde(default)]
    pub install_command: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub capability_tier: String,
    #[serde(default)]
    pub model_hint: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub builtin_catalog: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiLanguage {
    #[serde(rename = "en-US", alias = "en")]
    English,
    #[default]
    #[serde(rename = "zh-CN", other)]
    SimplifiedChinese,
}

impl UiLanguage {
    pub fn tag(self) -> &'static str {
        match self {
            Self::SimplifiedChinese => "zh-CN",
            Self::English => "en-US",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceSettings {
    /// A missing pair in legacy files means "open the most recent chat".
    #[serde(default)]
    pub selected_chat_id: Option<String>,
    #[serde(default)]
    pub selected_agent_id: Option<String>,
    #[serde(default)]
    pub language: UiLanguage,
    pub appearance: String,
    pub sidebar_width: f32,
    pub step_delay_ms: u64,
    #[serde(default = "default_max_concurrency")]
    pub max_concurrency: usize,
}

impl Default for WorkspaceSettings {
    fn default() -> Self {
        Self {
            selected_chat_id: None,
            selected_agent_id: None,
            language: UiLanguage::default(),
            appearance: "system".to_string(),
            sidebar_width: 248.0,
            step_delay_ms: 200,
            max_concurrency: default_max_concurrency(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedWorkspace {
    pub schema_version: u32,
    pub projects: Vec<PersistedProject>,
    pub selected_project_id: Option<String>,
    pub tasks: Vec<PersistedTask>,
    pub settings: WorkspaceSettings,
    #[serde(default)]
    pub agent_profiles: Vec<PersistedAgentProfile>,
    #[serde(default)]
    pub native_agent: PersistedNativeAgentConfig,
}

impl Default for PersistedWorkspace {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            projects: Vec::new(),
            selected_project_id: None,
            tasks: Vec::new(),
            settings: WorkspaceSettings::default(),
            agent_profiles: Vec::new(),
            native_agent: PersistedNativeAgentConfig::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct JsonFileStore {
    path: PathBuf,
}

// On Windows an overlapping open or replacement of the destination can
// return ERROR_ACCESS_DENIED. Only guard reads and the final rename. Each
// writer can prepare its own temporary file without holding this lock.
#[cfg(windows)]
fn workspace_file_guard() -> std::sync::MutexGuard<'static, ()> {
    static ACCESS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ACCESS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl JsonFileStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn default_data_dir() -> PathBuf {
        #[cfg(windows)]
        {
            if let Some(local) = env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
                return PathBuf::from(local).join("cpui-agent");
            }
            if let Some(roaming) = env::var_os("APPDATA").filter(|v| !v.is_empty()) {
                return PathBuf::from(roaming).join("cpui-agent");
            }
            if let Some(profile) = env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("cpui-agent");
            }
        }
        #[cfg(not(windows))]
        {
            if let Some(xdg) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
                return PathBuf::from(xdg).join("cpui-agent");
            }
            if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("cpui-agent");
            }
        }
        env::temp_dir().join("cpui-agent")
    }

    pub fn load(&self) -> Result<PersistedWorkspace, PersistenceError> {
        let raw = {
            #[cfg(windows)]
            let _guard = workspace_file_guard();
            match fs::read_to_string(&self.path) {
                Ok(raw) => raw,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(PersistedWorkspace::default());
                }
                Err(err) => return Err(err.into()),
            }
        };
        let mut workspace: PersistedWorkspace = serde_json::from_str(&raw)?;
        mark_inflight_tasks_interrupted(&mut workspace);
        Ok(workspace)
    }

    pub fn save(&self, workspace: &PersistedWorkspace) -> Result<(), PersistenceError> {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        // A private file per save prevents another writer from renaming our
        // temporary file. Keep it beside the destination for an atomic replace.
        let serialized = serde_json::to_vec_pretty(workspace)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(&serialized)?;
        // Close the writer before publishing its path. A subsequent save can
        // then replace the new destination as soon as the rename completes.
        let path = tmp.into_temp_path();
        #[cfg(windows)]
        let _guard = workspace_file_guard();
        path.persist(&self.path).map_err(|err| err.error)?;
        Ok(())
    }
}

pub fn mark_inflight_tasks_interrupted(workspace: &mut PersistedWorkspace) {
    for task in &mut workspace.tasks {
        let is_inflight = matches!(
            task.status.as_str(),
            "queued"
                | "waiting_for_dependency"
                | "creating_worktree"
                | "worker_running"
                | "checks_running"
                | "reviewer_running"
                | "paused"
                | "merging"
        );
        if is_inflight {
            let previous = task.status.clone();
            task.status = "interrupted".to_string();
            task.status_detail = Some(previous.clone());
            let next_id = task.timeline.iter().map(|e| e.id).max().unwrap_or(0) + 1;
            task.timeline.push(PersistedTimelineEntry {
                id: next_id,
                timestamp_ms: task.updated_at_ms,
                attempt: task.attempt,
                kind: "system".to_string(),
                title: "Session interrupted".to_string(),
                detail: format!(
                    "Previous session ended while task was in stage `{previous}`. You can inspect, resume, or discard its worktree."
                ),
                passed: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    fn sample_task(id: &str, status: &str) -> PersistedTask {
        PersistedTask {
            id: id.to_string(),
            project_id: "proj-1".to_string(),
            title: "Sample".to_string(),
            prompt: "Do work".to_string(),
            check_command: "python3 -m unittest".to_string(),
            adapter_id: "scripted-mvp".to_string(),
            worker_adapter_id: "scripted-mvp".to_string(),
            reviewer_adapter_id: "scripted-fast".to_string(),
            depends_on: Some("task-000".to_string()),
            status: status.to_string(),
            status_detail: None,
            attempt: 1,
            max_attempts: 3,
            branch_name: Some(format!("cpui-agent/{id}")),
            worktree_path: Some(format!("/tmp/wt/{id}")),
            repo_path: "/tmp/repo".to_string(),
            base_branch: "main".to_string(),
            base_commit: Some("abc123".to_string()),
            merge_commit: None,
            timeline: vec![PersistedTimelineEntry {
                id: 1,
                timestamp_ms: 1000,
                attempt: 1,
                kind: "worker_message".to_string(),
                title: "Worker".to_string(),
                detail: "Started".to_string(),
                passed: None,
            }],
            check_runs: vec![PersistedCheckRun {
                attempt: 1,
                command: "python3 -m unittest".to_string(),
                passed: false,
                exit_code: 1,
                duration_ms: 42,
                stdout: String::new(),
                stderr: "ZeroDivisionError".to_string(),
            }],
            diff_files: vec![PersistedFileDiffStat {
                path: "pricing.py".to_string(),
                kind: "modified".to_string(),
                additions: 4,
                deletions: 0,
            }],
            total_additions: 4,
            total_deletions: 0,
            unified_diff: "+if max_discount_cents".to_string(),
            review_summary: Some("Needs guard".to_string()),
            created_at_ms: 1000,
            updated_at_ms: 1500,
        }
    }

    #[test]
    fn round_trip_save_and_load_preserves_workspace_data() {
        let tmp = tempdir().unwrap();
        let store = JsonFileStore::new(tmp.path().join("workspace.json"));

        let ws = PersistedWorkspace {
            schema_version: SCHEMA_VERSION,
            projects: vec![PersistedProject {
                id: "proj-1".to_string(),
                name: "mini-pricing".to_string(),
                path: "/tmp/repo".to_string(),
                base_branch: "main".to_string(),
                default_check_command: "python3 -m unittest".to_string(),
                is_demo: true,
            }],
            selected_project_id: Some("proj-1".to_string()),
            tasks: vec![sample_task("task-001", "awaiting_approval")],
            settings: WorkspaceSettings {
                selected_chat_id: Some("task-001".into()),
                selected_agent_id: Some("scripted-mvp".into()),
                language: UiLanguage::English,
                appearance: "dark".to_string(),
                sidebar_width: 320.0,
                step_delay_ms: 150,
                max_concurrency: 3,
            },
            agent_profiles: vec![PersistedAgentProfile {
                id: "custom-cli".to_string(),
                display_name: "Custom CLI".to_string(),
                description: "User-installed CLI".to_string(),
                program: "my-agent".to_string(),
                args_template: vec!["-p".to_string(), "{prompt}".to_string()],
                protocol: "cli_prompt".to_string(),
                prompt_via_stdin: false,
                install_command: "npm i -g my-agent".to_string(),
                homepage: String::new(),
                capability_tier: "frontier".to_string(),
                model_hint: "astra".to_string(),
                enabled: true,
                builtin_catalog: false,
            }],
            native_agent: PersistedNativeAgentConfig {
                stance: "deputy".to_string(),
                capability_tier: "frontier".to_string(),
                model_hint: "astra".to_string(),
                custom_notes: "Keep feedback brief.".to_string(),
            },
        };

        store.save(&ws).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded, ws);
    }

    #[test]
    fn concurrent_saves_publish_only_complete_snapshots() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("workspace.json");
        let snapshots = ["task-a", "task-b"].map(|id| PersistedWorkspace {
            tasks: vec![sample_task(id, "awaiting_approval")],
            ..PersistedWorkspace::default()
        });
        let start = std::sync::Barrier::new(2);
        let write = |ws: &PersistedWorkspace| {
            let store = JsonFileStore::new(path.clone());
            start.wait();
            for _ in 0..8 {
                store.save(ws).unwrap();
                // The other writer may have won, but readers must always see
                // one complete snapshot.
                assert!(snapshots.contains(&store.load().unwrap()));
            }
        };
        std::thread::scope(|scope| {
            scope.spawn(|| write(&snapshots[0]));
            write(&snapshots[1]);
        });
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn inflight_tasks_transition_to_interrupted_on_load() {
        let tmp = tempdir().unwrap();
        let store = JsonFileStore::new(tmp.path().join("workspace.json"));

        let ws = PersistedWorkspace {
            tasks: vec![
                sample_task("task-run", "worker_running"),
                sample_task("task-wait", "waiting_for_dependency"),
                sample_task("task-done", "awaiting_approval"),
            ],
            ..PersistedWorkspace::default()
        };
        store.save(&ws).unwrap();

        let loaded = store.load().unwrap();
        let run_task = loaded.tasks.iter().find(|t| t.id == "task-run").unwrap();
        assert_eq!(run_task.status, "interrupted");
        assert_eq!(run_task.status_detail.as_deref(), Some("worker_running"));
        assert_eq!(run_task.timeline.len(), 2);
        assert!(run_task.timeline[1].title.contains("interrupted"));

        let wait_task = loaded.tasks.iter().find(|t| t.id == "task-wait").unwrap();
        assert_eq!(wait_task.status, "interrupted");
        assert_eq!(
            wait_task.status_detail.as_deref(),
            Some("waiting_for_dependency")
        );

        let done_task = loaded.tasks.iter().find(|t| t.id == "task-done").unwrap();
        assert_eq!(done_task.status, "awaiting_approval");
    }

    #[test]
    fn language_tags_are_stable_and_unknown_languages_fall_back_to_chinese() {
        for language in [UiLanguage::SimplifiedChinese, UiLanguage::English] {
            assert_eq!(serde_json::to_value(language).unwrap(), language.tag());
        }
        assert_eq!(
            serde_json::from_str::<UiLanguage>(r#""en""#).unwrap(),
            UiLanguage::English
        );
        assert_eq!(
            serde_json::from_str::<UiLanguage>(r#""unknown""#).unwrap(),
            UiLanguage::SimplifiedChinese
        );
    }

    #[test]
    fn loads_legacy_v1_json_without_new_optional_fields() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("workspace.json");
        let legacy_json = r#"{
  "schema_version": 1,
  "projects": [],
  "selected_project_id": null,
  "tasks": [
    {
      "id": "task-001",
      "project_id": "proj-1",
      "title": "Legacy Task",
      "prompt": "Old schema",
      "check_command": "python3 -m unittest",
      "adapter_id": "scripted-mvp",
      "status": "awaiting_approval",
      "status_detail": null,
      "attempt": 2,
      "max_attempts": 3,
      "branch_name": "cpui-agent/task-001",
      "worktree_path": "/tmp/wt/task-001",
      "repo_path": "/tmp/repo",
      "base_branch": "main",
      "base_commit": "abc123",
      "merge_commit": null,
      "timeline": [],
      "check_runs": [],
      "diff_files": [],
      "total_additions": 0,
      "total_deletions": 0,
      "unified_diff": "",
      "review_summary": null,
      "created_at_ms": 1000,
      "updated_at_ms": 1200
    }
  ],
  "settings": {
    "appearance": "system",
    "sidebar_width": 300.0,
    "step_delay_ms": 200
  }
}"#;
        fs::write(&path, legacy_json).unwrap();
        let loaded = JsonFileStore::new(path).load().unwrap();
        assert_eq!(loaded.settings.language, UiLanguage::SimplifiedChinese);
        assert_eq!(loaded.settings.max_concurrency, 2);
        assert_eq!(loaded.tasks.len(), 1);
        assert_eq!(loaded.tasks[0].depends_on, None);
        assert_eq!(loaded.tasks[0].worker_adapter_id, "");
        assert_eq!(loaded.tasks[0].reviewer_adapter_id, "");
        assert!(loaded.agent_profiles.is_empty());
        assert_eq!(loaded.native_agent.stance, "lead_advisor");
        assert_eq!(loaded.native_agent.capability_tier, "frontier");
        assert_eq!(loaded.native_agent.model_hint, "astra");
    }
}
