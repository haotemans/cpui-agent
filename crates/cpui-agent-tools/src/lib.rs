pub mod browser;
pub mod shell;
pub mod terminal;

pub use browser::{
    AiElementKind, AiElementRef, BrowserAccessPolicy, BrowserError, BrowserPage, HttpMethod,
    ParsedHtml, ReaderBlock, check_url_policy, fetch_page, normalize_url, parse_html_for_ai,
    submit_form_url,
};
pub use shell::{
    ShellBlock, ShellBlockStatus, ShellGuardDecision, ShellPolicyMode, ShellRunOptions, ShellScope,
    evaluate_shell_policy, execute_shell_command, redact_secrets, summarize_block, truncate_for_ai,
};
