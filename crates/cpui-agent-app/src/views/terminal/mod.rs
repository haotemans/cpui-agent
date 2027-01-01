mod surface;

use std::time::Duration;

use cpui::{Align, IconName, Side, Ui, t};
use cpui_agent_tools::{
    ShellScope,
    terminal::{Control, Process, screen_for_agent},
};

use crate::app::CpuiAgentApp;
use crate::terminal::{Mode, Provider, Tab};

const DEFAULT_SCOPE: ShellScope = ShellScope::SelectedWorktree;

fn icon(ui: &mut Ui<'_>, name: IconName, label: impl std::fmt::Display) -> bool {
    ui.button(&label)
        .icon(name)
        .icon_only()
        .small()
        .ghost()
        .tooltip(label)
        .clicked()
}

fn shell_name(id: usize) -> String {
    format!(
        "{} {id}",
        if cfg!(windows) { "PowerShell" } else { "Shell" }
    )
}

fn provider_name(provider: Provider) -> String {
    match provider {
        Provider::Codex => "Codex".into(),
        Provider::Claude => "Claude Code".into(),
        Provider::Demo => t!("term-demo").to_string(),
    }
}

pub(super) fn render(app: &mut CpuiAgentApp, ui: &mut Ui<'_>) {
    let t = ui.theme();
    ui.column().fill().bg(t.surface).children(|ui| {
        if app.dock.group.mode == Mode::Live && app.dock.group.tabs.is_empty() {
            app.open_terminal(DEFAULT_SCOPE, None);
        }
        ui.row()
            .w_fill()
            .h(40)
            .items_center()
            .px(12)
            .gap(5)
            .children(|ui| {
                let before = app.dock.group.mode;
                ui.tabs(
                    &mut app.dock.group.mode,
                    &[
                        (Mode::Live, t!("pane-shell")),
                        (Mode::Commands, t!("term-commands")),
                    ],
                )
                .line();
                let compact = ui.available_width() < 570.0;
                if before != app.dock.group.mode {
                    if let Some(tab) = app.dock.group.selected_mut() {
                        tab.take();
                    }
                    app.dock.group.commands.pending_approval = None;
                }
                if app.dock.group.mode == Mode::Live {
                    tab_menu(app, ui, compact);
                } else {
                    ui.spacer();
                }
                if icon(
                    ui,
                    if app.dock.expanded {
                        IconName::Shrink
                    } else {
                        IconName::Expand
                    },
                    if app.dock.expanded {
                        t!("term-restore")
                    } else {
                        t!("term-expand")
                    },
                ) {
                    app.dock.expanded = !app.dock.expanded;
                    if let Some(tab) = app.dock.group.selected_mut() {
                        tab.focus_prompt = true;
                    }
                }
                if icon(ui, IconName::Close, t!("term-hide")) {
                    app.dock.toggle();
                }
            });
        if !app.dock.open {
            return;
        }
        if app.dock.group.mode == Mode::Commands {
            super::shell::render_shell(app, ui);
            return;
        }
        if let Some(tab) = app.dock.group.selected_mut() {
            let mut close = false;
            ui.key(("pty", tab.id, tab.initial_dir.clone()), |ui| {
                close = render_active(tab, ui);
            });
            if close {
                app.dock.group.close();
                if app.dock.group.tabs.is_empty() {
                    app.dock.toggle();
                }
            }
        } else {
            ui.row()
                .w_fill()
                .px(18)
                .gap(8)
                .items_center()
                .children(|ui| {
                    ui.text(t!("terminal-unavailable")).muted().w_fill();
                    if app.selected_project().is_some()
                        && ui.button(t!("term-in-project")).outline().small().clicked()
                    {
                        app.open_terminal(ShellScope::ProjectRoot, None);
                    }
                });
        }
    });
}

fn tab_menu(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, compact: bool) {
    let Some(tab) = app.dock.group.selected() else {
        ui.spacer();
        return;
    };
    let trigger = ui
        .button(shell_name(tab.id))
        .icon_end(IconName::ChevronDown)
        .aria_label(t!("term-switch"))
        .tooltip(tab.initial_dir.display())
        .small()
        .ghost()
        .response();
    let mut next = None;
    let mut new = None;
    ui.dropdown_menu(&trigger)
        .align(Align::Start)
        .children(|ui| {
            for (i, tab) in app.dock.group.tabs.iter().enumerate() {
                let item = ui
                    .menu_item(shell_name(tab.id))
                    .icon(if i == app.dock.group.active {
                        IconName::Check
                    } else {
                        IconName::Terminal
                    });
                if item.clicked() {
                    next = Some(i);
                }
            }
            ui.menu_separator();
            if ui
                .menu_item(t!("term-new-ai"))
                .icon(IconName::Sparkle)
                .clicked()
            {
                new = Some((DEFAULT_SCOPE, Some(String::new())));
            }
            if app.selected_task_id.is_some()
                && app.selected_project().is_some()
                && ui
                    .menu_item(t!("term-in-project"))
                    .icon(IconName::FolderOpen)
                    .clicked()
            {
                new = Some((ShellScope::ProjectRoot, None));
            }
        });
    if icon(ui, IconName::Plus, t!("term-new")) {
        new = Some((DEFAULT_SCOPE, None));
    }
    if let Some(i) = next {
        app.dock.group.select(i);
    }
    if let Some((scope, goal)) = new
        && !app.open_terminal(scope, goal)
    {
        app.pending_toasts.push(crate::app::PendingToast {
            message: t!("terminal-unavailable").to_string(),
            is_error: true,
        });
    }
    ui.spacer();
    let Some(tab) = app.dock.group.selected_mut() else {
        return;
    };
    if tab.live.screen().scrollback() > 0 && icon(ui, IconName::ArrowDown, t!("term-bottom")) {
        tab.live.scroll(0);
        tab.focus_prompt = true;
    }
    if !compact && icon(ui, IconName::Copy, t!("term-copy")) {
        ui.copy_text(
            tab.selected_text()
                .unwrap_or_else(|| tab.live.screen().contents()),
        );
        tab.focus_prompt = true;
    }
    if icon(ui, IconName::Trash, t!("term-kill")) {
        tab.take();
        tab.confirm_close = true;
    }
}

fn render_active(tab: &mut Tab, ui: &mut Ui<'_>) -> bool {
    let mut close = false;
    let running = matches!(tab.live.process(), Process::Running(_) | Process::Starting);
    if tab.confirm_close {
        ui.column()
            .fill()
            .justify_center()
            .items_center()
            .gap(8)
            .children(|ui| {
                ui.text(t!("term-close-confirm", name = shell_name(tab.id)))
                    .font_medium();
                ui.row().gap(8).self_center().children(|ui| {
                    if ui.button(t!("dismiss")).small().outline().clicked() {
                        tab.take();
                    }
                    if ui.button(t!("term-end")).small().danger().clicked() {
                        close = true;
                    }
                });
            });
        return close;
    }
    if let Some(paste) = &tab.paste {
        let text = paste.clone();
        review(ui, tab, &text, false);
        ui.row()
            .w_fill()
            .h(40)
            .px(14)
            .gap(8)
            .items_center()
            .children(|ui| {
                ui.text(t!("term-paste-check"))
                    .text_sm()
                    .w_fill()
                    .truncate();
                if ui.button(t!("dismiss")).small().ghost().clicked() {
                    tab.take();
                }
                let invalid = text.len() > 65520
                    || text
                        .chars()
                        .any(|c| c.is_control() && !matches!(c, '\t' | '\n'));
                if ui
                    .button(t!("term-paste"))
                    .small()
                    .outline()
                    .disabled(invalid)
                    .clicked()
                {
                    let payload = if tab.live.screen().bracketed_paste() {
                        format!("\x1b[200~{text}\x1b[201~")
                    } else {
                        text.replace('\n', "\r")
                    };
                    tab.take();
                    tab.write(payload.as_bytes());
                }
            });
        return false;
    }
    if let Control::Approval(command) = tab.live.control() {
        review(ui, tab, command, true);
        ui.row()
            .w_fill()
            .h(42)
            .px(14)
            .gap(8)
            .items_center()
            .children(|ui| {
                ui.icon(IconName::Shield).size(15);
                let note = if tab.live.at_prompt() {
                    t!("term-review")
                } else {
                    t!("term-review-stdin")
                };
                ui.text(&note).w_fill().text_sm().truncate().tooltip(&note);
                take_button(ui, tab);
                if ui.button(t!("term-approve")).danger().small().clicked() {
                    tab.live.approve();
                    tab.focus_prompt = true;
                    ui.request_repaint();
                }
            });
        return false;
    }

    if running && tab.editing && tab.provider != Provider::Demo {
        sharing_preview(ui, tab);
    } else {
        surface::show(ui, tab);
    }
    ui.row()
        .w_fill()
        .items_center()
        .gap(8)
        .px(14)
        .h(42)
        .children(|ui| {
            if !running {
                let msg = match tab.live.process() {
                    Process::Exited(code) => t!("term-exited", code = *code).to_string(),
                    Process::Failed(error) => t!("term-start-failed", error = error).to_string(),
                    _ => String::new(),
                };
                ui.text(&msg)
                    .w_fill()
                    .text_sm()
                    .muted()
                    .truncate()
                    .tooltip(&msg);
                if ui.button(t!("term-close-tab")).small().outline().clicked() {
                    close = true;
                }
            } else if tab.editing {
                goal(ui, tab);
            } else {
                status(ui, tab);
            }
        });
    let was_delegated = tab.live.control().delegated();
    if tab.live.advance() {
        ui.request_repaint_after(Duration::from_millis(70));
    } else if was_delegated {
        if !tab.live.control().delegated() {
            tab.focus_prompt = true;
        }
        ui.request_repaint();
    }
    close
}

fn sharing_preview(ui: &mut Ui<'_>, tab: &Tab) {
    let t = ui.theme();
    ui.row()
        .w_fill()
        .h(26)
        .items_center()
        .gap(7)
        .px(16)
        .children(|ui| {
            ui.icon(IconName::Shield)
                .size(14)
                .text_color(t.muted_foreground);
            ui.text(t!("term-share"))
                .text_sm()
                .muted()
                .w_fill()
                .truncate()
                .tooltip(t!("term-share"));
        });
    ui.scroll()
        .fill()
        .px(16)
        .py(5)
        .stick_to_end()
        .bg(t.muted.alpha(0.35))
        .children(|ui| {
            if tab.live.awaiting_user() {
                ui.text(t!("term-private")).text_color(t.warning).w_fill();
            } else {
                let visible = screen_for_agent(&tab.live.screen().contents());
                ui.text(visible).mono().text_sm().w_fill().selectable();
            }
        });
}

fn review(ui: &mut Ui<'_>, tab: &Tab, text: &str, agent: bool) {
    let t = ui.theme();
    let line = tab.live.current_line();
    ui.key(("review", agent, tab.live.revision()), |ui| {
        ui.scroll()
            .fill()
            .gap(7)
            .px(16)
            .py(9)
            .bg(t.surface.mix(t.warning, 0.07))
            .children(|ui| {
                if agent {
                    ui.text(t!("term-proposal", agent = provider_name(tab.provider)))
                        .font_medium()
                        .text_sm()
                        .text_color(t.warning);
                }
                if !line.trim().is_empty() {
                    ui.text(&line)
                        .w_fill()
                        .mono()
                        .text_sm()
                        .muted()
                        .selectable();
                }
                ui.text(text).w_fill().mono().selectable();
            });
    });
}

fn take_button(ui: &mut Ui<'_>, tab: &mut Tab) {
    if ui
        .button(t!("term-take"))
        .icon(IconName::Keyboard)
        .small()
        .outline()
        .clicked()
    {
        tab.take();
        ui.request_repaint();
    }
}

fn status(ui: &mut Ui<'_>, tab: &mut Tab) {
    let t = ui.theme();
    let (label, color) = match tab.live.control() {
        Control::Human if tab.input_full => (t!("term-input-full").to_string(), t.danger),
        Control::Human if matches!(tab.live.process(), Process::Starting) => {
            (t!("term-opening").to_string(), t.muted_foreground)
        }
        Control::Human => (t!("term-you").to_string(), t.success),
        Control::Observing => (
            t!("term-observing", agent = provider_name(tab.provider)).to_string(),
            t.accent,
        ),
        Control::Thinking => (
            t!("term-thinking", agent = provider_name(tab.provider)).to_string(),
            t.accent,
        ),
        Control::Question(message) => (
            t!("term-question", message = message).to_string(),
            t.warning,
        ),
        Control::Finished(message) => (t!("term-done", message = message).to_string(), t.success),
        Control::Stale => (t!("term-stale").to_string(), t.warning),
        Control::Sensitive => (t!("term-private").to_string(), t.warning),
        Control::Limit => (t!("term-limit").to_string(), t.warning),
        Control::Error(err) => (t!("term-failed", error = err).to_string(), t.danger),
        Control::Approval(_) => return,
    };
    let active = tab.live.control().delegated();
    if active {
        ui.spinner().size(13);
    } else {
        ui.canvas(8, 8)
            .paint(|p| p.rounded(cpui::Rect::new(0., 0., 7., 7.), 4., color));
    }
    if tab.live.control() == &Control::Human && !tab.input_full {
        ui.text(&label).text_sm().font_medium();
        let path = tab.initial_dir.display().to_string();
        ui.text(t!("term-origin", path = &path))
            .text_sm()
            .muted()
            .w_fill()
            .truncate()
            .tooltip(&path);
    } else {
        ui.text(&label)
            .text_sm()
            .w_fill()
            .truncate()
            .tooltip(&label);
    }
    let interrupt = ui
        .button(t!("term-interrupt"))
        .icon(IconName::Stop)
        .icon_only()
        .small()
        .ghost()
        .tooltip(t!("term-interrupt"))
        .clicked();
    if interrupt {
        tab.take();
        tab.write(&[3]);
    }
    if active {
        take_button(ui, tab);
    } else {
        let label = if matches!(
            tab.live.control(),
            Control::Sensitive | Control::Question(_) | Control::Limit | Control::Stale
        ) || (tab.live.control() == &Control::Human && !tab.goal.trim().is_empty())
        {
            t!("term-resume")
        } else {
            t!("term-give")
        };
        if ui
            .button(&label)
            .icon(IconName::Sparkle)
            .outline()
            .small()
            .tooltip(t!("term-give-hint"))
            .clicked()
        {
            tab.edit_goal();
            ui.request_repaint();
        }
    }
}

fn goal(ui: &mut Ui<'_>, tab: &mut Tab) {
    let chooser = ui
        .button(provider_name(tab.provider))
        .small()
        .ghost()
        .icon_end(IconName::ChevronDown)
        .aria_label(t!("term-agent"))
        .response();
    ui.dropdown_menu(&chooser)
        .align(Align::Start)
        .side(Side::Top)
        .children(|ui| {
            for provider in [Provider::Codex, Provider::Claude, Provider::Demo] {
                if ui
                    .menu_item(provider_name(provider))
                    .icon(if tab.provider == provider {
                        IconName::Check
                    } else {
                        IconName::Sparkle
                    })
                    .clicked()
                {
                    tab.provider = provider;
                    tab.focus_goal = true;
                }
            }
        });
    let demo = tab.provider == Provider::Demo;
    let mut submitted = false;
    if demo {
        ui.text(t!("term-demo-hint"))
            .text_sm()
            .muted()
            .truncate()
            .w_fill()
            .tooltip(t!("term-demo-hint"));
    } else {
        let input = ui
            .text_input(&mut tab.goal)
            .aria_label(t!("term-goal"))
            .placeholder(t!("term-goal"))
            .tooltip(t!("term-share"))
            .small()
            .w_fill()
            .response();
        if tab.focus_goal {
            ui.focus(&input);
            tab.focus_goal = false;
        }
        submitted = input.submitted();
    }
    if icon(ui, IconName::Close, t!("dismiss")) {
        tab.take();
        return;
    }
    let disabled = tab.live.awaiting_user()
        || (!demo && (tab.goal.trim().is_empty() || tab.goal.len() > 4096));
    let send = ui
        .button(t!("term-start"))
        .icon(IconName::ArrowUp)
        .primary()
        .small()
        .tooltip(t!("term-share"))
        .disabled(disabled)
        .clicked();
    if !disabled && (send || submitted) {
        if demo {
            tab.live.hand_off("demo", tab.provider.planner());
            tab.editing = false;
            tab.focus_prompt = true;
        } else {
            tab.begin();
        }
        ui.request_repaint();
    }
}
