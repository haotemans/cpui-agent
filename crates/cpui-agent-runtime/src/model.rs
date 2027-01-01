//! User-selected inference only. Yi owns tools, memory and the live terminal.
//! No provider gets a process handle or a filesystem API.
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use serde_json::{Value, json};
use url::{Host, Url};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ModelProtocol {
    #[default]
    Chat,
    Responses,
    Messages,
    Ollama,
}

impl ModelProtocol {
    pub const ALL: [Self; 4] = [Self::Chat, Self::Responses, Self::Messages, Self::Ollama];

    pub fn label(self) -> &'static str {
        match self {
            Self::Chat => "Chat Completions",
            Self::Responses => "Responses",
            Self::Messages => "Anthropic Messages",
            Self::Ollama => "Ollama",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Responses => "responses",
            Self::Messages => "messages",
            Self::Ollama => "ollama",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    pub fn example(self) -> &'static str {
        match self {
            Self::Chat | Self::Responses => "https://api.openai.com/v1",
            Self::Messages => "https://api.anthropic.com/v1",
            Self::Ollama => "http://127.0.0.1:11434",
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::Chat => "/chat/completions",
            Self::Responses => "/responses",
            Self::Messages => "/messages",
            Self::Ollama => "/chat",
        }
    }
}

#[derive(Default, Clone, PartialEq, Eq)]
struct SessionKey(Option<(String, ModelProtocol, Arc<str>)>);

impl std::fmt::Debug for SessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[private]")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelConnection {
    pub protocol: ModelProtocol,
    pub endpoint: String,
    pub model: String,
    pub key_env: String,
    pub requires_session_key: bool,
    key: SessionKey,
}

impl ModelConnection {
    pub fn new(protocol: ModelProtocol, endpoint: &str, model: &str, key_env: &str) -> Self {
        Self {
            protocol,
            endpoint: endpoint.trim().trim_end_matches('/').to_owned(),
            model: model.trim().to_owned(),
            key_env: key_env.trim().to_owned(),
            requires_session_key: false,
            key: SessionKey::default(),
        }
    }

    pub fn set_session_key(&mut self, value: &str) {
        let value = value.trim();
        self.requires_session_key = !value.is_empty();
        self.key.0 =
            (!value.is_empty()).then(|| (self.endpoint.clone(), self.protocol, Arc::from(value)));
    }

    pub fn has_session_key(&self) -> bool {
        self.key
            .0
            .as_ref()
            .is_some_and(|(host, protocol, _)| host == &self.endpoint && *protocol == self.protocol)
    }

    /// Accept a complete endpoint or a service root, including gateways mounted
    /// below a custom path. Never put authentication data into a URL.
    pub fn request_url(&self) -> Result<Url, String> {
        let invalid = || "Invalid model endpoint".to_string();
        let mut url = Url::parse(&self.endpoint).map_err(|_| invalid())?;
        let local = match url.host() {
            Some(Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
            Some(Host::Ipv4(addr)) => addr.is_loopback(),
            Some(Host::Ipv6(addr)) => addr.is_loopback(),
            None => false,
        };
        if !(url.scheme() == "https" || url.scheme() == "http" && local)
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || self.endpoint.chars().any(char::is_control)
        {
            return Err(invalid());
        }
        let mut path = url.path().trim_end_matches('/').to_string();
        if !path.ends_with(self.protocol.suffix()) {
            if path.is_empty() {
                path.push_str(if self.protocol == ModelProtocol::Ollama {
                    "/api"
                } else {
                    "/v1"
                });
            }
            path.push_str(self.protocol.suffix());
            url.set_path(&path);
        }
        Ok(url)
    }

    pub fn validate(&self) -> Result<(), String> {
        self.request_url()?;
        if self.model.trim().is_empty()
            || self.model.len() > 256
            || self.model.chars().any(char::is_control)
        {
            return Err("Invalid model ID".into());
        }
        if !self.key_env.is_empty()
            && (self.key_env.len() > 128
                || self.key_env.starts_with(|c: char| c.is_ascii_digit())
                || !self
                    .key_env
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_'))
        {
            return Err("Invalid key variable".into());
        }
        Ok(())
    }

    fn credential(&self) -> Result<Option<Arc<str>>, String> {
        if let Some((host, protocol, key)) = &self.key.0 {
            if host != &self.endpoint || protocol != &self.protocol {
                return Err("Model endpoint changed".into());
            }
            return Ok(Some(key.clone()));
        }
        if self.requires_session_key {
            return Err("Enter the session key again".into());
        }
        if self.key_env.is_empty() {
            return Ok(None);
        }
        std::env::var(&self.key_env)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| Some(Arc::from(v.trim())))
            .ok_or_else(|| "Model key variable is empty".into())
    }

    pub fn ready(&self) -> Result<(), String> {
        self.validate()?;
        self.credential().map(|_| ())
    }

    fn payload(&self, instructions: &str, input: &str) -> Value {
        match self.protocol {
            ModelProtocol::Responses => json!({
                "model": self.model, "instructions": instructions, "input": input, "store": false,
            }),
            ModelProtocol::Messages => json!({
                "model": self.model, "system": instructions, "max_tokens": 4096,
                "messages": [{"role":"user","content": input}]
            }),
            ModelProtocol::Chat | ModelProtocol::Ollama => json!({
                "model": self.model, "stream": false, "messages": [
                    {"role":"system","content": instructions},
                    {"role":"user","content":input}
                ]
            }),
        }
    }

    /// Called on a background thread. Dropping an in-flight turn never gives
    /// that request a way to write to the workspace or PTY after cancellation.
    pub fn infer(
        &self,
        instructions: &str,
        input: &str,
        cancelled: impl Fn() -> bool,
    ) -> Result<String, String> {
        if cancelled() {
            return Err("Cancelled".into());
        }
        self.validate()?;
        let url = self.request_url()?;
        let key = self.credential()?;
        let body = self.payload(instructions, input).to_string();
        let protocol = self.protocol;
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let _ = tx.send(post(protocol, url, key.as_deref(), &body));
        });
        loop {
            if cancelled() {
                return Err("Cancelled".into());
            }
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(result) if !cancelled() => return result,
                Ok(_) => return Err("Cancelled".into()),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Model request interrupted".into());
                }
            }
        }
    }

    pub fn probe(&self) -> Result<(), String> {
        self.infer("Reply with the single word OK.", "OK", || false)
            .map(|_| ())
    }
}

fn post(
    protocol: ModelProtocol,
    url: Url,
    key: Option<&str>,
    body: &str,
) -> Result<String, String> {
    let config = ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(90)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut request = agent
        .post(url.as_str())
        .header("Content-Type", "application/json")
        .header("Accept", "application/json");
    if protocol == ModelProtocol::Messages {
        request = request.header("anthropic-version", "2023-06-01");
    }
    if let Some(value) = key {
        if value.chars().any(char::is_control) {
            return Err("Invalid model key".into());
        }
        request = if protocol == ModelProtocol::Messages {
            request.header("x-api-key", value)
        } else {
            request.header("Authorization", format!("Bearer {value}"))
        };
    }
    // Reject redirects and never include raw headers or server diagnostics in task history.
    let mut response = request
        .send(body)
        .map_err(|_| "Model connection failed".to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(2_097_152)
        .read_to_vec()
        .map_err(|_| "Invalid model response".to_string())?;
    let data: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid model response".to_string())?;
    let text = extract_text(protocol, &data);
    if text.trim().is_empty() || text.len() > 262_144 {
        return Err("Invalid model response".into());
    }
    if let Some(k) = key
        && k.len() >= 6
        && text.contains(k)
    {
        return Err("Model response contains credentials".into());
    }
    Ok(text)
}

fn extract_text(protocol: ModelProtocol, data: &Value) -> String {
    fn blocks(list: &Value, kind: &str) -> String {
        list.as_array()
            .into_iter()
            .flatten()
            .filter(|v| v["type"] == kind)
            .filter_map(|v| v["text"].as_str())
            .collect()
    }
    match protocol {
        ModelProtocol::Chat => {
            let content = &data["choices"][0]["message"]["content"];
            content
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| blocks(content, "text"))
        }
        ModelProtocol::Responses => data["output_text"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| {
                data["output"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|v| v["type"] == "message")
                    .map(|v| blocks(&v["content"], "output_text"))
                    .collect()
            }),
        ModelProtocol::Messages => blocks(&data["content"], "text"),
        ModelProtocol::Ollama => data["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    }
}
