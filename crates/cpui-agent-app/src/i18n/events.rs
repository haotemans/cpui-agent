//! Present stored orchestration events in the selected language without rewriting history.
//! Unknown messages, command output, and user or agent content must remain readable verbatim.

use cpui::t;
use cpui_agent_orchestrator::{TaskRecord, TimelineEntry, TimelineKind};

pub fn timeline_title(task: &TaskRecord, entry: &TimelineEntry) -> String {
    let title = entry.title.as_str();
    let attempt = entry.attempt;
    match title {
        "Task waiting on dependency" => t!("event-waiting"),
        "Task queued" => t!("event-queued"),
        "Human requested targeted repair" => t!("event-repair"),
        "Resuming interrupted session" => t!("event-resuming"),
        "Approval granted" => t!("event-approved"),
        "Merged to base branch" => t!("event-merged"),
        "Merge failed — changes kept in worktree" => t!("event-merge-failed"),
        "Changes rejected" => t!("event-rejected"),
        "Task cancelled" => t!("event-cancelled"),
        "Task failed" => t!("event-failed"),
        "Creating isolated Git worktree" => t!("event-creating"),
        "Worktree ready" => t!("event-worktree"),
        "Queued for concurrency slot" => t!("event-slot"),
        "Ready for human review — approve to merge or reject to discard" => t!("event-review"),
        "Task paused" => t!("event-paused"),
        "Task resumed" => t!("event-resumed"),
        "Worker message" => t!("event-worker-message"),
        "Reviewer message" => t!("event-reviewer-message"),
        "Review verdict: Approved" => t!("event-verdict-approved"),
        "Review verdict: Changes Requested" => t!("event-verdict-repair"),
        "Worker turn finished" => t!("event-worker-end"),
        "Reviewer turn finished" => t!("event-reviewer-end"),
        "Worker turn failed" => t!("event-worker-failed"),
        "Reviewer turn failed" => t!("event-reviewer-failed"),
        _ if title.starts_with("Worker turn started (attempt ") => {
            t!("event-worker-start", attempt = attempt)
        }
        _ if title.starts_with("Reviewer turn started (attempt ") => {
            t!("event-reviewer-start", attempt = attempt)
        }
        _ if title.starts_with("Reviewer requested targeted repair — retrying") => {
            t!("event-retry", attempt = attempt + 1)
        }
        _ if title.starts_with("Running checks (attempt ") => {
            t!("event-checking", attempt = attempt)
        }
        _ if title.starts_with("Checks PASSED (") || title.starts_with("Checks FAILED (") => {
            let Some(run) = task.check_runs.iter().find(|run| run.attempt == attempt) else {
                return title.to_owned();
            };
            if run.passed {
                t!("passed-badge", attempt = attempt, ms = run.duration_ms)
            } else {
                t!(
                    "event-check-failed",
                    attempt = attempt,
                    code = run.exit_code
                )
            }
        }
        _ if entry.kind == TimelineKind::ToolCall => {
            let Some((role, action)) = title.split_once(' ') else {
                return title.to_owned();
            };
            let role = match role {
                "Worker" => t!("worker"),
                "Reviewer" => t!("reviewer"),
                _ => return title.to_owned(),
            }
            .to_string();
            if let Some(tool) = action.strip_prefix("tool start: ") {
                t!("event-tool-start", role = role, tool = tool)
            } else if let Some(tool) = action.strip_prefix("tool end: ") {
                t!("event-tool-end", role = role, tool = tool)
            } else {
                return title.to_owned();
            }
        }
        _ => {
            if let Some(id) = title
                .strip_prefix("Dependency `")
                .and_then(|s| s.strip_suffix("` merged"))
            {
                t!("event-dependency", id = id)
            } else {
                return title.to_owned();
            }
        }
    }
    .to_string()
}

pub fn timeline_detail(task: &TaskRecord, entry: &TimelineEntry) -> String {
    let detail = entry.detail.as_str();
    if matches!(
        entry.kind,
        TimelineKind::ReviewVerdict | TimelineKind::Approval
    ) && entry.passed == Some(true)
    {
        return review_summary(task, detail);
    }
    if entry.kind == TimelineKind::Error {
        return error_detail(detail);
    }
    if entry.kind != TimelineKind::System {
        return detail.to_owned();
    }
    match entry.title.as_str() {
        "Task queued" | "Task waiting on dependency" => {
            let mut summary = t!(
                "detail-queued",
                worker = &task.worker_adapter_id,
                reviewer = &task.reviewer_adapter_id,
                repo = task.repo_path.display().to_string(),
                base = &task.base_branch
            )
            .to_string();
            if let Some(id) = &task.depends_on {
                summary.push(' ');
                summary.push_str(&t!("detail-waiting", id = id).to_string());
            }
            return summary;
        }
        "Creating isolated Git worktree" => t!("detail-creating", base = &task.base_branch),
        "Worktree ready" => {
            let Some((branch, path)) = detail
                .strip_prefix("Branch `")
                .and_then(|s| s.strip_suffix('`'))
                .and_then(|s| s.split_once("` at `"))
            else {
                return detail.to_owned();
            };
            t!("detail-worktree", branch = branch, path = path)
        }
        _ => match detail {
            "Reusing existing isolated worktree from previous session." => t!("detail-reusing"),
            "Creating a fresh isolated worktree to resume execution." => t!("detail-fresh"),
            "Execution cancelled by user and worktree discarded." => t!("detail-cancelled"),
            "Proceeding to queue for an execution slot on the updated base branch." => {
                t!("detail-proceed")
            }
            _ => {
                if let Some(id) = detail.strip_prefix("Adapter: ") {
                    t!("detail-adapter", id = id)
                } else {
                    return detail.to_owned();
                }
            }
        },
    }
    .to_string()
}

pub fn review_summary(task: &TaskRecord, summary: &str) -> String {
    if matches!(
        task.reviewer_adapter_id.as_str(),
        "scripted-mvp" | "scripted-fast"
    ) && let Some((files, rest)) = summary
        .strip_prefix("Approved ")
        .and_then(|s| s.split_once(" changed file(s) with passing checks ("))
        && let Some((result, ms)) = rest.strip_suffix(" ms).").and_then(|s| s.rsplit_once(", "))
    {
        return t!(
            "detail-scripted-approved",
            files = files,
            result = result,
            ms = ms
        )
        .to_string();
    }
    summary.to_owned()
}

fn error_detail(error: &str) -> String {
    if error == "main repository has uncommitted changes; commit or stash them before merging" {
        t!("detail-dirty").to_string()
    } else {
        error.to_owned()
    }
}

pub fn notification(message: &str) -> String {
    if let Some(task) = message.strip_prefix("Task ") {
        if let Some(id) = task.strip_suffix(" is ready for approval") {
            return t!("toast-approval", id = id).to_string();
        }
        if let Some((id, error)) = task.split_once(" failed: ") {
            return t!("toast-failed", id = id, error = error).to_string();
        }
    }
    if let Some(id) = message.strip_prefix("Cancelled ") {
        return t!("toast-cancelled", id = id).to_string();
    }
    if let Some(id) = message.strip_prefix("Rejected and discarded ") {
        return t!("toast-rejected", id = id).to_string();
    }
    if let Some((id, branch)) = message
        .strip_prefix("Merged ")
        .and_then(|s| s.split_once(" into "))
    {
        return t!("toast-merged", id = id, branch = branch).to_string();
    }
    if let Some((id, error)) = message
        .strip_prefix("Merge failed for ")
        .and_then(|s| s.split_once(": "))
    {
        return t!("toast-merge-failed", id = id, error = error_detail(error)).to_string();
    }
    message.to_owned()
}
