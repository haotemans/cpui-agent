use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellPolicyMode {
    SafeReadOnly,
    #[default]
    WorkspaceScoped,
    Unrestricted,
}

impl ShellPolicyMode {
    pub fn label(self) -> &'static str {
        match self {
            ShellPolicyMode::SafeReadOnly => "Safe Read-Only",
            ShellPolicyMode::WorkspaceScoped => "Workspace Scoped",
            ShellPolicyMode::Unrestricted => "Unrestricted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellScope {
    #[default]
    SelectedWorktree,
    ProjectRoot,
}

impl ShellScope {
    pub fn label(self) -> &'static str {
        match self {
            ShellScope::SelectedWorktree => "Selected Worktree",
            ShellScope::ProjectRoot => "Project Root",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellGuardDecision {
    Allow,
    RequireApproval { reason: String, risk_level: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellBlockStatus {
    Running,
    Succeeded,
    Failed,
    Cancelled,
    TimedOut,
}

impl ShellBlockStatus {
    pub fn label(self) -> &'static str {
        match self {
            ShellBlockStatus::Running => "running",
            ShellBlockStatus::Succeeded => "ok",
            ShellBlockStatus::Failed => "failed",
            ShellBlockStatus::Cancelled => "cancelled",
            ShellBlockStatus::TimedOut => "timed out",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellBlock {
    pub id: String,
    pub command: String,
    pub cwd: String,
    pub scope_label: String,
    pub status: ShellBlockStatus,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
    pub redacted_secrets: usize,
    pub truncated: bool,
    pub ai_summary: String,
    pub timestamp_ms: u64,
}

impl ShellBlock {
    pub fn to_ai_context_markdown(&self) -> String {
        let exit = self
            .exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "none".to_string());
        let mut lines = vec![
            format!("### AI Shell Block {}", self.id),
            format!("- Command: `{}`", self.command),
            format!("- Scope: {} (`{}`)", self.scope_label, self.cwd),
            format!(
                "- Status: {} (exit {}, {} ms)",
                self.status.label(),
                exit,
                self.duration_ms
            ),
            format!("- Summary: {}", self.ai_summary),
        ];
        if self.redacted_secrets > 0 {
            lines.push(format!("- Redacted secrets: {}", self.redacted_secrets));
        }
        if !self.stdout.trim().is_empty() {
            lines.push(format!("```text\n{}\n```", self.stdout.trim()));
        }
        if !self.stderr.trim().is_empty() {
            lines.push(format!("Stderr:\n```text\n{}\n```", self.stderr.trim()));
        }
        lines.join("\n")
    }

    pub fn to_ai_context_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }
}

#[derive(Debug, Clone)]
pub struct ShellRunOptions {
    pub timeout: Duration,
    pub max_output_bytes: usize,
    pub redact_secrets: bool,
}

impl Default for ShellRunOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            max_output_bytes: 64 * 1024,
            redact_secrets: true,
        }
    }
}

const DESTRUCTIVE_PATTERNS: [(&str, &str, &str); 14] = [
    (
        "rm -rf /",
        "Recursive deletion targeting root path",
        "critical",
    ),
    (
        "rm -rf ~",
        "Recursive deletion targeting home directory",
        "critical",
    ),
    ("rm -rf *", "Wildcard recursive deletion", "high"),
    (
        "git push --force",
        "Force-push can overwrite remote history",
        "high",
    ),
    (
        "git push -f",
        "Force-push can overwrite remote history",
        "high",
    ),
    (
        "git reset --hard",
        "Hard reset discards uncommitted work",
        "high",
    ),
    (
        "git clean -fd",
        "Clean deletes untracked files and folders",
        "high",
    ),
    ("dd if=", "Raw block write command", "critical"),
    ("mkfs", "Filesystem formatting command", "critical"),
    ("shutdown", "System shutdown command", "critical"),
    ("reboot", "System reboot command", "critical"),
    ("format ", "Disk format command", "critical"),
    ("del /s", "Recursive Windows file deletion", "high"),
    ("rd /s", "Recursive Windows directory deletion", "high"),
];

const READ_ONLY_PREFIXES: [&str; 26] = [
    "git status",
    "git diff",
    "git log",
    "git branch",
    "git show",
    "git rev-parse",
    "ls",
    "dir",
    "pwd",
    "cat",
    "head",
    "tail",
    "wc",
    "rg",
    "grep",
    "find",
    "echo",
    "env",
    "which",
    "where",
    "python",
    "python3",
    "pytest",
    "cargo test",
    "cargo check",
    "cargo clippy",
];

const EXTRA_READ_ONLY_PREFIXES: [&str; 3] = ["npm test", "node -v", "rustc --version"];

pub fn evaluate_shell_policy(command: &str, mode: ShellPolicyMode) -> ShellGuardDecision {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return ShellGuardDecision::Allow;
    }
    if mode == ShellPolicyMode::Unrestricted {
        return ShellGuardDecision::Allow;
    }

    let normalized = collapse_whitespace(trimmed).to_ascii_lowercase();
    for (pattern, reason, risk) in DESTRUCTIVE_PATTERNS {
        if normalized.contains(pattern) {
            return ShellGuardDecision::RequireApproval {
                reason: reason.to_string(),
                risk_level: risk.to_string(),
            };
        }
    }
    if normalized.contains("| sh")
        || normalized.contains("| bash")
        || (normalized.contains("curl ") && normalized.contains('|'))
        || (normalized.contains("wget ") && normalized.contains('|'))
    {
        return ShellGuardDecision::RequireApproval {
            reason: "Piping remote/generated content directly into a shell".to_string(),
            risk_level: "high".to_string(),
        };
    }

    if mode == ShellPolicyMode::SafeReadOnly {
        if normalized.contains(" >") || normalized.contains(">>") {
            return ShellGuardDecision::RequireApproval {
                reason: "Output redirection writes files under Safe Read-Only mode".to_string(),
                risk_level: "medium".to_string(),
            };
        }
        let matches_prefix = READ_ONLY_PREFIXES
            .iter()
            .chain(EXTRA_READ_ONLY_PREFIXES.iter())
            .any(|prefix| {
                normalized == *prefix
                    || normalized
                        .strip_prefix(prefix)
                        .is_some_and(|rest| rest.starts_with(' '))
            });
        if !matches_prefix {
            return ShellGuardDecision::RequireApproval {
                reason: "Command is outside the Safe Read-Only allowlist".to_string(),
                risk_level: "medium".to_string(),
            };
        }
    }

    ShellGuardDecision::Allow
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn redact_secrets(input: &str) -> (String, usize) {
    let mut out = input.to_string();
    let mut count = 0usize;

    let prefixes = [
        "github_pat_",
        "ghp_",
        "gho_",
        "sk-",
        "AIza",
        "AKIA",
        "xoxb-",
        "xoxp-",
    ];
    for prefix in prefixes {
        let (next, c) = redact_prefixed_tokens(&out, prefix);
        out = next;
        count += c;
    }

    let (next, c) = redact_bearer_tokens(&out);
    out = next;
    count += c;

    let (next, c) = redact_env_assignments(&out);
    out = next;
    count += c;

    (out, count)
}

fn is_token_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/' | '+')
}

fn redact_prefixed_tokens(input: &str, prefix: &str) -> (String, usize) {
    let mut result = String::with_capacity(input.len());
    let mut cursor = 0usize;
    let mut count = 0usize;

    while let Some(rel) = input[cursor..].find(prefix) {
        let start = cursor + rel;
        let after_prefix = start + prefix.len();
        let tail_len = input[after_prefix..]
            .chars()
            .take_while(|&c| is_token_char(c))
            .map(char::len_utf8)
            .sum::<usize>();
        let already_redacted = input[start..].starts_with(&format!("[REDACTED:{prefix}]"));
        if tail_len >= 6 && !already_redacted {
            result.push_str(&input[cursor..start]);
            result.push_str(&format!("[REDACTED:{prefix}]"));
            cursor = after_prefix + tail_len;
            count += 1;
        } else {
            result.push_str(&input[cursor..after_prefix]);
            cursor = after_prefix;
        }
    }
    result.push_str(&input[cursor..]);
    (result, count)
}

fn redact_bearer_tokens(input: &str) -> (String, usize) {
    let lower = input.to_ascii_lowercase();
    let needle = "bearer ";
    let mut result = String::with_capacity(input.len());
    let mut cursor = 0usize;
    let mut count = 0usize;

    while let Some(rel) = lower[cursor..].find(needle) {
        let start = cursor + rel;
        let token_start = start + needle.len();
        let rest = &input[token_start..];
        if rest.starts_with("[REDACTED]") {
            result.push_str(&input[cursor..token_start]);
            cursor = token_start;
            continue;
        }
        let token_len = rest
            .chars()
            .take_while(|&c| is_token_char(c))
            .map(char::len_utf8)
            .sum::<usize>();
        if token_len >= 6 {
            result.push_str(&input[cursor..token_start]);
            result.push_str("[REDACTED]");
            cursor = token_start + token_len;
            count += 1;
        } else {
            result.push_str(&input[cursor..token_start]);
            cursor = token_start;
        }
    }
    result.push_str(&input[cursor..]);
    (result, count)
}

fn redact_env_assignments(input: &str) -> (String, usize) {
    let sensitive_keys = ["API_KEY", "SECRET", "TOKEN", "PASSWORD", "ACCESS_KEY"];
    let mut count = 0usize;
    let mut out_lines = Vec::new();

    for line in input.split('\n') {
        if let Some(eq_idx) = line.find('=') {
            let key_part = &line[..eq_idx];
            let val_part = &line[eq_idx + 1..];
            let key_upper = key_part.trim().to_ascii_uppercase();
            let trimmed_val = val_part.trim();
            let is_sensitive = sensitive_keys
                .iter()
                .any(|k| key_upper.ends_with(k) || key_upper.contains(k));
            if is_sensitive
                && !trimmed_val.is_empty()
                && !trimmed_val.starts_with("[REDACTED")
                && key_part
                    .trim()
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                out_lines.push(format!("{key_part}=[REDACTED]"));
                count += 1;
                continue;
            }
        }
        out_lines.push(line.to_string());
    }
    (out_lines.join("\n"), count)
}

pub fn truncate_for_ai(text: &str, max_bytes: usize) -> (String, bool) {
    if text.len() <= max_bytes {
        return (text.to_string(), false);
    }
    if max_bytes < 64 {
        let mut end = max_bytes.min(text.len());
        while !text.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        return (text[..end].to_string(), true);
    }

    let head_budget = (max_bytes * 65) / 100;
    let tail_budget = max_bytes.saturating_sub(head_budget);

    let mut head_end = head_budget.min(text.len());
    while head_end > 0 && !text.is_char_boundary(head_end) {
        head_end -= 1;
    }

    let mut tail_start = text.len().saturating_sub(tail_budget);
    while tail_start < text.len() && !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    if tail_start < head_end {
        tail_start = head_end;
    }

    let omitted = tail_start.saturating_sub(head_end);
    (
        format!(
            "{}\n... [truncated {omitted} bytes for AI context] ...\n{}",
            &text[..head_end],
            &text[tail_start..]
        ),
        true,
    )
}

pub fn summarize_block(
    _command: &str,
    status: &ShellBlockStatus,
    exit_code: Option<i32>,
    stdout: &str,
    stderr: &str,
    duration_ms: u64,
) -> String {
    let lines = stdout.lines().count();
    let sample = match status {
        ShellBlockStatus::Succeeded => stdout
            .lines()
            .chain(stderr.lines())
            .map(str::trim)
            .find(|l| !l.is_empty()),
        _ => stderr
            .lines()
            .chain(stdout.lines())
            .map(str::trim)
            .find(|l| !l.is_empty()),
    }
    .map(|l| {
        if l.chars().count() > 100 {
            format!("{}...", l.chars().take(100).collect::<String>())
        } else {
            l.to_string()
        }
    });

    let exit_str = exit_code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "none".to_string());
    match sample {
        Some(line) => format!(
            "{} (exit {exit_str}, {duration_ms} ms, {lines} lines): {line}",
            status.label().to_ascii_uppercase()
        ),
        None => format!(
            "{} (exit {exit_str}, {duration_ms} ms, {lines} lines)",
            status.label().to_ascii_uppercase()
        ),
    }
}

pub fn execute_shell_command(
    id: &str,
    command: &str,
    cwd: &Path,
    scope_label: &str,
    opts: &ShellRunOptions,
    cancel: &Arc<AtomicBool>,
    mut on_chunk: impl FnMut(&str, bool),
) -> ShellBlock {
    let started = Instant::now();
    let timestamp_ms = now_ms();

    #[cfg(unix)]
    let mut cmd = {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new("sh");
        c.args(["-c", command]).process_group(0);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = Command::new("cmd.exe");
        c.args(["/D", "/S", "/C"])
            .raw_arg(format!("\"{command}\""))
            .creation_flags(CREATE_NO_WINDOW);
        c
    };

    cmd.current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let duration_ms = started.elapsed().as_millis() as u64;
            let stderr = format!("Failed to spawn shell command: {err}");
            let status = ShellBlockStatus::Failed;
            return ShellBlock {
                id: id.to_string(),
                command: command.to_string(),
                cwd: cwd.to_string_lossy().into_owned(),
                scope_label: scope_label.to_string(),
                status,
                exit_code: Some(-1),
                duration_ms,
                stdout: String::new(),
                stderr: stderr.clone(),
                redacted_secrets: 0,
                truncated: false,
                ai_summary: summarize_block(command, &status, Some(-1), "", &stderr, duration_ms),
                timestamp_ms,
            };
        }
    };

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let (chunk_tx, chunk_rx) = std::sync::mpsc::channel::<(String, bool)>();
    let out_tx = chunk_tx.clone();
    let out_handle = thread::spawn(move || {
        let mut buf = String::new();
        if let Some(pipe) = stdout_pipe {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if !buf.is_empty() {
                    buf.push('\n');
                }
                buf.push_str(&line);
                let _ = out_tx.send((line, false));
            }
        }
        buf
    });

    let err_handle = thread::spawn(move || {
        let mut buf = String::new();
        if let Some(pipe) = stderr_pipe {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if !buf.is_empty() {
                    buf.push('\n');
                }
                buf.push_str(&line);
                let _ = chunk_tx.send((line, true));
            }
        }
        buf
    });

    let child_arc = Arc::new(Mutex::new(child));
    let done = Arc::new(AtomicBool::new(false));
    let timed_out = Arc::new(AtomicBool::new(false));

    let watcher_child = Arc::clone(&child_arc);
    let watcher_done = Arc::clone(&done);
    let watcher_cancel = Arc::clone(cancel);
    let watcher_timed_out = Arc::clone(&timed_out);
    let timeout = opts.timeout;
    let watcher = thread::spawn(move || {
        while !watcher_done.load(Ordering::Acquire) {
            if watcher_cancel.load(Ordering::Acquire) {
                let mut guard = watcher_child.lock().unwrap_or_else(|e| e.into_inner());
                kill_process_tree(&mut guard);
                break;
            }
            if started.elapsed() >= timeout {
                watcher_timed_out.store(true, Ordering::Release);
                let mut guard = watcher_child.lock().unwrap_or_else(|e| e.into_inner());
                kill_process_tree(&mut guard);
                break;
            }
            {
                let mut guard = watcher_child.lock().unwrap_or_else(|e| e.into_inner());
                if matches!(guard.try_wait(), Ok(Some(_))) {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
    });

    for (line, is_stderr) in chunk_rx {
        on_chunk(&line, is_stderr);
    }

    let exit_status = {
        let mut guard = child_arc.lock().unwrap_or_else(|e| e.into_inner());
        guard.wait()
    };
    done.store(true, Ordering::Release);
    let _ = watcher.join();

    let raw_stdout = out_handle.join().unwrap_or_default();
    let raw_stderr = err_handle.join().unwrap_or_default();
    let duration_ms = started.elapsed().as_millis() as u64;

    let (clean_stdout, c_out) = if opts.redact_secrets {
        redact_secrets(&raw_stdout)
    } else {
        (raw_stdout, 0)
    };
    let (clean_stderr, c_err) = if opts.redact_secrets {
        redact_secrets(&raw_stderr)
    } else {
        (raw_stderr, 0)
    };
    let (final_stdout, trunc_out) = truncate_for_ai(&clean_stdout, opts.max_output_bytes);
    let (final_stderr, trunc_err) =
        truncate_for_ai(&clean_stderr, opts.max_output_bytes / 2 + 1024);

    let (status, exit_code) = if cancel.load(Ordering::Acquire) {
        (ShellBlockStatus::Cancelled, None)
    } else if timed_out.load(Ordering::Acquire) {
        (ShellBlockStatus::TimedOut, None)
    } else {
        match exit_status {
            Ok(s) => {
                let code = s.code();
                if s.success() {
                    (ShellBlockStatus::Succeeded, code)
                } else {
                    (ShellBlockStatus::Failed, code)
                }
            }
            Err(_) => (ShellBlockStatus::Failed, Some(-1)),
        }
    };

    let ai_summary = summarize_block(
        command,
        &status,
        exit_code,
        &final_stdout,
        &final_stderr,
        duration_ms,
    );

    ShellBlock {
        id: id.to_string(),
        command: command.to_string(),
        cwd: cwd.to_string_lossy().into_owned(),
        scope_label: scope_label.to_string(),
        status,
        exit_code,
        duration_ms,
        stdout: final_stdout,
        stderr: final_stderr,
        redacted_secrets: c_out + c_err,
        truncated: trunc_out || trunc_err,
        ai_summary,
        timestamp_ms,
    }
}

fn kill_process_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        let pid = child.id();
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{pid}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let pid = child.id();
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn policy_blocks_destructive_commands_and_enforces_readonly() {
        assert!(matches!(
            evaluate_shell_policy(
                "git push --force origin main",
                ShellPolicyMode::WorkspaceScoped
            ),
            ShellGuardDecision::RequireApproval { .. }
        ));
        assert!(matches!(
            evaluate_shell_policy("rm -rf /", ShellPolicyMode::WorkspaceScoped),
            ShellGuardDecision::RequireApproval { .. }
        ));
        assert!(matches!(
            evaluate_shell_policy("git status", ShellPolicyMode::SafeReadOnly),
            ShellGuardDecision::Allow
        ));
        assert!(matches!(
            evaluate_shell_policy("touch file.txt", ShellPolicyMode::SafeReadOnly),
            ShellGuardDecision::RequireApproval { .. }
        ));
        assert!(matches!(
            evaluate_shell_policy("git push --force", ShellPolicyMode::Unrestricted),
            ShellGuardDecision::Allow
        ));
    }

    #[test]
    fn secret_redaction_masks_tokens_and_env_values() {
        let raw = "gh=ghp_1234567890abcdef\nAuthorization: Bearer eyJhbGciOiJIUzI1NiJ9\nOPENAI_API_KEY=sk-1234567890abcdef\n";
        let (clean, count) = redact_secrets(raw);
        assert!(count >= 3);
        assert!(!clean.contains("ghp_1234567890abcdef"));
        assert!(!clean.contains("eyJhbGciOiJIUzI1NiJ9"));
        assert!(!clean.contains("sk-1234567890abcdef"));
        assert!(clean.contains("[REDACTED"));
    }

    #[test]
    fn execute_shell_command_captures_output_redacts_and_builds_ai_context() {
        let tmp = tempdir().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut streamed = Vec::new();
        let block = execute_shell_command(
            "cmd-001",
            "echo hello-shell && echo TOKEN=ghp_secretvalue12345",
            tmp.path(),
            "test-worktree",
            &ShellRunOptions::default(),
            &cancel,
            |line, is_err| streamed.push((line.to_string(), is_err)),
        );
        assert_eq!(block.status, ShellBlockStatus::Succeeded);
        assert_eq!(block.exit_code, Some(0));
        assert!(block.stdout.contains("hello-shell"));
        assert!(!block.stdout.contains("ghp_secretvalue12345"));
        assert!(block.redacted_secrets >= 1);
        assert!(!streamed.is_empty());

        let md = block.to_ai_context_markdown();
        assert!(md.contains("### AI Shell Block cmd-001"));
        assert!(md.contains("hello-shell"));
    }

    #[test]
    fn execute_shell_command_respects_cancel_flag() {
        let tmp = tempdir().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = Arc::clone(&cancel);
        let t = thread::spawn(move || {
            thread::sleep(Duration::from_millis(120));
            cancel_bg.store(true, Ordering::Release);
        });
        let py = if cfg!(windows) { "python" } else { "python3" };
        let cmd = format!("{py} -c \"import time; time.sleep(20)\"");
        let block = execute_shell_command(
            "cmd-cancel",
            &cmd,
            tmp.path(),
            "test",
            &ShellRunOptions::default(),
            &cancel,
            |_, _| {},
        );
        let _ = t.join();
        assert_eq!(block.status, ShellBlockStatus::Cancelled);
    }

    #[test]
    fn truncate_for_ai_preserves_utf8_boundaries() {
        let text = "你好世界".repeat(40);
        let (short, truncated) = truncate_for_ai(&text, 100);
        assert!(truncated);
        assert!(short.contains("truncated"));
    }
}
