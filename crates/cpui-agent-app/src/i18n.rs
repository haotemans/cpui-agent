//! Only the desktop UI translates text. Commands, diffs and model output stay verbatim.

mod events;

use std::sync::Once;

pub use events::{chat_detail, notification, timeline_detail, timeline_title};

use cpui::i18n::{Message, Translations};
use cpui::t;
use cpui_agent_orchestrator::OrchestratorError;
use cpui_agent_persistence::UiLanguage;
use cpui_agent_tools::BrowserError;

fn translations() -> Translations {
    Translations::new()
        .add(
            UiLanguage::SimplifiedChinese.tag(),
            include_str!("../locales/zh-CN.ftl"),
        )
        .add(
            UiLanguage::English.tag(),
            include_str!("../locales/en-US.ftl"),
        )
}

pub fn initialize(language: UiLanguage) {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| translations().install());
    // CPUI would otherwise follow the system language on first launch.
    cpui::i18n::set_language(language.tag());
}

pub fn choices<T, const N: usize>(options: [(T, &'static str); N]) -> [(T, Message<'static>); N] {
    options.map(|(value, key)| (value, t!(key)))
}

pub fn task_error(error: OrchestratorError) -> String {
    task_error_message(error).to_string()
}

pub fn task_error_message(error: OrchestratorError) -> Message<'static> {
    match error {
        OrchestratorError::TaskNotFound(id) => t!("task-not-found", id = id),
        OrchestratorError::InvalidState { status, action } => {
            t!("task-invalid-state", status = status, action = action)
        }
        OrchestratorError::InvalidInput(detail) => t!("task-invalid-input", error = detail),
        OrchestratorError::MissingWorktree(id) => t!("task-missing-worktree", id = id),
        OrchestratorError::Workspace(error) => t!("workspace-error", error = error.to_string()),
    }
}

pub(crate) fn model_error(error: &str) -> String {
    match error {
        "Invalid model endpoint" | "Model endpoint changed" => {
            t!("model-endpoint-error").to_string()
        }
        "Invalid model ID" => t!("model-id-error").to_string(),
        "Invalid key variable" | "Model key variable is empty" => t!("model-env-error").to_string(),
        "Invalid model key" | "Enter the session key again" => t!("model-key-error").to_string(),
        "Model connection failed" => t!("model-unreachable").to_string(),
        "Invalid model response" => t!("model-bad-response").to_string(),
        "HTTP 401" | "HTTP 403" => format!("{error} · {}", t!("model-unauthorized")),
        "HTTP 404" => format!("{error} · {}", t!("model-not-found")),
        "HTTP 429" => format!("{error} · {}", t!("model-rate-limit")),
        "Model response contains credentials" => t!("model-blocked").to_string(),
        "Model request interrupted" | "Agent disconnected" => t!("model-interrupted").to_string(),
        "Invalid Yi action" | "Empty Yi answer" | "Invalid terminal action" => {
            t!("model-invalid-action").to_string()
        }
        "Yi reached its action limit" => t!("model-step-limit").to_string(),
        "Verification failed" => t!("model-check-failed").to_string(),
        _ => error.to_owned(),
    }
}

pub fn browser_error(error: &BrowserError) -> String {
    match error {
        BrowserError::InvalidUrl(detail) => {
            if detail == "URL is empty" {
                t!("url-required")
            } else if let Some(scheme) = detail
                .strip_prefix("unsupported scheme `")
                .and_then(|s| s.strip_suffix("`; only http and https are allowed"))
            {
                t!("browser-unsupported", scheme = scheme)
            } else {
                t!("browser-invalid", error = detail)
            }
        }
        BrowserError::BlockedByPolicy(detail) => {
            if let Some(url) = detail
                .strip_prefix('`')
                .and_then(|s| s.strip_suffix("` is not localhost under Localhost Only mode"))
            {
                t!("browser-local-required", url = url)
            } else {
                t!("browser-blocked", error = detail)
            }
        }
        BrowserError::Http(detail) => t!("browser-http", error = detail),
        BrowserError::Io(detail) => t!("browser-io", error = detail.to_string()),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn both_catalogs_parse_and_have_the_same_messages_and_variables() {
        let errors = super::translations().check();
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
}
