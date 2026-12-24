//! What is running: the conversations, the swarm, and the files agents sent. The window's commands (desktop.rs) and
//! the phones (link.rs) both work through here, so each sees what the other starts, sends and answers.
//!
//! Betty's events are also kept, for as long as Shannon runs, so a phone that connects in the middle of a
//! conversation can show all of it. Every event kept or passed on has a number that only goes up; a phone that has
//! read a conversation up to some number leaves out the events it already has.

use crate::{
    agent::{Agent, Launch, Output, state_dir},
    awake,
    board::{self, Emit, now},
    outbox::{self, Outbox, Sender, Sent},
    ssh, store,
    swarm::{Swarm, SwarmConfig, write_private},
};
use axum::body::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{broadcast, mpsc};

/// The most of a board file's text that is shown (`SHOWN` in Swarm.tsx says so to the person).
const FILE_SHOWN: usize = 1_000_000;

/// How much of one conversation is kept for phones, in characters of JSON. The oldest events go first.
const KEPT: usize = 12_000_000;

/// A conversation to start.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Start {
    pub cwd: String,
    pub profile: String,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub resume: Option<String>,
    /// What the person wants to be called; the settings' answer when it isn't given.
    #[serde(default)]
    pub person: Option<String>,
    /// Work in a git worktree of its own, with this name.
    #[serde(default)]
    pub worktree: Option<String>,
}

/// Something in a conversation that waits for the person.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Waiting {
    /// approval, question or plan
    pub kind: String,
    pub id: String,
    pub text: String,
}

/// A conversation in a line: what the phone's list shows without reading all of it.
#[derive(Clone, Debug, Serialize, Default, PartialEq)]
pub struct Summary {
    pub id: String,
    /// The work folder's name.
    pub title: String,
    pub cwd: String,
    pub profile: String,
    pub host: String,
    pub mode: String,
    pub model: String,
    /// The first thing that was asked.
    pub topic: String,
    /// The start of the model's last reply.
    pub last: String,
    pub busy: bool,
    pub waiting: Option<Waiting>,
    pub ended: bool,
    pub context_used: u64,
    pub context_max: u64,
    /// When something last happened (seconds since the epoch).
    pub at: f64,
}

#[derive(Default)]
struct Kept {
    /// None for a swarm's agent: the board already says how those are doing.
    summary: Option<Summary>,
    /// The folder it really works in, once Betty has said so: a worktree isn't the folder that was asked for.
    folder: Option<String>,
    events: VecDeque<(Value, usize)>,
    size: usize,
    reply: String,
}

/// Something that happened, on its way to the phones.
#[derive(Clone, Debug)]
pub struct Pushed {
    pub seq: u64,
    /// betty-event, swarm, session or file, as the window's events are called.
    pub name: Arc<str>,
    pub payload: Arc<Value>,
}

#[derive(Default)]
struct Log {
    seq: u64,
    sessions: HashMap<String, Kept>,
}

pub struct Hub {
    window: Emit,
    log: Mutex<Log>,
    phones: broadcast::Sender<Pushed>,
    sessions: tokio::sync::Mutex<HashMap<String, Agent>>,
    swarm: tokio::sync::Mutex<Option<Arc<Swarm>>>,
    /// How keeping computers awake is going, by SSH destination.
    awake: Mutex<BTreeMap<String, awake::State>>,
    pub outbox: Arc<Outbox>,
    /// Whether agents are given the tool that sends the person files: while the phone link is on.
    pub sending: AtomicBool,
}

fn first_line(text: &str, most: usize) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    line.chars().take(most).collect()
}

/// What the person wants to be called, as the settings have it.
fn called() -> Option<String> {
    let s = store::load("settings");
    let you = text_of(&s, "you").trim();
    (!you.is_empty()).then(|| you.to_string())
}

fn text_of<'a>(e: &'a Value, k: &str) -> &'a str {
    e.get(k).and_then(Value::as_str).unwrap_or("")
}

impl Kept {
    /// Fold one of Betty's events into the summary; whether the summary changed in a way worth telling.
    fn note(&mut self, e: &Value) -> bool {
        let Some(s) = self.summary.as_mut() else {
            return false;
        };
        let before = s.clone();
        let wait = |kind: &str, text: &str| {
            Some(Waiting {
                kind: kind.into(),
                id: text_of(e, "id").into(),
                text: text.chars().take(400).collect(),
            })
        };
        match text_of(e, "type") {
            "ready" => {
                self.folder = Some(text_of(e, "cwd").to_string()).filter(|f| !f.is_empty());
                s.model = text_of(e, "model").into();
                s.context_max = e.get("context").and_then(Value::as_u64).unwrap_or(0);
                s.context_used = e.get("opening_tokens").and_then(Value::as_u64).unwrap_or(0);
            }
            "turn_start" => {
                s.busy = true;
                self.reply.clear();
                if s.topic.is_empty() {
                    s.topic = first_line(text_of(e, "text"), 120);
                }
            }
            "text" => self.reply.push_str(text_of(e, "delta")),
            "approval_request" => s.waiting = wait("approval", text_of(e, "summary")),
            "question" => s.waiting = wait("question", text_of(e, "question")),
            "plan_ready" => s.waiting = wait("plan", "The plan is ready to look at."),
            "approval_given" | "answered" | "tool_result"
                if s.waiting.as_ref().is_some_and(|w| w.id == text_of(e, "id")) =>
            {
                s.waiting = None;
            }
            "mode_changed" => s.mode = text_of(e, "mode").into(),
            "step" => {
                let n = |k: &str| {
                    e.pointer(&format!("/usage/{k}"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                };
                let used = n("prompt_tokens") + n("completion_tokens");
                if used > 0 {
                    s.context_used = used;
                }
                // What it says between tool calls is a reply of its own: the last one is what the list shows.
                if e.get("stop").and_then(Value::as_str) == Some("tool_use") {
                    self.reply.clear();
                }
            }
            "compacted" => {
                if let Some(n) = e.get("after_tokens").and_then(Value::as_u64) {
                    s.context_used = n;
                }
            }
            "turn_end" => {
                s.busy = false;
                s.waiting = None;
                let last = first_line(&self.reply, 240);
                if !last.is_empty() {
                    s.last = last;
                }
            }
            "exited" => {
                s.busy = false;
                s.waiting = None;
                s.ended = true;
            }
            _ => {}
        }
        if *s == before {
            return false;
        }
        s.at = now();
        true
    }

    fn keep(&mut self, mut e: Value) {
        let kind = text_of(&e, "type");
        // Words arrive a few letters at a time; kept, they are one event.
        if (kind == "text" || kind == "thinking")
            && let Some((last, size)) = self.events.back_mut()
            && text_of(last, "type") == kind
        {
            let more = text_of(&e, "delta");
            if let Some(Value::String(d)) = last.get_mut("delta") {
                d.push_str(more);
                *size += more.len();
                self.size += more.len();
            }
            return;
        }
        if kind == "tool_progress" {
            return;
        }
        if let Some(o) = e.as_object_mut() {
            o.insert("at".into(), json!(now()));
        }
        let size = e.to_string().len();
        self.size += size;
        self.events.push_back((e, size));
        while self.size > KEPT && self.events.len() > 1 {
            if let Some((_, n)) = self.events.pop_front() {
                self.size -= n;
            }
        }
    }
}

impl Hub {
    /// `window` hears everything as it happens (the app's window; nothing when there is none).
    pub fn new(window: Emit) -> Arc<Hub> {
        Arc::new_cyclic(|me: &Weak<Hub>| {
            let me = me.clone();
            let outbox = Outbox::open(
                state_dir().join("outbox"),
                Arc::new(move |f: &Sent| {
                    if let Some(h) = me.upgrade() {
                        h.publish("file", json!(f));
                    }
                }),
            );
            Hub {
                window,
                log: Mutex::new(Log::default()),
                phones: broadcast::channel(4096).0,
                sessions: Default::default(),
                swarm: Default::default(),
                awake: Default::default(),
                outbox,
                sending: AtomicBool::new(false),
            }
        })
    }

    /// Tell the window and the phones that something happened, keeping what a phone may ask for later.
    pub fn publish(&self, name: &str, payload: Value) {
        (self.window)(name, payload.clone());
        let mut g = self.log.lock().unwrap();
        let mut changed = None;
        if name == "betty-event" {
            let id = text_of(&payload, "session").to_string();
            let event = payload.get("event").cloned().unwrap_or(Value::Null);
            let k = if id.starts_with("swarm:") {
                Some(g.sessions.entry(id).or_default())
            } else {
                g.sessions.get_mut(&id)
            };
            if let Some(k) = k {
                if k.note(&event) {
                    changed = k.summary.clone();
                }
                k.keep(event);
            }
        }
        self.push(&mut g, name, payload);
        if let Some(s) = changed {
            (self.window)("session", json!(s));
            self.push(&mut g, "session", json!(s));
        }
    }

    /// Sent while the log is held, so the phones get events in the order of their numbers.
    fn push(&self, g: &mut Log, name: &str, payload: Value) {
        g.seq += 1;
        let _ = self.phones.send(Pushed {
            seq: g.seq,
            name: name.into(),
            payload: Arc::new(payload),
        });
    }

    /// Keep the computers that agents work on from going to sleep by themselves, for as long as Shannon runs.
    pub fn keep_computers_awake(self: &Arc<Self>) {
        let (news, mut heard) = mpsc::unbounded_channel::<awake::State>();
        let hub = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            while let Some(state) = heard.recv().await {
                let Some(h) = hub.upgrade() else { break };
                h.awake_news(state);
            }
        });
        let hub = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            let mut keeper = awake::Keeper::new(news);
            loop {
                tokio::time::sleep(awake::LOOK_EVERY).await;
                let Some(h) = hub.upgrade() else { break };
                let needed = h.computers_at_work().await;
                if needed.is_empty() && !keeper.holds_any() {
                    continue;
                }
                // On unless the person has turned it off in Settings.
                if store::load("settings").get("awake") == Some(&Value::Bool(false)) {
                    keeper.none();
                } else {
                    keeper.need(needed);
                }
            }
        });
    }

    fn awake_news(&self, state: awake::State) {
        let mut g = self.awake.lock().unwrap();
        let before = g.get(&state.host).cloned().unwrap_or_else(|| awake::State {
            host: state.host.clone(),
            ..Default::default()
        });
        if before != state {
            g.insert(state.host.clone(), state.clone());
            drop(g);
            (self.window)("awake", json!(state));
        }
    }

    pub fn awake(&self) -> Vec<awake::State> {
        self.awake.lock().unwrap().values().cloned().collect()
    }

    /// The computers that agents at work need, by SSH destination. This one ("") is always among them: the swarm's board
    /// and the connections to the others are here.
    async fn computers_at_work(&self) -> BTreeSet<String> {
        let mut hosts: BTreeSet<String> = {
            let g = self.log.lock().unwrap();
            let busy = g.sessions.values().filter_map(|k| k.summary.as_ref());
            busy.filter(|s| s.busy && !s.ended)
                .map(|s| s.host.clone())
                .collect()
        };
        if let Some(s) = self.swarm.lock().await.as_ref() {
            hosts.extend(s.computers_at_work());
        }
        if !hosts.is_empty() {
            hosts.insert(String::new());
        }
        hosts
    }

    /// Follow everything from now on.
    pub fn follow(&self) -> broadcast::Receiver<Pushed> {
        self.phones.subscribe()
    }

    /// Everything the phone shows before it opens a conversation. The number is read first: what happens while the
    /// rest is gathered may be in it already, and the phone applying it once more changes nothing.
    pub async fn state(&self) -> Value {
        let seq = self.log.lock().unwrap().seq;
        let swarm = self.swarm.lock().await.as_ref().map(|s| s.board.snapshot());
        let files = self.outbox.list();
        let g = self.log.lock().unwrap();
        let mut sessions: Vec<&Summary> = g
            .sessions
            .values()
            .filter_map(|k| k.summary.as_ref())
            .collect();
        sessions.sort_by(|a, b| b.at.total_cmp(&a.at));
        json!({"seq": seq, "sessions": sessions, "swarm": swarm, "files": files})
    }

    /// One conversation's events so far, and the number of the last one.
    pub fn history(&self, session: &str) -> Value {
        let g = self.log.lock().unwrap();
        let events: Vec<&Value> = g
            .sessions
            .get(session)
            .map(|k| k.events.iter().map(|(e, _)| e).collect())
            .unwrap_or_default();
        json!({"seq": g.seq, "session": session, "events": events})
    }

    /// Start a conversation: Betty in a folder, with a profile. Returns its id.
    pub async fn start(self: &Arc<Self>, s: Start) -> Result<String, String> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let some = |v: &Option<String>| v.clone().filter(|v| !v.trim().is_empty());
        let host = some(&s.host).map(|h| h.trim().to_string());
        let mode = some(&s.mode);
        let title = s
            .cwd
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(&s.cwd)
            .to_string();
        let mut args = Vec::new();
        if let Some(m) = &mode {
            args.extend(["--mode".to_string(), m.clone()]);
        }
        if let Some(r) = some(&s.resume) {
            args.extend(["--resume".to_string(), r]);
        }
        if let Some(w) = some(&s.worktree) {
            args.push(format!("--worktree={}", w.trim()));
        }
        let person = some(&s.person).or_else(called);
        if let Some(p) = &person {
            args.extend([
                "--append-prompt".to_string(),
                format!("The person you're working with is called {}.", p.trim()),
            ]);
        }
        if self.sending.load(Ordering::SeqCst) {
            let mut port = self.outbox.serve().await?;
            if let Some(h) = &host {
                ssh::connect(h, false).await?;
                port = ssh::open_way_back(h, port).await?;
            }
            let key = self.outbox.allow(Sender {
                from: title.clone(),
                session: id.clone(),
                host: host.clone(),
                cwd: s.cwd.clone(),
            });
            let path = self
                .settings_file(&id, host.as_deref(), &outbox::settings(port, &key))
                .await?;
            args.extend(["--settings".to_string(), path]);
        }
        let launch = Launch {
            host: host.clone(),
            cwd: s.cwd.clone(),
            profile: s.profile.clone(),
            args,
            before: String::new(),
            quiet: false,
        };
        let summary = Summary {
            id: id.clone(),
            title,
            cwd: s.cwd,
            profile: s.profile,
            host: host.unwrap_or_default(),
            mode: mode.unwrap_or_else(|| "default".into()),
            at: now(),
            ..Default::default()
        };
        self.log.lock().unwrap().sessions.insert(
            id.clone(),
            Kept {
                summary: Some(summary.clone()),
                ..Default::default()
            },
        );
        let (tx, mut rx) = mpsc::unbounded_channel::<Output>();
        let agent = match Agent::start(&launch, tx).await {
            Ok(a) => a,
            Err(e) => {
                self.log.lock().unwrap().sessions.remove(&id);
                self.outbox.close(&id);
                return Err(e);
            }
        };
        self.sessions.lock().await.insert(id.clone(), agent);
        self.publish("session", json!(summary));
        let (hub, session) = (self.clone(), id.clone());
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
                if text_of(&event, "type") == "ready" && event.get("worktree").is_some() {
                    hub.outbox.moved(&session, text_of(&event, "cwd"));
                }
                hub.publish("betty-event", json!({"session": session, "event": event}));
            }
            hub.outbox.close(&session);
        });
        Ok(id)
    }

    /// Put a settings file for one session's Betty where it runs; returns its path there.
    async fn settings_file(
        &self,
        id: &str,
        host: Option<&str>,
        text: &str,
    ) -> Result<String, String> {
        match host {
            None => {
                let dir = state_dir().join("sessions");
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let path = dir.join(format!("{id}.toml"));
                write_private(&path, text)?;
                Ok(path.display().to_string())
            }
            Some(h) => {
                let script = format!(
                    "set -e; d=\"$HOME/.local/state/shannon-v2/sessions\"; mkdir -p \"$d\"; umask 077; \
                     cat > \"$d/{id}.toml\"; printf '%s' \"$d/{id}.toml\""
                );
                crate::agent::run(Some(h), &script, Some(text)).await
            }
        }
    }

    /// Send a session one message: a request, an approval, an answer, a plan go-ahead, a command or a cancel.
    pub async fn send(&self, session: &str, message: Value) -> Result<(), String> {
        if let Some(name) = session.strip_prefix("swarm:") {
            let swarm = self
                .swarm
                .lock()
                .await
                .clone()
                .ok_or("No swarm is running.")?;
            return swarm.send_to(name, &message);
        }
        self.sessions
            .lock()
            .await
            .get(session)
            .ok_or("That conversation has ended.")?
            .send(&message)?;
        // Betty doesn't echo the answer to a question or a plan, so the other screens hear of it from here.
        let said = match text_of(&message, "type") {
            "answer" => match message.get("text") {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
                Some(Value::String(t)) => t.clone(),
                _ => "No answer".into(),
            },
            "plan" => match text_of(&message, "answer") {
                "go" => "Go, asking before edits".into(),
                "accept_edits" => "Go, with edits allowed".into(),
                _ => format!("Keep planning: {}", text_of(&message, "feedback")),
            },
            _ => return Ok(()),
        };
        self.publish(
            "betty-event",
            json!({"session": session, "event": {"type": "answered", "id": message["id"], "answer": said}}),
        );
        Ok(())
    }

    /// End a conversation, and take it off every screen's list.
    pub async fn stop(&self, session: &str) {
        let agent = self.sessions.lock().await.remove(session);
        if let Some(agent) = agent {
            agent.stop().await;
        }
        self.outbox.close(session);
        let _ = std::fs::remove_file(state_dir().join("sessions").join(format!("{session}.toml")));
        if self
            .log
            .lock()
            .unwrap()
            .sessions
            .remove(session)
            .is_some_and(|k| k.summary.is_some())
        {
            self.publish("session", json!({"id": session, "gone": true}));
        }
    }

    pub async fn swarm_start(self: &Arc<Self>, config: SwarmConfig) -> Result<Value, String> {
        let mut g = self.swarm.lock().await;
        if let Some(old) = g.take() {
            old.stop().await;
        }
        self.forget_swarm();
        // Weak: the swarm outlives nothing, and the hub holds the swarm.
        let hub = Arc::downgrade(self);
        let emit: Emit = Arc::new(move |name: &str, payload: Value| {
            if let Some(h) = hub.upgrade() {
                h.publish(name, payload);
            }
        });
        let outbox = self
            .sending
            .load(Ordering::SeqCst)
            .then(|| self.outbox.clone());
        let s = Swarm::start(emit, config, outbox).await?;
        let snap = s.board.snapshot();
        *g = Some(s);
        self.publish("swarm", json!({"type": "started", "snapshot": snap}));
        Ok(snap)
    }

    pub async fn swarm_stop(&self) {
        let swarm = self.swarm.lock().await.take();
        if let Some(s) = swarm {
            s.stop().await;
            self.forget_swarm();
            self.publish("swarm", json!({"type": "stopped"}));
        }
    }

    fn forget_swarm(&self) {
        self.log
            .lock()
            .unwrap()
            .sessions
            .retain(|id, _| !id.starts_with("swarm:"));
    }

    /// The computer (None: this one) and folder a conversation works in.
    pub fn place(&self, session: &str) -> Option<(Option<String>, String)> {
        let g = self.log.lock().unwrap();
        let k = g.sessions.get(session)?;
        let s = k.summary.as_ref()?;
        let folder = k.folder.as_ref().unwrap_or(&s.cwd);
        Some(((!s.host.is_empty()).then(|| s.host.clone()), folder.clone()))
    }

    pub async fn swarm(&self) -> Option<Arc<Swarm>> {
        self.swarm.lock().await.clone()
    }

    /// A file on the swarm's board, whatever kind it is.
    pub async fn board_file(&self, name: &str) -> Result<Bytes, String> {
        self.swarm()
            .await
            .ok_or("No swarm is running.")?
            .board
            .file(name)
            .ok_or_else(|| format!("No file called {name}."))
    }

    /// The beginning of a board file as text, when it is text.
    pub async fn swarm_file(&self, name: &str) -> Result<String, String> {
        let content = self.board_file(name).await?;
        let text = board::as_text(&content).ok_or("This isn't a text file.")?;
        // More than anyone reads in a window, and enough to make it slow.
        Ok(board::beginning(text, FILE_SHOWN).to_string())
    }

    /// Copy a file out of a conversation's folder into the outbox, because the person asked for it.
    pub async fn fetch(&self, session: &str, path: &str) -> Result<Sent, String> {
        let from = {
            let g = self.log.lock().unwrap();
            let s = g
                .sessions
                .get(session)
                .and_then(|k| k.summary.as_ref())
                .ok_or("That conversation has ended.")?;
            Sender {
                from: s.title.clone(),
                session: s.id.clone(),
                host: (!s.host.is_empty()).then(|| s.host.clone()),
                cwd: s.cwd.clone(),
            }
        };
        self.outbox.take(&from, path, "").await
    }

    /// End everything, when Shannon closes.
    pub async fn close(&self) {
        self.swarm_stop().await;
        let ids: Vec<String> = self.sessions.lock().await.keys().cloned().collect();
        for id in ids {
            self.stop(&id).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept() -> Kept {
        Kept {
            summary: Some(Summary::default()),
            ..Default::default()
        }
    }

    fn feed(k: &mut Kept, events: &[Value]) {
        for e in events {
            k.note(e);
            k.keep(e.clone());
        }
    }

    #[test]
    fn words_are_kept_as_one_event() {
        let mut k = kept();
        feed(
            &mut k,
            &[
                json!({"type": "text", "delta": "Hel"}),
                json!({"type": "text", "delta": "lo"}),
                json!({"type": "tool_progress", "name": "write", "chars": 10}),
                json!({"type": "thinking", "delta": "hm"}),
                json!({"type": "text", "delta": "again"}),
            ],
        );
        let deltas: Vec<&str> = k.events.iter().map(|(e, _)| text_of(e, "delta")).collect();
        assert_eq!(deltas, ["Hello", "hm", "again"]);
    }

    #[test]
    fn the_summary_says_what_waits_for_the_person() {
        let mut k = kept();
        feed(
            &mut k,
            &[
                json!({"type": "ready", "model": "Gemma 4", "cwd": "/home/you/.local/share/w/p", "context": 1000, "opening_tokens": 10}),
                json!({"type": "turn_start", "turn": 1, "text": "\nFix the tests\nplease"}),
                json!({"type": "approval_request", "id": "c1", "summary": "edit parse.py"}),
            ],
        );
        let s = k.summary.clone().unwrap();
        assert!(s.busy);
        assert_eq!(k.folder.as_deref(), Some("/home/you/.local/share/w/p"));
        assert_eq!(s.topic, "Fix the tests");
        assert_eq!(s.waiting.unwrap().text, "edit parse.py");
        feed(
            &mut k,
            &[
                json!({"type": "approval_given", "id": "other", "allowed": true}),
                json!({"type": "text", "delta": "Looking."}),
                json!({"type": "step", "n": 1, "stop": "tool_use", "usage": {"prompt_tokens": 40, "completion_tokens": 2}}),
            ],
        );
        assert!(k.summary.as_ref().unwrap().waiting.is_some());
        feed(
            &mut k,
            &[
                json!({"type": "approval_given", "id": "c1", "allowed": true}),
                json!({"type": "text", "delta": "All 12 tests "}),
                json!({"type": "text", "delta": "pass."}),
                json!({"type": "step", "n": 2, "stop": "end"}),
                json!({"type": "turn_end", "turn": 1, "steps": 2, "reason": "done"}),
            ],
        );
        let s = k.summary.unwrap();
        assert!(!s.busy && s.waiting.is_none());
        assert_eq!(s.last, "All 12 tests pass.");
        assert_eq!(s.context_used, 42);
    }

    #[test]
    fn old_events_make_room() {
        let mut k = kept();
        let big = "x".repeat(KEPT / 3);
        for i in 0..5 {
            k.keep(json!({"type": "tool_result", "id": i, "output": big}));
        }
        assert!(k.size <= KEPT);
        assert_eq!(k.events.back().unwrap().0["id"], 4);
    }
}
