use cpui::{IconName, Ui};
use cpui_agent_orchestrator::{TaskRecord, TaskStatus, TimelineKind};
use cpui_agent_workspace::FileChangeKind;

use crate::app::{CpuiAgentApp, DETAIL_TABS, DetailTab, tinted};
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
                    .description("Run the scripted Worker/Reviewer MVP on a tiny mini-pricing Git repository with isolated worktrees, real unittest checks, targeted repair, and explicit human approval.")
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
        .gap(14)
        .bg(t.background)
        .children(|ui| {
            render_session_header(app, ui, &task);
            render_stepper(ui, &task);

            if task.status == TaskStatus::AwaitingApproval {
                render_approval_banner(app, ui, &task);
            }

            let mut tab = app.active_tab;
            ui.tabs(&mut tab, &DETAIL_TABS).line();
            app.active_tab = tab;

            match app.active_tab {
                DetailTab::Timeline => render_timeline(ui, &task),
                DetailTab::DiffReview => render_diff_review(ui, &task),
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
                    ui.heading(task.title.as_str());
                    render_status_badge(ui, &task.status);
                });
                let branch = task
                    .worktree
                    .as_ref()
                    .map(|w| w.branch_name.as_str())
                    .unwrap_or("initializing");
                ui.text(format!(
                    "{}  •  branch: {}  •  adapter: {}  •  attempt {}/{}",
                    task.id, branch, task.adapter_id, task.attempt, task.max_attempts
                ))
                .text_sm()
                .mono()
                .muted();
            });

            ui.row().gap(8).items_center().children(|ui| {
                if task.status.is_running() && !matches!(task.status, TaskStatus::Merging) {
                    if ui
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
                } else if matches!(
                    task.status,
                    TaskStatus::Failed { .. } | TaskStatus::Interrupted { .. }
                ) && ui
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
        TaskStatus::Queued | TaskStatus::CreatingWorktree => 0,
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

fn render_approval_banner(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    let review_text = task
        .review_summary
        .as_deref()
        .unwrap_or("Reviewer approved changes with passing verification checks.");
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

    ui.column()
        .w_fill()
        .p(14)
        .gap(10)
        .bg(tinted(t.surface, t.warning, 0.12))
        .border(1, t.warning)
        .rounded_lg()
        .children(|ui| {
            ui.row()
                .w_fill()
                .items_center()
                .justify_between()
                .gap(12)
                .children(|ui| {
                    ui.row().gap(8).items_center().children(|ui| {
                        ui.icon(IconName::Shield).size(18).text_color(t.warning);
                        ui.text("Human Approval Required").font_bold();
                        ui.badge(check_badge).success();
                        ui.badge(format!(
                            "{} file(s)  +{} / -{}",
                            task.diff.files.len(),
                            task.diff.total_additions,
                            task.diff.total_deletions
                        ));
                    });
                });

            ui.text(review_text).text_sm();

            ui.row().gap(8).items_center().children(|ui| {
                if ui
                    .button("Approve & Merge")
                    .icon(IconName::GitMerge)
                    .primary()
                    .clicked()
                    && let Err(err) = app.orchestrator.approve_and_merge(&task.id)
                {
                    app.pending_toasts.push(crate::app::PendingToast {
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
                    app.pending_toasts.push(crate::app::PendingToast {
                        message: err.to_string(),
                        is_error: true,
                    });
                }
            });
        });
}

fn render_timeline(ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    ui.scroll().fill().gap(8).children(|ui| {
        if task.timeline.is_empty() {
            ui.empty("No timeline events yet");
            return;
        }

        for entry in &task.timeline {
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

fn render_diff_review(ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    ui.column().fill().gap(10).children(|ui| {
        if task.diff.files.is_empty() {
            ui.empty("No diff recorded yet")
                .icon(IconName::FileDiff)
                .description("Once the worker edits files inside the isolated worktree, the unified diff appears here.");
            return;
        }

        ui.row().w_fill().flex_wrap().gap(8).children(|ui| {
            for file in &task.diff.files {
                let kind_label = match file.kind {
                    FileChangeKind::Added => "A",
                    FileChangeKind::Modified => "M",
                    FileChangeKind::Deleted => "D",
                    FileChangeKind::Renamed => "R",
                };
                ui.badge(format!(
                    "[{kind_label}] {}  +{} -{}",
                    file.path, file.additions, file.deletions
                ));
            }
            ui.badge(format!(
                "Total +{} / -{}",
                task.diff.total_additions, task.diff.total_deletions
            ))
            .primary();
        });

        ui.scroll()
            .fill()
            .p(8)
            .gap(1)
            .bg(t.surface)
            .border(1, t.border)
            .rounded_md()
            .children(|ui| {
                for (idx, line) in task.diff.unified_diff.lines().enumerate() {
                    let (bg, fg) = if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff ") || line.starts_with("index ") {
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

                ui.description_list().children(|d| {
                    d.item("Task ID").text(&task.id);
                    d.item("Repository Path").text(task.repo_path.display());
                    d.item("Base Branch").text(&task.base_branch);
                    d.item("Isolated Branch").text(branch);
                    d.item("Worktree Path").text(&wt_path);
                    d.item("Base Commit").text(base_commit);
                    d.item("Merge Commit").text(merge_commit);
                    d.item("Adapter ID").text(&task.adapter_id);
                    d.item("Check Command").text(&task.check_command);
                    d.item("Prompt").text(&task.prompt);
                });
            });
    });
}
