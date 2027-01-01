use cpui::{IconName, Ui};
use cpui_agent_tools::ShellBlockStatus;

use crate::app::{CpuiAgentApp, SHELL_POLICY_OPTIONS, SHELL_SCOPE_OPTIONS, tinted};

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
                    ui.heading("AI Shell");
                    ui.badge(scope_label).icon(IconName::GitBranch);

                    ui.spacer();

                    ui.text("Scope").text_sm().muted();
                    ui.select(&mut app.shell_scope, &SHELL_SCOPE_OPTIONS)
                        .w(150)
                        .small();

                    ui.text("Policy").text_sm().muted();
                    ui.select(&mut app.shell_policy, &SHELL_POLICY_OPTIONS)
                        .w(150)
                        .small();

                    if ui
                        .button("Clear Blocks")
                        .icon(IconName::Trash)
                        .outline()
                        .small()
                        .disabled(app.shell_blocks.is_empty() || is_running)
                        .clicked()
                    {
                        app.shell_blocks.clear();
                    }
                });

            ui.text(format!("Working directory: {}", cwd.display()))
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
                            .placeholder("Enter command for AI Shell (structured output + secret redaction)...")
                            .mono()
                            .w_fill()
                            .small();
                        if resp.submitted() {
                            submit_now = true;
                        }

                        if is_running {
                            ui.spinner().size(14);
                            if ui
                                .button("Stop Command")
                                .icon(IconName::Stop)
                                .danger()
                                .small()
                                .clicked()
                            {
                                app.cancel_shell_command();
                            }
                        } else if ui
                            .button("Run Command")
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
                            ui.text("Quick:").text_sm().muted();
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
                                .button("Run Check Command")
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
                        ui.alert(format!(
                            "Policy guard ({risk} risk): {reason} — `{blocked_cmd}`"
                        ))
                        .warning();
                        ui.row().gap(8).items_center().children(|ui| {
                            if ui
                                .button("Approve & Run")
                                .icon(IconName::Shield)
                                .danger()
                                .small()
                                .clicked()
                            {
                                app.approve_pending_shell_command();
                            }
                            if ui.button("Dismiss").outline().small().clicked() {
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
                    ui.empty("AI-native structured shell")
                        .icon(IconName::Terminal)
                        .description(
                            "Run commands scoped to your isolated worktree or project root. Output is structured into blocks, secrets are redacted automatically, destructive commands pause for approval, and every block can be attached straight to an AI task prompt or repair instruction.",
                        );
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
                                                .map(|c| format!("exit {c}"))
                                                .unwrap_or_else(|| block.status.label().to_string());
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
                                            ui.badge(format!("{} ms", block.duration_ms));
                                            if block.redacted_secrets > 0 {
                                                ui.badge(format!(
                                                    "{} redacted",
                                                    block.redacted_secrets
                                                ))
                                                .icon(IconName::ShieldCheck)
                                                .warning();
                                            }
                                            if block.truncated {
                                                ui.badge("truncated");
                                            }
                                        });

                                        ui.row().gap(6).items_center().children(|ui| {
                                            if ui
                                                .button(format!("Prompt {bid}"))
                                                .icon(IconName::Send)
                                                .outline()
                                                .small()
                                                .clicked()
                                            {
                                                inject_prompt =
                                                    Some((md.clone(), format!("shell {bid}")));
                                            }
                                            if ui
                                                .button(format!("Repair {bid}"))
                                                .icon(IconName::Wrench)
                                                .outline()
                                                .small()
                                                .clicked()
                                            {
                                                inject_repair =
                                                    Some((md.clone(), format!("shell {bid}")));
                                            }
                                            if ui
                                                .button(format!("Copy {bid}"))
                                                .icon(IconName::Copy)
                                                .outline()
                                                .small()
                                                .clicked()
                                            {
                                                ui.copy_text(md.clone());
                                            }
                                        });
                                    });

                                ui.text(block.ai_summary.clone()).text_sm().muted();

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
                                            ui.text("STDERR").text_sm().font_semibold();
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
