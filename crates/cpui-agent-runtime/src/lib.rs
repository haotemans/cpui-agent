pub mod catalog;
pub mod cli;
pub mod control;
pub mod native;
pub mod process;
pub mod prompt;
pub mod protocol;
pub mod registry;
pub mod scripted;
pub mod terminal;

pub use catalog::{
    AgentProbeStatus, AgentProfile, AgentProtocol, build_adapter_from_profile,
    builtin_agent_catalog, detect_executable, merge_with_builtin_catalog, probe_agent,
    run_install_command, split_args_template,
};
pub use cli::{CliAgentAdapter, build_cli_prompt, expand_args_template, parse_review_outcome};
pub use control::ExecutionControl;
pub use native::{NATIVE_AGENT_ID, NativeAgentAdapter, NativeAgentConfig};
pub use process::ProcessJsonlAdapter;
pub use prompt::{
    AdaptiveBrief, ModelCapabilityTier, NativeStance, PromptPolicy, compose_adaptive_brief,
    render_preview_brief,
};
pub use protocol::{
    AgentAdapter, AgentEvent, AgentRole, AgentTurnRequest, AgentTurnResult, CheckEvidence,
    ReviewOutcome, RuntimeError,
};
pub use registry::{AdapterInfo, AdapterRegistry};
pub use scripted::{ScriptedAdapter, ScriptedMode};
