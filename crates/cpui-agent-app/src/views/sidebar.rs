use cpui::{IconName, Ui};
use cpui_agent_orchestrator::{TaskRecord, TaskStatus};

use crate::app::{CpuiAgentApp, SessionFilter, tinted};

pub fn render_sidebar(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();

    ui.column().fill().p(12).gap(12).bg(t.muted).children(|ui| {
        // Project section with optional multi-project switcher
        ui.column().w_fill().gap(6).children(|ui| {
            ui.text("PROJECT").text_sm().font_semibold().muted();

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
            }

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

        // Sessions search and status filters
        ui.row()
            .w_fill()
            .items_center()
            .justify_between()
            .children(|ui| {
                ui.text("SESSIONS").text_sm().font_semibold().muted();
                ui.badge(format!("{}", app.tasks.len()));
            });

        ui.text_input(&mut app.session_search)
            .placeholder("Filter sessions...")
            .icon(IconName::Search)
            .clearable()
            .w_fill()
            .small();

        let mut filter = app.session_filter;
        ui.segmented(&mut filter).small().w_fill().children(|s| {
            s.item(SessionFilter::All, "All");
            s.item(SessionFilter::Active, "Active");
            s.item(SessionFilter::Review, "Review");
            s.item(SessionFilter::Done, "Done");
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
                    "No sessions yet. Start a task or launch the demo fleet."
                } else {
                    "No sessions match the current filter."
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
                            .gap(4)
                            .children(|ui| {
                                ui.text(branch_label).text_sm().mono().muted().truncate();
                                ui.row().gap(4).items_center().children(|ui| {
                                    if let Some(dep) = &task.depends_on {
                                        ui.badge(format!("after {dep}"));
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
    match status {
        TaskStatus::Queued | TaskStatus::CreatingWorktree => {
            ui.badge(status.label()).primary();
        }
        TaskStatus::WaitingForDependency { .. } => {
            ui.badge(status.label());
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
