#[path = "../../test-support/model.rs"]
mod model;
use model::Model;

use cpui_agent_runtime::{ModelConnection, ModelProtocol, NativeAgentAdapter, NativeAgentConfig};
use std::sync::atomic::AtomicBool;

#[test]
fn chat_responses_messages_and_ollama_send_only_inference_requests() {
    let server = Model::replies(&["chat", "responses", "messages", "ollama"]);
    for protocol in ModelProtocol::ALL {
        let mut connection = server.connection.clone();
        connection.protocol = protocol;
        connection.set_session_key("only-for-test");
        assert_eq!(
            connection
                .infer("test system", "test input", || false)
                .unwrap(),
            protocol.id()
        );
        assert!(!format!("{connection:?}").contains("only-for-test"));
    }
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for (request, path) in requests.iter().zip([
        "/v1/chat/completions",
        "/v1/responses",
        "/v1/messages",
        "/api/chat",
    ]) {
        assert_eq!(request["path"], path);
        let headers = &request["headers"];
        if path.ends_with("/messages") {
            assert_eq!(headers["x-api-key"], "only-for-test");
            assert_eq!(headers["anthropic-version"], "2023-06-01");
            assert!(headers["authorization"].is_null());
        } else {
            assert_eq!(headers["authorization"], "Bearer only-for-test");
        }
        let body = &request["body"];
        assert_eq!(body["model"], "yi-test");
        assert!(!body.to_string().contains("only-for-test"));
        if path.ends_with("/responses") {
            assert_eq!(body["input"], "test input");
            assert_eq!(body["instructions"], "test system");
            assert_eq!(body["store"], false);
        } else if path.ends_with("/messages") {
            assert_eq!(body["system"], "test system");
            assert_eq!(body["messages"][0]["content"], "test input");
        } else {
            assert_eq!(body["messages"][0]["content"], "test system");
            assert_eq!(body["messages"][1]["content"], "test input");
            assert_eq!(body["stream"], false);
        }
    }
}

#[test]
fn model_validation_rejects_credentials_and_insecure_remote_urls() {
    let mut model = ModelConnection::new(
        ModelProtocol::Chat,
        "https://example.org/gateway/v2",
        "abc",
        "",
    );
    assert_eq!(
        model.request_url().unwrap().path(),
        "/gateway/v2/chat/completions"
    );
    model.endpoint = "https://example.org/gateway/v2/chat/completions".into();
    assert_eq!(
        model.request_url().unwrap().path(),
        "/gateway/v2/chat/completions"
    );
    model.set_session_key("only-for-test");
    model.endpoint = "https://other.invalid".into();
    assert!(model.ready().is_err());
    for url in [
        "https://abc:xyz@example.org",
        "https://example.org/?api_key=abc",
        "http://example.org",
        "file:///tmp/a",
        "http://localhost.example.org/",
        "https://example.org#key",
    ] {
        model.endpoint = url.into();
        assert!(model.validate().is_err(), "{url}");
    }
    model.endpoint = "http://[::1]:11434".into();
    assert!(model.validate().is_ok());
}

#[test]
fn terminal_uses_yi_model_and_ignores_cancelled_turns() {
    let proposal = r#"{"action":"done","message":"done"}"#;
    let mock = Model::replies(&[proposal]);
    let planner = NativeAgentAdapter::new(NativeAgentConfig {
        connection: mock.connection.clone(),
        custom_notes: "Only suggest inspection".into(),
    })
    .terminal_planner();
    assert!(planner("unused", &AtomicBool::new(true)).is_err());
    assert_eq!(
        planner("handoff input", &AtomicBool::new(false)).unwrap(),
        proposal
    );
    let requests = mock.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let body = &requests[0]["body"];
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("Only suggest inspection")
    );
    assert_eq!(body["messages"][1]["content"], "handoff input");
}

#[test]
fn connection_errors_and_credential_echoes_fail_without_leaking_the_key() {
    let mock = Model::replies(&["returning only-for-test"]);
    let mut connection = mock.connection.clone();
    connection.set_session_key("only-for-test");
    assert!(!connection.probe().unwrap_err().contains("only-for-test"));
    assert_eq!(connection.probe().unwrap_err(), "HTTP 500");
    assert_eq!(mock.requests.lock().unwrap().len(), 2);
}

#[test]
fn loopback_model_waits_for_the_body_when_headers_arrive_first() {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    let mock = Model::replies(&["OK"]);
    let addr = mock.connection.endpoint.strip_prefix("http://").unwrap();
    let mut conn = TcpStream::connect(addr).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    let body = r#"{"model":"yi-test"}"#;
    write!(
        conn,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: {addr}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .unwrap();
    // The accept loop polls every 4 ms. Ensure it has time to read just the header.
    std::thread::sleep(Duration::from_millis(125));
    conn.write_all(body.as_bytes()).unwrap();
    let mut response = String::new();
    conn.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200"));
    assert_eq!(mock.requests.lock().unwrap()[0]["body"]["model"], "yi-test");
}
