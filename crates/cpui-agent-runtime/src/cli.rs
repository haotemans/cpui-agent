use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::control::ExecutionControl;
use crate::prompt::{ModelCapabilityTier, NativeStance, PromptPolicy, compose_adaptive_brief};
use crate::protocol::{
    AgentAdapter, AgentEvent, AgentRole, AgentTurnRequest, AgentTurnResult, CheckEvidence,
    ReviewOutcome, RuntimeError,
};

const MAX_RETAINED_STDOUT_BYTES: usize = 64 * 1024;
const MAX_STREAMED_LINES: usize = 200;

#[derive(Debug, Clone)]
pub struct CliAgentAdapter {
    id: String,
    display_name: String,
    program: String,
    args_template: Vec<String>,
    prompt_via_stdin: bool,
    capability_tier: ModelCapabilityTier,
    model_hint: String,
    stance: NativeStance,
    extra_env: Vec<(String, String)>,
}

impl CliAgentAdapter {
    pub fn new(
        id: impl Into<String>,
        display_name: impl Into<String>,
        program: impl Into<String>,
        args_template: Vec<String>,
        prompt_via_stdin: bool,
    ) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            program: program.into(),
            args_template,
            prompt_via_stdin,
            capability_tier: ModelCapabilityTier::Standard,
            model_hint: String::new(),
            stance: NativeStance::LeadAdvisor,
            extra_env: Vec::new(),
        }
    }

    pub fn with_capability(
        mut self,
        tier: ModelCapabilityTier,
        model_hint: impl Into<String>,
    ) -> Self {
        self.capability_tier = tier;
        self.model_hint = model_hint.into();
        self
    }

    pub fn with_stance(mut self, stance: NativeStance) -> Self {
        self.stance = stance;
        self
    }

    pub fn with_env(mut self, env: Vec<(String, String)>) -> Self {
        self.extra_env = env;
        self
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn args_template(&self) -> &[String] {
        &self.args_template
    }

    pub fn prompt_via_stdin(&self) -> bool {
        self.prompt_via_stdin
    }

    pub fn capability_tier(&self) -> ModelCapabilityTier {
        self.capability_tier
    }

    pub fn model_hint(&self) -> &str {
        &self.model_hint
    }
}

pub fn build_cli_prompt(request: &AgentTurnRequest, policy: &PromptPolicy) -> String {
    compose_adaptive_brief(request, policy)
        .render_markdown(policy.capability_tier, &policy.model_hint)
}

pub fn expand_args_template(
    args_template: &[String],
    request: &AgentTurnRequest,
    rendered_prompt: &str,
) -> Vec<String> {
    let role = match request.role {
        AgentRole::Worker => "worker",
        AgentRole::Reviewer => "reviewer",
    };
    let worktree = request.worktree_path.to_string_lossy();
    let attempt = request.attempt.to_string();

    args_template
        .iter()
        .map(|arg| {
            arg.replace("{prompt}", rendered_prompt)
                .replace("{worktree}", &worktree)
                .replace("{role}", role)
                .replace("{task_id}", &request.task_id)
                .replace("{task_title}", &request.task_title)
                .replace("{attempt}", &attempt)
        })
        .collect()
}

pub fn parse_review_outcome(stdout: &str, last_check: Option<&CheckEvidence>) -> ReviewOutcome {
    let lines: Vec<&str> = stdout.lines().collect();
    for (idx, raw) in lines.iter().enumerate() {
        let trimmed = raw.trim();
        let upper = trimmed.to_ascii_uppercase();
        if let Some(rest) = strip_prefix_ci(trimmed, &upper, "APPROVED:")
            .or_else(|| strip_prefix_ci(trimmed, &upper, "APPROVE:"))
        {
            let summary = if rest.is_empty() {
                "Approved by CLI reviewer.".to_string()
            } else {
                rest.to_string()
            };
            return ReviewOutcome::Approved { summary };
        }
        if let Some(rest) = strip_prefix_ci(trimmed, &upper, "CHANGES_REQUESTED:") {
            let summary = if rest.is_empty() {
                "Changes requested by CLI reviewer.".to_string()
            } else {
                rest.to_string()
            };
            let trailing = lines[idx + 1..].join("\n").trim().to_string();
            let targeted_instructions = if trailing.is_empty() {
                summary.clone()
            } else {
                format!("{summary}\n{trailing}")
            };
            return ReviewOutcome::ChangesRequested {
                summary,
                targeted_instructions,
            };
        }
    }

    let last_line = lines
        .iter()
        .rev()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("");

    if last_check.is_some_and(|c| c.passed) {
        let summary = if last_line.is_empty() {
            "Checks passed; approved by CLI reviewer fallback.".to_string()
        } else {
            truncate_chars(last_line, 240)
        };
        ReviewOutcome::Approved { summary }
    } else {
        let check_detail = last_check
            .map(|c| {
                let err = c.stderr.trim();
                let out = c.stdout.trim();
                if !err.is_empty() {
                    format!(
                        "Verification check failed (exit {}): {}",
                        c.exit_code,
                        truncate_chars(err, 600)
                    )
                } else if !out.is_empty() {
                    format!(
                        "Verification check failed (exit {}): {}",
                        c.exit_code,
                        truncate_chars(out, 600)
                    )
                } else {
                    format!("Verification check failed (exit {}).", c.exit_code)
                }
            })
            .unwrap_or_else(|| "Verification check did not pass.".to_string());
        let summary = if last_line.is_empty() {
            format!("Changes requested: {check_detail}")
        } else {
            truncate_chars(last_line, 240)
        };
        ReviewOutcome::ChangesRequested {
            summary,
            targeted_instructions: check_detail,
        }
    }
}

fn strip_prefix_ci<'a>(orig: &'a str, upper: &str, prefix: &str) -> Option<&'a str> {
    if upper.starts_with(prefix) {
        // prefix is ASCII so byte length matches
        Some(orig[prefix.len()..].trim())
    } else {
        None
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let truncated: String = text.chars().take(max_chars).collect();
    format!("{truncated}\n... [truncated]")
}

impl AgentAdapter for CliAgentAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.display_name
    }

    fn run_turn(
        &self,
        request: &AgentTurnRequest,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<AgentTurnResult, RuntimeError> {
        control.checkpoint(emit)?;

        let policy = PromptPolicy {
            capability_tier: self.capability_tier,
            model_hint: self.model_hint.clone(),
            stance: self.stance,
            custom_notes: String::new(),
        };
        let rendered_prompt = build_cli_prompt(request, &policy);
        let resolved_args = expand_args_template(&self.args_template, request, &rendered_prompt);
        let role_str = match request.role {
            AgentRole::Worker => "worker",
            AgentRole::Reviewer => "reviewer",
        };

        emit(AgentEvent::TurnStarted {
            role: request.role,
            attempt: request.attempt,
            adapter_id: self.id.clone(),
        });

        let mut cmd = Command::new(&self.program);
        cmd.args(&resolved_args)
            .current_dir(&request.worktree_path)
            .env("CPUI_TASK_ID", &request.task_id)
            .env("CPUI_TASK_ROLE", role_str)
            .env("CPUI_WORKTREE", &request.worktree_path)
            .env("CPUI_ATTEMPT", request.attempt.to_string())
            .stdin(if self.prompt_via_stdin {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        for (key, value) in &self.extra_env {
            cmd.env(key, value);
        }

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|err| {
            RuntimeError::Adapter(format!("failed to spawn `{}`: {err}", self.program))
        })?;

        if self.prompt_via_stdin
            && let Some(mut stdin) = child.stdin.take()
        {
            let _ = stdin.write_all(rendered_prompt.as_bytes());
            let _ = stdin.flush();
            drop(stdin);
        }

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| RuntimeError::Adapter("child stdout pipe unavailable".to_string()))?;
        let stderr = child.stderr.take();

        let stderr_handle = thread::spawn(move || {
            let mut buf = String::new();
            if let Some(mut pipe) = stderr {
                let _ = pipe.read_to_string(&mut buf);
            }
            buf
        });

        let child_arc = Arc::new(Mutex::new(child));
        let done = Arc::new(AtomicBool::new(false));
        let watcher_child = Arc::clone(&child_arc);
        let watcher_done = Arc::clone(&done);
        let watcher_control = control.clone();
        let watcher = thread::spawn(move || {
            while !watcher_done.load(Ordering::Acquire) {
                if watcher_control.is_cancelled() {
                    let mut guard = watcher_child.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = guard.kill();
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

        let mut retained_stdout = String::new();
        let mut streamed_lines = 0usize;
        let mut suppressed_note_emitted = false;
        let mut read_error: Option<String> = None;

        for line in BufReader::new(stdout).lines() {
            if control.is_cancelled() {
                break;
            }
            match line {
                Ok(raw) => {
                    if retained_stdout.len() < MAX_RETAINED_STDOUT_BYTES {
                        if !retained_stdout.is_empty() {
                            retained_stdout.push('\n');
                        }
                        retained_stdout.push_str(&raw);
                    }
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if streamed_lines < MAX_STREAMED_LINES {
                        streamed_lines += 1;
                        emit(AgentEvent::AssistantMessage {
                            role: request.role,
                            content: trimmed.to_string(),
                        });
                    } else if !suppressed_note_emitted {
                        suppressed_note_emitted = true;
                        emit(AgentEvent::AssistantMessage {
                            role: request.role,
                            content: "... [additional CLI output suppressed in timeline]"
                                .to_string(),
                        });
                    }
                }
                Err(err) => {
                    read_error = Some(err.to_string());
                    break;
                }
            }
        }

        if control.is_cancelled() {
            let mut guard = child_arc.lock().unwrap_or_else(|e| e.into_inner());
            let _ = guard.kill();
        }
        let status = {
            let mut guard = child_arc.lock().unwrap_or_else(|e| e.into_inner());
            guard.wait()
        };
        done.store(true, Ordering::Release);
        let _ = watcher.join();
        let stderr_text = stderr_handle.join().unwrap_or_default();

        if control.is_cancelled() {
            return Err(RuntimeError::Cancelled);
        }

        if let Some(err) = read_error {
            let error = format!("stdout read error: {err}");
            emit(AgentEvent::TurnFailed {
                role: request.role,
                error: error.clone(),
            });
            return Err(RuntimeError::Adapter(error));
        }

        let status = status.map_err(RuntimeError::Io)?;
        if !status.success() {
            let detail = stderr_text.trim();
            let error = format!(
                "adapter `{}` exited with status {}{}",
                self.id,
                status,
                if detail.is_empty() {
                    String::new()
                } else {
                    format!(": {}", truncate_chars(detail, 800))
                }
            );
            emit(AgentEvent::TurnFailed {
                role: request.role,
                error: error.clone(),
            });
            return Err(RuntimeError::Adapter(error));
        }

        let review_outcome = if request.role == AgentRole::Reviewer {
            let outcome = parse_review_outcome(&retained_stdout, request.last_check.as_ref());
            emit(AgentEvent::ReviewSubmitted {
                outcome: outcome.clone(),
            });
            Some(outcome)
        } else {
            None
        };

        let summary = retained_stdout
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(|l| truncate_chars(l, 240))
            .unwrap_or_else(|| format!("CLI adapter `{}` finished.", self.id));

        emit(AgentEvent::TurnFinished {
            role: request.role,
            summary: summary.clone(),
        });

        Ok(AgentTurnResult {
            summary,
            review_outcome,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    fn python_bin() -> &'static str {
        if cfg!(windows) { "python" } else { "python3" }
    }

    fn base_request(dir: &std::path::Path, role: AgentRole) -> AgentTurnRequest {
        AgentTurnRequest {
            task_id: "task-cli".to_string(),
            task_title: "CLI test".to_string(),
            prompt: "Write a marker file".to_string(),
            role,
            attempt: 1,
            worktree_path: dir.to_path_buf(),
            changed_files: vec!["marker.txt".to_string()],
            unified_diff: "+hello".to_string(),
            last_check: None,
            review_feedback: None,
        }
    }

    #[test]
    fn cli_adapter_runs_worker_with_prompt_arg_and_edits_worktree() {
        let tmp = tempdir().unwrap();
        let script = r#"
import pathlib, sys
prompt = sys.argv[1]
pathlib.Path("marker.txt").write_text(prompt, encoding="utf-8")
print("Worker updated marker.txt", flush=True)
"#;
        let adapter = CliAgentAdapter::new(
            "py-worker",
            "Python CLI Worker",
            python_bin(),
            vec!["-c".to_string(), script.to_string(), "{prompt}".to_string()],
            false,
        );
        let control = ExecutionControl::new();
        let mut events = Vec::new();
        let res = adapter
            .run_turn(
                &base_request(tmp.path(), AgentRole::Worker),
                &control,
                &mut |ev| events.push(ev),
            )
            .unwrap();

        let written = fs::read_to_string(tmp.path().join("marker.txt")).unwrap();
        assert!(written.contains("Write a marker file"));
        assert!(written.contains("task-cli"));
        assert!(written.contains("## Objective"));
        assert!(written.contains("## Observed Reality"));
        assert!(!written.to_lowercase().contains("you are "));
        assert_eq!(res.summary, "Worker updated marker.txt");
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AgentEvent::TurnStarted { .. }))
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AgentEvent::TurnFinished { .. }))
        );
    }

    #[test]
    fn cli_adapter_supports_stdin_prompt_and_reviewer_verdicts() {
        let tmp = tempdir().unwrap();
        let approve_script = r"
import sys
data = sys.stdin.read()
assert '## Objective' in data and '## Observed Reality' in data
assert 'you are ' not in data.lower()
print('APPROVE: Looks clean and verified')
";
        let approve_adapter = CliAgentAdapter::new(
            "py-rev-ok",
            "Python Reviewer OK",
            python_bin(),
            vec!["-c".to_string(), approve_script.to_string()],
            true,
        );
        let control = ExecutionControl::new();
        let res = approve_adapter
            .run_turn(
                &base_request(tmp.path(), AgentRole::Reviewer),
                &control,
                &mut |_| {},
            )
            .unwrap();
        assert!(matches!(
            res.review_outcome,
            Some(ReviewOutcome::Approved { summary }) if summary == "Looks clean and verified"
        ));

        let reject_script = r#"
print("CHANGES_REQUESTED: Missing edge case check")
print("Handle empty input safely.")
"#;
        let reject_adapter = CliAgentAdapter::new(
            "py-rev-fix",
            "Python Reviewer Fix",
            python_bin(),
            vec!["-c".to_string(), reject_script.to_string()],
            false,
        );
        let res2 = reject_adapter
            .run_turn(
                &base_request(tmp.path(), AgentRole::Reviewer),
                &control,
                &mut |_| {},
            )
            .unwrap();
        assert!(matches!(
            res2.review_outcome,
            Some(ReviewOutcome::ChangesRequested { summary, targeted_instructions })
                if summary == "Missing edge case check"
                    && targeted_instructions.contains("Handle empty input safely.")
        ));
    }

    #[test]
    fn cli_adapter_fallback_uses_check_evidence() {
        let pass = CheckEvidence {
            command: "test".to_string(),
            passed: true,
            exit_code: 0,
            duration_ms: 10,
            stdout: "ok".to_string(),
            stderr: String::new(),
        };
        assert!(matches!(
            parse_review_outcome("Everything looks good", Some(&pass)),
            ReviewOutcome::Approved { .. }
        ));

        let fail = CheckEvidence {
            command: "test".to_string(),
            passed: false,
            exit_code: 1,
            duration_ms: 12,
            stdout: String::new(),
            stderr: "AssertionError: boom".to_string(),
        };
        assert!(matches!(
            parse_review_outcome("Done inspecting", Some(&fail)),
            ReviewOutcome::ChangesRequested { targeted_instructions, .. }
                if targeted_instructions.contains("AssertionError: boom")
        ));
    }

    #[test]
    fn cli_adapter_cancel_kills_running_subprocess() {
        let tmp = tempdir().unwrap();
        let script = "import time; print('started', flush=True); time.sleep(30)";
        let adapter = CliAgentAdapter::new(
            "py-cli-sleep",
            "Python CLI Sleeper",
            python_bin(),
            vec!["-c".to_string(), script.to_string()],
            false,
        );
        let control = ExecutionControl::new();
        let control_bg = control.clone();
        let canceller = thread::spawn(move || {
            thread::sleep(Duration::from_millis(120));
            control_bg.cancel();
        });

        let err = adapter
            .run_turn(
                &base_request(tmp.path(), AgentRole::Worker),
                &control,
                &mut |_| {},
            )
            .unwrap_err();
        let _ = canceller.join();
        assert!(matches!(err, RuntimeError::Cancelled));
    }
}
