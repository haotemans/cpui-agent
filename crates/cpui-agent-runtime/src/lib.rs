pub mod control;
mod files;
pub mod model;
pub mod native;
pub mod protocol;
pub mod registry;
pub mod scripted;

pub use control::ExecutionControl;
pub use model::{ModelConnection, ModelProtocol};
pub use native::{NATIVE_AGENT_ID, NativeAgentAdapter, NativeAgentConfig};
pub use protocol::{
    AgentAdapter, AgentEvent, AgentRole, AgentTurnRequest, AgentTurnResult, CheckEvidence,
    ReviewOutcome, RuntimeError,
};
pub use registry::AdapterRegistry;
pub use scripted::{ScriptedAdapter, ScriptedMode};
