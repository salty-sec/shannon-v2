//! A swarm: several Betty agents, each on the computer of its choosing, working together through the board.
//!
//! Shannon runs every agent itself (Betty over SSH for another computer), so it sees all of each agent's events: the
//! app can show any agent's whole conversation, and the board knows how full each agent's context is and when it
//! last showed a sign of life. Messages on the board become an agent's next request; a question an agent asks goes to
//! whoever it reports to, and their reply comes back as the answer. When an agent goes down, or its model server does,
//! it is brought back where that can be done (recovery.rs); when it can't, or it stalls (nothing from it for a while
//! mid-turn), the board tells the coordinator, so nobody waits on it.

mod recovery;

use crate::{
    agent::{self, Agent, Launch, Output},
    board::{self, AgentInfo, Board, Emit, Message, Question},
    files::Folder,
    outbox::{self, Outbox, Sender},
    ssh,
};
use recovery::{Care, Fail, Trouble};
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
  the slower ones the pieces that reward careful thought. One that is starting or recovering gets its messages when it
  is ready, so its piece can wait for it. One that is down, stalled or in error won't answer: do its piece yourself or
  give it to another worker, and say so on the board. The board tells you when it is back.
- Put the pieces together here. As soon as that gives something {to_person} can use, put it on the board and say so in
  a line to \"{to_person}\". Do this before checking it: a first version they have is worth more than a perfect one that
  never arrives. When you improve it, put it there again under the same name.
- Then check it: run it, and look at a web page with look_at_page, which opens files and the servers you start on
  localhost. If a piece doesn't work, send it back with what's wrong (board_post), or assign the fix.
- Some checks can't be done on some computers. When one fails twice for a reason that isn't in the work itself (a
  program that isn't there, something the sandbox refuses), stop trying: give the check to an agent who can do it, or
  leave it out and say so.
- Mark your own tasks done as you finish them (board_task).
- When it is done, post a short report to \"{to_person}\": what was built, how you checked it, what you couldn't check,
  and which board files hold it.
- Keep messages short and concrete; code and long text go in files. Post only when you have work to give, a result,
  a question or a problem: no thanks or acknowledgements, since every message wakes whoever it goes to.";

const WORKER: &str = "# Your part in a team

You are `{name}`, a worker on a small team of agents. Each agent runs on its own computer with its own model, and you
reach one another only through the message board: the board_* tools. The coordinator, `{coordinator}`, gives you
tasks there.

- Do the task you're given here, in this folder.
- As soon as it is usable, hand it over as board files, named as the task asks (board_put_file with the file's `path`:
  don't write it out again). Then check it: run it, run its tests, look at a web page with look_at_page. When that
  changes something, put the file there again under the same name.
- When a check fails twice for a reason that isn't in your work (a program that isn't there, something the sandbox
  refuses), stop trying and leave it out.
- Then mark the task done with board_task: what you made, the file names, how you checked it, and what you couldn't
  check. `{coordinator}` hears of it at once.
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
    /// The secret in its board address.
    key: String,
    /// Which run of its Betty this is: what an earlier one still had to say changes nothing.
    run: u64,
    /// Its Betty is up, and takes requests.
    ready: bool,
    /// Its Betty's name for the conversation, to carry on with it.
    session: Option<String>,
    busy: bool,
    queue: Vec<Message>,
    /// What to tell it first, when its work was cut off.
    resume: Option<String>,
    /// It has been given something to do.
    woken: bool,
    /// Who has been renamed since it was last written to; it hears with its next message, so a new name wakes nobody.
    news: Vec<String>,
    posted: bool,
    woken_by: BTreeSet<String>,
    reply: String,
    /// How much of it came with finished calls to the model.
    settled: usize,
    thinking: usize,
    last_event: Instant,
    /// Nothing came from it for a while, in the middle of a turn.
    stalled: bool,
    stderr: Vec<String>,
    care: Care,
}

impl Live {
    fn new(spec: AgentSpec, key: String) -> Live {
        Live {
            agent: None,
            spec,
            key,
            run: 0,
            ready: false,
            session: None,
            busy: false,
            queue: Vec::new(),
            resume: None,
            woken: false,
            news: Vec::new(),
            posted: false,
            woken_by: BTreeSet::new(),
            reply: String::new(),
            settled: 0,
            thinking: 0,
            last_event: Instant::now(),
            stalled: false,
            stderr: Vec::new(),
            care: Care::default(),
        }
    }

    /// Whether it is in a turn, or about to be: starting, or being brought back.
    fn at_work(&self) -> bool {
        match self.care.trouble {
            None => self.busy || !self.ready,
            Some(Trouble::Computer | Trouble::Betty) => false,
            Some(Trouble::Server) => self.care.at_work,
            Some(Trouble::Request) => self.busy || self.care.holds(),
        }
    }

    /// Its computer's SSH destination; None for this one.
    fn host(&self) -> Option<String> {
        Some(self.spec.host.trim().to_string()).filter(|h| !h.is_empty())
    }
}

pub struct Swarm {
    pub board: Arc<Board>,
    live: Mutex<HashMap<String, Live>>,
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
        let ids: Vec<String> = team.iter().map(|(id, _)| id.clone()).collect();
        for (seat, (id, spec)) in team.into_iter().enumerate() {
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
                    session: session_of(&id),
                    host: spec.host.trim().into(),
                    profile: spec.profile.clone(),
                    ..Default::default()
                },
                key.clone(),
            );
            swarm.live.lock().unwrap().insert(id, Live::new(spec, key));
        }
        for id in ids {
            let s = swarm.clone();
            tauri::async_runtime::spawn(async move { s.bring_up(&id, true).await });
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
                s.watch_servers();
            }
        });
        Ok(swarm)
    }

    /// Start an agent's Betty: with a new conversation, or with the one it had when it went down. Its model server is
    /// Betty's to start (`--start-server`), so an agent that is ready has a model that answers.
    async fn launch(self: &Arc<Self>, id: &str, ask: bool) -> Result<(), Fail> {
        let plain = |why: String| Fail { lost: false, why };
        let (spec, key, session) = {
            let mut g = self.live.lock().unwrap();
            let l = g
                .get_mut(id)
                .ok_or_else(|| plain(format!("No agent called {id}.")))?;
            l.stderr.clear();
            (l.spec.clone(), l.key.clone(), l.session.clone())
        };
        let host = (!spec.host.trim().is_empty()).then(|| spec.host.trim().to_string());
        // The tool that sends the person files, when there is one: its port here, and the agent's key to it.
        let sending = match &self.outbox {
            Some(o) => {
                let from = Sender {
                    from: spec.name.clone(),
                    session: session_of(id),
                    host: host.clone(),
                    cwd: spec.workdir.clone(),
                };
                // The key it had before it went down is no use to anyone now.
                o.close(&from.session);
                Some((o.serve().await.map_err(plain)?, o.allow(from)))
            }
            None => None,
        };
        // What tells its Betty where the board and that tool are, at the ports it finds them.
        let settings = |board: u16, outbox: Option<u16>| {
            let mut said =
                format!("[mcp.servers.board]\nurl = \"http://127.0.0.1:{board}/mcp/{key}\"\n");
            if let (Some(port), Some((_, key))) = (outbox, &sending) {
                said.push_str(&outbox::settings(port, key));
            }
            said
        };
        let (settings_path, workdir) = match &host {
            None => {
                let dir = agent::state_dir().join("swarm");
                std::fs::create_dir_all(&dir).map_err(|e| plain(e.to_string()))?;
                let path = dir.join(format!("{id}.toml"));
                let text = settings(self.port, sending.as_ref().map(|(port, _)| *port));
                write_private(&path, &text).map_err(plain)?;
                let wd = agent::local_dir(&spec.workdir).display().to_string();
                std::fs::create_dir_all(&wd)
                    .map_err(|e| plain(format!("couldn't make {wd}: {e}")))?;
                (path.display().to_string(), wd)
            }
            Some(h) => {
                ssh::connect(h, !ask)
                    .await
                    .map_err(|why| Fail { lost: true, why })?;
                let gone = async |why: String| {
                    let lost = why.starts_with("it took more than") || !ssh::is_open(h).await;
                    Fail { lost, why }
                };
                let port = match ssh::open_way_back(h, self.port).await {
                    Ok(port) => port,
                    Err(why) => return Err(gone(why).await),
                };
                let outbox = match &sending {
                    Some((port, _)) => match ssh::open_way_back(h, *port).await {
                        Ok(port) => Some(port),
                        Err(why) => return Err(gone(why).await),
                    },
                    None => None,
                };
                let wd = agent::remote_dir(&spec.workdir);
                let script = format!(
                    "d=\"$HOME/.local/state/shannon-v2/swarm\"; {}set -e; mkdir -p \"$d\" {wd}; umask 077; cat > \"$d/{id}.toml\"; \
                     cd {wd} && pwd; echo \"$d/{id}.toml\"",
                    recovery::end_leftover(id)
                );
                let limit = std::time::Duration::from_secs(60);
                let input = settings(port, outbox);
                let out =
                    match agent::run_for(Some(h), &script, Some(input.as_bytes()), limit, !ask)
                        .await
                    {
                        Ok(out) => String::from_utf8_lossy(&out).into_owned(),
                        Err(why) => return Err(gone(why).await),
                    };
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
        let mut args = vec![
            "--yes".into(),
            "--start-server".into(),
            "--settings".into(),
            settings_path,
            "--append-prompt".into(),
            role,
        ];
        if let Some(session) = session {
            args.extend(["--resume".into(), session]);
        }
        let launch = Launch {
            before: host
                .as_ref()
                .map(|_| recovery::leave_pid(id))
                .unwrap_or_default(),
            host: host.clone(),
            cwd: workdir,
            profile: spec.profile.clone(),
            args,
            quiet: !ask,
        };
        let (tx, mut rx) = mpsc::unbounded_channel::<Output>();
        let agent = match Agent::start(&launch, tx).await {
            Ok(agent) => agent,
            Err(why) => {
                let lost = match &host {
                    Some(h) => !ssh::is_open(h).await,
                    None => false,
                };
                return Err(Fail { lost, why });
            }
        };
        if self.is_stopping() {
            agent.stop().await;
            return Ok(());
        }
        let run = {
            let mut g = self.live.lock().unwrap();
            let l = g
                .get_mut(id)
                .ok_or_else(|| plain(format!("No agent called {id}.")))?;
            l.agent = Some(agent);
            l.run += 1;
            l.ready = false;
            l.last_event = Instant::now();
            l.run
        };
        let s = self.clone();
        let name = id.to_string();
        tauri::async_runtime::spawn(async move {
            while let Some(out) = rx.recv().await {
                if s.live
                    .lock()
                    .unwrap()
                    .get(&name)
                    .is_none_or(|l| l.run != run)
                {
                    break;
                }
                s.handle(&name, out);
            }
        });
        Ok(())
    }

    /// The computer and folder an agent works in.
    pub fn place(&self, name: &str) -> Option<(Option<String>, String)> {
        self.places.lock().unwrap().get(name).cloned()
    }

    /// The board's own word to the coordinator (or, about the coordinator, to the person) that somebody has to go
    /// without this agent. It is said once, until the agent is back.
    fn tell(&self, about: &str, text: &str) {
        {
            let mut g = self.live.lock().unwrap();
            if let Some(l) = g.get_mut(about)
                && std::mem::replace(&mut l.care.told, true)
            {
                return;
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
                self.ended(name, code);
                return;
            }
        };
        let session = session_of(name);
        (self.emit)(
            "betty-event",
            json!({"session": session, "event": event.clone()}),
        );
        let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
        let unstuck = {
            let mut g = self.live.lock().unwrap();
            let Some(l) = g.get_mut(name) else { return };
            l.last_event = Instant::now();
            let stalled = std::mem::take(&mut l.stalled);
            if stalled {
                l.care.told = false;
            }
            stalled.then_some(l.resume.is_some())
        };
        if let Some(again) = unstuck {
            let called = self.board.called(name);
            let text = if again {
                format!(
                    "{called} was stuck. Its turn is started again, and it carries on with its work."
                )
            } else {
                format!("{called} is working again.")
            };
            self.board.post("board", &self.coordinator, &text, "system");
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
                // Betty offers its page tools only where it finds a browser.
                let pages = event
                    .get("tools")
                    .and_then(Value::as_array)
                    .map(|t| t.iter().any(|t| t == "look_at_page" || t == "read_page"));
                let opening = event
                    .get("opening_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let failed = {
                    let mut g = self.live.lock().unwrap();
                    let Some(l) = g.get_mut(name) else { return };
                    l.ready = true;
                    l.session = Some(s("session")).filter(|s| !s.is_empty());
                    l.care.failed.take()
                };
                self.board.update(name, |a| {
                    a.context_max = ctx;
                    a.context_used = a.context_used.max(opening);
                    a.pages = pages;
                    a.last_heard = board::now();
                });
                self.board.activity(
                    name,
                    "step",
                    &format!("ready: {tools} tools, opening about {opening} tokens"),
                );
                match failed {
                    Some(why) => self.server_down(name, "its model didn’t start", &why),
                    None => self.is_back(name),
                }
            }
            "server" => self.server_news(name, &s("state"), &s("message")),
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
                        l.settled = 0;
                        l.posted = false;
                        l.care.trouble = None;
                        l.care.told = false;
                    }
                }
                self.board.update(name, |a| {
                    a.status = "working".into();
                    a.detail = "reading".into();
                    a.why = String::new();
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
                {
                    if !l.reply.ends_with('\n') {
                        l.reply.push_str("\n\n");
                    }
                    l.settled = l.reply.len();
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
                if event.get("unreachable") == Some(&Value::Bool(true)) {
                    self.server_down(name, "its model isn’t running", &m);
                } else {
                    self.board.activity(name, "error", &m);
                    if m.to_lowercase().contains("server") {
                        self.request_failed(name, &m);
                    }
                }
            }
            "turn_end" => self.turn_ended(name, &event),
            _ => {}
        }
    }

    fn turn_ended(self: &Arc<Self>, name: &str, event: &Value) {
        let reason = event
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("done")
            .to_string();
        let (reply, owed) = {
            let mut g = self.live.lock().unwrap();
            let Some(l) = g.get_mut(name) else { return };
            l.busy = false;
            l.care.waiting = false;
            l.care.cut_off = reason == "error";
            if reason != "error" && reason != "cancelled" {
                l.care.tries = 0;
            }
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
        // One in trouble stays so: what is wrong says more than how its turn ended.
        let stays = self
            .live
            .lock()
            .unwrap()
            .get(name)
            .is_some_and(|l| l.care.trouble.is_some());
        self.board.update(name, |a| {
            if !stays {
                a.status = "idle".into();
                a.detail = format!(
                    "turn {} ended: {reason}",
                    event.get("turn").and_then(Value::as_u64).unwrap_or(0)
                );
            }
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
            if let Some(l) = self.live.lock().unwrap().get_mut(&name) {
                l.queue.push(m.clone());
            }
            self.flush(&name);
        }
    }

    /// Send an idle agent the messages waiting for it, as one request.
    fn flush(&self, name: &str) {
        let mut g = self.live.lock().unwrap();
        let Some(l) = g.get_mut(name) else { return };
        if l.busy || !l.ready || l.agent.is_none() || l.care.holds() {
            return;
        }
        // Word of the others' health is no reason to wake one that hasn't been given anything to do yet.
        let worth_it = l.queue.iter().any(|m| l.woken || m.kind != "system");
        if l.resume.is_none() && !worth_it {
            return;
        }
        l.woken = true;
        let resume = l.resume.take();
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
        let mut text = resume
            .as_ref()
            .map_or(String::new(), |r| format!("{r}\n\n"));
        if !msgs.is_empty() {
            text.push_str("New on the board for you:\n\n");
        }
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
        if resume.is_none() {
            l.woken_by.clear();
        }
        l.woken_by
            .extend(msgs.iter().map(|m| m.from.clone()).filter(|f| f != "board"));
        l.busy = true;
        let sent = l
            .agent
            .as_ref()
            .map(|a| a.send(&json!({"type": "request", "text": text})));
        if !matches!(sent, Some(Ok(()))) {
            // Its Betty has just ended. They wait for the next one.
            l.busy = false;
            l.resume = resume;
            l.queue = msgs;
        }
    }

    /// The computers this team needs awake: everyone's while anyone is at work, because whoever is next in line has to
    /// be there when their turn comes. One that can't be reached isn't waited for.
    pub fn computers_at_work(&self) -> BTreeSet<String> {
        let g = self.live.lock().unwrap();
        if self.is_stopping() || !g.values().any(Live::at_work) {
            return BTreeSet::new();
        }
        g.values()
            .filter(|l| l.care.trouble != Some(Trouble::Computer))
            .map(|l| l.host().unwrap_or_default())
            .collect()
    }

    fn check_health(self: &Arc<Self>) {
        let stalled: Vec<(String, u64)> = {
            let mut g = self.live.lock().unwrap();
            g.iter_mut()
                .filter(|(_, l)| {
                    // A big model takes minutes to load: waiting for it is no standstill.
                    l.busy
                        && l.agent.is_some()
                        && !l.care.waiting
                        && l.last_event.elapsed() > self.stall
                        && !l.stalled
                })
                .map(|(n, l)| {
                    l.stalled = true;
                    (n.clone(), l.last_event.elapsed().as_secs() / 60)
                })
                .collect()
        };
        for (name, minutes) in stalled {
            self.board.update(&name, |a| {
                a.status = "stalled".into();
                a.detail = format!("nothing from it for {minutes} min mid-turn");
            });
            let called = self.board.called(&name);
            self.tell(&name, &format!("{called} has stalled: nothing from it for {minutes} minutes in the middle of a turn. Don't wait for it; its part may need doing another way."));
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
        let names: Vec<String> = {
            let g = self.live.lock().unwrap();
            // Whatever waits to try again finds that it needn't.
            g.values().for_each(|l| l.care.wake.notify_one());
            g.keys().cloned().collect()
        };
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
                ssh::close_way_back(&h, port).await;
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
