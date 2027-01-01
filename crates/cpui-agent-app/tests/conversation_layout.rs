//! Real CPUI frames recorded only on an opt-in CI run. These tests never open user data.
use std::path::Path;
use std::time::{Duration, Instant};

use cpui::{BaseColor, Theme};
use cpui_agent_app::{AppLaunchConfig, CpuiAgentApp};
use cpui_agent_orchestrator::TaskStatus;
use cpui_test::{Harness, Role, Setup};

#[path = "../../test-support/model.rs"]
mod model;
use model::Model;

fn desktop(dir: &Path) -> Harness<CpuiAgentApp> {
    let app = CpuiAgentApp::new(AppLaunchConfig {
        data_dir: dir.to_owned(),
        auto_run_demo: false,
        step_delay: Duration::ZERO,
    });
    let mut ui = Harness::with(Setup::new().size(1280, 820), app);
    let mut light = Theme::light().with_base_color(BaseColor::Slate);
    let mut dark = Theme::dark().with_base_color(BaseColor::Slate);
    light.motion = 0.0;
    dark.motion = 0.0;
    ui.ctx.set_themes(light, dark);
    ui.frame();
    ui
}

fn preview(ui: &mut Harness<CpuiAgentApp>, name: &str) {
    if std::env::var("CPUI_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        ui.leave();
        ui.advance(Duration::from_millis(450));
        ui.assert_snapshot(name);
    }
}

#[test]
fn one_mark_with_hover_name_and_working_window_controls() {
    let temp = tempfile::tempdir().unwrap();
    let mut ui = desktop(temp.path());
    for (w, h) in [(1280, 820), (860, 580)] {
        ui.resize(w, h);
        assert_eq!(ui.all(Role::Image).len(), 1);
        assert!(ui.find(Role::Label, "易").is_none());
        ui.hover(Role::Image, "易");
        ui.advance(Duration::from_millis(400));
        assert!(ui.find(Role::Label, "易").is_some());
        ui.leave();
        ui.advance(Duration::from_millis(400));
        assert!(ui.find(Role::Label, "易").is_none());
        assert_eq!(ui.all(Role::Image).len(), 1);
        assert!(ui.find(Role::Tab, "差异").is_none());
        let right = ui.get(Role::Button, "发送消息").rect();
        assert!(right.x + right.w <= w as f32 && right.y + right.h <= h as f32);
    }
    #[cfg(not(target_os = "macos"))]
    {
        assert!(ui.click(Role::Button, "最小化").minimize_window);
        assert_eq!(
            ui.click(Role::Button, "最大化").window_maximized,
            Some(true)
        );
        assert!(ui.click(Role::Button, "关闭窗口").request_close);
    }
}

#[test]
fn native_chat_uses_the_configured_model_and_recovers_the_same_thread() {
    let temp = tempfile::tempdir().unwrap();
    let mut ui = desktop(temp.path());
    let fixture =
        cpui_agent_workspace::DemoRepoFixture::create_or_reset(&temp.path().join("pricing"))
            .unwrap();
    let service = Model::replies(&[
        r#"{"action":"read","path":"pricing.py"}"#,
        "金额分摊逻辑在 pricing.py 的 split_total 函数里。当前还没有校验份数。",
        r#"{"action":"read","path":"pricing.py"}"#,
        "可以在计算前检查份数是否大于零，并为零和负数各补一条测试。",
        r#"{"action":"line","command":"git status --short"}"#,
        r#"{"action":"done","message":"工作树干净，没有未提交的改动。"}"#,
    ]);
    ui.app.repo_path_input = fixture.repo_path.display().to_string();
    ui.app.open_repo_from_input();
    let until = Instant::now() + Duration::from_secs(15);
    while ui.app.selected_project().is_none() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(15));
        ui.frame();
    }
    ui.app.task_prompt_input = "帮我看看金额分摊的逻辑在哪里".into();
    ui.frame();
    ui.click(Role::Button, "发送消息");
    assert!(ui.app.tasks.is_empty());
    assert_eq!(ui.app.view_mode, cpui_agent_app::app::ViewMode::Models);
    ui.app.models.draft = service.connection.clone();
    ui.app.models.result = None;
    ui.frame();
    ui.advance(Duration::from_secs(8));
    preview(&mut ui, "yi-models");
    ui.click(Role::Button, "保存并使用");
    assert_eq!(ui.app.task_prompt_input, "帮我看看金额分摊的逻辑在哪里");
    ui.click(Role::Button, "发送消息");
    for attempt in 1..=2 {
        let until = Instant::now() + Duration::from_secs(15);
        while !ui
            .app
            .selected_task()
            .is_some_and(|t| t.status == TaskStatus::AwaitingReply && t.attempt == attempt)
        {
            assert!(
                Instant::now() < until,
                "{:?}",
                ui.app.selected_task().map(|t| &t.status)
            );
            std::thread::sleep(Duration::from_millis(15));
            ui.frame();
        }
        ui.advance(Duration::from_secs(2));
        assert!(ui.find(Role::Button, "批准并合并").is_none());
        assert!(ui.find(Role::Button, "发送追问").is_some());
        if attempt == 1 {
            ui.app.repair_instruction_input = "如果传入的份数是 0，应该怎么处理？".into();
            ui.frame();
            ui.click(Role::Button, "发送追问");
        }
    }
    preview(&mut ui, "yi-native");
    let requests = service.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(
        requests[2]["body"]
            .to_string()
            .contains("当前还没有校验份数")
    );
    drop(requests);
    let selected = ui.app.selected_task_id.clone();
    drop(ui);
    let mut ui = desktop(temp.path());
    assert_eq!(ui.app.selected_task_id, selected);
    assert_eq!(
        ui.app.selected_task().unwrap().status,
        TaskStatus::AwaitingReply
    );
    assert_eq!(ui.app.models.current().unwrap().model, "yi-test");
    assert_eq!(ui.app.tasks.len(), 1);
    let worktree = ui
        .app
        .selected_task()
        .unwrap()
        .worktree
        .as_ref()
        .unwrap()
        .worktree_path
        .clone();
    ui.app.repair_instruction_input = "/终端 检查当前工作树是否有未提交的改动".into();
    ui.frame();
    ui.click(Role::Button, "在新终端中交给易");
    let until = Instant::now() + Duration::from_secs(25);
    while !ui
        .app
        .dock
        .group
        .selected()
        .is_some_and(|tab| tab.live.at_prompt())
    {
        assert!(Instant::now() < until, "Waiting for the restored shell");
        std::thread::sleep(Duration::from_millis(20));
        ui.frame();
    }
    assert_eq!(ui.app.dock.group.selected().unwrap().initial_dir, worktree);
    assert_eq!(service.requests.lock().unwrap().len(), 4);
    preview(&mut ui, "yi-native-handoff");
    ui.click(Role::Button, "开始接力");
    let until = Instant::now() + Duration::from_secs(25);
    loop {
        let term = &ui.app.dock.group.selected().unwrap().live;
        if matches!(
            term.control(),
            cpui_agent_tools::terminal::Control::Finished(_)
        ) {
            break;
        }
        assert!(Instant::now() < until, "{:?}", term.control());
        std::thread::sleep(Duration::from_millis(20));
        ui.frame();
    }
    preview(&mut ui, "yi-native-terminal");
    assert_eq!(ui.app.selected_task_id, selected);
    let requests = service.requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    assert!(requests[4]["body"].to_string().contains("检查当前工作树"));
    assert!(
        requests[5]["body"]
            .to_string()
            .contains("git status --short")
    );
    assert!(
        requests
            .iter()
            .all(|request| request["body"]["model"] == "yi-test")
    );
}

#[test]
fn chats_are_nested_under_the_project_and_ordered_by_activity() {
    let temp = tempfile::tempdir().unwrap();
    let mut ui = desktop(temp.path());
    preview(&mut ui, "yi-start");
    let ids = ui.app.launch_demo_chats().unwrap();
    let deadline = Instant::now() + Duration::from_secs(25);
    while ui.app.tasks.len() != 3
        || !ui
            .app
            .tasks
            .iter()
            .all(|t| t.status == TaskStatus::AwaitingApproval)
    {
        assert!(
            Instant::now() < deadline,
            "demo did not finish: {:?}",
            ui.app.tasks.iter().map(|t| &t.status).collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(15));
        ui.frame();
    }
    ui.leave();
    ui.advance(Duration::from_secs(8));
    let original = ui.app.selected_task().unwrap().clone();
    assert_eq!(original.id, ids[0]);
    assert!(ui.app.tasks.iter().all(|t| t.depends_on.is_none()
        && t.check_runs.last().unwrap().passed
        && t.merge_commit.is_none()));
    assert_eq!(
        ui.app
            .tasks
            .iter()
            .filter(|t| t.worker_adapter_id == "scripted-fast")
            .count(),
        2
    );
    preview(&mut ui, "yi-demo");
    let main = format!("打开 {}（{}）", original.title, original.id);
    let fast = ui.app.tasks.iter().find(|t| t.id == ids[1]).unwrap();
    let receipt = format!("打开 {}（{}）", fast.title, fast.id);
    let receipt_prompt = fast.prompt.clone();
    let summary = ui.app.tasks.iter().find(|t| t.id == ids[2]).unwrap();
    let split = format!("打开 {}（{}）", summary.title, summary.id);
    let split_prompt = summary.prompt.clone();

    // The same project contains both threads. Their messages and drafts stay separate.
    ui.click(Role::Button, &receipt);
    ui.app.repair_instruction_input = "补充一组边界条件".into();
    ui.frame();
    assert!(ui.find(Role::Label, &receipt_prompt).is_some());
    assert!(
        ui.find(
            Role::Label,
            "已实现 receipt.py，并在 test_receipt.py 中添加测试。"
        )
        .is_some()
    );
    ui.click(Role::Button, &split);
    assert!(ui.app.repair_instruction_input.is_empty());
    assert!(ui.find(Role::Label, &receipt_prompt).is_none());
    assert!(ui.find(Role::Label, &split_prompt).is_some());
    assert!(
        ui.find(
            Role::Label,
            "已实现 ext_task_003.py，并在 test_ext_task_003.py 中添加测试。"
        )
        .is_some()
    );
    preview(&mut ui, "yi-agent");
    ui.click(Role::Button, &receipt);
    assert_eq!(ui.app.repair_instruction_input, "补充一组边界条件");
    ui.click(Role::Button, "搜索会话");
    ui.type_text("已修复 split_total");
    assert!(ui.find(Role::Button, &main).is_some());
    assert!(ui.find(Role::Button, &receipt).is_none());
    ui.click(Role::Button, "搜索会话");
    ui.click(Role::Button, &main);
    ui.leave();
    ui.advance(Duration::from_millis(450));
    // Include long and older titles for the ordering and search checks.
    for (id, worker, title, age) in [
        ("older", "scripted-mvp", "修复小数金额的舍入误差", 8),
        (
            "next",
            "scripted-mvp",
            "检查折扣逻辑在多个订单合并计算时的表现",
            2,
        ),
        ("report", "scripted-fast", "补充汇总报表测试", 1),
        ("api", "native-agent", "梳理定价接口", 10),
        ("guide", "native-agent", "整理项目说明", 11),
    ] {
        let mut chat = original.clone();
        chat.id = id.into();
        chat.title = title.into();
        chat.prompt = format!("{title}，请给出方案。");
        chat.worker_adapter_id = worker.into();
        chat.reviewer_adapter_id = "native-agent".into();
        chat.updated_at_ms = original.updated_at_ms.saturating_sub(age);
        chat.status = TaskStatus::Merged {
            merge_commit: "abc1234".into(),
        };
        chat.timeline.clear();
        chat.worktree = None;
        ui.app.tasks.push(chat);
    }
    ui.frame();
    preview(&mut ui, "yi-chats");
    let activity = "执行过程 · 2 次检查";
    let prompt = ui.get(Role::Label, &original.prompt).rect();
    let answer = ui.get(Role::Label, "审查通过").rect();
    assert!(prompt.y >= 88.0 && prompt.y < answer.y && prompt.x > answer.x);
    let failed = "第 1 次检查失败，退出码为 1";
    assert!(ui.find(Role::Label, failed).is_none());
    let activity_position = ui.get(Role::Button, activity).center();
    ui.click(Role::Button, activity);
    ui.advance(Duration::from_millis(350));
    assert!(ui.find(Role::Label, failed).is_some());
    let expanded = ui.get(Role::Button, activity).center();
    assert!(
        (activity_position.1 - expanded.1).abs() < 3.0,
        "moved from {activity_position:?} to {expanded:?}"
    );
    ui.click(Role::Button, activity);
    ui.advance(Duration::from_millis(350));
    assert!(ui.find(Role::Label, failed).is_none());
    let open_report = "打开 补充汇总报表测试（report）";
    let y = |name: &str| ui.get(Role::Button, name).center().1;
    assert!(y("收起 mini-pricing 的会话") < y(&main));
    assert!(y(&main) < y("打开 检查折扣逻辑在多个订单合并计算时的表现（next）"));
    assert!(
        y("打开 检查折扣逻辑在多个订单合并计算时的表现（next）")
            < y("打开 修复小数金额的舍入误差（older）")
    );
    assert!(y(&main) < y(open_report));
    assert!(y(open_report) < y("打开 检查折扣逻辑在多个订单合并计算时的表现（next）"));
    assert!(ui.find(Role::Label, "task-001").is_none());
    assert_eq!(ui.all(Role::Image).len(), 1);
    ui.click(Role::Button, "按状态筛选");
    ui.click(Role::MenuItem, "已结束");
    assert!(ui.find(Role::Button, open_report).is_some());
    assert!(ui.find(Role::Button, &main).is_none());
    ui.click(Role::Button, "按状态筛选");
    ui.click(Role::MenuItem, "全部");
    assert!(ui.find(Role::Button, &main).is_some());
    ui.click(Role::Button, "收起 mini-pricing 的会话");
    assert!(ui.find(Role::Button, open_report).is_none());
    ui.click(Role::Button, "搜索会话");
    ui.type_text("汇总");
    assert!(ui.find(Role::Button, open_report).is_some());
    assert!(ui.find(Role::Button, &main).is_none());
    ui.click(Role::Button, open_report);
    assert_eq!(ui.app.selected_task_id.as_deref(), Some("report"));
    assert!(
        ui.find(Role::Label, "补充汇总报表测试，请给出方案。")
            .is_some()
    );
    ui.click(Role::Button, "搜索会话");
    ui.click(Role::Button, &main);
    assert!(ui.find(Role::Button, "批准并合并").is_some());
    ui.click(Role::Button, "2 个文件有变更");
    assert!(ui.find(Role::Tab, "差异").is_some());
    preview(&mut ui, "yi-changes");
    ui.click(Role::Button, "显示或隐藏差异和检查");
    ui.resize(860, 580);
    let send = ui.get(Role::Button, "发送追问").rect();
    assert!(send.x + send.w <= 860.0 && send.y + send.h <= 580.0);
    preview(&mut ui, "yi-compact");
    ui.resize(1280, 820);
    ui.click(Role::Button, "外观");
    ui.click(Role::MenuItem, "深色");
    assert_eq!(ui.app.appearance, cpui::Appearance::Dark);
    assert!(ui.ctx.theme().is_dark());
    preview(&mut ui, "yi-dark");
    ui.click(Role::Button, "在 mini-pricing 新建会话");
    assert!(ui.app.selected_task_id.is_none());
    preview(&mut ui, "yi-compose");

    // An unknown historical agent stays read-only even if its configuration was enabled.
    ui.app
        .tasks
        .iter_mut()
        .find(|t| t.id == ids[1])
        .unwrap()
        .worker_adapter_id = "retired".into();
    ui.frame();
    ui.click(Role::Button, &receipt);
    assert!(ui.find(Role::Label, &receipt_prompt).is_some());
    assert!(
        ui.find(
            Role::Label,
            "这段历史对话仅供查看。可以在同一项目里与易新聊。"
        )
        .is_some()
    );
    assert!(ui.find(Role::Button, "发送追问").is_none());
}
