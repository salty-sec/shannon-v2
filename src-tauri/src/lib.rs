//! Shannon's back end: the commands the interface calls. It runs Betty for each conversation (agent.rs), and a swarm
//! of agents with their message board (swarm.rs, board.rs). Everything Betty says reaches the interface as a
//! `betty-event` (with the session it belongs to); the board's changes arrive as `swarm` events.

pub mod agent;
pub mod board;
pub mod swarm;

use agent::{Agent, Launch, Output};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::{Mutex, mpsc};

#[derive(Default)]
struct AppState {
    sessions: Mutex<HashMap<String, Agent>>,
    swarm: Mutex<Option<Arc<swarm::Swarm>>>,
}

/// Betty's model profiles on this computer, or on another over SSH.
#[tauri::command]
async fn profiles(host: Option<String>) -> Result<Value, String> {
    agent::profiles(host.as_deref().filter(|h| !h.trim().is_empty())).await
}

/// Start a conversation: Betty in `cwd` with `profile`. Returns the session's id.
#[tauri::command]
async fn start_session(
    app: AppHandle,
    state: State<'_, AppState>,
    cwd: String,
    profile: String,
    mode: Option<String>,
    host: Option<String>,
    resume: Option<String>,
) -> Result<String, String> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let mut args = Vec::new();
    if let Some(m) = mode.filter(|m| !m.is_empty()) {
        args.extend(["--mode".to_string(), m]);
    }
    if let Some(r) = resume.filter(|r| !r.is_empty()) {
        args.extend(["--resume".to_string(), r]);
    }
    let launch = Launch {
        host: host.filter(|h| !h.trim().is_empty()),
        cwd,
        profile,
        args,
        forward_port: None,
    };
    let (tx, mut rx) = mpsc::unbounded_channel::<Output>();
    let agent = Agent::start(&launch, tx)?;
    state.sessions.lock().await.insert(id.clone(), agent);
    let session = id.clone();
    tauri::async_runtime::spawn(async move {
        let mut notes: Vec<String> = Vec::new();
        while let Some(out) = rx.recv().await {
            let event = match out {
                Output::Event(e) => e,
                Output::Note(line) => {
                    notes.push(line);
                    if notes.len() > 20 {
                        notes.remove(0);
                    }
                    continue;
                }
                Output::Exited(code) => json!({"type": "exited", "code": code, "notes": notes}),
            };
            let _ = app.emit("betty-event", json!({"session": session, "event": event}));
        }
    });
    Ok(id)
}

/// Send a session one message: a request, an approval, an answer, a plan go-ahead, a command or a cancel.
#[tauri::command]
async fn send(state: State<'_, AppState>, session: String, message: Value) -> Result<(), String> {
    if let Some(name) = session.strip_prefix("swarm:") {
        let swarm = state
            .swarm
            .lock()
            .await
            .clone()
            .ok_or("No swarm is running.")?;
        return swarm.send_to(name, &message);
    }
    let g = state.sessions.lock().await;
    g.get(&session)
        .ok_or("That conversation has ended.")?
        .send(&message)
}

/// End a conversation.
#[tauri::command]
async fn stop_session(state: State<'_, AppState>, session: String) -> Result<(), String> {
    if let Some(agent) = state.sessions.lock().await.remove(&session) {
        agent.stop().await;
    }
    Ok(())
}

#[tauri::command]
async fn swarm_start(
    app: AppHandle,
    state: State<'_, AppState>,
    config: swarm::SwarmConfig,
) -> Result<Value, String> {
    let mut g = state.swarm.lock().await;
    if let Some(old) = g.take() {
        old.stop().await;
    }
    let emit: board::Emit = Arc::new(move |name: &str, payload: Value| {
        let _ = app.emit(name, payload);
    });
    let s = swarm::Swarm::start(emit, config).await?;
    let snap = s.board.snapshot();
    *g = Some(s);
    Ok(snap)
}

#[tauri::command]
async fn swarm_stop(state: State<'_, AppState>) -> Result<(), String> {
    if let Some(s) = state.swarm.lock().await.take() {
        s.stop().await;
    }
    Ok(())
}

#[tauri::command]
async fn swarm_state(state: State<'_, AppState>) -> Result<Value, String> {
    Ok(state
        .swarm
        .lock()
        .await
        .as_ref()
        .map(|s| s.board.snapshot())
        .unwrap_or(Value::Null))
}

#[tauri::command]
async fn swarm_post(state: State<'_, AppState>, to: String, text: String) -> Result<(), String> {
    let s = state
        .swarm
        .lock()
        .await
        .clone()
        .ok_or("No swarm is running.")?;
    s.post(&to, &text);
    Ok(())
}

#[tauri::command]
async fn swarm_file(state: State<'_, AppState>, name: String) -> Result<String, String> {
    let s = state
        .swarm
        .lock()
        .await
        .clone()
        .ok_or("No swarm is running.")?;
    s.board
        .file(&name)
        .ok_or_else(|| format!("No file called {name}."))
}

fn config_file() -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .unwrap_or_default()
        .join("shannon-v2")
}

/// Shannon's own settings and the last swarm set up, kept as JSON in ~/.config/shannon-v2 (the first Shannon's
/// settings are in ~/.config/shannon, and stay its own).
#[tauri::command]
fn load_config(name: String) -> Value {
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Value::Null;
    }
    std::fs::read_to_string(config_file().join(format!("{name}.json")))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

#[tauri::command]
fn save_config(name: String, value: Value) -> Result<(), String> {
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("bad name".into());
    }
    let dir = config_file();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{name}.json")), text).map_err(|e| e.to_string())
}

/// Whether the interface should test itself (SHANNON_SELFTEST=1): it drives a conversation and a swarm through its
/// own screens, reports each step through `report`, and quits.
#[tauri::command]
fn selftest() -> bool {
    std::env::var("SHANNON_SELFTEST").is_ok_and(|v| v == "1")
}

#[tauri::command]
fn report(line: String) {
    println!("[selftest] {line}");
}

#[tauri::command]
fn quit(app: AppHandle, code: i32) {
    app.exit(code);
}

#[tauri::command]
fn home() -> String {
    dirs::home_dir()
        .map(|h| h.display().to_string())
        .unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            profiles,
            start_session,
            send,
            stop_session,
            swarm_start,
            swarm_stop,
            swarm_state,
            swarm_post,
            swarm_file,
            load_config,
            save_config,
            selftest,
            report,
            quit,
            home
        ])
        .run(tauri::generate_context!())
        .expect("error while running Shannon");
}
