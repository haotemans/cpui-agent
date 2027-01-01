//! Stateless terminal planners. The process runs in an empty directory and
//! receives a redacted screen through stdin, never the terminal's file handles.
//! Only the terminal controller is allowed to submit the returned action.
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalPlanner {
    Codex,
    Claude,
}

impl TerminalPlanner {
    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
        }
    }

    fn program(self) -> Result<PathBuf, String> {
        let bin = match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        };
        // Prefer the executable over an npm shim. Never look in the project
        // directory for a program whose name matches an agent.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let extensions: &[&str] = if cfg!(windows) {
            &[".exe", ".cmd"]
        } else {
            &[""]
        };
        for ext in extensions {
            let filename = format!("{bin}{ext}");
            if let Some(file) = std::env::split_paths(&path)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join(&filename))
                .find(|file| file.is_file())
            {
                return Ok(file);
            }
        }
        Err(format!("{} · PATH", self.name()))
    }

    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Codex => &[
                "exec",
                "--skip-git-repo-check",
                "--ephemeral",
                "--ignore-user-config",
                "--sandbox",
                "read-only",
                "--disable",
                "shell_tool",
                "--disable",
                "unified_exec",
                "--disable",
                "apps",
                "--disable",
                "hooks",
                "--no-subagents",
                "--no-read-memories",
                "--color",
                "never",
                "-",
            ],
            Self::Claude => &[
                "-p",
                "--output-format",
                "text",
                "--tools",
                "",
                "--disable-slash-commands",
                "--strict-mcp-config",
                "--no-session-persistence",
                "--settings",
                r#"{"disableAllHooks":true}"#,
            ],
        }
    }

    pub fn propose(self, prompt: &str, cancel: &AtomicBool) -> Result<String, String> {
        let mut cmd = Command::new(self.program()?);
        cmd.args(self.args());
        run_planner(cmd, prompt, cancel).map_err(|err| format!("{} · {err}", self.name()))
    }
}

fn run_planner(mut cmd: Command, input: &str, cancel: &AtomicBool) -> Result<String, String> {
    if cancel.load(Ordering::Acquire) {
        return Err("Cancelled".into());
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    cmd.current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // CLI diagnostics may echo the entire prompt or credentials.
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let input = input.as_bytes().to_vec();
    std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut data = String::new();
        let result = stdout.take(32769).read_to_string(&mut data);
        let _ = tx.send(result.map(|_| data));
    });
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let cancelled = cancel.load(Ordering::Acquire);
        if cancelled || Instant::now() > deadline {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let system = PathBuf::from(
                    std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
                );
                let _ = Command::new(system.join(r"System32\taskkill.exe"))
                    .args(["/F", "/T", "/PID", &child.id().to_string()])
                    .creation_flags(0x0800_0000)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            #[cfg(unix)]
            let _ = Command::new("/bin/kill")
                .args(["-KILL", "--", &format!("-{}", child.id())])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancelled { "Cancelled" } else { "Timeout" }.to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => return Err(status.to_string()),
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err.to_string());
            }
        }
    }
    let raw = rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|err| err.to_string())?
        .map_err(|err| err.to_string())?;
    if raw.len() > 32768 {
        return Err("Response too large".into());
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reclaiming_the_terminal_stops_the_running_cli() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("ready");
        let mut cmd = Command::new(if cfg!(windows) { "python" } else { "python3" });
        cmd.args([
            "-c",
            "import pathlib,sys,time; pathlib.Path(sys.argv[1]).touch(); time.sleep(60)",
        ])
        .arg(&marker);
        let cancelled = std::sync::Arc::new(AtomicBool::new(false));
        let signal = cancelled.clone();
        let worker = std::thread::spawn(move || run_planner(cmd, "offline test", &signal));
        let end = Instant::now() + Duration::from_secs(15);
        while !marker.exists() && !worker.is_finished() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(30));
        }
        let start = Instant::now();
        cancelled.store(true, Ordering::Release);
        let outcome = worker.join().unwrap();
        assert!(marker.exists(), "planner failed to launch: {outcome:?}");
        assert_eq!(outcome, Err("Cancelled".to_string()));
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn planner_transports_data_on_stdin_without_running_prompt_as_code() {
        let mut cmd = Command::new(if cfg!(windows) { "python" } else { "python3" });
        cmd.args([
            "-c",
            "import sys; sys.stdout.buffer.write(sys.stdin.buffer.read())",
        ]);
        let raw = "连接测试 $() ; &&\n\"quotes\"";
        let result = run_planner(cmd, raw, &AtomicBool::new(false)).unwrap();
        assert_eq!(result, raw);
        assert!(run_planner(Command::new("never-spawn"), raw, &AtomicBool::new(true)).is_err());
    }
}
