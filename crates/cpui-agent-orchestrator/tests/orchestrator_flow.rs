use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cpui_agent_orchestrator::{
    NewTaskRequest, Orchestrator, OrchestratorConfig, RetryPolicy, TaskStatus,
};
use cpui_agent_persistence::JsonFileStore;
use cpui_agent_runtime::AdapterRegistry;
use cpui_agent_workspace::{DemoRepoFixture, GitWorkspaceManager};
use tempfile::tempdir;

fn make_orchestrator(
    wt_root: std::path::PathBuf,
    store_path: std::path::PathBuf,
    step_delay: Duration,
    max_concurrency: usize,
) -> (
    Orchestrator,
    mpsc::Receiver<cpui_agent_orchestrator::OrchestratorEvent>,
) {
    let (tx, rx) = mpsc::channel();
    let orch = Orchestrator::new(
        OrchestratorConfig {
            worktrees_root: wt_root,
            retry_policy: RetryPolicy::default(),
            adapters: AdapterRegistry::default_mvp(step_delay),
            max_concurrency,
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
        2,
    );

    let task_id = orch
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path.clone(),
            base_branch: "main".to_string(),
            title: demo.default_task_title.clone(),
            prompt: demo.default_task_prompt.clone(),
            check_command: demo.default_check_command.clone(),
            worker_adapter_id: None,
            reviewer_adapter_id: None,
            depends_on: None,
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
        2,
    );

    let task_id = orch
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path.clone(),
            base_branch: "main".to_string(),
            title: demo.default_task_title,
            prompt: demo.default_task_prompt,
            check_command: demo.default_check_command,
            worker_adapter_id: None,
            reviewer_adapter_id: None,
            depends_on: None,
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
        2,
    );

    let req1 = NewTaskRequest {
        project_id: "proj-demo".to_string(),
        repo_path: demo.repo_path.clone(),
        base_branch: "main".to_string(),
        title: "Parallel task A".to_string(),
        prompt: demo.default_task_prompt.clone(),
        check_command: demo.default_check_command.clone(),
        worker_adapter_id: Some("scripted-fast".to_string()),
        reviewer_adapter_id: Some("scripted-mvp".to_string()),
        depends_on: None,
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
        2,
    );

    let task_id = orch
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path.clone(),
            base_branch: "main".to_string(),
            title: demo.default_task_title,
            prompt: demo.default_task_prompt,
            check_command: demo.default_check_command,
            worker_adapter_id: None,
            reviewer_adapter_id: None,
            depends_on: None,
        })
        .unwrap();

    wait_for_status(&orch, &task_id, Duration::from_secs(5), |s| {
        matches!(s, TaskStatus::WorkerRunning { .. })
    });
    assert_eq!(orch.pause_all(), 1);

    wait_for_status(&orch, &task_id, Duration::from_secs(5), |s| {
        matches!(s, TaskStatus::Paused { .. })
    });
    assert_eq!(orch.resume_all(), 1);

    wait_for_status(&orch, &task_id, Duration::from_secs(15), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
}

#[test]
fn concurrency_limit_queues_excess_tasks_until_slot_frees() {
    let tmp = tempdir().unwrap();
    let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
    let (orch, _rx) = make_orchestrator(
        tmp.path().join("worktrees"),
        tmp.path().join("workspace.json"),
        Duration::from_millis(50),
        1,
    );

    let req1 = NewTaskRequest {
        project_id: "proj-demo".to_string(),
        repo_path: demo.repo_path.clone(),
        base_branch: "main".to_string(),
        title: "First limited task".to_string(),
        prompt: "p1".to_string(),
        check_command: demo.default_check_command.clone(),
        worker_adapter_id: Some("scripted-fast".to_string()),
        reviewer_adapter_id: Some("scripted-mvp".to_string()),
        depends_on: None,
    };
    let req2 = NewTaskRequest {
        title: "Second queued task".to_string(),
        ..req1.clone()
    };

    let id1 = orch.start_task(req1).unwrap();
    let id2 = orch.start_task(req2).unwrap();

    let t1 = wait_for_status(&orch, &id1, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
    let t2 = wait_for_status(&orch, &id2, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });

    assert!(
        t1.timeline
            .iter()
            .chain(t2.timeline.iter())
            .any(|e| e.title.contains("Queued for concurrency slot")),
        "expected at least one task to log waiting for concurrency slot"
    );
}

#[test]
fn dependency_task_waits_for_merge_then_runs_against_merged_main() {
    let tmp = tempdir().unwrap();
    let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
    let (orch, _rx) = make_orchestrator(
        tmp.path().join("worktrees"),
        tmp.path().join("workspace.json"),
        Duration::ZERO,
        2,
    );

    let id1 = orch
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path.clone(),
            base_branch: "main".to_string(),
            title: demo.default_task_title,
            prompt: demo.default_task_prompt,
            check_command: demo.default_check_command.clone(),
            worker_adapter_id: Some("scripted-mvp".to_string()),
            reviewer_adapter_id: Some("scripted-mvp".to_string()),
            depends_on: None,
        })
        .unwrap();

    let id2 = orch
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path.clone(),
            base_branch: "main".to_string(),
            title: "Add cap & guard report integration tests".to_string(),
            prompt: "Verify merged pricing features".to_string(),
            check_command: demo.default_check_command,
            worker_adapter_id: Some("scripted-fast".to_string()),
            reviewer_adapter_id: Some("scripted-mvp".to_string()),
            depends_on: Some(id1.clone()),
        })
        .unwrap();

    wait_for_status(&orch, &id1, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
    let dep_waiting = orch.get_task(&id2).unwrap();
    assert!(matches!(
        dep_waiting.status,
        TaskStatus::WaitingForDependency { ref dependency_id } if dependency_id == &id1
    ));

    // Merge upstream task; dependent task should automatically unblock and succeed.
    orch.approve_and_merge(&id1).unwrap();
    wait_for_status(&orch, &id1, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::Merged { .. })
    });

    let t2 = wait_for_status(&orch, &id2, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
    assert!(t2.check_runs.last().is_some_and(|c| c.passed));
    assert!(t2.diff.unified_diff.contains("report.py"));
}

#[test]
fn human_request_repair_runs_additional_attempt_in_same_worktree() {
    let tmp = tempdir().unwrap();
    let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
    let (orch, _rx) = make_orchestrator(
        tmp.path().join("worktrees"),
        tmp.path().join("workspace.json"),
        Duration::ZERO,
        2,
    );

    let id = orch
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path,
            base_branch: "main".to_string(),
            title: demo.default_task_title,
            prompt: demo.default_task_prompt,
            check_command: demo.default_check_command,
            worker_adapter_id: Some("scripted-mvp".to_string()),
            reviewer_adapter_id: Some("scripted-mvp".to_string()),
            depends_on: None,
        })
        .unwrap();

    let awaiting = wait_for_status(&orch, &id, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
    let orig_wt = awaiting.worktree.unwrap().worktree_path;
    assert_eq!(awaiting.attempt, 2);

    orch.request_repair(&id, "Add regression check for follow-up audit".to_string())
        .unwrap();

    let updated = wait_for_status(&orch, &id, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
    assert_eq!(updated.attempt, 3);
    assert_eq!(updated.worktree.unwrap().worktree_path, orig_wt);
    assert!(
        updated
            .timeline
            .iter()
            .any(|e| e.title.contains("Human requested targeted repair"))
    );
    assert!(
        updated
            .diff
            .unified_diff
            .contains("test_human_followup_attempt_3")
    );
}

#[test]
fn interrupted_task_can_be_resumed_after_reload() {
    let tmp = tempdir().unwrap();
    let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
    let store_path = tmp.path().join("workspace.json");
    let wt_root = tmp.path().join("worktrees");

    // First orchestrator creates a task, let it finish to AwaitingApproval, then persist as worker_running.
    let (orch1, _rx1) = make_orchestrator(wt_root.clone(), store_path.clone(), Duration::ZERO, 2);
    let id = orch1
        .start_task(NewTaskRequest {
            project_id: "proj-demo".to_string(),
            repo_path: demo.repo_path,
            base_branch: "main".to_string(),
            title: "Recoverable receipt task".to_string(),
            prompt: "Build receipt".to_string(),
            check_command: demo.default_check_command,
            worker_adapter_id: Some("scripted-fast".to_string()),
            reviewer_adapter_id: Some("scripted-mvp".to_string()),
            depends_on: None,
        })
        .unwrap();
    let done = wait_for_status(&orch1, &id, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });

    let store = Arc::new(JsonFileStore::new(store_path));
    let mut persisted = store.load().unwrap();
    let task_entry = persisted
        .tasks
        .iter_mut()
        .find(|t| t.id == done.id)
        .unwrap();
    task_entry.status = "worker_running".to_string();
    task_entry.attempt = 1;
    store.save(&persisted).unwrap();

    // Reload from disk -> marked interrupted -> resume completes cleanly.
    let reloaded = store.load().unwrap();
    let (tx2, _rx2) = mpsc::channel();
    let orch2 = Orchestrator::with_initial_workspace(
        OrchestratorConfig {
            worktrees_root: wt_root,
            retry_policy: RetryPolicy::default(),
            adapters: AdapterRegistry::default_mvp(Duration::ZERO),
            max_concurrency: 2,
            workspace: Arc::new(GitWorkspaceManager::new()),
            store: Some(store),
        },
        tx2,
        Some(reloaded),
    );
    assert!(matches!(
        orch2.get_task(&id).unwrap().status,
        TaskStatus::Interrupted { .. }
    ));

    orch2.resume_interrupted_task(&id).unwrap();
    let resumed = wait_for_status(&orch2, &id, Duration::from_secs(10), |s| {
        matches!(s, TaskStatus::AwaitingApproval)
    });
    assert!(resumed.attempt >= 2);
}
