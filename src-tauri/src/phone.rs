//! Shannon on a phone. It runs no agents: it holds a connection to Shannon at home (link.rs over there), hands what
//! arrives to the interface, and passes on what the person says. It also decides what is worth a notification,
//! because the interface sleeps while the app is off the screen.
//!
//! It is ordinary Rust with nothing of Android's in it (device.rs has that), so `shannon phone-preview` can run the
//! phone's interface in a window on a computer.

use crate::device;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::{
    io::AsyncWriteExt,
    sync::{Notify, mpsc, oneshot},
};
use tokio_tungstenite::tungstenite::{
    Error as WsError, Message, client::IntoClientRequest, http::StatusCode,
};

/// The port Shannon at home listens on unless it was changed (link.rs).
const PORT: u16 = 4717;

/// The computer this phone is paired with, and what the person chose, kept in the app's own folder.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Home {
    /// host:port
    address: String,
    secret: String,
    computer: String,
    /// Stay connected and notify while the app is off the screen.
    #[serde(default)]
    watch: bool,
    /// Put files in Downloads as they arrive.
    #[serde(default)]
    autosave: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Focus {
    session: Option<String>,
    background: bool,
}

type Pending = HashMap<u64, oneshot::Sender<Result<Value, String>>>;

pub struct Phone {
    app: AppHandle,
    home: Mutex<Option<Home>>,
    /// connected, connecting, offline or unpaired; and why, when offline.
    status: Mutex<(String, String)>,
    out: Mutex<Option<mpsc::UnboundedSender<Value>>>,
    pending: Mutex<Pending>,
    next: AtomicU64,
    focus: Mutex<Focus>,
    /// Try again now, rather than when the wait is over.
    retry: Notify,
    /// The connection turned out to be dead: end it, and connect again.
    dead: Notify,
    /// Goes up when the phone is paired anew or forgotten, which ends the connection there was.
    paired: tokio::sync::watch::Sender<u64>,
    watcher: Mutex<Watcher>,
}

/// `10.66.0.2`, `10.66.0.2:4717`, `http://rig.lan:4717/`: whatever the person typed, as host:port.
fn address(typed: &str) -> Result<String, String> {
    let t = typed.trim();
    let t = t
        .strip_prefix("http://")
        .or_else(|| t.strip_prefix("ws://"))
        .unwrap_or(t)
        .trim_end_matches('/');
    let bad = || format!("{typed:?} doesn't look like an address. Try something like 10.66.0.2.");
    if t.is_empty() || t.contains(|c: char| c.is_whitespace() || "/@?#".contains(c)) {
        return Err(bad());
    }
    match t.rsplit_once(':') {
        // An IPv6 address without a port has colons of its own.
        Some((host, _)) if host.contains(':') && !host.ends_with(']') => {
            Ok(format!("[{t}]:{PORT}"))
        }
        Some((host, port)) => {
            port.parse::<u16>().map_err(|_| bad())?;
            Ok(format!("{host}:{port}"))
        }
        None => Ok(format!("{t}:{PORT}")),
    }
}

fn client() -> Result<reqwest::Client, String> {
    // The address is on a private network: no proxy stands between.
    reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())
}

impl Phone {
    fn file(&self) -> Option<PathBuf> {
        self.app
            .path()
            .app_data_dir()
            .ok()
            .map(|d| d.join("home.json"))
    }

    fn keep(&self, home: Option<Home>) {
        *self.home.lock().unwrap() = home.clone();
        let Some(f) = self.file() else { return };
        match home {
            Some(h) => {
                if let Some(d) = f.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(&f, json!(h).to_string());
            }
            None => {
                let _ = std::fs::remove_file(f);
            }
        }
    }

    /// How things stand. `n` goes up, so that the interface can tell an older answer from a newer event: a command can
    /// say "connecting" just after the event that says "connected".
    fn state(&self) -> Value {
        // Taken before looking, so what is seen is never older than its number says.
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        let home = self.home.lock().unwrap().clone();
        let (status, why) = self.status.lock().unwrap().clone();
        json!({
            "n": n,
            "paired": home.is_some(),
            "status": status,
            "why": why,
            "address": home.as_ref().map(|h| h.address.clone()),
            "computer": home.as_ref().map(|h| h.computer.clone()),
            "watch": home.as_ref().is_some_and(|h| h.watch),
            "autosave": home.as_ref().is_some_and(|h| h.autosave),
        })
    }

    fn say(&self, status: &str, why: &str) {
        *self.status.lock().unwrap() = (status.into(), why.into());
        let _ = self.app.emit("phone-link", self.state());
        let home = self.home.lock().unwrap().clone();
        if let Some(h) = home
            && h.watch
        {
            device::watching(
                &self.app,
                &match status {
                    "connected" => format!("Connected to {}", h.computer),
                    _ => format!("Looking for {}", h.computer),
                },
            );
        }
    }

    async fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        let sent = self.out.lock().unwrap().as_ref().is_some_and(|o| {
            o.send(json!({"id": id, "method": method, "params": params}))
                .is_ok()
        });
        if !sent {
            self.pending.lock().unwrap().remove(&id);
            return Err("Not connected to your computer.".into());
        }
        match tokio::time::timeout(Duration::from_secs(100), rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err("The connection to your computer was lost.".into()),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err("Your computer didn't answer.".into())
            }
        }
    }

    fn arrived(self: &Arc<Self>, v: Value) {
        if let Some(id) = v.get("id").and_then(Value::as_u64) {
            if let Some(tx) = self.pending.lock().unwrap().remove(&id) {
                let _ = tx.send(match v.get("error") {
                    Some(e) => Err(e.as_str().unwrap_or("It didn't work.").to_string()),
                    None => Ok(v.get("ok").cloned().unwrap_or(Value::Null)),
                });
            }
            return;
        }
        let name = v.get("event").and_then(Value::as_str).unwrap_or("");
        let payload = v.get("payload").cloned().unwrap_or(Value::Null);
        if name == "file" {
            self.autosave(&payload);
        }
        let news = self.watcher.lock().unwrap().push(name, &payload);
        self.tell(news);
        let _ = self.app.emit("phone-push", v);
    }

    /// Notifications, when the person asked for them and isn't looking at the app.
    fn tell(&self, news: Vec<News>) {
        let watch = self.home.lock().unwrap().as_ref().is_some_and(|h| h.watch);
        if !watch || !self.focus.lock().unwrap().background {
            return;
        }
        for n in news {
            device::notify(&self.app, &n);
        }
    }

    fn autosave(self: &Arc<Self>, file: &Value) {
        if !self
            .home
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|h| h.autosave)
        {
            return;
        }
        let s = |k: &str| {
            file.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let (me, id, name) = (self.clone(), s("id"), s("name"));
        tauri::async_runtime::spawn(async move {
            let saved = me.download(&id, &name).await;
            let _ = me.app.emit(
                "phone-saved",
                json!({"id": id, "uri": saved.as_ref().ok(), "error": saved.as_ref().err()}),
            );
        });
    }

    /// Copy a file from home into the phone's Downloads; returns where it is, for opening and sharing.
    async fn download(&self, id: &str, name: &str) -> Result<String, String> {
        let home = self
            .home
            .lock()
            .unwrap()
            .clone()
            .ok_or("Not paired with a computer.")?;
        let place = place(id).ok_or("There is no such file.")?;
        let r = client()?
            .get(format!("http://{}/{place}", home.address))
            .bearer_auth(&home.secret)
            .send()
            .await
            .map_err(|_| "Couldn't reach your computer.".to_string())?;
        if r.status() != 200 {
            return Err("Your computer no longer has that file.".into());
        }
        let size = r.content_length();
        let part = self.scratch(id)?;
        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|e| e.to_string())?;
        let mut body = r.bytes_stream();
        let mut got = 0u64;
        let copied: Result<(), String> = async {
            while let Some(piece) = body.next().await {
                let piece = piece.map_err(|_| "The download was cut off.".to_string())?;
                got += piece.len() as u64;
                file.write_all(&piece).await.map_err(|e| e.to_string())?;
                let _ = self
                    .app
                    .emit("phone-download", json!({"id": id, "got": got, "of": size}));
            }
            file.flush().await.map_err(|e| e.to_string())?;
            if size.is_some_and(|s| s != got) {
                return Err("The download was cut off.".into());
            }
            Ok(())
        }
        .await;
        drop(file);
        let saved = match copied {
            Ok(()) => device::save(&self.app, &part, name).await,
            Err(e) => Err(e),
        };
        let _ = std::fs::remove_file(&part);
        saved
    }

    fn scratch(&self, id: &str) -> Result<PathBuf, String> {
        let dir = self.app.path().app_cache_dir().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let id = id.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        Ok(dir.join(format!("{}.part", &id[..id.len().min(80)])))
    }

    /// Stay connected for as long as the app runs, trying again after every break.
    async fn run(self: Arc<Self>) {
        let mut wait = 1;
        loop {
            let mut paired = self.paired.subscribe();
            let Some(home) = self.home.lock().unwrap().clone() else {
                self.say("unpaired", "");
                let _ = paired.changed().await;
                continue;
            };
            if self.status.lock().unwrap().0 != "offline" {
                self.say("connecting", "");
            }
            let ended = tokio::select! {
                e = self.connection(&home) => e,
                _ = paired.changed() => Ended::Anew,
            };
            *self.out.lock().unwrap() = None;
            // Whoever waits for an answer hears that it won't come.
            self.pending.lock().unwrap().clear();
            match ended {
                Ended::Anew => {
                    wait = 1;
                    continue;
                }
                Ended::Forgotten => {
                    self.keep(None);
                    device::stop_watching(&self.app);
                    self.say(
                        "unpaired",
                        "Your computer no longer knows this phone. Pair it again.",
                    );
                    let _ = paired.changed().await;
                    wait = 1;
                    continue;
                }
                Ended::Lost => {
                    wait = 1;
                    self.say("offline", "The connection was lost.");
                }
                Ended::Unreachable(why) => self.say("offline", &why),
            }
            let background = self.focus.lock().unwrap().background;
            let most = if background { 120 } else { 15 };
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
                _ = self.retry.notified() => {}
                _ = paired.changed() => {}
            }
            wait = (wait * 2).min(most);
        }
    }

    async fn connection(self: &Arc<Self>, home: &Home) -> Ended {
        let unreachable = |why: String| Ended::Unreachable(why);
        let mut request = match format!("ws://{}/live", home.address).into_client_request() {
            Ok(r) => r,
            Err(e) => return unreachable(e.to_string()),
        };
        match format!("Bearer {}", home.secret).parse() {
            Ok(v) => request.headers_mut().insert("authorization", v),
            Err(_) => return Ended::Forgotten,
        };
        let connect = tokio::time::timeout(
            Duration::from_secs(12),
            tokio_tungstenite::connect_async(request),
        );
        let mut socket = match connect.await {
            Ok(Ok((s, _))) => s,
            Ok(Err(WsError::Http(r))) if r.status() == StatusCode::UNAUTHORIZED => {
                return Ended::Forgotten;
            }
            _ => {
                return unreachable(format!(
                    "Can't reach {} at {}. Is the VPN on, and Shannon running there?",
                    home.computer, home.address
                ));
            }
        };
        let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
        let focus = self.focus.lock().unwrap().clone();
        let _ = tx.send(json!({"method": "focus", "params": focus}));
        *self.out.lock().unwrap() = Some(tx);
        self.say("connected", "");
        // What happened while there was no connection.
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            if let Ok(state) = me.call("state", json!({})).await {
                let (news, files) = me.watcher.lock().unwrap().catch_up(&state);
                for f in &files {
                    me.autosave(f);
                }
                me.tell(news);
            }
        });
        loop {
            tokio::select! {
                // Home sends something at least every 45 seconds, if only a ping.
                m = tokio::time::timeout(Duration::from_secs(150), socket.next()) => match m {
                    Ok(Some(Ok(Message::Text(t)))) => {
                        let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                        if v.get("event").and_then(Value::as_str) == Some("forgotten") {
                            return Ended::Forgotten;
                        }
                        self.arrived(v);
                    }
                    Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) | Ok(None) | Err(_) => return Ended::Lost,
                    Ok(Some(Ok(_))) => {}
                },
                _ = self.dead.notified() => return Ended::Lost,
                Some(v) = rx.recv() => {
                    if socket.send(Message::text(v.to_string())).await.is_err() {
                        return Ended::Lost;
                    }
                }
            }
        }
    }
}

enum Ended {
    /// Paired with a computer again, or forgotten here.
    Anew,
    /// The computer no longer lets this phone in.
    Forgotten,
    Lost,
    Unreachable(String),
}

/// Something to notify the person about, and the screen a tap on it opens.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct News {
    /// Notifications about the same thing replace each other.
    pub tag: String,
    pub title: String,
    pub text: String,
    pub route: String,
}

/// Works out what is news from what arrives: a conversation that finished or needs an answer, a file, a message from
/// the swarm to the person. It remembers what it has seen, so that nothing is told twice, and nothing that happened
/// while the phone was out of reach is missed.
#[derive(Default)]
struct Watcher {
    /// Whether it has seen how things stood when the app started: that isn't news.
    started: bool,
    /// Each conversation: whether it was busy, and what it waited for.
    sessions: HashMap<String, (bool, Option<String>)>,
    files: HashSet<String>,
    message: u64,
}

fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn short(t: &str) -> String {
    t.chars().take(300).collect()
}

impl Watcher {
    fn session(&mut self, s: &Value) -> Option<News> {
        let id = text(s, "id");
        if s.get("gone") == Some(&json!(true)) {
            self.sessions.remove(&id);
            return None;
        }
        let busy = s.get("busy") == Some(&json!(true));
        let waiting = s
            .pointer("/waiting/id")
            .and_then(Value::as_str)
            .map(String::from);
        let before = self
            .sessions
            .insert(id.clone(), (busy, waiting.clone()))
            .unwrap_or_default();
        let news = |title: String, t: String| {
            Some(News {
                tag: format!("session-{id}"),
                title,
                text: short(&t),
                route: format!("#/session/{id}"),
            })
        };
        let title = text(s, "title");
        if waiting.is_some() && waiting != before.1 {
            let about = s
                .pointer("/waiting/text")
                .and_then(Value::as_str)
                .unwrap_or("");
            return news(format!("{title} needs you"), about.into());
        }
        if before.0 && s.get("ended") == Some(&json!(true)) {
            return news(
                format!("{title} stopped"),
                "Betty ended in the middle of its work.".into(),
            );
        }
        if before.0 && !busy {
            return news(format!("{title} is done"), text(s, "last"));
        }
        None
    }

    fn file(&mut self, f: &Value) -> Option<News> {
        self.files.insert(text(f, "id")).then(|| {
            let note = text(f, "note");
            News {
                tag: format!("file-{}", text(f, "id")),
                title: format!("{} is ready", text(f, "name")),
                text: if note.is_empty() {
                    format!("From {}", text(f, "from"))
                } else {
                    short(&note)
                },
                route: "#/files".into(),
            }
        })
    }

    fn message(&mut self, m: &Value) -> Option<News> {
        let id = m.get("id").and_then(Value::as_u64).unwrap_or(0);
        if id <= self.message {
            return None;
        }
        self.message = id;
        (text(m, "to") == "person").then(|| News {
            tag: format!("swarm-{id}"),
            title: match text(m, "kind").as_str() {
                "question" => format!("{} has a question", text(m, "from")),
                "system" => "The swarm needs a look".into(),
                _ => format!("{} (swarm)", text(m, "from")),
            },
            text: short(&text(m, "text")),
            route: "#/swarm".into(),
        })
    }

    fn push(&mut self, name: &str, payload: &Value) -> Vec<News> {
        match name {
            "session" => self.session(payload),
            "file" => self.file(payload),
            "swarm" => match text(payload, "type").as_str() {
                // A new swarm's messages are numbered from one again.
                "started" => {
                    self.message = 0;
                    None
                }
                "message" => self.message(&payload["message"]),
                _ => None,
            },
            _ => None,
        }
        .into_iter()
        .collect()
    }

    /// Everything as it stands, after connecting: the news, and the files among it.
    fn catch_up(&mut self, state: &Value) -> (Vec<News>, Vec<Value>) {
        let list = |k: &str| {
            state
                .pointer(k)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let mut news = Vec::new();
        for s in list("/sessions") {
            news.extend(self.session(&s));
        }
        let messages = list("/swarm/messages");
        let newest = messages
            .iter()
            .filter_map(|m| m.get("id").and_then(Value::as_u64))
            .max()
            .unwrap_or(0);
        if newest < self.message {
            self.message = 0;
        }
        for m in messages {
            news.extend(self.message(&m));
        }
        let mut files = Vec::new();
        for f in list("/files") {
            if let Some(n) = self.file(&f) {
                news.push(n);
                files.push(f);
            }
        }
        if !std::mem::replace(&mut self.started, true) {
            return Default::default();
        }
        (news, files)
    }
}

pub type PhoneState<'a> = State<'a, Arc<Phone>>;

/// Start the phone's side: read who it is paired with, and connect.
pub fn start(app: &AppHandle) {
    let phone = Arc::new(Phone {
        app: app.clone(),
        home: Mutex::new(None),
        status: Mutex::new(("connecting".into(), String::new())),
        out: Mutex::new(None),
        pending: Mutex::new(HashMap::new()),
        next: AtomicU64::new(1),
        focus: Mutex::new(Focus::default()),
        retry: Notify::new(),
        dead: Notify::new(),
        paired: tokio::sync::watch::channel(0).0,
        watcher: Mutex::new(Watcher::default()),
    });
    let home = phone
        .file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok());
    *phone.home.lock().unwrap() = home;
    app.manage(phone.clone());
    tauri::async_runtime::spawn(phone.run());
}

#[tauri::command]
pub fn phone_state(phone: PhoneState<'_>) -> Value {
    phone.state()
}

#[tauri::command]
pub async fn phone_pair(
    phone: PhoneState<'_>,
    address: String,
    code: String,
) -> Result<Value, String> {
    let at = self::address(&address)?;
    let r = client()?
        .post(format!("http://{at}/pair"))
        .timeout(Duration::from_secs(20))
        .json(&json!({"code": code, "name": device::name(&phone.app)}))
        .send()
        .await
        .map_err(|_| {
            format!("Can't reach {at}. Check the address, that the VPN is on if you're away from home, and that the phone link is on in Shannon on your computer.")
        })?;
    let v: Value = r
        .json()
        .await
        .map_err(|_| format!("Something answers at {at}, but it isn't Shannon."))?;
    let secret = v.get("secret").and_then(Value::as_str).ok_or_else(|| {
        v.get("error")
            .and_then(Value::as_str)
            .unwrap_or("It didn't work.")
            .to_string()
    })?;
    *phone.watcher.lock().unwrap() = Watcher::default();
    phone.keep(Some(Home {
        address: at,
        secret: secret.into(),
        computer: text(&v, "computer"),
        ..Default::default()
    }));
    phone.say("connecting", "");
    phone.paired.send_modify(|n| *n += 1);
    Ok(phone.state())
}

#[tauri::command]
pub fn phone_forget(phone: PhoneState<'_>) {
    device::stop_watching(&phone.app);
    phone.keep(None);
    phone.say("unpaired", "");
    phone.paired.send_modify(|n| *n += 1);
}

#[tauri::command]
pub async fn phone_call(
    phone: PhoneState<'_>,
    method: String,
    params: Value,
) -> Result<Value, String> {
    phone.call(&method, params).await
}

/// What is on the screen: which conversation, or that the app isn't on it at all.
#[tauri::command]
pub fn phone_focus(phone: PhoneState<'_>, focus: Focus) {
    let back = {
        let mut g = phone.focus.lock().unwrap();
        let back = g.background && !focus.background;
        *g = focus.clone();
        back
    };
    if let Some(o) = phone.out.lock().unwrap().as_ref() {
        let _ = o.send(json!({"method": "focus", "params": focus}));
    }
    if back {
        phone.retry.notify_waiters();
        // While the phone slept, the connection may have died without a word. If home doesn't answer soon, start over
        // rather than show old news as if it were live.
        let phone = phone.inner().clone();
        tauri::async_runtime::spawn(async move {
            let ask = phone.call("ping", json!({}));
            if tokio::time::timeout(Duration::from_secs(6), ask)
                .await
                .is_err()
            {
                phone.dead.notify_waiters();
            }
        });
    }
}

#[tauri::command]
pub fn phone_retry(phone: PhoneState<'_>) {
    phone.retry.notify_waiters();
}

/// Turn a choice on or off: `watch` (stay connected and notify) or `autosave`.
#[tauri::command]
pub async fn phone_choose(
    phone: PhoneState<'_>,
    choice: String,
    on: bool,
) -> Result<Value, String> {
    let mut home = phone
        .home
        .lock()
        .unwrap()
        .clone()
        .ok_or("Not paired with a computer.")?;
    match choice.as_str() {
        "watch" => {
            if on {
                device::start_watching(&phone.app, &format!("Connected to {}", home.computer))
                    .await?;
            } else {
                device::stop_watching(&phone.app);
            }
            home.watch = on;
        }
        "autosave" => home.autosave = on,
        _ => return Err("no such choice".into()),
    }
    phone.keep(Some(home));
    Ok(phone.state())
}

/// Where a file is at home: one from the outbox by its id, or one on the swarm's board as `board/` and its name, encoded
/// for an address.
fn place(id: &str) -> Option<String> {
    if let Some(name) = id.strip_prefix("board/") {
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_.!~*'()%/".contains(c);
        let whole = name.split('/').all(|p| !p.is_empty() && p != "..");
        return (whole && name.chars().all(plain)).then(|| id.to_string());
    }
    let plain = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric());
    plain.then(|| format!("files/{id}"))
}

#[tauri::command]
pub async fn phone_save(phone: PhoneState<'_>, id: String, name: String) -> Result<String, String> {
    phone.download(&id, &name).await
}

#[tauri::command]
pub async fn phone_open(
    phone: PhoneState<'_>,
    uri: String,
    name: String,
    share: bool,
) -> Result<(), String> {
    device::open(&phone.app, &uri, &name, share).await
}

/// Open a web page in the phone's browser (a link in a reply). The desktop's command has the same name, since both
/// interfaces show replies the same way.
#[tauri::command]
pub async fn open_link(phone: PhoneState<'_>, url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web addresses are opened.".into());
    }
    device::link(&phone.app, &url).await
}

/// Dark, light, or as the phone is set (auto).
#[tauri::command]
pub fn phone_theme(phone: PhoneState<'_>, theme: String) {
    device::theme(&phone.app, &theme);
}

/// A tick under the finger: `tick` for a choice, `done` for something sent or answered.
#[tauri::command]
pub fn phone_feel(phone: PhoneState<'_>, what: String) {
    device::feel(&phone.app, &what);
}

/// The screen a tapped notification asked for, once.
#[tauri::command]
pub async fn phone_route(phone: PhoneState<'_>) -> Result<Option<String>, String> {
    Ok(device::route(&phone.app).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_files_are() {
        assert_eq!(place("ab12").as_deref(), Some("files/ab12"));
        let song = "board/high/a%20song.wav";
        assert_eq!(place(song).as_deref(), Some(song));
        for bad in [
            "",
            "../live",
            "a/b",
            "board/",
            "board/../live",
            "board//x",
            "board/a?b",
            "board/a b",
        ] {
            assert_eq!(place(bad), None, "{bad}");
        }
    }

    #[test]
    fn addresses_as_people_type_them() {
        for (typed, meant) in [
            ("10.66.0.2", "10.66.0.2:4717"),
            (" 10.66.0.2:5000 ", "10.66.0.2:5000"),
            ("http://rig.lan:4717/", "rig.lan:4717"),
            ("fd00::5", "[fd00::5]:4717"),
            ("[fd00::5]:80", "[fd00::5]:80"),
        ] {
            assert_eq!(address(typed).unwrap(), meant);
        }
        for bad in ["", "my computer", "rig.lan:port", "a@b", "host/path"] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }

    fn session(busy: bool, waiting: Option<&str>) -> Value {
        json!({"id": "a", "title": "parser", "busy": busy, "last": "All tests pass.",
               "waiting": waiting.map(|w| json!({"id": w, "text": "edit parse.py"}))})
    }

    #[test]
    fn tells_what_needs_the_person_once() {
        let mut w = Watcher::default();
        assert!(w.push("session", &session(true, None)).is_empty());
        let n = w.push("session", &session(true, Some("c1")));
        assert_eq!(n[0].title, "parser needs you");
        assert!(w.push("session", &session(true, Some("c1"))).is_empty());
        assert!(w.push("session", &session(true, None)).is_empty());
        let n = w.push("session", &session(false, None));
        assert_eq!(
            (n[0].title.as_str(), n[0].text.as_str()),
            ("parser is done", "All tests pass.")
        );
        assert_eq!(n[0].route, "#/session/a");
    }

    #[test]
    fn catches_up_without_telling_old_news() {
        let state = |files: Value, messages: Value| json!({"sessions": [session(false, None)], "files": files, "swarm": {"messages": messages}});
        let old = json!({"id": "f1", "name": "a.pdf", "from": "lead", "note": ""});
        let new = json!({"id": "f2", "name": "b.zip", "from": "lead", "note": "The build."});
        let m = |id: u64, to: &str| json!({"id": id, "from": "lead", "to": to, "text": "hello", "kind": "message"});
        let mut w = Watcher::default();
        assert_eq!(
            w.catch_up(&state(json!([old]), json!([m(1, "person")]))),
            Default::default()
        );
        assert!(w.push("file", &old).is_empty());
        let (news, files) = w.catch_up(&state(
            json!([old, new]),
            json!([m(1, "person"), m(2, "helper"), m(3, "person")]),
        ));
        let titles: Vec<&str> = news.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["lead (swarm)", "b.zip is ready"]);
        assert_eq!(files, [new]);
    }

    #[test]
    fn a_new_swarm_counts_from_one_again() {
        let mut w = Watcher {
            message: 40,
            ..Default::default()
        };
        w.push("swarm", &json!({"type": "started"}));
        let m = json!({"type": "message", "message": {"id": 1, "from": "lead", "to": "person", "text": "Hi", "kind": "question"}});
        assert_eq!(w.push("swarm", &m)[0].title, "lead has a question");
    }
}
