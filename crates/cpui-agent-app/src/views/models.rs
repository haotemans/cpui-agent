//! Yi has one set of model connections for chat and terminal handoffs.
use cpui::{IconName, Ui, t};
use cpui_agent_runtime::{ModelConnection, ModelProtocol};

use crate::app::{CpuiAgentApp, ViewMode};
use crate::models::Models;

pub(super) fn connection_name(connection: &ModelConnection) -> String {
    let service = connection
        .endpoint
        .split_once("://")
        .map_or(connection.endpoint.as_str(), |(_, host)| host);
    format!("{}  ·  {}", connection.model, service)
}

pub fn render_models(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    ui.scroll()
        .fill()
        .bg(t.background)
        .px(24)
        .py(30)
        .items_center()
        .children(|ui| {
            ui.column().w_fill().max_w(630).gap(18).children(|ui| {
                ui.row().w_fill().items_center().gap(10).children(|ui| {
                    ui.text(t!("nav-models")).font_semibold().text_size(23);
                    ui.spacer();
                    if ui
                        .button(t!("back-to-chat"))
                        .icon(IconName::ArrowLeft)
                        .ghost()
                        .small()
                        .clicked()
                    {
                        app.models.edit(app.models.active);
                        app.view_mode = ViewMode::SessionDetail;
                    }
                });
                ui.text(t!("model-intro")).text_sm().muted().w_fill();
                if !app.models.connections.is_empty() {
                    selector(&mut app.models, ui);
                }
                ui.key(("connection", app.models.editing), |ui| {
                    form(&mut app.models, ui)
                });
                if let Some(result) = &app.models.result {
                    match result {
                        Ok(()) => {
                            ui.text(t!("model-connected"))
                                .text_color(t.success)
                                .text_sm()
                                .w_fill();
                        }
                        Err(message) => {
                            ui.text(model_error(message))
                                .text_color(t.danger)
                                .text_sm()
                                .w_fill();
                        }
                    }
                }
                ui.row()
                    .items_center()
                    .w_fill()
                    .gap(9)
                    .flex_wrap()
                    .children(|ui| {
                        if app.models.editing.is_some() {
                            let label = if app.models.confirm_remove {
                                t!("model-confirm-remove")
                            } else {
                                t!("model-remove")
                            };
                            if ui
                                .button(&label)
                                .icon(IconName::Trash)
                                .ghost()
                                .small()
                                .tooltip(&label)
                                .clicked()
                            {
                                if app.models.confirm_remove {
                                    app.models.remove();
                                    app.sync_models();
                                } else {
                                    app.models.confirm_remove = true;
                                }
                            }
                            if app.models.confirm_remove
                                && ui.button(t!("dismiss")).small().ghost().clicked()
                            {
                                app.models.confirm_remove = false;
                            }
                        }
                        ui.spacer();
                        if ui
                            .button(if app.models.testing {
                                t!("model-testing")
                            } else {
                                t!("model-test")
                            })
                            .outline()
                            .disabled(app.models.testing)
                            .tooltip(t!("model-test-tip"))
                            .clicked()
                        {
                            app.test_model();
                        }
                        if ui.button(t!("model-save")).primary().clicked() {
                            match app.models.save() {
                                Ok(()) => {
                                    app.sync_models();
                                    app.inline_error = None;
                                    app.view_mode = ViewMode::SessionDetail;
                                }
                                Err(error) => app.models.result = Some(Err(error)),
                            }
                        }
                    });
            });
        });
}

fn selector(models: &mut Models, ui: &mut Ui<'_>) {
    let mut options: Vec<_> = models
        .connections
        .iter()
        .enumerate()
        .map(|(index, c)| (Some(index), connection_name(c)))
        .collect();
    options.push((None, t!("model-add").to_string()));
    ui.row().items_center().w_fill().gap(10).children(|ui| {
        let mut index = models.editing;
        if ui
            .select(&mut index, &options)
            .aria_label(t!("model-connections"))
            .w_fill()
            .changed()
        {
            models.edit(index);
        }
        if ui
            .button(t!("model-add"))
            .outline()
            .icon(IconName::Plus)
            .clicked()
        {
            models.edit(None);
        }
    });
}

fn form(models: &mut Models, ui: &mut Ui<'_>) {
    let t = ui.theme();
    ui.column()
        .w_fill()
        .gap(14)
        .p(18)
        .rounded_lg()
        .border(1, t.border)
        .bg(t.surface)
        .children(|ui| {
            let draft = models.draft.clone();
            ui.row().items_center().gap(10).w_fill().children(|ui| {
                ui.text(t!("model-protocol")).text_sm().w(106);
                let options = ModelProtocol::ALL.map(|p| (p, p.label()));
                if ui
                    .select(&mut models.draft.protocol, &options)
                    .aria_label(t!("model-protocol"))
                    .w_fill()
                    .changed()
                {
                    models.reset_secret();
                    models.draft.endpoint.clear();
                }
            });
            ui.row().items_center().gap(10).w_fill().children(|ui| {
                ui.text(t!("model-endpoint")).text_sm().w(106);
                if ui
                    .text_input(&mut models.draft.endpoint)
                    .aria_label(t!("model-endpoint"))
                    .placeholder(models.draft.protocol.example())
                    .w_fill()
                    .changed()
                {
                    models.reset_secret();
                }
            });
            ui.row().items_center().gap(10).w_fill().children(|ui| {
                ui.text(t!("model-id")).text_sm().w(106);
                ui.text_input(&mut models.draft.model)
                    .aria_label(t!("model-id"))
                    .placeholder(t!("model-id-hint"))
                    .w_fill();
            });
            ui.row().items_center().gap(10).w_fill().children(|ui| {
                ui.text(t!("model-key")).text_sm().w(106);
                let saved = models.draft.has_session_key();
                let hint = if saved {
                    t!("model-key-present")
                } else {
                    t!("model-key-hint")
                };
                if ui
                    .text_input(&mut models.session_key)
                    .aria_label(t!("model-key"))
                    .password()
                    .placeholder(hint)
                    .w_fill()
                    .changed()
                {
                    models.draft.key_env.clear();
                    models.result = None;
                }
                if (saved || models.draft.requires_session_key)
                    && ui
                        .button(t!("model-forget-key"))
                        .icon(IconName::Close)
                        .small()
                        .ghost()
                        .icon_only()
                        .tooltip(t!("model-forget-key"))
                        .clicked()
                {
                    models.reset_secret();
                }
            });
            ui.row().items_center().gap(10).w_fill().children(|ui| {
                ui.text(t!("model-env")).text_sm().w(106);
                if ui
                    .text_input(&mut models.draft.key_env)
                    .aria_label(t!("model-env"))
                    .placeholder("MODEL_API_KEY")
                    .w_fill()
                    .changed()
                {
                    models.draft.set_session_key("");
                    models.session_key.clear();
                }
            });
            ui.text(t!("model-privacy")).muted().text_sm().w_fill();
            if draft != models.draft {
                models.result = None;
                models.confirm_remove = false;
            }
        });
    if ui
        .button(t!("model-notes"))
        .icon(if models.show_notes {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        })
        .small()
        .ghost()
        .clicked()
    {
        models.show_notes = !models.show_notes;
    }
    if models.show_notes {
        ui.text_input(&mut models.edit_notes)
            .multiline(3)
            .aria_label(t!("model-notes"))
            .placeholder(t!("model-notes-hint"))
            .w_fill();
    }
}

fn model_error(error: &str) -> String {
    match error {
        "Invalid model endpoint" | "Model endpoint changed" => {
            t!("model-endpoint-error").to_string()
        }
        "Invalid model ID" => t!("model-id-error").to_string(),
        "Invalid key variable" | "Model key variable is empty" => t!("model-env-error").to_string(),
        "Invalid model key" | "Enter the session key again" => t!("model-key-error").to_string(),
        "Model connection failed" => t!("model-unreachable").to_string(),
        "Invalid model response" => t!("model-bad-response").to_string(),
        _ => error.to_owned(),
    }
}
