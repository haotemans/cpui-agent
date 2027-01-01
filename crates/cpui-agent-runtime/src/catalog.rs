use std::env;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::cli::CliAgentAdapter;
use crate::process::ProcessJsonlAdapter;
use crate::prompt::ModelCapabilityTier;
use crate::protocol::{AgentAdapter, RuntimeError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentProtocol {
    CliPrompt,
    PiJsonl,
}

impl AgentProtocol {
    pub fn as_str(self) -> &'static str {
        match self {
            AgentProtocol::CliPrompt => "cli_prompt",
            AgentProtocol::PiJsonl => "pi_jsonl",
        }
    }

    pub fn from_persisted(raw: &str) -> Self {
        match raw {
            "pi_jsonl" => AgentProtocol::PiJsonl,
            _ => AgentProtocol::CliPrompt,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AgentProtocol::CliPrompt => "CLI Prompt",
            AgentProtocol::PiJsonl => "Pi JSONL",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProfile {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub program: String,
    pub args_template: Vec<String>,
    pub protocol: AgentProtocol,
    pub prompt_via_stdin: bool,
    pub install_command: String,
    pub homepage: String,
    #[serde(default)]
    pub capability_tier: ModelCapabilityTier,
    #[serde(default)]
    pub model_hint: String,
    pub enabled: bool,
    pub builtin_catalog: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AgentProbeStatus {
    pub installed: bool,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub error: Option<String>,
}

pub fn builtin_agent_catalog() -> Vec<AgentProfile> {
    vec![
        AgentProfile {
            id: "pi".to_string(),
            display_name: "Pi Coding Agent".to_string(),
            description: "Minimal extensible coding agent CLI with clean prompt mode.".to_string(),
            program: "pi".to_string(),
            args_template: vec!["-p".to_string(), "{prompt}".to_string()],
            protocol: AgentProtocol::CliPrompt,
            prompt_via_stdin: false,
            install_command: "npm install -g @mariozechner/pi-coding-agent".to_string(),
            homepage: "https://github.com/badlogic/pi-mono".to_string(),
            capability_tier: ModelCapabilityTier::Frontier,
            model_hint: "astra".to_string(),
            enabled: false,
            builtin_catalog: true,
        },
        AgentProfile {
            id: "claude".to_string(),
            display_name: "Claude Code".to_string(),
            description: "Anthropic's terminal coding agent (`claude -p`).".to_string(),
            program: "claude".to_string(),
            args_template: vec!["-p".to_string(), "{prompt}".to_string()],
            protocol: AgentProtocol::CliPrompt,
            prompt_via_stdin: false,
            install_command: "npm install -g @anthropic-ai/claude-code".to_string(),
            homepage: "https://docs.anthropic.com/en/docs/claude-code".to_string(),
            capability_tier: ModelCapabilityTier::Frontier,
            model_hint: "frontier".to_string(),
            enabled: false,
            builtin_catalog: true,
        },
        AgentProfile {
            id: "codex".to_string(),
            display_name: "OpenAI Codex CLI".to_string(),
            description: "OpenAI's lightweight coding agent (`codex exec`).".to_string(),
            program: "codex".to_string(),
            args_template: vec!["exec".to_string(), "{prompt}".to_string()],
            protocol: AgentProtocol::CliPrompt,
            prompt_via_stdin: false,
            install_command: "npm install -g @openai/codex".to_string(),
            homepage: "https://github.com/openai/codex".to_string(),
            capability_tier: ModelCapabilityTier::Frontier,
            model_hint: "frontier".to_string(),
            enabled: false,
            builtin_catalog: true,
        },
        AgentProfile {
            id: "gemini".to_string(),
            display_name: "Gemini CLI".to_string(),
            description: "Google's open-source terminal coding agent (`gemini -p`).".to_string(),
            program: "gemini".to_string(),
            args_template: vec!["-p".to_string(), "{prompt}".to_string()],
            protocol: AgentProtocol::CliPrompt,
            prompt_via_stdin: false,
            install_command: "npm install -g @google/gemini-cli".to_string(),
            homepage: "https://github.com/google-gemini/gemini-cli".to_string(),
            capability_tier: ModelCapabilityTier::Frontier,
            model_hint: "frontier".to_string(),
            enabled: false,
            builtin_catalog: true,
        },
        AgentProfile {
            id: "opencode".to_string(),
            display_name: "OpenCode CLI".to_string(),
            description: "Open-source terminal coding agent supporting many providers.".to_string(),
            program: "opencode".to_string(),
            args_template: vec!["run".to_string(), "{prompt}".to_string()],
            protocol: AgentProtocol::CliPrompt,
            prompt_via_stdin: false,
            install_command: "npm install -g opencode-ai".to_string(),
            homepage: "https://opencode.ai".to_string(),
            capability_tier: ModelCapabilityTier::Standard,
            model_hint: "default".to_string(),
            enabled: false,
            builtin_catalog: true,
        },
        AgentProfile {
            id: "aider".to_string(),
            display_name: "Aider".to_string(),
            description: "Git-aware AI pair programmer CLI (`aider --yes-always`).".to_string(),
            program: "aider".to_string(),
            args_template: vec![
                "--yes-always".to_string(),
                "--message".to_string(),
                "{prompt}".to_string(),
            ],
            protocol: AgentProtocol::CliPrompt,
            prompt_via_stdin: false,
            install_command: "pip install aider-chat".to_string(),
            homepage: "https://aider.chat".to_string(),
            capability_tier: ModelCapabilityTier::Standard,
            model_hint: "default".to_string(),
            enabled: false,
            builtin_catalog: true,
        },
    ]
}

pub fn merge_with_builtin_catalog(saved: Vec<AgentProfile>) -> Vec<AgentProfile> {
    let mut merged = builtin_agent_catalog();
    for profile in saved {
        if let Some(existing) = merged.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile;
        } else {
            merged.push(profile);
        }
    }
    merged
}

pub fn split_args_template(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut token_started = false;

    for ch in raw.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            token_started = true;
            continue;
        }
        if ch == '\\' && !in_single {
            escaped = true;
            token_started = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            token_started = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            token_started = true;
            continue;
        }
        if ch.is_whitespace() && !in_single && !in_double {
            if token_started {
                args.push(std::mem::take(&mut current));
                token_started = false;
            }
            continue;
        }
        current.push(ch);
        token_started = true;
    }

    if escaped {
        current.push('\\');
    }
    if token_started {
        args.push(current);
    }
    args
}

pub fn detect_executable(program: &str) -> Option<PathBuf> {
    let trimmed = program.trim();
    if trimmed.is_empty() {
        return None;
    }

    let direct = Path::new(trimmed);
    if (trimmed.contains('/') || trimmed.contains('\\') || direct.is_absolute())
        && is_executable_file(direct)
    {
        return Some(direct.to_path_buf());
    }
    if direct.exists() && is_executable_file(direct) {
        return Some(direct.to_path_buf());
    }

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(path_os) = env::var_os("PATH") {
        search_dirs.extend(env::split_paths(&path_os));
    }

    #[cfg(unix)]
    {
        if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            let home_path = PathBuf::from(home);
            search_dirs.push(home_path.join(".local/bin"));
            search_dirs.push(home_path.join(".cargo/bin"));
        }
        search_dirs.push(PathBuf::from("/usr/local/bin"));
    }

    #[cfg(windows)]
    {
        if let Some(appdata) = env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            search_dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Some(local) = env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            search_dirs.push(PathBuf::from(local).join("Programs"));
        }
        if let Some(profile) = env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            search_dirs.push(PathBuf::from(profile).join(".cargo").join("bin"));
        }
    }

    let candidates = candidate_names(trimmed);
    for dir in search_dirs {
        for name in &candidates {
            let candidate = dir.join(name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

fn candidate_names(program: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let mut names = vec![program.to_string()];
        let lower = program.to_ascii_lowercase();
        if !(lower.ends_with(".exe") || lower.ends_with(".cmd") || lower.ends_with(".bat")) {
            let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string());
            for ext in pathext.split(';').filter(|e| !e.trim().is_empty()) {
                names.push(format!("{program}{}", ext.trim().to_ascii_lowercase()));
            }
            for fallback in [".exe", ".cmd", ".bat"] {
                let name = format!("{program}{fallback}");
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }
    #[cfg(not(windows))]
    {
        vec![program.to_string()]
    }
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn probe_agent(profile: &AgentProfile) -> AgentProbeStatus {
    let Some(resolved) = detect_executable(&profile.program) else {
        return AgentProbeStatus {
            installed: false,
            resolved_path: None,
            version: None,
            error: Some(format!("`{}` not found in PATH", profile.program)),
        };
    };

    let resolved_str = resolved.to_string_lossy().into_owned();
    let mut cmd = Command::new(&resolved);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            return AgentProbeStatus {
                installed: true,
                resolved_path: Some(resolved_str),
                version: None,
                error: Some(format!("failed to run --version: {err}")),
            };
        }
    };

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return AgentProbeStatus {
                        installed: true,
                        resolved_path: Some(resolved_str),
                        version: None,
                        error: Some("--version timed out after 5s".to_string()),
                    };
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(err) => {
                return AgentProbeStatus {
                    installed: true,
                    resolved_path: Some(resolved_str),
                    version: None,
                    error: Some(err.to_string()),
                };
            }
        }
    }

    let output = match child.wait_with_output() {
        Ok(o) => o,
        Err(err) => {
            return AgentProbeStatus {
                installed: true,
                resolved_path: Some(resolved_str),
                version: None,
                error: Some(err.to_string()),
            };
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let version = stdout
        .lines()
        .chain(stderr.lines())
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string);

    AgentProbeStatus {
        installed: true,
        resolved_path: Some(resolved_str),
        version,
        error: if output.status.success() {
            None
        } else {
            Some(format!("--version exited with {}", output.status))
        },
    }
}

pub fn run_install_command(
    command: &str,
    on_output: &mut dyn FnMut(&str),
) -> Result<i32, RuntimeError> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err(RuntimeError::Adapter(
            "install command is empty".to_string(),
        ));
    }

    #[cfg(unix)]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", trimmed]);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = Command::new("cmd.exe");
        c.args(["/D", "/S", "/C"])
            .raw_arg(format!("\"{trimmed}\""))
            .creation_flags(CREATE_NO_WINDOW);
        c
    };

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|err| RuntimeError::Adapter(format!("failed to start install command: {err}")))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| RuntimeError::Adapter("install stdout unavailable".to_string()))?;
    let stderr = child.stderr.take();

    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let tx_out = tx.clone();
    let out_handle = thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = tx_out.send(line);
        }
    });
    let err_handle = thread::spawn(move || {
        if let Some(pipe) = stderr {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(format!("[stderr] {line}"));
            }
        }
    });

    for line in rx {
        on_output(&line);
    }

    let _ = out_handle.join();
    let _ = err_handle.join();
    let status = child.wait().map_err(RuntimeError::Io)?;
    Ok(status.code().unwrap_or(-1))
}

pub fn build_adapter_from_profile(profile: &AgentProfile) -> Arc<dyn AgentAdapter> {
    match profile.protocol {
        AgentProtocol::CliPrompt => Arc::new(
            CliAgentAdapter::new(
                profile.id.clone(),
                profile.display_name.clone(),
                profile.program.clone(),
                profile.args_template.clone(),
                profile.prompt_via_stdin,
            )
            .with_capability(profile.capability_tier, profile.model_hint.clone()),
        ),
        AgentProtocol::PiJsonl => Arc::new(ProcessJsonlAdapter::new(
            profile.id.clone(),
            profile.display_name.clone(),
            profile.program.clone(),
            profile.args_template.clone(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    fn python_bin() -> &'static str {
        if cfg!(windows) { "python" } else { "python3" }
    }

    #[test]
    fn split_args_template_handles_quotes_and_escapes() {
        let parsed = split_args_template(r#"-p "{prompt}" --tag 'hello world' --flag\ 1"#);
        assert_eq!(
            parsed,
            vec!["-p", "{prompt}", "--tag", "hello world", "--flag 1"]
        );
    }

    #[test]
    fn detect_executable_finds_git_and_temp_binary() {
        assert!(detect_executable("git").is_some());
        assert!(detect_executable("nonexistent-cpui-agent-binary-xyz").is_none());

        let tmp = tempdir().unwrap();
        let bin_path = tmp.path().join("custom-tool");
        fs::write(&bin_path, "#!/bin/sh\necho ok\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&bin_path).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&bin_path, perms).unwrap();
        }
        let found = detect_executable(bin_path.to_str().unwrap());
        assert_eq!(found, Some(bin_path));
    }

    #[test]
    fn probe_agent_detects_python_version() {
        let profile = AgentProfile {
            id: "py".to_string(),
            display_name: "Python".to_string(),
            description: "Test".to_string(),
            program: python_bin().to_string(),
            args_template: vec!["-c".to_string(), "print('ok')".to_string()],
            protocol: AgentProtocol::CliPrompt,
            prompt_via_stdin: false,
            install_command: String::new(),
            homepage: String::new(),
            capability_tier: ModelCapabilityTier::Standard,
            model_hint: "default".to_string(),
            enabled: true,
            builtin_catalog: false,
        };
        let status = probe_agent(&profile);
        assert!(status.installed);
        assert!(status.resolved_path.is_some());
        assert!(
            status
                .version
                .as_deref()
                .is_some_and(|v| v.to_lowercase().contains("python"))
        );
    }

    #[test]
    fn run_install_command_streams_lines_and_returns_exit_code() {
        let mut lines = Vec::new();
        let cmd = format!("{} -c \"print('step1'); print('step2')\"", python_bin());
        let exit = run_install_command(&cmd, &mut |line| lines.push(line.to_string())).unwrap();
        assert_eq!(exit, 0);
        assert!(lines.iter().any(|l| l.contains("step1")));
        assert!(lines.iter().any(|l| l.contains("step2")));
    }

    #[test]
    fn builtin_catalog_has_expected_agents_disabled_by_default() {
        let catalog = builtin_agent_catalog();
        assert_eq!(catalog.len(), 6);
        assert!(catalog.iter().all(|p| !p.enabled && p.builtin_catalog));
        assert!(catalog.iter().any(|p| p.id == "pi"));
        assert!(catalog.iter().any(|p| p.id == "claude"));
        assert!(catalog.iter().any(|p| p.id == "codex"));
        assert!(catalog.iter().any(|p| p.id == "gemini"));
        assert!(catalog.iter().any(|p| p.id == "opencode"));
        assert!(catalog.iter().any(|p| p.id == "aider"));
    }
}
