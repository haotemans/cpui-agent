//! A single, draggable title bar. The OS still has a localized title for task switching.
use cpui::{Align, Appearance, IconName, Ui, t};

use crate::app::{APPEARANCE_OPTIONS, CpuiAgentApp, DetailTab, ViewMode};
use crate::brand;
use crate::i18n::choices;

pub fn render(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let bar = ui.title_bar_insets();
    let width = ui.window_size().0;
    ui.row()
        .w_fill()
        .h(44.0_f32.max(bar.height))
        .pl(bar.left + 13.0)
        .pr(bar.right + 6.0)
        .items_center()
        .gap(8)
        .bg(t.surface)
        .drag_window()
        .children(|ui| {
            let title = brand::title();
            ui.image(brand::icon())
                .size(23, 23)
                .alt(&title)
                .tooltip(title);
            let sidebar = app.sidebar_visible(width);
            if ui
                .button(t!("toggle-sidebar"))
                .icon(if sidebar {
                    IconName::Sidebar
                } else {
                    IconName::SidebarCollapsed
                })
                .icon_only()
                .ghost()
                .small()
                .tooltip(t!("toggle-sidebar"))
                .clicked()
            {
                app.sidebar_open = !sidebar;
                if app.sidebar_open && width < 1000.0 {
                    app.inspector_open = false;
                }
            }
            ui.segmented(&mut app.view_mode)
                .aria_label(t!("nav-main"))
                .children(|s| {
                    for (view, icon, label) in [
                        (
                            ViewMode::SessionDetail,
                            IconName::MessageSquare,
                            t!("thread-home"),
                        ),
                        (ViewMode::FleetBoard, IconName::Layers, t!("nav-board")),
                        (ViewMode::Agents, IconName::Users, t!("nav-agents")),
                        (ViewMode::AiBrowser, IconName::Compass, t!("nav-browser")),
                    ] {
                        s.item(view, &label).icon(icon).icon_only().tooltip(label);
                    }
                });

            ui.spacer();
            if ui
                .button(t!("switch-language"))
                .icon(IconName::Globe)
                .icon_only()
                .ghost()
                .small()
                .tooltip(t!("switch-language"))
                .clicked()
            {
                app.switch_language(ui);
            }
            let theme = ui
                .button(t!("choose-appearance"))
                .icon(match app.appearance {
                    Appearance::System => IconName::Monitor,
                    Appearance::Light => IconName::Sun,
                    Appearance::Dark => IconName::Moon,
                })
                .icon_only()
                .ghost()
                .small()
                .tooltip(t!("choose-appearance"))
                .response();
            ui.dropdown_menu(&theme).align(Align::End).children(|ui| {
                for (value, label) in choices(APPEARANCE_OPTIONS) {
                    if ui
                        .menu_item(label)
                        .icon(if value == app.appearance {
                            IconName::Check
                        } else {
                            match value {
                                Appearance::System => IconName::Monitor,
                                Appearance::Light => IconName::Sun,
                                Appearance::Dark => IconName::Moon,
                            }
                        })
                        .clicked()
                    {
                        app.appearance = value;
                        ui.set_appearance(value);
                        app.sync_meta();
                    }
                }
            });
            if app.view_mode == ViewMode::SessionDetail {
                if ui
                    .button(t!("toggle-terminal"))
                    .icon(IconName::Terminal)
                    .icon_only()
                    .ghost()
                    .small()
                    .tooltip(t!("toggle-terminal"))
                    .clicked()
                {
                    app.inspector_open =
                        !app.inspector_open || app.active_tab != DetailTab::Terminal;
                    app.active_tab = DetailTab::Terminal;
                }
                if ui
                    .button(t!("toggle-inspector"))
                    .icon(if app.inspector_open {
                        IconName::PanelRight
                    } else {
                        IconName::PanelRightToEditor
                    })
                    .icon_only()
                    .ghost()
                    .small()
                    .tooltip(t!("toggle-inspector"))
                    .clicked()
                {
                    app.inspector_open = !app.inspector_open;
                }
            }
            if !cfg!(target_os = "macos") {
                window_controls(ui);
            }
        });
    ui.separator();
}

fn window_controls(ui: &mut Ui<'_>) {
    ui.row().pl(6).gap(6).items_center().children(|ui| {
        if ui
            .button(t!("window-minimize"))
            .icon(IconName::Minus)
            .icon_only()
            .ghost()
            .tooltip(t!("window-minimize"))
            .clicked()
        {
            ui.minimize_window();
        }
        let maximized = ui.window_maximized();
        let (icon, label) = if maximized {
            (IconName::WindowRestore, t!("window-restore"))
        } else {
            (IconName::WindowMaximize, t!("window-maximize"))
        };
        if ui
            .button(&label)
            .icon(icon)
            .icon_only()
            .ghost()
            .tooltip(label)
            .maximize_button()
            .clicked()
        {
            ui.set_window_maximized(!maximized);
        }
        if ui
            .button(t!("window-close"))
            .icon(IconName::Close)
            .icon_only()
            .ghost()
            .tooltip(t!("window-close"))
            .clicked()
        {
            ui.request_close();
        }
    });
}
