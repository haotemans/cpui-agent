use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};

use cpui_agent_app::{AppLaunchConfig, CpuiAgentApp};
use cpui_agent_orchestrator::TaskStatus;
use cpui_agent_persistence::{JsonFileStore, PersistedWorkspace, UiLanguage, WorkspaceSettings};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

fn make_harness(data_dir: std::path::PathBuf) -> Harness<CpuiAgentApp> {
    // These flows exercise the English UI. Keep switching tests in a separate process
    // because CPUI shares the active locale across all windows.
    JsonFileStore::new(data_dir.join("workspace.json"))
        .save(&PersistedWorkspace {
            settings: WorkspaceSettings {
                language: UiLanguage::English,
                ..WorkspaceSettings::default()
            },
            ..PersistedWorkspace::default()
        })
        .unwrap();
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

fn scroll_and_click(harness: &mut Harness<CpuiAgentApp>, role: Role, name: &str) {
    for _ in 0..12 {
        let el = harness.get(role, name);
        let y = el.center().1;
        if y > 760.0 {
            harness.scroll_at((700.0, 500.0), 0.0, (y - 500.0).clamp(120.0, 600.0));
        } else if y < 100.0 {
            harness.scroll_at((700.0, 500.0), 0.0, (y - 300.0).clamp(-600.0, -120.0));
        } else {
            break;
        }
    }
    harness.click(role, name);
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
    harness.click(Role::Button, "Changes (2)");
    harness.click(Role::Tab, "Diff");
    assert!(
        harness
            .all(Role::Label)
            .iter()
            .any(|el| el.name().is_some_and(|n| n.contains("pricing.py"))),
        "expected pricing.py in Diff Review view"
    );

    harness.click(Role::Button, "Show raw diff");
    assert!(harness.app.raw_diff);
    let diff = harness
        .app
        .selected_task()
        .unwrap()
        .diff
        .unified_diff
        .as_str();
    assert!(
        harness
            .all(Role::Label)
            .iter()
            .any(|el| el.name() == Some(diff))
    );
    harness.click(Role::Button, "Show code view");
    assert!(!harness.app.raw_diff);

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

    harness.click(Role::Button, "Add project");
    harness.click(Role::Button, "Init Demo Repo");
    harness.click(Role::Button, "Send message");
    harness.click(Role::Button, "New chat");
    harness.app.task_prompt_input = "Second parallel task".to_string();
    harness.frame();
    harness.click(Role::Button, "Send message");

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
    harness.app.repair_instruction_input = "Only for task 2".into();
    harness.click(Role::Button, "Toggle terminal");
    assert!(harness.find(Role::Tab, "Terminal").is_some());
    harness.click(Role::Tab, "Commands");
    let (worktree_two, _) = harness.app.resolved_shell_cwd();
    harness.app.dock.group.commands.command_input = "git push --force --dry-run origin main".into();
    harness.frame();
    harness.click(Role::Button, "Run Command");
    assert!(harness.app.dock.group.commands.pending_approval.is_some());
    let first = harness
        .app
        .tasks
        .iter()
        .find(|t| t.id == "task-001")
        .unwrap();
    let open = format!("Open {} ({})", first.title, first.id);
    harness.click(Role::Button, &open);
    assert_eq!(harness.app.selected_task_id.as_deref(), Some("task-001"));
    assert!(harness.app.dock.group.commands.pending_approval.is_none());
    assert!(harness.app.dock.group.commands.blocks.is_empty());
    assert!(harness.app.repair_instruction_input.is_empty());
    let (worktree_one, _) = harness.app.resolved_shell_cwd();
    assert_ne!(worktree_one, worktree_two);
    harness.click(Role::Button, "Open Second parallel task (task-002)");
    assert_eq!(harness.app.selected_task_id.as_deref(), Some("task-002"));
    assert_eq!(harness.app.repair_instruction_input, "Only for task 2");
    assert_eq!(harness.app.resolved_shell_cwd().0, worktree_two);
    harness.click(Role::Button, &open);
    drop(harness);
    let restored = CpuiAgentApp::new(AppLaunchConfig {
        data_dir: tmp.path().to_path_buf(),
        auto_run_demo: false,
        step_delay: Duration::ZERO,
    });
    assert_eq!(restored.selected_task_id.as_deref(), Some("task-001"));
    assert_eq!(restored.tasks.len(), 2);
}

#[test]
fn ui_open_project_and_send_with_keyboard() {
    let tmp = tempdir().unwrap();
    let mut ui = make_harness(tmp.path().to_path_buf());
    let fixture =
        cpui_agent_workspace::DemoRepoFixture::create_or_reset(&tmp.path().join("pricing"))
            .unwrap();
    ui.click(Role::Button, "Add project");
    ui.app.repo_path_input = fixture.repo_path.display().to_string();
    ui.frame();
    ui.click(Role::Button, "Open Repo");
    wait_until(
        &mut ui,
        Duration::from_secs(10),
        "repository selected",
        |h| h.app.selected_project().is_some(),
    );
    assert_eq!(ui.app.selected_project().unwrap().name, "pricing");
    ui.click(Role::MultilineTextInput, "Prompt");
    ui.type_text("Apply a discount cap");
    ui.key(cpui::Key::Enter);
    ui.type_text("Add tests");
    assert!(ui.app.tasks.is_empty());
    assert_eq!(ui.app.task_prompt_input, "Apply a discount cap\nAdd tests");
    ui.shortcut(cpui::Shortcut::command(cpui::Key::Enter));
    assert!(
        ui.app.selected_task_id.is_some(),
        "No task submitted. Draft = {:?}, error = {:?}",
        ui.app.task_prompt_input,
        ui.app.inline_error.as_ref().map(ToString::to_string)
    );
    wait_until(
        &mut ui,
        Duration::from_secs(15),
        "keyboard-submitted task reviewed",
        |h| {
            h.app
                .selected_task()
                .is_some_and(|task| task.status == TaskStatus::AwaitingApproval)
        },
    );
    let task = ui.app.selected_task().unwrap();
    assert_eq!(task.title, "Apply a discount cap");
    assert_eq!(task.prompt, "Apply a discount cap\nAdd tests");
    assert_eq!(ui.app.tasks.len(), 1);
    assert!(ui.app.task_prompt_input.is_empty());
}

#[test]
fn ui_navigation_uses_named_icons_and_hover_labels_without_duplicate_branding() {
    let tmp = tempdir().unwrap();
    let mut ui = make_harness(tmp.path().to_path_buf());
    for (width, height) in [(1280, 820), (860, 580)] {
        ui.resize(width, height);
        for mode in ["Fleet Board", "Agents", "AI Browser", "Chat"] {
            let icon = ui.get(Role::RadioButton, mode).rect();
            assert!(icon.w >= 24.0 && (icon.w - icon.h).abs() < 1.0);
            assert!(ui.all(Role::Tooltip).is_empty());
            ui.hover(Role::RadioButton, mode);
            ui.advance(Duration::from_millis(300));
            assert_eq!(ui.all(Role::Tooltip).len(), 1, "missing tooltip for {mode}");
            assert!(ui.all(Role::Label).iter().any(|el| el.name() == Some(mode)));
            ui.click(Role::RadioButton, mode);
            ui.leave();
            ui.advance(Duration::from_millis(300));
            let toggle = ui.get(Role::Button, "Toggle agents and chats").rect();
            let chat = ui.get(Role::RadioButton, "Chat").rect();
            // The only space between these controls is the toolbar gap and segment inset.
            let gap = chat.x - (toggle.x + toggle.w);
            assert!((0.0..24.0).contains(&gap), "unexpected toolbar gap: {gap}");
            assert!(ui.find(Role::Label, "Yi").is_none());
            assert_eq!(ui.all(Role::Image).len(), 1);
            assert!(ui.find(Role::Image, "Yi").is_some());
        }
        assert!(
            ui.find(Role::Label, "What would you like to build?")
                .is_some()
        );
    }
}

#[test]
fn ui_project_chats_keep_independent_drafts() {
    let tmp = tempdir().unwrap();
    let mut ui = make_harness(tmp.path().to_path_buf());
    ui.click(Role::Button, "Add project");
    ui.click(Role::Button, "Init Demo Repo");
    // The project picker is in the composer. No commands should run in the second repo.
    let mut second = ui.app.selected_project().unwrap().clone();
    second.id = "second".into();
    second.name = "second".into();
    second.path = tmp.path().join("second").display().to_string();
    second.default_check_command = "echo second".into();
    second.is_demo = false;
    ui.app.projects.push(second);
    ui.app.task_prompt_input = "Project A draft".into();
    ui.app.check_command_input = "echo first".into();
    ui.frame();
    ui.click(Role::Button, "Choose project");
    ui.click(Role::MenuItem, "second");
    assert!(ui.app.task_title_input.is_empty());
    assert!(ui.app.task_prompt_input.is_empty());
    assert_eq!(ui.app.check_command_input, "echo second");
    ui.app.task_prompt_input = "Project B draft".into();
    ui.click(Role::Button, "Choose project");
    ui.click(Role::MenuItem, "mini-pricing");
    assert_eq!(ui.app.task_prompt_input, "Project A draft");
    assert_eq!(ui.app.check_command_input, "echo first");
    ui.click(Role::Button, "Choose project");
    ui.click(Role::MenuItem, "second");
    assert_eq!(ui.app.task_prompt_input, "Project B draft");
    assert!(ui.app.tasks.is_empty());
}

#[test]
fn ui_chat_composer_timeline_and_inspector_stay_in_sync() {
    let tmp = tempdir().unwrap();
    let mut ui = make_harness(tmp.path().to_path_buf());
    // Open tools on demand, keeping the composer available in both layouts.
    assert!(ui.find(Role::Tab, "Diff").is_none());
    ui.click(Role::Button, "Toggle changes and checks");
    let left = ui.get(Role::Button, "New chat").center().0;
    let center = ui.get(Role::MultilineTextInput, "Prompt").center().0;
    let right = ui.get(Role::Tab, "Diff").center().0;
    assert!(left < center && center < right);

    ui.click(Role::Button, "Add project");
    ui.click(Role::Button, "Init Demo Repo");
    ui.app.task_title_input.clear();
    let message = "Add discount cap 折扣上限\nKeep existing tests.";
    ui.app.task_prompt_input = message.to_owned();
    ui.frame();
    ui.click(Role::Button, "Chat settings");
    assert!(ui.app.show_task_options);
    ui.click(Role::Button, "Toggle changes and checks");
    assert!(ui.find(Role::Tab, "Diff").is_none());
    assert_eq!(ui.app.task_prompt_input, message);
    ui.click(Role::Button, "Toggle changes and checks");
    ui.click(Role::Button, "Send message");
    wait_until(
        &mut ui,
        Duration::from_secs(15),
        "chat ready to review",
        |h| h.find(Role::Button, "Approve & Merge").is_some(),
    );
    let task = ui.app.selected_task().unwrap();
    assert_eq!(task.title, "Add discount cap 折扣上限");
    assert_eq!(task.prompt, message);
    assert!(ui.app.task_prompt_input.is_empty());
    assert!(
        ui.all(Role::Label)
            .iter()
            .any(|el| el.name() == Some(message))
    );
    ui.click(Role::Button, "Show timeline");
    assert!(ui.app.show_timeline);
    ui.click(Role::Tab, "Checks");
    assert!(ui.find(Role::Button, "Back to chat").is_some());
    ui.click(Role::Button, "Back to chat");
    assert!(!ui.app.show_timeline);
    assert_eq!(
        ui.app.selected_task().unwrap().status,
        TaskStatus::AwaitingApproval
    );
    ui.resize(860, 580);
    assert!(ui.find(Role::Button, "New chat").is_none());
    ui.click(Role::Button, "Toggle agents and chats");
    assert!(ui.find(Role::Button, "New chat").is_some());
    assert!(ui.find(Role::Tab, "Checks").is_none());
    assert!(ui.find(Role::Button, "Send follow-up").is_some());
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
        |h| h.find(Role::Button, "Send follow-up").is_some(),
    );

    harness.app.repair_instruction_input = "Add extra assertion for human audit".to_string();
    harness.frame();
    harness.click(Role::Button, "Send follow-up");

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
    harness.click(Role::Button, "Toggle changes and checks");
    harness.click(Role::Tab, "Diff");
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
    // Chat still describes the follow-up in test_pricing.py. Only the patch is filtered.
    let divider = harness
        .all(Role::Splitter)
        .iter()
        .map(|s| s.center().0)
        .reduce(f32::max)
        .unwrap();
    let labels = harness.all(Role::Label);
    assert!(labels.iter().any(|el| {
        el.center().0 < divider
            && el
                .name()
                .is_some_and(|text| text.contains("Add extra assertion for human audit"))
    }));
    let labels: Vec<String> = labels
        .into_iter()
        .filter(|el| el.center().0 > divider)
        .filter_map(|el| el.name().map(str::to_string))
        .collect();
    assert!(labels.iter().any(|l| l.contains("def split_total")));
    assert!(
        !labels
            .iter()
            .any(|l| l.contains("test_human_followup_attempt_3"))
    );
}

#[test]
fn ui_native_agent_prompt_calibration_and_byo_custom_agent_run() {
    let tmp = tempdir().unwrap();
    let mut harness = make_harness(tmp.path().to_path_buf());

    harness.click(Role::RadioButton, "Agents");
    harness.click(Role::Button, "Preview Adaptive Prompt");

    let preview_labels: Vec<String> = harness
        .all(Role::Label)
        .into_iter()
        .filter_map(|el| el.name().map(str::to_string))
        .collect();
    assert!(
        preview_labels
            .iter()
            .any(|l| l.contains("## Objective") && l.contains("## Observed Reality"))
    );
    assert!(
        !preview_labels
            .iter()
            .any(|l| l.to_lowercase().contains("you are "))
    );

    // Register a custom Python CLI worker and run it alongside Native Agent Lead Advisor.
    let script = "import pathlib; pathlib.Path('custom_ui.txt').write_text('ok', encoding='utf-8'); print('custom cli done')";
    harness.app.custom_agent_id = "custom-py".to_string();
    harness.app.custom_agent_name = "Custom Py Agent".to_string();
    harness.app.custom_agent_program = cpui_agent_workspace::PYTHON_BIN.to_string();
    harness.app.custom_agent_args = format!("-c \"{script}\"");
    harness.app.custom_agent_stdin = true;
    harness.frame();

    scroll_and_click(&mut harness, Role::Button, "Add Agent");
    assert!(
        harness
            .app
            .adapter_infos
            .iter()
            .any(|a| a.id == "custom-py" && a.display_name == "Custom Py Agent")
    );

    scroll_and_click(&mut harness, Role::Button, "Test custom-py");
    wait_until(
        &mut harness,
        Duration::from_secs(10),
        "custom-py probe completed",
        |h| {
            h.app
                .agent_probes
                .get("custom-py")
                .is_some_and(|p| p.installed)
        },
    );

    // Launch a real task using custom-py Worker + native-agent Lead Advisor Reviewer.
    harness.app.init_demo_repo().unwrap();
    harness.app.selected_worker_adapter = "custom-py".to_string();
    harness.app.selected_reviewer_adapter = "native-agent".to_string();
    let tid = harness.app.start_task_from_composer().unwrap();
    wait_until(
        &mut harness,
        Duration::from_secs(15),
        "custom-py + native-agent task awaiting approval",
        |h| {
            h.app
                .tasks
                .iter()
                .find(|t| t.id == tid)
                .is_some_and(|t| t.status == TaskStatus::AwaitingApproval)
        },
    );
    let task = harness.app.tasks.iter().find(|t| t.id == tid).unwrap();
    assert!(
        task.review_summary
            .as_deref()
            .is_some_and(|s| s.contains("Lead Advisor approved"))
    );
}

#[test]
fn ui_byo_agent_hub_install_command_streams_log() {
    let tmp = tempdir().unwrap();
    let mut harness = make_harness(tmp.path().to_path_buf());

    harness.click(Role::RadioButton, "Agents");
    harness.app.custom_agent_id = "inst-demo".to_string();
    harness.app.custom_agent_name = "Install Demo".to_string();
    harness.app.custom_agent_program = cpui_agent_workspace::PYTHON_BIN.to_string();
    harness.app.custom_agent_args = "-c \"print('hi')\"".to_string();
    harness.app.custom_agent_install_cmd = format!(
        "{} -c \"print('installed ok')\"",
        cpui_agent_workspace::PYTHON_BIN
    );
    harness.frame();

    scroll_and_click(&mut harness, Role::Button, "Add Agent");
    scroll_and_click(&mut harness, Role::Button, "Install inst-demo");

    wait_until(
        &mut harness,
        Duration::from_secs(10),
        "install command finishes and logs output",
        |h| {
            h.app.installing_agent_id.is_none()
                && h.app
                    .agent_install_logs
                    .get("inst-demo")
                    .is_some_and(|lines| lines.iter().any(|l| l.contains("installed ok")))
        },
    );

    let labels: Vec<String> = harness
        .all(Role::Label)
        .into_iter()
        .filter_map(|el| el.name().map(str::to_string))
        .collect();
    assert!(labels.iter().any(|l| l.contains("installed ok")));
}

#[test]
fn ui_ai_shell_runs_command_blocks_risky_and_sends_context_to_prompt() {
    let tmp = tempdir().unwrap();
    let mut harness = make_harness(tmp.path().to_path_buf());

    harness.click(Role::Button, "Add project");
    harness.click(Role::Button, "Init Demo Repo");
    harness.click(Role::Button, "Toggle terminal");
    assert!(harness.find(Role::Tab, "Terminal").is_some());
    harness.click(Role::Tab, "Commands");

    harness.app.dock.group.commands.command_input = "echo shell-ui-verified".to_string();
    harness.frame();
    let run = harness.get(Role::Button, "Run Command").rect();
    assert!(
        run.x + run.w <= 1280.0 && run.y + run.h <= 820.0,
        "Run Command outside the window: {run:?}"
    );
    harness.click(Role::Button, "Run Command");
    assert!(
        harness.app.dock.group.commands.running_id.is_some()
            || !harness.app.dock.group.commands.blocks.is_empty(),
        "Run Command did not submit the input at {run:?}"
    );

    wait_until(
        &mut harness,
        Duration::from_secs(10),
        "cmd-001 completed",
        |h| {
            h.app.dock.group.commands.blocks.len() == 1
                && h.app.dock.group.commands.running_id.is_none()
        },
    );

    // Risky command must trigger policy guard instead of executing.
    harness.app.dock.group.commands.command_input = "git push --force origin main".to_string();
    harness.frame();
    harness.click(Role::Button, "Run Command");
    assert!(harness.app.dock.group.commands.pending_approval.is_some());
    assert!(harness.find(Role::Button, "Approve & Run").is_some());
    assert_eq!(harness.app.dock.group.commands.blocks.len(), 1);

    harness.click(Role::Button, "Dismiss");
    assert!(harness.app.dock.group.commands.pending_approval.is_none());
    // Inject structured block into task prompt.
    harness.click(Role::Button, "Prompt cmd-001");
    assert!(
        harness
            .app
            .task_prompt_input
            .contains("### AI Shell Block cmd-001")
    );
    assert!(harness.app.task_prompt_input.contains("shell-ui-verified"));
}

#[test]
fn ui_ai_browser_navigates_local_server_clicks_ref_and_sends_snapshot() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let base_url = format!("http://{addr}");

    let server = std::thread::spawn(move || {
        for stream in listener.incoming().take(3) {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/");
            let body = match path {
                "/details" => {
                    "<html><head><title>Details</title></head><body><h1>Details Page</h1><p>Cap active.</p></body></html>"
                }
                _ => {
                    "<html><head><title>Local Demo</title><script>evil()</script></head><body><h1>Local Demo</h1><p>Pricing service healthy</p><a href=\"/details\">View Details</a></body></html>"
                }
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let tmp = tempdir().unwrap();
    let mut harness = make_harness(tmp.path().to_path_buf());

    harness.click(Role::RadioButton, "AI Browser");
    harness.app.browser_url_input = format!("{base_url}/");
    harness.frame();
    harness.click(Role::Button, "Go");

    wait_until(
        &mut harness,
        Duration::from_secs(10),
        "browser loaded Local Demo",
        |h| {
            !h.app.browser_loading
                && h.app
                    .browser_page
                    .as_ref()
                    .is_some_and(|p| p.title == "Local Demo")
        },
    );

    let reader_texts: Vec<String> = harness
        .all(Role::Heading)
        .into_iter()
        .chain(harness.all(Role::Label))
        .filter_map(|el| el.name().map(str::to_string))
        .collect();
    assert!(reader_texts.iter().any(|l| l.contains("Local Demo")));
    assert!(
        reader_texts
            .iter()
            .any(|l| l.contains("Pricing service healthy"))
    );
    assert!(!reader_texts.iter().any(|l| l.contains("evil()")));

    harness.click(Role::Tab, "AI Elements");
    harness.click(Role::Button, "Open @e1");

    wait_until(
        &mut harness,
        Duration::from_secs(10),
        "browser navigated to /details",
        |h| {
            !h.app.browser_loading
                && h.app
                    .browser_page
                    .as_ref()
                    .is_some_and(|p| p.final_url.ends_with("/details"))
        },
    );

    harness.click(Role::Button, "Back");
    wait_until(
        &mut harness,
        Duration::from_secs(10),
        "browser navigated back to /",
        |h| {
            !h.app.browser_loading
                && h.app
                    .browser_page
                    .as_ref()
                    .is_some_and(|p| p.title == "Local Demo")
        },
    );

    harness.click(Role::Button, "Send Page to Prompt");
    assert!(harness.app.task_prompt_input.contains("Local Demo"));
    assert!(harness.app.task_prompt_input.contains("@e1"));

    let _ = server.join();
}
