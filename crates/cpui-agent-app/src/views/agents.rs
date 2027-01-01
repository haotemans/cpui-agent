use cpui::{IconName, Ui, t};
use cpui_agent_runtime::{AgentProtocol, PromptPolicy, render_preview_brief};

use crate::app::{CAPABILITY_OPTIONS, CpuiAgentApp, PROTOCOL_OPTIONS, STANCE_OPTIONS, tinted};
use crate::i18n::choices;

pub fn render_agents(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let detected_count = app.agent_probes.values().filter(|p| p.installed).count();
    let enabled_count = app.agent_profiles.iter().filter(|p| p.enabled).count();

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
                    ui.icon(IconName::Plug).size(18).text_color(t.accent);
                    ui.heading(t!("agents-title"));
                    ui.badge(t!("agents-detected", count = detected_count));
                    ui.badge(t!("agents-enabled", count = enabled_count))
                        .primary();
                    ui.spacer();
                    if app.scanning_agents {
                        ui.spinner().size(14);
                    }
                    if ui
                        .button(t!("scan-installed"))
                        .icon(IconName::Search)
                        .outline()
                        .small()
                        .disabled(app.scanning_agents)
                        .clicked()
                    {
                        app.scan_agents();
                    }
                });

            ui.scroll().fill().gap(12).children(|ui| {
                render_native_agent_card(app, ui);
                render_catalog_section(app, ui);
                render_custom_agent_form(app, ui);
            });
        });
}

fn render_native_agent_card(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let mut changed = false;

    ui.column()
        .w_fill()
        .p(14)
        .gap(10)
        .bg(tinted(t.surface, t.accent, 0.05))
        .border(1, t.accent)
        .rounded_lg()
        .children(|ui| {
            ui.row()
                .w_fill()
                .items_center()
                .justify_between()
                .gap(8)
                .flex_wrap()
                .children(|ui| {
                    ui.row().gap(8).items_center().children(|ui| {
                        ui.icon(IconName::Cpu).size(16).text_color(t.accent);
                        ui.heading(t!("native-title"));
                        ui.badge("native-agent").primary();
                    });
                    if ui
                        .button(t!("preview-prompt"))
                        .icon(IconName::Eye)
                        .outline()
                        .small()
                        .clicked()
                    {
                        app.show_prompt_preview = !app.show_prompt_preview;
                    }
                });

            ui.text(t!("native-help")).text_sm().muted();

            ui.row()
                .w_fill()
                .gap(10)
                .items_center()
                .flex_wrap()
                .children(|ui| {
                    ui.text(t!("stance")).text_sm().muted();
                    if ui
                        .select(
                            &mut app.native_agent_config.stance,
                            &choices(STANCE_OPTIONS),
                        )
                        .w(165)
                        .small()
                        .changed()
                    {
                        changed = true;
                    }

                    ui.text(t!("calibration")).text_sm().muted();
                    if ui
                        .select(
                            &mut app.native_agent_config.capability_tier,
                            &choices(CAPABILITY_OPTIONS),
                        )
                        .w(240)
                        .small()
                        .changed()
                    {
                        changed = true;
                    }

                    ui.text(t!("model-hint")).text_sm().muted();
                    if ui
                        .text_input(&mut app.native_agent_config.model_hint)
                        .placeholder("astra")
                        .w(120)
                        .small()
                        .changed()
                    {
                        changed = true;
                    }
                });

            ui.row().w_fill().gap(8).items_center().children(|ui| {
                ui.text(t!("adaptive-guidance")).text_sm().muted();
                if ui
                    .text_input(&mut app.native_agent_config.custom_notes)
                    .placeholder(t!("guidance-hint"))
                    .w_fill()
                    .small()
                    .changed()
                {
                    changed = true;
                }
            });

            if app.show_prompt_preview {
                let policy = PromptPolicy {
                    capability_tier: app.native_agent_config.capability_tier,
                    model_hint: app.native_agent_config.model_hint.clone(),
                    stance: app.native_agent_config.stance,
                    custom_notes: app.native_agent_config.custom_notes.clone(),
                };
                let preview = render_preview_brief(&policy, &app.task_prompt_input);
                ui.column()
                    .w_fill()
                    .p(10)
                    .gap(4)
                    .bg(t.surface)
                    .border(1, t.border)
                    .rounded_md()
                    .children(|ui| {
                        ui.text(t!("preview-title"))
                            .text_sm()
                            .font_semibold()
                            .muted();
                        ui.text(preview).text_sm().mono();
                    });
            }
        });

    if changed {
        app.sync_native_to_orchestrator();
        app.refresh_adapter_infos();
    }
}

fn render_catalog_section(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let mut action_install: Option<String> = None;
    let mut action_test: Option<String> = None;
    let mut action_toggle: Option<String> = None;
    let mut action_remove: Option<String> = None;
    let mut sync_needed = false;

    ui.text(t!("catalog-title"))
        .text_sm()
        .font_semibold()
        .muted();

    let count = app.agent_profiles.len();
    for idx in 0..count {
        let id = app.agent_profiles[idx].id.clone();
        let display_name = app.agent_profiles[idx].display_name.clone();
        let profile = &app.agent_profiles[idx];
        let description = match (profile.builtin_catalog, profile.id.as_str()) {
            (true, "pi") => t!("catalog-pi").to_string(),
            (true, "claude") => t!("catalog-claude").to_string(),
            (true, "codex") => t!("catalog-codex").to_string(),
            (true, "gemini") => t!("catalog-gemini").to_string(),
            (true, "opencode") => t!("catalog-opencode").to_string(),
            (true, "aider") => t!("catalog-aider").to_string(),
            (false, _) if profile.description == "User-registered custom agent CLI." => {
                t!("catalog-custom").to_string()
            }
            _ => profile.description.clone(),
        };
        let program = app.agent_profiles[idx].program.clone();
        let protocol = app.agent_profiles[idx].protocol;
        let enabled = app.agent_profiles[idx].enabled;
        let builtin = app.agent_profiles[idx].builtin_catalog;
        let probe = app.agent_probes.get(&id).cloned();
        let logs = app.agent_install_logs.get(&id).cloned();
        let is_installing_this = app.installing_agent_id.as_deref() == Some(id.as_str());
        let install_busy = app.installing_agent_id.is_some();

        ui.key(id.as_str(), |ui| {
            ui.column()
                .w_fill()
                .p(12)
                .gap(8)
                .bg(t.surface)
                .border(1, if enabled { t.accent } else { t.border })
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
                                ui.text(display_name).font_semibold();
                                ui.badge(id.clone());
                                ui.badge(match protocol {
                                    AgentProtocol::CliPrompt => t!("protocol-cli"),
                                    AgentProtocol::PiJsonl => t!("protocol-pi"),
                                });
                                if enabled {
                                    ui.badge(t!("agent-active")).primary();
                                }
                                if let Some(p) = &probe {
                                    if p.installed {
                                        ui.badge(t!("agent-installed")).success();
                                    } else {
                                        ui.badge(t!("agent-not-found"));
                                    }
                                }
                            });

                            ui.row().gap(6).items_center().flex_wrap().children(|ui| {
                                ui.text(t!("agent-tier")).text_sm().muted();
                                if ui
                                    .select(
                                        &mut app.agent_profiles[idx].capability_tier,
                                        &choices(CAPABILITY_OPTIONS),
                                    )
                                    .w(210)
                                    .small()
                                    .changed()
                                {
                                    sync_needed = true;
                                }
                            });
                        });

                    ui.text(description).text_sm().muted();

                    let meta_line = match &probe {
                        Some(p) if p.installed => {
                            let ver = p
                                .version
                                .clone()
                                .unwrap_or_else(|| t!("version-unknown").to_string());
                            let path = p.resolved_path.as_deref().unwrap_or(&program);
                            t!("agent-binary", path = path, version = ver).to_string()
                        }
                        Some(p) => p
                            .error
                            .clone()
                            .filter(|error| *error != format!("`{program}` not found in PATH"))
                            .unwrap_or_else(|| {
                                t!("binary-missing", program = &program).to_string()
                            }),
                        None => t!("agent-program", program = &program).to_string(),
                    };
                    ui.text(meta_line).text_sm().mono().muted();

                    ui.row()
                        .w_fill()
                        .gap(8)
                        .items_center()
                        .flex_wrap()
                        .children(|ui| {
                            ui.text_input(&mut app.agent_profiles[idx].install_command)
                                .placeholder(t!("install-placeholder"))
                                .mono()
                                .w_fill()
                                .small();

                            if is_installing_this {
                                ui.spinner().size(14);
                            }
                            let cmd_empty =
                                app.agent_profiles[idx].install_command.trim().is_empty();
                            if ui
                                .button(t!("agent-install", id = &id))
                                .icon(IconName::Download)
                                .outline()
                                .small()
                                .disabled(cmd_empty || install_busy)
                                .clicked()
                            {
                                action_install = Some(id.clone());
                            }
                            if ui
                                .button(t!("agent-test", id = &id))
                                .icon(IconName::Check)
                                .outline()
                                .small()
                                .clicked()
                            {
                                action_test = Some(id.clone());
                            }
                            let toggle_label = if enabled {
                                t!("agent-disable", id = &id)
                            } else {
                                t!("agent-enable", id = &id)
                            };
                            let mut btn = ui.button(toggle_label).small();
                            btn = if enabled {
                                btn.outline()
                            } else {
                                btn.primary()
                            };
                            if btn.clicked() {
                                action_toggle = Some(id.clone());
                            }
                            if !builtin
                                && ui
                                    .button(t!("agent-remove", id = &id))
                                    .icon(IconName::Trash)
                                    .danger()
                                    .small()
                                    .clicked()
                            {
                                action_remove = Some(id.clone());
                            }
                        });

                    if let Some(lines) = logs
                        && !lines.is_empty()
                    {
                        ui.column()
                            .w_fill()
                            .p(8)
                            .gap(2)
                            .bg(t.muted)
                            .border(1, t.border)
                            .rounded_md()
                            .children(|ui| {
                                ui.text(lines.join("\n")).text_sm().mono();
                            });
                    }
                });
        });
    }

    if sync_needed {
        app.sync_agents_to_orchestrator();
    }
    if let Some(id) = action_install {
        app.install_agent(&id);
    }
    if let Some(id) = action_test {
        app.probe_single_agent(&id);
    }
    if let Some(id) = action_toggle {
        app.toggle_agent_enabled(&id);
    }
    if let Some(id) = action_remove {
        app.remove_agent_profile(&id);
    }
}

fn render_custom_agent_form(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    ui.column()
        .w_fill()
        .p(14)
        .gap(10)
        .bg(t.surface)
        .border(1, t.border)
        .rounded_lg()
        .children(|ui| {
            ui.row().gap(8).items_center().children(|ui| {
                ui.icon(IconName::Plus).size(16).text_color(t.accent);
                ui.heading(t!("custom-heading"));
            });
            ui.text(t!(
                "custom-help",
                placeholders = "{prompt}, {worktree}, {role}, {task_id}, {task_title}, {attempt}"
            ))
            .text_sm()
            .muted();

            ui.row().w_fill().gap(8).items_center().children(|ui| {
                ui.text_input(&mut app.custom_agent_id)
                    .placeholder(t!("custom-id"))
                    .mono()
                    .w_fill()
                    .small();
                ui.text_input(&mut app.custom_agent_name)
                    .placeholder(t!("custom-name"))
                    .w_fill()
                    .small();
                ui.text_input(&mut app.custom_agent_program)
                    .placeholder(t!("custom-program"))
                    .mono()
                    .w_fill()
                    .small();
            });

            ui.row().w_fill().gap(8).items_center().children(|ui| {
                ui.text_input(&mut app.custom_agent_args)
                    .placeholder(t!("custom-args", placeholder = "{prompt}"))
                    .mono()
                    .w_fill()
                    .small();
                ui.text_input(&mut app.custom_agent_install_cmd)
                    .placeholder(t!("custom-install"))
                    .mono()
                    .w_fill()
                    .small();
            });

            ui.row()
                .w_fill()
                .gap(10)
                .items_center()
                .flex_wrap()
                .children(|ui| {
                    ui.text(t!("protocol")).text_sm().muted();
                    ui.select(&mut app.custom_agent_protocol, &choices(PROTOCOL_OPTIONS))
                        .w(130)
                        .small();

                    ui.text(t!("agent-tier")).text_sm().muted();
                    ui.select(
                        &mut app.custom_agent_capability,
                        &choices(CAPABILITY_OPTIONS),
                    )
                    .w(210)
                    .small();

                    ui.text_input(&mut app.custom_agent_model_hint)
                        .placeholder(t!("custom-model"))
                        .w(110)
                        .small();

                    ui.checkbox(&mut app.custom_agent_stdin, t!("send-stdin"));

                    ui.spacer();
                    if ui
                        .button(t!("add-agent"))
                        .icon(IconName::Plus)
                        .primary()
                        .small()
                        .clicked()
                    {
                        app.add_custom_agent();
                    }
                });
        });
}
