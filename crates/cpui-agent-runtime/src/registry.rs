//! The only production agent is Yi. Named scripted fixtures are used by
//! explicit demo commands and replaying saved example sessions.
use crate::native::{NATIVE_AGENT_ID, NativeAgentAdapter, NativeAgentConfig};
use crate::protocol::AgentAdapter;
use crate::scripted::ScriptedAdapter;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone)]
pub struct AdapterRegistry {
    native: Arc<NativeAgentAdapter>,
    demo: Arc<ScriptedAdapter>,
    fast: Arc<ScriptedAdapter>,
}

impl AdapterRegistry {
    pub fn new(config: NativeAgentConfig, step_delay: Duration) -> Self {
        Self {
            native: Arc::new(NativeAgentAdapter::new(config)),
            demo: Arc::new(ScriptedAdapter::new(step_delay)),
            fast: Arc::new(ScriptedAdapter::direct_pass(step_delay)),
        }
    }

    pub fn sync_native_agent(&mut self, config: &NativeAgentConfig) {
        self.native = Arc::new(NativeAgentAdapter::new(config.clone()));
    }

    pub fn resolve(&self, id: Option<&str>) -> Option<Arc<dyn AgentAdapter>> {
        match id.unwrap_or(NATIVE_AGENT_ID) {
            NATIVE_AGENT_ID => Some(self.native.clone()),
            "scripted-mvp" => Some(self.demo.clone()),
            "scripted-fast" => Some(self.fast.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_yi_is_the_default_and_unknown_ids_never_fall_back() {
        let reg = AdapterRegistry::new(NativeAgentConfig::default(), Duration::ZERO);
        assert_eq!(reg.resolve(None).unwrap().id(), NATIVE_AGENT_ID);
        assert_eq!(
            reg.resolve(Some("scripted-fast")).unwrap().id(),
            "scripted-fast"
        );
        assert!(reg.resolve(Some("old-agent")).is_none());
    }
}
