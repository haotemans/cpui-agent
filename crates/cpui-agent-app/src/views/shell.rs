use cpui::{IconName, Ui, t};
use cpui_agent_persistence::UiLanguage;
use cpui_agent_tools::ShellBlockStatus;

use crate::app::{CpuiAgentApp, SHELL_POLICY_OPTIONS, SHELL_SCOPE_OPTIONS, tinted};
use crate::i18n::choices;

pub fn render_shell(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let is_running = app.dock.group.commands.running_id.is_some();
    ui.column().fill().px(14).pb(8).gap(6).children(|ui| {
        let (cwd, scope_label) = app.resolved_shell_cwd();
        let disabled = is_running || cwd.as_os_str().is_empty();
        let path = cwd.display().to_string();
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            if app.selected_task_id.is_some() {
                if ui
                    .select(
                        &mut app.dock.group.commands.scope,
                        &choices(SHELL_SCOPE_OPTIONS),
                    )
                    .small()
                    .w(140)
                    .tooltip(t!("scope"))
                    .changed()
                {
                    app.dock.group.commands.pending_approval = None;
                }
            } else {
                ui.icon(IconName::FolderOpen).size(14);
            }
            ui.text(&scope_label)
                .text_sm()
                .muted()
                .truncate()
                .w_fill()
                .tooltip(&path);
            if ui
                .select(
                    &mut app.dock.group.commands.policy,
                    &choices(SHELL_POLICY_OPTIONS),
                )
                .small()
                .w(145)
                .tooltip(t!("shell-policy"))
                .changed()
            {
                app.dock.group.commands.pending_approval = None;
            }
            if ui
                .button(t!("clear-blocks"))
                .icon(IconName::Trash)
                .icon_only()
                .ghost()
                .small()
                .tooltip(t!("clear-blocks"))
                .disabled(app.dock.group.commands.blocks.is_empty() || is_running)
                .clicked()
            {
                app.dock.group.commands.blocks.clear();
            }
        });
        if app.dock.group.commands.pending_approval.is_some() {
            render_approval(app, ui);
        } else {
            render_commands(app, ui);
        }
        ui.row().w_fill().items_center().gap(7).children(|ui| {
            let t = ui.theme();
            ui.icon(IconName::ChevronRight)
                .size(15)
                .text_color(t.accent);
            let submit = ui
                .text_input(&mut app.dock.group.commands.command_input)
                .mono()
                .placeholder(t!("terminal-hint"))
                .unframed()
                .w_fill()
                .submitted();
            if is_running {
                if ui
                    .button(t!("stop-command"))
                    .icon(IconName::Stop)
                    .danger()
                    .small()
                    .clicked()
                {
                    app.cancel_shell_command();
                }
            } else {
                let check = app
                    .selected_task()
                    .map(|task| &task.check_command)
                    .unwrap_or(&app.check_command_input)
                    .clone();
                let quick = ui
                    .button(t!("terminal-presets"))
                    .icon(IconName::Zap)
                    .icon_only()
                    .tooltip(t!("terminal-presets"))
                    .small()
                    .ghost()
                    .disabled(disabled)
                    .response();
                ui.dropdown_menu(&quick)
                    .side(cpui::Side::Top)
                    .children(|ui| {
                        for command in ["git status", "git diff --stat"] {
                            if ui.menu_item(command).clicked() {
                                app.run_shell_preset(command.to_owned());
                            }
                        }
                        if !check.trim().is_empty() && ui.menu_item(t!("terminal-check")).clicked()
                        {
                            app.run_shell_preset(check.clone());
                        }
                    });
                let blocked = disabled || app.dock.group.commands.command_input.trim().is_empty();
                let run = ui
                    .button(t!("run-command"))
                    .icon(IconName::Play)
                    .icon_only()
                    .tooltip(t!("run-command"))
                    .small()
                    .primary()
                    .disabled(blocked)
                    .clicked();
                if !blocked && (submit || run) {
                    app.submit_shell_command();
                }
            }
        });
    });
}

fn render_approval(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    if let Some((blocked_cmd, reason, risk, path, _)) =
        app.dock.group.commands.pending_approval.clone()
    {
        ui.column()
            .fill()
            .gap(4)
            .px(8)
            .bg(tinted(t.surface, t.warning, 0.08))
            .children(|ui| {
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.icon(IconName::Shield).size(14).text_color(t.warning);
                    let info = format!(
                        "{} · {} · {}",
                        guard_text(&risk),
                        guard_text(&reason),
                        path.display()
                    );
                    ui.text(&info).text_sm().w_fill().truncate().tooltip(&info);
                    if ui.button(t!("dismiss")).ghost().small().clicked() {
                        app.dock.group.commands.pending_approval = None;
                    }
                    if ui.button(t!("approve-run")).danger().small().clicked() {
                        app.approve_pending_shell_command();
                    }
                });
                ui.scroll().fill().children(|ui| {
                    ui.text(&blocked_cmd).mono().text_sm().w_fill().selectable();
                });
            });
    }
}

fn render_commands(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    if app.dock.group.commands.blocks.is_empty() && app.dock.group.commands.running_id.is_none() {
        ui.column().fill().py(4).children(|ui| {
            let (cwd, _) = app.resolved_shell_cwd();
            ui.text(cwd.display())
                .text_sm()
                .mono()
                .muted()
                .w_fill()
                .truncate();
            ui.text(t!("terminal-guarded-help"))
                .text_sm()
                .muted()
                .w_fill();
        });
        return;
    }
    let mut inject_prompt = None;
    let mut inject_repair = None;
    ui.scroll().fill().gap(10).stick_to_end().children(|ui| {
        for block in &app.dock.group.commands.blocks {
            let id = &block.id;
            ui.key(id.as_str(), |ui| {
                ui.column().w_fill().gap(6).py(4).children(|ui| {
                    ui.row().w_fill().items_center().gap(4).children(|ui| {
                        ui.text(id).mono().text_sm().muted();
                        let exit_label = block
                            .exit_code
                            .map(|c| t!("exit-code", code = c).to_string())
                            .unwrap_or_else(|| block_status(block.status).to_string());
                        let badge = ui.badge(exit_label);
                        match block.status {
                            ShellBlockStatus::Succeeded => {
                                badge.success();
                            }
                            ShellBlockStatus::Failed | ShellBlockStatus::TimedOut => {
                                badge.danger();
                            }
                            _ => {
                                badge.warning();
                            }
                        }
                        ui.spacer();
                        if ui
                            .button(t!("block-prompt", id = id))
                            .icon(IconName::Send)
                            .icon_only()
                            .ghost()
                            .small()
                            .tooltip(t!("terminal-attach", id = id))
                            .clicked()
                        {
                            inject_prompt = Some((
                                block.to_ai_context_markdown(),
                                t!("block-label", id = id).to_string(),
                            ));
                        }
                        if ui
                            .button(t!("block-repair", id = id))
                            .icon(IconName::Wrench)
                            .icon_only()
                            .ghost()
                            .small()
                            .tooltip(t!("terminal-attach-repair", id = id))
                            .disabled(app.selected_task().is_none())
                            .clicked()
                        {
                            inject_repair = Some((
                                block.to_ai_context_markdown(),
                                t!("block-label", id = id).to_string(),
                            ));
                        }
                        if ui
                            .button(t!("block-copy", id = id))
                            .icon(IconName::Copy)
                            .icon_only()
                            .ghost()
                            .small()
                            .tooltip(t!("block-copy", id = id))
                            .clicked()
                        {
                            ui.copy_text(block.to_ai_context_markdown());
                        }
                    });
                    ui.text(&block.cwd)
                        .w_fill()
                        .text_sm()
                        .muted()
                        .truncate()
                        .tooltip(&block.cwd);
                    ui.text(format!("$ {}", block.command))
                        .mono()
                        .w_fill()
                        .font_semibold()
                        .selectable();
                    if !block.stdout.trim().is_empty() {
                        super::workspace::render_output(ui, &block.stdout);
                    }
                    if !block.stderr.trim().is_empty() {
                        ui.text(t!("block-stderr"))
                            .text_sm()
                            .font_semibold()
                            .text_color(t.danger);
                        super::workspace::render_output(ui, &block.stderr);
                    }
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(6)
                        .flex_wrap()
                        .children(|ui| {
                            ui.text(t!("elapsed", ms = block.duration_ms))
                                .text_sm()
                                .muted();
                            if block.redacted_secrets > 0 {
                                ui.badge(t!("redacted", count = block.redacted_secrets))
                                    .icon(IconName::ShieldCheck)
                                    .warning();
                            }
                            if block.truncated {
                                ui.badge(t!("truncated"));
                            }
                        });
                    if app.language == UiLanguage::English {
                        ui.text(&block.ai_summary).text_sm().w_fill().muted();
                    } else {
                        ui.text(t!(
                            "block-summary",
                            status = block_status(block.status).to_string(),
                            lines = block.stdout.lines().count()
                        ))
                        .text_sm()
                        .w_fill()
                        .muted();
                    }
                });
                ui.separator();
            });
        }
        if let Some(run_id) = &app.dock.group.commands.running_id {
            ui.key(run_id.as_str(), |ui| {
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.spinner().size(14);
                    ui.text(format!("$ {}", app.dock.group.commands.running_command))
                        .mono()
                        .w_fill();
                });
                if !app.dock.group.commands.running_output.is_empty() {
                    ui.text(app.dock.group.commands.running_output.join("\n"))
                        .mono()
                        .text_sm()
                        .w_fill()
                        .selectable();
                }
            });
        }
    });
    if let Some((text, label)) = inject_prompt {
        app.inject_context_to_prompt(&text, &label);
    }
    if let Some((text, label)) = inject_repair {
        app.inject_context_to_repair(&text, &label);
    }
}

fn block_status(status: ShellBlockStatus) -> cpui::i18n::Message<'static> {
    match status {
        ShellBlockStatus::Running => t!("block-running"),
        ShellBlockStatus::Succeeded => t!("block-ok"),
        ShellBlockStatus::Failed => t!("block-failed"),
        ShellBlockStatus::Cancelled => t!("block-cancelled"),
        ShellBlockStatus::TimedOut => t!("block-timeout"),
    }
}

// The policy engine owns the decision. Keep any new or unrecognized warning visible verbatim.
fn guard_text(text: &str) -> String {
    match text {
        "critical" => t!("risk-critical"),
        "high" => t!("risk-high"),
        "medium" => t!("risk-medium"),
        "Recursive deletion targeting root path" => t!("guard-delete-root"),
        "Recursive deletion targeting home directory" => t!("guard-delete-home"),
        "Wildcard recursive deletion" => t!("guard-delete-all"),
        "Force-push can overwrite remote history" => t!("guard-force-push"),
        "Hard reset discards uncommitted work" => t!("guard-hard-reset"),
        "Clean deletes untracked files and folders" => t!("guard-clean"),
        "Raw block write command" => t!("guard-raw-write"),
        "Filesystem formatting command" => t!("guard-filesystem"),
        "System shutdown command" => t!("guard-shutdown"),
        "System reboot command" => t!("guard-reboot"),
        "Disk format command" => t!("guard-format"),
        "Recursive Windows file deletion" => t!("guard-delete-files"),
        "Recursive Windows directory deletion" => t!("guard-delete-dir"),
        "Piping remote/generated content directly into a shell" => t!("guard-pipe"),
        "Output redirection writes files under Safe Read-Only mode" => t!("guard-redirect"),
        "Command is outside the Safe Read-Only allowlist" => t!("guard-read-only"),
        _ => return text.to_string(),
    }
    .to_string()
}
