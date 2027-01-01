use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::control::ExecutionControl;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRole {
    Worker,
    Reviewer,
}

impl fmt::Display for AgentRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AgentRole::Worker => f.write_str("Worker"),
            AgentRole::Reviewer => f.write_str("Reviewer"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckEvidence {
    pub command: String,
    pub passed: bool,
    pub exit_code: i32,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum ReviewOutcome {
    Approved {
        summary: String,
    },
    ChangesRequested {
        summary: String,
        targeted_instructions: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    TurnStarted {
        role: AgentRole,
        attempt: u32,
        adapter_id: String,
    },
    AssistantMessage {
        role: AgentRole,
        content: String,
    },
    ToolExecutionStart {
        role: AgentRole,
        call_id: String,
        tool_name: String,
        arguments_summary: String,
    },
    ToolExecutionEnd {
        role: AgentRole,
        call_id: String,
        tool_name: String,
        success: bool,
        output_summary: String,
    },
    ReviewSubmitted {
        outcome: ReviewOutcome,
    },
    Paused,
    Resumed,
    TurnFinished {
        role: AgentRole,
        summary: String,
    },
    TurnFailed {
        role: AgentRole,
        error: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTurnRequest {
    pub task_id: String,
    pub task_title: String,
    pub prompt: String,
    #[serde(default)]
    pub history: Vec<(String, String)>,
    pub role: AgentRole,
    pub attempt: u32,
    pub worktree_path: PathBuf,
    pub changed_files: Vec<String>,
    pub unified_diff: String,
    pub last_check: Option<CheckEvidence>,
    pub review_feedback: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTurnResult {
    pub summary: String,
    pub review_outcome: Option<ReviewOutcome>,
}

#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("execution cancelled")]
    Cancelled,
    #[error("adapter I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("adapter execution failed: {0}")]
    Adapter(String),
}

pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> &str;
    fn display_name(&self) -> &str;
    fn run_turn(
        &self,
        request: &AgentTurnRequest,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<AgentTurnResult, RuntimeError>;
}
