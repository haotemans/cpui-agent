use cpui::{IconName, Ui, t};
use cpui_agent_orchestrator::{FleetSummary, TaskRecord, TaskStatus};

use crate::app::{CONCURRENCY_OPTIONS, CpuiAgentApp, PendingToast, tinted};
use crate::i18n::choices;
use crate::views::sidebar::render_status_badge;
use cpui_agent_runtime::NativeStance;

pub fn render_board(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let summary = FleetSummary::from_tasks(&app.tasks);

    ui.column()
        .fill()
        .p(16)
        .gap(12)
        .bg(t.background)
        .children(|ui| {
            render_fleet_controls(app, ui, &summary);
            render_task_launcher(app, ui);

            if app.tasks.is_empty() {
                ui.column()
                    .fill()
                    .items_center()
                    .justify_center()
                    .p(24)
                    .bg(t.surface)
                    .border(1, t.border)
                    .rounded_lg()
                    .children(|ui| {
                        ui.empty(t!("board-empty"))
                            .icon(IconName::Layers)
                            .description(t!("board-help"))
                            .children(|ui| {
                                if ui
                                    .button(t!("run-demo"))
                                    .icon(IconName::Play)
                                    .primary()
                                    .clicked()
                                {
                                    let _ = app.run_demo_mvp();
                                }
                            });
                    });
                return;
            }

            let active_tasks: Vec<TaskRecord> = app
                .tasks
                .iter()
                .filter(|task| {
                    task.status.is_active() || matches!(task.status, TaskStatus::Merging)
                })
                .cloned()
                .collect();
            let review_tasks: Vec<TaskRecord> = app
                .tasks
                .iter()
                .filter(|task| task.status == TaskStatus::AwaitingApproval)
                .cloned()
                .collect();
            let done_tasks: Vec<TaskRecord> = app
                .tasks
                .iter()
                .rev()
                .filter(|task| task.status.is_terminal())
                .cloned()
                .collect();

            ui.row().fill().items_stretch().gap(12).children(|ui| {
                render_lane(
                    app,
                    ui,
                    t!("lane-active"),
                    active_tasks.len(),
                    &active_tasks,
                    LaneKind::Active,
                );
                render_lane(
                    app,
                    ui,
                    t!("lane-review"),
                    review_tasks.len(),
                    &review_tasks,
                    LaneKind::Review,
                );
                render_lane(
                    app,
                    ui,
                    t!("lane-history"),
                    done_tasks.len(),
                    &done_tasks,
                    LaneKind::Done,
                );
            });
        });
}

fn render_fleet_controls(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, summary: &FleetSummary) {
    let t = ui.theme();
    ui.row()
        .w_fill()
        .px(14)
        .py(10)
        .gap(10)
        .items_center()
        .flex_wrap()
        .bg(t.surface)
        .border(1, t.border)
        .rounded_lg()
        .children(|ui| {
            ui.text(t!("fleet")).text_sm().font_semibold().muted();
            ui.badge(t!("count-running", count = summary.running))
                .primary();
            ui.badge(t!("count-queued", count = summary.queued + summary.waiting));
            ui.badge(t!("count-review", count = summary.awaiting_approval))
                .warning();
            ui.badge(t!("count-merged", count = summary.merged))
                .success();

            ui.spacer();

            ui.text(t!("max-parallel")).text_sm().muted();
            let mut max_c = app.max_concurrency.clamp(1, 4);
            if ui
                .select(&mut max_c, &choices(CONCURRENCY_OPTIONS))
                .w(112)
                .small()
                .changed()
            {
                app.max_concurrency = max_c;
                app.orchestrator.set_max_concurrency(max_c);
                app.sync_meta();
            }

            if ui
                .button(t!("pause-all"))
                .icon(IconName::Pause)
                .outline()
                .small()
                .disabled(summary.running == 0)
                .clicked()
            {
                let count = app.orchestrator.pause_all();
                app.pending_toasts.push(PendingToast {
                    message: t!("paused-count", count = count).to_string(),
                    is_error: false,
                });
            }

            if ui
                .button(t!("resume-all"))
                .icon(IconName::Play)
                .outline()
                .small()
                .disabled(summary.paused == 0)
                .clicked()
            {
                let count = app.orchestrator.resume_all();
                app.pending_toasts.push(PendingToast {
                    message: t!("resumed-count", count = count).to_string(),
                    is_error: false,
                });
            }

            if ui
                .button(t!("launch-fleet"))
                .icon(IconName::Layers)
                .primary()
                .small()
                .clicked()
            {
                let _ = app.launch_demo_fleet();
            }
        });
}

fn render_task_launcher(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let has_project = app.selected_project().is_some();

    let adapter_opts: Vec<(String, String)> = app
        .adapter_infos
        .iter()
        .map(|a| {
            let label = match a.id.as_str() {
                "scripted-mvp" => t!("adapter-mvp").to_string(),
                "scripted-fast" => t!("adapter-fast").to_string(),
                "native-agent" => match app.native_agent_config.stance {
                    NativeStance::LeadAdvisor => t!("adapter-advisor").to_string(),
                    NativeStance::Deputy => t!("adapter-deputy").to_string(),
                },
                _ => a.display_name.clone(),
            };
            (a.id.clone(), label)
        })
        .collect();

    let mut dep_opts: Vec<(Option<String>, String)> =
        vec![(None, t!("dependency-none").to_string())];
    for task in app.tasks.iter().rev() {
        let short: String = task.title.chars().take(24).collect();
        dep_opts.push((
            Some(task.id.clone()),
            t!("dependency-label", id = &task.id, title = short).to_string(),
        ));
    }

    ui.column()
        .w_fill()
        .p(12)
        .gap(8)
        .bg(t.surface)
        .border(1, t.border)
        .rounded_lg()
        .children(|ui| {
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                ui.text_input(&mut app.task_title_input)
                    .placeholder(t!("task-title"))
                    .w_fill()
                    .small();
                ui.text_input(&mut app.check_command_input)
                    .placeholder(t!("check-command"))
                    .mono()
                    .w_fill()
                    .small();
            });

            ui.row()
                .w_fill()
                .gap(8)
                .items_center()
                .flex_wrap()
                .children(|ui| {
                    ui.text(t!("worker")).text_sm().muted();
                    ui.select(&mut app.selected_worker_adapter, &adapter_opts)
                        .w(210)
                        .small();

                    ui.text(t!("reviewer")).text_sm().muted();
                    ui.select(&mut app.selected_reviewer_adapter, &adapter_opts)
                        .w(210)
                        .small();

                    ui.text(t!("depends")).text_sm().muted();
                    ui.select(&mut app.selected_dependency_task, &dep_opts)
                        .w(190)
                        .small();

                    ui.spacer();

                    let disabled = !has_project || app.task_title_input.trim().is_empty();
                    if ui
                        .button(t!("start-task"))
                        .icon(IconName::Play)
                        .primary()
                        .small()
                        .disabled(disabled)
                        .clicked()
                    {
                        let _ = app.start_task_from_composer();
                    }
                });
        });
}

#[derive(Clone, Copy)]
enum LaneKind {
    Active,
    Review,
    Done,
}

fn render_lane(
    app: &mut CpuiAgentApp,
    ui: &mut Ui<'_>,
    title: impl std::fmt::Display,
    count: usize,
    tasks: &[TaskRecord],
    kind: LaneKind,
) {
    let t = ui.theme();
    let header_tint = match kind {
        LaneKind::Active => t.accent,
        LaneKind::Review => t.warning,
        LaneKind::Done => t.success,
    };

    ui.column()
        .fill()
        .bg(t.muted)
        .border(1, t.border)
        .rounded_lg()
        .children(|ui| {
            ui.row()
                .w_fill()
                .px(12)
                .py(10)
                .items_center()
                .justify_between()
                .bg(tinted(t.surface, header_tint, 0.08))
                .rounded_t(8)
                .children(|ui| {
                    ui.text(title).text_sm().font_semibold();
                    ui.badge(format!("{count}"));
                });
            ui.separator();

            ui.scroll().fill().p(10).gap(8).children(|ui| {
                if tasks.is_empty() {
                    ui.text(t!("lane-empty")).text_sm().muted();
                    return;
                }

                for task in tasks {
                    ui.key(task.id.as_str(), |ui| {
                        render_kanban_card(app, ui, task, kind);
                    });
                }
            });
        });
}

fn render_kanban_card(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord, kind: LaneKind) {
    let t = ui.theme();
    let border = match kind {
        LaneKind::Review => t.warning,
        _ => t.border,
    };

    ui.column()
        .w_fill()
        .p(12)
        .gap(8)
        .bg(t.surface)
        .border(1, border)
        .rounded_md()
        .children(|ui| {
            ui.row()
                .w_fill()
                .items_center()
                .justify_between()
                .gap(6)
                .children(|ui| {
                    ui.row().gap(6).items_center().children(|ui| {
                        if task.status.is_running() {
                            ui.spinner().size(12);
                        }
                        ui.text(format!("#{}", task.id)).text_sm().mono().muted();
                    });
                    render_status_badge(ui, &task.status);
                });

            ui.text(task.title.as_str())
                .text_sm()
                .font_semibold()
                .w_fill();

            ui.row().w_fill().flex_wrap().gap(4).children(|ui| {
                ui.badge(t!("worker-short", adapter = &task.worker_adapter_id));
                ui.badge(t!("reviewer-short", adapter = &task.reviewer_adapter_id));
                if let Some(dep) = &task.depends_on {
                    ui.badge(t!("after-task", id = dep)).warning();
                }
                if task.attempt > 0 {
                    ui.badge(t!(
                        "card-attempt",
                        attempt = task.attempt,
                        max = task.max_attempts
                    ));
                }
                if !task.diff.files.is_empty() {
                    ui.badge(format!(
                        "+{} -{}",
                        task.diff.total_additions, task.diff.total_deletions
                    ));
                }
            });

            if matches!(kind, LaneKind::Review)
                && let Some(summary) = &task.review_summary
            {
                ui.text(crate::i18n::review_summary(task, summary))
                    .text_sm()
                    .muted();
            }

            if let TaskStatus::Merged { merge_commit } = &task.status {
                let short: String = merge_commit.chars().take(10).collect();
                ui.text(t!("card-merge", commit = short))
                    .text_sm()
                    .mono()
                    .muted();
            }

            ui.row()
                .w_fill()
                .gap(6)
                .items_center()
                .flex_wrap()
                .children(|ui| {
                    if ui
                        .button(t!("inspect-task", id = &task.id))
                        .outline()
                        .small()
                        .clicked()
                    {
                        app.select_task(task.id.clone());
                    }

                    if matches!(kind, LaneKind::Review)
                        && ui
                            .button(t!("approve-task", id = &task.id))
                            .icon(IconName::GitMerge)
                            .primary()
                            .small()
                            .clicked()
                        && let Err(err) = app.orchestrator.approve_and_merge(&task.id)
                    {
                        app.pending_toasts.push(PendingToast {
                            message: crate::i18n::task_error(err),
                            is_error: true,
                        });
                    }

                    if matches!(task.status, TaskStatus::Interrupted { .. })
                        && ui
                            .button(t!("resume-task", id = &task.id))
                            .icon(IconName::Play)
                            .primary()
                            .small()
                            .clicked()
                        && let Err(err) = app.orchestrator.resume_interrupted_task(&task.id)
                    {
                        app.pending_toasts.push(PendingToast {
                            message: crate::i18n::task_error(err),
                            is_error: true,
                        });
                    }
                });
        });
}
