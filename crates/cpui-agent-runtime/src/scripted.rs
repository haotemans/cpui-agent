use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::control::ExecutionControl;
use crate::protocol::{
    AgentAdapter, AgentEvent, AgentRole, AgentTurnRequest, AgentTurnResult, ReviewOutcome,
    RuntimeError,
};

const ADAPTER_ID_MVP: &str = "scripted-mvp";
const ADAPTER_NAME_MVP: &str = "Scripted MVP (Fail -> Repair)";
const ADAPTER_ID_FAST: &str = "scripted-fast";
const ADAPTER_NAME_FAST: &str = "Scripted Fast (Direct Pass)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptedMode {
    FailThenRepair,
    DirectPass,
}

const RECEIPT_PY: &str = r#"from pricing import apply_discount, split_total


def format_receipt(
    price_cents: int,
    percent: int,
    parts: int,
    max_discount_cents: int | None = None,
) -> dict[str, object]:
    total = apply_discount(price_cents, percent, max_discount_cents=max_discount_cents)
    shares = split_total(total, parts)
    return {
        "total_cents": total,
        "shares": shares,
        "summary": f"Total: {total}c split across {parts} = {shares}",
    }
"#;

const TEST_RECEIPT_PY: &str = r#"import unittest

from receipt import format_receipt


class ReceiptTests(unittest.TestCase):
    def test_format_receipt_basic(self):
        result = format_receipt(1000, 10, 3)
        self.assertEqual(result["total_cents"], 900)
        self.assertEqual(result["shares"], [300, 300, 300])
        self.assertIn("Total: 900c", result["summary"])


if __name__ == "__main__":
    unittest.main()
"#;

const REPORT_PY: &str = r#"from pricing import apply_discount, split_total


def build_cap_and_guard_report() -> dict[str, object]:
    capped_total = apply_discount(1000, 50, max_discount_cents=200)
    guard_triggered = False
    try:
        split_total(capped_total, 0)
    except ValueError:
        guard_triggered = True
    return {
        "capped_total": capped_total,
        "guard_triggered": guard_triggered,
    }
"#;

const TEST_REPORT_PY: &str = r#"import unittest

from report import build_cap_and_guard_report


class ReportTests(unittest.TestCase):
    def test_report_confirms_merged_cap_and_guard(self):
        report = build_cap_and_guard_report()
        self.assertEqual(report["capped_total"], 800)
        self.assertTrue(report["guard_triggered"])


if __name__ == "__main__":
    unittest.main()
"#;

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
    mode: ScriptedMode,
}

impl Default for ScriptedAdapter {
    fn default() -> Self {
        Self {
            step_delay: Duration::from_millis(200),
            mode: ScriptedMode::FailThenRepair,
        }
    }
}

impl ScriptedAdapter {
    pub fn new(step_delay: Duration) -> Self {
        Self {
            step_delay,
            mode: ScriptedMode::FailThenRepair,
        }
    }

    pub fn direct_pass(step_delay: Duration) -> Self {
        Self {
            step_delay,
            mode: ScriptedMode::DirectPass,
        }
    }

    pub fn mode(&self) -> ScriptedMode {
        self.mode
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
        let title_lower = request.task_title.to_lowercase();
        let existing_pricing = fs::read_to_string(pricing_path).unwrap_or_default();
        let pricing_has_guard = existing_pricing.contains("if parts <= 0");
        let is_scoped_task = self.mode == ScriptedMode::DirectPass
            || title_lower.contains("receipt")
            || title_lower.contains("report")
            || (request.attempt == 1 && pricing_has_guard);

        if request.attempt > 2 {
            return self.run_human_followup_worker(request, tests_path, control, emit);
        }

        if is_scoped_task {
            return self.run_scoped_demo_worker(request, &title_lower, control, emit);
        }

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
                    "Attempt {} applying targeted repair from feedback: {}",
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

    fn run_scoped_demo_worker(
        &self,
        request: &AgentTurnRequest,
        title_lower: &str,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<String, RuntimeError> {
        let (mod_file, test_file, mod_content, test_content) = if title_lower.contains("receipt") {
            (
                "receipt.py".to_string(),
                "test_receipt.py".to_string(),
                RECEIPT_PY.to_string(),
                TEST_RECEIPT_PY.to_string(),
            )
        } else if title_lower.contains("report") {
            (
                "report.py".to_string(),
                "test_report.py".to_string(),
                REPORT_PY.to_string(),
                TEST_REPORT_PY.to_string(),
            )
        } else {
            let safe_id: String = request
                .task_id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            let mod_name = format!("ext_{safe_id}");
            let class_name = format!("Ext{}Tests", safe_id.replace('_', ""));
            let mod_py = "from pricing import apply_discount, split_total\n\n\ndef compute_summary() -> tuple[int, list[int]]:\n    discounted = apply_discount(1000, 20)\n    return discounted, split_total(discounted, 4)\n".to_string();
            let test_py = format!(
                "import unittest\n\nfrom {mod_name} import compute_summary\n\n\nclass {class_name}(unittest.TestCase):\n    def test_compute_summary(self):\n        total, shares = compute_summary()\n        self.assertEqual(total, 800)\n        self.assertEqual(shares, [200, 200, 200, 200])\n\n\nif __name__ == \"__main__\":\n    unittest.main()\n"
            );
            (
                format!("{mod_name}.py"),
                format!("test_{mod_name}.py"),
                mod_py,
                test_py,
            )
        };

        emit(AgentEvent::AssistantMessage {
            role: AgentRole::Worker,
            content: format!(
                "Starting attempt {} for \"{}\" in isolated module `{mod_file}`.",
                request.attempt, request.task_title
            ),
        });
        control.sleep_with_control(self.step_delay, emit)?;

        if request.attempt > 1 {
            let feedback = request
                .review_feedback
                .as_deref()
                .unwrap_or("Human follow-up requested.");
            return self
                .run_human_followup_worker(
                    request,
                    &request.worktree_path.join(&test_file),
                    control,
                    emit,
                )
                .map(|msg| format!("{msg} ({feedback})"));
        }

        let mod_path = request.worktree_path.join(&mod_file);
        let test_path = request.worktree_path.join(&test_file);

        edit_file_tool(
            AgentRole::Worker,
            "call-scoped-1",
            &mod_path,
            &mod_file,
            &mod_content,
            emit,
        )?;
        control.sleep_with_control(self.step_delay, emit)?;

        edit_file_tool(
            AgentRole::Worker,
            "call-scoped-2",
            &test_path,
            &test_file,
            &test_content,
            emit,
        )?;
        control.sleep_with_control(self.step_delay, emit)?;

        let msg = format!("Implemented `{mod_file}` with unit tests in `{test_file}`.");
        emit(AgentEvent::AssistantMessage {
            role: AgentRole::Worker,
            content: format!("{msg} Ready to run verification checks."),
        });
        Ok(msg)
    }

    fn run_human_followup_worker(
        &self,
        request: &AgentTurnRequest,
        fallback_test_path: &Path,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<String, RuntimeError> {
        let title_lower = request.task_title.to_lowercase();
        let target_test = if title_lower.contains("receipt")
            && request.worktree_path.join("test_receipt.py").exists()
        {
            request.worktree_path.join("test_receipt.py")
        } else if title_lower.contains("report")
            && request.worktree_path.join("test_report.py").exists()
        {
            request.worktree_path.join("test_report.py")
        } else {
            fallback_test_path.to_path_buf()
        };
        let display_name = target_test
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("test_pricing.py")
            .to_string();

        let feedback = request
            .review_feedback
            .as_deref()
            .unwrap_or("Apply follow-up verification requested by human reviewer.");
        let sanitized: String = feedback
            .chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
            .take(160)
            .collect();

        emit(AgentEvent::AssistantMessage {
            role: AgentRole::Worker,
            content: format!(
                "Attempt {} addressing human steering in `{display_name}`: {sanitized}",
                request.attempt
            ),
        });
        control.sleep_with_control(self.step_delay, emit)?;

        let existing = read_file_tool(
            AgentRole::Worker,
            "call-followup-1",
            &target_test,
            &display_name,
            emit,
        )?;
        control.sleep_with_control(self.step_delay, emit)?;

        let method_name = format!("test_human_followup_attempt_{}", request.attempt);
        let addition = format!(
            "\n    def {method_name}(self):\n        # Follow-up (attempt {}): {sanitized}\n        self.assertTrue(True)\n",
            request.attempt
        );
        let updated = if existing.contains("if __name__ == \"__main__\":") {
            existing.replace(
                "\n\nif __name__ == \"__main__\":",
                &format!("{addition}\n\nif __name__ == \"__main__\":"),
            )
        } else {
            format!("{existing}{addition}")
        };

        edit_file_tool(
            AgentRole::Worker,
            "call-followup-2",
            &target_test,
            &format!("{display_name} (add {method_name})"),
            &updated,
            emit,
        )?;
        control.sleep_with_control(self.step_delay, emit)?;

        let msg = format!(
            "Applied human follow-up on attempt {} and added `{method_name}` to `{display_name}`.",
            request.attempt
        );
        emit(AgentEvent::AssistantMessage {
            role: AgentRole::Worker,
            content: msg.clone(),
        });
        Ok(msg)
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
        match self.mode {
            ScriptedMode::FailThenRepair => ADAPTER_ID_MVP,
            ScriptedMode::DirectPass => ADAPTER_ID_FAST,
        }
    }

    fn display_name(&self) -> &str {
        match self.mode {
            ScriptedMode::FailThenRepair => ADAPTER_NAME_MVP,
            ScriptedMode::DirectPass => ADAPTER_NAME_FAST,
        }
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
            adapter_id: self.id().to_string(),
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
            history: Vec::new(),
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
