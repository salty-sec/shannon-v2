//! The window's commands. Everything Betty says reaches the interface as a `betty-event` (with the session it belongs
//! to); the board's changes arrive as `swarm` events, and what a phone starts or ends as `session` events.

use crate::{
    agent,
    board::Emit,
    glass, history,
    hub::{Hub, Start},
    link::{self, Link},
    machines,
    preview::{self, Place},
    repo, store, swarm, tools, voice,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

type H<'a> = State<'a, Arc<Hub>>;
type L<'a> = State<'a, Arc<Link>>;
type V<'a> = State<'a, voice::Voice>;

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

/// The MCP servers in a computer's Betty settings.
#[tauri::command]
async fn tool_servers(host: Option<String>) -> Result<Value, String> {
    tools::list(on(&host)).await
}

/// Look for MCP servers in the registry.
#[tauri::command]
async fn tool_search(
    host: Option<String>,
    words: String,
    after: Option<String>,
) -> Result<Value, String> {
    tools::search(on(&host), &words, after.as_deref()).await
}

/// Add an MCP server from the registry to a computer's Betty settings.
#[tauri::command]
async fn tool_add(host: Option<String>, adding: tools::Adding) -> Result<Value, String> {
    tools::add(on(&host), &adding).await
}

/// Start an MCP server, or connect to it, to see which tools it has.
#[tauri::command]
async fn tool_try(host: Option<String>, name: String) -> Result<Value, String> {
    tools::try_out(on(&host), &name).await
}

/// Switch an MCP server on or off, or remove it.
#[tauri::command]
async fn tool_change(host: Option<String>, name: String, how: String) -> Result<(), String> {
    tools::change(on(&host), &name, &how).await
}

/// How the git repository a folder is in stands: its branch, and what changed.
#[tauri::command]
async fn repo_state(host: Option<String>, cwd: String, patch: bool) -> Result<Value, String> {
    repo::state(on(&host), &cwd, patch).await
}

/// Commit everything that changed in a folder's repository.
#[tauri::command]
async fn repo_commit(host: Option<String>, cwd: String, message: String) -> Result<Value, String> {
    repo::commit(on(&host), &cwd, &message).await
}

/// Bring a worktree's work into the person's own folder.
#[tauri::command]
async fn repo_bring(host: Option<String>, cwd: String, message: String) -> Result<Value, String> {
    repo::bring(on(&host), &cwd, &message).await
}

/// Delete a worktree and its branch.
#[tauri::command]
async fn repo_discard(host: Option<String>, cwd: String) -> Result<Value, String> {
    repo::discard(on(&host), &cwd).await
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
    hub: H<'_>,
    cwd: String,
    profile: String,
    mode: Option<String>,
    host: Option<String>,
    resume: Option<String>,
    person: Option<String>,
    worktree: Option<String>,
) -> Result<String, String> {
    hub.start(Start {
        cwd,
        profile,
        mode,
        host,
        resume,
        person,
        worktree,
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
async fn stop_session(
    hub: H<'_>,
    preview: State<'_, preview::Preview>,
    session: String,
) -> Result<(), String> {
    hub.stop(&session).await;
    preview.forget(&session).await;
    Ok(())
}

/// The address the side panel's preview loads a session's files under: a conversation's folder, a swarm agent's
/// (`swarm:NAME`), or the swarm's board (`board`).
#[tauri::command]
async fn preview_address(
    hub: H<'_>,
    preview: State<'_, preview::Preview>,
    session: String,
) -> Result<String, String> {
    let folder = |(host, cwd): (Option<String>, String)| match host {
        Some(h) => Place::There(h, cwd),
        None => Place::Here(agent::local_dir(&cwd)),
    };
    let place = if session == "board" || session.starts_with("swarm:") {
        let swarm = hub.swarm().await.ok_or("No swarm is running.")?;
        match session.strip_prefix("swarm:") {
            Some(name) => folder(swarm.place(name).ok_or("That agent hasn't started.")?),
            None => {
                let board = swarm.board.clone();
                Place::Board(Arc::new(move |name: &str| board.file(name)))
            }
        }
    } else {
        folder(hub.place(&session).ok_or("That conversation has ended.")?)
    };
    preview.address(&session, place).await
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
        .post(&to, &text)
        .map(|_| ())
}

/// Put a task on the team's shared list: for one agent (by its id), or with `to` empty for whoever is free.
#[tauri::command]
async fn swarm_task_add(
    hub: H<'_>,
    to: String,
    title: String,
    detail: String,
) -> Result<(), String> {
    hub.swarm()
        .await
        .ok_or("No swarm is running.")?
        .add_task(&to, &title, &detail)
}

/// Move a task on the shared list: `open` (for whoever is free) or `dropped`.
#[tauri::command]
async fn swarm_task_set(hub: H<'_>, id: u64, status: String) -> Result<(), String> {
    hub.swarm()
        .await
        .ok_or("No swarm is running.")?
        .set_task(id, &status)
}

/// Bring back an agent that is down, or whose model server is (by its id).
#[tauri::command]
async fn swarm_retry(hub: H<'_>, id: String) -> Result<(), String> {
    hub.swarm().await.ok_or("No swarm is running.")?.retry(&id)
}

/// Call an agent of the running swarm (by its id), or the person ("person"), something else from now on.
/// Which computers are being kept awake for agents at work, and which can't be.
#[tauri::command]
fn awake(hub: H<'_>) -> Value {
    json!(hub.awake())
}

#[tauri::command]
async fn swarm_rename(hub: H<'_>, id: String, called: String) -> Result<(), String> {
    hub.swarm()
        .await
        .ok_or("No swarm is running.")?
        .rename(&id, &called)
}

#[tauri::command]
async fn swarm_file(hub: H<'_>, name: String) -> Result<String, String> {
    hub.swarm_file(&name).await
}

/// Save a board file where the person chooses. Returns where that is, or nothing when they choose nowhere. The window
/// only names the file: the choosing happens here, so a page can't have anything written behind the person's back.
#[tauri::command]
async fn swarm_file_save(
    window: WebviewWindow,
    hub: H<'_>,
    name: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let content = hub.board_file(&name).await?;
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
    voice: V<'_>,
    config: voice::VoiceConfig,
) -> Result<(), String> {
    voice.listen(voice::telling(app.clone())).await?;
    tauri::async_runtime::spawn(async move {
        // What goes wrong is said when the recording is finished, which asks again.
        let quiet: voice::Tell = Arc::new(|_| {});
        let _ = app.state::<voice::Voice>().ready(&config, quiet).await;
    });
    Ok(())
}

/// Stop recording, and give back what was said.
#[tauri::command]
async fn voice_finish(
    app: AppHandle,
    voice: V<'_>,
    config: voice::VoiceConfig,
) -> Result<String, String> {
    voice.finish(&config, voice::telling(app)).await
}

/// Stop recording and forget it.
#[tauri::command]
async fn voice_forget(voice: V<'_>) -> Result<(), String> {
    voice.forget().await;
    Ok(())
}

/// Whether the speech server answers.
#[tauri::command]
async fn voice_check(config: voice::VoiceConfig) -> Result<bool, String> {
    voice::check(&config).await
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
        "config": store::dir().display().to_string(),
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

/// End every conversation and the swarm, and give their agents a few seconds to stop what they are doing.
async fn end_agents(hub: &Hub) {
    // A team that is still starting, say on a computer that doesn't answer, mustn't keep Shannon open.
    let _ = tokio::time::timeout(Duration::from_secs(2), hub.close()).await;
    agent::all_ended(Duration::from_secs(5)).await;
}

#[tauri::command]
async fn quit(app: AppHandle, hub: H<'_>, code: i32) -> Result<(), String> {
    // Out of sight at once: what is left to do needs no window.
    for w in app.webview_windows().values() {
        let _ = w.hide();
    }
    end_agents(&hub).await;
    app.exit(code);
    Ok(())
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
            hub.keep_computers_awake();
            let config = link::Config::load();
            let on = config.enabled;
            let link = Link::new(hub.clone(), config);
            app.manage(hub);
            app.manage(link.clone());
            app.manage(preview::Preview::default());
            app.manage(voice::Voice::default());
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
            machine_status,
            model_server,
            model_server_setup,
            tool_servers,
            tool_search,
            tool_add,
            tool_try,
            tool_change,
            repo_state,
            repo_commit,
            repo_bring,
            repo_discard,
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
            swarm_task_add,
            swarm_task_set,
            swarm_rename,
            swarm_retry,
            awake,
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
            link_state,
            link_enable,
            link_code,
            link_forget,
            selftest,
            report,
            quit,
            home
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Shannon")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                app.state::<voice::Voice>().close();
                // Closed some other way than by Shannon's own button, the agents are still there.
                let hub = app.state::<Arc<Hub>>().inner().clone();
                tauri::async_runtime::block_on(end_agents(&hub));
            }
        });
}
