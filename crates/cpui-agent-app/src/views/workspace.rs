use cpui::{IconName, Ui};
use cpui_agent_orchestrator::{TaskRecord, TaskStatus, TimelineKind};
use cpui_agent_workspace::FileChangeKind;

use crate::app::{CpuiAgentApp, DETAIL_TABS, DetailTab, PendingToast, TimelineFilter, tinted};
use crate::views::sidebar::render_status_badge;

pub fn render_workspace(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let Some(task) = app.selected_task().cloned() else {
        ui.column()
            .fill()
            .items_center()
            .justify_center()
            .p(32)
            .children(|ui| {
                ui.empty("No task session selected")
                    .icon(IconName::GitBranch)
                    .description("Select a session from the sidebar, open the Fleet Board to launch parallel agents, or run the scripted Worker/Reviewer MVP.")
                    .children(|ui| {
                        if ui
                            .button("Run Demo MVP")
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
            ui.tabs(&mut tab, &DETAIL_TABS).line();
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
                    .map(|w| w.branch_name.as_str())
                    .unwrap_or("initializing");
                let dep_suffix = task
                    .depends_on
                    .as_deref()
                    .map(|d| format!("  •  after: {d}"))
                    .unwrap_or_default();
                ui.text(format!(
                    "{}  •  branch: {}  •  attempt {}/{}{}",
                    task.id, branch, task.attempt, task.max_attempts, dep_suffix
                ))
                .text_sm()
                .mono()
                .muted();
            });

            ui.row().gap(8).items_center().children(|ui| {
                if (task.status.is_running()
                    || matches!(task.status, TaskStatus::WaitingForDependency { .. }))
                    && !matches!(task.status, TaskStatus::Merging)
                {
                    if task.status.is_running()
                        && ui
                            .button("Pause")
                            .icon(IconName::Pause)
                            .outline()
                            .small()
                            .clicked()
                    {
                        let _ = app.orchestrator.pause_task(&task.id);
                    }
                    if ui
                        .button("Cancel Task")
                        .icon(IconName::Stop)
                        .danger()
                        .small()
                        .clicked()
                    {
                        let _ = app.orchestrator.cancel_task(&task.id);
                    }
                } else if matches!(task.status, TaskStatus::Paused { .. }) {
                    if ui
                        .button("Resume")
                        .icon(IconName::Play)
                        .primary()
                        .small()
                        .clicked()
                    {
                        let _ = app.orchestrator.resume_task(&task.id);
                    }
                    if ui
                        .button("Cancel Task")
                        .icon(IconName::Stop)
                        .danger()
                        .small()
                        .clicked()
                    {
                        let _ = app.orchestrator.cancel_task(&task.id);
                    }
                } else if matches!(task.status, TaskStatus::Interrupted { .. }) {
                    if ui
                        .button("Resume Recovered")
                        .icon(IconName::Play)
                        .primary()
                        .small()
                        .clicked()
                        && let Err(err) = app.orchestrator.resume_interrupted_task(&task.id)
                    {
                        app.pending_toasts.push(PendingToast {
                            message: err.to_string(),
                            is_error: true,
                        });
                    }
                    if ui
                        .button("Reject & Discard")
                        .icon(IconName::Trash)
                        .danger()
                        .small()
                        .clicked()
                    {
                        let _ = app.orchestrator.reject_task(&task.id);
                    }
                } else if matches!(task.status, TaskStatus::Failed { .. })
                    && ui
                        .button("Reject & Discard")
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
        s.item("Worktree").icon(IconName::GitBranch);
        s.item("Worker").icon(IconName::Cpu);
        s.item("Checks")
            .icon(IconName::Terminal)
            .failed(latest_check_failed);
        s.item("Reviewer").icon(IconName::Eye);
        s.item("Approval").icon(IconName::Shield);
        s.item("Merged").icon(IconName::GitMerge);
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
            ui.badge(format!("Worker: {}", task.worker_adapter_id))
                .icon(IconName::Cpu)
                .primary();
            ui.badge(format!("Reviewer: {}", task.reviewer_adapter_id))
                .icon(IconName::Eye);
            ui.badge(format!(
                "Depends on: {}",
                task.depends_on.as_deref().unwrap_or("None")
            ))
            .icon(IconName::GitBranch);
            ui.spacer();
            ui.badge(format!(
                "Diff: {} file(s)  +{} / -{}",
                task.diff.files.len(),
                task.diff.total_additions,
                task.diff.total_deletions
            ));
        });
}

fn render_approval_and_steering_card(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    let is_awaiting = task.status == TaskStatus::AwaitingApproval;
    let accent = if is_awaiting { t.warning } else { t.danger };
    let heading = if is_awaiting {
        "Human Approval & Steering"
    } else {
        "Task Failed — Repair or Discard"
    };
    let summary_text = match &task.status {
        TaskStatus::Failed { reason } => reason.as_str(),
        _ => task
            .review_summary
            .as_deref()
            .unwrap_or("Reviewer approved changes with passing verification checks."),
    };
    let check_badge = task
        .check_runs
        .last()
        .map(|c| {
            if c.passed {
                format!(
                    "Checks PASSED (attempt {}, {} ms)",
                    c.attempt, c.duration_ms
                )
            } else {
                format!("Checks FAILED (attempt {})", c.attempt)
            }
        })
        .unwrap_or_else(|| "No check evidence".to_string());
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
                    .placeholder("Targeted repair instructions for worker...")
                    .w_fill()
                    .small()
                    .submitted();
                let empty_input = app.repair_instruction_input.trim().is_empty();
                if (ui
                    .button("Request Repair")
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
                        .button("Approve & Merge")
                        .icon(IconName::GitMerge)
                        .primary()
                        .clicked()
                        && let Err(err) = app.orchestrator.approve_and_merge(&task.id)
                    {
                        app.pending_toasts.push(PendingToast {
                            message: err.to_string(),
                            is_error: true,
                        });
                    }
                    if ui
                        .button("Reject & Discard")
                        .icon(IconName::Trash)
                        .danger()
                        .clicked()
                        && let Err(err) = app.orchestrator.reject_task(&task.id)
                    {
                        app.pending_toasts.push(PendingToast {
                            message: err.to_string(),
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
        s.item(TimelineFilter::All, "All");
        s.item(TimelineFilter::Worker, "Worker");
        s.item(TimelineFilter::Tools, "Tools");
        s.item(TimelineFilter::Checks, "Checks");
        s.item(TimelineFilter::Reviewer, "Reviewer");
        s.item(TimelineFilter::Approval, "Approval");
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
            ui.empty("No matching timeline events");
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
                        ui.row().w_fill().items_center().gap(8).children(|ui| {
                            let badge = ui.badge(entry.kind.label());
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
                                ui.badge(format!("Attempt {}", entry.attempt));
                            }

                            ui.text(entry.title.as_str()).font_semibold().text_sm();

                            if let Some(passed) = entry.passed {
                                ui.spacer();
                                if passed {
                                    ui.badge("PASS").success();
                                } else {
                                    ui.badge("FAIL").danger();
                                }
                            }
                        });

                        if !entry.detail.trim().is_empty() {
                            ui.text(entry.detail.as_str())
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
            ui.empty("No diff recorded yet")
                .icon(IconName::FileDiff)
                .description("Once the worker edits files inside the isolated worktree, the unified diff appears here.");
            return;
        }

        let mut next_selection = app.selected_diff_file.clone();
        ui.row().w_fill().flex_wrap().gap(6).children(|ui| {
            let all_selected = next_selection.is_none();
            let all_btn = ui.button("All Files").small();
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

            ui.badge(format!(
                "Total +{} / -{}",
                task.diff.total_additions, task.diff.total_deletions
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
            ui.empty("No check runs recorded yet")
                .icon(IconName::Terminal)
                .description(
                    "Verification commands run inside the task worktree after each worker attempt.",
                );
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
                            ui.text(format!("Attempt #{}", run.attempt)).font_bold();
                            if run.passed {
                                ui.badge("PASS").success();
                            } else {
                                ui.badge("FAIL").danger();
                            }
                            ui.badge(format!("exit {}", run.exit_code));
                            ui.badge(format!("{} ms", run.duration_ms));
                        });
                        ui.text(format!("$ {}", run.command))
                            .text_sm()
                            .mono()
                            .muted()
                            .selectable();
                        if !run.stdout.trim().is_empty() {
                            ui.text("stdout").text_sm().font_semibold().muted();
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
                            ui.text("stderr").text_sm().font_semibold().muted();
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
                    d.item("Task ID").text(&task.id);
                    d.item("Repository Path").text(task.repo_path.display());
                    d.item("Base Branch").text(&task.base_branch);
                    d.item("Isolated Branch").text(branch);
                    d.item("Worktree Path").text(&wt_path);
                    d.item("Base Commit").text(base_commit);
                    d.item("Merge Commit").text(merge_commit);
                    d.item("Worker Adapter").text(&task.worker_adapter_id);
                    d.item("Reviewer Adapter").text(&task.reviewer_adapter_id);
                    d.item("Depends On").text(depends_on);
                    d.item("Check Command").text(&task.check_command);
                    d.item("Prompt").text(&task.prompt);
                });
            });
    });
}
