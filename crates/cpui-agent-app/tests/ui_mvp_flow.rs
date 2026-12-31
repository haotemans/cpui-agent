use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};

use cpui_agent_app::{AppLaunchConfig, CpuiAgentApp};
use cpui_agent_orchestrator::TaskStatus;
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

fn make_harness(data_dir: std::path::PathBuf) -> Harness<CpuiAgentApp> {
    let app = CpuiAgentApp::new(AppLaunchConfig {
        data_dir,
        step_delay: Duration::ZERO,
        auto_run_demo: false,
    });
    Harness::with(Setup::new().size(1280, 820), app)
}

fn wait_until(
    harness: &mut Harness<CpuiAgentApp>,
    timeout: Duration,
    label: &str,
    mut pred: impl FnMut(&mut Harness<CpuiAgentApp>) -> bool,
) {
    let deadline = Instant::now() + timeout;
    loop {
        harness.frame();
        if pred(harness) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for: {label}; statuses={:?}",
            harness
                .app
                .tasks
                .iter()
                .map(|t| (&t.id, &t.status))
                .collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn ui_full_mvp_demo_flow_approve_and_merge() {
    let tmp = tempdir().unwrap();
    let mut harness = make_harness(tmp.path().to_path_buf());

    harness.click(Role::Button, "Run Demo MVP");

    wait_until(
        &mut harness,
        Duration::from_secs(12),
        "Approve & Merge button visible",
        |h| h.find(Role::Button, "Approve & Merge").is_some(),
    );

    // Timeline should show check failure and approval verdict.
    let task = harness.app.selected_task().unwrap().clone();
    assert!(
        task.timeline
            .iter()
            .any(|e| e.title.contains("Checks FAILED"))
    );
    assert!(
        task.timeline
            .iter()
            .any(|e| e.title.contains("targeted repair"))
    );
    assert!(
        task.timeline
            .iter()
            .any(|e| e.title.contains("Review verdict: Approved"))
    );

    // Switch to Diff Review tab and confirm pricing.py diff renders.
    harness.click(Role::Tab, "Diff Review");
    assert!(
        harness
            .all(Role::Label)
            .iter()
            .any(|el| el.name().is_some_and(|n| n.contains("pricing.py"))),
        "expected pricing.py in Diff Review view"
    );

    // Switch to Checks tab and confirm both Attempt #1 and Attempt #2 evidence appear.
    harness.click(Role::Tab, "Checks");
    let labels: Vec<String> = harness
        .all(Role::Label)
        .into_iter()
        .filter_map(|el| el.name().map(str::to_string))
        .collect();
    assert!(
        labels.iter().any(|l| l.contains("Attempt #1")),
        "missing Attempt #1 in Checks tab"
    );
    assert!(
        labels.iter().any(|l| l.contains("Attempt #2")),
        "missing Attempt #2 in Checks tab"
    );
    assert!(
        labels.iter().any(|l| l.contains("ZeroDivisionError")),
        "missing ZeroDivisionError evidence in Checks tab"
    );

    // Approve & merge directly from UI button.
    harness.click(Role::Button, "Approve & Merge");
    wait_until(&mut harness, Duration::from_secs(10), "task merged", |h| {
        h.app
            .selected_task()
            .is_some_and(|t| matches!(t.status, TaskStatus::Merged { .. }))
    });

    // Run real unittest directly against merged main demo repo.
    let demo_repo = tmp.path().join("demo-repo");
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
        .current_dir(&demo_repo)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "merged demo repo tests failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn ui_mvp_demo_flow_reject_and_discard() {
    let tmp = tempdir().unwrap();
    let mut harness = make_harness(tmp.path().to_path_buf());

    harness.click(Role::Button, "Run Demo MVP");
    wait_until(
        &mut harness,
        Duration::from_secs(12),
        "Reject & Discard button visible",
        |h| h.find(Role::Button, "Reject & Discard").is_some(),
    );

    let wt_path = harness
        .app
        .selected_task()
        .unwrap()
        .worktree
        .as_ref()
        .unwrap()
        .worktree_path
        .clone();
    let demo_repo = tmp.path().join("demo-repo");
    let pricing_before = fs::read_to_string(demo_repo.join("pricing.py")).unwrap();

    harness.click(Role::Button, "Reject & Discard");
    wait_until(
        &mut harness,
        Duration::from_secs(10),
        "task rejected",
        |h| {
            h.app
                .selected_task()
                .is_some_and(|t| matches!(t.status, TaskStatus::Rejected))
        },
    );

    assert!(!wt_path.exists());
    assert_eq!(
        fs::read_to_string(demo_repo.join("pricing.py")).unwrap(),
        pricing_before
    );
}

#[test]
fn ui_parallel_sessions_selection() {
    let tmp = tempdir().unwrap();
    let mut harness = make_harness(tmp.path().to_path_buf());

    harness.click(Role::Button, "Init Demo Repo");
    harness.click(Role::Button, "Start Task");
    harness.app.task_title_input = "Second parallel task".to_string();
    harness.frame();
    harness.click(Role::Button, "Start Task");

    wait_until(
        &mut harness,
        Duration::from_secs(15),
        "both parallel tasks awaiting approval",
        |h| {
            h.app.tasks.len() == 2
                && h.app
                    .tasks
                    .iter()
                    .all(|t| t.status == TaskStatus::AwaitingApproval)
        },
    );

    // Click task-001 in sidebar and verify selected session updates.
    harness.click(Role::Label, "task-001");
    assert_eq!(harness.app.selected_task_id.as_deref(), Some("task-001"));
    harness.click(Role::Label, "task-002");
    assert_eq!(harness.app.selected_task_id.as_deref(), Some("task-002"));
}

#[test]
fn ui_fleet_board_parallel_and_dependency_pipeline() {
    let tmp = tempdir().unwrap();
    let mut harness = make_harness(tmp.path().to_path_buf());

    harness.click(Role::Button, "Launch Demo Fleet");

    wait_until(
        &mut harness,
        Duration::from_secs(15),
        "task-001 and task-002 awaiting approval while task-003 waits",
        |h| {
            let t1 = h.app.tasks.iter().find(|t| t.id == "task-001");
            let t2 = h.app.tasks.iter().find(|t| t.id == "task-002");
            let t3 = h.app.tasks.iter().find(|t| t.id == "task-003");
            t1.is_some_and(|t| t.status == TaskStatus::AwaitingApproval)
                && t2.is_some_and(|t| t.status == TaskStatus::AwaitingApproval)
                && t3.is_some_and(|t| {
                    matches!(
                        t.status,
                        TaskStatus::WaitingForDependency { ref dependency_id } if dependency_id == "task-001"
                    )
                })
        },
    );

    // Approve upstream task-001 directly from the Fleet Board.
    harness.click(Role::Button, "Approve task-001");
    wait_until(
        &mut harness,
        Duration::from_secs(15),
        "task-001 merged and dependent task-003 reaches awaiting approval",
        |h| {
            let t1 = h.app.tasks.iter().find(|t| t.id == "task-001");
            let t3 = h.app.tasks.iter().find(|t| t.id == "task-003");
            t1.is_some_and(|t| matches!(t.status, TaskStatus::Merged { .. }))
                && t3.is_some_and(|t| t.status == TaskStatus::AwaitingApproval)
        },
    );

    // Approve task-002 and task-003.
    harness.click(Role::Button, "Approve task-002");
    wait_until(
        &mut harness,
        Duration::from_secs(10),
        "task-002 merged",
        |h| {
            h.app
                .tasks
                .iter()
                .find(|t| t.id == "task-002")
                .is_some_and(|t| matches!(t.status, TaskStatus::Merged { .. }))
        },
    );
    harness.click(Role::Button, "Approve task-003");
    wait_until(
        &mut harness,
        Duration::from_secs(10),
        "all three tasks merged",
        |h| {
            h.app
                .tasks
                .iter()
                .all(|t| matches!(t.status, TaskStatus::Merged { .. }))
        },
    );

    // Verify all 3 test suites pass together on the merged main repo.
    let demo_repo = tmp.path().join("demo-repo");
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
        .current_dir(&demo_repo)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "merged demo fleet tests failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("test_apply_discount_respects_cap"));
    assert!(stderr.contains("test_format_receipt_basic"));
    assert!(stderr.contains("test_report_confirms_merged_cap_and_guard"));
}

#[test]
fn ui_human_request_repair_steering_and_diff_filter() {
    let tmp = tempdir().unwrap();
    let mut harness = make_harness(tmp.path().to_path_buf());

    harness.click(Role::Button, "Run Demo MVP");
    wait_until(
        &mut harness,
        Duration::from_secs(12),
        "awaiting approval before steering",
        |h| h.find(Role::Button, "Request Repair").is_some(),
    );

    harness.app.repair_instruction_input = "Add extra assertion for human audit".to_string();
    harness.frame();
    harness.click(Role::Button, "Request Repair");

    wait_until(
        &mut harness,
        Duration::from_secs(12),
        "attempt 3 completed back to awaiting approval",
        |h| {
            h.app
                .selected_task()
                .is_some_and(|t| t.attempt == 3 && t.status == TaskStatus::AwaitingApproval)
        },
    );

    let task = harness.app.selected_task().unwrap();
    assert!(
        task.timeline
            .iter()
            .any(|e| e.title.contains("Human requested targeted repair"))
    );

    // Filter Diff Review to a single file.
    harness.click(Role::Tab, "Diff Review");
    let pricing_btn_name = harness
        .all(Role::Button)
        .into_iter()
        .filter_map(|el| el.name().map(str::to_string))
        .find(|n| n.contains("pricing.py") && !n.contains("test_pricing.py"))
        .expect("pricing.py diff filter button");
    harness.click(Role::Button, &pricing_btn_name);
    assert_eq!(
        harness.app.selected_diff_file.as_deref(),
        Some("pricing.py")
    );
    let labels: Vec<String> = harness
        .all(Role::Label)
        .into_iter()
        .filter_map(|el| el.name().map(str::to_string))
        .collect();
    assert!(labels.iter().any(|l| l.contains("def split_total")));
    assert!(
        !labels
            .iter()
            .any(|l| l.contains("test_human_followup_attempt_3"))
    );
}
