//! Exercise the production PTY via desktop controls, with no model account.
use cpui::{BaseColor, Key, Theme};
use cpui_agent_app::{AppLaunchConfig, CpuiAgentApp};
use cpui_agent_tools::terminal::{Control, Process, Terminal};
use cpui_test::{Harness, Role, Setup};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "../../test-support/model.rs"]
mod model;
use model::Model;

fn app(dir: &Path) -> Harness<CpuiAgentApp> {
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
        ui.advance(Duration::from_millis(380));
        ui.assert_snapshot(name);
    }
}

fn terminal(ui: &Harness<CpuiAgentApp>) -> &Terminal {
    &ui.app.dock.group.selected().unwrap().live
}

fn wait(ui: &mut Harness<CpuiAgentApp>, check: impl Fn(&Terminal) -> bool) {
    let end = Instant::now() + Duration::from_secs(27);
    loop {
        ui.frame();
        let t = terminal(ui);
        if check(t) {
            return;
        }
        assert!(
            Instant::now() < end && !matches!(t.process(), Process::Failed(_) | Process::Exited(_)),
            "{:?} {:?} {:?} {:?}",
            t.process(),
            t.control(),
            t.current_line(),
            t.screen().contents()
        );
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn interactive_terminal_belongs_to_the_chat_and_survives_handoff() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ui = app(tmp.path());
    let ready = r#"{"action":"line","command":"echo yi-terminal-ready"}"#;
    let done = r#"{"action":"done","message":"yi-terminal-ready"}"#;
    let model = Model::replies(&[
        r#"{"action":"line","command":"pwd"}"#,
        ready,
        done,
        ready,
        done,
    ]);
    ui.app.models.connections.push(model.connection.clone());
    ui.app.choose_model(0);
    ui.app.launch_demo_chats().unwrap();
    let end = Instant::now() + Duration::from_secs(28);
    while ui.app.tasks.len() != 3
        || ui
            .app
            .tasks
            .iter()
            .any(|t| t.status != cpui_agent_orchestrator::TaskStatus::AwaitingApproval)
    {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(25));
        ui.frame();
    }
    ui.advance(Duration::from_secs(8));
    ui.click(Role::Button, "显示或隐藏终端");
    wait(&mut ui, Terminal::at_prompt);
    let first = terminal(&ui).process().clone();
    let worktree = ui
        .app
        .selected_task()
        .unwrap()
        .worktree
        .as_ref()
        .unwrap()
        .worktree_path
        .clone();
    assert_eq!(ui.app.dock.group.selected().unwrap().initial_dir, worktree);
    let surface = ui.get(Role::MultilineTextInput, "交互终端").rect();
    let composer = ui.get(Role::Button, "发送追问").rect();
    assert!(
        surface.w > 800.0 && surface.y > composer.y + composer.h && surface.h > 100.0,
        "{surface:?} {composer:?}"
    );
    ui.click(Role::MultilineTextInput, "交互终端");
    ui.type_text("git status --short");
    ui.key(Key::Enter);
    wait(&mut ui, |t| {
        t.at_prompt() && t.screen().contents().contains("pricing.py")
    });
    preview(&mut ui, "yi-terminal");

    ui.click(Role::Button, "交给易");
    assert!(ui.find(Role::Button, "选择终端智能体").is_none());
    ui.app.dock.group.selected_mut().unwrap().goal = "查看当前目录并确认终端可用".into();
    ui.frame();
    preview(&mut ui, "yi-handoff");
    ui.click(Role::Button, "开始接力");
    assert!(ui.find(Role::Button, "接回").is_some());
    preview(&mut ui, "yi-operating");
    wait(&mut ui, |t| matches!(t.control(), Control::Finished(_)));
    ui.frame();
    assert!(
        terminal(&ui)
            .screen()
            .contents()
            .contains("yi-terminal-ready")
    );
    assert_eq!(&first, terminal(&ui).process());
    preview(&mut ui, "yi-complete");
    let requests = model.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(
        requests[0]["body"]
            .to_string()
            .contains("查看当前目录并确认终端可用")
    );
    assert!(
        requests
            .iter()
            .all(|request| request["body"]["model"] == "yi-test")
    );
    drop(requests);

    // Inject a proposal, never a live account. Nothing can run before a decision.
    let tab = ui.app.dock.group.selected_mut().unwrap();
    assert!(tab.live.hand_off(
        "inspect pricing",
        Arc::new(|_, _| { Ok(r#"{"action":"line","command":"git diff -- pricing.py"}"#.into()) })
    ));
    wait(&mut ui, |t| matches!(t.control(), Control::Approval(_)));
    ui.frame();
    ui.get(Role::Button, "仅批准这一步");
    preview(&mut ui, "yi-approval");
    ui.click(Role::Button, "接回");
    assert_eq!(terminal(&ui).control(), &Control::Human);
    assert!(
        !terminal(&ui)
            .screen()
            .contents()
            .contains("git diff -- pricing.py")
    );
    ui.click(Role::MultilineTextInput, "交互终端");
    ui.type_text("echo human-back");
    ui.key(Key::Enter);
    wait(&mut ui, |t| {
        t.at_prompt() && t.screen().contents().matches("human-back").count() >= 2
    });
    ui.click(Role::Button, "新建终端");
    wait(&mut ui, Terminal::at_prompt);
    assert_ne!(terminal(&ui).process(), &first);
    assert!(!terminal(&ui).screen().contents().contains("human-back"));
    ui.click(Role::Button, "切换终端");
    ui.click(
        Role::MenuItem,
        if cfg!(windows) {
            "PowerShell 1"
        } else {
            "Shell 1"
        },
    );
    assert_eq!(terminal(&ui).process(), &first);

    let open = |id: &str| {
        let t = ui.app.tasks.iter().find(|t| t.id == id).unwrap();
        format!("打开 {}（{}）", t.title, t.id)
    };
    let (one, two) = (open("task-001"), open("task-002"));
    ui.click(Role::Button, "继续交给易");
    ui.click(Role::Button, "开始接力");
    ui.click(Role::Button, &two);
    assert_ne!(terminal(&ui).process(), &first);
    ui.click(Role::Button, &one);
    assert_eq!(terminal(&ui).process(), &first);
    assert_eq!(terminal(&ui).control(), &Control::Human);
    ui.click(Role::Button, "隐藏终端面板");
    assert!(!ui.app.dock.open);
    ui.click(Role::Button, "显示或隐藏终端");
    assert_eq!(terminal(&ui).process(), &first);
    ui.click(Role::Button, "放大终端面板");
    assert!(ui.app.dock.expanded);
    assert!(ui.get(Role::MultilineTextInput, "交互终端").rect().h > 530.0);
    ui.click(Role::Button, "外观");
    ui.click(Role::MenuItem, "深色");
    ui.frame();
    preview(&mut ui, "yi-terminal-full");
    ui.click(Role::Button, "还原终端面板");
    ui.resize(860, 580);
    let give = ui.get(Role::Button, "继续交给易").rect();
    assert!(
        give.x + give.w <= 860.0 && give.y + give.h <= 580.0,
        "{give:?}"
    );
    preview(&mut ui, "yi-terminal-compact");
    ui.click(Role::Button, "终止当前终端");
    ui.click(Role::Button, "终止");
    assert_eq!(ui.app.dock.group.tabs.len(), 1);

    ui.resize(1280, 820);
    // The previous handoff can be revoked before it reaches the model. Give
    // the next one its own endpoint so it can never consume the wrong reply.
    let next_model = Model::replies(&[ready, done]);
    ui.app
        .models
        .connections
        .push(next_model.connection.clone());
    ui.app.choose_model(1);
    ui.app.repair_instruction_input = "/终端 检查工作树，列出修改的文件".into();
    ui.frame();
    ui.click(Role::Button, "在新终端中交给易");
    wait(&mut ui, Terminal::at_prompt);
    let tab = ui.app.dock.group.selected().unwrap();
    assert!(tab.editing);
    assert_eq!(tab.goal, "检查工作树，列出修改的文件");
    assert_eq!(tab.initial_dir, worktree);
    assert_eq!(tab.live.control(), &Control::Human);
    assert_eq!(ui.app.tasks.len(), 3);
    assert!(ui.app.repair_instruction_input.is_empty());
    preview(&mut ui, "yi-goal");
    let old_count = model.requests.lock().unwrap().len();

    ui.click(Role::Button, "开始接力");
    wait(&mut ui, |t| matches!(t.control(), Control::Finished(_)));
    assert_eq!(model.requests.lock().unwrap().len(), old_count);
    assert_eq!(next_model.requests.lock().unwrap().len(), 2);
    assert!(
        terminal(&ui)
            .screen()
            .contents()
            .contains("yi-terminal-ready")
    );
}

#[test]
fn no_project_uses_home_and_never_the_application_data_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let ui = app(tmp.path());
    let (path, label) = ui.app.resolved_shell_cwd();
    assert_eq!(path, std::env::home_dir().unwrap());
    assert_ne!(path, tmp.path());
    assert_eq!(label, "用户主目录");
}

#[test]
fn approving_one_step_transfers_the_next_input_to_the_user() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ui = app(tmp.path());
    ui.click(Role::Button, "显示或隐藏终端");
    wait(&mut ui, Terminal::at_prompt);
    let pid = terminal(&ui).process().clone();
    let tab = ui.app.dock.group.selected_mut().unwrap();
    let command = if cfg!(windows) {
        "$null = Read-Host 'Verification code'; Write-Output 'input-received'"
    } else {
        "printf 'Verification code: '; read -r reply; echo input-received"
    };
    let calls = std::sync::atomic::AtomicUsize::new(0);
    assert!(tab.live.hand_off(
        "test",
        Arc::new(move |_, _| {
            assert_eq!(calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst), 0);
            Ok(format!(r#"{{"action":"line","command":"{command}"}}"#))
        })
    ));
    wait(&mut ui, |t| matches!(t.control(), Control::Approval(_)));
    ui.frame();
    ui.click(Role::Button, "仅批准这一步");
    wait(&mut ui, |t| t.control() == &Control::Sensitive);
    ui.frame();
    ui.get(Role::Button, "继续交给易");
    preview(&mut ui, "yi-your-turn");
    ui.type_text("demo-code");
    ui.key(Key::Enter);
    wait(&mut ui, |t| {
        t.at_prompt() && t.screen().contents().matches("input-received").count() >= 2
    });
    assert_eq!(terminal(&ui).process(), &pid);
    assert_eq!(terminal(&ui).control(), &Control::Human);
    let visible = cpui_agent_tools::terminal::screen_for_agent(&terminal(&ui).screen().contents());
    assert!(!visible.contains("demo-code"));
}
