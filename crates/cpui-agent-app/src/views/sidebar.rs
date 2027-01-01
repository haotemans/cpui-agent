use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::Path;

use cpui::i18n::Message;
use cpui::{Align, FileDialog, IconName, Ui, t};
use cpui_agent_orchestrator::{TaskRecord, TaskStatus, TimelineKind};

use crate::app::{CpuiAgentApp, SessionFilter, tinted};
use crate::i18n;

enum Selection {
    Compose(String),
    Thread(String),
    Fold(String),
}

struct ProjectGroup<'a> {
    id: &'a str,
    name: String,
    enabled: bool,
    chats: Vec<&'a TaskRecord>,
}

pub(super) fn agent_name(_app: &CpuiAgentApp, id: &str) -> String {
    match id {
        "scripted-mvp" | "scripted-fast" => t!("chat-demo-agent").to_string(),
        cpui_agent_runtime::NATIVE_AGENT_ID => crate::brand::title().to_string(),
        _ => t!("chat-archived").to_string(),
    }
}

fn filtering(app: &CpuiAgentApp) -> bool {
    !app.session_search.trim().is_empty() || app.session_filter != SessionFilter::All
}

// Chats have one owner, Yi. Keep worktrees grouped by stable project ID.
fn project_groups(app: &CpuiAgentApp) -> Vec<ProjectGroup<'_>> {
    let mut index = HashMap::new();
    let mut groups = Vec::new();
    for project in &app.projects {
        index.insert(project.id.as_str(), groups.len());
        groups.push(ProjectGroup {
            id: &project.id,
            name: project.name.clone(),
            enabled: true,
            chats: Vec::new(),
        });
    }
    let query = app.session_search.trim().to_lowercase();
    for task in &app.tasks {
        let project = task.project_id.as_str();
        let i = *index.entry(project).or_insert_with(|| {
            groups.push(ProjectGroup {
                id: project,
                name: task
                    .repo_path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| project.to_owned()),
                enabled: false,
                chats: Vec::new(),
            });
            groups.len() - 1
        });
        if matches_filter(task, app.session_filter, &groups[i].name, &query) {
            groups[i].chats.push(task);
        }
    }
    groups.retain(|g| !g.chats.is_empty() || (!filtering(app) && g.enabled));
    for group in &mut groups {
        group
            .chats
            .sort_by_key(|t| Reverse((t.updated_at_ms, t.created_at_ms, &t.id)));
    }
    groups.sort_by_key(|g| Reverse(g.chats.first().map(|t| t.updated_at_ms)));
    groups
}

fn matches_filter(task: &TaskRecord, filter: SessionFilter, project: &str, query: &str) -> bool {
    let included = match filter {
        SessionFilter::All => true,
        SessionFilter::Active => task.status.is_active(),
        SessionFilter::Review => task.status == TaskStatus::AwaitingApproval,
        SessionFilter::Done => task.status.is_terminal(),
    };
    if !included || query.is_empty() {
        return included;
    }
    let matches = |s: &str| s.to_lowercase().contains(query);
    matches(project)
        || matches(&task.worker_adapter_id)
        || matches(&task.id)
        || matches(&task.title)
        || matches(&task.prompt)
        || matches(&task.repo_path.to_string_lossy())
        || task
            .worktree
            .as_ref()
            .is_some_and(|w| matches(&w.branch_name))
        || task.timeline.iter().any(|event| {
            // Include the localized text shown in the chat, as well as raw history.
            match event.kind {
                TimelineKind::WorkerMessage | TimelineKind::ReviewerMessage => {
                    matches(&event.detail) || matches(&i18n::chat_detail(task, event))
                }
                TimelineKind::ReviewVerdict => {
                    matches(&event.detail)
                        || matches(&i18n::timeline_title(task, event))
                        || matches(&i18n::chat_detail(task, event))
                }
                TimelineKind::Approval => matches(&event.detail),
                _ => false,
            }
        })
}

pub fn render_sidebar(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let mut selected = None;
    ui.column()
        .fill()
        .px(10)
        .py(12)
        .gap(12)
        .bg(tinted(t.surface, t.muted, 0.64))
        .children(|ui| {
            actions(app, ui);
            if let Some(error) = &app.inline_error {
                ui.alert(error).danger();
            }
            let groups = project_groups(app);
            let current = app
                .selected_task()
                .map(|t| t.project_id.as_str())
                .or(app.selected_project_id.as_deref())
                .unwrap_or_default();
            ui.scroll().fill().gap(9).children(|ui| {
                if groups.is_empty() {
                    ui.text(if filtering(app) {
                        t!("no-matching-sessions")
                    } else {
                        t!("chat-no-history")
                    })
                    .text_sm()
                    .muted()
                    .w_fill();
                }
                for group in groups {
                    let collapsed = !filtering(app) && app.collapsed_projects.contains(group.id);
                    ui.key(group.id, |ui| {
                        ui.column().w_fill().gap(2).children(|ui| {
                            if let Some(action) = group_header(
                                ui,
                                &group,
                                group.id == current,
                                collapsed,
                                filtering(app),
                            ) {
                                selected = Some(action);
                            }
                            if collapsed {
                                return;
                            }
                            if group.chats.is_empty() && current == group.id {
                                ui.row().w_fill().pl(28).py(5).children(|ui| {
                                    ui.text(t!("no-threads")).text_sm().muted();
                                });
                            }
                            for chat in group.chats {
                                if chat_row(app, ui, chat) {
                                    selected = Some(Selection::Thread(chat.id.clone()));
                                }
                            }
                        });
                    });
                }
            });
            project_controls(app, ui);
        });
    match selected {
        Some(Selection::Compose(project)) => {
            app.select_project(&project);
            app.new_thread();
        }
        Some(Selection::Thread(id)) => app.select_task(id),
        Some(Selection::Fold(id)) => {
            if !app.collapsed_projects.remove(&id) {
                app.collapsed_projects.insert(id);
            }
        }
        None => {}
    }
}

fn actions(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let mut focus_search = false;
    ui.row().w_fill().gap(4).items_center().children(|ui| {
        if ui
            .button(t!("new-thread"))
            .icon(IconName::Edit)
            .ghost()
            .clicked()
        {
            app.new_thread();
        }
        ui.spacer();
        if ui
            .button(t!("search-chats"))
            .icon(if app.show_session_search {
                IconName::Close
            } else {
                IconName::Search
            })
            .icon_only()
            .small()
            .ghost()
            .tooltip(if app.show_session_search {
                t!("close-search")
            } else {
                t!("search-chats")
            })
            .clicked()
        {
            app.show_session_search = !app.show_session_search;
            focus_search = app.show_session_search;
            if !app.show_session_search {
                app.session_search.clear();
            }
        }
        let filter = ui
            .button(t!("filter-chats"))
            .icon(IconName::Filter)
            .small()
            .icon_only()
            .tooltip(t!("filter-chats"));
        let filter = if app.session_filter == SessionFilter::All {
            filter.ghost()
        } else {
            filter.outline()
        };
        let trigger = filter.response();
        ui.dropdown_menu(&trigger).align(Align::End).children(|ui| {
            for (value, label) in [
                (SessionFilter::All, t!("all")),
                (SessionFilter::Active, t!("active")),
                (SessionFilter::Review, t!("review")),
                (SessionFilter::Done, t!("done")),
            ] {
                let option = ui.menu_item(label);
                let option = if app.session_filter == value {
                    option.icon(IconName::Check)
                } else {
                    option
                };
                if option.clicked() {
                    app.session_filter = value;
                }
            }
        });
    });
    if app.show_session_search {
        let input = ui
            .text_input(&mut app.session_search)
            .icon(IconName::Search)
            .aria_label(t!("search-chats"))
            .placeholder(t!("search-chats"))
            .clearable()
            .w_fill()
            .small()
            .response();
        if focus_search {
            ui.focus(&input);
        }
    }
}

fn group_header(
    ui: &mut Ui<'_>,
    group: &ProjectGroup<'_>,
    current: bool,
    collapsed: bool,
    filtering: bool,
) -> Option<Selection> {
    let t = ui.theme();
    let mut action = None;
    ui.row().w_fill().gap(3).items_center().children(|ui| {
        let label = if collapsed {
            t!("expand-project", project = &group.name)
        } else {
            t!("collapse-project", project = &group.name)
        };
        // The full-width button handles focus and keyboard activation. The overlay
        // supplies a left-aligned, ellipsized title and a stable trailing counter.
        ui.stack().w_fill().items_center().children(|ui| {
            if ui
                .button("")
                .aria_label(&label)
                .w_fill()
                .ghost()
                .tooltip(&group.name)
                .disabled(filtering)
                .clicked()
            {
                action = Some(Selection::Fold(group.id.to_owned()));
            }
            ui.row()
                .w_fill()
                .px(7)
                .gap(7)
                .items_center()
                .children(|ui| {
                    ui.icon(if collapsed {
                        IconName::ChevronRight
                    } else {
                        IconName::ChevronDown
                    })
                    .size(13)
                    .text_color(t.muted_foreground);
                    ui.icon(if collapsed {
                        IconName::Folder
                    } else {
                        IconName::FolderOpen
                    })
                    .size(15)
                    .text_color(if current {
                        t.accent
                    } else {
                        t.muted_foreground
                    });
                    ui.text(&group.name)
                        .font_semibold()
                        .text_size(13)
                        .truncate()
                        .w_fill();
                    if !group.chats.is_empty() {
                        ui.text(group.chats.len()).text_size(11).muted();
                    }
                });
        });
        if group.enabled {
            let label = t!("new-project-chat", project = &group.name);
            if ui
                .button(&label)
                .icon(IconName::Plus)
                .icon_only()
                .ghost()
                .small()
                .tooltip(label)
                .clicked()
            {
                action = Some(Selection::Compose(group.id.to_owned()));
            }
        } else {
            ui.icon(IconName::Archive)
                .size(14)
                .text_color(t.muted_foreground)
                .tooltip(t!("history-only"));
        }
    });
    action
}

fn chat_row(app: &CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) -> bool {
    let t = ui.theme();
    let active = app.selected_task_id.as_ref() == Some(&task.id);
    let project = app
        .projects
        .iter()
        .find(|p| Path::new(&p.path) == task.repo_path)
        .map(|p| p.name.as_str())
        .or_else(|| task.repo_path.file_name().and_then(|s| s.to_str()))
        .unwrap_or(&task.project_id);
    let hint = format!(
        "{}\n{} · {}",
        task.title,
        project,
        status_label(&task.status)
    );
    ui.key(task.id.as_str(), |ui| {
        let row = ui.stack().w_fill().items_center().rounded(9);
        let row = if active {
            row.bg(t.foreground.alpha(0.065))
        } else {
            row
        };
        row.children(|ui| {
            let clicked = ui
                .button("")
                .w_fill()
                .ghost()
                .aria_label(t!("open-chat", title = &task.title, id = &task.id))
                .aria_description(&hint)
                .tooltip(hint)
                .clicked();
            ui.row()
                .w_fill()
                .pl(28)
                .pr(9)
                .gap(6)
                .items_center()
                .children(|ui| {
                    ui.text(&task.title)
                        .text_size(14)
                        .w_fill()
                        .truncate()
                        .text_color(if active {
                            t.foreground
                        } else {
                            t.foreground.mix(t.muted_foreground, 0.26)
                        });
                    match task.status {
                        _ if task.status.is_running() => {
                            ui.spinner().size(12);
                        }
                        TaskStatus::AwaitingApproval => {
                            ui.icon(IconName::GitPullRequest)
                                .size(14)
                                .text_color(t.accent);
                        }
                        TaskStatus::Failed { .. } | TaskStatus::Interrupted { .. } => {
                            ui.icon(IconName::Alert).size(14).text_color(t.danger);
                        }
                        TaskStatus::Paused { .. } | TaskStatus::WaitingForDependency { .. } => {
                            ui.icon(IconName::Clock)
                                .size(14)
                                .text_color(t.muted_foreground);
                        }
                        _ => {}
                    }
                });
            clicked
        })
    })
}

fn project_controls(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    if app.show_project_form {
        ui.column().w_fill().gap(8).children(|ui| {
            ui.row().w_fill().gap(6).items_center().children(|ui| {
                ui.text(t!("repo-location")).text_sm().font_medium().muted();
                if app.opening_project {
                    ui.spinner().size(12);
                }
            });
            let submitted = ui
                .text_input(&mut app.repo_path_input)
                .placeholder(t!("repo-path"))
                .small()
                .w_fill()
                .submitted();
            ui.row().w_fill().gap(6).items_center().children(|ui| {
                if ui
                    .button(t!("open-repo"))
                    .disabled(app.opening_project)
                    .icon(IconName::GitBranch)
                    .outline()
                    .w_fill()
                    .small()
                    .clicked()
                    || submitted
                {
                    app.open_repo_from_input();
                }
                if ui
                    .button(t!("choose-folder"))
                    .icon(IconName::FolderOpen)
                    .icon_only()
                    .outline()
                    .small()
                    .tooltip(t!("choose-folder"))
                    .clicked()
                {
                    ui.show_file_dialog(
                        "choose-repo",
                        FileDialog::open_folder().title(t!("pick-git-repo").to_string()),
                    );
                }
            });
            if !app.projects.iter().any(|p| p.is_demo)
                && ui
                    .button(t!("init-demo"))
                    .icon(IconName::Package)
                    .small()
                    .ghost()
                    .w_fill()
                    .clicked()
            {
                let _ = app.init_demo_repo();
            }
        });
    }
    ui.row().w_fill().gap(5).items_center().children(|ui| {
        if let Some(project) = app.selected_project() {
            ui.icon(IconName::FolderOpen)
                .size(15)
                .text_color(t.muted_foreground);
            ui.text(&project.name)
                .text_sm()
                .truncate()
                .w_fill()
                .tooltip(&project.path);
            ui.text(&project.base_branch)
                .text_sm()
                .truncate()
                .muted()
                .tooltip(&project.base_branch);
        }
        let button = ui
            .button(t!("add-project"))
            .icon(if app.show_project_form {
                IconName::Close
            } else {
                IconName::FolderPlus
            })
            .ghost()
            .small()
            .disabled(app.opening_project)
            .tooltip(if app.show_project_form {
                t!("close-project")
            } else {
                t!("add-project")
            });
        let button = if app.selected_project().is_some() {
            button.icon_only()
        } else {
            button.w_fill()
        };
        if button.clicked() {
            app.show_project_form = !app.show_project_form;
            app.repo_path_input.clear();
            app.inline_error = None;
        }
    });
}

fn status_label(status: &TaskStatus) -> Message<'static> {
    match status {
        TaskStatus::Queued => t!("status-queued"),
        TaskStatus::WaitingForDependency { .. } => t!("status-waiting"),
        TaskStatus::CreatingWorktree => t!("status-creating"),
        TaskStatus::WorkerRunning { .. } => t!("status-worker"),
        TaskStatus::ChecksRunning { .. } => t!("status-checks"),
        TaskStatus::ReviewerRunning { .. } => t!("status-reviewer"),
        TaskStatus::Paused { .. } => t!("status-paused"),
        TaskStatus::AwaitingReply => t!("status-reply"),
        TaskStatus::AwaitingApproval => t!("status-awaiting"),
        TaskStatus::Merging => t!("status-merging"),
        TaskStatus::Merged { .. } => t!("status-merged"),
        TaskStatus::Rejected => t!("status-rejected"),
        TaskStatus::Cancelled => t!("status-cancelled"),
        TaskStatus::Failed { .. } => t!("status-failed"),
        TaskStatus::Interrupted { .. } => t!("status-interrupted"),
    }
}

pub fn render_status_badge(ui: &mut Ui<'_>, status: &TaskStatus) {
    let badge = ui.badge(status_label(status));
    match status {
        TaskStatus::Queued
        | TaskStatus::CreatingWorktree
        | TaskStatus::WorkerRunning { .. }
        | TaskStatus::ChecksRunning { .. }
        | TaskStatus::ReviewerRunning { .. }
        | TaskStatus::Merging => {
            badge.primary();
        }
        TaskStatus::AwaitingReply | TaskStatus::WaitingForDependency { .. } => {}
        TaskStatus::Paused { .. }
        | TaskStatus::Interrupted { .. }
        | TaskStatus::AwaitingApproval => {
            badge.warning();
        }
        TaskStatus::Merged { .. } => {
            badge.success();
        }
        TaskStatus::Rejected | TaskStatus::Cancelled | TaskStatus::Failed { .. } => {
            badge.danger();
        }
    }
}
