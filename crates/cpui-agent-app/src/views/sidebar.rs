use cpui::{IconName, Ui};
use cpui_agent_orchestrator::TaskStatus;

use crate::app::{tinted, CpuiAgentApp};

pub fn render_sidebar(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let has_project = app.selected_project().is_some();

    ui.column()
        .fill()
        .p(12)
        .gap(12)
        .bg(t.muted)
        .children(|ui| {
            // Project section
            ui.column().w_fill().gap(6).children(|ui| {
                ui.text("PROJECT").text_sm().font_semibold().muted();
                ui.text_input(&mut app.repo_path_input)
                    .placeholder("/path/to/git/repo")
                    .w_fill()
                    .small();
                ui.row().w_fill().gap(6).children(|ui| {
                    if ui.button("Open Repo").outline().small().clicked() {
                        app.open_repo_from_input();
                    }
                    if ui
                        .button("Init Demo Repo")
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

            // New Task Composer
            ui.column().w_fill().gap(6).children(|ui| {
                ui.text("NEW TASK").text_sm().font_semibold().muted();
                ui.text_input(&mut app.task_title_input)
                    .placeholder("Task title")
                    .w_fill()
                    .small();
                ui.text_input(&mut app.check_command_input)
                    .placeholder("Check command")
                    .mono()
                    .w_fill()
                    .small();
                let start_disabled = !has_project || app.task_title_input.trim().is_empty();
                if ui
                    .button("Start Task")
                    .icon(IconName::Play)
                    .primary()
                    .small()
                    .w_fill()
                    .disabled(start_disabled)
                    .clicked()
                {
                    let _ = app.start_task_from_composer();
                }
            });

            ui.separator();

            // Sessions list
            ui.row().w_fill().items_center().justify_between().children(|ui| {
                ui.text("SESSIONS").text_sm().font_semibold().muted();
                ui.badge(format!("{}", app.tasks.len()));
            });

            let selected_id = app.selected_task_id.clone();
            let tasks_snapshot = app.tasks.clone();
            let mut clicked_id: Option<String> = None;

            ui.scroll().fill().gap(6).children(|ui| {
                if tasks_snapshot.is_empty() {
                    ui.text("No sessions yet. Start a task or run the demo MVP.")
                        .text_sm()
                        .muted();
                    return;
                }

                for task in tasks_snapshot.iter().rev() {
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
                        .unwrap_or_else(|| "pending branch".to_string());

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
                                .gap(6)
                                .children(|ui| {
                                    ui.text(branch_label)
                                        .text_sm()
                                        .mono()
                                        .muted()
                                        .truncate();
                                    if task.attempt > 0 {
                                        ui.badge(format!("Attempt {}/{}", task.attempt, task.max_attempts));
                                    }
                                });
                        });
                        if resp.clicked() {
                            clicked_id = Some(task.id.clone());
                        }
                    });
                }
            });

            if let Some(id) = clicked_id {
                app.selected_task_id = Some(id);
            }
        });
}

pub fn render_status_badge(ui: &mut Ui<'_>, status: &TaskStatus) {
    match status {
        TaskStatus::Queued | TaskStatus::CreatingWorktree => {
            ui.badge(status.label()).primary();
        }
        TaskStatus::WorkerRunning { .. }
        | TaskStatus::ChecksRunning { .. }
        | TaskStatus::ReviewerRunning { .. }
        | TaskStatus::Merging => {
            ui.badge(status.label()).primary();
        }
        TaskStatus::Paused { .. } | TaskStatus::Interrupted { .. } => {
            ui.badge(status.label()).warning();
        }
        TaskStatus::AwaitingApproval => {
            ui.badge(status.label()).warning();
        }
        TaskStatus::Merged { .. } => {
            ui.badge(status.label()).success();
        }
        TaskStatus::Rejected | TaskStatus::Cancelled | TaskStatus::Failed { .. } => {
            ui.badge(status.label()).danger();
        }
    }
}
