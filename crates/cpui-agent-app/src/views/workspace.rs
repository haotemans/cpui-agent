use cpui::{IconName, Ui, t};
use cpui_agent_orchestrator::{TaskRecord, TimelineKind};
use cpui_agent_workspace::FileChangeKind;

use crate::app::{CpuiAgentApp, DETAIL_TABS, DetailTab, TimelineFilter, tinted};
use crate::i18n::choices;
use crate::views::{chat, shell};

pub fn render_workspace(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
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
        if app.active_tab == DetailTab::Terminal {
            shell::render_shell(app, ui);
            return;
        }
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
            DetailTab::DiffReview => render_diff_review(app, ui, task),
            DetailTab::Checks => render_checks(ui, task),
            DetailTab::Workspace => render_workspace_info(ui, task),
            DetailTab::Terminal => unreachable!(),
        });
    });
}

pub(super) fn render_timeline(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    let mut filter = app.timeline_filter;
    ui.segmented(&mut filter).small().w_fill().children(|s| {
        s.item(TimelineFilter::All, t!("all"));
        s.item(TimelineFilter::Worker, t!("worker"));
        s.item(TimelineFilter::Tools, t!("tools"));
        s.item(TimelineFilter::Checks, t!("checks"));
        s.item(TimelineFilter::Reviewer, t!("reviewer"));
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

fn render_diff_review(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    ui.column().fill().gap(8).p(10).children(|ui| {
        if task.diff.files.is_empty() {
            ui.column()
                .fill()
                .items_center()
                .justify_center()
                .p(12)
                .children(|ui| {
                    ui.empty(t!("diff-empty"))
                        .icon(IconName::FileDiff)
                        .description(t!("diff-help"));
                });
            return;
        }

        let mut next_selection = app.selected_diff_file.clone();
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            ui.text(t!("pane-files")).font_semibold().text_sm();
            ui.text(task.diff.files.len()).text_sm().muted();
            ui.spacer();
            ui.text(format!("+{}", task.diff.total_additions))
                .mono()
                .text_sm()
                .text_color(t.success);
            ui.text(format!("−{}", task.diff.total_deletions))
                .mono()
                .text_sm()
                .text_color(t.danger);
            let all = ui.button(t!("all-files")).small();
            let all = if next_selection.is_none() {
                all.outline()
            } else {
                all.ghost()
            };
            if all.clicked() {
                next_selection = None;
            }
        });
        let rows = task.diff.files.len().min(4);
        ui.scroll()
            .w_fill()
            .h((rows * 30) as f32)
            .gap(4)
            .children(|ui| {
                for file in &task.diff.files {
                    ui.key(file.path.as_str(), |ui| {
                        let kind = match file.kind {
                            FileChangeKind::Added => "A",
                            FileChangeKind::Modified => "M",
                            FileChangeKind::Deleted => "D",
                            FileChangeKind::Renamed => "R",
                        };
                        let selected = next_selection.as_deref() == Some(file.path.as_str());
                        let label = format!(
                            "[{kind}] {}  +{} -{}",
                            file.path, file.additions, file.deletions
                        );
                        let button = ui.button(label).w_fill().small().tooltip(&file.path);
                        let button = if selected {
                            button.primary()
                        } else {
                            button.ghost()
                        };
                        if button.clicked() {
                            next_selection = Some(file.path.clone());
                        }
                    });
                }
            });
        app.selected_diff_file = next_selection.clone();

        let shown_diff = filter_unified_diff(&task.diff.unified_diff, next_selection.as_deref());

        ui.key(("patch", next_selection.as_deref()), |ui| {
            ui.scroll()
                .fill()
                .p(4)
                .gap(1)
                .bg(t.surface)
                .border(1, t.border)
                .rounded_md()
                .children(|ui| {
                    for (idx, line) in shown_diff.lines().enumerate() {
                        let (bg, fg) = if line.starts_with("+++")
                            || line.starts_with("---")
                            || line.starts_with("diff ")
                            || line.starts_with("index ")
                        {
                            (t.muted, t.muted_foreground)
                        } else if line.starts_with("@@") {
                            (tinted(t.surface, t.accent, 0.14), t.accent)
                        } else if line.starts_with('+') {
                            (tinted(t.surface, t.success, 0.14), t.foreground)
                        } else if line.starts_with('-') {
                            (tinted(t.surface, t.danger, 0.14), t.foreground)
                        } else {
                            (t.surface, t.foreground)
                        };
                        ui.key(idx, |ui| {
                            ui.row().w_fill().px(8).py(1).bg(bg).children(|ui| {
                                ui.text(if line.is_empty() { " " } else { line })
                                    .w_fill()
                                    .text_sm()
                                    .mono()
                                    .text_color(fg)
                                    .selectable();
                            });
                        });
                    }
                });
        });
    });
}

fn filter_unified_diff(unified_diff: &str, file_path: Option<&str>) -> String {
    let Some(target) = file_path else {
        return unified_diff.to_string();
    };
    let mut keep = false;
    let mut out = Vec::new();
    let suffix_a = format!(" a/{target} ");
    let suffix_b = format!(" b/{target}");
    for line in unified_diff.lines() {
        if line.starts_with("diff --git ") {
            keep = line.contains(&suffix_a) || line.ends_with(&suffix_b);
        }
        if keep {
            out.push(line);
        }
    }
    if out.is_empty() {
        unified_diff.to_string()
    } else {
        out.join("\n")
    }
}

fn render_checks(ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    ui.scroll().fill().p(10).gap(10).children(|ui| {
        if task.check_runs.is_empty() {
            ui.empty(t!("checks-empty"))
                .icon(IconName::Terminal)
                .description(t!("checks-help"));
            return;
        }

        for run in &task.check_runs {
            ui.key(run.attempt, |ui| {
                let border = if run.passed { t.success } else { t.danger };
                ui.column()
                    .w_fill()
                    .p(14)
                    .gap(8)
                    .bg(t.surface)
                    .border(1, border)
                    .rounded_md()
                    .children(|ui| {
                        ui.row()
                            .w_fill()
                            .items_center()
                            .gap(6)
                            .flex_wrap()
                            .children(|ui| {
                                ui.text(t!("check-attempt", attempt = run.attempt))
                                    .font_bold();
                                if run.passed {
                                    ui.badge(t!("pass")).success();
                                } else {
                                    ui.badge(t!("fail")).danger();
                                }
                                ui.badge(t!("exit-code", code = run.exit_code));
                                ui.badge(t!("elapsed", ms = run.duration_ms));
                            });
                        ui.text(format!("$ {}", run.command))
                            .text_sm()
                            .mono()
                            .muted()
                            .selectable();
                        if !run.stdout.trim().is_empty() {
                            ui.text(t!("stdout")).text_sm().font_semibold().muted();
                            ui.column()
                                .w_fill()
                                .p(8)
                                .bg(t.muted)
                                .rounded_sm()
                                .children(|ui| {
                                    ui.text(run.stdout.trim()).text_sm().mono().selectable();
                                });
                        }
                        if !run.stderr.trim().is_empty() {
                            ui.text(t!("stderr")).text_sm().font_semibold().muted();
                            ui.column()
                                .w_fill()
                                .p(8)
                                .bg(t.muted)
                                .rounded_sm()
                                .children(|ui| {
                                    ui.text(run.stderr.trim()).text_sm().mono().selectable();
                                });
                        }
                    });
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
                let depends_on = task.depends_on.as_deref().unwrap_or("—");

                ui.description_list().vertical().children(|d| {
                    d.item(t!("task-id")).text(&task.id);
                    d.item(t!("repo-location")).text(task.repo_path.display());
                    d.item(t!("base-branch")).text(&task.base_branch);
                    d.item(t!("isolated-branch")).text(branch);
                    d.item(t!("worktree-path")).text(&wt_path);
                    d.item(t!("base-commit")).text(base_commit);
                    d.item(t!("merge-commit")).text(merge_commit);
                    d.item(t!("worker-adapter")).text(&task.worker_adapter_id);
                    d.item(t!("reviewer-adapter"))
                        .text(&task.reviewer_adapter_id);
                    d.item(t!("depends-on")).text(depends_on);
                    d.item(t!("workspace-check")).text(&task.check_command);
                    d.item(t!("prompt")).text(&task.prompt);
                });
            });
    });
}
