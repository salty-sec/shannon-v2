//! Shannon's back end: the commands the interface calls. It runs Betty for each conversation (agent.rs), and a swarm
//! of agents with their message board (swarm.rs, board.rs). Everything Betty says reaches the interface as a
//! `betty-event` (with the session it belongs to); the board's changes arrive as `swarm` events.

pub mod agent;
pub mod board;
pub mod files;
pub mod glass;
pub mod history;
pub mod machines;
pub mod preview;
pub mod ssh;
pub mod swarm;
pub mod voice;

use agent::{Agent, Launch, Output};
use preview::Place;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tokio::sync::{Mutex, mpsc};

/// A conversation: its Betty, and where it works (the computer, None for this one, and the folder).
struct Session {
    agent: Agent,
    host: Option<String>,
    cwd: String,
}

#[derive(Default)]
struct AppState {
    sessions: Mutex<HashMap<String, Session>>,
    swarm: Mutex<Option<Arc<swarm::Swarm>>>,
    preview: preview::Preview,
    voice: voice::Voice,
}

/// An SSH destination as the interface sends it: empty for this computer.
fn on(host: &Option<String>) -> Option<&str> {
    host.as_deref().map(str::trim).filter(|h| !h.is_empty())
}

/// Betty's model profiles on this computer, or on another over SSH.
#[tauri::command]
async fn profiles(host: Option<String>) -> Result<Value, String> {
    agent::profiles(on(&host), false).await
}

/// A computer's profiles, with whether each one's model server is answering.
#[tauri::command]
async fn machine_status(host: Option<String>, ask: bool) -> Result<Value, String> {
    machines::status(on(&host), ask).await
}

/// Start, stop or ask about a profile's model server.
#[tauri::command]
async fn model_server(
    host: Option<String>,
    profile: String,
    action: String,
) -> Result<String, String> {
    machines::server(on(&host), &profile, &action).await
}

/// Say how a profile's model server is started (and stopped, when that takes a command of its own).
#[tauri::command]
async fn model_server_setup(
    host: Option<String>,
    profile: String,
    start: String,
    stop: String,
) -> Result<String, String> {
    machines::set_server(on(&host), &profile, &start, &stop).await
}

/// The conversations Betty has saved on a computer, newest first.
#[tauri::command]
async fn saved_sessions(host: Option<String>) -> Result<Value, String> {
    history::list(on(&host)).await
}

/// One saved conversation's log.
#[tauri::command]
async fn saved_session(host: Option<String>, id: String) -> Result<Value, String> {
    history::load(on(&host), &id).await
}

/// Whether a folder is there, on this computer or another; with `make`, make it first.
#[tauri::command]
async fn folder(host: Option<String>, path: String, make: bool) -> Result<bool, String> {
    let Some(h) = on(&host) else {
        let dir = agent::local_dir(&path);
        if make {
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
        }
        return Ok(dir.is_dir());
    };
    let dir = agent::remote_dir(&path);
    let make = if make {
        format!("mkdir -p -- {dir} && ")
    } else {
        String::new()
    };
    let script = format!("{make}if [ -d {dir} ]; then echo yes; else echo no; fi");
    let said = agent::run_quiet(Some(h), &script).await?;
    Ok(String::from_utf8_lossy(&said).trim().ends_with("yes"))
}

/// Start a conversation: Betty in `cwd` with `profile`. Returns the session's id. `person` is what the person wants to
/// be called.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn start_session(
    app: AppHandle,
    state: State<'_, AppState>,
    cwd: String,
    profile: String,
    mode: Option<String>,
    host: Option<String>,
    resume: Option<String>,
    person: Option<String>,
) -> Result<String, String> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let mut args = Vec::new();
    if let Some(m) = mode.filter(|m| !m.is_empty()) {
        args.extend(["--mode".to_string(), m]);
    }
    if let Some(r) = resume.filter(|r| !r.is_empty()) {
        args.extend(["--resume".to_string(), r]);
    }
    if let Some(p) = person
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
    {
        args.extend([
            "--append-prompt".to_string(),
            format!("The person you're working with is called {p}."),
        ]);
    }
    let launch = Launch {
        host: on(&host).map(String::from),
        cwd,
        profile,
        args,
        before: String::new(),
        quiet: false,
    };
    let (tx, mut rx) = mpsc::unbounded_channel::<Output>();
    let agent = Agent::start(&launch, tx).await?;
    state.sessions.lock().await.insert(
        id.clone(),
        Session {
            agent,
            host: launch.host,
            cwd: launch.cwd,
        },
    );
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
        .agent
        .send(&message)
}

/// End a conversation.
#[tauri::command]
async fn stop_session(state: State<'_, AppState>, session: String) -> Result<(), String> {
    if let Some(s) = state.sessions.lock().await.remove(&session) {
        s.agent.stop().await;
    }
    state.preview.forget(&session).await;
    Ok(())
}

/// The address the side panel's preview loads a session's files under: a conversation's folder, a swarm agent's
/// (`swarm:NAME`), or the swarm's board (`board`).
#[tauri::command]
async fn preview_address(state: State<'_, AppState>, session: String) -> Result<String, String> {
    let folder = |host: Option<String>, cwd: String| match host {
        Some(h) => Place::There(h, cwd),
        None => Place::Here(agent::local_dir(&cwd)),
    };
    let place = if session == "board" || session.starts_with("swarm:") {
        let swarm = state
            .swarm
            .lock()
            .await
            .clone()
            .ok_or("No swarm is running.")?;
        match session.strip_prefix("swarm:") {
            Some(name) => {
                let (host, cwd) = swarm.place(name).ok_or("That agent hasn't started.")?;
                folder(host, cwd)
            }
            None => {
                let board = swarm.board.clone();
                Place::Board(Arc::new(move |name: &str| board.file(name)))
            }
        }
    } else {
        let g = state.sessions.lock().await;
        let s = g.get(&session).ok_or("That conversation has ended.")?;
        folder(s.host.clone(), s.cwd.clone())
    };
    state.preview.address(&session, place).await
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
    s.post(&to, &text).map(|_| ())
}

/// Bring back an agent that is down, or whose model server is (by its id).
#[tauri::command]
async fn swarm_retry(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let swarm = state
        .swarm
        .lock()
        .await
        .clone()
        .ok_or("No swarm is running.")?;
    swarm.retry(&id)
}

/// Call an agent of the running swarm (by its id), or the person ("person"), something else from now on.
#[tauri::command]
async fn swarm_rename(
    state: State<'_, AppState>,
    id: String,
    called: String,
) -> Result<(), String> {
    let s = state
        .swarm
        .lock()
        .await
        .clone()
        .ok_or("No swarm is running.")?;
    s.rename(&id, &called)
}

#[tauri::command]
async fn swarm_file(state: State<'_, AppState>, name: String) -> Result<String, String> {
    let s = state
        .swarm
        .lock()
        .await
        .clone()
        .ok_or("No swarm is running.")?;
    let content = s
        .board
        .file(&name)
        .ok_or_else(|| format!("No file called {name}."))?;
    let text = board::as_text(&content).ok_or("This isn't a text file.")?;
    // More than anyone reads in a window, and enough to make it slow.
    Ok(board::beginning(text, FILE_SHOWN).to_string())
}

/// The most of a board file's text the window shows (`FILE_SHOWN` in Swarm.tsx says so to the person).
const FILE_SHOWN: usize = 1_000_000;

/// Save a board file where the person chooses. Returns where that is, or nothing when they choose nowhere. The window
/// only names the file: the choosing happens here, so a page can't have anything written behind the person's back.
#[tauri::command]
async fn swarm_file_save(
    window: WebviewWindow,
    state: State<'_, AppState>,
    name: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let s = state
        .swarm
        .lock()
        .await
        .clone()
        .ok_or("No swarm is running.")?;
    let content = s
        .board
        .file(&name)
        .ok_or_else(|| format!("No file called {name}."))?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_file_name(name.rsplit('/').next().unwrap_or(&name))
        .save_file(move |to| {
            let _ = tx.send(to);
        });
    let Some(to) = rx.await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let to = to.into_path().map_err(|e| e.to_string())?;
    tokio::fs::write(&to, &content)
        .await
        .map_err(|e| format!("Couldn't save it: {e}."))?;
    Ok(Some(to.display().to_string()))
}

/// Start recording what the person says. The speech server, if it isn't running, is started meanwhile.
#[tauri::command]
async fn voice_listen(
    app: AppHandle,
    state: State<'_, AppState>,
    config: voice::VoiceConfig,
) -> Result<(), String> {
    state.voice.listen(voice::telling(app.clone())).await?;
    tauri::async_runtime::spawn(async move {
        // What goes wrong is said when the recording is finished, which asks again.
        let quiet: voice::Tell = Arc::new(|_| {});
        let _ = app.state::<AppState>().voice.ready(&config, quiet).await;
    });
    Ok(())
}

/// Stop recording, and give back what was said.
#[tauri::command]
async fn voice_finish(
    app: AppHandle,
    state: State<'_, AppState>,
    config: voice::VoiceConfig,
) -> Result<String, String> {
    state.voice.finish(&config, voice::telling(app)).await
}

/// Stop recording and forget it.
#[tauri::command]
async fn voice_forget(state: State<'_, AppState>) -> Result<(), String> {
    state.voice.forget().await;
    Ok(())
}

/// Whether the speech server answers.
#[tauri::command]
async fn voice_check(config: voice::VoiceConfig) -> Result<bool, String> {
    voice::check(&config).await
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

/// Ask the desktop to blur what's behind the window, or to stop; says whether it does (glass.rs).
#[tauri::command]
async fn glass(window: WebviewWindow, on: bool, radius: i32) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let w = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = tx.send(glass::behind(&w, on, radius));
        })
        .map_err(|e| e.to_string())?;
    rx.await.map_err(|e| e.to_string())
}

/// Whether the desktop is set to dark, asked of its portal (Linux; the web view there doesn't always know). None where
/// it can't be asked, and the web view's own answer stands.
#[tauri::command]
async fn desktop_dark() -> Option<bool> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let out = tokio::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout=2",
            "--dest=org.freedesktop.portal.Desktop",
            "--object-path=/org/freedesktop/portal/desktop",
            "--method=org.freedesktop.portal.Settings.ReadOne",
            "org.freedesktop.appearance",
            "color-scheme",
        ])
        .output()
        .await
        .ok()?;
    // 1 is dark, 2 light, 0 no preference: "(<uint32 1>,)".
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let n = text.split("uint32 ").nth(1)?.chars().next()?;
    match n {
        '1' => Some(true),
        '0' | '2' => Some(false),
        _ => None,
    }
}

/// Tell the person something while they're looking elsewhere, through the desktop's own notifications.
#[tauri::command]
fn notify(title: String, body: String) {
    let _ = std::process::Command::new("notify-send")
        .args(["--app-name=Shannon", "--icon=shannon", "--"])
        .args([title, body])
        .spawn()
        .map(|mut c| std::thread::spawn(move || c.wait()));
}

/// Open a web page in the person's browser (a link in a reply, or the preview's page).
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web addresses are opened.".into());
    }
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(url)
        .spawn()
        .map(|mut c| {
            std::thread::spawn(move || c.wait());
        })
        .map_err(|e| e.to_string())
}

/// This program's version, the Betty it runs, and where their files are, for Settings.
#[tauri::command]
async fn about() -> Value {
    let betty = agent::local_betty();
    let version = agent::run(
        None,
        &format!("{} --version", agent::sh_quote(&betty)),
        None,
    )
    .await;
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "betty": betty,
        "betty_version": version.map(|v| v.trim().to_string()).ok(),
        "config": config_file().display().to_string(),
    })
}

/// A picture of the window's page as it is drawn, written to `path` (for the self-test and the readme's pictures;
/// only in development builds).
#[tauri::command]
async fn picture(window: WebviewWindow, path: String) -> Result<(), String> {
    #[cfg(all(debug_assertions, target_os = "linux"))]
    {
        use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};
        let (tx, rx) = tokio::sync::oneshot::channel();
        window
            .with_webview(move |view| {
                view.inner().snapshot(
                    SnapshotRegion::Visible,
                    SnapshotOptions::TRANSPARENT_BACKGROUND,
                    None::<&gtk::gio::Cancellable>,
                    move |result| {
                        let written = result.map_err(|e| e.to_string()).and_then(|surface| {
                            let mut f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
                            let image = cairo::ImageSurface::try_from(surface)
                                .map_err(|_| "not an image".to_string())?;
                            image.write_to_png(&mut f).map_err(|e| e.to_string())
                        });
                        let _ = tx.send(written);
                    },
                );
            })
            .map_err(|e| e.to_string())?;
        rx.await.map_err(|e| e.to_string())?
    }
    #[cfg(not(all(debug_assertions, target_os = "linux")))]
    {
        let _ = (window, path);
        Err("Only in development builds.".into())
    }
}

/// Whether the interface should test itself (SHANNON_SELFTEST=1): it drives a conversation and a swarm through its
/// own screens, reports each step through `report`, and quits.
#[tauri::command]
fn selftest() -> Option<String> {
    std::env::var("SHANNON_SELFTEST")
        .ok()
        .filter(|v| !v.is_empty())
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
            machine_status,
            model_server,
            model_server_setup,
            saved_sessions,
            saved_session,
            folder,
            start_session,
            send,
            stop_session,
            swarm_start,
            swarm_stop,
            swarm_state,
            swarm_post,
            swarm_rename,
            swarm_retry,
            voice_listen,
            voice_finish,
            voice_forget,
            voice_check,
            swarm_file,
            swarm_file_save,
            preview_address,
            glass,
            desktop_dark,
            notify,
            open_link,
            about,
            picture,
            load_config,
            save_config,
            selftest,
            report,
            quit,
            home
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Shannon")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                app.state::<AppState>().voice.close();
            }
        });
}
