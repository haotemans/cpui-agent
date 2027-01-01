use std::fs;

use serde::{Deserialize, Serialize};

use crate::control::ExecutionControl;
use crate::prompt::{ModelCapabilityTier, NativeStance, PromptPolicy, compose_adaptive_brief};
use crate::protocol::{
    AgentAdapter, AgentEvent, AgentRole, AgentTurnRequest, AgentTurnResult, ReviewOutcome,
    RuntimeError,
};

pub const NATIVE_AGENT_ID: &str = "native-agent";

const SECRET_MARKERS: [&str; 6] = ["ghp_", "github_pat_", "sk-", "AIza", "AKIA", "Bearer "];

const PRICING_COMPLETE: &str = r#"def apply_discount(price_cents: int, percent: int, max_discount_cents: int | None = None) -> int:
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

const TEST_PRICING_COMPLETE: &str = r#"import unittest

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeAgentConfig {
    pub stance: NativeStance,
    pub capability_tier: ModelCapabilityTier,
    pub model_hint: String,
    pub custom_notes: String,
}

impl Default for NativeAgentConfig {
    fn default() -> Self {
        Self {
            stance: NativeStance::LeadAdvisor,
            capability_tier: ModelCapabilityTier::Frontier,
            model_hint: "astra".to_string(),
            custom_notes: String::new(),
        }
    }
}

impl NativeAgentConfig {
    pub fn to_prompt_policy(&self) -> PromptPolicy {
        PromptPolicy {
            capability_tier: self.capability_tier,
            model_hint: self.model_hint.clone(),
            stance: self.stance,
            custom_notes: self.custom_notes.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct NativeAgentAdapter {
    config: NativeAgentConfig,
    display_name: String,
}

impl NativeAgentAdapter {
    pub fn new(config: NativeAgentConfig) -> Self {
        let display_name = match config.stance {
            NativeStance::LeadAdvisor => "StackSail Native Agent (Lead Advisor)".to_string(),
            NativeStance::Deputy => "StackSail Native Agent (Deputy)".to_string(),
        };
        Self {
            config,
            display_name,
        }
    }

    pub fn config(&self) -> &NativeAgentConfig {
        &self.config
    }

    fn run_worker(
        &self,
        request: &AgentTurnRequest,
        brief_md: &str,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<AgentTurnResult, RuntimeError> {
        emit(AgentEvent::ToolExecutionStart {
            role: AgentRole::Worker,
            call_id: format!("native-inspect-{}", request.attempt),
            tool_name: "inspect_worktree".to_string(),
            arguments_summary: request.worktree_path.display().to_string(),
        });

        let entries: Vec<String> = fs::read_dir(&request.worktree_path)
            .map_err(RuntimeError::Io)?
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();

        emit(AgentEvent::ToolExecutionEnd {
            role: AgentRole::Worker,
            call_id: format!("native-inspect-{}", request.attempt),
            tool_name: "inspect_worktree".to_string(),
            success: true,
            output_summary: format!("{} entries in worktree", entries.len()),
        });

        let pricing_path = request.worktree_path.join("pricing.py");
        let tests_path = request.worktree_path.join("test_pricing.py");

        let summary = if pricing_path.exists() && tests_path.exists() {
            emit(AgentEvent::ToolExecutionStart {
                role: AgentRole::Worker,
                call_id: format!("native-edit-{}", request.attempt),
                tool_name: "apply_demo_changes".to_string(),
                arguments_summary: "pricing.py, test_pricing.py".to_string(),
            });
            fs::write(&pricing_path, PRICING_COMPLETE).map_err(RuntimeError::Io)?;
            fs::write(&tests_path, TEST_PRICING_COMPLETE).map_err(RuntimeError::Io)?;
            emit(AgentEvent::ToolExecutionEnd {
                role: AgentRole::Worker,
                call_id: format!("native-edit-{}", request.attempt),
                tool_name: "apply_demo_changes".to_string(),
                success: true,
                output_summary: "Updated discount cap, split_total guard, and unit tests."
                    .to_string(),
            });
            "Native Agent applied pricing.py and test_pricing.py updates directly.".to_string()
        } else {
            let brief_path = request.worktree_path.join(".cpui-native-brief.md");
            emit(AgentEvent::ToolExecutionStart {
                role: AgentRole::Worker,
                call_id: format!("native-brief-{}", request.attempt),
                tool_name: "write_native_brief".to_string(),
                arguments_summary: ".cpui-native-brief.md".to_string(),
            });
            fs::write(&brief_path, brief_md).map_err(RuntimeError::Io)?;
            emit(AgentEvent::ToolExecutionEnd {
                role: AgentRole::Worker,
                call_id: format!("native-brief-{}", request.attempt),
                tool_name: "write_native_brief".to_string(),
                success: true,
                output_summary: format!(
                    "Prepared 4-part adaptive brief ({} bytes).",
                    brief_md.len()
                ),
            });
            "Native Agent wrote structured adaptive brief to .cpui-native-brief.md.".to_string()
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

    fn run_reviewer(
        &self,
        request: &AgentTurnRequest,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<AgentTurnResult, RuntimeError> {
        emit(AgentEvent::ToolExecutionStart {
            role: AgentRole::Reviewer,
            call_id: format!("native-review-{}", request.attempt),
            tool_name: "analyze_diff_and_checks".to_string(),
            arguments_summary: format!("{} changed file(s)", request.changed_files.len()),
        });

        let secret_hit = detect_secret_in_added_diff(&request.unified_diff);
        let check_passed = request.last_check.as_ref().is_some_and(|c| c.passed);

        emit(AgentEvent::ToolExecutionEnd {
            role: AgentRole::Reviewer,
            call_id: format!("native-review-{}", request.attempt),
            tool_name: "analyze_diff_and_checks".to_string(),
            success: secret_hit.is_none() && check_passed,
            output_summary: format!(
                "checks={}, secret_hits={}",
                if check_passed { "pass" } else { "fail" },
                usize::from(secret_hit.is_some())
            ),
        });

        let outcome = if let Some(marker) = secret_hit {
            let summary =
                format!("Potential credential leak detected (`{marker}`) in added diff lines.");
            let targeted_instructions = match self.config.capability_tier {
                ModelCapabilityTier::Frontier => {
                    format!("Remove or redact `{marker}` from the diff and re-run checks.")
                }
                ModelCapabilityTier::Standard | ModelCapabilityTier::Guided => format!(
                    "1. Remove the literal secret matching `{marker}` from the modified files.\n2. Replace it with an environment variable or placeholder.\n3. Re-run the verification check and confirm the diff is clean."
                ),
            };
            ReviewOutcome::ChangesRequested {
                summary,
                targeted_instructions,
            }
        } else if !check_passed {
            let evidence = request
                .last_check
                .as_ref()
                .map(|c| {
                    let err = c.stderr.trim();
                    let out = c.stdout.trim();
                    let detail = if !err.is_empty() {
                        err
                    } else if !out.is_empty() {
                        out
                    } else {
                        "No stdout/stderr emitted."
                    };
                    format!(
                        "`{}` exited {}: {}",
                        c.command,
                        c.exit_code,
                        first_meaningful_lines(detail, 6)
                    )
                })
                .unwrap_or_else(|| "No verification check evidence available.".to_string());
            let summary = format!(
                "{} found failing checks on attempt {}.",
                self.config.stance.label(),
                request.attempt
            );
            let targeted_instructions = match self.config.capability_tier {
                ModelCapabilityTier::Frontier => evidence,
                ModelCapabilityTier::Standard => {
                    format!("Fix the root cause shown by verification:\n{evidence}")
                }
                ModelCapabilityTier::Guided => format!(
                    "1. Inspect the failing command output below:\n{evidence}\n2. Apply the minimal targeted fix in the isolated worktree.\n3. Re-run checks without disabling existing tests."
                ),
            };
            ReviewOutcome::ChangesRequested {
                summary,
                targeted_instructions,
            }
        } else {
            let files_summary = if request.changed_files.is_empty() {
                "no files modified".to_string()
            } else {
                request.changed_files.join(", ")
            };
            let check_ms = request
                .last_check
                .as_ref()
                .map(|c| c.duration_ms)
                .unwrap_or(0);
            let summary = format!(
                "{} approved [{} / {}]: checks passed in {} ms, no leaked secrets found, files: {}.",
                self.config.stance.label(),
                self.config.capability_tier.as_str(),
                self.config.model_hint,
                check_ms,
                files_summary
            );
            ReviewOutcome::Approved { summary }
        };

        let finish_summary = match &outcome {
            ReviewOutcome::Approved { summary } => summary.clone(),
            ReviewOutcome::ChangesRequested { summary, .. } => summary.clone(),
        };

        emit(AgentEvent::ReviewSubmitted {
            outcome: outcome.clone(),
        });
        emit(AgentEvent::TurnFinished {
            role: AgentRole::Reviewer,
            summary: finish_summary.clone(),
        });

        Ok(AgentTurnResult {
            summary: finish_summary,
            review_outcome: Some(outcome),
        })
    }
}

fn detect_secret_in_added_diff(unified_diff: &str) -> Option<&'static str> {
    for line in unified_diff.lines() {
        if !line.starts_with('+') || line.starts_with("+++") {
            continue;
        }
        for marker in SECRET_MARKERS {
            if line.contains(marker) {
                return Some(marker);
            }
        }
    }
    None
}

fn first_meaningful_lines(text: &str, max_lines: usize) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(max_lines)
        .collect::<Vec<_>>()
        .join(" | ")
}

impl AgentAdapter for NativeAgentAdapter {
    fn id(&self) -> &str {
        NATIVE_AGENT_ID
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
        emit(AgentEvent::TurnStarted {
            role: request.role,
            attempt: request.attempt,
            adapter_id: NATIVE_AGENT_ID.to_string(),
        });

        let policy = self.config.to_prompt_policy();
        let brief = compose_adaptive_brief(request, &policy);
        let brief_md = brief.render_markdown(self.config.capability_tier, &self.config.model_hint);

        emit(AgentEvent::AssistantMessage {
            role: request.role,
            content: format!(
                "[Native Agent • {} • {}/{}] Active with 4-part reality brief ({} bytes).",
                self.config.stance.label(),
                self.config.capability_tier.as_str(),
                self.config.model_hint,
                brief_md.len()
            ),
        });

        match request.role {
            AgentRole::Worker => self.run_worker(request, &brief_md, emit),
            AgentRole::Reviewer => self.run_reviewer(request, emit),
        }
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;
    use crate::protocol::CheckEvidence;

    fn sample_review_req(dir: &std::path::Path, passed: bool, diff: &str) -> AgentTurnRequest {
        AgentTurnRequest {
            task_id: "task-native".to_string(),
            task_title: "Native review test".to_string(),
            prompt: "Keep checks green without leaking secrets.".to_string(),
            role: AgentRole::Reviewer,
            attempt: 1,
            worktree_path: dir.to_path_buf(),
            changed_files: vec!["app.py".to_string()],
            unified_diff: diff.to_string(),
            last_check: Some(CheckEvidence {
                command: "pytest".to_string(),
                passed,
                exit_code: if passed { 0 } else { 1 },
                duration_ms: 25,
                stdout: String::new(),
                stderr: if passed {
                    "OK".to_string()
                } else {
                    "AssertionError: bad discount".to_string()
                },
            }),
            review_feedback: None,
        }
    }

    #[test]
    fn native_agent_approves_clean_pass_and_flags_secret_or_failure() {
        let tmp = tempdir().unwrap();
        let adapter = NativeAgentAdapter::new(NativeAgentConfig::default());
        let control = ExecutionControl::new();

        let ok = adapter
            .run_turn(
                &sample_review_req(tmp.path(), true, "+return price - discount"),
                &control,
                &mut |_| {},
            )
            .unwrap();
        assert!(matches!(
            ok.review_outcome,
            Some(ReviewOutcome::Approved { .. })
        ));

        let leaked = adapter
            .run_turn(
                &sample_review_req(tmp.path(), true, "+TOKEN = 'ghp_1234567890abcdef'"),
                &control,
                &mut |_| {},
            )
            .unwrap();
        assert!(matches!(
            leaked.review_outcome,
            Some(ReviewOutcome::ChangesRequested { summary, .. }) if summary.contains("ghp_")
        ));

        let frontier_fail = adapter
            .run_turn(
                &sample_review_req(tmp.path(), false, "+pass"),
                &control,
                &mut |_| {},
            )
            .unwrap();

        let guided = NativeAgentAdapter::new(NativeAgentConfig {
            stance: NativeStance::Deputy,
            capability_tier: ModelCapabilityTier::Guided,
            model_hint: "local-8b".to_string(),
            custom_notes: String::new(),
        });
        let guided_fail = guided
            .run_turn(
                &sample_review_req(tmp.path(), false, "+pass"),
                &control,
                &mut |_| {},
            )
            .unwrap();

        if let (
            Some(ReviewOutcome::ChangesRequested {
                targeted_instructions: f_msg,
                ..
            }),
            Some(ReviewOutcome::ChangesRequested {
                targeted_instructions: g_msg,
                ..
            }),
        ) = (frontier_fail.review_outcome, guided_fail.review_outcome)
        {
            assert!(f_msg.contains("AssertionError: bad discount"));
            assert!(g_msg.len() > f_msg.len());
        } else {
            panic!("expected ChangesRequested verdicts");
        }
    }

    #[test]
    fn native_agent_deputy_worker_writes_brief_on_general_repo() {
        let tmp = tempdir().unwrap();
        let adapter = NativeAgentAdapter::new(NativeAgentConfig {
            stance: NativeStance::Deputy,
            ..NativeAgentConfig::default()
        });
        let control = ExecutionControl::new();
        let req = AgentTurnRequest {
            task_id: "task-dep".to_string(),
            task_title: "General repo brief".to_string(),
            prompt: "Document worktree context".to_string(),
            role: AgentRole::Worker,
            attempt: 1,
            worktree_path: tmp.path().to_path_buf(),
            changed_files: Vec::new(),
            unified_diff: String::new(),
            last_check: None,
            review_feedback: None,
        };
        adapter.run_turn(&req, &control, &mut |_| {}).unwrap();
        let brief = fs::read_to_string(tmp.path().join(".cpui-native-brief.md")).unwrap();
        assert!(brief.contains("## Objective"));
        assert!(brief.contains("## Observed Reality"));
        assert!(!brief.to_lowercase().contains("you are "));
    }
}
