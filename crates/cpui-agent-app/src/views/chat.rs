use cpui::{Align, FileDialog, IconName, Key, Shortcut, Ui, t};
use cpui_agent_orchestrator::{TaskRecord, TaskStatus, TimelineEntry, TimelineKind};
use cpui_agent_runtime::NativeStance;

use crate::app::{CpuiAgentApp, PendingToast, ViewMode, tinted};
use crate::i18n;
use crate::views::{sidebar::render_status_badge, workspace::render_timeline};

pub(super) fn render_chat(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: Option<&TaskRecord>) {
    let t = ui.theme();
    ui.column().fill().bg(t.background).children(|ui| {
        ui.row()
            .w_fill()
            .px(16)
            .h(44)
            .gap(8)
            .items_center()
            .children(|ui| {
                if let Some(task) = task {
                    ui.text(&task.title)
                        .font_semibold()
                        .w_fill()
                        .truncate()
                        .tooltip(&task.title);
                    render_status_badge(ui, &task.status);
                    let label = if app.show_timeline {
                        t!("chat-messages")
                    } else {
                        t!("chat-details")
                    };
                    if ui
                        .button(&label)
                        .icon(if app.show_timeline {
                            IconName::MessageSquare
                        } else {
                            IconName::History
                        })
                        .icon_only()
                        .ghost()
                        .small()
                        .tooltip(label)
                        .clicked()
                    {
                        app.show_timeline = !app.show_timeline;
                    }
                } else {
                    ui.icon(IconName::MessageSquare)
                        .size(16)
                        .text_color(t.muted_foreground);
                    ui.text(t!("new-thread")).font_semibold();
                    ui.spacer();
                    if let Some(project) = app.selected_project() {
                        ui.icon(IconName::GitBranch)
                            .size(14)
                            .text_color(t.muted_foreground);
                        ui.text(&project.base_branch)
                            .mono()
                            .text_sm()
                            .truncate()
                            .muted();
                    }
                }
            });
        ui.separator();

        if !app.sidebar_visible(ui.window_size().0)
            && let Some(error) = &app.inline_error
        {
            ui.alert(error).danger();
        }
        if let Some(task) = task {
            ui.key(task.id.as_str(), |ui| {
                if app.show_timeline {
                    ui.column()
                        .fill()
                        .p(12)
                        .gap(10)
                        .children(|ui| render_timeline(app, ui, task));
                } else {
                    conversation(ui, task);
                }
                task_footer(app, ui, task);
            });
        } else {
            ui.column().fill().justify_center().gap(12).children(|ui| {
                if !app.show_task_options {
                    welcome(app, ui);
                }
                composer(app, ui);
                if !app.show_task_options {
                    examples(app, ui);
                }
            });
        }
    });
}

fn welcome(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    ui.column()
        .w_fill()
        .px(18)
        .gap(12)
        .items_center()
        .children(|ui| {
            ui.column()
                .p(12)
                .bg(tinted(t.surface, t.accent, 0.09))
                .rounded_lg()
                .children(|ui| {
                    ui.icon(IconName::Sparkle).size(26).text_color(t.accent);
                });
            ui.text(t!("intro-title")).text_size(23).font_semibold();
            ui.text(if app.selected_project().is_some() {
                t!("intro-subtitle")
            } else {
                t!("intro-no-project")
            })
            .text_sm()
            .w_fill()
            .text_align(Align::Center)
            .muted();
        });
}

fn examples(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    if app.selected_project().is_some_and(|p| !p.is_demo) {
        return;
    }
    ui.row()
        .w_fill()
        .justify_center()
        .gap(8)
        .items_center()
        .flex_wrap()
        .children(|ui| {
            if app.projects.iter().all(|p| !p.is_demo)
                && ui
                    .button(t!("run-demo"))
                    .icon(IconName::Play)
                    .outline()
                    .small()
                    .clicked()
            {
                let _ = app.run_demo_mvp();
            }
            if ui
                .button(t!("launch-fleet"))
                .icon(IconName::Layers)
                .outline()
                .small()
                .clicked()
            {
                let _ = app.launch_demo_fleet();
            }
        });
}

fn adapter_options(app: &CpuiAgentApp) -> Vec<(String, String)> {
    app.adapter_infos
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
        .collect()
}

// A multiline CPUI editor claims Enter, including modified Enter. Reserve the send
// chord before the editor can insert a newline. Never submit from another control.
fn message_input(
    ui: &mut Ui<'_>,
    text: &mut String,
    label: impl std::fmt::Display,
    placeholder: impl std::fmt::Display,
    rows: u32,
) -> bool {
    let send = ui.input().preedit.is_empty()
        && ui
            .input()
            .shortcuts
            .contains(&Shortcut::command(Key::Enter));
    if send {
        ui.take_key(Key::Enter);
    }
    let field = ui
        .textarea(text)
        .aria_label(label)
        .placeholder(placeholder)
        .unframed()
        .multiline(2)
        .max_rows(rows)
        .w_fill()
        .response();
    send && field.focused()
}

fn composer(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let adapters = adapter_options(app);
    let has_project = app.selected_project().is_some();
    ui.column().w_fill().p(16).gap(8).children(|ui| {
        if app.show_task_options {
            let mut dependencies = vec![(None, t!("dependency-none").to_string())];
            for task in app.tasks.iter().rev() {
                let title: String = task.title.chars().take(24).collect();
                dependencies.push((
                    Some(task.id.clone()),
                    t!("dependency-label", id = &task.id, title = title).to_string(),
                ));
            }
            ui.column()
                .w_fill()
                .gap(7)
                .p(12)
                .rounded_lg()
                .border(1, t.border)
                .bg(t.surface)
                .children(|ui| {
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        ui.text(t!("chat-title")).text_sm().w(99).muted();
                        ui.text_input(&mut app.task_title_input)
                            .placeholder(t!("chat-title-hint"))
                            .small()
                            .w_fill();
                    });
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        ui.text(t!("check-command")).text_sm().w(99).muted();
                        ui.text_input(&mut app.check_command_input)
                            .placeholder(t!("check-command"))
                            .mono()
                            .small()
                            .w_fill();
                    });
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        ui.text(t!("reviewer")).text_sm().w(99).muted();
                        ui.select(&mut app.selected_reviewer_adapter, &adapters)
                            .small()
                            .w_fill();
                    });
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        ui.text(t!("depends")).text_sm().w(99).muted();
                        ui.select(&mut app.selected_dependency_task, &dependencies)
                            .small()
                            .w_fill();
                    });
                });
        }

        ui.column()
            .w_fill()
            .p(12)
            .gap(10)
            .bg(t.surface)
            .border(1, t.border)
            .rounded_lg()
            .shadow_sm()
            .children(|ui| {
                let shortcut = message_input(
                    ui,
                    &mut app.task_prompt_input,
                    t!("prompt"),
                    t!("chat-draft"),
                    5,
                );
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    let settings = ui
                        .button(t!("chat-settings"))
                        .icon(IconName::Settings)
                        .icon_only()
                        .small()
                        .tooltip(t!("chat-settings"));
                    let settings = if app.show_task_options {
                        settings.outline()
                    } else {
                        settings.ghost()
                    };
                    if settings.clicked() {
                        app.show_task_options = !app.show_task_options;
                    }
                    ui.select(&mut app.selected_worker_adapter, &adapters)
                        .small()
                        .w_fill()
                        .tooltip(t!("chat-assignee"));
                    let disabled = !has_project || app.task_prompt_input.trim().is_empty();
                    let send = ui
                        .button(t!("chat-send"))
                        .icon(IconName::ArrowUp)
                        .tooltip(t!("chat-keyboard"))
                        .primary()
                        .small()
                        .disabled(disabled)
                        .clicked();
                    if !disabled && (send || shortcut) {
                        app.send_thread();
                    }
                });
            });
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            if let Some(project) = app.selected_project() {
                ui.icon(IconName::Worktree)
                    .size(14)
                    .text_color(t.muted_foreground);
                ui.text(&project.name)
                    .text_sm()
                    .truncate()
                    .muted()
                    .tooltip(&project.path);
                ui.text(t!("chat-context")).text_sm().muted();
            } else if ui
                .button(t!("chat-open-repo"))
                .disabled(app.opening_project)
                .icon(IconName::FolderOpen)
                .small()
                .ghost()
                .clicked()
            {
                ui.show_file_dialog(
                    "choose-repo",
                    FileDialog::open_folder().title(t!("pick-git-repo").to_string()),
                );
            }
            ui.spacer();
            if ui
                .button(t!("open-settings"))
                .icon(IconName::Users)
                .ghost()
                .small()
                .clicked()
            {
                app.view_mode = ViewMode::Agents;
            }
        });
    });
}

fn user_turn(ui: &mut Ui<'_>, message: &str) {
    let t = ui.theme();
    ui.row().w_fill().children(|ui| {
        ui.column().w(20).children(|_| {});
        ui.column()
            .w_fill()
            .gap(5)
            .p(12)
            .bg(tinted(t.surface, t.accent, 0.08))
            .rounded_lg()
            .children(|ui| {
                ui.text(t!("chat-user"))
                    .text_sm()
                    .font_semibold()
                    .text_color(t.accent);
                ui.text(message).w_fill().line_height(21).selectable();
            });
    });
}

fn conversation(ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    ui.scroll()
        .fill()
        .p(18)
        .gap(16)
        .stick_to_end()
        .children(|ui| {
            user_turn(
                ui,
                if task.prompt.trim().is_empty() {
                    &task.title
                } else {
                    &task.prompt
                },
            );
            let mut last_speaker = None;
            for (index, entry) in task.timeline.iter().enumerate() {
                ui.key(entry.id, |ui| match entry.kind {
                    TimelineKind::WorkerMessage
                    | TimelineKind::ReviewerMessage
                    | TimelineKind::ReviewVerdict => {
                        if entry.kind == TimelineKind::ReviewerMessage
                            && let Some(next) = task.timeline.get(index + 1)
                            && next.kind == TimelineKind::ReviewVerdict
                            && (next.detail == entry.detail
                                || next
                                    .detail
                                    .strip_prefix(entry.detail.as_str())
                                    .is_some_and(|s| s.starts_with("\nNext step: ")))
                        {
                            return;
                        }
                        if entry.kind == TimelineKind::ReviewVerdict
                            && entry
                                .title
                                .starts_with("Reviewer requested targeted repair — retrying")
                        {
                            ui.row().w_fill().items_center().gap(7).children(|ui| {
                                ui.icon(IconName::RotateCcw)
                                    .size(14)
                                    .text_color(t.muted_foreground);
                                ui.text(t!("chat-retry", attempt = entry.attempt + 1))
                                    .text_sm()
                                    .muted()
                                    .w_fill();
                            });
                            last_speaker = None;
                            return;
                        }
                        let speaker = (entry.kind == TimelineKind::WorkerMessage, entry.attempt);
                        agent_turn(ui, task, entry, last_speaker != Some(speaker));
                        last_speaker = Some(speaker);
                    }
                    TimelineKind::CheckRun if entry.passed.is_some() => {
                        last_speaker = None;
                        let passed = entry.passed == Some(true);
                        ui.row().w_fill().items_center().gap(7).children(|ui| {
                            ui.icon(if passed {
                                IconName::Check
                            } else {
                                IconName::Alert
                            })
                            .size(14)
                            .text_color(if passed {
                                t.success
                            } else {
                                t.danger
                            });
                            ui.text(i18n::timeline_title(task, entry))
                                .text_sm()
                                .muted()
                                .w_fill();
                        });
                    }
                    TimelineKind::Approval if entry.title == "Human requested targeted repair" => {
                        last_speaker = None;
                        user_turn(ui, &entry.detail);
                    }
                    TimelineKind::Error => {
                        ui.alert(i18n::timeline_detail(task, entry)).danger();
                    }
                    _ => {}
                });
            }
            if task.status.is_running() {
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.spinner().size(14);
                    if let Some(last) = task.timeline.last() {
                        ui.text(i18n::timeline_title(task, last))
                            .text_sm()
                            .muted()
                            .w_fill();
                    } else {
                        ui.text(t!("chat-idle")).text_sm().muted();
                    }
                });
            }
        });
}

fn agent_turn(ui: &mut Ui<'_>, task: &TaskRecord, entry: &TimelineEntry, heading: bool) {
    let t = ui.theme();
    let worker = entry.kind == TimelineKind::WorkerMessage;
    let verdict = entry.kind == TimelineKind::ReviewVerdict;
    let adapter = if worker {
        &task.worker_adapter_id
    } else {
        &task.reviewer_adapter_id
    };
    ui.column().w_fill().gap(6).children(|ui| {
        if heading {
            ui.row().w_fill().items_center().gap(7).children(|ui| {
                ui.icon(if worker {
                    IconName::Cpu
                } else {
                    IconName::ShieldCheck
                })
                .size(16)
                .text_color(if worker { t.accent } else { t.foreground });
                ui.text(if worker { t!("worker") } else { t!("reviewer") })
                    .text_sm()
                    .font_semibold();
                let name = match adapter.as_str() {
                    "scripted-mvp" => t!("chat-demo-agent").to_string(),
                    "scripted-fast" => t!("chat-fast-agent").to_string(),
                    _ => adapter.clone(),
                };
                ui.text(name)
                    .text_sm()
                    .muted()
                    .truncate()
                    .w_fill()
                    .tooltip(adapter);
                if entry.attempt > 0 {
                    ui.text(t!("chat-attempt", attempt = entry.attempt))
                        .text_sm()
                        .muted();
                }
            });
        }
        if verdict {
            ui.text(i18n::timeline_title(task, entry))
                .text_sm()
                .font_medium()
                .w_fill()
                .text_color(if entry.passed == Some(true) {
                    t.success
                } else {
                    t.warning
                });
        }
        if !entry.detail.is_empty() {
            ui.text(i18n::chat_detail(task, entry))
                .w_fill()
                .line_height(21)
                .selectable();
        }
    });
}

fn task_footer(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    let awaiting = task.status == TaskStatus::AwaitingApproval;
    let active = task.status.is_active() && task.status != TaskStatus::Merging;
    let failed = matches!(task.status, TaskStatus::Failed { .. });
    let interrupted = matches!(task.status, TaskStatus::Interrupted { .. });
    let can_repair = awaiting
        || (failed
            && task
                .worktree
                .as_ref()
                .is_some_and(|wt| wt.worktree_path.exists()));
    if !(active || awaiting || failed || interrupted) {
        return;
    }

    ui.column().w_fill().px(16).py(12).gap(8).children(|ui| {
        if active || can_repair {
            ui.column()
                .w_fill()
                .p(10)
                .gap(8)
                .bg(t.surface)
                .border(1, t.border)
                .rounded_lg()
                .children(|ui| {
                    let hint = if can_repair {
                        t!("chat-repair-placeholder")
                    } else {
                        t!("chat-draft-followup")
                    };
                    let shortcut = message_input(
                        ui,
                        &mut app.repair_instruction_input,
                        t!("request-repair"),
                        hint,
                        4,
                    );
                    ui.row().w_fill().items_center().gap(6).children(|ui| {
                        if let Some(check) = task.check_runs.last() {
                            if check.passed {
                                ui.badge(t!(
                                    "passed-badge",
                                    attempt = check.attempt,
                                    ms = check.duration_ms
                                ))
                                .success();
                            } else {
                                ui.badge(t!("failed-badge", attempt = check.attempt))
                                    .danger();
                            }
                        }
                        ui.spacer();
                        if can_repair {
                            let empty = app.repair_instruction_input.trim().is_empty();
                            let send = ui
                                .button(t!("request-repair"))
                                .icon(IconName::ArrowUp)
                                .outline()
                                .small()
                                .disabled(empty)
                                .clicked();
                            if !empty && (send || shortcut) {
                                app.submit_human_repair(&task.id);
                            }
                        } else {
                            ui.text(t!("chat-repair-later")).text_sm().muted();
                        }
                    });
                });
        }

        ui.row()
            .w_fill()
            .gap(8)
            .items_center()
            .flex_wrap()
            .children(|ui| {
                if let Some(dependency) = &task.depends_on {
                    ui.text(t!("session-dependency", id = dependency))
                        .text_sm()
                        .muted();
                }
                ui.spacer();
                let engine = &app.orchestrator;
                let mut action = None;
                if active {
                    if matches!(task.status, TaskStatus::Paused { .. }) {
                        if ui
                            .button(t!("resume"))
                            .icon(IconName::Play)
                            .primary()
                            .small()
                            .clicked()
                        {
                            action = Some(engine.resume_task(&task.id));
                        }
                    } else if task.status.is_running()
                        && ui
                            .button(t!("pause"))
                            .icon(IconName::Pause)
                            .outline()
                            .small()
                            .clicked()
                    {
                        action = Some(engine.pause_task(&task.id));
                    }
                    if ui
                        .button(t!("cancel-task"))
                        .icon(IconName::Stop)
                        .danger()
                        .small()
                        .clicked()
                    {
                        action = Some(engine.cancel_task(&task.id));
                    }
                } else {
                    if ui
                        .button(t!("reject-discard"))
                        .icon(IconName::Trash)
                        .outline()
                        .small()
                        .clicked()
                    {
                        action = Some(engine.reject_task(&task.id));
                    }
                    if interrupted
                        && ui
                            .button(t!("resume-recovered"))
                            .icon(IconName::Play)
                            .primary()
                            .small()
                            .clicked()
                    {
                        action = Some(engine.resume_interrupted_task(&task.id));
                    }
                    if awaiting
                        && ui
                            .button(t!("approve-merge"))
                            .icon(IconName::GitMerge)
                            .primary()
                            .small()
                            .clicked()
                    {
                        action = Some(engine.approve_and_merge(&task.id));
                    }
                }
                if let Some(Err(error)) = action {
                    app.pending_toasts.push(PendingToast {
                        message: i18n::task_error(error),
                        is_error: true,
                    });
                }
            });
    });
}
