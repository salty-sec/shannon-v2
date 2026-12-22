//! The swarm's message board: who is on it and how each is doing, the messages between agents (and the person), and
//! files they hand each other. The agents use it as MCP tools (an HTTP endpoint on 127.0.0.1, one secret address per
//! agent); the app sees every change as an event, and the swarm runner (swarm.rs) delivers messages to the agents.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::post,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc;

const MAX_TEXT: usize = 60_000;
const MAX_FILE: usize = 400_000;
const ACTIVITY_KEPT: usize = 60;

pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// An agent as the board and the app see it.
#[derive(Clone, Debug, Serialize, Default)]
pub struct AgentInfo {
    pub name: String,
    pub role: String,
    pub machine: String,
    pub model: String,
    /// starting, idle, working, stalled, down, error, stopped
    pub status: String,
    pub detail: String,
    /// The prompt's size at the agent's last model call, and its context window (0 when unknown).
    pub context_used: u64,
    pub context_max: u64,
    /// When the agent last showed a sign of life (seconds since the epoch).
    pub last_heard: f64,
    /// A question it asked and is waiting on, with who it was put to.
    pub question: Option<Question>,
    /// Session id for the app (its transcript is shown like any session's).
    pub session: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Question {
    pub id: String,
    pub text: String,
    pub options: Vec<String>,
    pub to: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Message {
    pub id: u64,
    pub ts: f64,
    pub from: String,
    pub to: String,
    pub text: String,
    /// message, system (the board's own notes on agents' health), question, answer
    pub kind: String,
}

#[derive(Clone, Debug, Serialize)]
struct Activity {
    ts: f64,
    what: String,
    text: String,
}

struct FileEntry {
    by: String,
    ts: f64,
    content: String,
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    agents: BTreeMap<String, AgentInfo>,
    keys: HashMap<String, String>,
    messages: Vec<Message>,
    files: BTreeMap<String, FileEntry>,
    activity: HashMap<String, VecDeque<Activity>>,
}

/// Where the board's and the swarm's events go: the app's window (`swarm`, `betty-event`), or a test's output.
pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

pub struct Board {
    inner: Mutex<Inner>,
    emit: Emit,
    /// Every new message, for the swarm runner to deliver.
    deliver: mpsc::UnboundedSender<Message>,
}

impl Board {
    pub fn new(emit: Emit, deliver: mpsc::UnboundedSender<Message>) -> Arc<Board> {
        Arc::new(Board {
            inner: Mutex::new(Inner {
                next_id: 1,
                ..Default::default()
            }),
            emit,
            deliver,
        })
    }

    fn emit(&self, event: Value) {
        (self.emit)("swarm", event);
    }

    /// Put an agent on the board, with the secret its MCP address carries.
    pub fn add_agent(&self, info: AgentInfo, key: String) {
        let mut g = self.inner.lock().unwrap();
        g.keys.insert(key, info.name.clone());
        g.agents.insert(info.name.clone(), info.clone());
        drop(g);
        self.emit(json!({"type": "agent", "agent": info}));
    }

    /// Change an agent's entry, and tell the app.
    pub fn update(&self, name: &str, change: impl FnOnce(&mut AgentInfo)) -> Option<AgentInfo> {
        let mut g = self.inner.lock().unwrap();
        let a = g.agents.get_mut(name)?;
        change(a);
        let info = a.clone();
        drop(g);
        self.emit(json!({"type": "agent", "agent": info}));
        Some(info)
    }

    pub fn agent(&self, name: &str) -> Option<AgentInfo> {
        self.inner.lock().unwrap().agents.get(name).cloned()
    }

    /// Note what an agent is doing (its feed on the page, and what other agents see with board_watch).
    pub fn activity(&self, agent: &str, what: &str, text: &str) {
        let a = Activity {
            ts: now(),
            what: what.into(),
            text: text.chars().take(4000).collect(),
        };
        let mut g = self.inner.lock().unwrap();
        let feed = g.activity.entry(agent.to_string()).or_default();
        feed.push_back(a.clone());
        while feed.len() > ACTIVITY_KEPT {
            feed.pop_front();
        }
        drop(g);
        self.emit(
            json!({"type": "activity", "agent": agent, "what": a.what, "text": a.text, "ts": a.ts}),
        );
    }

    /// Post a message; it goes to the app, and to the swarm runner for delivery.
    pub fn post(&self, from: &str, to: &str, text: &str, kind: &str) -> Message {
        let mut g = self.inner.lock().unwrap();
        let m = Message {
            id: g.next_id,
            ts: now(),
            from: from.into(),
            to: to.into(),
            text: text.chars().take(MAX_TEXT).collect(),
            kind: kind.into(),
        };
        g.next_id += 1;
        g.messages.push(m.clone());
        drop(g);
        self.emit(json!({"type": "message", "message": m}));
        let _ = self.deliver.send(m.clone());
        m
    }

    /// Everything, for an app window that opens while the swarm runs.
    pub fn snapshot(&self) -> Value {
        let g = self.inner.lock().unwrap();
        json!({
            "agents": g.agents.values().collect::<Vec<_>>(),
            "messages": g.messages,
            "files": g.files.iter().map(|(n, f)| json!({"name": n, "by": f.by, "ts": f.ts, "size": f.content.len()})).collect::<Vec<_>>(),
            "activity": g.activity.iter().map(|(a, feed)| (a.clone(), feed.iter().collect::<Vec<_>>())).collect::<BTreeMap<_, _>>(),
        })
    }

    pub fn file(&self, name: &str) -> Option<String> {
        self.inner
            .lock()
            .unwrap()
            .files
            .get(name)
            .map(|f| f.content.clone())
    }

    fn agent_line(a: &AgentInfo, me: &str) -> String {
        let ctx = if a.context_max > 0 {
            format!(
                ", context {} of {} ({}%)",
                short(a.context_used),
                short(a.context_max),
                a.context_used * 100 / a.context_max
            )
        } else if a.context_used > 0 {
            format!(", context {}", short(a.context_used))
        } else {
            String::new()
        };
        let heard = now() - a.last_heard;
        let heard = if a.last_heard == 0.0 {
            String::new()
        } else if heard < 90.0 {
            format!(", last heard {heard:.0} s ago")
        } else {
            format!(", last heard {:.0} min ago", heard / 60.0)
        };
        let detail = if a.detail.is_empty() {
            String::new()
        } else {
            format!(" ({})", a.detail)
        };
        format!(
            "- {}{}: {} on {}, model {}; {}{detail}{ctx}{heard}",
            a.name,
            if a.name == me { " (you)" } else { "" },
            a.role,
            a.machine,
            a.model,
            a.status
        )
    }

    /// One MCP tool call from `agent`: (text, is_error).
    fn call(&self, agent: &str, name: &str, args: &Value) -> (String, bool) {
        let s = |k: &str| {
            args.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        match name {
            "board_post" => {
                let (to, text) = (s("to").trim().to_string(), s("text"));
                let known: Vec<String> = {
                    let g = self.inner.lock().unwrap();
                    g.agents
                        .keys()
                        .cloned()
                        .chain(["all".into(), "person".into()])
                        .collect()
                };
                if !known.contains(&to) {
                    return (
                        format!(
                            "No one called {to:?} on the board. Send to one of: {}.",
                            known.join(", ")
                        ),
                        true,
                    );
                }
                if to == agent {
                    return (
                        "That is you; send it to another agent, \"all\" or \"person\".".into(),
                        true,
                    );
                }
                if text.trim().is_empty() {
                    return ("The message is empty.".into(), true);
                }
                let m = self.post(agent, &to, &text, "message");
                (format!("Posted message {} to {to}.", m.id), false)
            }
            "board_read" => {
                let since = args.get("since").and_then(Value::as_u64).unwrap_or(0);
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(30) as usize;
                let g = self.inner.lock().unwrap();
                let mine: Vec<&Message> = g
                    .messages
                    .iter()
                    .filter(|m| m.id > since && (m.to == agent || m.to == "all" || m.from == agent))
                    .collect();
                let start = mine.len().saturating_sub(limit);
                if mine.is_empty() {
                    return ("No messages.".into(), false);
                }
                let text = mine[start..]
                    .iter()
                    .map(|m| {
                        format!(
                            "[{}] {} -> {}{}:\n{}",
                            m.id,
                            m.from,
                            m.to,
                            if m.kind == "system" { " (board)" } else { "" },
                            m.text
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
                (text, false)
            }
            "board_agents" => {
                let g = self.inner.lock().unwrap();
                let lines: Vec<String> = g
                    .agents
                    .values()
                    .map(|a| Board::agent_line(a, agent))
                    .collect();
                (
                    format!(
                        "{}\n\nStatus: idle (waiting for a message), working, stalled (no sign of work for a while), \
                         down (its process ended) or error (its model server isn't answering). Don't wait on an \
                         agent that is down, stalled or in error: do its part another way, or tell the person.",
                        lines.join("\n")
                    ),
                    false,
                )
            }
            "board_watch" => {
                let who = s("agent");
                let g = self.inner.lock().unwrap();
                let Some(a) = g.agents.get(&who) else {
                    return (format!("No agent called {who:?}."), true);
                };
                let mut out = vec![
                    Board::agent_line(a, agent),
                    String::new(),
                    "What it has been doing, oldest first:".into(),
                ];
                if let Some(feed) = g.activity.get(&who) {
                    let n = args.get("limit").and_then(Value::as_u64).unwrap_or(15) as usize;
                    for act in feed.iter().skip(feed.len().saturating_sub(n)) {
                        let ago = now() - act.ts;
                        out.push(format!(
                            "- {ago:.0} s ago, {}: {}",
                            act.what,
                            act.text.chars().take(300).collect::<String>()
                        ));
                    }
                } else {
                    out.push("- nothing yet".into());
                }
                (out.join("\n"), false)
            }
            "board_put_file" => {
                let (fname, content) = (s("name").trim().to_string(), s("content"));
                if fname.is_empty()
                    || fname.len() > 200
                    || fname.starts_with('/')
                    || fname.split('/').any(|p| p == "..")
                {
                    return (
                        "Give a plain relative file name, such as \"parser.py\".".into(),
                        true,
                    );
                }
                if content.len() > MAX_FILE {
                    return (
                        format!(
                            "The file is too big for the board ({} characters; at most {MAX_FILE}).",
                            content.len()
                        ),
                        true,
                    );
                }
                let size = content.len();
                let ts = now();
                self.inner.lock().unwrap().files.insert(
                    fname.clone(),
                    FileEntry {
                        by: agent.into(),
                        ts,
                        content,
                    },
                );
                self.emit(json!({"type": "file", "file": {"name": fname, "by": agent, "ts": ts, "size": size}}));
                (
                    format!("Put {fname} on the board ({size} characters)."),
                    false,
                )
            }
            "board_get_file" => match self.file(&s("name")) {
                Some(c) => (c, false),
                None => {
                    let names: Vec<String> =
                        self.inner.lock().unwrap().files.keys().cloned().collect();
                    (
                        format!(
                            "No file called {:?}. Files: {}.",
                            s("name"),
                            if names.is_empty() {
                                "none".into()
                            } else {
                                names.join(", ")
                            }
                        ),
                        true,
                    )
                }
            },
            "board_files" => {
                let g = self.inner.lock().unwrap();
                if g.files.is_empty() {
                    return ("No files yet.".into(), false);
                }
                (
                    g.files
                        .iter()
                        .map(|(n, f)| {
                            format!("- {n} ({} characters, from {})", f.content.len(), f.by)
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                    false,
                )
            }
            _ => (format!("No tool called {name}."), true),
        }
    }
}

fn short(n: u64) -> String {
    if n >= 1000 {
        format!("{:.1}K", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

fn tools() -> Value {
    let ro = json!({"readOnlyHint": true});
    json!([
        {"name": "board_post", "description": "Post a message on the board. `to` is an agent's name (see board_agents), \"all\" for every agent, or \"person\" for the person watching. Keep it short and concrete; put long content in a file (board_put_file) and name the file.",
         "inputSchema": {"type": "object", "properties": {"to": {"type": "string", "description": "An agent's name, \"all\", or \"person\"."}, "text": {"type": "string", "description": "The message."}}, "required": ["to", "text"]}},
        {"name": "board_read", "description": "Read the board's recent messages: those sent to you or to everyone, and those you sent, oldest first. `since` (a message id) returns only newer ones.",
         "inputSchema": {"type": "object", "properties": {"since": {"type": "integer"}, "limit": {"type": "integer", "description": "At most this many (default 30)."}}}, "annotations": ro},
        {"name": "board_agents", "description": "List the agents on the board and how each is doing: role, machine, model, status (idle, working, stalled, down or error), how full its context is, and when it was last heard from.",
         "inputSchema": {"type": "object", "properties": {}}, "annotations": ro},
        {"name": "board_watch", "description": "See what one agent has been doing lately: its status, how full its context is, and its recent tool calls, replies and errors. Use it to check on an agent before waiting for it.",
         "inputSchema": {"type": "object", "properties": {"agent": {"type": "string"}, "limit": {"type": "integer", "description": "How many recent entries (default 15)."}}, "required": ["agent"]}, "annotations": ro},
        {"name": "board_put_file", "description": "Put a text file on the board for the other agents (it replaces a file of the same name). Use it to hand over code or results, then tell whoever needs it with board_post.",
         "inputSchema": {"type": "object", "properties": {"name": {"type": "string", "description": "A file name, such as \"parser.py\"."}, "content": {"type": "string", "description": "The whole file."}}, "required": ["name", "content"]}},
        {"name": "board_get_file", "description": "Read a file from the board.",
         "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}, "annotations": ro},
        {"name": "board_files", "description": "List the files on the board, with who put each one there.",
         "inputSchema": {"type": "object", "properties": {}}, "annotations": ro},
    ])
}

/// Answer one JSON-RPC message from an agent's MCP client; None for a notification.
fn answer(board: &Board, agent: &str, msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let ok = |result: Value| Some(json!({"jsonrpc": "2.0", "id": id, "result": result}));
    match method {
        "initialize" => {
            let version = msg
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            ok(
                json!({"protocolVersion": version, "capabilities": {"tools": {"listChanged": false}},
                      "serverInfo": {"name": "board", "version": env!("CARGO_PKG_VERSION")}}),
            )
        }
        "ping" => ok(json!({})),
        "tools/list" => ok(json!({"tools": tools()})),
        "tools/call" => {
            let name = msg
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let empty = json!({});
            let args = msg.pointer("/params/arguments").unwrap_or(&empty);
            let (text, is_error) = board.call(agent, name, args);
            board.activity(
                agent,
                "board",
                &format!("{name}: {}", text.chars().take(200).collect::<String>()),
            );
            ok(json!({"content": [{"type": "text", "text": text}], "isError": is_error}))
        }
        _ => Some(
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method {method}")}}),
        ),
    }
}

async fn mcp(
    State(board): State<Arc<Board>>,
    Path(key): Path<String>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let agent = board.inner.lock().unwrap().keys.get(&key).cloned();
    let Some(agent) = agent else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown address"})),
        )
            .into_response();
    };
    board.update(&agent, |a| a.last_heard = now());
    if let Some(batch) = body.as_array() {
        let out: Vec<Value> = batch
            .iter()
            .filter_map(|m| answer(&board, &agent, m))
            .collect();
        return if out.is_empty() {
            StatusCode::ACCEPTED.into_response()
        } else {
            Json(Value::Array(out)).into_response()
        };
    }
    match answer(&board, &agent, &body) {
        Some(v) => Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

/// Serve the board's MCP endpoint on 127.0.0.1 at a free port; returns the port.
pub async fn serve(board: Arc<Board>) -> Result<(u16, tokio::sync::oneshot::Sender<()>), String> {
    let app = Router::new()
        .route("/mcp/{key}", post(mcp))
        .with_state(board);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    tauri::async_runtime::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await;
    });
    Ok((port, stop))
}
