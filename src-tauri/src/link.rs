//! The phone link: a small server through which Shannon on a phone reaches Shannon at home. docs/phone.md describes it
//! for the person using it, and docs/phone-protocol.md for whoever writes another client.
//!
//! It is off until the person turns it on. A phone is let in with a pairing code shown on this computer, once, and
//! gets a secret of its own that it sends with everything after that. Only addresses on private networks (a home
//! network, or a VPN such as WireGuard) are answered at all, so a router that forwards the port by mistake doesn't
//! open Shannon to the internet. Requests from web pages are refused: a page open in a browser at home can reach
//! private addresses too.
//!
//! What travels is not encrypted by the link itself. At home it crosses your own network; from outside, it must come
//! through the VPN, which encrypts it.

use crate::{
    agent::state_dir,
    hub::{Hub, Pushed, Start},
    machines, store,
    swarm::{SwarmConfig, write_private},
};
use axum::{
    Json, Router,
    body::Body,
    extract::{
        ConnectInfo, Path, Request, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex, atomic::Ordering},
    time::{Duration, Instant},
};
use tokio::sync::{broadcast, mpsc, watch};

/// The version of what is said over the link. It goes up when something is removed or changes its meaning.
pub const PROTOCOL: u32 = 1;
pub const PORT: u16 = 4717;
/// How long a pairing code works, in seconds, and how many wrong tries end it.
const CODE_SECONDS: f64 = 600.0;
const CODE_TRIES: u32 = 5;
/// Letters and digits that aren't mistaken for one another.
const CODE_LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Phone {
    pub id: String,
    pub name: String,
    /// The SHA-256 of the phone's secret; the secret itself is only on the phone.
    pub secret: String,
    pub paired: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub enabled: bool,
    /// The address to listen on: every one of this computer's by default, or one of them.
    #[serde(default = "everywhere")]
    pub bind: String,
    #[serde(default = "port")]
    pub port: u16,
    #[serde(default)]
    pub phones: Vec<Phone>,
}

fn everywhere() -> String {
    "0.0.0.0".into()
}
fn port() -> u16 {
    PORT
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: false,
            bind: everywhere(),
            port: PORT,
            phones: Vec::new(),
        }
    }
}

impl Config {
    pub fn load() -> Config {
        serde_json::from_value(store::load("phone-link")).unwrap_or_default()
    }

    fn save(&self) -> Result<(), String> {
        store::save("phone-link", &json!(self))
    }
}

/// A pairing code, kept in a file so that `shannon pair` in a terminal can make one for a Shannon already running.
#[derive(Serialize, Deserialize)]
struct Code {
    code: String,
    until: f64,
    tries: u32,
}

fn code_file() -> PathBuf {
    state_dir().join("pair.json")
}

/// A new pairing code, in place of any before it.
pub fn new_code() -> Result<String, String> {
    let code: String = uuid::Uuid::new_v4()
        .as_bytes()
        .iter()
        // The UUID's version and variant bits aren't random, so those two bytes are left out.
        .enumerate()
        .filter(|(i, _)| *i != 6 && *i != 8)
        .take(8)
        .map(|(_, b)| CODE_LETTERS[*b as usize % CODE_LETTERS.len()] as char)
        .collect();
    std::fs::create_dir_all(state_dir()).map_err(|e| e.to_string())?;
    let kept = Code {
        code: code.clone(),
        until: crate::board::now() + CODE_SECONDS,
        tries: 0,
    };
    write_private(&code_file(), &json!(kept).to_string())?;
    Ok(format!("{}-{}", &code[..4], &code[4..]))
}

/// Use a code: true once for the right one. Too many wrong ones, or too much time, end it.
fn use_code(given: &str) -> bool {
    let Some(mut kept) = std::fs::read_to_string(code_file())
        .ok()
        .and_then(|t| serde_json::from_str::<Code>(&t).ok())
    else {
        return false;
    };
    let given: String = given
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if crate::board::now() > kept.until {
        let _ = std::fs::remove_file(code_file());
        return false;
    }
    if given == kept.code {
        // Only a code that could be used up counts, so two phones can't both use it.
        return std::fs::remove_file(code_file()).is_ok();
    }
    kept.tries += 1;
    if kept.tries >= CODE_TRIES {
        let _ = std::fs::remove_file(code_file());
    } else {
        let _ = write_private(&code_file(), &json!(kept).to_string());
    }
    false
}

fn digest(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether an address is on a private network: home, a VPN, or this computer.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            a.is_private()
                || a.is_loopback()
                || a.is_link_local()
                // 100.64.0.0/10, which Tailscale and some providers use inside their own networks.
                || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => is_private(IpAddr::V4(v4)),
            None => a.is_loopback() || a.is_unique_local() || a.is_unicast_link_local(),
        },
    }
}

pub struct Link {
    hub: Arc<Hub>,
    config: Mutex<Config>,
    /// Goes up whenever the phones that may connect change, so a removed phone is cut off at once.
    changed: watch::Sender<u64>,
    stop: Mutex<Option<watch::Sender<bool>>>,
    error: Mutex<String>,
}

impl Link {
    pub fn new(hub: Arc<Hub>, config: Config) -> Arc<Link> {
        Arc::new(Link {
            hub,
            config: Mutex::new(config),
            changed: watch::channel(0).0,
            stop: Mutex::new(None),
            error: Mutex::new(String::new()),
        })
    }

    pub fn config(&self) -> Config {
        self.config.lock().unwrap().clone()
    }

    /// Turn the link on or off, and remember it.
    pub async fn enable(self: &Arc<Self>, on: bool) -> Result<(), String> {
        {
            let mut g = self.config.lock().unwrap();
            g.enabled = on;
            g.save()?;
        }
        if on {
            self.start().await.map(|_| ())
        } else {
            self.stop();
            Ok(())
        }
    }

    /// Start listening, if it isn't already; returns the address.
    pub async fn start(self: &Arc<Self>) -> Result<SocketAddr, String> {
        self.stop();
        let c = self.config();
        let listening = async {
            let ip: IpAddr = c
                .bind
                .parse()
                .map_err(|_| format!("{:?} isn't an address to listen on", c.bind))?;
            let l = tokio::net::TcpListener::bind((ip, c.port))
                .await
                .map_err(|e| {
                    format!(
                        "couldn't listen on {}:{} ({e}); is another Shannon running?",
                        c.bind, c.port
                    )
                })?;
            Ok::<_, String>(l)
        }
        .await;
        let listener = match listening {
            Ok(l) => l,
            Err(e) => {
                *self.error.lock().unwrap() = e.clone();
                return Err(e);
            }
        };
        self.error.lock().unwrap().clear();
        let at = listener.local_addr().map_err(|e| e.to_string())?;
        let (stop, mut stopped) = watch::channel(false);
        *self.stop.lock().unwrap() = Some(stop);
        self.hub.sending.store(true, Ordering::SeqCst);
        let app = router(self.clone(), stopped.clone());
        tauri::async_runtime::spawn(async move {
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let _ = stopped.wait_for(|s| *s).await;
            })
            .await;
        });
        Ok(at)
    }

    pub fn stop(&self) {
        self.hub.sending.store(false, Ordering::SeqCst);
        if let Some(s) = self.stop.lock().unwrap().take() {
            let _ = s.send(true);
        }
    }

    /// What the window shows about the link.
    pub fn state(&self) -> Value {
        let c = self.config();
        let phones: Vec<Value> = c
            .phones
            .iter()
            .map(|p| json!({"id": p.id, "name": p.name, "paired": p.paired}))
            .collect();
        json!({
            "enabled": c.enabled,
            "listening": self.stop.lock().unwrap().is_some(),
            "error": *self.error.lock().unwrap(),
            "port": c.port,
            "addresses": addresses(&c),
            "phones": phones,
        })
    }

    /// Take a phone off the list and cut it off.
    pub fn forget(&self, id: &str) -> Result<(), String> {
        let mut g = self.config.lock().unwrap();
        g.phones.retain(|p| p.id != id);
        g.save()?;
        drop(g);
        self.changed.send_modify(|n| *n += 1);
        Ok(())
    }

    fn pair(&self, code: &str, name: &str) -> Result<String, String> {
        if !use_code(code) {
            return Err(
                "That code isn't right, or it has run out. Make a new one on your computer.".into(),
            );
        }
        let secret = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let mut g = self.config.lock().unwrap();
        g.phones.push(Phone {
            id: uuid::Uuid::new_v4().simple().to_string(),
            name: name.trim().chars().take(60).collect(),
            secret: digest(&secret),
            paired: crate::board::now(),
        });
        g.save()?;
        drop(g);
        self.hub.publish("link", json!({"type": "paired"}));
        Ok(secret)
    }

    /// The phone a request comes from, by the secret it carries.
    fn phone(&self, headers: &HeaderMap) -> Option<Phone> {
        let given = headers
            .get(header::AUTHORIZATION)?
            .to_str()
            .ok()?
            .strip_prefix("Bearer ")?;
        let given = digest(given);
        self.config
            .lock()
            .unwrap()
            .phones
            .iter()
            .find(|p| p.secret == given)
            .cloned()
    }

    fn knows(&self, phone: &str) -> bool {
        self.config
            .lock()
            .unwrap()
            .phones
            .iter()
            .any(|p| p.id == phone)
    }
}

/// The addresses a phone could use for this computer, VPN ones marked.
pub fn addresses(c: &Config) -> Vec<Value> {
    let only: Option<IpAddr> = c.bind.parse().ok().filter(|i: &IpAddr| !i.is_unspecified());
    let mut found: Vec<Value> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| {
            let ip = i.ip();
            !ip.is_loopback() && ip.is_ipv4() && is_private(ip) && only.is_none_or(|o| o == ip)
        })
        // Networks that containers and virtual machines make for themselves reach no phone.
        .filter(|i| {
            !["docker", "br-", "veth", "virbr", "lxc", "podman"]
                .iter()
                .any(|p| i.name.starts_with(p))
        })
        .map(|i| {
            let vpn = ["wg", "tun", "tailscale", "utun"]
                .iter()
                .any(|p| i.name.starts_with(p));
            json!({"address": i.ip().to_string(), "name": i.name, "vpn": vpn})
        })
        .collect();
    found.sort_by_key(|a| a["vpn"] != true);
    found
}

pub fn computer() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| "your computer".into())
}

#[derive(Clone)]
struct Served {
    link: Arc<Link>,
    stopped: watch::Receiver<bool>,
}

fn router(link: Arc<Link>, stopped: watch::Receiver<bool>) -> Router {
    Router::new()
        .route("/", get(hello))
        .route("/pair", post(pair))
        .route("/live", get(live))
        .route("/files/{id}", get(download))
        .route("/board/{*name}", get(board_file))
        .layer(middleware::from_fn(guard))
        .with_state(Served { link, stopped })
}

/// Turn away anyone who isn't on a private network, and web pages.
async fn guard(ConnectInfo(from): ConnectInfo<SocketAddr>, req: Request, next: Next) -> Response {
    if !is_private(from.ip()) || req.headers().contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(req).await
}

/// Enough for a phone to tell that it found Shannon, and nothing about what runs.
async fn hello() -> Json<Value> {
    Json(json!({"shannon": env!("CARGO_PKG_VERSION"), "protocol": PROTOCOL}))
}

#[derive(Deserialize)]
struct Pairing {
    code: String,
    #[serde(default)]
    name: String,
}

async fn pair(State(s): State<Served>, Json(p): Json<Pairing>) -> Response {
    let name = if p.name.trim().is_empty() {
        "Phone"
    } else {
        &p.name
    };
    match s.link.pair(&p.code, name) {
        Ok(secret) => Json(json!({"secret": secret, "computer": computer()})).into_response(),
        Err(e) => {
            // A pause makes guessing slower still.
            tokio::time::sleep(Duration::from_secs(1)).await;
            (StatusCode::FORBIDDEN, Json(json!({"error": e}))).into_response()
        }
    }
}

async fn download(State(s): State<Served>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    if s.link.phone(&headers).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some((about, path)) = s.link.hub.outbox.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::fs::File::open(path).await {
        Ok(f) => (
            [
                (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                (header::CONTENT_LENGTH, about.size.to_string()),
            ],
            Body::from_stream(tokio_util::io::ReaderStream::new(f)),
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// A file on the swarm's board, whatever kind it is.
async fn board_file(
    State(s): State<Served>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Response {
    if s.link.phone(&headers).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match s.link.hub.board_file(&name).await {
        Ok(content) => (
            [(header::CONTENT_TYPE, "application/octet-stream")],
            content,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn live(State(s): State<Served>, headers: HeaderMap, ws: WebSocketUpgrade) -> Response {
    let Some(phone) = s.link.phone(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    ws.on_upgrade(move |socket| talk(socket, s, phone))
}

/// What a phone is looking at, which decides how much it is told.
#[derive(Clone, Debug, Default, Deserialize)]
struct Focus {
    /// The conversation on its screen; only that one's events are sent in full.
    #[serde(default)]
    session: Option<String>,
    /// The app is not on the screen: only what a notification could be about is sent, to spare the battery.
    #[serde(default)]
    background: bool,
}

fn wanted(f: &Focus, p: &Pushed) -> bool {
    match &*p.name {
        "betty-event" => {
            !f.background
                && f.session.as_deref() == p.payload.get("session").and_then(Value::as_str)
        }
        "swarm" => {
            !f.background
                || matches!(
                    p.payload.get("type").and_then(Value::as_str),
                    Some("message" | "started" | "stopped")
                )
        }
        "session" | "file" => true,
        _ => false,
    }
}

async fn talk(mut socket: WebSocket, s: Served, phone: Phone) {
    let hub = s.link.hub.clone();
    let mut pushed = hub.follow();
    let mut changed = s.link.changed.subscribe();
    let mut stopped = s.stopped.clone();
    // Answers that take a while (listing the profiles on another computer) come back through here.
    let (answers, mut answered) = mpsc::unbounded_channel::<Value>();
    let mut focus = Focus::default();
    let mut heard = Instant::now();
    let mut beat = tokio::time::interval(Duration::from_secs(45));
    let hello = json!({"event": "hello", "payload": {"protocol": PROTOCOL, "shannon": env!("CARGO_PKG_VERSION"), "computer": computer()}});
    if socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        let out = tokio::select! {
            m = socket.recv() => {
                let Some(Ok(m)) = m else { break };
                heard = Instant::now();
                let Message::Text(t) = m else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                let id = v.get("id").cloned().unwrap_or(Value::Null);
                let params = v.get("params").cloned().unwrap_or_else(|| json!({}));
                let method = v.get("method").and_then(Value::as_str).unwrap_or("").to_string();
                match method.as_str() {
                    // These two are answered here, between one event and the next, so that the numbers they give
                    // match what the phone has been sent.
                    "focus" => {
                        focus = serde_json::from_value(params).unwrap_or_default();
                        if id.is_null() {
                            continue;
                        }
                        json!({"id": id, "ok": null})
                    }
                    "history" => {
                        let session = params.get("session").and_then(Value::as_str).unwrap_or("");
                        json!({"id": id, "ok": hub.history(session)})
                    }
                    _ => {
                        let (hub, answers) = (hub.clone(), answers.clone());
                        tauri::async_runtime::spawn(async move {
                            let v = match call(&hub, &method, params).await {
                                Ok(v) => json!({"id": id, "ok": v}),
                                Err(e) => json!({"id": id, "error": e}),
                            };
                            let _ = answers.send(v);
                        });
                        continue;
                    }
                }
            }
            Some(v) = answered.recv() => v,
            p = pushed.recv() => match p {
                Ok(p) if wanted(&focus, &p) => json!({"event": &*p.name, "seq": p.seq, "payload": &*p.payload}),
                Ok(_) => continue,
                // The phone fell too far behind: it asks for everything again.
                Err(broadcast::error::RecvError::Lagged(_)) => json!({"event": "resync"}),
                Err(broadcast::error::RecvError::Closed) => break,
            },
            _ = beat.tick() => {
                if heard.elapsed() > Duration::from_secs(150)
                    || socket.send(Message::Ping(Vec::new().into())).await.is_err()
                {
                    break;
                }
                continue;
            }
            _ = changed.changed() => {
                if s.link.knows(&phone.id) { continue }
                let _ = socket.send(Message::Text(json!({"event": "forgotten"}).to_string().into())).await;
                break;
            }
            _ = async { let _ = stopped.wait_for(|s| *s).await; } => break,
        };
        if socket
            .send(Message::Text(out.to_string().into()))
            .await
            .is_err()
        {
            break;
        }
    }
    let _ = socket.send(Message::Close(None)).await;
}

#[derive(Deserialize)]
struct Named {
    #[serde(default)]
    session: String,
    #[serde(default)]
    host: String,
    #[serde(default)]
    message: Value,
    #[serde(default)]
    to: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    id: String,
}

fn parse<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| e.to_string())
}

async fn call(hub: &Arc<Hub>, method: &str, params: Value) -> Result<Value, String> {
    let saved_swarm = || -> Option<SwarmConfig> { parse(store::load("swarm")).ok() };
    match method {
        "start_session" => {
            let start: Start = parse(params)?;
            // The next new conversation, on any screen, starts from this one's choices.
            let mut last = store::load("last-session");
            if !last.is_object() {
                last = json!({});
            }
            last["host"] = json!(start.host.clone().unwrap_or_default());
            last["cwd"] = json!(start.cwd);
            last["profile"] = json!(start.profile);
            last["mode"] = json!(start.mode.clone().unwrap_or_else(|| "default".into()));
            let _ = store::save("last-session", &last);
            return hub.start(start).await.map(|id| json!(id));
        }
        "swarm_start" => {
            let config = saved_swarm().ok_or(
                "Set up a swarm in Shannon on your computer first; the phone starts the last one.",
            )?;
            return hub.swarm_start(config).await;
        }
        _ => {}
    }
    let p: Named = parse(params)?;
    match method {
        "ping" => Ok(Value::Null),
        "state" => {
            let mut v = hub.state().await;
            v["last_session"] = store::load("last-session");
            v["saved_swarm"] = json!(saved_swarm());
            // The phone wears what Shannon wears, until it's given a look of its own.
            let s = store::load("settings");
            v["settings"] = json!({"you": s["you"], "companion": s["companion"],
                                   "palette": s["look"]["palette"], "machines": s["machines"]});
            Ok(v)
        }
        // Quietly: a password prompt would come up on the computer, where nobody may be sitting.
        "profiles" => machines::status(Some(p.host.trim()).filter(|h| !h.is_empty()), false).await,
        "send" => hub.send(&p.session, p.message).await.map(|()| Value::Null),
        "stop_session" => {
            hub.stop(&p.session).await;
            Ok(Value::Null)
        }
        "swarm_stop" => {
            hub.swarm_stop().await;
            Ok(Value::Null)
        }
        "swarm_post" => {
            let s = hub.swarm().await.ok_or("No swarm is running.")?;
            s.post(&p.to, &p.text).map(|_| Value::Null)
        }
        "swarm_file" => hub.swarm_file(&p.name).await.map(|t| json!(t)),
        "fetch" => hub.fetch(&p.session, &p.path).await.map(|f| json!(f)),
        "file_remove" => {
            hub.outbox.remove(&p.id);
            Ok(Value::Null)
        }
        _ => Err(format!(
            "This Shannon doesn't know {method:?}; it may be older than the phone's."
        )),
    }
}

/// `shannon serve`: the phone link without a window, for a computer nobody sits at.
pub async fn serve() -> Result<(), String> {
    let hub = Hub::new(Arc::new(|_, _| ()));
    let link = Link::new(hub.clone(), Config::load());
    let at = link.start().await?;
    println!("Shannon is ready for your phone on port {}.", at.port());
    for a in addresses(&link.config()) {
        println!(
            "  {}{}",
            a["address"].as_str().unwrap_or(""),
            if a["vpn"] == true { "  (VPN)" } else { "" }
        );
    }
    if link.config().phones.is_empty() {
        println!("Pairing code: {} (it works for ten minutes)", new_code()?);
    } else {
        println!("Run `shannon pair` for a code to add another phone.");
    }
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|e| e.to_string())?;
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    link.stop();
    hub.close().await;
    // The agents get the few seconds that ending a session allows them.
    tokio::time::sleep(Duration::from_secs(5)).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_private_addresses() {
        for ip in [
            "192.168.1.4",
            "10.66.0.2",
            "172.20.0.9",
            "100.101.2.3",
            "127.0.0.1",
            "fd00::5",
            "::ffff:192.168.1.4",
        ] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "8.8.8.8",
            "172.32.0.1",
            "100.128.0.1",
            "2606:4700::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn a_phone_in_a_pocket_hears_little() {
        let push = |name: &str, payload: Value| Pushed {
            seq: 1,
            name: name.into(),
            payload: Arc::new(payload),
        };
        let words = push(
            "betty-event",
            json!({"session": "a", "event": {"type": "text"}}),
        );
        let looking = Focus {
            session: Some("a".into()),
            background: false,
        };
        let pocket = Focus {
            session: Some("a".into()),
            background: true,
        };
        assert!(wanted(&looking, &words));
        assert!(!wanted(&pocket, &words));
        assert!(!wanted(&Focus::default(), &words));
        assert!(wanted(&pocket, &push("file", json!({}))));
        assert!(wanted(&pocket, &push("swarm", json!({"type": "message"}))));
        assert!(!wanted(
            &pocket,
            &push("swarm", json!({"type": "activity"}))
        ));
    }
}
