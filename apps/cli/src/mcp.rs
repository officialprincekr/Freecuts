//! Minimal MCP (Model Context Protocol) server over stdio.
//!
//! JSON-RPC 2.0, one message per line. Exposes the offline FreeCuts helpers
//! as MCP tools so AI agents can inspect projects and move captions around.
//! Protocol version is echoed from the client's `initialize` request.

use freecuts_core::project::Project;
use freecuts_core::text::{CaptionCue, export_ass, export_srt, export_vtt, import_srt_or_vtt};
use freecuts_core::time::Fps;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::Path;

/// Runs the server on stdin/stdout until the stream closes.
pub fn serve_stdio() -> std::process::ExitCode {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    match serve(stdin.lock(), stdout.lock()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Serves newline-delimited JSON-RPC on `reader`/`writer`. Returns when the
/// input stream closes.
pub fn serve(mut reader: impl BufRead, mut writer: impl Write) -> std::io::Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(trimmed) {
            Ok(request) => handle(&request),
            Err(e) => Some(json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": {"code": -32700, "message": format!("parse error: {e}")},
            })),
        };
        if let Some(response) = response {
            writeln!(writer, "{response}")?;
            writer.flush()?;
        }
    }
}

/// Handles one JSON-RPC message. Returns `None` for notifications.
fn handle(request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(|m| m.as_str())?;
    let params = request.get("params").cloned().unwrap_or(Value::Null);

    let result: Result<Value, (i64, String)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2024-11-05"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "freecuts", "version": env!("CARGO_PKG_VERSION")},
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => call_tool(&params),
        _ => Err((-32601, format!("method not found: {method}"))),
    };

    // Notifications (no id) never get a response.
    let id = id?;
    Some(match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message)) => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
        }
    })
}

fn tools() -> Value {
    json!([
        {
            "name": "project_info",
            "description": "Summarize a .fctsproj project: name, schema, fps, duration, tracks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Path to the .fctsproj file"}
                },
                "required": ["path"]
            }
        },
        {
            "name": "caption_import",
            "description": "Parse SRT or VTT subtitles into caption cues with frame timing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": {"type": "string", "description": "SRT or VTT file contents"},
                    "fps_num": {"type": "integer", "description": "Frame rate numerator (default 30)"},
                    "fps_den": {"type": "integer", "description": "Frame rate denominator (default 1)"}
                },
                "required": ["text"]
            }
        },
        {
            "name": "caption_export",
            "description": "Render caption cues to SRT, VTT or ASS.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cues": {
                        "type": "array",
                        "items": {"type": "object"},
                        "description": "Caption cues, as returned by caption_import"
                    },
                    "format": {"type": "string", "enum": ["srt", "vtt", "ass"], "description": "Output format (default srt)"},
                    "fps_num": {"type": "integer"},
                    "fps_den": {"type": "integer"}
                },
                "required": ["cues"]
            }
        }
    ])
}

fn call_tool(params: &Value) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(|n| n.as_str())
        .ok_or((-32602, "missing tool name".to_string()))?;
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    match name {
        "project_info" => project_info(&args),
        "caption_import" => caption_import(&args),
        "caption_export" => caption_export(&args),
        other => Err((-32602, format!("unknown tool: {other}"))),
    }
}

fn text_result(text: String) -> Result<Value, (i64, String)> {
    Ok(json!({"content": [{"type": "text", "text": text}], "isError": false}))
}

fn tool_error(message: impl Into<String>) -> Result<Value, (i64, String)> {
    let message = message.into();
    Ok(json!({"content": [{"type": "text", "text": message}], "isError": true}))
}

fn fps_arg(args: &Value) -> Fps {
    let num = args.get("fps_num").and_then(|v| v.as_i64()).unwrap_or(30);
    let den = args.get("fps_den").and_then(|v| v.as_i64()).unwrap_or(1);
    Fps::new(num.max(1), den.max(1))
}

fn project_info(args: &Value) -> Result<Value, (i64, String)> {
    let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
        return tool_error("missing 'path'");
    };
    match Project::load(Path::new(path)) {
        Ok(project) => {
            let tracks: Vec<Value> = project
                .timeline
                .tracks
                .iter()
                .map(|t| {
                    json!({
                        "id": t.id.0,
                        "kind": format!("{:?}", t.kind),
                        "clips": t.clips.len(),
                        "locked": t.locked,
                    })
                })
                .collect();
            text_result(
                json!({
                    "name": project.name,
                    "schema_version": project.schema_version,
                    "fps": format!("{}", project.timeline.fps),
                    "duration": format!("{}", project.timeline.duration()),
                    "tracks": tracks,
                })
                .to_string(),
            )
        }
        Err(e) => tool_error(format!("cannot load project: {e}")),
    }
}

fn caption_import(args: &Value) -> Result<Value, (i64, String)> {
    let Some(text) = args.get("text").and_then(|v| v.as_str()) else {
        return tool_error("missing 'text'");
    };
    match import_srt_or_vtt(text, fps_arg(args)) {
        Ok(cues) => text_result(serde_json::to_string(&cues).unwrap_or_default()),
        Err(e) => tool_error(format!("cannot import captions: {e}")),
    }
}

fn caption_export(args: &Value) -> Result<Value, (i64, String)> {
    let Some(cues_value) = args.get("cues") else {
        return tool_error("missing 'cues'");
    };
    let cues: Vec<CaptionCue> = match serde_json::from_value(cues_value.clone()) {
        Ok(cues) => cues,
        Err(e) => return tool_error(format!("bad 'cues': {e}")),
    };
    let fps = fps_arg(args);
    let rendered = match args.get("format").and_then(|v| v.as_str()).unwrap_or("srt") {
        "srt" => export_srt(&cues, fps),
        "vtt" => export_vtt(&cues, fps),
        "ass" => export_ass(&cues, fps),
        other => return tool_error(format!("unknown format '{other}' (use srt, vtt or ass)")),
    };
    text_result(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(request: Value) -> Value {
        handle(&request).expect("must answer")
    }

    #[test]
    fn initialize_echoes_protocol_and_lists_tools() {
        let init = call(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-03-26"}}));
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "freecuts");

        let list = call(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["project_info", "caption_import", "caption_export"]);
    }

    #[test]
    fn caption_tools_roundtrip_srt() {
        let srt = "1\n00:00:00,500 --> 00:00:02,000\nHello world\n";
        let imported = call(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": "caption_import", "arguments": {"text": srt}}}));
        let cues_text = imported["result"]["content"][0]["text"].as_str().unwrap();
        let cues: Vec<CaptionCue> = serde_json::from_str(cues_text).unwrap();
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].text, "Hello world");
        assert_eq!(cues[0].start.0, 15); // 0.5s at 30 fps

        let exported = call(json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {"name": "caption_export", "arguments": {"cues": cues, "format": "vtt"}}}));
        let vtt = exported["result"]["content"][0]["text"].as_str().unwrap();
        assert!(vtt.starts_with("WEBVTT"));
        assert!(vtt.contains("Hello world"));
    }

    #[test]
    fn notifications_get_no_response_and_bad_methods_error() {
        assert!(
            handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none()
        );
        let err = call(json!({"jsonrpc": "2.0", "id": 5, "method": "no/such"}));
        assert_eq!(err["error"]["code"], -32601);
        let tool_err = call(json!({"jsonrpc": "2.0", "id": 6, "method": "tools/call",
            "params": {"name": "caption_import", "arguments": {}}}));
        assert_eq!(tool_err["result"]["isError"], true);
    }
}
