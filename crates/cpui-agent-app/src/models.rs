//! User-edited model settings. Only non-secret connection metadata is persisted.
use cpui_agent_persistence::{PersistedModel, PersistedNativeAgentConfig};
use cpui_agent_runtime::{ModelConnection, ModelProtocol, NativeAgentConfig};

#[derive(Default)]
pub struct Models {
    pub connections: Vec<ModelConnection>,
    pub active: Option<usize>,
    pub editing: Option<usize>,
    pub draft: ModelConnection,
    pub session_key: String,
    pub notes: String,
    pub edit_notes: String,
    pub testing: bool,
    pub result: Option<Result<(), String>>,
    pub confirm_remove: bool,
    pub show_notes: bool,
}

impl Models {
    pub fn load(saved: &PersistedNativeAgentConfig) -> Self {
        let mut models = Self {
            notes: saved.custom_notes.clone(),
            ..Self::default()
        };
        for (index, entry) in saved.models.iter().enumerate() {
            let Some(protocol) = ModelProtocol::from_id(&entry.protocol) else {
                continue;
            };
            let mut connection =
                ModelConnection::new(protocol, &entry.endpoint, &entry.model, &entry.key_env);
            if connection.validate().is_err() {
                continue;
            }
            connection.requires_session_key = entry.requires_session_key;
            if Some(index) == saved.active_model {
                models.active = Some(models.connections.len());
            }
            models.connections.push(connection);
        }
        models.edit(models.active);
        models
    }

    pub fn config(&self) -> NativeAgentConfig {
        NativeAgentConfig {
            connection: self.current().cloned().unwrap_or_default(),
            custom_notes: self.notes.clone(),
        }
    }

    pub fn persisted(&self, mut saved: PersistedNativeAgentConfig) -> PersistedNativeAgentConfig {
        saved.models = self
            .connections
            .iter()
            .map(|c| PersistedModel {
                protocol: c.protocol.id().to_owned(),
                endpoint: c.endpoint.clone(),
                model: c.model.clone(),
                key_env: c.key_env.clone(),
                requires_session_key: c.requires_session_key,
            })
            .collect();
        saved.active_model = self.active;
        saved.custom_notes = self.notes.clone();
        saved
    }

    pub fn current(&self) -> Option<&ModelConnection> {
        self.active.and_then(|i| self.connections.get(i))
    }

    pub fn edit(&mut self, index: Option<usize>) {
        self.editing = index;
        self.draft = index
            .and_then(|i| self.connections.get(i))
            .cloned()
            .unwrap_or_default();
        self.edit_notes = self.notes.clone();
        self.show_notes = !self.notes.is_empty();
        self.session_key.clear();
        self.result = None;
        self.confirm_remove = false;
    }

    pub fn reset_secret(&mut self) {
        self.session_key.clear();
        self.draft.key_env.clear();
        self.draft.set_session_key("");
        self.result = None;
    }

    pub fn candidate(&self) -> Result<ModelConnection, String> {
        let mut draft = self.draft.clone();
        draft.endpoint = draft.endpoint.trim().trim_end_matches('/').to_owned();
        draft.model = draft.model.trim().to_owned();
        draft.key_env = draft.key_env.trim().to_owned();
        if !self.session_key.trim().is_empty() {
            draft.set_session_key(&self.session_key);
            draft.key_env.clear();
        } else if !draft.key_env.is_empty() {
            draft.set_session_key("");
        }
        draft.validate()?;
        Ok(draft)
    }

    pub fn save(&mut self) -> Result<(), String> {
        let connection = self.candidate()?;
        // Make a missing credential visible before the first user message.
        connection.ready()?;
        let i = self.editing.unwrap_or(self.connections.len());
        if i < self.connections.len() {
            self.connections[i] = connection;
        } else {
            self.connections.push(connection);
        }
        self.notes = self.edit_notes.trim().to_owned();
        self.active = Some(i);
        self.edit(self.active);
        Ok(())
    }

    pub fn remove(&mut self) {
        let Some(index) = self.editing else {
            return;
        };
        if index >= self.connections.len() {
            return;
        }
        self.connections.remove(index);
        // Never silently route subsequent prompts to a different service.
        self.active = match self.active {
            Some(i) if i == index => None,
            Some(i) if i > index => Some(i - 1),
            active => active,
        };
        self.edit(self.active);
    }
}
