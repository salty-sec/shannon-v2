//! The swarm's message board: who is on it and how each is doing, the messages between agents (and the person), and
//! files they hand each other. The agents use it as MCP tools (an HTTP endpoint on 127.0.0.1, one secret address per
//! agent); the app sees every change as an event, and the swarm runner (swarm.rs) delivers messages to the agents.

use crate::{
    files::{Folder, size},
    mcp::{self, Asked},
};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::post,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::{Arc, Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc;

const MAX_TEXT: usize = 60_000;
/// The biggest file the board takes, and the most it holds at once (it keeps them in memory).
const MAX_FILE: usize = 32_000_000;
const MAX_FILES: usize = 512_000_000;

/// A file longer than this, in bytes, is shown with a word on saving it instead: it is a good part of a small context.
const LONG_FILE: usize = 6_000;
const ACTIVITY_KEPT: usize = 60;
/// An answer to board_read up to this size, in bytes, reaches the model whole.
const SURELY_READ: usize = 10_000;

pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// An agent as the board and the app see it.
#[derive(Clone, Debug, Serialize, Default)]
pub struct AgentInfo {
    /// What Shannon knows it by, for as long as the swarm runs (its session, its files, who a message is from).
    pub name: String,
    /// What everyone calls it, which the person can change at any time.
    pub called: String,
    /// Its place in the team, as the person set it up.
    pub seat: usize,
    pub role: String,
    pub machine: String,
    pub model: String,
    /// starting, idle, working, recovering (it went down and is being brought back), stalled, down, error, stopped
    pub status: String,
    /// When that began (seconds since the epoch).
    pub since: f64,
    pub detail: String,
    /// What went wrong, in full: the end of its model server's log, say. For the person, never told to the models.
    pub why: String,
    /// What the person can do about it, when that is more than trying again: `sign-in` (its computer wants a password)
    /// or `setup` (nobody has said how its model server is started). Empty otherwise.
    pub needs: String,
    /// The prompt's size at the agent's last model call, and its context window (0 when unknown).
    pub context_used: u64,
    pub context_max: u64,
    /// Whether it can open web pages (its Betty found a browser), once it has said which tools it has.
    pub pages: Option<bool>,
    /// Whether a message reaches it between two steps of its work. With an older Betty it waits for the turn to end.
    pub hears_at_work: bool,
    /// When the agent last showed a sign of life (seconds since the epoch).
    pub last_heard: f64,
    /// A question it asked and is waiting on, with who it was put to.
    pub question: Option<Question>,
    /// Session id for the app (its transcript is shown like any session's).
    pub session: String,
    /// Where it runs and with which profile, for the app (never told to the models): its computer's SSH destination,
    /// empty for this one.
    pub host: String,
    pub profile: String,
}

impl AgentInfo {
    pub fn title(&self) -> &str {
        if self.called.is_empty() {
            &self.name
        } else {
            &self.called
        }
    }
}

/// A name as names are compared: its letters and digits, in lower case. "Big Red", "big-red" and "@BigRed" are one.
pub fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Words that mean something else on the board, so nobody can be called them.
const TAKEN: [&str; 7] = [
    "all", "everyone", "person", "you", "me", "board", "theboard",
];

/// Whether an agent can be called this: a short name on one line, with a letter or digit in it.
pub fn good_name(name: &str) -> Result<(), String> {
    let odd = |c: char| !(c.is_alphanumeric() || " -_.'’".contains(c));
    if name.trim() != name || plain(name).is_empty() || name.chars().count() > 32 {
        return Err("A name has 1 to 32 letters, digits and spaces.".into());
    }
    if let Some(c) = name.chars().find(|c| odd(*c)) {
        return Err(format!("A name can’t have {c:?} in it."));
    }
    if TAKEN.contains(&plain(name).as_str()) {
        return Err(format!(
            "“{name}” means something else on the board. Pick another name."
        ));
    }
    Ok(())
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
    /// message, system (the board's own notes on agents' health), note (its word to the person on anything else), question, answer, task (a piece of work given out,
    /// or word that one is done or blocked)
    pub kind: String,
    /// The task a `task` message is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<u64>,
    /// The agents who have read it.
    pub read: Vec<String>,
}

/// One piece of work on the team's shared list.
#[derive(Clone, Debug, Serialize)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub detail: String,
    /// Who does it, and who gave it.
    pub owner: String,
    pub by: String,
    /// todo, doing, done, blocked
    pub status: String,
    /// What its owner last said about it.
    pub note: String,
    pub ts: f64,
    pub updated: f64,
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
    content: Bytes,
}

impl FileEntry {
    /// What the app shows of it before it is opened.
    fn about(&self, name: &str) -> Value {
        json!({"name": name, "by": self.by, "ts": self.ts, "size": self.content.len(), "text": as_text(&self.content).is_some()})
    }
}

/// A file as text, when it is text. Anything else (sound, pictures, archives) moves the same way but isn't shown.
pub fn as_text(content: &[u8]) -> Option<&str> {
    std::str::from_utf8(content)
        .ok()
        .filter(|t| !t.contains('\0'))
}

/// The first `max` bytes of a text, or a little less so as not to cut a character in two.
pub fn beginning(text: &str, max: usize) -> &str {
    let mut end = max.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// How big a file is, in the words that help whoever may read it.
fn measure(content: &[u8]) -> String {
    match as_text(content) {
        Some(t) => format!("{} characters", t.chars().count()),
        None => format!("{}, not text", size(content.len())),
    }
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    /// What the person wants to be called; empty when they haven't said.
    person: String,
    /// Names agents had before (as `plain` has them), which still find them.
    was: HashMap<String, String>,
    agents: BTreeMap<String, AgentInfo>,
    keys: HashMap<String, String>,
    messages: Vec<Message>,
    tasks: Vec<Task>,
    files: BTreeMap<String, FileEntry>,
    activity: HashMap<String, VecDeque<Activity>>,
}

impl Inner {
    /// What to call an agent, the person or the board when talking to a model.
    fn called(&self, id: &str) -> String {
        match id {
            "person" if !self.person.is_empty() => self.person.clone(),
            _ => self
                .agents
                .get(id)
                .map_or(id.to_string(), |a| a.title().to_string()),
        }
    }

    /// Who a model means by a name it wrote: an agent's id, "person" or "all".
    fn who(&self, written: &str) -> Option<String> {
        let name = plain(written);
        if name.is_empty() {
            return None;
        }
        if let Some(a) = self.agents.values().find(|a| plain(a.title()) == name) {
            return Some(a.name.clone());
        }
        if name == "person" || name == plain(&self.person) {
            return Some("person".into());
        }
        if name == "all" || name == "everyone" {
            return Some("all".into());
        }
        self.was
            .get(&name)
            .cloned()
            .or_else(|| self.agents.keys().find(|id| plain(id) == name).cloned())
    }

    fn team(&self) -> String {
        let names: Vec<&str> = self.agents.values().map(AgentInfo::title).collect();
        names.join(", ")
    }
}

/// Where the board's and the swarm's events go: the app's window (`swarm`, `betty-event`), or a test's output.
pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// The folder an agent works in, by its id.
pub type Folders = Arc<dyn Fn(&str) -> Option<Folder> + Send + Sync>;

pub struct Board {
    inner: Mutex<Inner>,
    emit: Emit,
    /// Every new message, for the swarm runner to deliver.
    deliver: mpsc::UnboundedSender<Message>,
    /// Where the agents work, for handing files over straight from folder to folder.
    folders: OnceLock<Folders>,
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
            folders: OnceLock::new(),
        })
    }

    /// Say where the agents work.
    pub fn with_folders(&self, folders: Folders) {
        let _ = self.folders.set(folders);
    }

    fn folder(&self, agent: &str) -> Result<Folder, String> {
        self.folders
            .get()
            .and_then(|f| f(agent))
            .ok_or_else(|| "Your folder can't be reached from the board.".into())
    }

    fn emit(&self, event: Value) {
        (self.emit)("swarm", event);
    }

    /// Put an agent on the board, with the secret its MCP address carries.
    pub fn add_agent(&self, mut info: AgentInfo, key: String) {
        info.since = now();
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
        let was = a.status.clone();
        change(a);
        if a.status != was {
            a.since = now();
        }
        let info = a.clone();
        drop(g);
        self.emit(json!({"type": "agent", "agent": info}));
        Some(info)
    }

    /// What to call an agent, the person or the board when talking to a model.
    pub fn called(&self, id: &str) -> String {
        self.inner.lock().unwrap().called(id)
    }

    /// Who is meant by a name: an agent's id, "person" or "all".
    pub fn who(&self, written: &str) -> Option<String> {
        self.inner.lock().unwrap().who(written)
    }

    /// Call an agent (by its id), or the person ("person"), something else from now on. Returns the old name.
    pub fn rename(&self, id: &str, called: &str) -> Result<String, String> {
        let called = called.trim();
        let mut g = self.inner.lock().unwrap();
        let old = g.called(id);
        if id == "person" {
            g.person = called.into();
            return Ok(old);
        }
        good_name(called)?;
        if !g.agents.contains_key(id) {
            return Err("That agent isn’t on the board.".into());
        }
        let key = plain(called);
        if key == plain(&g.person) {
            return Err(format!("{called} is what you’re called."));
        }
        if g.agents
            .values()
            .any(|a| a.name != id && plain(a.title()) == key)
        {
            return Err(format!("Another agent is called {called}."));
        }
        g.was.remove(&key);
        g.was.insert(plain(&old), id.into());
        let a = g.agents.get_mut(id).unwrap();
        a.called = called.into();
        let info = a.clone();
        drop(g);
        self.emit(json!({"type": "agent", "agent": info}));
        Ok(old)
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
        self.post_about(from, to, text, kind, None)
    }

    fn post_about(
        &self,
        from: &str,
        to: &str,
        text: &str,
        kind: &str,
        task: Option<u64>,
    ) -> Message {
        let mut g = self.inner.lock().unwrap();
        let m = Message {
            id: g.next_id,
            ts: now(),
            from: from.into(),
            to: to.into(),
            text: text.chars().take(MAX_TEXT).collect(),
            kind: kind.into(),
            task,
            read: Vec::new(),
        };
        g.next_id += 1;
        g.messages.push(m.clone());
        drop(g);
        self.emit(json!({"type": "message", "message": m}));
        let _ = self.deliver.send(m.clone());
        m
    }

    /// An agent has read these messages. The app is sent them again, to show which ones still wait to be read.
    pub fn has_read(&self, agent: &str, ids: &[u64]) {
        let mut g = self.inner.lock().unwrap();
        let mut news = Vec::new();
        for m in g.messages.iter_mut().filter(|m| ids.contains(&m.id)) {
            if m.from != agent && !m.read.iter().any(|r| r == agent) {
                m.read.push(agent.into());
                news.push(m.clone());
            }
        }
        drop(g);
        for m in news {
            self.emit(json!({"type": "message", "message": m}));
        }
    }

    pub fn was_read(&self, agent: &str, id: u64) -> bool {
        let g = self.inner.lock().unwrap();
        g.messages
            .iter()
            .any(|m| m.id == id && m.read.iter().any(|r| r == agent))
    }

    /// When an agent will read what was just put on the board for it, for whoever put it there. Empty when that is now.
    fn when_read(&self, from: &str, to: &str) -> String {
        let g = self.inner.lock().unwrap();
        let Some(a) = g.agents.get(to) else {
            return String::new();
        };
        // It is waiting for just this.
        if a.question.as_ref().is_some_and(|q| q.to == from) {
            return String::new();
        }
        let when = match a.status.as_str() {
            "working" if a.hears_at_work => {
                "is at work, and reads this as soon as its current step is done"
            }
            "working" => "is at work, and reads this when its turn ends",
            "starting" | "recovering" => "reads this when it is ready",
            "stalled" | "down" | "error" => {
                return format!(
                    " {} is {}, and reads this only if it comes back.",
                    a.title(),
                    a.status
                );
            }
            _ => return String::new(),
        };
        format!(" {} {when}.", a.title())
    }

    /// Give an agent a piece of work: it goes on the shared list, and to the agent as a message (unless it's giving
    /// the piece to itself, which it is already doing).
    fn assign(&self, by: &str, owner: &str, title: &str, detail: &str) -> Task {
        let own = by == owner;
        let task = {
            let mut g = self.inner.lock().unwrap();
            let t = Task {
                id: g.tasks.last().map_or(1, |t| t.id + 1),
                title: title.chars().take(160).collect(),
                detail: detail.chars().take(MAX_TEXT).collect(),
                owner: owner.into(),
                by: by.into(),
                status: if own { "doing" } else { "todo" }.into(),
                note: String::new(),
                ts: now(),
                updated: now(),
            };
            g.tasks.push(t.clone());
            t
        };
        self.emit(json!({"type": "task", "task": task}));
        if !own {
            let id = task.id;
            let mut text = format!("Task {id}: {}", task.title);
            if !task.detail.trim().is_empty() {
                text.push_str(&format!("\n\n{}", task.detail));
            }
            self.post_about(by, owner, &text, "task", Some(id));
        }
        task
    }

    /// Move a task on, and tell the app. None when there is no such task.
    pub fn move_task(&self, id: u64, status: &str, note: Option<&str>) -> Option<Task> {
        let mut g = self.inner.lock().unwrap();
        let t = g.tasks.iter_mut().find(|t| t.id == id)?;
        t.status = status.into();
        if let Some(n) = note {
            t.note = n.chars().take(4000).collect();
        }
        t.updated = now();
        let t = t.clone();
        drop(g);
        self.emit(json!({"type": "task", "task": t}));
        Some(t)
    }

    pub fn task(&self, id: u64) -> Option<Task> {
        self.inner
            .lock()
            .unwrap()
            .tasks
            .iter()
            .find(|t| t.id == id)
            .cloned()
    }

    /// The tasks an agent has that aren't finished.
    pub fn open_tasks(&self, owner: &str) -> Vec<Task> {
        self.inner
            .lock()
            .unwrap()
            .tasks
            .iter()
            .filter(|t| t.owner == owner && t.status != "done")
            .cloned()
            .collect()
    }

    /// Everything, for an app window that opens while the swarm runs.
    pub fn snapshot(&self) -> Value {
        let g = self.inner.lock().unwrap();
        json!({
            "agents": g.agents.values().collect::<Vec<_>>(),
            "messages": g.messages,
            "tasks": g.tasks,
            "files": g.files.iter().map(|(n, f)| f.about(n)).collect::<Vec<_>>(),
            "activity": g.activity.iter().map(|(a, feed)| (a.clone(), feed.iter().collect::<Vec<_>>())).collect::<BTreeMap<_, _>>(),
        })
    }

    pub fn file(&self, name: &str) -> Option<Bytes> {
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
        let pages = if a.pages == Some(false) {
            ", can't open web pages (no browser there)"
        } else {
            ""
        };
        format!(
            "- {}{}: {} on {}, model {}; {}{detail}{ctx}{heard}{pages}",
            a.title(),
            if a.name == me { " (you)" } else { "" },
            a.role,
            a.machine,
            a.model,
            a.status
        )
    }

    /// A tool call that moves a file between the board and the agent's folder; None for every other call.
    async fn move_file(&self, agent: &str, name: &str, args: &Value) -> Option<(String, bool)> {
        let s = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").trim();
        let done = match name {
            "board_put_file" if !s("path").is_empty() => {
                self.put_from(agent, s("path"), s("name")).await
            }
            "board_get_file" if !s("save_as").is_empty() => {
                self.save_to(agent, s("name"), s("save_as")).await
            }
            _ => return None,
        };
        Some(match done {
            Ok(said) => (said, false),
            Err(why) => (why, true),
        })
    }

    async fn put_from(&self, agent: &str, path: &str, name: &str) -> Result<String, String> {
        let (content, path) = self.folder(agent)?.read(path, MAX_FILE).await?;
        let name = match name {
            "" => path.rsplit('/').next().unwrap_or(&path),
            n => n,
        };
        self.put(agent, name, content.into())
    }

    /// Put a file on the board, in place of one of the same name.
    fn put(&self, agent: &str, name: &str, content: Bytes) -> Result<String, String> {
        if name.is_empty()
            || name.len() > 200
            || name.starts_with('/')
            || name.split('/').any(|p| p == "..")
        {
            return Err("Give a plain relative file name, such as \"parser.py\".".into());
        }
        if content.len() > MAX_FILE {
            return Err(format!(
                "The file is too big for the board ({}; at most {}).",
                size(content.len()),
                size(MAX_FILE)
            ));
        }
        let said = format!("Put {name} on the board ({}).", measure(&content));
        let entry = FileEntry {
            by: agent.into(),
            ts: now(),
            content,
        };
        let about = entry.about(name);
        {
            let mut g = self.inner.lock().unwrap();
            let others = g.files.iter().filter(|(n, _)| *n != name);
            let held: usize = others.map(|(_, f)| f.content.len()).sum();
            if held + entry.content.len() > MAX_FILES {
                return Err(format!(
                    "The board is full: its files come to {} of {}. Put smaller files, or replace ones that are done \
                     with (same name).",
                    size(held),
                    size(MAX_FILES)
                ));
            }
            g.files.insert(name.into(), entry);
        }
        self.emit(json!({"type": "file", "file": about}));
        Ok(said)
    }

    async fn save_to(&self, agent: &str, name: &str, save_as: &str) -> Result<String, String> {
        let Some(content) = self.file(name) else {
            // The usual answer, which lists the files there are.
            return Err(self.call(agent, "board_get_file", &json!({"name": name})).0);
        };
        let (path, replaced) = self.folder(agent)?.write(save_as, &content).await?;
        Ok(format!(
            "Saved {name} in your folder as {path}, whole ({}){}.{}",
            match as_text(&content) {
                Some(t) => format!(
                    "{} characters, {} lines",
                    t.chars().count(),
                    t.lines().count()
                ),
                None => size(content.len()),
            },
            if replaced {
                ", in place of the file that was there"
            } else {
                ""
            },
            if as_text(&content).is_some() {
                " It isn't shown here: read the parts you need from the file."
            } else {
                ""
            }
        ))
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
                let (who, team, person) = {
                    let g = self.inner.lock().unwrap();
                    (g.who(&to), g.team(), g.called("person"))
                };
                let Some(to) = who else {
                    return (
                        format!(
                            "No one called {to:?} on the board. Send to one of: {team}, all, {person}."
                        ),
                        true,
                    );
                };
                if to == agent {
                    return (
                        format!("That is you; send it to another agent, \"all\" or {person:?}."),
                        true,
                    );
                }
                if text.trim().is_empty() {
                    return ("The message is empty.".into(), true);
                }
                let when = self.when_read(agent, &to);
                let m = self.post(agent, &to, &text, "message");
                (
                    format!("Posted message {} to {}.{when}", m.id, self.called(&to)),
                    false,
                )
            }
            "board_assign" => {
                let (to, title) = (s("to").trim().to_string(), s("title").trim().to_string());
                if title.is_empty() {
                    return ("Give the task a short title.".into(), true);
                }
                let (who, team) = {
                    let g = self.inner.lock().unwrap();
                    (g.who(&to).filter(|w| g.agents.contains_key(w)), g.team())
                };
                let Some(to) = who else {
                    return (
                        format!("No agent called {to:?}. Give the task to one of: {team}."),
                        true,
                    );
                };
                let when = self.when_read(agent, &to);
                let t = self.assign(agent, &to, &title, &s("detail"));
                (
                    if to == agent {
                        format!("Task {} is on the list, and it's yours.", t.id)
                    } else {
                        format!(
                            "Task {} is on the list, and {} has it.{when}",
                            t.id,
                            self.called(&to)
                        )
                    },
                    false,
                )
            }
            "board_task" => {
                // A number, or a number in quotes, as some models write it.
                let id = args.get("id").and_then(|v| {
                    v.as_u64()
                        .or_else(|| v.as_str()?.trim().trim_start_matches('#').parse().ok())
                });
                let (status, note) = (s("status"), s("note"));
                let Some(t) = id.and_then(|id| self.task(id)) else {
                    return (
                        "There is no task with that number (see board_tasks).".into(),
                        true,
                    );
                };
                let status = match status.as_str() {
                    "todo" | "doing" | "done" | "blocked" => status,
                    "in_progress" => "doing".into(),
                    _ => {
                        return (
                            "`status` is one of: doing, done, blocked, todo.".into(),
                            true,
                        );
                    }
                };
                if status == "blocked" && note.trim().is_empty() {
                    return ("Say in `note` what is in the way.".into(), true);
                }
                let note = (!note.trim().is_empty()).then_some(note.trim());
                self.move_task(t.id, &status, note);
                // Finished, or stuck: whoever gave it (or has it, when someone else moved it) hears.
                if status == "done" || status == "blocked" {
                    let hears = if t.by != agent { &t.by } else { &t.owner };
                    if hears != agent {
                        self.post_about(
                            agent,
                            hears,
                            &format!(
                                "Task {} ({}) is {status}{}",
                                t.id,
                                t.title,
                                note.map_or(".".to_string(), |n| format!(":\n{n}"))
                            ),
                            "task",
                            Some(t.id),
                        );
                        return (
                            format!(
                                "Task {} is {status}, and {} knows.",
                                t.id,
                                self.called(hears)
                            ),
                            false,
                        );
                    }
                }
                (format!("Task {} is {status}.", t.id), false)
            }
            "board_tasks" => {
                let g = self.inner.lock().unwrap();
                if g.tasks.is_empty() {
                    return ("No tasks yet.".into(), false);
                }
                let lines: Vec<String> = g
                    .tasks
                    .iter()
                    .map(|t| {
                        let down = g.agents.get(&t.owner).is_some_and(|a| {
                            t.status != "done"
                                && ["down", "stalled", "error"].contains(&a.status.as_str())
                        });
                        format!(
                            "- {} [{}] {} ({}{}){}",
                            t.id,
                            t.status,
                            t.title,
                            g.called(&t.owner),
                            if down {
                                format!(", who is {}", g.agents[&t.owner].status)
                            } else {
                                String::new()
                            },
                            if t.note.is_empty() {
                                String::new()
                            } else {
                                format!(": {}", t.note.chars().take(300).collect::<String>())
                            }
                        )
                    })
                    .collect();
                (lines.join("\n"), false)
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
                            g.called(&m.from),
                            g.called(&m.to),
                            if m.kind == "system" { " (board)" } else { "" },
                            m.text
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
                // A long answer may be cut in the middle before the model sees it, so that says nothing on what it read.
                let ids: Vec<u64> = if text.len() <= SURELY_READ {
                    mine[start..].iter().map(|m| m.id).collect()
                } else {
                    Vec::new()
                };
                drop(g);
                self.has_read(agent, &ids);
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
                let written = s("agent");
                let g = self.inner.lock().unwrap();
                let who = g.who(&written).unwrap_or_default();
                let Some(a) = g.agents.get(&who) else {
                    return (
                        format!("No agent called {written:?}. There are: {}.", g.team()),
                        true,
                    );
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
                let content = s("content");
                if content.is_empty() {
                    return (
                        "Give the file's `path` in your folder, or its `content` if it isn't in a file.".into(),
                        true,
                    );
                }
                match self.put(agent, s("name").trim(), content.into()) {
                    Ok(said) => (said, false),
                    Err(why) => (why, true),
                }
            }
            "board_get_file" => match self.file(&s("name")) {
                Some(c) => {
                    let (name, save) = (s("name"), "call board_get_file with save_as");
                    let said = match as_text(&c) {
                        None => format!(
                            "{name} is {} and isn't text, so it can't be shown here. To have it in your folder, as it \
                             is, {save}.",
                            size(c.len())
                        ),
                        Some(t) if t.len() > MAX_TEXT => format!(
                            "[{name} is {} characters long; this is only its beginning. To have it whole in your \
                             folder, {save}.]\n\n{}",
                            t.chars().count(),
                            beginning(t, MAX_TEXT)
                        ),
                        Some(t) if t.len() > LONG_FILE => format!(
                            "[{name} is {} characters long. To have it whole in your folder without reading it all \
                             here, {save}.]\n\n{t}",
                            t.chars().count()
                        ),
                        Some(t) => t.to_string(),
                    };
                    (said, false)
                }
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
                            format!("- {n} ({}, from {})", measure(&f.content), g.called(&f.by))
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

/// `person`: what the person is called, "person" when they haven't said.
fn tools(person: &str) -> Value {
    let ro = json!({"readOnlyHint": true});
    json!([
        {"name": "board_post", "description": format!("Post a message on the board, for anything that isn't a task (see board_assign and board_task). `to` is an agent's name (see board_agents), \"all\" for every agent, or {person:?} for the person watching. Keep it short and concrete; put long content in a file (board_put_file) and name the file."),
         "inputSchema": {"type": "object", "properties": {"to": {"type": "string", "description": format!("An agent's name, \"all\", or {person:?}.")}, "text": {"type": "string", "description": "The message."}}, "required": ["to", "text"]}},
        {"name": "board_assign", "description": "Give an agent (or yourself) one piece of work. It goes on the team's shared task list, and the agent is woken with it.",
         "inputSchema": {"type": "object", "properties": {"to": {"type": "string", "description": "The agent's name."}, "title": {"type": "string", "description": "The piece in a few words."}, "detail": {"type": "string", "description": "Everything they need: what to make, file names, names and signatures other pieces will call, how to check it."}}, "required": ["to", "title"]}},
        {"name": "board_task", "description": "Move a task on the shared list: doing, done or blocked, with a short note. `done` and `blocked` also tell whoever gave you the task, so there is no need to post as well.",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "integer", "description": "The task's number."}, "status": {"type": "string", "enum": ["doing", "done", "blocked"]}, "note": {"type": "string", "description": "For done: what you made, the board files, how you checked it. For blocked: what is in the way."}}, "required": ["id", "status"]}},
        {"name": "board_tasks", "description": "The team's shared task list: each task's number, status, owner and last note.",
         "inputSchema": {"type": "object", "properties": {}}, "annotations": ro},
        {"name": "board_read", "description": "Read the board's recent messages: those sent to you or to everyone, and those you sent, oldest first. `since` (a message id) returns only newer ones.",
         "inputSchema": {"type": "object", "properties": {"since": {"type": "integer"}, "limit": {"type": "integer", "description": "At most this many (default 30)."}}}, "annotations": ro},
        {"name": "board_agents", "description": "List the agents on the board and how each is doing: role, machine, model, status (idle, working, starting, recovering, stalled, down or error; one that is starting or recovering gets its messages when it is ready), how full its context is, and when it was last heard from.",
         "inputSchema": {"type": "object", "properties": {}}, "annotations": ro},
        {"name": "board_watch", "description": "See what one agent has been doing lately: its status, how full its context is, and its recent tool calls, replies and errors. Use it to check on an agent before waiting for it.",
         "inputSchema": {"type": "object", "properties": {"agent": {"type": "string"}, "limit": {"type": "integer", "description": "How many recent entries (default 15)."}}, "required": ["agent"]}, "annotations": ro},
        {"name": "board_put_file", "description": "Put a file on the board for the other agents (it replaces a file of the same name). Any kind of file goes, up to 32 MB: code, pictures, sound, archives. Give the `path` of a file in your folder and it is sent as it is, byte for byte: don't write it out again or turn it into text. Then tell whoever needs it.",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string", "description": "The file in your folder, such as \"src/parser.py\"."}, "name": {"type": "string", "description": "What to call it on the board, if not its own file name."}, "content": {"type": "string", "description": "Instead of `path`, for short text that isn't in a file (then give a name)."}}}},
        {"name": "board_get_file", "description": "Get a file from the board. With `save_as` it goes straight into your folder, whole, however long it is, and isn't shown to you: use that for anything you will run or build on, and for files that aren't text. Without it, the file's text is shown.",
         "inputSchema": {"type": "object", "properties": {"name": {"type": "string", "description": "The file's name on the board."}, "save_as": {"type": "string", "description": "Where to save it in your folder, such as \"src/parser.py\"."}}, "required": ["name"]}},
        {"name": "board_files", "description": "List the files on the board, with who put each one there.",
         "inputSchema": {"type": "object", "properties": {}}, "annotations": ro},
    ])
}

/// Answer one JSON-RPC message from an agent's MCP client; None for a notification.
async fn answer(board: &Board, agent: &str, msg: &Value) -> Option<Value> {
    match mcp::read(msg, "board", || tools(&board.called("person"))) {
        Asked::Nothing => None,
        Asked::Reply(v) => Some(v),
        Asked::Call { id, name, args } => {
            let (text, is_error) = match board.move_file(agent, &name, &args).await {
                Some(moved) => moved,
                None => board.call(agent, &name, &args),
            };
            board.activity(
                agent,
                "board",
                &format!("{name}: {}", text.chars().take(200).collect::<String>()),
            );
            Some(mcp::result(id, &text, is_error))
        }
    }
}

async fn endpoint(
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
        let mut out = Vec::new();
        for m in batch {
            out.extend(answer(&board, &agent, m).await);
        }
        return if out.is_empty() {
            StatusCode::ACCEPTED.into_response()
        } else {
            Json(Value::Array(out)).into_response()
        };
    }
    match answer(&board, &agent, &body).await {
        Some(v) => Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

/// Serve the board's MCP endpoint on 127.0.0.1 at a free port; returns the port.
pub async fn serve(board: Arc<Board>) -> Result<(u16, tokio::sync::oneshot::Sender<()>), String> {
    let app = Router::new()
        .route("/mcp/{key}", post(endpoint))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> (Arc<Board>, mpsc::UnboundedReceiver<Message>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let b = Board::new(Arc::new(|_: &str, _: Value| {}), tx);
        for (name, role) in [("lead", "coordinator"), ("one", "worker")] {
            b.add_agent(
                AgentInfo {
                    name: name.into(),
                    role: role.into(),
                    status: "idle".into(),
                    ..Default::default()
                },
                format!("key-{name}"),
            );
        }
        (b, rx)
    }

    #[test]
    fn a_task_goes_out_and_comes_back() {
        let (b, mut rx) = board();
        let (said, bad) = b.call(
            "lead",
            "board_assign",
            &json!({"to": "one", "title": "Write units.py", "detail": "convert(v, a, b)"}),
        );
        assert!(!bad, "{said}");
        let m = rx.try_recv().unwrap();
        assert_eq!(
            (m.to.as_str(), m.kind.as_str(), m.task),
            ("one", "task", Some(1))
        );
        assert!(
            m.text.starts_with("Task 1: Write units.py") && m.text.contains("convert(v, a, b)")
        );
        assert_eq!(b.task(1).unwrap().status, "todo");

        let (said, bad) = b.call(
            "one",
            "board_task",
            &json!({"id": "1", "status": "done", "note": "units.py is on the board; 9 tests pass"}),
        );
        assert!(!bad, "{said}");
        let m = rx.try_recv().unwrap();
        assert_eq!((m.from.as_str(), m.to.as_str()), ("one", "lead"));
        assert!(m.text.contains("9 tests pass"));
        assert!(b.open_tasks("one").is_empty());
        assert!(
            b.call("lead", "board_tasks", &json!({}))
                .0
                .contains("1 [done] Write units.py (one)")
        );
    }

    #[tokio::test]
    async fn files_go_from_folder_to_folder_without_being_shown() {
        let (b, _rx) = board();
        let base = std::env::temp_dir().join(format!("shannon-board-{}", uuid::Uuid::new_v4()));
        for who in ["lead", "one"] {
            std::fs::create_dir_all(base.join(who)).unwrap();
        }
        let at = base.clone();
        b.with_folders(Arc::new(move |id: &str| {
            Some(Folder {
                host: None,
                dir: at.join(id).display().to_string(),
            })
        }));
        let code = "function draw() { return 1 }\n".repeat(900);
        std::fs::write(base.join("one/art.js"), &code).unwrap();
        let call = async |who: &str, tool: &str, args: Value| {
            let msg = json!({"id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
            let v = answer(&b, who, &msg).await.unwrap();
            (
                v.pointer("/result/content/0/text")
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string(),
                v.pointer("/result/isError").unwrap().as_bool().unwrap(),
            )
        };
        let (said, bad) = call("one", "board_put_file", json!({"path": "art.js"})).await;
        assert!(!bad && said.starts_with("Put art.js"), "{said}");
        let (said, bad) = call(
            "lead",
            "board_get_file",
            json!({"name": "art.js", "save_as": "game/art.js"}),
        )
        .await;
        assert!(
            !bad && said.len() < 300 && said.contains("900 lines"),
            "{said}"
        );
        assert_eq!(
            std::fs::read_to_string(base.join("lead/game/art.js")).unwrap(),
            code
        );
        // Shown, a long file comes with a word on saving it.
        let (said, _) = call("lead", "board_get_file", json!({"name": "art.js"})).await;
        assert!(said.contains("save_as") && said.ends_with(&code));
        // A file that isn't text goes the same way, every byte of it, and is never put in front of a model.
        let mut song = b"RIFF\x24\x75\x0d\x00WAVEfmt ".to_vec();
        song.extend((0..882_000u32).map(|i| (i * 31 + i / 300) as u8));
        std::fs::create_dir(base.join("one/high")).unwrap();
        std::fs::write(base.join("one/high/song.wav"), &song).unwrap();
        let put = json!({"path": "high/song.wav", "name": "high/song.wav"});
        let (said, bad) = call("one", "board_put_file", put).await;
        assert!(!bad && said.contains("882 KB"), "{said}");
        let (said, bad) = call("lead", "board_get_file", json!({"name": "high/song.wav"})).await;
        assert!(
            !bad && said.len() < 300 && said.contains("save_as"),
            "{said}"
        );
        let get = json!({"name": "high/song.wav", "save_as": "high/song.wav"});
        let (said, bad) = call("lead", "board_get_file", get).await;
        assert!(!bad && said.contains("882 KB"), "{said}");
        assert!(std::fs::read(base.join("lead/high/song.wav")).unwrap() == song);
        let (said, _) = call("lead", "board_files", json!({})).await;
        assert!(said.contains("- high/song.wav (882 KB, not text"), "{said}");
        // Nor is all of a text that would fill a context.
        std::fs::write(base.join("one/log.txt"), "é".repeat(MAX_TEXT)).unwrap();
        call("one", "board_put_file", json!({"path": "log.txt"})).await;
        let (said, _) = call("lead", "board_get_file", json!({"name": "log.txt"})).await;
        assert!(said.len() < MAX_TEXT + 300 && said.contains("only its beginning"));
        // Mistakes say what to do.
        let (said, bad) = call("one", "board_put_file", json!({"name": "x.js"})).await;
        assert!(bad && said.contains("`path`"), "{said}");
        let (said, bad) = call(
            "lead",
            "board_get_file",
            json!({"name": "nope.js", "save_as": "nope.js"}),
        )
        .await;
        assert!(bad && said.contains("art.js"), "{said}");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_task_for_oneself_wakes_nobody() {
        let (b, mut rx) = board();
        assert!(
            !b.call(
                "lead",
                "board_assign",
                &json!({"to": "lead", "title": "Put it together"})
            )
            .1
        );
        assert_eq!(b.task(1).unwrap().status, "doing");
        assert!(
            !b.call("lead", "board_task", &json!({"id": 1, "status": "done"}))
                .1
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn mistakes_are_explained() {
        let (b, _rx) = board();
        assert!(
            b.call(
                "lead",
                "board_assign",
                &json!({"to": "nobody", "title": "x"})
            )
            .0
            .contains("lead, one")
        );
        assert!(
            b.call("one", "board_task", &json!({"id": 9, "status": "done"}))
                .1
        );
        b.call("lead", "board_assign", &json!({"to": "one", "title": "x"}));
        assert!(
            b.call("one", "board_task", &json!({"id": 1, "status": "blocked"}))
                .0
                .contains("in the way")
        );
        assert!(
            b.call("one", "board_task", &json!({"id": 1, "status": "finished"}))
                .1
        );
    }

    #[test]
    fn the_team_is_told_who_can_not_open_web_pages() {
        let (b, _rx) = board();
        let line = |b: &Board| b.call("lead", "board_agents", &json!({})).0;
        // Not before it has said which tools it has.
        assert!(!line(&b).contains("web pages"));
        b.update("one", |a| a.pages = Some(false));
        let said = line(&b);
        let one = said.lines().find(|l| l.contains("can't open web pages"));
        assert!(
            one.is_some_and(|l| l.starts_with("- one: worker")),
            "{said}"
        );
        b.update("one", |a| a.pages = Some(true));
        assert!(!line(&b).contains("web pages"));
    }

    #[test]
    fn a_renamed_agent_answers_to_both_names() {
        let (b, mut rx) = board();
        assert_eq!(b.rename("one", "Big Red").unwrap(), "one");
        for to in ["Big Red", "big-red", "@BigRed", "one"] {
            let (said, bad) = b.call("lead", "board_post", &json!({"to": to, "text": "hello"}));
            assert!(!bad && said.ends_with("to Big Red."), "{to}: {said}");
            assert_eq!(rx.try_recv().unwrap().to, "one");
        }
        assert!(
            b.call("lead", "board_agents", &json!({}))
                .0
                .contains("- Big Red: worker")
        );
        let (said, bad) = b.call(
            "lead",
            "board_assign",
            &json!({"to": "big red", "title": "x"}),
        );
        assert!(!bad && said.contains("Big Red has it"), "{said}");
        // Names that would be mistaken for someone else's.
        b.rename("person", "Sam").unwrap();
        for bad in ["LEAD", "sam", "all", "The board", "", "a\nb", "\u{1F916}"] {
            assert!(b.rename("one", bad).is_err(), "{bad:?}");
        }
        // Another agent may take a name that's been given up, and is found by it.
        b.rename("lead", "one").unwrap();
        assert_eq!(b.who("one").as_deref(), Some("lead"));
        assert_eq!(b.who("Big Red").as_deref(), Some("one"));
    }

    #[test]
    fn the_person_goes_by_their_name() {
        let (b, mut rx) = board();
        b.rename("person", "Sam").unwrap();
        for to in ["person", "sam", "Sam"] {
            let (said, bad) = b.call("lead", "board_post", &json!({"to": to, "text": "done"}));
            assert!(!bad && said.ends_with("to Sam."), "{said}");
            assert_eq!(rx.try_recv().unwrap().to, "person");
        }
        assert!(tools(&b.called("person")).to_string().contains("Sam"));
        assert!(
            !b.call("one", "board_post", &json!({"to": "x", "text": "y"}))
                .0
                .contains("person")
        );
    }

    #[test]
    fn a_down_owner_shows_on_the_list() {
        let (b, _rx) = board();
        b.call("lead", "board_assign", &json!({"to": "one", "title": "x"}));
        b.update("one", |a| a.status = "down".into());
        assert!(
            b.call("lead", "board_tasks", &json!({}))
                .0
                .contains("(one, who is down)")
        );
    }

    #[test]
    fn a_sender_hears_when_its_message_will_be_read() {
        let (b, _rx) = board();
        let post = |status: &str, hears: bool| {
            b.update("one", |a| {
                a.status = status.into();
                a.hears_at_work = hears;
            });
            b.call(
                "lead",
                "board_post",
                &json!({"to": "one", "text": "deliver now"}),
            )
            .0
        };
        assert!(!post("idle", true).contains("reads this"));
        assert!(post("working", true).ends_with("reads this as soon as its current step is done."));
        assert!(post("working", false).ends_with("reads this when its turn ends."));
        assert!(post("down", true).ends_with("is down, and reads this only if it comes back."));
    }

    #[test]
    fn what_was_read_on_the_board_is_known_to_be_read() {
        let (b, _rx) = board();
        let m = b.post("lead", "one", "deliver now", "message");
        assert!(!b.was_read("one", m.id));
        b.call("one", "board_read", &json!({}));
        assert!(b.was_read("one", m.id) && !b.was_read("lead", m.id));
        // One that may have been cut on its way to the model doesn't count.
        let long = b.post("lead", "one", &"x".repeat(SURELY_READ), "message");
        b.call("one", "board_read", &json!({}));
        assert!(!b.was_read("one", long.id));
    }
}
