//! The window's commands. Everything Betty says reaches the interface as a `betty-event` (with the session it belongs
//! to); the board's changes arrive as `swarm` events, and what a phone starts or ends as `session` events.

use crate::{
    agent,
    board::Emit,
    hub::{Hub, Start},
    link::{self, Link},
    store, swarm,
};
use serde_json::Value;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

type H<'a> = State<'a, Arc<Hub>>;
type L<'a> = State<'a, Arc<Link>>;

/// Betty's model profiles on this computer, or on another over SSH.
#[tauri::command]
async fn profiles(host: Option<String>) -> Result<Value, String> {
    agent::profiles(host.as_deref().filter(|h| !h.trim().is_empty())).await
}

/// Start a conversation: Betty in `cwd` with `profile`. Returns the session's id.
#[tauri::command]
async fn start_session(
    hub: H<'_>,
    cwd: String,
    profile: String,
    mode: Option<String>,
    host: Option<String>,
    resume: Option<String>,
) -> Result<String, String> {
    hub.start(Start {
        cwd,
        profile,
        mode,
        host,
        resume,
    })
    .await
}

/// Send a session one message: a request, an approval, an answer, a plan go-ahead, a command or a cancel.
#[tauri::command]
async fn send(hub: H<'_>, session: String, message: Value) -> Result<(), String> {
    hub.send(&session, message).await
}

/// End a conversation.
#[tauri::command]
async fn stop_session(hub: H<'_>, session: String) -> Result<(), String> {
    hub.stop(&session).await;
    Ok(())
}

#[tauri::command]
async fn swarm_start(hub: H<'_>, config: swarm::SwarmConfig) -> Result<Value, String> {
    hub.swarm_start(config).await
}

#[tauri::command]
async fn swarm_stop(hub: H<'_>) -> Result<(), String> {
    hub.swarm_stop().await;
    Ok(())
}

#[tauri::command]
async fn swarm_state(hub: H<'_>) -> Result<Value, String> {
    Ok(hub
        .swarm()
        .await
        .map(|s| s.board.snapshot())
        .unwrap_or(Value::Null))
}

#[tauri::command]
async fn swarm_post(hub: H<'_>, to: String, text: String) -> Result<(), String> {
    hub.swarm()
        .await
        .ok_or("No swarm is running.")?
        .post(&to, &text);
    Ok(())
}

#[tauri::command]
async fn swarm_file(hub: H<'_>, name: String) -> Result<String, String> {
    hub.swarm_file(&name).await
}

#[tauri::command]
fn load_config(name: String) -> Value {
    store::load(&name)
}

#[tauri::command]
fn save_config(name: String, value: Value) -> Result<(), String> {
    if name == "phone-link" {
        return Err("the phone link keeps its own settings".into());
    }
    store::save(&name, &value)
}

/// The phone link as the window shows it: on or off, the addresses to type, the phones.
#[tauri::command]
fn link_state(link: L<'_>) -> Value {
    link.state()
}

#[tauri::command]
async fn link_enable(link: L<'_>, on: bool) -> Result<Value, String> {
    link.enable(on).await?;
    Ok(link.state())
}

#[tauri::command]
fn link_code() -> Result<String, String> {
    link::new_code()
}

#[tauri::command]
fn link_forget(link: L<'_>, id: String) -> Result<Value, String> {
    link.forget(&id)?;
    Ok(link.state())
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

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let window = app.handle().clone();
            let emit: Emit = Arc::new(move |name: &str, payload: Value| {
                let _ = window.emit(name, payload);
            });
            let hub = Hub::new(emit);
            let config = link::Config::load();
            let on = config.enabled;
            let link = Link::new(hub.clone(), config);
            app.manage(hub);
            app.manage(link.clone());
            if on {
                tauri::async_runtime::spawn(async move {
                    // What went wrong, if anything, shows in the phone window (link_state).
                    let _ = link.start().await;
                });
            }
            Ok(())
        })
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
            link_state,
            link_enable,
            link_code,
            link_forget,
            selftest,
            report,
            quit,
            home
        ])
        .run(tauri::generate_context!())
        .expect("error while running Shannon");
}
