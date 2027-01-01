use cpui::{Align, FileDialog, Font, IconName, Key, Shortcut, Side, Ui, t};
use cpui_agent_orchestrator::{TaskRecord, TaskStatus, TimelineEntry, TimelineKind};
use cpui_agent_runtime::NativeStance;

use crate::app::{CpuiAgentApp, DetailTab, PendingToast, ViewMode, tinted};
use crate::i18n;
use crate::terminal::terminal_goal;
use crate::views::{
    sidebar::{agent_name, render_status_badge},
    workspace::render_timeline,
};

// Keep the text and composer on the same measure, including on ultrawide screens.
const READING_WIDTH: f32 = 780.0;

pub(super) fn render_chat(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: Option<&TaskRecord>) {
    let t = ui.theme();
    ui.column().fill().bg(t.background).children(|ui| {
        if !app.sidebar_visible(ui.window_size().0)
            && let Some(error) = &app.inline_error
        {
            ui.alert(error).danger();
        }
        if let Some(task) = task {
            ui.key(task.id.as_str(), |ui| {
                chat_header(app, ui, task);
                if app.show_timeline {
                    ui.column()
                        .fill()
                        .p(12)
                        .gap(10)
                        .children(|ui| render_timeline(app, ui, task));
                } else {
                    conversation(app, ui, task);
                }
                ui.column()
                    .w_fill()
                    .px(18)
                    .pb(18)
                    .pt(6)
                    .items_center()
                    .children(|ui| {
                        ui.column()
                            .w_fill()
                            .max_w(READING_WIDTH)
                            .gap(10)
                            .children(|ui| {
                                task_footer(app, ui, task);
                            });
                    });
            });
        } else {
            ui.column()
                .fill()
                .justify_center()
                .items_center()
                .px(18)
                .children(|ui| {
                    ui.column()
                        .w_fill()
                        .max_w(READING_WIDTH)
                        .gap(20)
                        .children(|ui| {
                            if !app.show_task_options {
                                welcome(app, ui);
                            }
                            composer(app, ui);
                            if !app.show_task_options {
                                examples(app, ui);
                            }
                        });
                });
        }
    });
}

fn chat_header(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    ui.row()
        .w_fill()
        .px(18)
        .h(46)
        .gap(10)
        .items_center()
        .children(|ui| {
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
        });
}

fn welcome(app: &CpuiAgentApp, ui: &mut Ui<'_>) {
    ui.column().w_fill().gap(9).items_center().children(|ui| {
        ui.text(t!("intro-title")).text_size(26).font_semibold();
        if app.selected_project().is_none() {
            ui.text(t!("intro-no-project"))
                .w_fill()
                .text_align(Align::Center)
                .muted();
        }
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
                    .ghost()
                    .small()
                    .clicked()
            {
                let _ = app.run_demo_mvp();
            }
            if ui
                .button(t!("launch-fleet"))
                .icon(IconName::Layers)
                .ghost()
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
    if app.show_task_options {
        task_options(app, ui);
    }
    ui.column()
        .w_fill()
        .p(14)
        .gap(12)
        .bg(t.surface)
        .border(1, t.border)
        .rounded(21)
        .shadow(18, 4, t.foreground.alpha(0.06))
        .focus_within(|s| s.border(1, t.border_strong))
        .children(|ui| {
            let shortcut = message_input(
                ui,
                &mut app.task_prompt_input,
                t!("prompt"),
                t!("chat-draft"),
                6,
            );
            ui.row().w_fill().items_center().gap(6).children(|ui| {
                let settings = ui
                    .button(t!("chat-settings"))
                    .icon(if app.show_task_options {
                        IconName::Close
                    } else {
                        IconName::Plus
                    })
                    .icon_only()
                    .tooltip(t!("chat-settings"))
                    .ghost();
                if settings.clicked() {
                    app.show_task_options = !app.show_task_options;
                }
                // The controls share the available width even with the tools pane open.
                let compact = ui.available_width() < 490.0;
                project_picker(app, ui, compact);
                ui.spacer();
                agent_picker(app, ui, compact);
                let terminal = terminal_goal(&app.task_prompt_input).is_some();
                let disabled = (app.selected_project().is_none() && !terminal)
                    || app.task_prompt_input.trim().is_empty();
                let send = ui
                    .button(if terminal {
                        t!("term-chat")
                    } else {
                        t!("chat-send")
                    })
                    .icon(if terminal {
                        IconName::Terminal
                    } else {
                        IconName::ArrowUp
                    })
                    .icon_only()
                    .tooltip(if terminal {
                        t!("term-chat")
                    } else if app.selected_project().is_none() {
                        t!("chat-open-repo")
                    } else {
                        t!("chat-keyboard")
                    })
                    .primary()
                    .disabled(disabled)
                    .clicked();
                if !disabled && (send || shortcut) {
                    app.send_thread();
                }
            });
        });
}

fn compact_label(value: &str) -> String {
    if value.chars().count() <= 15 {
        value.to_owned()
    } else {
        format!("{}…", value.chars().take(14).collect::<String>())
    }
}

fn project_picker(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, compact: bool) {
    let project = app.selected_project();
    let text = project
        .map(|p| compact_label(&p.name))
        .unwrap_or_else(|| t!("chat-open-repo").to_string());
    let tip = project.map(|p| p.path.as_str()).unwrap_or(&text);
    let trigger = ui
        .button(&text)
        .icon(IconName::FolderOpen)
        .small()
        .ghost()
        .aria_label(t!("chat-open-repo"))
        .tooltip(tip)
        .disabled(app.opening_project);
    let trigger = if compact && project.is_some() {
        trigger.icon_only()
    } else {
        trigger.icon_end(IconName::ChevronDown)
    };
    let trigger = trigger.response();
    if app.projects.is_empty() {
        if trigger.clicked() {
            choose_folder(ui);
        }
        return;
    }
    let mut selected = None;
    ui.dropdown_menu(&trigger).side(Side::Top).children(|ui| {
        for project in &app.projects {
            ui.key(project.id.as_str(), |ui| {
                if ui
                    .menu_item(&project.name)
                    .icon(if app.selected_project_id.as_ref() == Some(&project.id) {
                        IconName::Check
                    } else {
                        IconName::Folder
                    })
                    .description(&project.path)
                    .clicked()
                {
                    selected = Some(project.id.clone());
                }
            });
        }
        ui.menu_separator();
        if ui
            .menu_item(t!("add-project"))
            .icon(IconName::FolderPlus)
            .clicked()
        {
            choose_folder(ui);
        }
    });
    if let Some(id) = selected {
        app.select_project(&id);
    }
}

fn choose_folder(ui: &mut Ui<'_>) {
    ui.show_file_dialog(
        "choose-repo",
        FileDialog::open_folder().title(t!("pick-git-repo").to_string()),
    );
}

fn agent_picker(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, compact: bool) {
    let name = agent_name(app, &app.selected_worker_adapter);
    let trigger = ui
        .button(compact_label(&name))
        .icon(IconName::Cpu)
        .small()
        .ghost()
        .aria_label(t!("chat-assignee"))
        .tooltip(&name);
    let trigger = if compact && name.chars().count() > 8 {
        trigger.icon_only()
    } else {
        trigger.icon_end(IconName::ChevronDown)
    };
    let trigger = trigger.response();
    let mut selected = None;
    ui.dropdown_menu(&trigger)
        .side(Side::Top)
        .align(Align::End)
        .children(|ui| {
            for (id, name) in adapter_options(app) {
                ui.key(id.as_str(), |ui| {
                    if ui
                        .menu_item(&name)
                        .icon(if app.selected_worker_adapter == id {
                            IconName::Check
                        } else {
                            IconName::Cpu
                        })
                        .clicked()
                    {
                        selected = Some(id.clone());
                    }
                });
            }
            ui.menu_separator();
            if ui
                .menu_item(t!("open-settings"))
                .icon(IconName::Settings)
                .clicked()
            {
                app.view_mode = ViewMode::Agents;
            }
        });
    if let Some(id) = selected {
        app.new_agent_chat(&id);
    }
}

fn task_options(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let adapters = adapter_options(app);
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

// Align the user's messages to the right. Short messages should have a short bubble.
fn user_turn(ui: &mut Ui<'_>, message: &str) {
    let t = ui.theme();
    let limit = (ui.available_width() * 0.76).max(120.0);
    let width = if message.len() > 512 {
        limit
    } else {
        let font = Font::ui(15.0);
        let measured = message
            .lines()
            .map(|line| ui.font_system().measure(font, line))
            .fold(0.0, f32::max);
        (measured.ceil() + 34.0).clamp(50.0, limit)
    };
    ui.row().w_fill().justify_end().children(|ui| {
        ui.column()
            .w(width)
            .px(16)
            .py(11)
            .bg(tinted(t.surface, t.accent, 0.085))
            .rounded(18)
            .children(|ui| {
                ui.text(message)
                    .text_size(15)
                    .line_height(24)
                    .w_fill()
                    .selectable();
            });
    });
}

fn conversation(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    ui.stack().fill().children(|ui| {
        // Appending live messages follows the bottom. Expanding old activity
        // must leave the disclosure and the reader's position in place.
        // Reserve a gutter for the jump button when the terminal shortens
        // the chat. The last visible line must still be readable.
        let scroll = ui.scroll().fill().px(44).py(14);
        let scroll = if task.status.is_running() {
            scroll.stick_to_end()
        } else {
            scroll
        };
        let (_, log) = scroll.children_with_response(|ui| {
            ui.column()
                .w_fill()
                .self_center()
                .max_w(READING_WIDTH)
                .gap(17)
                .children(|ui| {
                    user_turn(
                        ui,
                        if task.prompt.trim().is_empty() {
                            &task.title
                        } else {
                            &task.prompt
                        },
                    );
                    let mut start = 0;
                    for (index, entry) in task.timeline.iter().enumerate() {
                        if entry.kind == TimelineKind::Approval
                            && entry.title == "Human requested targeted repair"
                        {
                            render_reply(app, ui, task, &task.timeline[start..index]);
                            ui.key(("user", entry.id), |ui| user_turn(ui, &entry.detail));
                            start = index + 1;
                        }
                    }
                    render_reply(app, ui, task, &task.timeline[start..]);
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
        });
        let jump = std::mem::take(&mut app.jump_to_latest);
        if jump
            || (!ui.is_scrolled_to_end(&log)
                && ui
                    .button(t!("chat-latest"))
                    .icon(IconName::ArrowDown)
                    .icon_only()
                    .outline()
                    .tooltip(t!("chat-latest"))
                    .self_end()
                    .justify_self_end()
                    .mr(8)
                    .mb(6)
                    .clicked())
        {
            ui.scroll_to_end(&log);
        }
    });
}

// Each explicit follow-up gets a separate reply. Only fold completed activity,
// keeping failures and messages from external agents in the conversation.
fn render_reply(app: &CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord, log: &[TimelineEntry]) {
    let Some(first) = log.first() else { return };
    ui.key(("reply", first.id), |ui| {
        let entries: Vec<_> = log
            .iter()
            .enumerate()
            .filter(|(index, entry)| {
                entry.kind != TimelineKind::ReviewerMessage
                    || !log.get(index + 1).is_some_and(|next| {
                        next.kind == TimelineKind::ReviewVerdict
                            && (next.detail == entry.detail
                                || next
                                    .detail
                                    .strip_prefix(entry.detail.as_str())
                                    .is_some_and(|s| s.starts_with("\nNext step: ")))
                    })
            })
            .map(|(_, e)| e)
            .filter(|e| {
                matches!(
                    e.kind,
                    TimelineKind::WorkerMessage
                        | TimelineKind::ReviewerMessage
                        | TimelineKind::ReviewVerdict
                        | TimelineKind::Error
                ) || (e.kind == TimelineKind::CheckRun && e.passed.is_some())
            })
            .collect();
        let approved = entries
            .last()
            .is_some_and(|e| e.kind == TimelineKind::ReviewVerdict && e.passed == Some(true));
        if !approved || entries.iter().any(|e| e.kind == TimelineKind::Error) {
            render_entries(app, ui, task, &entries);
            return;
        }
        let scripted = |id: &str| matches!(id, "scripted-mvp" | "scripted-fast");
        let last_worker = entries
            .iter()
            .rev()
            .find(|e| e.kind == TimelineKind::WorkerMessage)
            .map(|e| e.id);
        let (steps, messages): (Vec<_>, Vec<_>) =
            entries.into_iter().partition(|entry| match entry.kind {
                TimelineKind::WorkerMessage => {
                    scripted(&task.worker_adapter_id) && Some(entry.id) != last_worker
                }
                TimelineKind::ReviewerMessage => scripted(&task.reviewer_adapter_id),
                TimelineKind::ReviewVerdict => entry.passed != Some(true),
                TimelineKind::CheckRun => true,
                _ => false,
            });
        if !steps.is_empty() {
            let checks = steps
                .iter()
                .filter(|e| e.kind == TimelineKind::CheckRun)
                .count();
            let label = if checks == 0 {
                t!("chat-activity")
            } else {
                t!("chat-checks", count = checks)
            };
            ui.collapsible(label).children(|ui| {
                ui.column()
                    .w_fill()
                    .gap(12)
                    .py(8)
                    .children(|ui| render_entries(app, ui, task, &steps));
            });
        }
        render_entries(app, ui, task, &messages);
    });
}

fn render_entries(
    app: &CpuiAgentApp,
    ui: &mut Ui<'_>,
    task: &TaskRecord,
    entries: &[&TimelineEntry],
) {
    let t = ui.theme();
    let mut last_speaker = None;
    for &entry in entries {
        ui.key(entry.id, |ui| match entry.kind {
            TimelineKind::WorkerMessage
            | TimelineKind::ReviewerMessage
            | TimelineKind::ReviewVerdict => {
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
                agent_turn(app, ui, task, entry, last_speaker != Some(speaker));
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
                    .text_color(if passed { t.success } else { t.danger });
                    ui.text(i18n::timeline_title(task, entry))
                        .text_sm()
                        .muted()
                        .w_fill();
                });
            }
            TimelineKind::Error => {
                ui.alert(i18n::timeline_detail(task, entry)).danger();
            }
            _ => {}
        });
    }
}

fn agent_turn(
    app: &CpuiAgentApp,
    ui: &mut Ui<'_>,
    task: &TaskRecord,
    entry: &TimelineEntry,
    heading: bool,
) {
    let t = ui.theme();
    let worker = entry.kind == TimelineKind::WorkerMessage;
    let verdict = entry.kind == TimelineKind::ReviewVerdict;
    let adapter = if worker {
        &task.worker_adapter_id
    } else {
        &task.reviewer_adapter_id
    };
    ui.column().w_fill().gap(7).children(|ui| {
        if heading {
            ui.row().w_fill().items_center().gap(7).children(|ui| {
                ui.icon(if worker {
                    IconName::Sparkle
                } else {
                    IconName::ShieldCheck
                })
                .size(15)
                .text_color(if worker { t.accent } else { t.muted_foreground });
                ui.text(agent_name(app, adapter))
                    .text_size(13)
                    .font_semibold()
                    .truncate()
                    .tooltip(adapter);
                if !worker {
                    ui.text(t!("reviewer")).text_sm().muted();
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
                .text_size(15)
                .line_height(24)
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
    let worker_available = app
        .adapter_infos
        .iter()
        .any(|a| a.id == task.worker_adapter_id);
    let available = worker_available
        && app
            .adapter_infos
            .iter()
            .any(|a| a.id == task.reviewer_adapter_id);
    let can_repair = available
        && (awaiting
            || (failed
                && task
                    .worktree
                    .as_ref()
                    .is_some_and(|wt| wt.worktree_path.exists())));

    if !active && !awaiting && !failed && !interrupted {
        if worker_available && task.status != TaskStatus::Merging {
            let name = agent_name(app, &task.worker_adapter_id);
            if ui
                .button(t!("chat-another-with", agent = name))
                .icon(IconName::Edit)
                .ghost()
                .small()
                .self_center()
                .clicked()
            {
                app.new_agent_chat(&task.worker_adapter_id);
            }
        }
        return;
    }
    if !available
        && !active
        && ui
            .button(t!("agent-disabled-help"))
            .icon(IconName::Settings)
            .ghost()
            .small()
            .clicked()
    {
        app.view_mode = ViewMode::Agents;
    }

    task_actions(app, ui, task, active, awaiting, interrupted && available);
    if active || can_repair {
        ui.column()
            .w_fill()
            .p(13)
            .gap(9)
            .bg(t.surface)
            .border(1, t.border)
            .rounded(21)
            .shadow(18, 4, t.foreground.alpha(0.06))
            .focus_within(|s| s.border(1, t.border_strong))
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
                    5,
                );
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.icon(IconName::Cpu)
                        .size(14)
                        .text_color(t.muted_foreground);
                    ui.text(agent_name(app, &task.worker_adapter_id))
                        .text_sm()
                        .truncate()
                        .w_fill()
                        .muted()
                        .tooltip(&task.worker_adapter_id);
                    let terminal = terminal_goal(&app.repair_instruction_input).is_some();
                    if can_repair || terminal {
                        let empty = app.repair_instruction_input.trim().is_empty();
                        let send = ui
                            .button(if terminal {
                                t!("term-chat")
                            } else {
                                t!("request-repair")
                            })
                            .icon(if terminal {
                                IconName::Terminal
                            } else {
                                IconName::ArrowUp
                            })
                            .icon_only()
                            .tooltip(if terminal {
                                t!("term-chat")
                            } else {
                                t!("chat-keyboard")
                            })
                            .primary()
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
}

fn task_actions(
    app: &mut CpuiAgentApp,
    ui: &mut Ui<'_>,
    task: &TaskRecord,
    active: bool,
    awaiting: bool,
    interrupted: bool,
) {
    let compact = ui.available_width() < 510.0;
    ui.row()
        .w_fill()
        .gap(8)
        .items_center()
        .flex_wrap()
        .children(|ui| {
            if !task.diff.files.is_empty() {
                let label = t!("chat-changes", count = task.diff.files.len());
                let button = ui
                    .button(&label)
                    .icon(IconName::FileDiff)
                    .small()
                    .ghost()
                    .tooltip(&label);
                let button = if compact { button.icon_only() } else { button };
                if button.clicked() {
                    app.active_tab = DetailTab::DiffReview;
                    app.inspector_open = true;
                }
            }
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
                    app.dock.group.suspend();
                    action = Some(engine.cancel_task(&task.id));
                }
            } else {
                if ui
                    .button(t!("reject-discard"))
                    .icon(IconName::Trash)
                    .ghost()
                    .small()
                    .clicked()
                {
                    app.dock.group.suspend();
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
                    app.dock.group.suspend();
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
}
