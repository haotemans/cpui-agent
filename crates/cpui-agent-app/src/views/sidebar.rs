use cpui::{FileDialog, IconName, Ui, t};
use cpui_agent_orchestrator::{TaskRecord, TaskStatus};
use cpui_agent_persistence::PersistedProject;

use crate::app::{CpuiAgentApp, SessionFilter, tinted};

enum Selection {
    Project(String),
    Thread(String),
    Fold(String),
}

pub fn render_sidebar(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let mut selected = None;
    ui.column()
        .fill()
        .p(12)
        .gap(12)
        .bg(tinted(t.surface, t.muted, 0.72))
        .children(|ui| {
            ui.row().w_fill().gap(6).items_center().children(|ui| {
                if ui
                    .button(t!("new-thread"))
                    .icon(IconName::Plus)
                    .w_fill()
                    .primary()
                    .clicked()
                {
                    app.new_thread();
                }
                if ui
                    .button(t!("add-project"))
                    .disabled(app.opening_project)
                    .icon(IconName::FolderPlus)
                    .icon_only()
                    .outline()
                    .tooltip(t!("add-project"))
                    .clicked()
                {
                    if app.projects.is_empty() {
                        ui.show_file_dialog(
                            "choose-repo",
                            FileDialog::open_folder().title(t!("pick-git-repo").to_string()),
                        );
                    } else {
                        app.show_project_form = !app.show_project_form;
                        app.repo_path_input.clear();
                        app.inline_error = None;
                    }
                }
            });

            if app.projects.is_empty() || app.show_project_form {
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
            if let Some(error) = &app.inline_error {
                ui.alert(error).danger();
            }

            ui.row().w_fill().gap(6).items_center().children(|ui| {
                ui.text_input(&mut app.session_search)
                    .icon(IconName::Search)
                    .placeholder(t!("search-chats"))
                    .clearable()
                    .w_fill()
                    .small();
                let filter = ui
                    .button(t!("filter-chats"))
                    .icon(IconName::Filter)
                    .small()
                    .icon_only()
                    .tooltip(t!("filter-chats"));
                let filter = if app.session_filter == SessionFilter::All {
                    filter.ghost()
                } else {
                    filter.primary()
                };
                if filter.clicked() {
                    app.show_session_filter = !app.show_session_filter;
                }
            });

            if app.show_session_filter {
                ui.select(
                    &mut app.session_filter,
                    &[
                        (SessionFilter::All, t!("all")),
                        (SessionFilter::Active, t!("active")),
                        (SessionFilter::Review, t!("review")),
                        (SessionFilter::Done, t!("done")),
                    ],
                )
                .w_fill()
                .small();
            }
            ui.row()
                .w_fill()
                .items_center()
                .justify_between()
                .children(|ui| {
                    ui.text(t!("projects")).font_semibold().text_sm().muted();
                    ui.text(app.projects.len()).text_sm().muted();
                });

            let query = app.session_search.trim().to_lowercase();
            let mut matches = 0;
            let filtering = !query.is_empty() || app.session_filter != SessionFilter::All;
            ui.scroll().fill().gap(8).children(|ui| {
                for project in &app.projects {
                    let threads: Vec<_> = app
                        .tasks
                        .iter()
                        .rev()
                        .filter(|task| in_project(task, project))
                        .filter(|task| matches_filter(task, app.session_filter, &query))
                        .collect();
                    if filtering && threads.is_empty() {
                        continue;
                    }
                    matches += threads.len();
                    let collapsed = !filtering && app.collapsed_projects.contains(&project.id);
                    let current = Some(&project.id) == app.selected_project_id.as_ref();
                    ui.key(project.id.as_str(), |ui| {
                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.row().w_fill().gap(5).items_center().children(|ui| {
                                let (_, row) =
                                    ui.row()
                                        .w_fill()
                                        .items_center()
                                        .gap(6)
                                        .py(5)
                                        .rounded_md()
                                        .hover(|s| s.bg(t.muted))
                                        .children_with_response(|ui| {
                                            ui.icon(if collapsed {
                                                IconName::ChevronRight
                                            } else {
                                                IconName::ChevronDown
                                            })
                                            .size(12)
                                            .text_color(t.muted_foreground);
                                            ui.icon(if current {
                                                IconName::FolderOpen
                                            } else {
                                                IconName::Folder
                                            })
                                            .size(15)
                                            .text_color(if current {
                                                t.accent
                                            } else {
                                                t.muted_foreground
                                            });
                                            ui.text(&project.name)
                                                .text_sm()
                                                .font_semibold()
                                                .truncate()
                                                .w_fill();
                                        });
                                ui.tooltip(&row, &project.path);
                                if row.clicked() {
                                    selected = Some(Selection::Fold(project.id.clone()));
                                }
                                if ui
                                    .button(t!("new-project-chat", name = &project.name))
                                    .icon(IconName::Plus)
                                    .icon_only()
                                    .ghost()
                                    .small()
                                    .tooltip(t!("new-project-chat", name = &project.name))
                                    .clicked()
                                {
                                    selected = Some(Selection::Project(project.id.clone()));
                                }
                            });
                            if collapsed {
                                return;
                            }
                            if threads.is_empty() {
                                ui.text(t!("no-threads")).text_sm().muted();
                            }
                            for task in threads {
                                if thread_row(
                                    ui,
                                    task,
                                    app.selected_task_id.as_ref() == Some(&task.id),
                                ) {
                                    selected = Some(Selection::Thread(task.id.clone()));
                                }
                            }
                        });
                    });
                }
                // Old tasks may still exist after a repository was moved or removed.
                for task in app
                    .tasks
                    .iter()
                    .rev()
                    .filter(|task| !app.projects.iter().any(|p| in_project(task, p)))
                    .filter(|task| matches_filter(task, app.session_filter, &query))
                {
                    matches += 1;
                    if thread_row(ui, task, app.selected_task_id.as_ref() == Some(&task.id)) {
                        selected = Some(Selection::Thread(task.id.clone()));
                    }
                }
                if matches == 0 && (filtering || app.projects.is_empty()) {
                    ui.text(if filtering {
                        t!("no-matching-sessions")
                    } else {
                        t!("start-with-repo")
                    })
                    .text_sm()
                    .muted()
                    .w_fill();
                }
            });

            if let Some(project) = app.selected_project() {
                ui.separator();
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    ui.icon(IconName::GitBranch)
                        .size(14)
                        .text_color(t.muted_foreground);
                    ui.text(&project.base_branch)
                        .mono()
                        .text_sm()
                        .truncate()
                        .w_fill()
                        .muted();
                    ui.text(&project.name).text_sm().truncate().muted();
                });
            }
        });
    match selected {
        Some(Selection::Project(id)) => {
            app.select_project(&id);
            app.collapsed_projects.remove(&id);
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

fn in_project(task: &TaskRecord, project: &PersistedProject) -> bool {
    task.repo_path == std::path::Path::new(&project.path)
}

fn thread_row(ui: &mut Ui<'_>, task: &TaskRecord, selected: bool) -> bool {
    let t = ui.theme();
    ui.key(task.id.as_str(), |ui| {
        let color = if selected {
            tinted(t.surface, t.accent, 0.10)
        } else {
            tinted(t.surface, t.muted, 0.72)
        };
        let (_, row) = ui
            .column()
            .w_fill()
            .gap(5)
            .px(9)
            .py(8)
            .bg(color)
            .rounded_md()
            .hover(|s| s.bg(tinted(color, t.accent, 0.07)))
            .children_with_response(|ui| {
                ui.row().w_fill().gap(6).items_center().children(|ui| {
                    if task.status.is_running() {
                        ui.spinner().size(12);
                    } else {
                        ui.icon(IconName::MessageSquare)
                            .size(13)
                            .text_color(if selected {
                                t.accent
                            } else {
                                t.muted_foreground
                            });
                    }
                    ui.text(&task.title)
                        .font_medium()
                        .text_sm()
                        .truncate()
                        .w_fill();
                });
                ui.row()
                    .w_fill()
                    .gap(4)
                    .items_center()
                    .justify_between()
                    .children(|ui| {
                        ui.text(&task.id).text_size(11).mono().muted();
                        render_status_badge(ui, &task.status);
                    });
            });
        ui.tooltip(&row, &task.title);
        row.clicked()
    })
}

fn matches_filter(task: &TaskRecord, filter: SessionFilter, search_lower: &str) -> bool {
    let status_ok = match filter {
        SessionFilter::All => true,
        SessionFilter::Active => task.status.is_active(),
        SessionFilter::Review => task.status == TaskStatus::AwaitingApproval,
        SessionFilter::Done => task.status.is_terminal(),
    };
    if !status_ok {
        return false;
    }
    if search_lower.is_empty() {
        return true;
    }
    task.id.to_lowercase().contains(search_lower)
        || task.title.to_lowercase().contains(search_lower)
        || task
            .worktree
            .as_ref()
            .is_some_and(|w| w.branch_name.to_lowercase().contains(search_lower))
}

pub fn render_status_badge(ui: &mut Ui<'_>, status: &TaskStatus) {
    let label = match status {
        TaskStatus::Queued => t!("status-queued"),
        TaskStatus::WaitingForDependency { .. } => t!("status-waiting"),
        TaskStatus::CreatingWorktree => t!("status-creating"),
        TaskStatus::WorkerRunning { .. } => t!("status-worker"),
        TaskStatus::ChecksRunning { .. } => t!("status-checks"),
        TaskStatus::ReviewerRunning { .. } => t!("status-reviewer"),
        TaskStatus::Paused { .. } => t!("status-paused"),
        TaskStatus::AwaitingApproval => t!("status-awaiting"),
        TaskStatus::Merging => t!("status-merging"),
        TaskStatus::Merged { .. } => t!("status-merged"),
        TaskStatus::Rejected => t!("status-rejected"),
        TaskStatus::Cancelled => t!("status-cancelled"),
        TaskStatus::Failed { .. } => t!("status-failed"),
        TaskStatus::Interrupted { .. } => t!("status-interrupted"),
    };
    let badge = ui.badge(label);
    match status {
        TaskStatus::Queued
        | TaskStatus::CreatingWorktree
        | TaskStatus::WorkerRunning { .. }
        | TaskStatus::ChecksRunning { .. }
        | TaskStatus::ReviewerRunning { .. }
        | TaskStatus::Merging => {
            badge.primary();
        }
        TaskStatus::WaitingForDependency { .. } => {}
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
