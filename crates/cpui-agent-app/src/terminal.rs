//! The running PTY, ownership ticket and command history belong to a chat, not
//! the sidebar selection. Nothing in these structures is saved to workspace.json.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use cpui_agent_runtime::terminal::TerminalPlanner;
use cpui_agent_tools::terminal::{Control, Planner, Terminal, Wake};
use cpui_agent_tools::{ShellBlock, ShellPolicyMode, ShellScope};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Context {
    Chat(String),
    Draft(Option<String>, String),
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Live,
    Commands,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    #[default]
    Codex,
    Claude,
    Demo,
}

impl Provider {
    pub fn planner(self) -> Planner {
        let backend = match self {
            Self::Codex => TerminalPlanner::Codex,
            Self::Claude => TerminalPlanner::Claude,
            Self::Demo => {
                // Intentionally fixed commands for the opt-in offline walkthrough.
                // This is not a fallback when a real agent fails.
                let count = AtomicUsize::new(0);
                return Arc::new(move |_, _| {
                    Ok(match count.fetch_add(1, Ordering::SeqCst) {
                        0 => r#"{"action":"line","command":"pwd"}"#,
                        1 => r#"{"action":"line","command":"echo yi-terminal-ready"}"#,
                        _ => r#"{"action":"done","message":"yi-terminal-ready"}"#,
                    }
                    .to_owned())
                });
            }
        };
        Arc::new(move |prompt, flag| backend.propose(prompt, flag))
    }
}

#[derive(Default)]
pub struct Commands {
    pub scope: ShellScope,
    pub policy: ShellPolicyMode,
    pub command_input: String,
    pub blocks: Vec<ShellBlock>,
    pub running_id: Option<String>,
    pub running_command: String,
    pub running_output: Vec<String>,
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub pending_approval: Option<(String, String, String, PathBuf, ShellPolicyMode)>,
}

impl Drop for Commands {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel_flag {
            cancel.store(true, Ordering::Release);
        }
    }
}

/// Only a standalone command token is reserved. Paths and ordinary messages
/// containing the same characters are still sent to the conversation.
pub(crate) fn terminal_goal(message: &str) -> Option<&str> {
    let text = message.trim();
    let (token, goal) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    matches!(token, "/terminal" | "/终端").then_some(goal.trim())
}

pub type Cell = (u16, u16);

pub struct Tab {
    pub id: usize,
    pub initial_dir: PathBuf,
    pub live: Terminal,
    pub provider: Provider,
    pub goal: String,
    pub editing: bool,
    pub confirm_close: bool,
    pub focus_prompt: bool,
    pub focus_goal: bool,
    pub selection: Option<(Cell, Cell)>,
    pub selecting: bool,
    pub selection_rev: u64,
    pub paste: Option<String>,
    pub input_full: bool,
    pub wheel: f32,
}

impl Tab {
    pub fn take(&mut self) {
        self.live.take_back();
        self.editing = false;
        self.confirm_close = false;
        self.paste = None;
        self.focus_prompt = true;
    }

    pub fn edit_goal(&mut self) {
        if self.live.control().delegated() {
            self.take();
        }
        self.live.scroll(0);
        self.selection = None;
        self.selecting = false;
        self.focus_goal = true;
        self.editing = true;
        self.confirm_close = false;
        self.paste = None;
    }

    pub fn begin(&mut self) {
        if self.live.hand_off(&self.goal, self.provider.planner()) {
            self.editing = false;
            self.focus_prompt = true;
        }
    }

    pub fn write(&mut self, input: &[u8]) {
        self.selection = None;
        self.input_full = !self.live.input(input);
    }

    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection?;
        if a == b || self.selection_rev != self.live.revision() {
            return None;
        }
        let (start, end) = (a.min(b), a.max(b));
        Some(
            self.live
                .screen()
                .contents_between(start.0, start.1, end.0, end.1),
        )
    }

    fn suspend(&mut self) {
        self.selecting = false;
        if self.live.control().delegated() {
            self.live.take_back();
        }
        self.confirm_close = false;
        self.paste = None;
    }
}

#[derive(Default)]
pub struct Group {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub commands: Commands,
    pub mode: Mode,
    next: usize,
}

impl Group {
    pub fn selected(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }
    pub fn selected_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    pub fn select(&mut self, index: usize) {
        if let Some(tab) = self.selected_mut() {
            tab.suspend();
        }
        self.active = index;
        self.mode = Mode::Live;
        if let Some(tab) = self.selected_mut() {
            tab.focus_prompt = true;
        }
    }

    pub fn open(&mut self, path: PathBuf, provider: Provider, wake: Wake, goal: Option<String>) {
        self.next += 1;
        let live = Terminal::start(path.clone(), 12, 96, wake);
        let editing = goal.is_some();
        self.tabs.push(Tab {
            id: self.next,
            initial_dir: path,
            live,
            provider,
            goal: goal.unwrap_or_default(),
            editing,
            confirm_close: false,
            focus_prompt: !editing,
            focus_goal: editing,
            selection: None,
            selecting: false,
            selection_rev: 0,
            paste: None,
            input_full: false,
            wheel: 0.0,
        });
        self.select(self.tabs.len() - 1);
    }

    pub fn close(&mut self) {
        if self.selected().is_none() {
            return;
        }
        self.tabs.remove(self.active);
        self.active = self.active.saturating_sub(1);
        if let Some(tab) = self.selected_mut() {
            tab.focus_prompt = true;
        }
    }

    fn poll(&mut self) {
        for tab in &mut self.tabs {
            let active = tab.live.control().delegated();
            tab.live.poll();
            if active && !tab.live.control().delegated() {
                if matches!(tab.live.control(), Control::Finished(_)) {
                    tab.goal.clear();
                }
                tab.focus_prompt = true;
            }
            if tab.selection_rev != tab.live.revision() {
                tab.selection = None;
                tab.selecting = false;
            }
        }
    }

    pub(crate) fn suspend(&mut self) {
        if let Some(tab) = self.selected_mut() {
            tab.suspend();
        }
        self.commands.pending_approval = None;
    }
}

pub struct Dock {
    pub open: bool,
    pub expanded: bool,
    pub height: f32,
    pub group: Group,
    current: Option<Context>,
    hidden: HashMap<Context, Group>,
}

impl Default for Dock {
    fn default() -> Self {
        Self {
            open: false,
            expanded: false,
            height: 270.0,
            group: Group::default(),
            current: None,
            hidden: HashMap::new(),
        }
    }
}

impl Dock {
    pub fn sync(&mut self, key: Context) {
        if self.current.as_ref() == Some(&key) {
            return;
        }
        if let Some(old) = self.current.replace(key.clone()) {
            self.group.suspend();
            self.hidden.insert(old, std::mem::take(&mut self.group));
        }
        self.group = self.hidden.remove(&key).unwrap_or_default();
        if let Some(tab) = self.group.selected_mut() {
            tab.focus_prompt = self.open;
        }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            if let Some(tab) = self.group.selected_mut() {
                tab.focus_prompt = true;
            }
        } else {
            self.expanded = false;
            self.group.suspend();
        }
    }

    pub fn poll(&mut self, visible: bool) {
        if (!visible || !self.open || self.group.mode != Mode::Live)
            && let Some(tab) = self.group.selected_mut()
            && tab.live.control().delegated()
        {
            tab.suspend();
        }
        self.group.poll();
        for group in self.hidden.values_mut() {
            group.poll();
        }
    }

    pub fn commands_for(&mut self, id: &str) -> Option<&mut Commands> {
        std::iter::once(&mut self.group)
            .chain(self.hidden.values_mut())
            .map(|g| &mut g.commands)
            .find(|c| c.running_id.as_deref() == Some(id))
    }
}
