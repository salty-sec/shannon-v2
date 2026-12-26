//! The swarm's message board: who is on it and how each is doing, the messages between agents (and the person), and
//! files they hand each other. The agents use it as MCP tools (an HTTP endpoint on 127.0.0.1, one secret address per
//! agent); the app sees every change as an event, and the swarm runner (swarm.rs) delivers messages to the agents.
//! The team's shared task list is in list.rs.

mod list;

pub use list::{Change, New, Task};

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
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    sync::{Arc, Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Notify, mpsc};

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

/// How fast an agent has been lately, as its model server measured it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pace {
    /// Tokens written in a second.
    pub writes: f64,
    /// Seconds from asking the model for a step of the work until it is written.
    pub step: f64,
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
    /// How fast it is; None until it has worked.
    pub pace: Option<Pace>,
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

    /// Nobody should wait for it.
    fn is_unwell(&self) -> bool {
        ["down", "stalled", "error"].contains(&self.status.as_str())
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

/// What models write for "whoever is free" when they give out a task.
const ANYONE: [&str; 8] = [
    "anyone", "any", "anybody", "open", "free", "whoever", "nobody", "none",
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
    /// message, system (the board's own notes on agents' health), note (its word to the person on anything else),
    /// question, answer, task (a piece of work given out, or word that one is done or blocked)
    pub kind: String,
    /// The task a `task` message is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<u64>,
    /// The agents who have read it.
    pub read: Vec<String>,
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
    /// Who has had this version: whoever put it there, and those who got it whole.
    seen: BTreeSet<String>,
}

impl FileEntry {
    /// What the app shows of it before it is opened.
    fn about(&self, name: &str) -> Value {
        json!({"name": name, "by": self.by, "ts": self.ts, "size": self.content.len(), "text": as_text(&self.content).is_some()})
    }
}

/// How long ago that was, for a model.
/// The tools that show how things stand.
const LOOKS: [&str; 4] = ["board_read", "board_tasks", "board_agents", "board_watch"];

/// Goes with what they show while all an agent can do is wait. A small model looks again and again otherwise, whatever it
/// was told at the beginning, and doesn't know what ending a turn comes down to.
const ONLY_WAITS: &str = "\n\n(You have no task to go on with now. If you are only waiting for the others, say so in your reply \
                          and call no tool. That ends your turn, and you are woken as soon as something comes for you.)";

fn since(ts: f64) -> String {
    match now() - ts {
        s if s < 90.0 => format!("{s:.0} s"),
        s => format!("{:.0} min", s / 60.0),
    }
}

/// Where to save somebody else's version of a file, next to one's own.
fn beside(name: &str, by: &str) -> String {
    match name.rsplit_once('/') {
        Some((folder, file)) => format!("{folder}/{by}-{file}"),
        None => format!("{by}-{name}"),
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
    /// The open tasks each agent has been pointed to. It is asked about each of them once.
    offered: HashMap<String, BTreeSet<u64>>,
    /// The first message that wasn't there yet when each agent last did something here, other than look.
    acted: HashMap<String, u64>,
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
    /// The task list changed: somebody who is free may have something to do now.
    pub changed: Notify,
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
            changed: Notify::new(),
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

    /// Whom a model means to give a task to; empty for whoever is free.
    fn owner(&self, to: &str) -> Result<String, String> {
        let g = self.inner.lock().unwrap();
        match g.who(to).filter(|w| g.agents.contains_key(w)) {
            Some(w) => Ok(w),
            None if to.trim().is_empty() || ANYONE.contains(&plain(to).as_str()) => {
                Ok(String::new())
            }
            None => Err(format!(
                "No agent called {:?}. Give the task to one of: {}. Or to \"anyone\": then it is open, for whoever is \
                 free first.",
                to.trim(),
                g.team()
            )),
        }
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
        let heard = if a.last_heard == 0.0 {
            String::new()
        } else {
            format!(", last heard {} ago", since(a.last_heard))
        };
        let detail = if a.detail.is_empty() {
            String::new()
        } else {
            format!(" ({})", a.detail)
        };
        let pace = a.pace.map_or(", speed not known yet".into(), |p| {
            format!(
                ", writes about {:.0} tokens/s, {:.0} s for a step of its work",
                p.writes, p.step
            )
        });
        let pages = if a.pages == Some(false) {
            ", can't open web pages (no browser there)"
        } else {
            ""
        };
        format!(
            "- {}{}: {} on {}, model {}; {}{detail}{pace}{ctx}{heard}{pages}",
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

    /// An agent has that version of a file now, whole. Somebody may have put a newer one there meanwhile.
    fn has_seen(&self, agent: &str, name: &str, content: &Bytes) {
        let mut g = self.inner.lock().unwrap();
        if let Some(f) = g.files.get_mut(name).filter(|f| f.content == *content) {
            f.seen.insert(agent.into());
        }
    }

    /// Put a file on the board, in place of one of the same name that the agent has seen.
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
            seen: BTreeSet::from([agent.into()]),
        };
        let about = entry.about(name);
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(there) = g.files.get_mut(name) {
                // The same once more is nothing new for the others.
                if there.content == entry.content {
                    there.seen.insert(agent.into());
                    return Ok(said);
                }
                // An agent that hears of a change only after its step, or that goes on from an older copy, would wipe
                // out what somebody else has done since, and neither of them would know.
                if !there.seen.contains(agent) {
                    let by = there.by.clone();
                    return Err(format!(
                        "Not put on the board: the {name} there is from {}, and you haven’t seen it yet. Fetch it beside \
                         yours first (board_get_file with save_as \"{}\"), compare the two, and put on the board what is \
                         right. If yours is something else, give it another name (`name`).",
                        g.called(&by),
                        beside(name, &by)
                    ));
                }
            }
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
        self.has_seen(agent, name, &content);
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
        let looks = LOOKS.contains(&name);
        if !looks {
            let mut g = self.inner.lock().unwrap();
            let next = g.next_id;
            g.acted.insert(agent.into(), next);
        }
        let (mut text, wrong) = self.answer(agent, name, args);
        if looks && !wrong && self.only_waits(agent) {
            text.push_str(ONLY_WAITS);
        }
        (text, wrong)
    }

    fn answer(&self, agent: &str, name: &str, args: &Value) -> (String, bool) {
        let s = |k: &str| list::text(args.get(k));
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
                // It has no `id`: a model that gives one means a task that is there.
                if s("title").trim().is_empty()
                    && let Some(id) = list::task_number(args.get("id"))
                {
                    return (
                        format!(
                            "This puts a new task on the list. To change task {id}, use board_change."
                        ),
                        true,
                    );
                }
                let owner = match self.owner(&s("to")) {
                    Ok(o) => o,
                    Err(why) => return (why, true),
                };
                let new = New {
                    owner,
                    title: s("title"),
                    detail: s("detail"),
                    after: list::task_numbers(args.get("after")),
                    files: list::file_names(args.get("files")),
                };
                let when = self.when_read(agent, &new.owner);
                match self.add_task(agent, new) {
                    Ok(t) => (self.added(agent, &t, None, &when), false),
                    Err(why) => (why, true),
                }
            }
            "board_change" => {
                let Some(id) = list::task_number(args.get("id")) else {
                    return (
                        "Say which task: `id` is its number (see board_tasks).".into(),
                        true,
                    );
                };
                let written = |k: &str| Some(s(k)).filter(|v| !v.trim().is_empty());
                let mut new = Change {
                    title: written("title"),
                    detail: written("detail"),
                    files: Some(list::file_names(args.get("files"))).filter(|f| !f.is_empty()),
                    ..Default::default()
                };
                if let Some(to) = written("to") {
                    new.owner = match self.owner(&to) {
                        Ok(o) => Some(o),
                        Err(why) => return (why, true),
                    };
                }
                // Some models fill in every field there is, with nothing in those they don't need. Then "waits for none" is
                // meant only when nothing else is said.
                let blank = |k: &str| args.get(k).and_then(Value::as_str) == Some("");
                let fills = ["to", "title", "detail"].into_iter().any(blank);
                let after = args.get("after").filter(|v| !v.is_null());
                new.after = after
                    .map(|v| list::task_numbers(Some(v)))
                    .filter(|a| !a.is_empty() || !fills || new == Change::default());
                let was = self.task(id).unwrap_or_default();
                let when = self.when_read(agent, new.owner.as_ref().unwrap_or(&was.owner));
                match self.change_task(agent, id, new) {
                    Ok(t) => (self.added(agent, &t, Some(&was), &when), false),
                    Err(why) => (why, true),
                }
            }
            "board_take" => self.take(agent, list::task_number(args.get("id"))),
            "board_task" => match list::task_number(args.get("id")) {
                Some(id) => self.set_task(agent, id, &s("status"), &s("note")),
                None => (
                    "Say which task: `id` is its number (see board_tasks).".into(),
                    true,
                ),
            },
            "board_tasks" => self.tasks_text(agent, list::task_number(args.get("id"))),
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
                        // Said in words, so that it isn't taken for a task's number.
                        format!(
                            "Message {}, {} -> {}{}:\n{}",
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
                        "{}{}\n\nStatus: idle (waiting for a message), working, stalled (no sign of work for a while), \
                         down (its process ended) or error (its model server isn't answering). Don't wait on an \
                         agent that is down, stalled or in error: do its part another way, or tell the person.",
                        lines.join("\n"),
                        g.speeds(agent)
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
                // Only a text is what the file is to say, as it is.
                let content = args.get("content").and_then(Value::as_str).unwrap_or("");
                if content.is_empty() {
                    return (
                        "Give the file's `path` in your folder, or its `content` if it isn't in a file.".into(),
                        true,
                    );
                }
                match self.put(agent, s("name").trim(), content.to_string().into()) {
                    Ok(said) => (said, false),
                    Err(why) => (why, true),
                }
            }
            "board_get_file" => match self.file(&s("name")) {
                Some(c) => {
                    if as_text(&c).is_some_and(|t| t.len() <= MAX_TEXT) {
                        self.has_seen(agent, &s("name"), &c);
                    }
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
        {"name": "board_assign", "description": "Put one piece of work on the team's shared task list. With `to`, that agent has it and is woken with it. Without `to` it is open: it stays on the list until somebody who is free takes it. To change one that is there, use board_change.",
         "inputSchema": {"type": "object", "properties": {"title": {"type": "string", "description": "The piece in a few words."}, "to": {"type": "string", "description": "The agent's name (or yours). Leave it out for whoever is free first."}, "detail": {"type": "string", "description": "Everything they need: what to make, file names, names and signatures other pieces will call, how to check it."}, "after": {"type": "array", "items": {"type": "integer"}, "description": "Numbers of tasks that have to be done before this one can be begun. Whoever has it is told when it can start."}, "files": {"type": "array", "items": {"type": "string"}, "description": "The board files it makes or changes. They are asked for when it is marked done. Open tasks with a file in common are done one after the other."}}, "required": ["title"]}},
        {"name": "board_change", "description": "Change a task that is on the shared list: give it to somebody else, say more about it, or change what it waits for or which files it makes. Give only what is to be different. Whoever that concerns is told.",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "integer", "description": "The task's number: 3 for \"Task 3: ...\"."}, "to": {"type": "string", "description": "Who does it from now on: an agent's name (or yours), or \"anyone\" for whoever is free first."}, "title": {"type": "string"}, "detail": {"type": "string", "description": "What is new or different. It is added to what the task says, so don't repeat that."}, "after": {"type": "array", "items": {"type": "integer"}, "description": "All the tasks it waits for from now on. Empty: none, so it can start."}, "files": {"type": "array", "items": {"type": "string"}, "description": "All the board files it makes or changes."}}, "required": ["id"]}},
        {"name": "board_take", "description": "Take an open task from the shared list: it is yours then and nobody else's, and you are told all of it. One at a time.",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "integer", "description": "The task's number. Leave it out for the first that can start."}}}},
        {"name": "board_task", "description": "Move a task of yours, or one you gave out, on the shared list. `done` and `blocked`, with a short note, also tell whoever gave it, so there is no need to post as well. `doing`, with a note on what is wrong, sends one that was done back to whoever made it. `open` puts it back for whoever is free, and `dropped` says it isn't needed any more.",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "integer", "description": "The task's number: 3 for \"Task 3: ...\"."}, "status": {"type": "string", "enum": ["doing", "done", "blocked", "open", "dropped"]}, "note": {"type": "string", "description": "For done: what you made, the board files, how you checked it. For blocked: what is in the way. For one you send back: what is wrong."}}, "required": ["id", "status"]}},
        {"name": "board_tasks", "description": "The team's shared task list: each task's number, status, title, who has it, what it waits for and its last note. With `id`, all of that one.",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "integer"}}}, "annotations": ro},
        {"name": "board_read", "description": "Read the board's recent messages: those sent to you or to everyone, and those you sent, oldest first. `since` (a message's number) returns only newer ones.",
         "inputSchema": {"type": "object", "properties": {"since": {"type": "integer"}, "limit": {"type": "integer", "description": "At most this many (default 30)."}}}, "annotations": ro},
        {"name": "board_agents", "description": "List the agents on the board and how each is doing: role, machine, model, status (idle, working, starting, recovering, stalled, down or error; one that is starting or recovering gets its messages when it is ready), how fast it writes, how full its context is, and when it was last heard from.",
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
        // Having it now, it may put a changed one there. The first one doesn't know that one.
        std::fs::write(base.join("lead/game/art.js"), "draw(2)").unwrap();
        let (said, bad) = call("lead", "board_put_file", json!({"path": "game/art.js"})).await;
        assert!(!bad, "{said}");
        let (said, bad) = call("one", "board_put_file", json!({"path": "art.js"})).await;
        assert!(bad && said.contains("lead-art.js"), "{said}");
        let get = json!({"name": "art.js", "save_as": "lead-art.js"});
        assert!(!call("one", "board_get_file", get).await.1);
        let (said, bad) = call("one", "board_put_file", json!({"path": "art.js"})).await;
        assert!(!bad, "{said}");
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
    fn nobody_replaces_a_version_they_havent_seen() {
        let (b, _rx) = board();
        let put = |who: &str, name: &str, content: &str| {
            let file = json!({"name": name, "content": content});
            b.call(who, "board_put_file", &file)
        };
        let get = |who: &str, name: &str| b.call(who, "board_get_file", &json!({"name": name})).0;
        let there = |name: &str| String::from_utf8(b.file(name).unwrap().to_vec()).unwrap();
        assert!(!put("one", "src/sky.py", "round").1);
        // Its own it replaces as often as it likes.
        assert!(!put("one", "src/sky.py", "nearly round").1);
        // The other knows nothing of it, and is told each time until it has seen it.
        for _ in 0..2 {
            let (said, bad) = put("lead", "src/sky.py", "crescent");
            assert!(
                bad && said.starts_with("Not put on the board: the src/sky.py there is from one, and you haven’t seen it")
                    && said.contains("save_as \"src/one-sky.py\""),
                "{said}"
            );
        }
        assert_eq!(there("src/sky.py"), "nearly round");
        assert!(!put("lead", "src/crescent.py", "crescent").1);
        assert_eq!(get("lead", "src/sky.py"), "nearly round");
        assert!(!put("lead", "src/sky.py", "crescent").1);
        // Now it is the first one that goes on from an older copy.
        assert!(put("one", "src/sky.py", "round, with stars").1);
        // The same once more is no new version: the one who has seen it still has, and it stays whose it was.
        assert!(!put("one", "src/sky.py", "crescent").1);
        assert!(!put("lead", "src/sky.py", "crescent, thinner").1);
        assert!(put("one", "src/sky.py", "round").1);
        // And whoever comes to the same by itself has it.
        assert!(!put("one", "src/sky.py", "crescent, thinner").1);
        assert!(!put("one", "src/sky.py", "round").1);
        // Of one that is too long to be shown, only having it whole counts.
        assert!(!put("one", "log.txt", &"x".repeat(MAX_TEXT + 1)).1);
        assert!(get("lead", "log.txt").contains("only its beginning"));
        assert!(put("lead", "log.txt", "short").1);
        // What was fetched while somebody put a newer one there isn't what is there now.
        let old = b.file("log.txt").unwrap();
        assert!(!put("one", "log.txt", "newer").1);
        b.has_seen("lead", "log.txt", &old);
        assert!(put("lead", "log.txt", "short").1);
        b.has_seen("lead", "log.txt", &b.file("log.txt").unwrap());
        assert!(!put("lead", "log.txt", "short").1);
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
                &json!({"to": "ghost", "title": "x"})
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
