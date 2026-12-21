//! End-to-end MCP handshake over stdio against the real `freecuts mcp` binary.

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn send(stdin: &mut impl Write, message: &Value) {
    writeln!(stdin, "{message}").unwrap();
    stdin.flush().unwrap();
}

fn recv(reader: &mut impl BufRead) -> Value {
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

#[test]
fn mcp_stdio_handshake_and_caption_tools() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_freecuts"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn freecuts mcp");
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());

    send(
        &mut stdin,
        &serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2024-11-05", "clientInfo": {"name": "test"}}}),
    );
    let init = recv(&mut reader);
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init["result"]["serverInfo"]["name"], "freecuts");

    // Notification: no reply. The next reply must be the ping's.
    send(&mut stdin, &serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    send(&mut stdin, &serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}));
    let pong = recv(&mut reader);
    assert_eq!(pong["id"], 2);

    send(&mut stdin, &serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}));
    let list = recv(&mut reader);
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 3);

    let srt = "1\n00:00:01,000 --> 00:00:02,500\nNamaste duniya\n";
    send(
        &mut stdin,
        &serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {"name": "caption_import", "arguments": {"text": srt}}}),
    );
    let imported = recv(&mut reader);
    let cues_text = imported["result"]["content"][0]["text"].as_str().unwrap();
    let cues: Value = serde_json::from_str(cues_text).unwrap();
    assert_eq!(cues[0]["text"], "Namaste duniya");
    assert_eq!(cues[0]["start"], 30); // 1s at 30 fps

    send(
        &mut stdin,
        &serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": {"name": "caption_export", "arguments": {"cues": cues, "format": "srt"}}}),
    );
    let exported = recv(&mut reader);
    let srt_out = exported["result"]["content"][0]["text"].as_str().unwrap();
    assert!(srt_out.contains("Namaste duniya"));

    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
}
