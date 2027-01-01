//! Blocking PTY operations live off the UI thread. The reader stays alive while
//! ConPTY is closing, otherwise ClosePseudoConsole can deadlock on a full pipe.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

use super::Wake;

pub(super) enum Event {
    Started(u32),
    Data(u64, Vec<u8>),
    Rejected(u64),
    Exited(u32),
    Error(String),
}

enum Request {
    User(Vec<u8>),
    Agent {
        bytes: Vec<u8>,
        revision: u64,
        ticket: u64,
    },
    Size(PtySize),
}

pub(super) struct Transport {
    inbox: Receiver<Event>,
    sender: SyncSender<Request>,
    closed: Arc<AtomicBool>,
    lease: Arc<AtomicU64>,
    revision: Arc<AtomicU64>,
}

#[derive(Clone)]
struct Output {
    sender: SyncSender<Event>,
    wake: Wake,
    closed: Arc<AtomicBool>,
    lease: Arc<AtomicU64>,
    revision: Arc<AtomicU64>,
}

impl Output {
    fn publish(&self, event: Event) -> bool {
        if self.closed.load(Ordering::Acquire) || self.sender.send(event).is_err() {
            return false;
        }
        (self.wake)();
        true
    }
}

pub(super) fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 150),
        cols: cols.clamp(12, 420),
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Transport {
    pub fn start(cwd: PathBuf, size: PtySize, wake: Wake) -> Self {
        let (tx, inbox) = sync_channel(96);
        let (sender, receiver) = sync_channel(128);
        let closed = Arc::new(AtomicBool::new(false));
        let lease = Arc::new(AtomicU64::new(0));
        let revision = Arc::new(AtomicU64::new(0));
        let output = Output {
            sender: tx,
            wake,
            closed: closed.clone(),
            lease: lease.clone(),
            revision: revision.clone(),
        };
        thread::spawn(move || {
            if let Err(error) = run(&cwd, size, receiver, &output) {
                output.publish(Event::Error(error.to_string()));
            }
        });
        Self {
            inbox,
            sender,
            closed,
            lease,
            revision,
        }
    }

    pub fn event(&self) -> Option<Event> {
        self.inbox.try_recv().ok()
    }

    pub fn resize(&self, size: PtySize) -> bool {
        self.sender.try_send(Request::Size(size)).is_ok()
    }

    pub fn input(&self, bytes: Vec<u8>) -> bool {
        self.sender.try_send(Request::User(bytes)).is_ok()
    }

    pub fn revoke(&self) -> u64 {
        self.lease.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn latest(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    pub fn agent(&self, bytes: Vec<u8>, revision: u64, ticket: u64) -> bool {
        self.sender
            .try_send(Request::Agent {
                bytes,
                revision,
                ticket,
            })
            .is_ok()
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        self.revoke();
        self.closed.store(true, Ordering::Release);
    }
}

#[cfg(windows)]
fn shell() -> CommandBuilder {
    // Use an absolute executable path, never a binary in the open repository.
    let pwsh = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("pwsh.exe"))
            .find(|p| p.is_file())
    });
    let program = pwsh.unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
    });
    let mut cmd = CommandBuilder::new(program);
    cmd.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command",
        r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $OutputEncoding=[Console]::OutputEncoding; if(Get-Module PSReadLine){Set-PSReadLineOption -HistorySaveStyle SaveNothing; if((Get-Command Set-PSReadLineOption).Parameters.ContainsKey('PredictionSource')){Set-PSReadLineOption -PredictionSource None}}; function global:prompt { 'PS ' + $PWD.Path + '> ' }"#]);
    cmd
}

#[cfg(unix)]
fn shell() -> CommandBuilder {
    let bash = Path::new("/bin/bash").is_file();
    let mut cmd = CommandBuilder::new(if bash { "/bin/bash" } else { "/bin/sh" });
    if bash {
        cmd.args(["--noprofile", "--norc"]);
        cmd.env("PS1", r"\w $ ");
    } else {
        cmd.env("PS1", "$ ");
    }
    cmd.arg("-i");
    cmd.env("HISTFILE", "/dev/null");
    cmd.env_remove("PROMPT_COMMAND");
    cmd.env_remove("BASH_ENV");
    cmd.env_remove("ENV");
    cmd
}

fn run(
    cwd: &Path,
    size: PtySize,
    receiver: Receiver<Request>,
    out: &Output,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if !cwd.is_dir() || !cwd.is_absolute() {
        return Err(format!("Invalid terminal directory: {}", cwd.display()).into());
    }
    let pair = native_pty_system().openpty(size)?;
    let mut cmd = shell();
    cmd.cwd(cwd);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    let mut child = pair.slave.spawn_command(cmd)?;
    drop(pair.slave);
    out.publish(Event::Started(child.process_id().unwrap_or_default()));
    let read_out = out.clone();
    let drain = thread::spawn(move || {
        let mut buf = [0_u8; 8192];
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break, // Unix PTYs report EIO at EOF.
            };
            let rev = read_out.revision.fetch_add(1, Ordering::AcqRel) + 1;
            if !read_out.publish(Event::Data(rev, buf[..n].to_vec())) {
                break;
            }
        }
    });

    // Serialise resize and write requests. Re-check ownership and output at
    // the actual write boundary, including after a pending approval.
    let result = loop {
        if out.closed.load(Ordering::Acquire) {
            break Ok(None);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(Some(status.exit_code())),
            Err(err) => break Err(err.to_string()),
            Ok(None) => {}
        }
        let request = match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(r) => r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => break Ok(None),
        };
        let bytes = match request {
            Request::Size(size) => {
                if let Err(err) = pair.master.resize(size) {
                    break Err(err.to_string());
                }
                continue;
            }
            Request::Agent {
                bytes,
                revision,
                ticket,
            } => {
                if out.lease.load(Ordering::Acquire) != ticket
                    || out.revision.load(Ordering::Acquire) != revision
                {
                    out.publish(Event::Rejected(ticket));
                    continue;
                }
                bytes
            }
            Request::User(bytes) => bytes,
        };
        if let Err(err) = writer.write_all(&bytes).and_then(|()| writer.flush()) {
            break Err(err.to_string());
        }
    };
    if !matches!(result, Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }
    drop(writer);
    drop(pair.master);
    if drain.is_finished() {
        let _ = drain.join();
    }
    if let Some(code) = result? {
        out.publish(Event::Exited(code));
    }
    Ok(())
}
