use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::protocol::{AgentEvent, RuntimeError};

#[derive(Debug, Default)]
struct ControlState {
    paused: bool,
    cancelled: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ExecutionControl {
    inner: Arc<(Mutex<ControlState>, Condvar)>,
}

impl ExecutionControl {
    pub fn new() -> Self {
        Self::default()
    }

    /// Compare turn identity when a follow-up may already have started.
    pub fn same_turn(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    pub fn pause(&self) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.paused = true;
        cvar.notify_all();
    }

    pub fn resume(&self) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.paused = false;
        cvar.notify_all();
    }

    pub fn cancel(&self) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.cancelled = true;
        state.paused = false;
        cvar.notify_all();
    }

    pub fn is_paused(&self) -> bool {
        let (lock, _) = &*self.inner;
        lock.lock().unwrap_or_else(|e| e.into_inner()).paused
    }

    pub fn is_cancelled(&self) -> bool {
        let (lock, _) = &*self.inner;
        lock.lock().unwrap_or_else(|e| e.into_inner()).cancelled
    }

    pub fn checkpoint(&self, emit: &mut dyn FnMut(AgentEvent)) -> Result<(), RuntimeError> {
        let (lock, cvar) = &*self.inner;
        let state = lock.lock().unwrap_or_else(|e| e.into_inner());
        if state.cancelled {
            return Err(RuntimeError::Cancelled);
        }
        if !state.paused {
            return Ok(());
        }

        drop(state);
        emit(AgentEvent::Paused);

        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        while state.paused && !state.cancelled {
            state = cvar.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        let cancelled = state.cancelled;
        drop(state);

        if cancelled {
            return Err(RuntimeError::Cancelled);
        }
        emit(AgentEvent::Resumed);
        Ok(())
    }

    pub fn sleep_with_control(
        &self,
        duration: Duration,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<(), RuntimeError> {
        if duration.is_zero() {
            return self.checkpoint(emit);
        }

        let deadline = Instant::now() + duration;
        loop {
            self.checkpoint(emit)?;
            let now = Instant::now();
            if now >= deadline {
                return Ok(());
            }
            let remaining = deadline.saturating_duration_since(now);
            let wait_for = remaining.min(Duration::from_millis(25));
            let (lock, cvar) = &*self.inner;
            let state = lock.lock().unwrap_or_else(|e| e.into_inner());
            if state.cancelled || state.paused {
                continue;
            }
            let _ = cvar
                .wait_timeout(state, wait_for)
                .unwrap_or_else(|e| e.into_inner());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;

    #[test]
    fn pause_blocks_until_resumed_and_emits_events() {
        let control = ExecutionControl::new();
        let control_bg = control.clone();
        control.pause();

        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let mut emit = |ev| {
                let _ = tx.send(ev);
            };
            control_bg.checkpoint(&mut emit)
        });

        let first = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("paused event");
        assert_eq!(first, AgentEvent::Paused);
        assert!(control.is_paused());

        control.resume();
        let second = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("resumed event");
        assert_eq!(second, AgentEvent::Resumed);
        assert!(handle.join().expect("thread join").is_ok());
    }

    #[test]
    fn cancel_unblocks_paused_checkpoint() {
        let control = ExecutionControl::new();
        let control_bg = control.clone();
        control.pause();

        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let mut emit = |ev| {
                let _ = tx.send(ev);
            };
            control_bg.checkpoint(&mut emit)
        });

        let first = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("paused event");
        assert_eq!(first, AgentEvent::Paused);

        control.cancel();
        let res = handle.join().expect("thread join");
        assert!(matches!(res, Err(RuntimeError::Cancelled)));
    }
}
