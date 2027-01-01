use cpui::{IconName, Ui, t};
use cpui_agent_orchestrator::{TaskRecord, TaskStatus, TimelineKind};
use cpui_agent_workspace::FileChangeKind;

use crate::app::{CpuiAgentApp, DETAIL_TABS, DetailTab, PendingToast, TimelineFilter, tinted};
use crate::i18n::choices;
use crate::views::sidebar::render_status_badge;

pub fn render_workspace(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let Some(task) = app.selected_task().cloned() else {
        ui.column()
            .fill()
            .items_center()
            .justify_center()
            .p(32)
            .children(|ui| {
                ui.empty(t!("no-session-selected"))
                    .icon(IconName::GitBranch)
                    .description(t!("select-session-help"))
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
    };

    let t = ui.theme();
    ui.column()
        .fill()
        .p(20)
        .gap(12)
        .bg(t.background)
        .children(|ui| {
            render_session_header(app, ui, &task);
            render_stepper(ui, &task);
            render_roster_strip(ui, &task);

            let show_steering_gate = task.status == TaskStatus::AwaitingApproval
                || (matches!(task.status, TaskStatus::Failed { .. })
                    && task
                        .worktree
                        .as_ref()
                        .is_some_and(|w| w.worktree_path.exists()));
            if show_steering_gate {
                render_approval_and_steering_card(app, ui, &task);
            }

            let mut tab = app.active_tab;
            ui.tabs(&mut tab, &choices(DETAIL_TABS)).line();
            app.active_tab = tab;

            match app.active_tab {
                DetailTab::Timeline => render_timeline(app, ui, &task),
                DetailTab::DiffReview => render_diff_review(app, ui, &task),
                DetailTab::Checks => render_checks(ui, &task),
                DetailTab::Workspace => render_workspace_info(ui, &task),
            }
        });
}

fn render_session_header(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    ui.row()
        .w_fill()
        .items_center()
        .justify_between()
        .gap(12)
        .children(|ui| {
            ui.column().w_fill().gap(4).children(|ui| {
                ui.row().gap(8).items_center().children(|ui| {
                    if task.status.is_running() {
                        ui.spinner().size(14);
                    }
                    ui.heading(task.title.as_str());
                    render_status_badge(ui, &task.status);
                });
                let branch = task
                    .worktree
                    .as_ref()
                    .map(|w| w.branch_name.clone())
                    .unwrap_or_else(|| t!("initializing").to_string());
                let mut heading = t!(
                    "session-heading",
                    id = &task.id,
                    branch = branch,
                    attempt = task.attempt,
                    max = task.max_attempts
                )
                .to_string();
                if let Some(id) = &task.depends_on {
                    heading.push_str("  •  ");
                    heading.push_str(&t!("session-dependency", id = id).to_string());
                }
                ui.text(heading).text_sm().mono().muted();
            });

            ui.row().gap(8).items_center().children(|ui| {
                if (task.status.is_running()
                    || matches!(task.status, TaskStatus::WaitingForDependency { .. }))
                    && !matches!(task.status, TaskStatus::Merging)
                {
                    if task.status.is_running()
                        && ui
                            .button(t!("pause"))
                            .icon(IconName::Pause)
                            .outline()
                            .small()
                            .clicked()
                    {
                        let _ = app.orchestrator.pause_task(&task.id);
                    }
                    if ui
                        .button(t!("cancel-task"))
                        .icon(IconName::Stop)
                        .danger()
                        .small()
                        .clicked()
                    {
                        let _ = app.orchestrator.cancel_task(&task.id);
                    }
                } else if matches!(task.status, TaskStatus::Paused { .. }) {
                    if ui
                        .button(t!("resume"))
                        .icon(IconName::Play)
                        .primary()
                        .small()
                        .clicked()
                    {
                        let _ = app.orchestrator.resume_task(&task.id);
                    }
                    if ui
                        .button(t!("cancel-task"))
                        .icon(IconName::Stop)
                        .danger()
                        .small()
                        .clicked()
                    {
                        let _ = app.orchestrator.cancel_task(&task.id);
                    }
                } else if matches!(task.status, TaskStatus::Interrupted { .. }) {
                    if ui
                        .button(t!("resume-recovered"))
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
                    if ui
                        .button(t!("reject-discard"))
                        .icon(IconName::Trash)
                        .danger()
                        .small()
                        .clicked()
                    {
                        let _ = app.orchestrator.reject_task(&task.id);
                    }
                } else if matches!(task.status, TaskStatus::Failed { .. })
                    && ui
                        .button(t!("reject-discard"))
                        .icon(IconName::Trash)
                        .danger()
                        .small()
                        .clicked()
                {
                    let _ = app.orchestrator.reject_task(&task.id);
                }
            });
        });
}

fn render_stepper(ui: &mut Ui<'_>, task: &TaskRecord) {
    let current = match task.status {
        TaskStatus::Queued
        | TaskStatus::WaitingForDependency { .. }
        | TaskStatus::CreatingWorktree => 0,
        TaskStatus::WorkerRunning { .. } => 1,
        TaskStatus::ChecksRunning { .. } => 2,
        TaskStatus::ReviewerRunning { .. } => 3,
        TaskStatus::AwaitingApproval | TaskStatus::Merging => 4,
        TaskStatus::Merged { .. } => 6,
        TaskStatus::Paused { .. } | TaskStatus::Interrupted { .. } => {
            if !task.check_runs.is_empty() { 2 } else { 1 }
        }
        TaskStatus::Rejected | TaskStatus::Cancelled | TaskStatus::Failed { .. } => {
            if task.review_summary.is_some() {
                4
            } else if !task.check_runs.is_empty() {
                2
            } else {
                1
            }
        }
    };
    let latest_check_failed = task.check_runs.last().is_some_and(|c| !c.passed);

    ui.steps(current).children(|s| {
        s.item(t!("worktree")).icon(IconName::GitBranch);
        s.item(t!("worker")).icon(IconName::Cpu);
        s.item(t!("checks"))
            .icon(IconName::Terminal)
            .failed(latest_check_failed);
        s.item(t!("reviewer")).icon(IconName::Eye);
        s.item(t!("approval")).icon(IconName::Shield);
        s.item(t!("status-merged")).icon(IconName::GitMerge);
    });
}

fn render_roster_strip(ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    ui.row()
        .w_fill()
        .px(12)
        .py(8)
        .gap(10)
        .items_center()
        .flex_wrap()
        .bg(t.muted)
        .border(1, t.border)
        .rounded_md()
        .children(|ui| {
            ui.badge(t!("roster-worker", adapter = &task.worker_adapter_id))
                .icon(IconName::Cpu)
                .primary();
            ui.badge(t!("roster-reviewer", adapter = &task.reviewer_adapter_id))
                .icon(IconName::Eye);
            let dependency = task
                .depends_on
                .clone()
                .unwrap_or_else(|| t!("none").to_string());
            ui.badge(t!("roster-depends", id = dependency))
                .icon(IconName::GitBranch);
            ui.spacer();
            ui.badge(t!(
                "roster-diff",
                files = task.diff.files.len(),
                added = task.diff.total_additions,
                removed = task.diff.total_deletions
            ));
        });
}

fn render_approval_and_steering_card(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    let is_awaiting = task.status == TaskStatus::AwaitingApproval;
    let accent = if is_awaiting { t.warning } else { t.danger };
    let heading = if is_awaiting {
        t!("human-approval")
    } else {
        t!("repair-or-discard")
    };
    let summary_text = match &task.status {
        TaskStatus::Failed { reason } => reason.clone(),
        _ => task
            .review_summary
            .as_deref()
            .map(|summary| crate::i18n::review_summary(task, summary))
            .unwrap_or_else(|| t!("reviewer-approved").to_string()),
    };
    let check_badge = task
        .check_runs
        .last()
        .map(|c| {
            if c.passed {
                t!("passed-badge", attempt = c.attempt, ms = c.duration_ms).to_string()
            } else {
                t!("failed-badge", attempt = c.attempt).to_string()
            }
        })
        .unwrap_or_else(|| t!("no-checks").to_string());
    let last_passed = task.check_runs.last().is_some_and(|c| c.passed);

    ui.column()
        .w_fill()
        .p(14)
        .gap(10)
        .bg(tinted(t.surface, accent, 0.10))
        .border(1, accent)
        .rounded_lg()
        .children(|ui| {
            ui.row()
                .w_fill()
                .items_center()
                .justify_between()
                .gap(12)
                .children(|ui| {
                    ui.row().gap(8).items_center().flex_wrap().children(|ui| {
                        ui.icon(IconName::Shield).size(18).text_color(accent);
                        ui.text(heading).font_bold();
                        let badge = ui.badge(check_badge);
                        if last_passed {
                            badge.success();
                        } else {
                            badge.danger();
                        }
                    });
                });

            ui.text(summary_text).text_sm();

            ui.row().w_fill().gap(8).items_center().children(|ui| {
                let submitted = ui
                    .text_input(&mut app.repair_instruction_input)
                    .placeholder(t!("repair-hint"))
                    .w_fill()
                    .small()
                    .submitted();
                let empty_input = app.repair_instruction_input.trim().is_empty();
                if (ui
                    .button(t!("request-repair"))
                    .icon(IconName::RotateCcw)
                    .outline()
                    .small()
                    .disabled(empty_input)
                    .clicked()
                    || submitted)
                    && !empty_input
                {
                    app.submit_human_repair(&task.id);
                }
            });

            if is_awaiting {
                ui.row().gap(8).items_center().children(|ui| {
                    if ui
                        .button(t!("approve-merge"))
                        .icon(IconName::GitMerge)
                        .primary()
                        .clicked()
                        && let Err(err) = app.orchestrator.approve_and_merge(&task.id)
                    {
                        app.pending_toasts.push(PendingToast {
                            message: crate::i18n::task_error(err),
                            is_error: true,
                        });
                    }
                    if ui
                        .button(t!("reject-discard"))
                        .icon(IconName::Trash)
                        .danger()
                        .clicked()
                        && let Err(err) = app.orchestrator.reject_task(&task.id)
                    {
                        app.pending_toasts.push(PendingToast {
                            message: crate::i18n::task_error(err),
                            is_error: true,
                        });
                    }
                });
            }
        });
}

fn render_timeline(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    let mut filter = app.timeline_filter;
    ui.segmented(&mut filter).small().children(|s| {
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
    ui.column().fill().gap(10).children(|ui| {
        if task.diff.files.is_empty() {
            ui.empty(t!("diff-empty"))
                .icon(IconName::FileDiff)
                .description(t!("diff-help"));
            return;
        }

        let mut next_selection = app.selected_diff_file.clone();
        ui.row().w_fill().flex_wrap().gap(6).children(|ui| {
            let all_selected = next_selection.is_none();
            let all_btn = ui.button(t!("all-files")).small();
            let all_btn = if all_selected {
                all_btn.primary()
            } else {
                all_btn.outline()
            };
            if all_btn.clicked() {
                next_selection = None;
            }

            for file in &task.diff.files {
                let kind_label = match file.kind {
                    FileChangeKind::Added => "A",
                    FileChangeKind::Modified => "M",
                    FileChangeKind::Deleted => "D",
                    FileChangeKind::Renamed => "R",
                };
                let is_selected = next_selection.as_deref() == Some(file.path.as_str());
                let btn = ui
                    .button(format!(
                        "[{kind_label}] {}  +{} -{}",
                        file.path, file.additions, file.deletions
                    ))
                    .small();
                let btn = if is_selected {
                    btn.primary()
                } else {
                    btn.outline()
                };
                if btn.clicked() {
                    next_selection = Some(file.path.clone());
                }
            }

            ui.badge(t!(
                "diff-totals",
                added = task.diff.total_additions,
                removed = task.diff.total_deletions
            ));
        });
        app.selected_diff_file = next_selection.clone();

        let shown_diff = filter_unified_diff(&task.diff.unified_diff, next_selection.as_deref());

        ui.scroll()
            .fill()
            .p(8)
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
                                .text_sm()
                                .mono()
                                .text_color(fg)
                                .selectable();
                        });
                    });
                }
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
    ui.scroll().fill().gap(10).children(|ui| {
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
                        ui.row().w_fill().items_center().gap(8).children(|ui| {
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
            .border(1, t.border)
            .rounded_md()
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

                ui.description_list().children(|d| {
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
