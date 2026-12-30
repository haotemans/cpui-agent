use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cpui_agent_orchestrator::{
    NewTaskRequest, Orchestrator, OrchestratorConfig, RetryPolicy, TaskStatus,
};
use cpui_agent_persistence::JsonFileStore;
use cpui_agent_runtime::ScriptedAdapter;
use cpui_agent_workspace::{DemoRepoFixture, GitWorkspaceManager};
use tempfile::tempdir;

fn make_orchestrator(
    wt_root: std::path::PathBuf,
    store_path: std::path::PathBuf,
    step_delay: Duration,
) -> (
    Orchestrator,
    mpsc::Receiver<cpui_agent_orchestrator::OrchestratorEvent>,
) {
    let (tx, rx) = mpsc::channel();
    let orch = Orchestrator::new(
        OrchestratorConfig {
            worktrees_root: wt_root,
            retry_policy: RetryPolicy::default(),
            adapter: Arc::new(ScriptedAdapter::new(step_delay)),
            workspace: Arc::new(GitWorkspaceManager::new()),
            store: Some(Arc::new(JsonFileStore::new(store_path))),
        },
        tx,
    );
    (orch, rx)
}

fn wait_for_status(
    orch: &Orchestrator,
    task_id: &str,
    timeout: Duration,
    pred: impl Fn(&TaskStatus) -> bool,
) -> cpui_agent_orchestrator::TaskRecord {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(task) = orch.get_task(task_id)
            && pred(&task.status)
        {
            return task;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for status on {task_id}; last={:?}",
            orch.get_task(task_id).map(|t| t.status)
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn mvp_worker_fail_repair_pass_and_merge() {
    let tmp = tempdir().unwrap();
    let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
    let (orch, _rx) = make_orchestrator(
        tmp.path().join("worktrees"),
        tmp.path().join("workspace.json"),
        Duration::ZERO,
    );

    let task_id = orch
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path.clone(),
            base_branch: "main".to_string(),
            title: demo.default_task_title.clone(),
            prompt: demo.default_task_prompt.clone(),
            check_command: demo.default_check_command.clone(),
        })
        .unwrap();

    let awaiting = wait_for_status(&orch, &task_id, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });

    assert!(awaiting.worktree.is_some());
    assert_eq!(awaiting.check_runs.len(), 2);
    assert!(!awaiting.check_runs[0].passed);
    assert_ne!(awaiting.check_runs[0].exit_code, 0);
    assert!(awaiting.check_runs[1].passed);
    assert_eq!(awaiting.check_runs[1].exit_code, 0);
    assert!(
        awaiting
            .timeline
            .iter()
            .any(|e| e.title.contains("Changes Requested"))
    );
    assert!(
        awaiting
            .timeline
            .iter()
            .any(|e| e.title.contains("Approved"))
    );
    assert!(awaiting.diff.unified_diff.contains("pricing.py"));
    assert!(awaiting.merge_commit.is_none());

    // Main repo must NOT be modified before explicit approval.
    let main_pricing_before = fs::read_to_string(demo.repo_path.join("pricing.py")).unwrap();
    assert!(!main_pricing_before.contains("if parts <= 0"));

    orch.approve_and_merge(&task_id).unwrap();
    let merged = wait_for_status(&orch, &task_id, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::Merged { .. })
    });
    assert!(merged.merge_commit.is_some());

    // Verify merged main repo runs the newly added unit tests and passes.
    let out = Command::new(cpui_agent_workspace::PYTHON_BIN)
        .args([
            "-m",
            "unittest",
            "discover",
            "-s",
            ".",
            "-p",
            "test_*.py",
            "-v",
        ])
        .current_dir(&demo.repo_path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("test_apply_discount_respects_cap"));
    assert!(stderr.contains("test_split_total_rejects_non_positive_parts"));
}

#[test]
fn mvp_reject_discards_worktree_and_preserves_main() {
    let tmp = tempdir().unwrap();
    let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
    let original_pricing = fs::read_to_string(demo.repo_path.join("pricing.py")).unwrap();

    let (orch, _rx) = make_orchestrator(
        tmp.path().join("worktrees"),
        tmp.path().join("workspace.json"),
        Duration::ZERO,
    );

    let task_id = orch
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path.clone(),
            base_branch: "main".to_string(),
            title: demo.default_task_title,
            prompt: demo.default_task_prompt,
            check_command: demo.default_check_command,
        })
        .unwrap();

    let awaiting = wait_for_status(&orch, &task_id, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
    let wt_path = awaiting.worktree.unwrap().worktree_path;
    assert!(wt_path.exists());

    orch.reject_task(&task_id).unwrap();
    wait_for_status(&orch, &task_id, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::Rejected)
    });

    assert!(!wt_path.exists());
    assert_eq!(
        fs::read_to_string(demo.repo_path.join("pricing.py")).unwrap(),
        original_pricing
    );
}

#[test]
fn parallel_sessions_isolate_worktrees() {
    let tmp = tempdir().unwrap();
    let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
    let (orch, _rx) = make_orchestrator(
        tmp.path().join("worktrees"),
        tmp.path().join("workspace.json"),
        Duration::from_millis(10),
    );

    let req1 = NewTaskRequest {
        project_id: "proj-demo".to_string(),
        repo_path: demo.repo_path.clone(),
        base_branch: "main".to_string(),
        title: "Parallel task A".to_string(),
        prompt: demo.default_task_prompt.clone(),
        check_command: demo.default_check_command.clone(),
    };
    let req2 = NewTaskRequest {
        title: "Parallel task B".to_string(),
        ..req1.clone()
    };

    let id1 = orch.start_task(req1).unwrap();
    let id2 = orch.start_task(req2).unwrap();

    let t1 = wait_for_status(&orch, &id1, Duration::from_secs(15), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
    let t2 = wait_for_status(&orch, &id2, Duration::from_secs(15), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });

    let wt1 = t1.worktree.unwrap();
    let wt2 = t2.worktree.unwrap();
    assert_ne!(wt1.branch_name, wt2.branch_name);
    assert_ne!(wt1.worktree_path, wt2.worktree_path);
}

#[test]
fn pause_and_resume_task() {
    let tmp = tempdir().unwrap();
    let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
    let (orch, _rx) = make_orchestrator(
        tmp.path().join("worktrees"),
        tmp.path().join("workspace.json"),
        Duration::from_millis(80),
    );

    let task_id = orch
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path.clone(),
            base_branch: "main".to_string(),
            title: demo.default_task_title,
            prompt: demo.default_task_prompt,
            check_command: demo.default_check_command,
        })
        .unwrap();

    wait_for_status(&orch, &task_id, Duration::from_secs(5), |s| {
        matches!(s, TaskStatus::WorkerRunning { .. })
    });
    orch.pause_task(&task_id).unwrap();

    wait_for_status(&orch, &task_id, Duration::from_secs(5), |s| {
        matches!(s, TaskStatus::Paused { .. })
    });
    orch.resume_task(&task_id).unwrap();

    wait_for_status(&orch, &task_id, Duration::from_secs(15), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
}
