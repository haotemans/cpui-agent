use cpui::{IconName, Ui, t};
use cpui_agent_orchestrator::{TaskRecord, TimelineKind};

use crate::app::{CpuiAgentApp, DETAIL_TABS, DetailTab, TimelineFilter};
use crate::i18n::choices;
use crate::views::{chat, patch, terminal};

pub fn render_workspace(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    app.sync_terminal_context();
    if !app.dock.open {
        render_upper(app, ui);
        return;
    }
    if app.dock.expanded {
        terminal::render(app, ui);
        return;
    }
    let mut height = app.dock.height;
    ui.column().fill().children(|ui| {
        ui.resizable(&mut height)
            .vertical()
            .size_second()
            .min(170)
            .max(780)
            .min_rest(315)
            .first(|ui| render_upper(app, ui))
            .second(|ui| terminal::render(app, ui));
    });
    app.dock.height = height;
}

fn render_upper(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    // Use the same snapshot in the conversation and its inspector for this frame.
    let task = app.selected_task().cloned();
    if !app.inspector_open {
        chat::render_chat(app, ui, task.as_ref());
        return;
    }
    let mut width = app.inspector_width;
    ui.column().fill().children(|ui| {
        ui.resizable(&mut width)
            .size_second()
            .min(306)
            .max(840)
            .min_rest(388)
            .first(|ui| chat::render_chat(app, ui, task.as_ref()))
            .second(|ui| render_inspector(app, ui, task.as_ref()));
    });
    app.inspector_width = width;
}

fn render_inspector(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: Option<&TaskRecord>) {
    let t = ui.theme();
    ui.column().fill().bg(t.surface).children(|ui| {
        ui.row()
            .w_fill()
            .px(10)
            .h(44)
            .items_center()
            .children(|ui| {
                ui.tabs(&mut app.active_tab, &choices(DETAIL_TABS)).line();
            });
        ui.separator();
        let Some(task) = task else {
            let (icon, title, description) = match app.active_tab {
                DetailTab::Checks => (IconName::SquareCheck, t!("checks"), t!("pane-checks-empty")),
                DetailTab::Workspace => (IconName::FileText, t!("pane-info"), t!("pane-select")),
                _ => (IconName::FileDiff, t!("pane-empty"), t!("pane-empty-help")),
            };
            ui.column()
                .fill()
                .items_center()
                .justify_center()
                .p(24)
                .gap(8)
                .children(|ui| {
                    ui.icon(icon).size(26).text_color(t.muted_foreground);
                    ui.text(title).font_medium();
                    ui.text(description)
                        .text_sm()
                        .muted()
                        .w_fill()
                        .text_align(cpui::Align::Center);
                });
            return;
        };
        ui.key(task.id.as_str(), |ui| match app.active_tab {
            DetailTab::DiffReview => patch::render_diff_review(app, ui, task),
            DetailTab::Checks => render_checks(ui, task),
            DetailTab::Workspace => render_workspace_info(ui, task),
        });
    });
}

pub(super) fn render_timeline(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    let native = task.worker_adapter_id == cpui_agent_runtime::NATIVE_AGENT_ID;
    let has_review = task.timeline.iter().any(|entry| {
        matches!(
            entry.kind,
            TimelineKind::ReviewerMessage | TimelineKind::ReviewVerdict
        )
    });
    let mut filter = app.timeline_filter;
    if !has_review && filter == TimelineFilter::Reviewer {
        filter = TimelineFilter::All;
    }
    ui.segmented(&mut filter).small().w_fill().children(|s| {
        s.item(TimelineFilter::All, t!("all"));
        s.item(
            TimelineFilter::Worker,
            if native {
                t!("app-title")
            } else {
                t!("worker")
            },
        );
        s.item(TimelineFilter::Tools, t!("tools"));
        s.item(TimelineFilter::Checks, t!("checks"));
        if has_review {
            s.item(TimelineFilter::Reviewer, t!("reviewer"));
        }
        s.item(TimelineFilter::Approval, t!("approval"));
    });
    app.timeline_filter = filter;

    ui.scroll().fill().gap(8).children(|ui| {
        let filtered: Vec<_> = task
            .timeline
            .iter()
            .filter(|entry| match filter {
                TimelineFilter::All => true,
                TimelineFilter::Worker => entry.kind == TimelineKind::WorkerMessage,
                TimelineFilter::Tools => entry.kind == TimelineKind::ToolCall,
                TimelineFilter::Checks => entry.kind == TimelineKind::CheckRun,
                TimelineFilter::Reviewer => matches!(
                    entry.kind,
                    TimelineKind::ReviewerMessage | TimelineKind::ReviewVerdict
                ),
                TimelineFilter::Approval => entry.kind == TimelineKind::Approval,
            })
            .collect();

        if filtered.is_empty() {
            ui.empty(t!("timeline-empty"));
            return;
        }

        for entry in filtered {
            ui.key(entry.id, |ui| {
                ui.column()
                    .w_fill()
                    .p(12)
                    .gap(6)
                    .bg(t.surface)
                    .border(1, t.border)
                    .rounded_md()
                    .children(|ui| {
                        ui.row()
                            .w_fill()
                            .items_center()
                            .flex_wrap()
                            .gap(8)
                            .children(|ui| {
                                let badge = ui.badge(match entry.kind {
                                    TimelineKind::System => t!("event-system"),
                                    TimelineKind::WorkerMessage if native => t!("app-title"),
                                    TimelineKind::WorkerMessage => t!("worker"),
                                    TimelineKind::ReviewerMessage => t!("reviewer"),
                                    TimelineKind::ToolCall => t!("event-tool"),
                                    TimelineKind::CheckRun => t!("checks"),
                                    TimelineKind::ReviewVerdict => t!("event-verdict"),
                                    TimelineKind::Approval => t!("approval"),
                                    TimelineKind::Error => t!("event-error"),
                                });
                                match entry.kind {
                                    TimelineKind::WorkerMessage => badge.primary(),
                                    TimelineKind::ReviewerMessage => badge.warning(),
                                    TimelineKind::ReviewVerdict => {
                                        if entry.passed == Some(true) {
                                            badge.success()
                                        } else {
                                            badge.danger()
                                        }
                                    }
                                    TimelineKind::Approval => {
                                        if entry.passed == Some(false) {
                                            badge.danger()
                                        } else {
                                            badge.success()
                                        }
                                    }
                                    TimelineKind::CheckRun => match entry.passed {
                                        Some(true) => badge.success(),
                                        Some(false) => badge.danger(),
                                        None => badge.primary(),
                                    },
                                    TimelineKind::Error => badge.danger(),
                                    _ => badge,
                                };

                                if entry.attempt > 0 {
                                    ui.badge(t!("timeline-attempt", attempt = entry.attempt));
                                }

                                ui.text(crate::i18n::timeline_title(task, entry))
                                    .font_semibold()
                                    .text_sm();

                                if let Some(passed) = entry.passed {
                                    ui.spacer();
                                    if passed {
                                        ui.badge(t!("pass")).success();
                                    } else {
                                        ui.badge(t!("fail")).danger();
                                    }
                                }
                            });

                        if !entry.detail.trim().is_empty() {
                            ui.text(crate::i18n::timeline_detail(task, entry))
                                .text_sm()
                                .mono()
                                .muted()
                                .selectable();
                        }
                    });
            });
        }
    });
}

pub(super) fn code_width(ui: &Ui<'_>, text: &str) -> f32 {
    let fonts = ui.font_system();
    let font = cpui::Font::mono(12.0);
    text.lines()
        .map(|line| fonts.measure(font, line))
        .fold(0.0, f32::max)
        .ceil()
        + 2.0
}

// Preserve newlines, indentation, long tokens and selection inside a two-axis scroller.
pub(super) fn code_text(ui: &mut Ui<'_>, text: &str) {
    let width = code_width(ui, text);
    ui.text(text)
        .w(width)
        .mono()
        .text_size(12)
        .line_height(18)
        .selectable();
}

pub(super) fn render_output(ui: &mut Ui<'_>, body: &str) {
    let t = ui.theme();
    let height = body.lines().count().clamp(1, 12) as f32 * 18.0 + 20.0;
    ui.scroll()
        .both_axes()
        .h(height)
        .w_fill()
        .p(8)
        .bg(t.muted)
        .rounded_md()
        .children(|ui| {
            code_text(ui, body.trim_end());
        });
}

fn render_checks(ui: &mut Ui<'_>, task: &TaskRecord) {
    ui.scroll().fill().p(10).gap(12).children(|ui| {
        if task.check_runs.is_empty() {
            ui.empty(t!("checks-empty"))
                .icon(IconName::Terminal)
                .description(t!("checks-help"));
            return;
        }

        for run in task.check_runs.iter().rev() {
            ui.key(run.attempt, |ui| {
                ui.column().w_fill().gap(8).children(|ui| {
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(6)
                        .flex_wrap()
                        .children(|ui| {
                            ui.text(t!("check-attempt", attempt = run.attempt))
                                .font_semibold()
                                .text_sm();
                            if run.passed {
                                ui.badge(t!("pass")).success();
                            } else {
                                ui.badge(t!("fail")).danger();
                            }
                            ui.text(t!("exit-code", code = run.exit_code))
                                .text_sm()
                                .muted();
                            ui.text(t!("elapsed", ms = run.duration_ms))
                                .text_sm()
                                .muted();
                            ui.spacer();
                            if ui
                                .button(t!("check-copy", attempt = run.attempt))
                                .icon(IconName::Copy)
                                .icon_only()
                                .small()
                                .ghost()
                                .tooltip(t!("check-copy", attempt = run.attempt))
                                .clicked()
                            {
                                ui.copy_text(format!(
                                    "$ {}\n{}\n{}",
                                    run.command, run.stdout, run.stderr
                                ));
                            }
                        });
                    ui.text(format!("$ {}", run.command))
                        .text_sm()
                        .mono()
                        .muted()
                        .w_fill()
                        .truncate()
                        .tooltip(&run.command);
                    for (stream, body) in [(t!("stdout"), &run.stdout), (t!("stderr"), &run.stderr)]
                    {
                        if body.trim().is_empty() {
                            continue;
                        }
                        ui.text(stream).text_sm().muted();
                        render_output(ui, body);
                    }
                });
                ui.separator();
            });
        }
    });
}

fn render_workspace_info(ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    ui.scroll().fill().children(|ui| {
        ui.column()
            .w_fill()
            .p(16)
            .gap(10)
            .bg(t.surface)
            .children(|ui| {
                let branch = task
                    .worktree
                    .as_ref()
                    .map(|w| w.branch_name.as_str())
                    .unwrap_or("—");
                let wt_path = task
                    .worktree
                    .as_ref()
                    .map(|w| w.worktree_path.display().to_string())
                    .unwrap_or_else(|| "—".to_string());
                let base_commit = task
                    .worktree
                    .as_ref()
                    .map(|w| w.base_commit.as_str())
                    .unwrap_or("—");
                let merge_commit = task.merge_commit.as_deref().unwrap_or("—");

                ui.description_list().vertical().children(|d| {
                    d.item(t!("task-id")).text(&task.id);
                    d.item(t!("repo-location")).text(task.repo_path.display());
                    d.item(t!("base-branch")).text(&task.base_branch);
                    d.item(t!("isolated-branch")).text(branch);
                    d.item(t!("worktree-path")).text(&wt_path);
                    d.item(t!("base-commit")).text(base_commit);
                    d.item(t!("merge-commit")).text(merge_commit);
                    if let Some(id) = &task.depends_on {
                        d.item(t!("depends-on")).text(id);
                    }
                    if !task.check_command.is_empty() {
                        d.item(t!("workspace-check")).text(&task.check_command);
                    }
                    d.item(t!("prompt")).text(&task.prompt);
                });
            });
    });
}
