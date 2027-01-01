use cpui::{IconName, Ui, t};
use cpui_agent_tools::{AiElementKind, BrowserPage, HttpMethod, ReaderBlock};

use crate::app::{
    BROWSER_POLICY_OPTIONS, BROWSER_TABS, BrowserViewTab, CpuiAgentApp, HTTP_METHOD_OPTIONS, tinted,
};
use crate::i18n::choices;

pub fn render_browser(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let can_back = app.browser_can_back();
    let can_forward = app.browser_can_forward();

    ui.column()
        .fill()
        .p(16)
        .gap(10)
        .bg(t.background)
        .children(|ui| {
            // Navigation bar
            let mut navigate_now = false;
            ui.row()
                .w_fill()
                .px(12)
                .py(10)
                .gap(8)
                .items_center()
                .bg(t.surface)
                .border(1, t.border)
                .rounded_lg()
                .children(|ui| {
                    if ui
                        .button(t!("browser-back"))
                        .icon(IconName::ArrowLeft)
                        .outline()
                        .small()
                        .disabled(!can_back || app.browser_loading)
                        .clicked()
                    {
                        app.browser_back();
                    }
                    if ui
                        .button(t!("browser-forward"))
                        .icon(IconName::ArrowRight)
                        .outline()
                        .small()
                        .disabled(!can_forward || app.browser_loading)
                        .clicked()
                    {
                        app.browser_forward();
                    }
                    if ui
                        .button(t!("browser-reload"))
                        .icon(IconName::Refresh)
                        .outline()
                        .small()
                        .disabled(app.browser_loading)
                        .clicked()
                    {
                        app.browser_reload();
                    }

                    ui.select(&mut app.browser_method, &HTTP_METHOD_OPTIONS)
                        .w(80)
                        .small();

                    let url_resp = ui
                        .text_input(&mut app.browser_url_input)
                        .placeholder(t!("browser-url"))
                        .mono()
                        .w_fill()
                        .small();
                    if url_resp.submitted() {
                        navigate_now = true;
                    }

                    if app.browser_loading {
                        ui.spinner().size(14);
                    }
                    if ui
                        .button(t!("browser-go"))
                        .icon(IconName::Globe)
                        .primary()
                        .small()
                        .disabled(app.browser_loading)
                        .clicked()
                    {
                        navigate_now = true;
                    }

                    ui.select(&mut app.browser_policy, &choices(BROWSER_POLICY_OPTIONS))
                        .w(130)
                        .small();
                });

            if navigate_now {
                let url = app.browser_url_input.clone();
                app.browser_navigate(url, true);
            }

            if app.browser_method == HttpMethod::Post {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.text(t!("post-body")).text_sm().muted();
                    ui.text_input(&mut app.browser_post_body)
                        .placeholder("key=value&other=val")
                        .mono()
                        .w_fill()
                        .small();
                });
            }

            // Presets, status badges, and AI handoff actions
            let page_snapshot = app.browser_page.as_ref().map(|p| p.to_ai_snapshot(4000));
            ui.row()
                .w_fill()
                .gap(8)
                .items_center()
                .flex_wrap()
                .children(|ui| {
                    if ui.button("127.0.0.1:3000").outline().small().clicked() {
                        app.browser_navigate("http://127.0.0.1:3000".to_string(), true);
                    }
                    if ui.button("127.0.0.1:8000").outline().small().clicked() {
                        app.browser_navigate("http://127.0.0.1:8000".to_string(), true);
                    }

                    if let Some(page) = &app.browser_page {
                        let status_label = format!("{} {}", page.status, page.status_text);
                        if page.status < 400 {
                            ui.badge(status_label).success();
                        } else {
                            ui.badge(status_label).danger();
                        }
                        ui.badge(t!("elapsed", ms = page.duration_ms));
                        ui.badge(page.content_type.clone());
                        ui.badge(t!("reference-count", count = page.elements.len()))
                            .primary();
                        ui.badge(t!("token-count", count = page.estimated_tokens));
                    }

                    ui.spacer();

                    let has_page = page_snapshot.is_some();
                    if ui
                        .button(t!("send-page-prompt"))
                        .icon(IconName::Send)
                        .outline()
                        .small()
                        .disabled(!has_page)
                        .clicked()
                        && let Some(snap) = &page_snapshot
                    {
                        app.inject_context_to_prompt(snap, &t!("snapshot-label").to_string());
                    }
                    if ui
                        .button(t!("send-page-repair"))
                        .icon(IconName::Wrench)
                        .outline()
                        .small()
                        .disabled(!has_page)
                        .clicked()
                        && let Some(snap) = &page_snapshot
                    {
                        app.inject_context_to_repair(snap, &t!("snapshot-label").to_string());
                    }
                    if ui
                        .button(t!("copy-snapshot"))
                        .icon(IconName::Copy)
                        .outline()
                        .small()
                        .disabled(!has_page)
                        .clicked()
                        && let Some(snap) = &page_snapshot
                    {
                        ui.copy_text(snap.clone());
                    }
                });

            if let Some(err) = &app.browser_error {
                ui.alert(crate::i18n::browser_error(err)).danger();
            }

            // Tabs + filter
            ui.row()
                .w_fill()
                .items_center()
                .justify_between()
                .gap(12)
                .children(|ui| {
                    let mut tab = app.browser_tab;
                    ui.tabs(&mut tab, &choices(BROWSER_TABS)).line();
                    app.browser_tab = tab;

                    ui.text_input(&mut app.browser_search)
                        .placeholder(t!("filter-page"))
                        .icon(IconName::Search)
                        .clearable()
                        .w(200)
                        .small();
                });

            let Some(page) = app.browser_page.clone() else {
                ui.column()
                    .fill()
                    .items_center()
                    .justify_center()
                    .p(24)
                    .bg(t.surface)
                    .border(1, t.border)
                    .rounded_lg()
                    .children(|ui| {
                        ui.empty(t!("browser-empty"))
                            .icon(IconName::Globe)
                            .description(t!("browser-help"));
                    });
                return;
            };

            let search_lower = app.browser_search.trim().to_lowercase();
            let mut open_ref: Option<String> = None;
            let mut submit_form_ref: Option<String> = None;

            ui.scroll()
                .fill()
                .gap(10)
                .children(|ui| match app.browser_tab {
                    BrowserViewTab::Reader => render_reader_tab(ui, &page, &search_lower),
                    BrowserViewTab::Elements => {
                        render_elements_tab(
                            app,
                            ui,
                            &page,
                            &search_lower,
                            &mut open_ref,
                            &mut submit_form_ref,
                        );
                    }
                    BrowserViewTab::Snapshot => render_snapshot_tab(ui, &page),
                    BrowserViewTab::HeadersRaw => render_headers_raw_tab(ui, &page),
                });

            if let Some(ref_id) = open_ref {
                app.browser_click_element(&ref_id);
            }
            if let Some(form_ref) = submit_form_ref {
                app.browser_submit_form(&form_ref);
            }
        });
}

fn render_reader_tab(ui: &mut Ui<'_>, page: &BrowserPage, search_lower: &str) {
    let t = ui.theme();
    ui.column()
        .w_fill()
        .p(16)
        .gap(10)
        .bg(t.surface)
        .border(1, t.border)
        .rounded_lg()
        .children(|ui| {
            if !page.title.is_empty() {
                ui.heading(page.title.clone());
            }
            if let Some(desc) = &page.description
                && !desc.is_empty()
            {
                ui.text(desc.clone()).text_sm().muted();
            }
            ui.text(page.final_url.clone()).text_sm().mono().muted();
            ui.separator();

            if page.reader_blocks.is_empty() {
                ui.text(t!("reader-empty")).text_sm().muted();
                return;
            }

            for (idx, block) in page.reader_blocks.iter().enumerate() {
                let text_for_filter = match block {
                    ReaderBlock::Heading { text, .. }
                    | ReaderBlock::Paragraph(text)
                    | ReaderBlock::ListItem(text)
                    | ReaderBlock::Quote(text)
                    | ReaderBlock::CodeBlock(text) => text.clone(),
                    ReaderBlock::TableRow(cells) => cells.join(" | "),
                };
                if !search_lower.is_empty()
                    && !text_for_filter.to_lowercase().contains(search_lower)
                {
                    continue;
                }

                ui.key(idx as u64, |ui| match block {
                    ReaderBlock::Heading { level, text } => {
                        if *level <= 2 {
                            ui.heading(text.clone());
                        } else {
                            ui.text(text.clone()).font_semibold();
                        }
                    }
                    ReaderBlock::Paragraph(text) => {
                        ui.text(text.clone());
                    }
                    ReaderBlock::ListItem(text) => {
                        ui.text(format!("• {text}"));
                    }
                    ReaderBlock::Quote(text) => {
                        ui.column()
                            .w_fill()
                            .p(10)
                            .bg(tinted(t.surface, t.accent, 0.06))
                            .border(1, t.accent)
                            .rounded_md()
                            .children(|ui| {
                                ui.text(text.clone()).text_sm();
                            });
                    }
                    ReaderBlock::CodeBlock(code) => {
                        ui.column()
                            .w_fill()
                            .p(10)
                            .bg(t.muted)
                            .border(1, t.border)
                            .rounded_md()
                            .children(|ui| {
                                ui.text(code.clone()).text_sm().mono();
                            });
                    }
                    ReaderBlock::TableRow(cells) => {
                        ui.text(cells.join("  |  ")).text_sm().mono();
                    }
                });
            }
        });
}

fn render_elements_tab(
    app: &mut CpuiAgentApp,
    ui: &mut Ui<'_>,
    page: &BrowserPage,
    search_lower: &str,
    open_ref: &mut Option<String>,
    submit_form_ref: &mut Option<String>,
) {
    let t = ui.theme();
    if page.elements.is_empty() {
        ui.empty(t!("elements-empty"))
            .icon(IconName::Link)
            .description(t!("elements-help"));
        return;
    }

    for el in &page.elements {
        if !search_lower.is_empty() {
            let haystack = format!(
                "{} {} {} {}",
                el.ref_id,
                el.label,
                el.href.as_deref().unwrap_or(""),
                el.input_name.as_deref().unwrap_or("")
            )
            .to_lowercase();
            if !haystack.contains(search_lower) {
                continue;
            }
        }

        ui.key(el.ref_id.as_str(), |ui| {
            ui.column()
                .w_fill()
                .p(10)
                .gap(6)
                .bg(t.surface)
                .border(1, t.border)
                .rounded_md()
                .children(|ui| {
                    ui.row()
                        .w_fill()
                        .items_center()
                        .justify_between()
                        .gap(8)
                        .flex_wrap()
                        .children(|ui| {
                            ui.row().gap(6).items_center().flex_wrap().children(|ui| {
                                ui.badge(el.ref_id.clone()).primary();
                                ui.badge(match el.kind {
                                    AiElementKind::Link => t!("element-link"),
                                    AiElementKind::Button => t!("element-button"),
                                    AiElementKind::Input => t!("element-input"),
                                    AiElementKind::Form => t!("element-form"),
                                });
                                ui.text(el.label.clone()).font_semibold();
                                if let Some(method) = &el.method {
                                    ui.badge(method.clone());
                                }
                            });

                            if el.kind == AiElementKind::Link
                                && el.href.is_some()
                                && ui
                                    .button(t!("open-element", id = &el.ref_id))
                                    .icon(IconName::ExternalLink)
                                    .primary()
                                    .small()
                                    .clicked()
                            {
                                *open_ref = Some(el.ref_id.clone());
                            }

                            if el.kind == AiElementKind::Form
                                && el.href.is_some()
                                && ui
                                    .button(t!("submit-form", id = &el.ref_id))
                                    .icon(IconName::Send)
                                    .primary()
                                    .small()
                                    .clicked()
                            {
                                *submit_form_ref = Some(el.ref_id.clone());
                            }
                        });

                    if let Some(href) = &el.href {
                        ui.text(href.clone()).text_sm().mono().muted();
                    }

                    if el.kind == AiElementKind::Form {
                        let child_inputs: Vec<_> = page
                            .elements
                            .iter()
                            .filter(|c| {
                                c.kind == AiElementKind::Input
                                    && c.form_ref.as_deref() == Some(el.ref_id.as_str())
                                    && c.input_name.is_some()
                            })
                            .collect();
                        for input in child_inputs {
                            if let Some(name) = &input.input_name {
                                let key = format!("{}:{name}", el.ref_id);
                                let entry = app.browser_form_values.entry(key).or_default();
                                ui.row().w_fill().gap(8).items_center().children(|ui| {
                                    ui.text(name.clone()).text_sm().mono().muted();
                                    ui.text_input(entry)
                                        .placeholder(
                                            input.placeholder.as_deref().unwrap_or(name.as_str()),
                                        )
                                        .w_fill()
                                        .small();
                                });
                            }
                        }
                    } else if el.kind == AiElementKind::Input
                        && let Some(name) = &el.input_name
                    {
                        ui.text(t!(
                            "input-meta",
                            name = name,
                            kind = el.input_type.as_deref().unwrap_or("text")
                        ))
                        .text_sm()
                        .mono()
                        .muted();
                    }
                });
        });
    }
}

fn render_snapshot_tab(ui: &mut Ui<'_>, page: &BrowserPage) {
    let t = ui.theme();
    let snap = page.to_ai_snapshot(4000);
    ui.column()
        .w_fill()
        .p(12)
        .gap(8)
        .bg(t.surface)
        .border(1, t.border)
        .rounded_lg()
        .children(|ui| {
            ui.row().gap(8).items_center().children(|ui| {
                ui.text(t!("snapshot-title"))
                    .text_sm()
                    .font_semibold()
                    .muted();
                ui.badge(t!("character-count", count = snap.chars().count()));
                ui.badge(t!("token-count", count = snap.len().div_ceil(4)));
            });
            ui.column()
                .w_fill()
                .p(10)
                .bg(t.muted)
                .border(1, t.border)
                .rounded_md()
                .children(|ui| {
                    ui.text(snap).text_sm().mono();
                });
        });
}

fn render_headers_raw_tab(ui: &mut Ui<'_>, page: &BrowserPage) {
    let t = ui.theme();
    ui.column()
        .w_fill()
        .p(12)
        .gap(10)
        .bg(t.surface)
        .border(1, t.border)
        .rounded_lg()
        .children(|ui| {
            ui.text(t!("response-headers"))
                .text_sm()
                .font_semibold()
                .muted();
            ui.column()
                .w_fill()
                .p(8)
                .gap(2)
                .bg(t.muted)
                .border(1, t.border)
                .rounded_md()
                .children(|ui| {
                    let lines: Vec<String> = page
                        .headers
                        .iter()
                        .map(|(k, v)| format!("{k}: {v}"))
                        .collect();
                    ui.text(lines.join("\n")).text_sm().mono();
                });

            ui.text(if page.truncated {
                t!("raw-truncated")
            } else {
                t!("raw-body")
            })
            .text_sm()
            .font_semibold()
            .muted();
            ui.column()
                .w_fill()
                .p(8)
                .bg(t.muted)
                .border(1, t.border)
                .rounded_md()
                .children(|ui| {
                    ui.text(page.raw_body.clone()).text_sm().mono();
                });
        });
}
