use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::control::ExecutionControl;
use crate::protocol::{
    AgentAdapter, AgentEvent, AgentRole, AgentTurnRequest, AgentTurnResult, ReviewOutcome,
    RuntimeError,
};

const ADAPTER_ID: &str = "scripted-mvp";
const ADAPTER_NAME: &str = "Scripted MVP Adapter";

const PRICING_ATTEMPT_1: &str = r#"def apply_discount(price_cents: int, percent: int, max_discount_cents: int | None = None) -> int:
    if price_cents < 0:
        raise ValueError("price_cents must be non-negative")
    if not 0 <= percent <= 100:
        raise ValueError("percent must be between 0 and 100")
    discount = (price_cents * percent) // 100
    if max_discount_cents is not None:
        if max_discount_cents < 0:
            raise ValueError("max_discount_cents must be non-negative")
        discount = min(discount, max_discount_cents)
    return price_cents - discount


def split_total(total_cents: int, parts: int) -> list[int]:
    base, remainder = divmod(total_cents, parts)
    return [base + (1 if i < remainder else 0) for i in range(parts)]
"#;

const PRICING_ATTEMPT_2: &str = r#"def apply_discount(price_cents: int, percent: int, max_discount_cents: int | None = None) -> int:
    if price_cents < 0:
        raise ValueError("price_cents must be non-negative")
    if not 0 <= percent <= 100:
        raise ValueError("percent must be between 0 and 100")
    discount = (price_cents * percent) // 100
    if max_discount_cents is not None:
        if max_discount_cents < 0:
            raise ValueError("max_discount_cents must be non-negative")
        discount = min(discount, max_discount_cents)
    return price_cents - discount


def split_total(total_cents: int, parts: int) -> list[int]:
    if parts <= 0:
        raise ValueError("parts must be positive")
    base, remainder = divmod(total_cents, parts)
    return [base + (1 if i < remainder else 0) for i in range(parts)]
"#;

const TEST_PRICING_UPDATED: &str = r#"import unittest

from pricing import apply_discount, split_total


class PricingTests(unittest.TestCase):
    def test_apply_discount_basic(self):
        self.assertEqual(apply_discount(1000, 15), 850)
        self.assertEqual(apply_discount(1000, 0), 1000)

    def test_apply_discount_respects_cap(self):
        self.assertEqual(apply_discount(1000, 50, max_discount_cents=200), 800)
        self.assertEqual(apply_discount(1000, 10, max_discount_cents=200), 900)

    def test_split_total_even_and_remainder(self):
        self.assertEqual(split_total(100, 4), [25, 25, 25, 25])
        self.assertEqual(split_total(100, 3), [34, 33, 33])

    def test_split_total_rejects_non_positive_parts(self):
        with self.assertRaises(ValueError):
            split_total(100, 0)
        with self.assertRaises(ValueError):
            split_total(100, -2)


if __name__ == "__main__":
    unittest.main()
"#;

#[derive(Debug, Clone)]
pub struct ScriptedAdapter {
    step_delay: Duration,
}

impl Default for ScriptedAdapter {
    fn default() -> Self {
        Self {
            step_delay: Duration::from_millis(200),
        }
    }
}

impl ScriptedAdapter {
    pub fn new(step_delay: Duration) -> Self {
        Self { step_delay }
    }

    fn run_worker(
        &self,
        request: &AgentTurnRequest,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<AgentTurnResult, RuntimeError> {
        let pricing_path = request.worktree_path.join("pricing.py");
        let tests_path = request.worktree_path.join("test_pricing.py");
        let is_demo_repo = pricing_path.exists() && tests_path.exists();

        let summary = if is_demo_repo {
            self.run_demo_worker(request, &pricing_path, &tests_path, control, emit)?
        } else {
            self.run_notes_worker(request, control, emit)?
        };

        emit(AgentEvent::TurnFinished {
            role: AgentRole::Worker,
            summary: summary.clone(),
        });

        Ok(AgentTurnResult {
            summary,
            review_outcome: None,
        })
    }

    fn run_demo_worker(
        &self,
        request: &AgentTurnRequest,
        pricing_path: &Path,
        tests_path: &Path,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<String, RuntimeError> {
        if request.attempt == 1 {
            emit(AgentEvent::AssistantMessage {
                role: AgentRole::Worker,
                content: format!(
                    "Starting attempt {} for \"{}\". Inspecting pricing.py and test_pricing.py.",
                    request.attempt, request.task_title
                ),
            });
            control.sleep_with_control(self.step_delay, emit)?;

            let pricing_content = read_file_tool(
                AgentRole::Worker,
                "call-1",
                pricing_path,
                "pricing.py",
                emit,
            )?;
            control.sleep_with_control(self.step_delay, emit)?;

            let tests_content = read_file_tool(
                AgentRole::Worker,
                "call-2",
                tests_path,
                "test_pricing.py",
                emit,
            )?;
            control.sleep_with_control(self.step_delay, emit)?;

            let _ = (pricing_content.len(), tests_content.len());

            edit_file_tool(
                AgentRole::Worker,
                "call-3",
                pricing_path,
                "pricing.py (apply_discount max_discount_cents cap)",
                PRICING_ATTEMPT_1,
                emit,
            )?;
            control.sleep_with_control(self.step_delay, emit)?;

            edit_file_tool(
                AgentRole::Worker,
                "call-4",
                tests_path,
                "test_pricing.py (add cap and non-positive parts tests)",
                TEST_PRICING_UPDATED,
                emit,
            )?;
            control.sleep_with_control(self.step_delay, emit)?;

            let msg = "Implemented max_discount_cents cap in pricing.py and added unit tests for discount cap and split_total validation.".to_string();
            emit(AgentEvent::AssistantMessage {
                role: AgentRole::Worker,
                content: format!("{msg} Ready to run verification checks."),
            });
            Ok(msg)
        } else {
            let feedback = request
                .review_feedback
                .as_deref()
                .unwrap_or("Fix the failing check reported by the reviewer.");
            emit(AgentEvent::AssistantMessage {
                role: AgentRole::Worker,
                content: format!(
                    "Attempt {} applying targeted repair from reviewer feedback: {}",
                    request.attempt, feedback
                ),
            });
            control.sleep_with_control(self.step_delay, emit)?;

            let _ = read_file_tool(
                AgentRole::Worker,
                "call-repair-1",
                pricing_path,
                "pricing.py",
                emit,
            )?;
            control.sleep_with_control(self.step_delay, emit)?;

            edit_file_tool(
                AgentRole::Worker,
                "call-repair-2",
                pricing_path,
                "pricing.py (add parts <= 0 ValueError guard in split_total)",
                PRICING_ATTEMPT_2,
                emit,
            )?;
            control.sleep_with_control(self.step_delay, emit)?;

            let msg = "Repaired split_total in pricing.py to raise ValueError when parts <= 0."
                .to_string();
            emit(AgentEvent::AssistantMessage {
                role: AgentRole::Worker,
                content: format!("{msg} Re-running checks."),
            });
            Ok(msg)
        }
    }

    fn run_notes_worker(
        &self,
        request: &AgentTurnRequest,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<String, RuntimeError> {
        let notes_path = request.worktree_path.join(".cpui-agent-task-notes.md");
        emit(AgentEvent::AssistantMessage {
            role: AgentRole::Worker,
            content: format!(
                "Non-demo repository detected. Updating .cpui-agent-task-notes.md for attempt {} without altering source files.",
                request.attempt
            ),
        });
        control.sleep_with_control(self.step_delay, emit)?;

        let content = if request.attempt == 1 {
            format!(
                "# {}\n\nTask ID: `{}`\n\nPrompt: {}\n\n## Status\n\nAttempt 1 drafted by Scripted MVP Adapter.\n",
                request.task_title, request.task_id, request.prompt
            )
        } else {
            let feedback = request
                .review_feedback
                .as_deref()
                .unwrap_or("No additional notes.");
            format!(
                "# {}\n\nTask ID: `{}`\n\nPrompt: {}\n\n## Status\n\nAttempt {} repair applied by Scripted MVP Adapter.\n\nReviewer feedback addressed: {}\n",
                request.task_title, request.task_id, request.prompt, request.attempt, feedback
            )
        };

        edit_file_tool(
            AgentRole::Worker,
            "call-notes-1",
            &notes_path,
            ".cpui-agent-task-notes.md",
            &content,
            emit,
        )?;
        control.sleep_with_control(self.step_delay, emit)?;

        Ok(format!(
            "Updated .cpui-agent-task-notes.md on attempt {}.",
            request.attempt
        ))
    }

    fn run_reviewer(
        &self,
        request: &AgentTurnRequest,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<AgentTurnResult, RuntimeError> {
        emit(AgentEvent::AssistantMessage {
            role: AgentRole::Reviewer,
            content: format!(
                "Reviewing attempt {} diff ({} changed file(s)) and check evidence.",
                request.attempt,
                request.changed_files.len()
            ),
        });
        control.sleep_with_control(self.step_delay, emit)?;

        emit(AgentEvent::ToolExecutionStart {
            role: AgentRole::Reviewer,
            call_id: "rev-1".to_string(),
            tool_name: "inspect_diff".to_string(),
            arguments_summary: format!("{} file(s)", request.changed_files.len()),
        });
        let diff_lines = request.unified_diff.lines().count();
        emit(AgentEvent::ToolExecutionEnd {
            role: AgentRole::Reviewer,
            call_id: "rev-1".to_string(),
            tool_name: "inspect_diff".to_string(),
            success: true,
            output_summary: format!("Inspected {diff_lines} diff line(s)"),
        });
        control.sleep_with_control(self.step_delay, emit)?;

        emit(AgentEvent::ToolExecutionStart {
            role: AgentRole::Reviewer,
            call_id: "rev-2".to_string(),
            tool_name: "inspect_check_evidence".to_string(),
            arguments_summary: request
                .last_check
                .as_ref()
                .map(|c| c.command.clone())
                .unwrap_or_else(|| "none".to_string()),
        });
        let evidence_status = match &request.last_check {
            Some(check) if check.passed => format!("PASSED (exit {})", check.exit_code),
            Some(check) => format!("FAILED (exit {})", check.exit_code),
            None => "MISSING".to_string(),
        };
        emit(AgentEvent::ToolExecutionEnd {
            role: AgentRole::Reviewer,
            call_id: "rev-2".to_string(),
            tool_name: "inspect_check_evidence".to_string(),
            success: request.last_check.as_ref().is_some_and(|c| c.passed),
            output_summary: evidence_status,
        });
        control.sleep_with_control(self.step_delay, emit)?;

        let outcome = if request.unified_diff.trim().is_empty() {
            ReviewOutcome::ChangesRequested {
                summary: "No code changes detected in worktree diff.".to_string(),
                targeted_instructions: "Implement the requested task changes inside the isolated worktree before submitting for review.".to_string(),
            }
        } else {
            match &request.last_check {
                None => ReviewOutcome::ChangesRequested {
                    summary: "Verification check evidence is required before approval.".to_string(),
                    targeted_instructions:
                        "Run the configured check command and attach stdout/stderr evidence."
                            .to_string(),
                },
                Some(check) if !check.passed => {
                    let failure_line = extract_failure_line(&check.stderr, &check.stdout);
                    let targeted_instructions = if failure_line.contains("ZeroDivisionError")
                        || check.stderr.contains("split_total")
                    {
                        format!(
                            "Check failed ({failure_line}). Guard split_total in pricing.py to raise ValueError(\"parts must be positive\") when parts <= 0."
                        )
                    } else {
                        format!(
                            "Check command `{}` exited with {}: {}. Apply a targeted repair and re-run checks.",
                            check.command, check.exit_code, failure_line
                        )
                    };
                    ReviewOutcome::ChangesRequested {
                        summary: format!(
                            "Verification failed (exit {}): {failure_line}",
                            check.exit_code
                        ),
                        targeted_instructions,
                    }
                }
                Some(check) => {
                    let summary_line = extract_pass_summary(&check.stderr, &check.stdout);
                    ReviewOutcome::Approved {
                        summary: format!(
                            "Approved {} changed file(s) with passing checks ({}, {} ms).",
                            request.changed_files.len(),
                            summary_line,
                            check.duration_ms
                        ),
                    }
                }
            }
        };

        let summary = match &outcome {
            ReviewOutcome::Approved { summary } => summary.clone(),
            ReviewOutcome::ChangesRequested { summary, .. } => summary.clone(),
        };

        emit(AgentEvent::AssistantMessage {
            role: AgentRole::Reviewer,
            content: summary.clone(),
        });
        emit(AgentEvent::ReviewSubmitted {
            outcome: outcome.clone(),
        });
        emit(AgentEvent::TurnFinished {
            role: AgentRole::Reviewer,
            summary: summary.clone(),
        });

        Ok(AgentTurnResult {
            summary,
            review_outcome: Some(outcome),
        })
    }
}

impl AgentAdapter for ScriptedAdapter {
    fn id(&self) -> &str {
        ADAPTER_ID
    }

    fn display_name(&self) -> &str {
        ADAPTER_NAME
    }

    fn run_turn(
        &self,
        request: &AgentTurnRequest,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<AgentTurnResult, RuntimeError> {
        control.checkpoint(emit)?;
        emit(AgentEvent::TurnStarted {
            role: request.role,
            attempt: request.attempt,
            adapter_id: ADAPTER_ID.to_string(),
        });

        match request.role {
            AgentRole::Worker => self.run_worker(request, control, emit),
            AgentRole::Reviewer => self.run_reviewer(request, control, emit),
        }
    }
}

fn read_file_tool(
    role: AgentRole,
    call_id: &str,
    path: &Path,
    display: &str,
    emit: &mut dyn FnMut(AgentEvent),
) -> Result<String, RuntimeError> {
    emit(AgentEvent::ToolExecutionStart {
        role,
        call_id: call_id.to_string(),
        tool_name: "read_file".to_string(),
        arguments_summary: display.to_string(),
    });
    let content = fs::read_to_string(path).map_err(|err| {
        emit(AgentEvent::ToolExecutionEnd {
            role,
            call_id: call_id.to_string(),
            tool_name: "read_file".to_string(),
            success: false,
            output_summary: err.to_string(),
        });
        RuntimeError::Io(err)
    })?;
    emit(AgentEvent::ToolExecutionEnd {
        role,
        call_id: call_id.to_string(),
        tool_name: "read_file".to_string(),
        success: true,
        output_summary: format!("Read {} byte(s)", content.len()),
    });
    Ok(content)
}

fn edit_file_tool(
    role: AgentRole,
    call_id: &str,
    path: &Path,
    display: &str,
    content: &str,
    emit: &mut dyn FnMut(AgentEvent),
) -> Result<(), RuntimeError> {
    emit(AgentEvent::ToolExecutionStart {
        role,
        call_id: call_id.to_string(),
        tool_name: "edit_file".to_string(),
        arguments_summary: display.to_string(),
    });
    fs::write(path, content).map_err(|err| {
        emit(AgentEvent::ToolExecutionEnd {
            role,
            call_id: call_id.to_string(),
            tool_name: "edit_file".to_string(),
            success: false,
            output_summary: err.to_string(),
        });
        RuntimeError::Io(err)
    })?;
    emit(AgentEvent::ToolExecutionEnd {
        role,
        call_id: call_id.to_string(),
        tool_name: "edit_file".to_string(),
        success: true,
        output_summary: format!("Wrote {} byte(s)", content.len()),
    });
    Ok(())
}

fn extract_failure_line(stderr: &str, stdout: &str) -> String {
    let combined = format!("{stderr}\n{stdout}");
    for needle in [
        "ZeroDivisionError",
        "AssertionError",
        "ValueError",
        "ERROR:",
        "FAIL:",
        "Error",
        "FAILED",
    ] {
        if let Some(line) = combined.lines().find(|line| line.contains(needle)) {
            return line.trim().to_string();
        }
    }
    combined
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("Check command failed without output")
        .to_string()
}

fn extract_pass_summary(stderr: &str, stdout: &str) -> String {
    let combined = format!("{stderr}\n{stdout}");
    if let Some(line) = combined.lines().find(|line| line.starts_with("Ran ")) {
        return line.trim().to_string();
    }
    if combined.lines().any(|line| line.trim() == "OK") {
        return "OK".to_string();
    }
    "exit 0".to_string()
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use tempfile::tempdir;

    use super::*;
    use crate::protocol::CheckEvidence;

    fn write_demo_baseline(dir: &Path) {
        let pricing = r#"def apply_discount(price_cents: int, percent: int, max_discount_cents: int | None = None) -> int:
    if price_cents < 0:
        raise ValueError("price_cents must be non-negative")
    if not 0 <= percent <= 100:
        raise ValueError("percent must be between 0 and 100")
    discount = (price_cents * percent) // 100
    return price_cents - discount


def split_total(total_cents: int, parts: int) -> list[int]:
    base, remainder = divmod(total_cents, parts)
    return [base + (1 if i < remainder else 0) for i in range(parts)]
"#;
        let tests = r#"import unittest
from pricing import apply_discount, split_total


class PricingTests(unittest.TestCase):
    def test_apply_discount_basic(self):
        self.assertEqual(apply_discount(1000, 15), 850)

    def test_split_total_even_and_remainder(self):
        self.assertEqual(split_total(100, 4), [25, 25, 25, 25])
        self.assertEqual(split_total(100, 3), [34, 33, 33])
"#;
        fs::write(dir.join("pricing.py"), pricing).unwrap();
        fs::write(dir.join("test_pricing.py"), tests).unwrap();
    }

    fn run_python_tests(dir: &Path) -> CheckEvidence {
        let python_bin = if cfg!(windows) { "python" } else { "python3" };
        let output = Command::new(python_bin)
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
            .current_dir(dir)
            .output()
            .expect("run python unittest");
        CheckEvidence {
            command: format!("{python_bin} -m unittest discover -s . -p \"test_*.py\" -v"),
            passed: output.status.success(),
            exit_code: output.status.code().unwrap_or(-1),
            duration_ms: 10,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    #[test]
    fn scripted_fail_review_repair_pass_approve_cycle() {
        let tmp = tempdir().unwrap();
        write_demo_baseline(tmp.path());

        let adapter = ScriptedAdapter::new(Duration::ZERO);
        let control = ExecutionControl::new();
        let mut events = Vec::new();

        // Attempt 1: worker edits pricing.py (missing guard) + tests.
        let worker1_req = AgentTurnRequest {
            task_id: "task-001".to_string(),
            task_title: "Add discount cap and safe split_total".to_string(),
            prompt: "Cap discount and validate parts > 0".to_string(),
            role: AgentRole::Worker,
            attempt: 1,
            worktree_path: tmp.path().to_path_buf(),
            changed_files: vec![],
            unified_diff: String::new(),
            last_check: None,
            review_feedback: None,
        };
        adapter
            .run_turn(&worker1_req, &control, &mut |ev| events.push(ev))
            .unwrap();

        let check1 = run_python_tests(tmp.path());
        assert!(!check1.passed);
        assert!(check1.stderr.contains("ZeroDivisionError"));

        // Reviewer rejects due to failed check.
        let reviewer1_req = AgentTurnRequest {
            role: AgentRole::Reviewer,
            changed_files: vec!["pricing.py".to_string(), "test_pricing.py".to_string()],
            unified_diff: "diff --git a/pricing.py b/pricing.py\n+cap".to_string(),
            last_check: Some(check1),
            ..worker1_req.clone()
        };
        let rev1_res = adapter
            .run_turn(&reviewer1_req, &control, &mut |ev| events.push(ev))
            .unwrap();
        let instructions = match rev1_res.review_outcome {
            Some(ReviewOutcome::ChangesRequested {
                targeted_instructions,
                ..
            }) => {
                assert!(targeted_instructions.contains("split_total"));
                targeted_instructions
            }
            other => panic!("expected ChangesRequested, got {other:?}"),
        };

        // Attempt 2: worker applies targeted repair.
        let worker2_req = AgentTurnRequest {
            attempt: 2,
            review_feedback: Some(instructions),
            ..worker1_req
        };
        adapter
            .run_turn(&worker2_req, &control, &mut |ev| events.push(ev))
            .unwrap();

        let check2 = run_python_tests(tmp.path());
        assert!(check2.passed, "stderr: {}", check2.stderr);

        // Reviewer approves.
        let reviewer2_req = AgentTurnRequest {
            role: AgentRole::Reviewer,
            attempt: 2,
            changed_files: vec!["pricing.py".to_string(), "test_pricing.py".to_string()],
            unified_diff: "diff --git a/pricing.py b/pricing.py\n+if parts <= 0".to_string(),
            last_check: Some(check2),
            ..worker2_req
        };
        let rev2_res = adapter
            .run_turn(&reviewer2_req, &control, &mut |ev| events.push(ev))
            .unwrap();
        assert!(matches!(
            rev2_res.review_outcome,
            Some(ReviewOutcome::Approved { .. })
        ));
    }
}
