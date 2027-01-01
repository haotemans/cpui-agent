use cpui::{IconName, Ui, t};
use cpui_agent_persistence::UiLanguage;
use cpui_agent_tools::ShellBlockStatus;

use crate::app::{CpuiAgentApp, SHELL_POLICY_OPTIONS, SHELL_SCOPE_OPTIONS, tinted};
use crate::i18n::choices;

pub fn render_shell(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let (cwd, scope_label) = app.resolved_shell_cwd();
    let is_running = app.shell_running_id.is_some();

    ui.column()
        .fill()
        .p(16)
        .gap(12)
        .bg(t.background)
        .children(|ui| {
            // Header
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
                    ui.icon(IconName::Terminal).size(18).text_color(t.accent);
                    ui.heading(t!("nav-shell"));
                    ui.badge(scope_label).icon(IconName::GitBranch);

                    ui.spacer();

                    ui.text(t!("scope")).text_sm().muted();
                    ui.select(&mut app.shell_scope, &choices(SHELL_SCOPE_OPTIONS))
                        .w(150)
                        .small();

                    ui.text(t!("shell-policy")).text_sm().muted();
                    ui.select(&mut app.shell_policy, &choices(SHELL_POLICY_OPTIONS))
                        .w(150)
                        .small();

                    if ui
                        .button(t!("clear-blocks"))
                        .icon(IconName::Trash)
                        .outline()
                        .small()
                        .disabled(app.shell_blocks.is_empty() || is_running)
                        .clicked()
                    {
                        app.shell_blocks.clear();
                    }
                });

            ui.text(t!("cwd", path = cwd.display().to_string()))
                .text_sm()
                .mono()
                .muted();

            // Command bar
            ui.column()
                .w_fill()
                .p(12)
                .gap(8)
                .bg(t.surface)
                .border(1, t.border)
                .rounded_lg()
                .children(|ui| {
                    let mut submit_now = false;
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        let resp = ui
                            .text_input(&mut app.shell_command_input)
                            .placeholder(t!("command-hint"))
                            .mono()
                            .w_fill()
                            .small();
                        if resp.submitted() {
                            submit_now = true;
                        }

                        if is_running {
                            ui.spinner().size(14);
                            if ui
                                .button(t!("stop-command"))
                                .icon(IconName::Stop)
                                .danger()
                                .small()
                                .clicked()
                            {
                                app.cancel_shell_command();
                            }
                        } else if ui
                            .button(t!("run-command"))
                            .icon(IconName::Play)
                            .primary()
                            .small()
                            .disabled(app.shell_command_input.trim().is_empty())
                            .clicked()
                        {
                            submit_now = true;
                        }
                    });
                    if submit_now {
                        app.submit_shell_command(false);
                    }

                    ui.row()
                        .w_fill()
                        .gap(6)
                        .items_center()
                        .flex_wrap()
                        .children(|ui| {
                            ui.text(t!("quick")).text_sm().muted();
                            if ui
                                .button("git status")
                                .outline()
                                .small()
                                .disabled(is_running)
                                .clicked()
                            {
                                app.run_shell_preset("git status".to_string());
                            }
                            if ui
                                .button("git diff --stat")
                                .outline()
                                .small()
                                .disabled(is_running)
                                .clicked()
                            {
                                app.run_shell_preset("git diff --stat".to_string());
                            }
                            let check_cmd = app.check_command_input.clone();
                            if ui
                                .button(t!("run-check"))
                                .outline()
                                .small()
                                .disabled(is_running || check_cmd.trim().is_empty())
                                .clicked()
                            {
                                app.run_shell_preset(check_cmd);
                            }
                        });
                });

            // Safety policy approval banner
            if let Some((blocked_cmd, reason, risk)) = app.shell_pending_approval.clone() {
                ui.column()
                    .w_fill()
                    .p(12)
                    .gap(8)
                    .bg(tinted(t.surface, t.warning, 0.12))
                    .border(1, t.warning)
                    .rounded_lg()
                    .children(|ui| {
                        ui.alert(t!(
                            "policy-warning",
                            risk = guard_text(&risk),
                            reason = guard_text(&reason),
                            command = &blocked_cmd
                        ))
                        .warning();
                        ui.row().gap(8).items_center().children(|ui| {
                            if ui
                                .button(t!("approve-run"))
                                .icon(IconName::Shield)
                                .danger()
                                .small()
                                .clicked()
                            {
                                app.approve_pending_shell_command();
                            }
                            if ui.button(t!("dismiss")).outline().small().clicked() {
                                app.shell_pending_approval = None;
                            }
                        });
                    });
            }

            // Structured blocks list (newest first)
            let mut inject_prompt: Option<(String, String)> = None;
            let mut inject_repair: Option<(String, String)> = None;

            ui.scroll().fill().gap(10).children(|ui| {
                if let Some(run_id) = &app.shell_running_id {
                    ui.column()
                        .w_fill()
                        .p(12)
                        .gap(6)
                        .bg(tinted(t.surface, t.accent, 0.06))
                        .border(1, t.accent)
                        .rounded_lg()
                        .children(|ui| {
                            ui.row().gap(8).items_center().children(|ui| {
                                ui.spinner().size(14);
                                ui.badge(run_id.clone()).primary();
                                ui.text(app.shell_running_command.clone()).mono();
                            });
                            if !app.shell_running_output.is_empty() {
                                ui.text(app.shell_running_output.join("\n"))
                                    .text_sm()
                                    .mono();
                            }
                        });
                }

                if app.shell_blocks.is_empty() && app.shell_running_id.is_none() {
                    ui.empty(t!("terminal-empty"))
                        .icon(IconName::Terminal)
                        .description(t!("terminal-help"));
                    return;
                }

                for block in app.shell_blocks.iter().rev() {
                    let bid = block.id.clone();
                    let md = block.to_ai_context_markdown();
                    ui.key(bid.as_str(), |ui| {
                        let status_border = match block.status {
                            ShellBlockStatus::Succeeded => t.border,
                            ShellBlockStatus::Failed | ShellBlockStatus::TimedOut => t.danger,
                            _ => t.warning,
                        };
                        ui.column()
                            .w_fill()
                            .p(12)
                            .gap(8)
                            .bg(t.surface)
                            .border(1, status_border)
                            .rounded_lg()
                            .children(|ui| {
                                ui.row()
                                    .w_fill()
                                    .items_center()
                                    .justify_between()
                                    .gap(8)
                                    .flex_wrap()
                                    .children(|ui| {
                                        ui.row().gap(6).items_center().flex_wrap().children(|ui| {
                                            ui.badge(bid.clone());
                                            ui.text(block.command.clone()).mono().font_semibold();
                                            let exit_label = block
                                                .exit_code
                                                .map(|c| t!("exit-code", code = c).to_string())
                                                .unwrap_or_else(|| {
                                                    block_status(block.status).to_string()
                                                });
                                            match block.status {
                                                ShellBlockStatus::Succeeded => {
                                                    ui.badge(exit_label).success();
                                                }
                                                ShellBlockStatus::Failed
                                                | ShellBlockStatus::TimedOut => {
                                                    ui.badge(exit_label).danger();
                                                }
                                                _ => {
                                                    ui.badge(exit_label).warning();
                                                }
                                            }
                                            ui.badge(t!("elapsed", ms = block.duration_ms));
                                            if block.redacted_secrets > 0 {
                                                ui.badge(t!(
                                                    "redacted",
                                                    count = block.redacted_secrets
                                                ))
                                                .icon(IconName::ShieldCheck)
                                                .warning();
                                            }
                                            if block.truncated {
                                                ui.badge(t!("truncated"));
                                            }
                                        });

                                        ui.row().gap(6).items_center().children(|ui| {
                                            if ui
                                                .button(t!("block-prompt", id = &bid))
                                                .icon(IconName::Send)
                                                .outline()
                                                .small()
                                                .clicked()
                                            {
                                                inject_prompt = Some((
                                                    md.clone(),
                                                    t!("block-label", id = &bid).to_string(),
                                                ));
                                            }
                                            if ui
                                                .button(t!("block-repair", id = &bid))
                                                .icon(IconName::Wrench)
                                                .outline()
                                                .small()
                                                .clicked()
                                            {
                                                inject_repair = Some((
                                                    md.clone(),
                                                    t!("block-label", id = &bid).to_string(),
                                                ));
                                            }
                                            if ui
                                                .button(t!("block-copy", id = &bid))
                                                .icon(IconName::Copy)
                                                .outline()
                                                .small()
                                                .clicked()
                                            {
                                                ui.copy_text(md.clone());
                                            }
                                        });
                                    });

                                if app.language == UiLanguage::English {
                                    ui.text(&block.ai_summary).text_sm().muted();
                                } else {
                                    ui.text(t!(
                                        "block-summary",
                                        status = block_status(block.status).to_string(),
                                        lines = block.stdout.lines().count()
                                    ))
                                    .text_sm()
                                    .muted();
                                }

                                if !block.stdout.trim().is_empty() {
                                    ui.column()
                                        .w_fill()
                                        .p(8)
                                        .bg(t.muted)
                                        .border(1, t.border)
                                        .rounded_md()
                                        .children(|ui| {
                                            ui.text(block.stdout.clone()).text_sm().mono();
                                        });
                                }
                                if !block.stderr.trim().is_empty() {
                                    ui.column()
                                        .w_fill()
                                        .p(8)
                                        .bg(tinted(t.surface, t.danger, 0.08))
                                        .border(1, t.danger)
                                        .rounded_md()
                                        .children(|ui| {
                                            ui.text(t!("block-stderr")).text_sm().font_semibold();
                                            ui.text(block.stderr.clone()).text_sm().mono();
                                        });
                                }
                            });
                    });
                }
            });

            if let Some((text, label)) = inject_prompt {
                app.inject_context_to_prompt(&text, &label);
            }
            if let Some((text, label)) = inject_repair {
                app.inject_context_to_repair(&text, &label);
            }
        });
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
