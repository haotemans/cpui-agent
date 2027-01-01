//! Fake inference endpoints used by the desktop, runtime and orchestrator tests.
//! Binds only on loopback. Every request is parsed before returning a response.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpui_agent_runtime::{ModelConnection, ModelProtocol};
use serde_json::{Value, json};

pub struct Model {
    pub connection: ModelConnection,
    pub requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Model {
    pub fn replies(messages: &[&str]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let connection = ModelConnection::new(ModelProtocol::Chat, &endpoint, "yi-test", "");
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = requests.clone();
        let replies = messages.iter().map(|m| m.to_string()).collect::<Vec<_>>();
        let thread = std::thread::spawn(move || {
            while !stopped.load(Ordering::Acquire) {
                if let Ok((mut stream, _)) = listener.accept() {
                    // Only accept() should poll. In particular Winsock can pass a
                    // listener's nonblocking mode to the accepted connection.
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(3)))
                        .unwrap();
                    let request = read_request(&mut stream);
                    let path = request["path"].as_str().unwrap().to_owned();
                    let index = {
                        let mut log = log.lock().unwrap();
                        log.push(request);
                        log.len() - 1
                    };
                    let Some(answer) = replies.get(index) else {
                        let _ = stream.write_all(
                            b"HTTP/1.1 500 Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        continue;
                    };
                    let data = match path.as_str() {
                        p if p.ends_with("/chat/completions") => json!({"choices":[{"message":{"content":answer}}]}),
                        p if p.ends_with("/responses") => json!({"output":[{"type":"message","content":[{"type":"output_text","text":answer}]}]}),
                        p if p.ends_with("/messages") => json!({"content":[{"type":"text","text":answer}]}),
                        p if p.ends_with("/api/chat") => json!({"message":{"content":answer}}),
                        _=>json!({}),
                    }.to_string();
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                        data.len(),
                        data
                    );
                } else {
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
        });
        Self {
            connection,
            requests,
            stop,
            thread: Some(thread),
        }
    }
}
impl Drop for Model {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take()
            && let Err(cause) = handle.join()
            && !std::thread::panicking()
        {
            // Preserve the first failure instead of aborting on a second panic during cleanup.
            std::panic::resume_unwind(cause);
        }
    }
}

fn read_request(stream: &mut TcpStream) -> Value {
    let mut reader = BufReader::new(stream);
    let mut head = String::new();
    reader.read_line(&mut head).unwrap();
    assert!(head.starts_with("POST "));
    let path = head.split_whitespace().nth(1).unwrap();
    let mut headers = json!({});
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        if line.trim().is_empty() {
            break;
        }
        let (key, value) = line.split_once(':').unwrap();
        headers[key.to_ascii_lowercase()] = json!(value.trim());
    }
    let count: usize = headers["content-length"].as_str().unwrap().parse().unwrap();
    assert!(count < 2_000_000);
    let mut body = vec![0; count];
    reader.read_exact(&mut body).unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    json!({"path":path,"headers":headers,"body":body})
}
