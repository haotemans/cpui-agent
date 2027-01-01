use std::path::Path;
use std::time::{Duration, Instant};

use cpui_agent_app::{AppLaunchConfig, CpuiAgentApp, brand};
use cpui_agent_orchestrator::TaskStatus;
use cpui_agent_persistence::{JsonFileStore, UiLanguage};
use cpui_test::{Harness, Role, Setup};

fn open(data_dir: &Path) -> Harness<CpuiAgentApp> {
    let app = CpuiAgentApp::new(AppLaunchConfig {
        data_dir: data_dir.to_owned(),
        step_delay: Duration::ZERO,
        auto_run_demo: false,
    });
    Harness::with(Setup::new().size(1280, 820), app)
}

fn assert_no_repeated_brand(ui: &Harness<CpuiAgentApp>) {
    assert_eq!(ui.all(Role::Image).len(), 1);
    assert!(ui.find(Role::Image, &brand::title()).is_some());
    assert!(
        ui.all(Role::Label)
            .iter()
            .all(|item| !matches!(item.name(), Some("易" | "Yi")))
    );
}

fn assert_status(ui: &Harness<CpuiAgentApp>, expected: &str) {
    assert_no_repeated_brand(ui);
    assert!(
        ui.all(Role::Label)
            .iter()
            .any(|el| el.name() == Some(expected))
    );
}

#[test]
fn chinese_default_switching_and_restart_preserve_user_content() {
    let tmp = tempfile::tempdir().unwrap();
    let store = JsonFileStore::new(tmp.path().join("workspace.json"));
    let mut ui = open(tmp.path());
    assert_eq!(ui.app.language, UiLanguage::SimplifiedChinese);
    assert_eq!(brand::title(), "易");
    assert_no_repeated_brand(&ui);
    assert!(ui.find(Role::Button, "添加项目").is_some());
    ui.click(Role::Button, "添加项目");
    assert!(ui.find(Role::Button, "打开仓库").is_some());
    assert!(ui.find(Role::Button, "体验离线演示").is_some());
    assert!(ui.find(Role::Button, "新会话").is_some());
    assert!(ui.find(Role::Button, "发送消息").is_some());
    assert!(ui.find(Role::Tab, "差异").is_none());
    assert!(ui.app.task_title_input.is_empty());
    assert!(ui.app.task_prompt_input.is_empty());

    ui.click(Role::Button, "打开仓库");
    assert_eq!(
        ui.app.inline_error.as_ref().unwrap().to_string(),
        "请先输入本地 Git 仓库路径。"
    );

    ui.hover(Role::RadioButton, "模型设置");
    ui.advance(Duration::from_millis(300));
    assert_eq!(ui.all(Role::Tooltip).len(), 1);
    assert!(
        ui.all(Role::Label)
            .iter()
            .any(|el| el.name() == Some("模型设置"))
    );
    ui.click(Role::RadioButton, "模型设置");
    assert!(ui.find(Role::Button, "测试连接").is_some());
    ui.app.models.result = Some(Err("HTTP 401".into()));
    ui.frame();
    assert!(
        ui.find(Role::Label, "HTTP 401 · 请检查密钥和模型访问权限。")
            .is_some()
    );
    ui.app.models.result = None;
    ui.click(Role::RadioButton, "AI 浏览器");
    assert!(ui.find(Role::Tab, "阅读模式").is_some());
    ui.click(Role::RadioButton, "会话");
    ui.click(Role::Button, "显示或隐藏终端");
    assert!(ui.find(Role::Tab, "终端").is_some());
    ui.click(Role::Tab, "命令");
    ui.app.dock.group.commands.command_input = "git push --force --dry-run origin main".into();
    ui.frame();
    ui.click(Role::Button, "运行命令");
    assert!(ui.find(Role::Button, "批准并运行").is_some());
    assert!(ui.app.dock.group.commands.pending_approval.is_some());
    ui.click(Role::Button, "English");
    assert_eq!(brand::title(), "Yi");
    assert_no_repeated_brand(&ui);
    assert!(ui.find(Role::Button, "Approve & Run").is_some());
    assert_eq!(
        ui.app.inline_error.as_ref().unwrap().to_string(),
        "Enter a local Git repository path first."
    );
    assert_eq!(
        ui.app
            .dock
            .group
            .commands
            .pending_approval
            .as_ref()
            .unwrap()
            .0,
        "git push --force --dry-run origin main"
    );
    assert!(ui.app.dock.group.commands.blocks.is_empty());
    ui.click(Role::Button, "Dismiss");
    assert!(ui.app.dock.group.commands.pending_approval.is_none());
    assert!(ui.app.task_title_input.is_empty());
    assert!(ui.app.task_prompt_input.is_empty());
    assert_eq!(store.load().unwrap().settings.language, UiLanguage::English);
    drop(ui);

    let mut ui = open(tmp.path());
    assert_eq!(brand::title(), "Yi");
    assert!(ui.find(Role::Button, "Add project").is_some());
    assert!(ui.find(Role::RadioButton, "Model settings").is_some());
    ui.app.task_title_input = "用户草稿 project α".into();
    ui.app.task_prompt_input = "Keep {prompt} unchanged".into();
    ui.app.check_command_input = "echo ok".into();
    ui.app.repair_instruction_input = "请保留这个字段".into();
    ui.resize(860, 580);
    ui.click(Role::Button, "简体中文");
    assert_eq!(brand::title(), "易");
    assert!(ui.find(Role::RadioButton, "模型设置").is_some());
    assert_no_repeated_brand(&ui);
    assert_eq!(ui.app.task_title_input, "用户草稿 project α");
    assert_eq!(ui.app.task_prompt_input, "Keep {prompt} unchanged");
    assert_eq!(ui.app.check_command_input, "echo ok");
    assert_eq!(ui.app.repair_instruction_input, "请保留这个字段");
    assert_eq!(
        store.load().unwrap().settings.language,
        UiLanguage::SimplifiedChinese
    );
    drop(ui);

    let mut ui = open(tmp.path());
    ui.click(Role::Button, "体验离线演示");
    let deadline = Instant::now() + Duration::from_secs(15);
    while ui.find(Role::Button, "批准并合并").is_none() {
        assert!(
            Instant::now() < deadline,
            "Chinese demo did not reach approval"
        );
        std::thread::sleep(Duration::from_millis(20));
        ui.frame();
    }
    let task = ui.app.selected_task().unwrap();
    assert_eq!(task.status, TaskStatus::AwaitingApproval);
    assert_eq!(task.attempt, 2);
    let title = task.title.clone();
    assert!(title.contains("折扣上限"));
    assert!(
        ui.all(Role::Label)
            .iter()
            .any(|el| el.name() == Some("审查通过"))
    );
    let transcript = ui.all(Role::Label);
    assert!(
        transcript
            .iter()
            .any(|el| el.name().is_some_and(|s| s.contains("已修复 split_total")))
    );
    assert!(
        transcript
            .iter()
            .any(|el| el.name().is_some_and(|s| s.contains("4 项测试通过")))
    );
    assert!(!transcript.iter().any(|el| {
        el.name()
            .is_some_and(|s| s.contains("applying targeted repair from feedback"))
    }));
    assert!(task.timeline.iter().any(|entry| {
        entry
            .detail
            .contains("applying targeted repair from feedback")
    }));
    ui.click(Role::Button, "显示或隐藏差异和检查");
    ui.click(Role::Tab, "检查");
    assert!(
        ui.all(Role::Label)
            .iter()
            .any(|el| el.name().is_some_and(|s| s.contains("ZeroDivisionError")))
    );
    ui.click(Role::Button, "English");
    assert!(ui.find(Role::Button, "Approve & Merge").is_some());
    assert_eq!(ui.app.selected_task().unwrap().title, title);
    assert_eq!(
        ui.app.selected_task().unwrap().status,
        TaskStatus::AwaitingApproval
    );

    // Exercise only the UI snapshot. Leave the real task awaiting human approval.
    ui.app.tasks[0].status = TaskStatus::WorkerRunning { attempt: 2 };
    ui.frame();
    assert_status(&ui, "Working");
    ui.click(Role::RadioButton, "Model settings");
    assert_no_repeated_brand(&ui);
    ui.click(Role::RadioButton, "Chat");
    ui.app.tasks[0].status = TaskStatus::ReviewerRunning { attempt: 2 };
    ui.frame();
    assert_status(&ui, "Reviewer Running");
    ui.click(Role::Button, "简体中文");
    assert_status(&ui, "正在审查");
    ui.app.tasks[0].status = TaskStatus::AwaitingApproval;
    ui.frame();
    assert_no_repeated_brand(&ui);
    ui.click(Role::Button, "新会话");
    assert_no_repeated_brand(&ui);
}
