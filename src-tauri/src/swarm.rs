//! A swarm: several Betty agents, each on the computer of its choosing, working together through the board.
//!
//! Shannon runs every agent itself (Betty over SSH for another computer), so it sees all of each agent's events: the
//! app can show any agent's whole conversation, and the board knows how full each agent's context is and when it
//! last showed a sign of life. Messages on the board become an agent's next request; a question an agent asks goes to
//! whoever it reports to, and their reply comes back as the answer. When an agent goes down (its process ends), stalls
//! (nothing from it for a while mid-turn) or can't reach its model server, the board tells the coordinator, so nobody
//! waits on it.

use crate::{
    agent::{self, Agent, Launch, Output},
    board::{self, AgentInfo, Board, Emit, Message, Question},
    files::Folder,
    outbox::{self, Outbox, Sender},
    ssh,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};

/// One agent in a swarm, as the person sets it up.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentSpec {
    /// What it's called, to begin with (it can be renamed while the swarm runs).
    pub name: String,
    /// "coordinator" or "worker".
    pub role: String,
    /// An SSH destination, or empty for this computer.
    #[serde(default)]
    pub host: String,
    /// What to call the computer on the board.
    #[serde(default)]
    pub machine: String,
    /// A Betty profile on that computer.
    pub profile: String,
    /// The agent's work folder there (`~/` allowed).
    pub workdir: String,
    /// The model, as people should see it (never shown to the models).
    #[serde(default)]
    pub model: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SwarmConfig {
    pub agents: Vec<AgentSpec>,
    /// What the person wants to be called; empty when they haven't said.
    #[serde(default)]
    pub person: String,
    /// Minutes mid-turn with nothing from an agent before the board calls it stalled.
    #[serde(default = "default_stall")]
    pub stall_minutes: f64,
}

fn default_stall() -> f64 {
    5.0
}

const COORDINATOR: &str = "# Your part in a team

You are `{name}`, the coordinator of a small team of agents. Each agent runs on its own computer with its own model,
and you reach one another only through the message board: the board_* tools. {person} set up the team, watches the
board and gives you tasks there.

- When a task arrives, look at who is on the board (board_agents) and split the task into pieces that can be done
  separately. Give each worker one clear, self-contained piece with board_assign: what to make, the exact file names,
  the names and signatures of anything other pieces will call, and how to check it. Do a piece yourself too, and
  assign it to yourself, so the shared task list shows the whole job.
- The others can't see your folder, and you can't see theirs. Work moves between computers only as board files:
  board_put_file with a `path` sends a file from your folder, and board_get_file with `save_as` saves one into it.
  Any kind of file goes as it is: code, pictures, sound.
  Neither goes through your context, so never copy a file by reading it and writing it out again.
- After handing out work, end your turn. You are woken with the workers' messages, and with the board's own notes
  when an agent goes down, stalls or can't reach its model server. Don't wait with sleep or by reading the board
  over and over.
- Agents differ in speed. One that board_agents shows as working and heard from recently is busy, not stuck; give
  the slower ones the pieces that reward careful thought. One that is down, stalled or in error won't answer: do its
  piece yourself or give it to another worker, and say so on the board.
- Check what comes back: put the pieces together here and run them. If a piece doesn't work, send it back with what's
  wrong (board_post), or assign the fix.
- Mark your own tasks done as you finish them (board_task).
- When the whole task is done and checked, put the finished files on the board and post a short report to \"{to_person}\":
  what was built, how you checked it, and which board files hold it.
- Keep messages short and concrete; code and long text go in files. Post only when you have work to give, a result,
  a question or a problem: no thanks or acknowledgements, since every message wakes whoever it goes to.";

const WORKER: &str = "# Your part in a team

You are `{name}`, a worker on a small team of agents. Each agent runs on its own computer with its own model, and you
reach one another only through the message board: the board_* tools. The coordinator, `{coordinator}`, gives you
tasks there.

- Do the task you're given here, in this folder, and check it: run it, run its tests.
- Hand your work over as board files, named as the task asks (board_put_file with the file's `path`: don't write it
  out again), then mark the task done with board_task: what you made, the file names, and how you checked it.
  `{coordinator}` hears of it at once.
- The others can't see this folder; files from them come through board_get_file (`save_as` puts one in your folder).
- If the task is unclear, ask `{coordinator}` (your question tool reaches them) rather than guessing. If it can't be
  done, mark it blocked with board_task and say why.
- After reporting, end your turn. You are woken when the next message arrives for you.
- Post only when you have a result, a question or a problem: no thanks or acknowledgements, since every message wakes
  whoever it goes to.";

/// Added to both when the agents can send the person files.
const SENDING: &str = "
- When a finished file is something the person will want to keep (a report, a picture, an archive, a build), send it to
  them with the send_file tool. Only the finished ones: work in progress stays on the board.";

/// An agent while the swarm runs.
struct Live {
    agent: Option<Agent>,
    spec: AgentSpec,
    busy: bool,
    queue: Vec<Message>,
    /// Who has been renamed since it was last written to; it hears with its next message, so a new name wakes nobody.
    news: Vec<String>,
    posted: bool,
    woken_by: BTreeSet<String>,
    reply: String,
    thinking: usize,
    last_event: Instant,
    /// The health note last posted about it (so each is posted once): stalled, down, error.
    noted: Option<String>,
    stderr: Vec<String>,
}

pub struct Swarm {
    pub board: Arc<Board>,
    live: Mutex<HashMap<String, Live>>,
    /// Messages for agents still starting, delivered once they're up.
    early: Mutex<HashMap<String, Vec<Message>>>,
    coordinator: String,
    stall: Duration,
    stop_server: Mutex<Option<oneshot::Sender<()>>>,
    /// The board's port, forwarded back to it from every other computer.
    port: u16,
    /// Where each agent works: its computer (None: this one) and folder, for looking at its files.
    places: Mutex<HashMap<String, (Option<String>, String)>>,
    emit: Emit,
    /// Where agents' files for the person go, when they can send any.
    outbox: Option<Arc<Outbox>>,
    /// Set when the person stops the swarm: agents ending then are stopped, not down.
    stopping: std::sync::atomic::AtomicBool,
}

fn session_of(name: &str) -> String {
    format!("swarm:{name}")
}

/// What Shannon knows an agent by while the swarm runs: its name as it starts out, fit for a file's name and an address.
fn id_for(name: &str, taken: &BTreeSet<String>) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let id = words.join("-");
    let id = if id.is_empty() { "agent".into() } else { id };
    (1..)
        .map(|n| {
            if n == 1 {
                id.clone()
            } else {
                format!("{id}-{n}")
            }
        })
        .find(|id| !taken.contains(id) && !["person", "all", "board"].contains(&id.as_str()))
        .unwrap_or(id)
}

impl Swarm {
    pub async fn start(
        emit: Emit,
        config: SwarmConfig,
        outbox: Option<Arc<Outbox>>,
    ) -> Result<Arc<Swarm>, String> {
        let coordinators: Vec<&AgentSpec> = config
            .agents
            .iter()
            .filter(|a| a.role == "coordinator")
            .collect();
        if coordinators.len() != 1 {
            return Err("A swarm needs exactly one coordinator.".into());
        }
        let person = config.person.trim().to_string();
        let (mut names, mut ids) = (BTreeSet::new(), BTreeSet::new());
        // Each agent's id, and what it's called.
        let mut team: Vec<(String, AgentSpec)> = Vec::new();
        for a in &config.agents {
            let spec = AgentSpec {
                name: a.name.trim().into(),
                ..a.clone()
            };
            board::good_name(&spec.name)?;
            if !names.insert(board::plain(&spec.name)) {
                return Err(format!("Two agents are called {}.", spec.name));
            }
            if board::plain(&spec.name) == board::plain(&person) {
                return Err(format!(
                    "{} is what you’re called, so an agent can’t be.",
                    spec.name
                ));
            }
            let id = id_for(&spec.name, &ids);
            ids.insert(id.clone());
            team.push((id, spec));
        }
        let coordinator = team
            .iter()
            .find(|(_, a)| a.role == "coordinator")
            .map(|(id, _)| id.clone())
            .unwrap_or_default();
        let (deliver, mut delivered) = mpsc::unbounded_channel::<Message>();
        let board = Board::new(emit.clone(), deliver);
        board.rename("person", &person)?;
        let (port, stop) = board::serve(board.clone()).await?;
        let swarm = Arc::new(Swarm {
            board: board.clone(),
            live: Mutex::new(HashMap::new()),
            early: Mutex::new(HashMap::new()),
            coordinator: coordinator.clone(),
            stall: Duration::from_secs_f64(config.stall_minutes.max(0.5) * 60.0),
            stop_server: Mutex::new(Some(stop)),
            port,
            places: Mutex::new(HashMap::new()),
            stopping: std::sync::atomic::AtomicBool::new(false),
            emit: emit.clone(),
            outbox,
        });
        let s = Arc::downgrade(&swarm);
        board.with_folders(Arc::new(move |id: &str| {
            let (host, dir) = s.upgrade()?.place(id)?;
            Some(Folder { host, dir })
        }));
        let mut keys = Vec::new();
        for (seat, (id, spec)) in team.iter().enumerate() {
            let key = uuid::Uuid::new_v4().simple().to_string();
            board.add_agent(
                AgentInfo {
                    name: id.clone(),
                    called: spec.name.clone(),
                    seat,
                    role: spec.role.clone(),
                    machine: if spec.machine.is_empty() {
                        if spec.host.is_empty() {
                            "this computer".into()
                        } else {
                            spec.host.clone()
                        }
                    } else {
                        spec.machine.clone()
                    },
                    model: if spec.model.is_empty() {
                        spec.profile.clone()
                    } else {
                        spec.model.clone()
                    },
                    status: "starting".into(),
                    session: session_of(id),
                    host: spec.host.trim().into(),
                    profile: spec.profile.clone(),
                    ..Default::default()
                },
                key.clone(),
            );
            keys.push(key);
        }
        for ((id, spec), key) in team.into_iter().zip(keys) {
            let s = swarm.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = s.launch(&id, &spec, port, &key).await {
                    s.board.update(&id, |a| {
                        a.status = "down".into();
                        a.detail = e.clone();
                    });
                    s.board
                        .activity(&id, "error", &format!("couldn't start: {e}"));
                    if id != s.coordinator {
                        s.note(
                            &id,
                            "down",
                            &format!(
                                "{} couldn't start ({e}). Don't wait for it.",
                                s.board.called(&id)
                            ),
                        );
                    }
                }
            });
        }
        // Deliver messages as they're posted.
        let s = swarm.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(m) = delivered.recv().await {
                s.deliver(m);
            }
        });
        // Watch the agents' health.
        let s = Arc::downgrade(&swarm);
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let Some(s) = s.upgrade() else { break };
                s.check_health();
            }
        });
        Ok(swarm)
    }

    async fn launch(
        self: &Arc<Self>,
        id: &str,
        spec: &AgentSpec,
        port: u16,
        key: &str,
    ) -> Result<(), String> {
        let mut settings =
            format!("[mcp.servers.board]\nurl = \"http://127.0.0.1:{port}/mcp/{key}\"\n");
        let host = (!spec.host.trim().is_empty()).then(|| spec.host.trim().to_string());
        let mut ports = vec![port];
        if let Some(o) = &self.outbox {
            let port = o.serve().await?;
            let key = o.allow(Sender {
                from: spec.name.clone(),
                session: session_of(id),
                host: host.clone(),
                cwd: spec.workdir.clone(),
            });
            settings.push_str(&outbox::settings(port, &key));
            ports.push(port);
        }
        let (settings_path, workdir) = match &host {
            None => {
                let dir = agent::state_dir().join("swarm");
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let path = dir.join(format!("{id}.toml"));
                write_private(&path, &settings)?;
                let wd = agent::local_dir(&spec.workdir).display().to_string();
                std::fs::create_dir_all(&wd).map_err(|e| format!("couldn't make {wd}: {e}"))?;
                (path.display().to_string(), wd)
            }
            Some(h) => {
                let wd = agent::remote_dir(&spec.workdir);
                let script = format!(
                    "set -e; d=\"$HOME/.local/state/shannon-v2/swarm\"; mkdir -p \"$d\" {wd}; umask 077; cat > \"$d/{id}.toml\"; \
                     cd {wd} && pwd; echo \"$d/{id}.toml\""
                );
                let out = agent::run(Some(h), &script, Some(&settings)).await?;
                let mut lines = out.lines();
                let wd = lines.next().unwrap_or_default().to_string();
                let path = lines.next().unwrap_or_default().to_string();
                (path, wd)
            }
        };
        self.places
            .lock()
            .unwrap()
            .insert(id.to_string(), (host.clone(), workdir.clone()));
        let role = if spec.role == "coordinator" {
            COORDINATOR
        } else {
            WORKER
        };
        let person = self.board.called("person");
        let mut role = role
            .replace("{name}", &self.board.called(id))
            .replace("{coordinator}", &self.board.called(&self.coordinator))
            .replace("{to_person}", &person)
            .replace(
                "{person}",
                &if person == "person" {
                    "The person you work for".to_string()
                } else {
                    format!("{person}, the person you work for,")
                },
            );
        if self.outbox.is_some() {
            role.push_str(SENDING);
        }
        let launch = Launch {
            host: host.clone(),
            cwd: workdir,
            profile: spec.profile.clone(),
            args: vec![
                "--yes".into(),
                "--settings".into(),
                settings_path,
                "--append-prompt".into(),
                role,
            ],
            forward_ports: ports,
        };
        let (tx, mut rx) = mpsc::unbounded_channel::<Output>();
        let agent = Agent::start(&launch, tx).await?;
        self.live.lock().unwrap().insert(
            id.to_string(),
            Live {
                agent: Some(agent),
                spec: spec.clone(),
                busy: false,
                queue: self.early.lock().unwrap().remove(id).unwrap_or_default(),
                news: Vec::new(),
                posted: false,
                woken_by: BTreeSet::new(),
                reply: String::new(),
                thinking: 0,
                last_event: Instant::now(),
                noted: None,
                stderr: Vec::new(),
            },
        );
        let s = self.clone();
        let name = id.to_string();
        tauri::async_runtime::spawn(async move {
            while let Some(out) = rx.recv().await {
                s.handle(&name, out);
            }
        });
        Ok(())
    }

    /// The computer and folder an agent works in.
    pub fn place(&self, name: &str) -> Option<(Option<String>, String)> {
        self.places.lock().unwrap().get(name).cloned()
    }

    /// Post the board's own note about an agent's health to the coordinator (once per state).
    fn note(&self, about: &str, state: &str, text: &str) {
        {
            let mut g = self.live.lock().unwrap();
            if let Some(l) = g.get_mut(about) {
                if l.noted.as_deref() == Some(state) {
                    return;
                }
                l.noted = Some(state.into());
            }
        }
        let to = if about == self.coordinator {
            "person"
        } else {
            self.coordinator.as_str()
        };
        // What it leaves unfinished, so its work can go to someone else.
        let open = self.board.open_tasks(about);
        let text = if open.is_empty() {
            text.to_string()
        } else {
            let list: Vec<String> = open
                .iter()
                .map(|t| format!("{} ({})", t.id, t.title))
                .collect();
            format!(
                "{text}\n\nIt had {}: {}.",
                if open.len() == 1 {
                    "this task"
                } else {
                    "these tasks"
                },
                list.join(", ")
            )
        };
        self.board.post("board", to, &text, "system");
    }

    fn handle(self: &Arc<Self>, name: &str, out: Output) {
        if self.stopping.load(std::sync::atomic::Ordering::SeqCst) {
            // The person stopped the swarm: what agents say on the way out changes nothing on the board.
            if let Output::Event(e) = out {
                (self.emit)(
                    "betty-event",
                    json!({"session": session_of(name), "event": e}),
                );
            }
            return;
        }
        let event = match out {
            Output::Event(e) => e,
            Output::Note(line) => {
                let mut g = self.live.lock().unwrap();
                if let Some(l) = g.get_mut(name) {
                    l.stderr.push(line);
                    if l.stderr.len() > 12 {
                        l.stderr.remove(0);
                    }
                }
                return;
            }
            Output::Exited(code) => {
                let last = {
                    let mut g = self.live.lock().unwrap();
                    let Some(l) = g.get_mut(name) else { return };
                    l.agent = None;
                    l.busy = false;
                    l.stderr
                        .iter()
                        .rev()
                        .find(|s| !s.trim().is_empty())
                        .cloned()
                        .unwrap_or_default()
                };
                let stopped = self
                    .board
                    .agent(name)
                    .is_some_and(|a| a.status == "stopped");
                if stopped {
                    return;
                }
                let why = match code {
                    Some(c) => format!("its Betty process ended (exit code {c})"),
                    None => "its Betty process was killed".into(),
                };
                let detail = if last.is_empty() {
                    why.clone()
                } else {
                    format!("{why}: {last}")
                };
                self.board.update(name, |a| {
                    a.status = "down".into();
                    a.detail = detail.clone();
                });
                self.board.activity(name, "error", &detail);
                self.note(
                    name,
                    "down",
                    &format!(
                        "{} is down: {detail}. Don't wait for it; do its part another way.",
                        self.board.called(name)
                    ),
                );
                return;
            }
        };
        let session = session_of(name);
        (self.emit)(
            "betty-event",
            json!({"session": session, "event": event.clone()}),
        );
        let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
        let was_stalled = {
            let mut g = self.live.lock().unwrap();
            let Some(l) = g.get_mut(name) else { return };
            l.last_event = Instant::now();
            let stalled = l.noted.as_deref() == Some("stalled");
            if stalled {
                l.noted = None;
            }
            stalled
        };
        if was_stalled {
            self.board.post(
                "board",
                &self.coordinator,
                &format!("{} is working again.", self.board.called(name)),
                "system",
            );
        }
        let s = |k: &str| {
            event
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        match kind {
            "ready" => {
                let ctx = event.get("context").and_then(Value::as_u64).unwrap_or(0);
                let tools = event
                    .get("tools")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                let opening = event
                    .get("opening_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                self.board.update(name, |a| {
                    a.status = "idle".into();
                    a.detail = "waiting for messages".into();
                    a.context_max = ctx;
                    a.context_used = opening;
                    a.last_heard = board::now();
                });
                self.board.activity(
                    name,
                    "step",
                    &format!("ready: {tools} tools, opening about {opening} tokens"),
                );
                self.flush(name);
            }
            "notice" => {
                let m = s("message");
                if m.to_lowercase().contains("mcp")
                    && (m.contains("couldn't") || m.contains("can't") || m.contains("not "))
                {
                    self.board.activity(name, "error", &m);
                }
            }
            "turn_start" => {
                {
                    let mut g = self.live.lock().unwrap();
                    if let Some(l) = g.get_mut(name) {
                        l.thinking = 0;
                        l.reply.clear();
                        l.posted = false;
                    }
                }
                self.board.update(name, |a| {
                    a.status = "working".into();
                    a.detail = "reading".into();
                    a.last_heard = board::now();
                });
            }
            "thinking" => {
                let n = {
                    let mut g = self.live.lock().unwrap();
                    let Some(l) = g.get_mut(name) else { return };
                    let before = l.thinking / 1500;
                    l.thinking += s("delta").len();
                    (l.thinking / 1500 != before).then_some(l.thinking)
                };
                if let Some(n) = n {
                    self.board.update(name, |a| {
                        a.detail = format!("thinking ({n} characters)");
                        a.last_heard = board::now();
                    });
                }
            }
            "text" => {
                let mut g = self.live.lock().unwrap();
                if let Some(l) = g.get_mut(name) {
                    l.reply.push_str(&s("delta"));
                }
            }
            "tool_call" => {
                let tool = s("name");
                // Marking a task done or blocked tells whoever gave it, as a message does.
                let told = tool.ends_with("board_post")
                    || (tool.ends_with("board_task")
                        && matches!(
                            event.pointer("/args/status").and_then(Value::as_str),
                            Some("done" | "blocked")
                        ));
                if told && let Some(l) = self.live.lock().unwrap().get_mut(name) {
                    l.posted = true;
                }
                let short = tool.trim_start_matches("mcp__board__").to_string();
                self.board.update(name, |a| {
                    a.detail = short.clone();
                    a.last_heard = board::now();
                });
                if !tool.starts_with("mcp__board__") {
                    let args = event.get("args").map(|v| v.to_string()).unwrap_or_default();
                    self.board.activity(
                        name,
                        "tool",
                        &format!("{tool} {}", args.chars().take(240).collect::<String>()),
                    );
                }
            }
            "tool_result" if event.get("ok") == Some(&Value::Bool(false)) => {
                let out: String = s("output").chars().take(240).collect();
                self.board
                    .activity(name, "error", &format!("{} failed: {out}", s("name")));
            }
            "step" => {
                let u = event.get("usage").cloned().unwrap_or_default();
                let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
                let f = |k: &str| u.get(k).and_then(Value::as_f64);
                let used = n("prompt_tokens") + n("completion_tokens");
                self.board.update(name, |a| {
                    a.context_used = used;
                    a.last_heard = board::now();
                });
                let mut line = format!(
                    "step {}: read {} ({} cached), wrote {}",
                    event.get("n").and_then(Value::as_u64).unwrap_or(0),
                    n("prompt_tokens"),
                    n("cached_tokens"),
                    n("completion_tokens")
                );
                if let Some(r) = f("read_tps") {
                    line.push_str(&format!(", {r:.0} read/s"));
                }
                if let Some(w) = f("write_tps") {
                    line.push_str(&format!(", {w:.0} written/s"));
                }
                self.board.activity(name, "step", &line);
                if let Some(l) = self.live.lock().unwrap().get_mut(name)
                    && !l.reply.is_empty()
                    && !l.reply.ends_with('\n')
                {
                    l.reply.push_str("\n\n");
                }
            }
            "question" => {
                let options: Vec<String> = event
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|o| {
                        o.iter()
                            .map(|x| {
                                x.as_str().map(String::from).unwrap_or_else(|| {
                                    x.get("label")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string()
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let to = if name == self.coordinator {
                    "person".to_string()
                } else {
                    self.coordinator.clone()
                };
                let asked = self.board.called(&to);
                let q = Question {
                    id: s("id"),
                    text: s("question"),
                    options: options.clone(),
                    to: to.clone(),
                };
                self.board.update(name, |a| {
                    a.question = Some(q.clone());
                    a.detail = format!("waiting for an answer from {asked}");
                });
                let mut text = q.text.clone();
                if !options.is_empty() {
                    text.push_str(&format!("\n\nOptions: {}", options.join(" | ")));
                }
                text.push_str("\n\n(Your next message to me is taken as the answer.)");
                self.board.post(name, &to, &text, "question");
            }
            "error" => {
                let m = s("message");
                self.board.activity(name, "error", &m);
                let low = m.to_lowercase();
                let unreachable = ["connect", "refused", "unreach", "timed out", "503", "502"]
                    .iter()
                    .any(|w| low.contains(w));
                if unreachable || low.contains("server") {
                    self.board.update(name, |a| {
                        a.status = "error".into();
                        a.detail = m.chars().take(160).collect();
                    });
                    let called = self.board.called(name);
                    let why: String = m.chars().take(200).collect();
                    let text = if unreachable {
                        format!("{called} can't reach its model server ({why}). Don't wait for it.")
                    } else {
                        // The server is there and said no: that the conversation is too long for it, say.
                        format!("{called} was stopped by an error: {why}. Don't wait for it.")
                    };
                    self.note(name, "error", &text);
                }
            }
            "turn_end" => self.turn_ended(name, &event),
            _ => {}
        }
    }

    fn turn_ended(self: &Arc<Self>, name: &str, event: &Value) {
        let (reply, owed) = {
            let mut g = self.live.lock().unwrap();
            let Some(l) = g.get_mut(name) else { return };
            l.busy = false;
            let reply = std::mem::take(&mut l.reply).trim().to_string();
            // A worker owes whoever gave it work a report, and every agent owes the person an answer.
            let owed: Vec<String> = if l.posted || reply.is_empty() {
                Vec::new()
            } else {
                l.woken_by
                    .iter()
                    .filter(|w| {
                        *w == "person" || (l.spec.role == "worker" && **w == self.coordinator)
                    })
                    .cloned()
                    .collect()
            };
            (reply, owed)
        };
        if !reply.is_empty() {
            self.board.activity(name, "reply", &reply);
        }
        for who in owed {
            let text: String = reply.chars().take(8000).collect();
            self.board.post(
                name,
                &who,
                &format!(
                    "{text}\n\n(posted for {}, which ended its turn without posting)",
                    self.board.called(name)
                ),
                "message",
            );
        }
        let reason = event
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("done")
            .to_string();
        let was_error = {
            let a = self.board.agent(name);
            a.is_some_and(|a| a.status == "error")
        };
        self.board.update(name, |a| {
            if !(was_error && reason == "error") {
                a.status = "idle".into();
            }
            a.detail = format!(
                "turn {} ended: {reason}",
                event.get("turn").and_then(Value::as_u64).unwrap_or(0)
            );
            a.question = None;
            a.last_heard = board::now();
        });
        self.flush(name);
    }

    /// A message posted on the board reaches the agents it's for: as the answer to a question one of them is waiting
    /// on, at once as a request when the agent is idle, or after its turn when it's busy.
    fn deliver(self: &Arc<Self>, m: Message) {
        let names: Vec<String> = self.live.lock().unwrap().keys().cloned().collect();
        let to: Vec<String> = match m.to.as_str() {
            "person" => Vec::new(),
            "all" => names.into_iter().filter(|n| *n != m.from).collect(),
            other => vec![other.to_string()],
        };
        for name in to {
            let waiting = self
                .board
                .agent(&name)
                .and_then(|a| a.question)
                .filter(|q| q.to == m.from);
            if let Some(q) = waiting {
                let sent = self.live.lock().unwrap().get(&name).and_then(|l| {
                    l.agent
                        .as_ref()
                        .map(|a| a.send(&json!({"type": "answer", "id": q.id, "text": m.text})))
                });
                if matches!(sent, Some(Ok(()))) {
                    self.board.update(&name, |a| {
                        a.question = None;
                        a.detail = "answered; working".into();
                    });
                    continue;
                }
            }
            match self.live.lock().unwrap().get_mut(&name) {
                Some(l) => l.queue.push(m.clone()),
                None => self
                    .early
                    .lock()
                    .unwrap()
                    .entry(name.clone())
                    .or_default()
                    .push(m.clone()),
            }
            self.flush(&name);
        }
    }

    /// Send an idle agent the messages waiting for it, as one request.
    fn flush(&self, name: &str) {
        let mut g = self.live.lock().unwrap();
        let Some(l) = g.get_mut(name) else { return };
        if l.busy || l.queue.is_empty() || l.agent.is_none() {
            return;
        }
        if self
            .board
            .agent(name)
            .is_some_and(|a| a.status == "starting")
        {
            return;
        }
        let msgs = std::mem::take(&mut l.queue);
        // A task given to it is under way from here.
        for id in msgs.iter().filter_map(|m| m.task) {
            if self
                .board
                .task(id)
                .is_some_and(|t| t.owner == name && t.status == "todo")
            {
                self.board.move_task(id, "doing", None);
            }
        }
        let mut text = String::from("New on the board for you:\n\n");
        for line in std::mem::take(&mut l.news) {
            text.push_str(&format!("({line})\n\n"));
        }
        let person = self.board.called("person");
        for m in &msgs {
            let who = if m.kind == "system" {
                "the board (a note on the team's health)".to_string()
            } else if m.from == "person" && person != "person" {
                format!("{person}, the person you work for")
            } else {
                self.board.called(&m.from)
            };
            text.push_str(&format!(
                "[#{}] from {who}{}:\n{}\n\n",
                m.id,
                if m.to == "all" { " (to everyone)" } else { "" },
                m.text
            ));
        }
        text.push_str(&format!(
            "(You are {}. Answer on the board: board_task for a task, board_post for anything else.)",
            self.board.called(name)
        ));
        l.woken_by = msgs
            .iter()
            .map(|m| m.from.clone())
            .filter(|f| f != "board")
            .collect();
        l.busy = true;
        let sent = l
            .agent
            .as_ref()
            .map(|a| a.send(&json!({"type": "request", "text": text})));
        if !matches!(sent, Some(Ok(()))) {
            l.busy = false;
        }
    }

    fn check_health(self: &Arc<Self>) {
        let stalled: Vec<(String, u64)> = {
            let g = self.live.lock().unwrap();
            g.iter()
                .filter(|(_, l)| {
                    l.busy
                        && l.agent.is_some()
                        && l.last_event.elapsed() > self.stall
                        && l.noted.as_deref() != Some("stalled")
                })
                .map(|(n, l)| (n.clone(), l.last_event.elapsed().as_secs() / 60))
                .collect()
        };
        for (name, minutes) in stalled {
            self.board.update(&name, |a| {
                a.status = "stalled".into();
                a.detail = format!("nothing from it for {minutes} min mid-turn");
            });
            let called = self.board.called(&name);
            self.note(&name, "stalled", &format!("{called} has stalled: nothing from it for {minutes} minutes in the middle of a turn. Don't wait for it; its part may need doing another way."));
        }
    }

    /// Something from the app for one agent's Betty: a request goes through the board (so the team sees it); a
    /// cancel, approval or answer goes straight to it.
    pub fn send_to(&self, name: &str, message: &Value) -> Result<(), String> {
        if message.get("type").and_then(Value::as_str) == Some("request") {
            let text = message.get("text").and_then(Value::as_str).unwrap_or("");
            self.board.post("person", name, text, "message");
            return Ok(());
        }
        let g = self.live.lock().unwrap();
        let l = g
            .get(name)
            .ok_or_else(|| format!("No agent called {name}."))?;
        l.agent
            .as_ref()
            .ok_or_else(|| format!("{name} isn't running."))?
            .send(message)
    }

    /// The person's message to an agent (or to all).
    pub fn post(&self, to: &str, text: &str) -> Result<Message, String> {
        let to = self
            .board
            .who(to)
            .filter(|w| w != "person")
            .ok_or_else(|| format!("No agent called {to}."))?;
        Ok(self.board.post("person", &to, text, "message"))
    }

    /// Call an agent, or the person (`id` "person"), something else from now on. The team hears of it with whatever it
    /// is told next, and the old name still finds them.
    pub fn rename(&self, id: &str, called: &str) -> Result<(), String> {
        let old = self.board.rename(id, called)?;
        let new = self.board.called(id);
        if old == new {
            return Ok(());
        }
        for (name, l) in self.live.lock().unwrap().iter_mut() {
            l.news.push(if name == id {
                format!("You are called {new} from now on, not {old}.")
            } else if id == "person" {
                format!("The person you work for is called {new} from now on.")
            } else {
                format!("{old} is called {new} from now on.")
            });
        }
        if id != "person" {
            // For the person's eyes: it goes to no agent.
            self.board.post(
                "board",
                "person",
                &format!("{old} is now called {new}."),
                "note",
            );
        }
        Ok(())
    }

    /// Stop every agent and the board.
    pub async fn stop(&self) {
        self.stopping
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let names: Vec<String> = self.live.lock().unwrap().keys().cloned().collect();
        for n in &names {
            self.board.update(n, |a| {
                a.status = "stopped".into();
                a.detail = String::new();
            });
        }
        let agents: Vec<Agent> = self
            .live
            .lock()
            .unwrap()
            .values_mut()
            .filter_map(|l| l.agent.take())
            .collect();
        for a in &agents {
            a.stop().await;
        }
        drop(agents);
        if let Some(o) = &self.outbox {
            for n in &names {
                o.close(&session_of(n));
            }
        }
        if let Some(stop) = self.stop_server.lock().unwrap().take() {
            let _ = stop.send(());
        }
        // The connections outlive the team, so the way back to its board is taken down by hand.
        let hosts: BTreeSet<String> = {
            let places = self.places.lock().unwrap();
            places.values().filter_map(|(h, _)| h.clone()).collect()
        };
        let port = self.port;
        tauri::async_runtime::spawn(async move {
            for h in hosts {
                ssh::unforward(&h, port).await;
            }
        });
    }
}

pub fn write_private(path: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    o.mode(0o600);
    let mut f = o.open(path).map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agents_id_is_fit_for_a_file() {
        let mut taken = BTreeSet::new();
        for (name, id) in [
            ("lead", "lead"),
            ("worker-1k", "worker-1k"),
            ("Big Red", "big-red"),
            ("Åsa", "sa"),
            ("雪", "agent"),
            ("花", "agent-2"),
            ("big red", "big-red-2"),
            ("../x", "x"),
        ] {
            assert_eq!(id_for(name, &taken), id, "{name}");
            taken.insert(id.into());
        }
    }
}
