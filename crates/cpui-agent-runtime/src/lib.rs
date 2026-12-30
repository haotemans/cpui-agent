pub mod control;
pub mod protocol;
pub mod scripted;

pub use control::ExecutionControl;
pub use protocol::{
    AgentAdapter, AgentEvent, AgentRole, AgentTurnRequest, AgentTurnResult, CheckEvidence,
    ReviewOutcome, RuntimeError,
};
pub use scripted::ScriptedAdapter;
