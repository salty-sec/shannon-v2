//! The little of MCP (JSON-RPC over HTTP) that Shannon's own tool servers need: the message board (board.rs) and the
//! tool that hands files to the person (outbox.rs).

use serde_json::{Value, json};

/// One message from an MCP client, sorted into what the server has to do about it.
pub enum Asked {
    /// A notification: nothing to answer.
    Nothing,
    /// Answer with this.
    Reply(Value),
    /// Run a tool, then answer with `result(id, ...)`.
    Call {
        id: Value,
        name: String,
        args: Value,
    },
}

pub fn read(msg: &Value, server: &str, tools: impl FnOnce() -> Value) -> Asked {
    let Some(id) = msg.get("id").cloned() else {
        return Asked::Nothing;
    };
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let ok = |result: Value| Asked::Reply(json!({"jsonrpc": "2.0", "id": id, "result": result}));
    match method {
        "initialize" => {
            let version = msg
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            ok(
                json!({"protocolVersion": version, "capabilities": {"tools": {"listChanged": false}},
                      "serverInfo": {"name": server, "version": env!("CARGO_PKG_VERSION")}}),
            )
        }
        "ping" => ok(json!({})),
        "tools/list" => ok(json!({"tools": tools()})),
        "tools/call" => Asked::Call {
            id,
            name: msg
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            args: msg
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or_else(|| json!({})),
        },
        _ => Asked::Reply(
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method {method}")}}),
        ),
    }
}

/// A tool's answer: its text, and whether it is an error.
pub fn result(id: Value, text: &str, is_error: bool) -> Value {
    json!({"jsonrpc": "2.0", "id": id,
           "result": {"content": [{"type": "text", "text": text}], "isError": is_error}})
}
