use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::catalog::{AgentProfile, build_adapter_from_profile};
use crate::native::{NATIVE_AGENT_ID, NativeAgentAdapter, NativeAgentConfig};
use crate::protocol::AgentAdapter;
use crate::scripted::ScriptedAdapter;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterInfo {
    pub id: String,
    pub display_name: String,
}

#[derive(Clone)]
pub struct AdapterRegistry {
    adapters: Vec<Arc<dyn AgentAdapter>>,
}

impl AdapterRegistry {
    pub fn new(default_adapter: Arc<dyn AgentAdapter>) -> Self {
        Self {
            adapters: vec![default_adapter],
        }
    }

    pub fn default_mvp(step_delay: Duration) -> Self {
        let mut registry = Self::new(Arc::new(ScriptedAdapter::new(step_delay)));
        registry.register(Arc::new(ScriptedAdapter::direct_pass(step_delay)));
        registry.register(Arc::new(NativeAgentAdapter::new(
            NativeAgentConfig::default(),
        )));
        registry
    }

    pub fn register(&mut self, adapter: Arc<dyn AgentAdapter>) {
        if let Some(existing) = self.adapters.iter_mut().find(|a| a.id() == adapter.id()) {
            *existing = adapter;
        } else {
            self.adapters.push(adapter);
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        if matches!(id, "scripted-mvp" | "scripted-fast" | NATIVE_AGENT_ID) {
            return false;
        }
        let before = self.adapters.len();
        self.adapters.retain(|a| a.id() != id);
        self.adapters.len() < before
    }

    pub fn sync_native_agent(&mut self, config: &NativeAgentConfig) {
        self.register(Arc::new(NativeAgentAdapter::new(config.clone())));
    }

    pub fn sync_profiles(&mut self, profiles: &[AgentProfile]) {
        self.adapters
            .retain(|a| matches!(a.id(), "scripted-mvp" | "scripted-fast" | NATIVE_AGENT_ID));
        for profile in profiles {
            if profile.enabled {
                self.register(build_adapter_from_profile(profile));
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn AgentAdapter>> {
        self.adapters.iter().find(|a| a.id() == id).cloned()
    }

    pub fn default_adapter(&self) -> Arc<dyn AgentAdapter> {
        self.adapters[0].clone()
    }

    pub fn resolve(&self, id: Option<&str>) -> Arc<dyn AgentAdapter> {
        id.and_then(|name| self.get(name))
            .unwrap_or_else(|| self.default_adapter())
    }

    pub fn list_infos(&self) -> Vec<AdapterInfo> {
        self.adapters
            .iter()
            .map(|a| AdapterInfo {
                id: a.id().to_string(),
                display_name: a.display_name().to_string(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_lists_and_resolves_adapters_with_default_fallback() {
        let reg = AdapterRegistry::default_mvp(Duration::ZERO);
        let infos = reg.list_infos();
        assert_eq!(infos.len(), 3);
        assert_eq!(infos[0].id, "scripted-mvp");
        assert_eq!(infos[1].id, "scripted-fast");
        assert_eq!(infos[2].id, NATIVE_AGENT_ID);

        assert_eq!(reg.resolve(Some("scripted-fast")).id(), "scripted-fast");
        assert_eq!(reg.resolve(Some(NATIVE_AGENT_ID)).id(), NATIVE_AGENT_ID);
        assert_eq!(reg.resolve(Some("missing")).id(), "scripted-mvp");
        assert_eq!(reg.resolve(None).id(), "scripted-mvp");
    }
}
