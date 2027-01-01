//! Real ConPTY on Windows and a Unix PTY on Linux. No live model or account.
use cpui_agent_tools::terminal::{Control, Planner, Process, Terminal};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn until(terminal: &mut Terminal, condition: impl Fn(&Terminal) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(26);
    loop {
        terminal.poll();
        terminal.advance();
        if condition(terminal) {
            return;
        }
        assert!(
            Instant::now() < deadline
                && !matches!(terminal.process(), Process::Failed(_) | Process::Exited(_)),
            "state {:?} / {:?}, line {:?}, cursor {:?}, screen {:?}",
            terminal.process(),
            terminal.control(),
            terminal.current_line(),
            terminal.screen().cursor_position(),
            terminal.screen().contents()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn open(dir: &std::path::Path) -> Terminal {
    let mut t = Terminal::start(dir.to_path_buf(), 22, 140, Arc::new(|| {}));
    until(&mut t, |t| t.at_prompt());
    t
}

#[test]
fn human_agent_human_share_one_live_process_and_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("handoff-folder")).unwrap();
    let mut t = open(dir.path());
    let process = t.process().clone();
    assert!(t.input(b"cd handoff-folder\r"));
    until(&mut t, |t| {
        t.at_prompt() && t.current_line().contains("handoff-folder")
    });
    let steps = Arc::new(AtomicUsize::new(0));
    let count = steps.clone();
    let planner: Planner = Arc::new(move |context, _| {
        assert!(context.contains("handoff-folder"));
        let s = match count.fetch_add(1, Ordering::SeqCst) {
            0 => r#"{"action":"line","command":"pwd"}"#,
            1 => r#"{"action":"line","command":"echo agent-checked"}"#,
            2 => {
                assert!(context.contains("agent-checked"));
                r#"{"action":"line","command":"git push --force origin main"}"#
            }
            _ => panic!("agent continued after a risky command"),
        };
        Ok(s.into())
    });
    assert!(t.hand_off("check the folder", planner));
    until(&mut t, |t| matches!(t.control(), Control::Approval(_)));
    assert!(t.screen().contents().contains("agent-checked"));
    assert!(!t.screen().contents().contains("push --force"));
    assert_eq!(steps.load(Ordering::SeqCst), 3);
    assert!(t.input(b"echo human-back\r"));
    assert!(!t.approve());
    until(&mut t, |t| {
        t.at_prompt() && t.screen().contents().contains("human-back")
    });
    assert_eq!(t.control(), &Control::Human);
    assert!(t.current_line().contains("handoff-folder"));
    assert_eq!(t.process(), &process);
    t.resize(20, 105);
    assert_eq!(t.screen().size().1.get(), 105);
}

#[test]
fn taking_back_revokes_late_replies_and_approval_is_one_shot() {
    let dir = tempfile::tempdir().unwrap();
    let mut t = open(dir.path());
    let (started, rx) = std::sync::mpsc::channel();
    let (returned, done) = std::sync::mpsc::channel();
    assert!(t.hand_off(
        "take over",
        Arc::new(move |_, cancel| {
            started.send(()).unwrap();
            for _ in 0..200 {
                if cancel.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            returned.send(cancel.load(Ordering::Acquire)).unwrap();
            Ok(r#"{"action":"line","command":"echo late-write"}"#.into())
        })
    ));
    until(&mut t, |t| t.control() == &Control::Thinking);
    rx.recv_timeout(Duration::from_secs(4)).unwrap();
    t.take_back();
    assert!(done.recv_timeout(Duration::from_secs(4)).unwrap());
    t.poll();
    assert!(!t.advance());

    let count = AtomicUsize::new(0);
    assert!(t.hand_off(
        "make a test file",
        Arc::new(move |_, _| {
            Ok(if count.fetch_add(1, Ordering::SeqCst) == 0 {
                r#"{"action":"line","command":"echo approved > result.txt"}"#
            } else {
                r#"{"action":"done","message":"ok"}"#
            }
            .into())
        })
    ));
    until(&mut t, |t| matches!(t.control(), Control::Approval(_)));
    assert!(!dir.path().join("result.txt").exists());
    assert!(t.approve());
    assert!(!t.approve());
    until(&mut t, |t| matches!(t.control(), Control::Finished(_)));
    assert!(dir.path().join("result.txt").exists());
    assert!(!t.screen().contents().contains("late-write"));
}

#[test]
fn agent_yields_the_actual_programs_input_prompt_without_sending_it_out() {
    let dir = tempfile::tempdir().unwrap();
    let mut t = open(dir.path());
    let program = if cfg!(windows) {
        "$answer=Read-Host 'Password'; Write-Output ('received-'+$answer)"
    } else {
        "printf 'Password: '; read -r answer; echo received-$answer"
    };
    let pid = t.process().clone();
    let step = AtomicUsize::new(0);
    assert!(t.hand_off(
        "ask",
        Arc::new(move |_, _| {
            assert_eq!(
                step.fetch_add(1, Ordering::SeqCst),
                0,
                "prompt was sent to planner"
            );
            Ok(serde_json::json!({"action":"line","command":program}).to_string())
        })
    ));
    until(&mut t, |t| matches!(t.control(), Control::Approval(_)));
    assert!(t.approve());
    until(&mut t, |t| t.control() == &Control::Sensitive);
    assert!(t.input(b"sample\r"));
    until(&mut t, |t| {
        t.at_prompt() && t.screen().contents().contains("received-sample")
    });
    assert_eq!(t.process(), &pid);
}

#[test]
fn agent_can_answer_in_a_human_started_process_only_after_review() {
    let dir = tempfile::tempdir().unwrap();
    let mut t = open(dir.path());
    let pid = t.process().clone();
    let read = if cfg!(windows) {
        "$tag=Read-Host 'Tag'; Write-Output ('selected-'+$tag)\r"
    } else {
        "printf 'Tag: '; read -r tag; echo selected-$tag\r"
    };
    assert!(t.input(read.as_bytes()));
    until(&mut t, |t| t.current_line().trim_end() == "Tag:");
    let step = AtomicUsize::new(0);
    assert!(t.hand_off(
        "supply a test tag",
        Arc::new(move |prompt, _| {
            if step.fetch_add(1, Ordering::SeqCst) == 0 {
                assert!(prompt.contains("Tag:"));
                // Even a normally automatic line must not be typed into a program.
                Ok(r#"{"action":"line","command":"pwd"}"#.into())
            } else {
                assert!(prompt.contains("selected-pwd"));
                Ok(r#"{"action":"done","message":"ok"}"#.into())
            }
        })
    ));
    until(&mut t, |t| matches!(t.control(), Control::Approval(_)));
    assert_eq!(t.current_line().trim_end(), "Tag:");
    assert!(t.approve());
    // Render again before consuming PTY output, exactly as a second CPUI
    // layout pass can. The old request must not force a spurious handback.
    assert!(t.advance());
    assert_eq!(t.control(), &Control::Observing);
    until(&mut t, |t| matches!(t.control(), Control::Finished(_)));
    assert_eq!(t.process(), &pid);
    assert!(t.input("echo 已接回\r".as_bytes()));
    until(&mut t, |t| {
        t.at_prompt() && t.screen().contents().matches("已接回").count() >= 2
    });
}

#[test]
fn manual_interrupt_recovers_a_live_shell_and_invalidates_old_approval() {
    let dir = tempfile::tempdir().unwrap();
    let mut t = open(dir.path());
    let pid = t.process().clone();
    let pause = if cfg!(windows) {
        "Write-Output 'begin-wait'; Start-Sleep -Seconds 60\r"
    } else {
        "echo begin-wait; sleep 60\r"
    };
    assert!(t.input(pause.as_bytes()));
    until(&mut t, |t| {
        !t.at_prompt() && t.screen().contents().matches("begin-wait").count() >= 2
    });
    assert!(t.input(&[3]));
    until(&mut t, Terminal::at_prompt);
    assert_eq!(t.process(), &pid);
    assert!(t.hand_off(
        "inspect",
        Arc::new(|_, _| Ok(r#"{"action":"line","command":"echo pending > pending.txt"}"#.into()))
    ));
    until(&mut t, |t| matches!(t.control(), Control::Approval(_)));
    t.resize(18, 110);
    assert_eq!(t.control(), &Control::Stale);
    assert!(!t.approve() && !dir.path().join("pending.txt").exists());
}
