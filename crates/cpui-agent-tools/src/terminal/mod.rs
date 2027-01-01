//! A shared, in-memory terminal. Handing off transfers the right to send the
//! next line, never a child process or a reconstructed shell transcript.
mod handoff;
mod pty;

use std::num::NonZeroU16;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

pub use handoff::{Control, Planner, screen_for_agent};
pub use vt100::{Color as CellColor, Screen};

use handoff::Decision;
use pty::{Event, Transport};

pub type Wake = Arc<dyn Fn() + Send + Sync>;
const SETTLE: Duration = Duration::from_millis(380);
const MAX_STEPS: usize = 16;

#[derive(Default)]
struct Replies(Vec<u8>);

impl vt100::Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if i1.is_some() || i2.is_some() || self.0.len() > 256 {
            return;
        }
        let first = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        match (c, first) {
            ('n', 6) => {
                let (row, col) = screen.cursor_position();
                self.0
                    .extend(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
            }
            ('n', 5) => self.0.extend(b"\x1b[0n"),
            ('c', 0) => self.0.extend(b"\x1b[?1;2c"),
            _ => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Process {
    Starting,
    Running(u32),
    Exited(u32),
    Failed(String),
}

struct Turn {
    revision: u64,
    result: Receiver<Result<Decision, String>>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

struct Delegate {
    goal: String,
    planner: Planner,
    ticket: u64,
    actions: Vec<String>,
    turns: usize,
    turn: Option<Turn>,
    pending_at: u64,
    sent_at: Option<u64>,
    waiting_for_change: Option<u64>,
    earliest: Instant,
}

pub struct Terminal {
    transport: Transport,
    wake: Wake,
    parser: vt100::Parser<Replies>,
    process: Process,
    revision: u64,
    updated: Instant,
    control: Control,
    delegate: Option<Delegate>,
}

impl Terminal {
    pub fn start(path: PathBuf, rows: u16, columns: u16, wake: Wake) -> Self {
        let size = pty::size(rows, columns);
        Self {
            transport: Transport::start(path, size, wake.clone()),
            wake,
            parser: vt100::Parser::new_with_callbacks(
                NonZeroU16::new(size.rows).unwrap(),
                NonZeroU16::new(size.cols).unwrap(),
                2000,
                Replies::default(),
            ),
            process: Process::Starting,
            revision: 0,
            updated: Instant::now(),
            control: Control::Human,
            delegate: None,
        }
    }

    pub fn process(&self) -> &Process {
        &self.process
    }
    pub fn control(&self) -> &Control {
        &self.control
    }
    pub fn screen(&self) -> &Screen {
        self.parser.screen()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn scroll(&mut self, offset: usize) {
        self.parser.screen_mut().set_scrollback(offset);
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let size = pty::size(rows, cols);
        let dims = (
            NonZeroU16::new(size.rows).unwrap(),
            NonZeroU16::new(size.cols).unwrap(),
        );
        if self.screen().size() != dims && self.transport.resize(size) {
            self.parser.set_size(dims.0, dims.1);
            self.updated = Instant::now();
            // A new terminal can be sized for the first time when the goal
            // editor closes. No planner has seen a screen yet in that case.
            if self.delegate.as_ref().is_some_and(|d| d.turns != 0) {
                self.stop(Control::Stale);
            }
        }
    }

    pub fn input(&mut self, bytes: &[u8]) -> bool {
        if bytes.is_empty()
            || bytes.len() > 65_536
            || !matches!(self.process, Process::Starting | Process::Running(_))
        {
            return false;
        }
        self.take_back();
        self.scroll(0);
        self.updated = Instant::now();
        self.transport.input(bytes.to_vec())
    }

    pub fn take_back(&mut self) {
        self.stop(Control::Human);
    }

    fn stop(&mut self, control: Control) {
        self.transport.revoke();
        self.delegate = None;
        self.control = control;
    }

    pub fn hand_off(&mut self, goal: &str, planner: Planner) -> bool {
        let goal = goal.trim();
        if goal.is_empty()
            || goal.len() > 4096
            || !matches!(self.process, Process::Starting | Process::Running(_))
        {
            return false;
        }
        self.scroll(0);
        self.delegate = Some(Delegate {
            goal: goal.to_owned(),
            planner,
            ticket: self.transport.revoke(),
            turns: 0,
            actions: Vec::new(),
            turn: None,
            pending_at: 0,
            sent_at: None,
            waiting_for_change: None,
            earliest: Instant::now() + SETTLE,
        });
        self.control = Control::Observing;
        true
    }

    pub fn approve(&mut self) -> bool {
        if let Control::Approval(line) = &self.control
            && let Some(agent) = &self.delegate
        {
            let (command, rev) = (line.clone(), agent.pending_at);
            return self.submit(command, rev);
        }
        false
    }

    fn submit(&mut self, command: String, revision: u64) -> bool {
        if revision != self.revision
            || revision != self.transport.latest()
            || self.screen().scrollback() != 0
        {
            self.stop(Control::Stale);
            return false;
        }
        let Some(agent) = self.delegate.as_mut() else {
            return false;
        };
        if !self
            .transport
            .agent(format!("{command}\r").into_bytes(), revision, agent.ticket)
        {
            self.stop(Control::Stale);
            return false;
        }
        agent.actions.push(command);
        agent.sent_at = Some(revision);
        self.control = Control::Observing;
        true
    }

    /// Drain a bounded amount of PTY output. Called for background tabs too.
    pub fn poll(&mut self) {
        for _ in 0..48 {
            let Some(event) = self.transport.event() else {
                return;
            };
            match event {
                Event::Started(pid) => self.process = Process::Running(pid),
                Event::Data(rev, data) => {
                    self.parser.process(&data);
                    let response = std::mem::take(&mut self.parser.callbacks_mut().0);
                    if !response.is_empty() {
                        self.transport.input(response);
                    }
                    self.revision = rev;
                    self.updated = Instant::now();
                    if matches!(self.control, Control::Approval(_)) {
                        self.stop(Control::Stale);
                    }
                }
                Event::Rejected(ticket) => {
                    if self.delegate.as_ref().is_some_and(|d| d.ticket == ticket) {
                        self.stop(Control::Stale);
                    }
                }
                Event::Exited(code) => {
                    self.take_back();
                    self.process = Process::Exited(code);
                }
                Event::Error(error) => {
                    self.take_back();
                    self.process = Process::Failed(error);
                }
            }
        }
        (self.wake)();
    }

    // A long project path can wrap over multiple physical rows, especially
    // with the sidebar open. Keep the full prompt for approvals and detection.
    fn current_start(&self) -> u16 {
        let (mut row, _) = self.screen().cursor_position();
        while row > 0 && self.screen().row_wrapped(row - 1) {
            row -= 1;
        }
        row
    }

    pub fn current_line(&self) -> String {
        let (row, _) = self.screen().cursor_position();
        self.screen()
            .contents_between(self.current_start(), 0, row, self.screen().size().1.get())
    }

    pub fn awaiting_user(&self) -> bool {
        if self.at_prompt() {
            return false;
        }
        let line = self.current_line();
        if !line.trim().is_empty() {
            return handoff::needs_human(&line);
        }
        // Some tools put the input cursor on a new row below a challenge.
        let row = self.current_start();
        row > 0
            && handoff::needs_human(&self.screen().contents_between(
                row - 1,
                0,
                row - 1,
                self.screen().size().1.get(),
            ))
    }

    pub fn at_prompt(&self) -> bool {
        let screen = self.screen();
        if screen.alternate_screen() || screen.scrollback() > 0 {
            return false;
        }
        let (row, col) = screen.cursor_position();
        let line = self.current_line();
        let text = line.trim_end();
        let before = screen.contents_between(self.current_start(), 0, row, col);
        if before.trim_end() != text {
            return false;
        }
        if cfg!(windows) {
            text.starts_with("PS ") && text.ends_with('>') && !text[..text.len() - 1].contains('>')
        } else {
            text == "$"
                || (text.starts_with(['~', '/'])
                    && text.ends_with(" $")
                    && !text[..text.len() - 2].contains(" $ "))
        }
    }

    /// Called only for the active, visible tab, after handling the user's keys.
    /// Returns whether the host should schedule another short polling interval.
    pub fn advance(&mut self) -> bool {
        if !matches!(self.control, Control::Thinking | Control::Observing) {
            return false;
        }
        if !matches!(self.process, Process::Running(_)) || self.revision == 0 {
            return true;
        }
        if self.screen().scrollback() > 0 {
            self.take_back();
            return false;
        }
        if self.updated.elapsed() < SETTLE || self.transport.latest() != self.revision {
            return true;
        }
        // An approved answer can still be queued in the PTY writer. The
        // prompt it answers is not a new request for input. Only interpret
        // a challenge after output actually advances past the submitted line.
        let sent_at = self.delegate.as_ref().and_then(|d| d.sent_at);
        if sent_at == Some(self.revision) {
            return true;
        }
        let ready = self.at_prompt();
        if !ready {
            let asks_for_input = sent_at.is_some()
                && self
                    .current_line()
                    .trim_end()
                    .ends_with([':', '?', '：', '？', '>']);
            if self.awaiting_user() || asks_for_input {
                self.stop(Control::Sensitive);
                return false;
            }
        }

        let Some(agent) = self.delegate.as_mut() else {
            return false;
        };
        if let Some(turn) = &agent.turn {
            use std::sync::mpsc::TryRecvError;
            let result = match turn.result.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => Err("Agent disconnected".into()),
            };
            let revision = turn.revision;
            agent.turn = None;
            if revision != self.revision {
                self.stop(Control::Stale);
                return false;
            }
            match result {
                Ok(Decision::Line { command }) => {
                    if !ready
                        || !handoff::automatic(&command)
                        || agent.actions.last() == Some(&command)
                    {
                        agent.pending_at = revision;
                        self.control = Control::Approval(command);
                    } else {
                        self.submit(command, revision);
                    }
                }
                Ok(Decision::Wait {}) => {
                    // Never bill the next turn for exactly the same idle screen.
                    agent.waiting_for_change = Some(revision);
                    agent.earliest = Instant::now() + Duration::from_millis(700);
                    self.control = Control::Observing;
                }
                Ok(Decision::Ask { message }) => self.stop(Control::Question(message)),
                Ok(Decision::Done { message }) => self.stop(Control::Finished(message)),
                Err(err) => self.stop(Control::Error(err)),
            }
            return matches!(self.control, Control::Observing);
        }

        if agent.earliest > Instant::now() {
            return true;
        }
        if agent.waiting_for_change == Some(self.revision) {
            return true;
        }
        agent.waiting_for_change = None;
        // Slow commands can run for minutes. Wait for the prompt without
        // billing more planner turns for a program that is still running.
        if sent_at.is_some() && !ready {
            return true;
        }
        agent.sent_at = None;
        if agent.turns >= MAX_STEPS {
            self.stop(Control::Limit);
            return false;
        }
        let prompt = handoff::prompt(
            &agent.goal,
            &self.parser.screen().contents(),
            &agent.actions,
            ready,
        );
        let plan = agent.planner.clone();
        let (tx, result) = channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        agent.turns += 1;
        agent.turn = Some(Turn {
            revision: self.revision,
            result,
            cancelled,
        });
        self.control = Control::Thinking;
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let response = plan(&prompt, &flag).and_then(|raw| handoff::parse(&raw));
            if !flag.load(Ordering::Acquire) && tx.send(response).is_ok() {
                wake();
            }
        });
        true
    }
}
