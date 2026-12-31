pub mod control;
pub mod process;
pub mod protocol;
pub mod registry;
pub mod scripted;

pub use control::ExecutionControl;
pub use process::ProcessJsonlAdapter;
pub use protocol::{
    AgentAdapter, AgentEvent, AgentRole, AgentTurnRequest, AgentTurnResult, CheckEvidence,
    ReviewOutcome, RuntimeError,
};
pub use registry::{AdapterInfo, AdapterRegistry};
pub use scripted::{ScriptedAdapter, ScriptedMode};
