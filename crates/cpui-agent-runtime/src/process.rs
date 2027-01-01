use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::control::ExecutionControl;
use crate::protocol::{
    AgentAdapter, AgentEvent, AgentTurnRequest, AgentTurnResult, ReviewOutcome, RuntimeError,
};

#[derive(Debug, Clone)]
pub struct ProcessJsonlAdapter {
    id: String,
    display_name: String,
    program: String,
    args: Vec<String>,
}

impl ProcessJsonlAdapter {
    pub fn new(
        id: impl Into<String>,
        display_name: impl Into<String>,
        program: impl Into<String>,
        args: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            program: program.into(),
            args,
        }
    }
}

impl AgentAdapter for ProcessJsonlAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.display_name
    }

    fn run_turn(
        &self,
        request: &AgentTurnRequest,
        control: &ExecutionControl,
        emit: &mut dyn FnMut(AgentEvent),
    ) -> Result<AgentTurnResult, RuntimeError> {
        control.checkpoint(emit)?;

        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args)
            .current_dir(&request.worktree_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|err| {
            RuntimeError::Adapter(format!("failed to spawn `{}`: {err}", self.program))
        })?;

        if let Some(mut stdin) = child.stdin.take() {
            let payload = serde_json::to_string(request)
                .map_err(|err| RuntimeError::Adapter(format!("serialize request failed: {err}")))?;
            let _ = stdin.write_all(payload.as_bytes());
            let _ = stdin.write_all(b"\n");
            let _ = stdin.flush();
        }

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| RuntimeError::Adapter("child stdout pipe unavailable".to_string()))?;
        let stderr = child.stderr.take();

        let stderr_handle = thread::spawn(move || {
            let mut buf = String::new();
            if let Some(mut pipe) = stderr {
                let _ = pipe.read_to_string(&mut buf);
            }
            buf
        });

        let child_arc = Arc::new(Mutex::new(child));
        let done = Arc::new(AtomicBool::new(false));
        let watcher_child = Arc::clone(&child_arc);
        let watcher_done = Arc::clone(&done);
        let watcher_control = control.clone();
        let watcher = thread::spawn(move || {
            while !watcher_done.load(Ordering::Acquire) {
                if watcher_control.is_cancelled() {
                    let mut guard = watcher_child.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = guard.kill();
                    break;
                }
                {
                    let mut guard = watcher_child.lock().unwrap_or_else(|e| e.into_inner());
                    if matches!(guard.try_wait(), Ok(Some(_))) {
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(20));
            }
        });

        let mut last_summary: Option<String> = None;
        let mut review_outcome: Option<ReviewOutcome> = None;
        let mut read_error: Option<String> = None;

        for line in BufReader::new(stdout).lines() {
            if control.is_cancelled() {
                break;
            }
            match line {
                Ok(raw) => {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<AgentEvent>(trimmed) {
                        Ok(event) => {
                            if let AgentEvent::ReviewSubmitted { outcome } = &event {
                                review_outcome = Some(outcome.clone());
                            }
                            if let AgentEvent::TurnFinished { summary, .. } = &event {
                                last_summary = Some(summary.clone());
                            }
                            emit(event);
                        }
                        Err(err) => {
                            emit(AgentEvent::AssistantMessage {
                                role: request.role,
                                content: format!("[raw stdout] {trimmed} (parse note: {err})"),
                            });
                        }
                    }
                }
                Err(err) => {
                    read_error = Some(err.to_string());
                    break;
                }
            }
        }

        if control.is_cancelled() {
            let mut guard = child_arc.lock().unwrap_or_else(|e| e.into_inner());
            let _ = guard.kill();
        }
        let status = {
            let mut guard = child_arc.lock().unwrap_or_else(|e| e.into_inner());
            guard.wait()
        };
        done.store(true, Ordering::Release);
        let _ = watcher.join();
        let stderr_text = stderr_handle.join().unwrap_or_default();

        if control.is_cancelled() {
            return Err(RuntimeError::Cancelled);
        }

        if let Some(err) = read_error {
            return Err(RuntimeError::Adapter(format!("stdout read error: {err}")));
        }

        let status = status.map_err(RuntimeError::Io)?;
        if !status.success() {
            let detail = stderr_text.trim();
            return Err(RuntimeError::Adapter(format!(
                "adapter `{}` exited with status {}{}",
                self.id,
                status,
                if detail.is_empty() {
                    String::new()
                } else {
                    format!(": {detail}")
                }
            )));
        }

        Ok(AgentTurnResult {
            summary: last_summary.unwrap_or_else(|| format!("Adapter `{}` finished.", self.id)),
            review_outcome,
        })
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;
    use crate::protocol::AgentRole;

    fn python_bin() -> &'static str {
        if cfg!(windows) { "python" } else { "python3" }
    }

    fn sample_request(dir: &std::path::Path) -> AgentTurnRequest {
        AgentTurnRequest {
            task_id: "task-jsonl".to_string(),
            task_title: "Stream JSONL".to_string(),
            prompt: "Emit events".to_string(),
            role: AgentRole::Reviewer,
            attempt: 1,
            worktree_path: dir.to_path_buf(),
            changed_files: vec!["pricing.py".to_string()],
            unified_diff: "+line".to_string(),
            last_check: None,
            review_feedback: None,
        }
    }

    #[test]
    fn process_jsonl_adapter_streams_pi_events_and_review_outcome() {
        let tmp = tempdir().unwrap();
        let script = r#"
import json, sys
req = json.loads(sys.stdin.readline())
events = [
    {"type": "turn_started", "role": req["role"], "attempt": req["attempt"], "adapter_id": "py-jsonl"},
    {"type": "assistant_message", "role": req["role"], "content": "Inspecting " + req["task_id"]},
    {"type": "tool_execution_start", "role": req["role"], "call_id": "c1", "tool_name": "inspect_diff", "arguments_summary": "1 file"},
    {"type": "tool_execution_end", "role": req["role"], "call_id": "c1", "tool_name": "inspect_diff", "success": True, "output_summary": "ok"},
    {"type": "review_submitted", "outcome": {"verdict": "approved", "summary": "LGTM via JSONL"}},
    {"type": "turn_finished", "role": req["role"], "summary": "Done streaming"},
]
for ev in events:
    print(json.dumps(ev), flush=True)
"#;
        let adapter = ProcessJsonlAdapter::new(
            "py-jsonl",
            "Python JSONL Test",
            python_bin(),
            vec!["-c".to_string(), script.to_string()],
        );
        let control = ExecutionControl::new();
        let mut received = Vec::new();
        let res = adapter
            .run_turn(&sample_request(tmp.path()), &control, &mut |ev| {
                received.push(ev);
            })
            .unwrap();

        assert_eq!(received.len(), 6);
        assert_eq!(res.summary, "Done streaming");
        assert!(matches!(
            res.review_outcome,
            Some(ReviewOutcome::Approved { summary }) if summary == "LGTM via JSONL"
        ));
    }

    #[test]
    fn process_jsonl_adapter_cancel_terminates_running_subprocess() {
        let tmp = tempdir().unwrap();
        let script = r#"
import json, sys, time
_ = sys.stdin.readline()
print(json.dumps({"type": "turn_started", "role": "reviewer", "attempt": 1, "adapter_id": "py-sleep"}), flush=True)
time.sleep(30)
"#;
        let adapter = ProcessJsonlAdapter::new(
            "py-sleep",
            "Python Sleeper",
            python_bin(),
            vec!["-c".to_string(), script.to_string()],
        );
        let control = ExecutionControl::new();
        let control_bg = control.clone();
        let canceller = thread::spawn(move || {
            thread::sleep(Duration::from_millis(120));
            control_bg.cancel();
        });

        let err = adapter
            .run_turn(&sample_request(tmp.path()), &control, &mut |_| {})
            .unwrap_err();
        let _ = canceller.join();
        assert!(matches!(err, RuntimeError::Cancelled));
    }
}
