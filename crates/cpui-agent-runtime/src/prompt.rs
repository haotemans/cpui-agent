use serde::{Deserialize, Serialize};

use crate::protocol::{AgentRole, AgentTurnRequest};

const MAX_DIFF_CHARS: usize = 12_000;
const MAX_CHECK_STREAM_CHARS: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelCapabilityTier {
    /// High-capability models (e.g. Astra): minimal constraints, high-signal facts and goals.
    Frontier,
    /// Balanced general models: concise 4-part brief.
    #[default]
    Standard,
    /// Smaller or local models: explicit process steps and output markers.
    Guided,
}

impl ModelCapabilityTier {
    pub fn as_str(self) -> &'static str {
        match self {
            ModelCapabilityTier::Frontier => "frontier",
            ModelCapabilityTier::Standard => "standard",
            ModelCapabilityTier::Guided => "guided",
        }
    }

    pub fn from_persisted(raw: &str) -> Self {
        match raw {
            "frontier" => ModelCapabilityTier::Frontier,
            "guided" => ModelCapabilityTier::Guided,
            _ => ModelCapabilityTier::Standard,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ModelCapabilityTier::Frontier => "Frontier (Astra / Low-Constraint)",
            ModelCapabilityTier::Standard => "Standard (Balanced)",
            ModelCapabilityTier::Guided => "Guided (Structured)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeStance {
    /// Co-pilot/deputy that executes edits, distills evidence, and prepares context for other agents.
    Deputy,
    /// Chief advisor reviewing diffs/checks and guiding external agents with concise diagnostics.
    #[default]
    LeadAdvisor,
}

impl NativeStance {
    pub fn as_str(self) -> &'static str {
        match self {
            NativeStance::Deputy => "deputy",
            NativeStance::LeadAdvisor => "lead_advisor",
        }
    }

    pub fn from_persisted(raw: &str) -> Self {
        match raw {
            "deputy" => NativeStance::Deputy,
            _ => NativeStance::LeadAdvisor,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            NativeStance::Deputy => "Deputy (Co-Pilot)",
            NativeStance::LeadAdvisor => "Lead Advisor",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptPolicy {
    pub capability_tier: ModelCapabilityTier,
    pub model_hint: String,
    pub stance: NativeStance,
    pub custom_notes: String,
}

impl Default for PromptPolicy {
    fn default() -> Self {
        Self {
            capability_tier: ModelCapabilityTier::Standard,
            model_hint: "default".to_string(),
            stance: NativeStance::LeadAdvisor,
            custom_notes: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdaptiveBrief {
    pub objective: String,
    pub process: Option<String>,
    pub observed_reality: String,
    pub issue_handling: String,
}

impl AdaptiveBrief {
    pub fn render_markdown(&self, tier: ModelCapabilityTier, model_hint: &str) -> String {
        let hint = model_hint.trim();
        let header = if hint.is_empty() {
            format!("# Task Brief [{}]", tier.as_str())
        } else {
            format!("# Task Brief [{} / {}]", tier.as_str(), hint)
        };

        let mut sections = vec![header, format!("## Objective\n{}", self.objective.trim())];
        if let Some(process) = self
            .process
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            sections.push(format!("## Process\n{process}"));
        }
        sections.push(format!(
            "## Observed Reality\n{}",
            self.observed_reality.trim()
        ));
        sections.push(format!(
            "## Handling Issues\n{}",
            self.issue_handling.trim()
        ));
        sections.join("\n\n")
    }
}

pub fn compose_adaptive_brief(request: &AgentTurnRequest, policy: &PromptPolicy) -> AdaptiveBrief {
    let objective = match request.role {
        AgentRole::Worker => {
            let mut lines = vec![format!(
                "Task `{}`: {}\n{}",
                request.task_id,
                request.task_title,
                request.prompt.trim()
            )];
            if !policy.custom_notes.trim().is_empty() {
                lines.push(format!(
                    "Additional guidance: {}",
                    policy.custom_notes.trim()
                ));
            }
            lines.join("\n")
        }
        AgentRole::Reviewer => {
            let stance_goal = match policy.stance {
                NativeStance::LeadAdvisor => {
                    "Evaluate the actual diff and verification evidence, surface concrete risks, and decide whether the change is ready for human merge."
                }
                NativeStance::Deputy => {
                    "Cross-check the diff and verification evidence for the primary agent, verify no obvious regressions or leaks remain, and summarize readiness."
                }
            };
            let mut lines = vec![
                format!("Task `{}`: {}", request.task_id, request.task_title),
                stance_goal.to_string(),
                format!("Original goal: {}", request.prompt.trim()),
            ];
            if !policy.custom_notes.trim().is_empty() {
                lines.push(format!(
                    "Additional guidance: {}",
                    policy.custom_notes.trim()
                ));
            }
            lines.join("\n")
        }
    };

    let process = match (policy.capability_tier, request.role) {
        (ModelCapabilityTier::Frontier, AgentRole::Worker) => None,
        (ModelCapabilityTier::Frontier, AgentRole::Reviewer) => Some(format!(
            "Collaboration mode: {} — keep feedback high-signal; merge remains explicit human approval.",
            policy.stance.label()
        )),
        (ModelCapabilityTier::Standard, AgentRole::Worker) => Some(
            "Work inside this isolated Git worktree. After edits finish, automated checks and review run before explicit human merge."
                .to_string(),
        ),
        (ModelCapabilityTier::Standard, AgentRole::Reviewer) => Some(format!(
            "Collaboration mode: {}. Read check evidence and diff, then emit `APPROVE: <summary>` or `CHANGES_REQUESTED: <summary>` with targeted next steps.",
            policy.stance.label()
        )),
        (ModelCapabilityTier::Guided, AgentRole::Worker) => Some(
            "1. Inspect the relevant files in the current isolated worktree.\n2. Make the smallest complete change that satisfies the objective.\n3. Keep unrelated files untouched; automated checks and review run next.\n4. Finish with a concise factual summary of files changed and why."
                .to_string(),
        ),
        (ModelCapabilityTier::Guided, AgentRole::Reviewer) => Some(format!(
            "Collaboration mode: {}.\n1. Check whether verification passed (exit code 0).\n2. Review changed files and diff for bugs, missing edge cases, or leaked credentials.\n3. Output exactly one verdict line starting with `APPROVE: <summary>` or `CHANGES_REQUESTED: <summary>` followed by actionable repair instructions.",
            policy.stance.label()
        )),
    };

    let mut reality_parts = vec![
        format!("- Attempt: {}", request.attempt),
        format!("- Worktree: `{}`", request.worktree_path.display()),
    ];

    if let Some(feedback) = request
        .review_feedback
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        reality_parts.push(format!("- Prior feedback to address:\n{feedback}"));
    }

    if request.role == AgentRole::Reviewer {
        if request.changed_files.is_empty() {
            reality_parts.push("- Changed files: (none)".to_string());
        } else {
            reality_parts.push(format!(
                "- Changed files:\n{}",
                request
                    .changed_files
                    .iter()
                    .map(|f| format!("  - `{f}`"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
    }

    if let Some(check) = &request.last_check {
        reality_parts.push(format!(
            "- Verification check: `{}` -> {} (exit {}, {} ms)",
            check.command,
            if check.passed { "PASSED" } else { "FAILED" },
            check.exit_code,
            check.duration_ms
        ));
        if !check.stdout.trim().is_empty() {
            reality_parts.push(format!(
                "- Check stdout:\n{}",
                truncate_chars(check.stdout.trim(), MAX_CHECK_STREAM_CHARS)
            ));
        }
        if !check.stderr.trim().is_empty() {
            reality_parts.push(format!(
                "- Check stderr:\n{}",
                truncate_chars(check.stderr.trim(), MAX_CHECK_STREAM_CHARS)
            ));
        }
    }

    if request.role == AgentRole::Reviewer && !request.unified_diff.trim().is_empty() {
        reality_parts.push(format!(
            "- Unified diff:\n```diff\n{}\n```",
            truncate_chars(request.unified_diff.trim(), MAX_DIFF_CHARS)
        ));
    }

    let issue_handling = match (policy.capability_tier, request.role) {
        (ModelCapabilityTier::Frontier, _) => {
            "If evidence conflicts with the goal, a check fails for unrelated reasons, or credentials/blockers appear, state the exact observation plainly and stop for human input rather than guessing."
                .to_string()
        }
        (ModelCapabilityTier::Standard, AgentRole::Worker) => {
            "If a check fails or a requirement is ambiguous, focus on the root cause observed in the error output; report blockers plainly instead of masking failures or touching the base branch."
                .to_string()
        }
        (ModelCapabilityTier::Standard, AgentRole::Reviewer) => {
            "If checks fail, diff leaks credentials, or acceptance criteria remain unmet, return `CHANGES_REQUESTED:` with the exact failing evidence and next fix direction."
                .to_string()
        }
        (ModelCapabilityTier::Guided, AgentRole::Worker) => {
            "- Do not skip or disable failing tests to make checks pass.\n- If blocked by missing tools, permissions, or ambiguous specs, report the exact command/error and leave the worktree clean for human review.\n- Never commit to or mutate the base branch directly."
                .to_string()
        }
        (ModelCapabilityTier::Guided, AgentRole::Reviewer) => {
            "- If verification exit code != 0, always return `CHANGES_REQUESTED:` citing stderr/stdout.\n- If the diff contains obvious secrets/tokens (`ghp_`, `sk-`, `Bearer `), return `CHANGES_REQUESTED:` flagging the leak.\n- When uncertain, explain what is missing instead of approving blindly."
                .to_string()
        }
    };

    AdaptiveBrief {
        objective,
        process,
        observed_reality: reality_parts.join("\n"),
        issue_handling,
    }
}

pub fn render_preview_brief(policy: &PromptPolicy, sample_goal: &str) -> String {
    let goal = if sample_goal.trim().is_empty() {
        "Add discount cap and safe split_total validation with unit tests."
    } else {
        sample_goal.trim()
    };
    let sample_request = AgentTurnRequest {
        task_id: "task-preview".to_string(),
        task_title: "Sample adaptive task".to_string(),
        prompt: goal.to_string(),
        role: AgentRole::Reviewer,
        attempt: 1,
        worktree_path: std::path::PathBuf::from("<data_dir>/worktrees/task-preview"),
        changed_files: vec!["pricing.py".to_string(), "test_pricing.py".to_string()],
        unified_diff:
            "+if max_discount_cents is not None:\n+    discount = min(discount, max_discount_cents)"
                .to_string(),
        last_check: Some(crate::protocol::CheckEvidence {
            command: "python -m unittest".to_string(),
            passed: true,
            exit_code: 0,
            duration_ms: 48,
            stdout: String::new(),
            stderr: "Ran 4 tests in 0.002s — OK".to_string(),
        }),
        review_feedback: None,
    };
    compose_adaptive_brief(&sample_request, policy)
        .render_markdown(policy.capability_tier, &policy.model_hint)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let truncated: String = text.chars().take(max_chars).collect();
    format!("{truncated}\n... [truncated]")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::protocol::CheckEvidence;

    fn sample_req(role: AgentRole, passed: bool) -> AgentTurnRequest {
        AgentTurnRequest {
            task_id: "task-042".to_string(),
            task_title: "Fix discount cap".to_string(),
            prompt: "Ensure max_discount_cents is enforced.".to_string(),
            role,
            attempt: 2,
            worktree_path: PathBuf::from("/tmp/wt/task-042"),
            changed_files: vec!["pricing.py".to_string()],
            unified_diff: "+discount = min(discount, max_discount_cents)".to_string(),
            last_check: Some(CheckEvidence {
                command: "python -m unittest".to_string(),
                passed,
                exit_code: if passed { 0 } else { 1 },
                duration_ms: 35,
                stdout: String::new(),
                stderr: if passed {
                    "OK".to_string()
                } else {
                    "ZeroDivisionError".to_string()
                },
            }),
            review_feedback: Some("Check zero parts edge case".to_string()),
        }
    }

    #[test]
    fn adaptive_prompts_avoid_persona_roleplay_and_calibrate_by_tier() {
        let req = sample_req(AgentRole::Worker, false);

        let frontier = compose_adaptive_brief(
            &req,
            &PromptPolicy {
                capability_tier: ModelCapabilityTier::Frontier,
                model_hint: "astra".to_string(),
                stance: NativeStance::LeadAdvisor,
                custom_notes: String::new(),
            },
        )
        .render_markdown(ModelCapabilityTier::Frontier, "astra");

        let guided = compose_adaptive_brief(
            &req,
            &PromptPolicy {
                capability_tier: ModelCapabilityTier::Guided,
                model_hint: "local-8b".to_string(),
                stance: NativeStance::Deputy,
                custom_notes: String::new(),
            },
        )
        .render_markdown(ModelCapabilityTier::Guided, "local-8b");

        for text in [&frontier, &guided] {
            assert!(!text.to_lowercase().contains("you are "));
            assert!(text.contains("## Objective"));
            assert!(text.contains("## Observed Reality"));
            assert!(text.contains("## Handling Issues"));
            assert!(text.contains("ZeroDivisionError"));
        }

        // Frontier omits rigid worker process checklist and stays lighter than Guided.
        assert!(!frontier.contains("## Process"));
        assert!(guided.contains("## Process"));
        assert!(frontier.len() < guided.len());
    }
}
