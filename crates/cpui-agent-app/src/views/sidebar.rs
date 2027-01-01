use cpui::{IconName, Ui, t};
use cpui_agent_orchestrator::{TaskRecord, TaskStatus};

use crate::app::{CpuiAgentApp, SessionFilter, tinted};

pub fn render_sidebar(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();

    ui.column().fill().p(12).gap(12).bg(t.muted).children(|ui| {
        // Project section with optional multi-project switcher
        ui.column().w_fill().gap(6).children(|ui| {
            ui.text(t!("project")).text_sm().font_semibold().muted();

            if app.projects.len() > 1 {
                let project_opts: Vec<(String, String)> = app
                    .projects
                    .iter()
                    .map(|p| (p.id.clone(), format!("{} ({})", p.name, p.base_branch)))
                    .collect();
                let mut selected_proj = app
                    .selected_project_id
                    .clone()
                    .unwrap_or_else(|| project_opts[0].0.clone());
                if ui
                    .select(&mut selected_proj, &project_opts)
                    .w_fill()
                    .small()
                    .changed()
                {
                    app.select_project(&selected_proj);
                }
            } else if let Some(project) = app.selected_project() {
                ui.text(format!("{} ({})", project.name, project.base_branch))
                    .text_sm()
                    .truncate()
                    .w_fill();
            }

            ui.text_input(&mut app.repo_path_input)
                .placeholder(t!("repo-path"))
                .w_fill()
                .small();
            ui.row().w_fill().flex_wrap().gap(6).children(|ui| {
                if ui.button(t!("open-repo")).outline().small().clicked() {
                    app.open_repo_from_input();
                }
                if ui
                    .button(t!("init-demo"))
                    .icon(IconName::FolderOpen)
                    .small()
                    .clicked()
                {
                    let _ = app.init_demo_repo();
                }
            });
        });

        if let Some(err) = &app.inline_error {
            ui.alert(err.clone()).danger();
        }

        ui.separator();

        // Sessions search and status filters
        ui.row()
            .w_fill()
            .items_center()
            .justify_between()
            .children(|ui| {
                ui.text(t!("sessions")).text_sm().font_semibold().muted();
                ui.badge(format!("{}", app.tasks.len()));
            });

        ui.text_input(&mut app.session_search)
            .placeholder(t!("filter-sessions"))
            .icon(IconName::Search)
            .clearable()
            .w_fill()
            .small();

        let mut filter = app.session_filter;
        ui.segmented(&mut filter).small().w_fill().children(|s| {
            s.item(SessionFilter::All, t!("all"));
            s.item(SessionFilter::Active, t!("active"));
            s.item(SessionFilter::Review, t!("review"));
            s.item(SessionFilter::Done, t!("done"));
        });
        app.session_filter = filter;

        let selected_id = app.selected_task_id.clone();
        let search_lower = app.session_search.trim().to_lowercase();
        let tasks_snapshot: Vec<TaskRecord> = app
            .tasks
            .iter()
            .rev()
            .filter(|task| matches_filter(task, app.session_filter, &search_lower))
            .cloned()
            .collect();
        let mut clicked_id: Option<String> = None;

        ui.scroll().fill().gap(6).children(|ui| {
            if tasks_snapshot.is_empty() {
                ui.text(if app.tasks.is_empty() {
                    t!("no-sessions")
                } else {
                    t!("no-matching-sessions")
                })
                .text_sm()
                .muted();
                return;
            }

            for task in &tasks_snapshot {
                let is_selected = selected_id.as_deref() == Some(task.id.as_str());
                let bg = if is_selected {
                    tinted(t.surface, t.accent, 0.10)
                } else {
                    t.surface
                };
                let border = if is_selected { t.accent } else { t.border };
                let branch_label = task
                    .worktree
                    .as_ref()
                    .map(|w| w.branch_name.clone())
                    .unwrap_or_else(|| t!("pending-branch").to_string());

                ui.key(task.id.as_str(), |ui| {
                    let card = ui
                        .column()
                        .w_fill()
                        .p(10)
                        .gap(6)
                        .bg(bg)
                        .border(1, border)
                        .rounded_md()
                        .hover(|s| s.bg(tinted(t.surface, t.accent, 0.06)));
                    let (_, resp) = card.children_with_response(|ui| {
                        ui.row()
                            .w_fill()
                            .items_center()
                            .justify_between()
                            .gap(6)
                            .children(|ui| {
                                ui.text(task.id.as_str()).text_sm().mono().muted();
                                render_status_badge(ui, &task.status);
                            });
                        ui.text(task.title.as_str())
                            .text_sm()
                            .font_semibold()
                            .truncate()
                            .w_fill();
                        ui.row()
                            .w_fill()
                            .items_center()
                            .justify_between()
                            .gap(4)
                            .children(|ui| {
                                ui.text(branch_label).text_sm().mono().muted().truncate();
                                ui.row().gap(4).items_center().children(|ui| {
                                    if let Some(dep) = &task.depends_on {
                                        ui.badge(t!("after-task", id = dep));
                                    }
                                    if task.attempt > 0 {
                                        ui.badge(format!(
                                            "#{}/{}",
                                            task.attempt, task.max_attempts
                                        ));
                                    }
                                });
                            });
                    });
                    if resp.clicked() {
                        clicked_id = Some(task.id.clone());
                    }
                });
            }
        });

        if let Some(id) = clicked_id {
            app.select_task(id);
        }
    });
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
