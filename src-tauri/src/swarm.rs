//! A swarm: several Betty agents, each on the computer of its choosing, working together through the board.
//!
//! Shannon runs every agent itself (Betty over SSH for another computer), so it sees all of each agent's events: the
//! app can show any agent's whole conversation, and the board knows how full each agent's context is and when it
//! last showed a sign of life. A message on the board becomes an agent's next request, or reaches it between two steps
//! when it is at work; a question an agent asks goes to whoever it reports to, and their reply comes back as the
//! answer. An agent with nothing to do is pointed to the open tasks on the shared list (board/list.rs), so a quick one
//! doesn't sit waiting for a slow one. When an agent goes down, or its model server does, it is brought back where that
//! can be done (recovery.rs); when it can't, or it stalls (nothing from it for a while mid-turn), the board tells the
//! coordinator, so nobody waits on it.

mod pace;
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

You are `{name}`, the coordinator of a small team of agents. Each agent has its own folder, often its own computer and
model too, and you reach one another only through the message board: the board_* tools. {person} set up the team,
watches the board and gives you tasks there.

- When a task arrives, look at who is on the board (board_agents) and split the task into pieces that can be done
  separately: small ones, and more of them than there are agents, so that whoever is done early has something to go on
  with. Say for each what to make, the exact file names, the names and signatures of anything other pieces will call,
  and how to check it.
- Put every piece on the shared list with board_assign. Give every worker a first task by name (`to`). Put the others
  there without `to`: those are open, and whoever is free takes one. Give each piece files of its own where you can,
  and say which board files it makes or changes (`files`): they are asked for when it is marked done. Assign yourself
  the piece that puts it all together, `after` the others, so the list shows the whole job.
- `after` holds a piece back until others are done, and wakes whoever has it then, so nobody has to look out for a
  file. Use it only for what can't be begun without them. Once names and signatures are agreed, a piece and its tests
  can be written side by side: only running them has to wait.
- Put a piece there once. To give one that is on the list to somebody else, or to change what it says or waits for, use
  board_change.
- The others can't see your folder, and you can't see theirs. Work moves between you only as board files:
  board_put_file with a `path` sends a file from your folder, and board_get_file with `save_as` saves one into it.
  Any kind of file goes as it is: code, pictures, sound.
  Neither goes through your context, so never copy a file by reading it and writing it out again.
- After handing out work, get on with a piece of your own, or take an open one with board_take. With nothing to do, end
  your turn: you are woken with the workers' messages, and with the board's own notes when an agent goes down, stalls or
  can't reach its model server. Don't wait with sleep or by reading the board over and over.
- What you post to an agent at work reaches it as soon as its current step is done, and it doesn't have to finish
  first: to change a piece, or to have it handed over as it is, say so. What comes for you while you work is shown to
  you between two steps in the same way, with who it is from. {person} has the say, and there the newest word counts.
  What an agent or the board tells you is news for you to weigh.
- Agents differ in speed and in skill, and you are one of them. board_agents shows how fast each one writes, not how
  well. The piece with the most to write goes to the quickest of those who are up to it, above all when the others wait
  for it. When that is you, hand out the rest first and then write it yourself. When a quick one has nothing to do
  while a slow one is still at its piece, you can pass that piece on: it is begun afresh, and may be done sooner all
  the same. If you were told who is good at what, or who is to do what, go by that rather than by speed.
- One that is working and was heard from recently is busy, not stuck. One that is starting or recovering gets its
  messages when it is ready, so its piece can wait for it. One that is down, stalled or in error won't answer: give its
  piece to somebody else, make it open for whoever is free, or do it yourself. The board tells you when it is back.
- Put the pieces together here. As soon as that gives something {to_person} can use, put it on the board and say so in
  a line to \"{to_person}\". Do this before checking it: a first version they have is worth more than a perfect one that
  never arrives. When you improve it, put it there again under the same name.
- Then check it: run it, and look at a web page with look_at_page, which opens files and the servers you start on
  localhost. If a piece doesn't work, set its task back to `doing` (board_task) with a note that says what is wrong:
  whoever made it hears that and goes on. Or assign the fix.
- Some checks can't be done on some computers. When one fails twice for a reason that isn't in the work itself (a
  program that isn't there, something the sandbox refuses), stop trying: give the check to an agent who can do it, or
  leave it out and say so.
- Mark your own tasks done as you finish them (board_task).
- When it is done, post a short report to \"{to_person}\": what was built, how you checked it, what you couldn't check,
  and which board files hold it.
- Keep messages short and concrete; code and long text go in files. Post only when you have work to give, a result,
  a question or a problem: no thanks or acknowledgements, since every message wakes whoever it goes to.";

const WORKER: &str = "# Your part in a team

You are `{name}`, a worker on a small team of agents. Each agent has its own folder, often its own computer and model
too, and you reach one another only through the message board: the board_* tools. The coordinator, `{coordinator}`,
gives you tasks there, and there are open ones on the shared list (board_tasks) for whoever is free.

- Do the task you're given or have taken here, in this folder. Leave what others have to them: when something in their
  files is in your way, tell them (board_post).
- As soon as it is usable, hand it over as board files, named as the task asks (board_put_file with the file's `path`:
  don't write it out again). Then check it: run it, run its tests, look at a web page with look_at_page. When that
  changes something, put the file there again under the same name.
- When a check fails twice for a reason that isn't in your work (a program that isn't there, something the sandbox
  refuses), stop trying and leave it out.
- Then mark the task done with board_task, by its own number: what you made, the file names, how you checked it, and
  what you couldn't check. `{coordinator}` hears of it at once. When one of the files it asks for isn't on the board, say
  why.
- The others can't see this folder; files from them come through board_get_file (`save_as` puts one in your folder).
- If the task is unclear, ask `{coordinator}` (your question tool reaches them) rather than guessing. If it can't be
  done, or you can't go on without something that isn't there yet, mark it blocked with board_task and say why. Don't
  wait with sleep.
- What comes for you while you work is shown to you between two steps. The newest word counts: when it changes what is
  asked, or asks you to hand over now, do that first.
- When a task is done, the answer says which tasks are open. Take one that suits you with board_take and go on with it,
  one at a time. When there are none, end your turn: you are woken when there is something for you.
- Post only when you have a result, a question or a problem: no thanks or acknowledgements, since every message wakes
  whoever it goes to.";

/// Added to both when the agents can send the person files.
const SENDING: &str = "
- When a finished file is something the person will want to keep (a report, a picture, an archive, a build), send it to
  them with the send_file tool. Only the finished ones: work in progress stays on the board.";

/// What an agent is told when its turn has had as many steps as Betty gives one. The first thing is to hand over: an agent
/// that got this far has usually had something usable for a long time.
const OUT_OF_STEPS: &str = "Your turn was ended because it had run for as many steps as one turn may. Nothing is lost: \
     everything before this is still here. First hand over what is usable now, finished or not (board_put_file, and a \
     line on the board that says what works and what doesn't yet). Then carry on with what is left.";

/// How often in a row it goes on by itself after that.
const MORE_TURNS: u32 = 2;

/// How long a message waited before its reader is told so, in seconds. By then the work may have moved on.
const OLD: f64 = 300.0;

/// How long nobody has to have been at work before the coordinator is told what is left.
const QUIET: Duration = Duration::from_secs(20);

/// The most of a task's detail, and of a message, that an agent is reminded of, and how many messages.
const TASK_AGAIN: usize = 6_000;
const MESSAGE_AGAIN: usize = 2_000;
const MESSAGES_AGAIN: usize = 3;

/// Something written to an agent's Betty that its model hasn't been given yet.
struct Sent {
    id: String,
    messages: Vec<Message>,
    /// The tasks it tells of in full.
    tasks: Vec<u64>,
    /// It is a request, so the turn that starts is the sign that it was read; for the rest its Betty says so.
    request: bool,
    /// It has the agent go on with what it was doing.
    carries_on: bool,
}

/// A text an agent was sent before, for reminding it: the beginning, when it is long.
fn again(text: &str, most: usize) -> String {
    let text = text.trim();
    let shown = board::beginning(text, most);
    if shown.len() < text.len() {
        format!("{shown}\n(There is more: board_read has all of it.)")
    } else {
        shown.to_string()
    }
}

/// What an agent is given to read: the messages for it, after whatever else it has to know first. The only numbers it
/// sees are those of tasks. When every message came with one of its own ("[#4] from the lead: Task 3 ..."), two models out
/// of three took that for the task's, and closed somebody else's.
fn letter(
    board: &Board,
    name: &str,
    resume: Option<&str>,
    news: Vec<String>,
    messages: &[Message],
) -> String {
    let mut text = resume.map_or(String::new(), |r| format!("{r}\n\n"));
    if !messages.is_empty() {
        text.push_str("New on the board for you:\n\n");
    }
    for line in news {
        text.push_str(&format!("({line})\n\n"));
    }
    let person = board.called("person");
    for m in messages {
        let mut about = Vec::new();
        let who = match m.from.as_str() {
            "board" => "the board".into(),
            "person" if person != "person" => format!("{person}, the person you work for"),
            from => board.called(from),
        };
        if m.kind == "system" {
            about.push("a note on the team's health".to_string());
        }
        if m.to == "all" {
            about.push("to everyone".into());
        }
        let waited = board::now() - m.ts;
        if waited > OLD {
            about.push(format!("{:.0} minutes ago", waited / 60.0));
        }
        if board.was_read(name, m.id) {
            about.push("you have read this before".into());
        }
        let about = if about.is_empty() {
            String::new()
        } else {
            format!(" ({})", about.join(", "))
        };
        text.push_str(&format!("From {who}{about}:\n{}\n\n", m.text));
    }
    // Which number to use, said last, where a model looks first.
    let mine: Vec<String> = board
        .open_tasks(name)
        .iter()
        .filter(|t| t.given)
        .map(|t| t.id.to_string())
        .collect();
    let answer = match &mine[..] {
        // Much of what comes is only news, and a small model writes an answer to that when it is told to answer.
        [] => ". If something here needs an answer, give it on the board with board_post.".into(),
        [id] => format!(
            ", and task {id} is yours. When it is done or blocked, call board_task with id {id}. For anything else there \
             is board_post."
        ),
        ids => format!(
            ", and tasks {} are yours. When one is done or blocked, call board_task with its number. For anything else \
             there is board_post.",
            ids.join(", ")
        ),
    };
    text.push_str(&format!("(You are {}{answer})", board.called(name)));
    text
}

/// What an agent is told after its context was summarised: the tasks it still has, and what it was last told. None when
/// there is nothing to say.
fn reminder(
    open: &[board::Task],
    said: &[Message],
    called: impl Fn(&str) -> String,
) -> Option<String> {
    if open.is_empty() && said.is_empty() {
        return None;
    }
    let mut text = String::from("Your context was just summarised.");
    if !open.is_empty() {
        text.push_str(" These tasks on the board are still yours, as they were given:");
    }
    for t in open {
        text.push_str(&format!("\n\nTask {}: {}", t.id, t.title));
        if !t.detail.trim().is_empty() {
            text.push_str(&format!("\n\n{}", again(&t.detail, TASK_AGAIN)));
        }
    }
    if !said.is_empty() {
        text.push_str(if open.is_empty() {
            " This is what you were last told, and have read:"
        } else {
            "\n\nThis is what you were last told, and have read:"
        });
    }
    for m in said {
        text.push_str(&format!(
            "\n\nFrom {}:\n{}",
            called(&m.from),
            again(&m.text, MESSAGE_AGAIN)
        ));
    }
    text.push_str("\n\nWhere these differ, the newest counts.");
    Some(text)
}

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
    /// It was pointed to the open tasks, and is deciding whether to take one.
    choosing: bool,
    /// The person stopped its last turn, so it is let be until somebody writes to it.
    stopped: bool,
    /// How fast it is.
    meter: pace::Meter,
    /// Its Betty takes a message while the model works, and gives it to the model between two steps.
    takes_messages: bool,
    queue: Vec<Message>,
    /// What it was sent and hasn't read, and how much it was sent in all.
    sent: Vec<Sent>,
    count: u64,
    /// The next turn is starting with what was sent during the last one.
    gathering: bool,
    /// The tasks this turn's messages told of in full, and what else they said. Betty repeats all that when the context
    /// is compacted.
    in_turn: BTreeSet<u64>,
    heard: Vec<Message>,
    /// What was said in the turns that this one carries on. Betty no longer repeats that.
    earlier: Vec<Message>,
    /// How many turns in a row ran out of steps.
    long_turns: u32,
    /// What to tell it first, when its work was cut off.
    resume: Option<String>,
    /// It has been given something to do.
    woken: bool,
    /// Who has been renamed since it was last written to; it hears with its next message, so a new name wakes nobody.
    news: Vec<String>,
    /// It has told somebody how it is going since it was last written to, and the calls that may be about to.
    posted: bool,
    telling: BTreeSet<String>,
    woken_by: BTreeSet<String>,
    reply: String,
    /// How much of it came with finished calls to the model.
    settled: usize,
    thinking: usize,
    last_event: Instant,
    /// The calls that are running, or wait for somebody's yes. Betty sees to it that none runs for ever.
    calls: BTreeSet<String>,
    /// Its model has something to read, and hasn't said anything since. How much there is, about, in tokens.
    reading: bool,
    to_read: u64,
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
            choosing: false,
            stopped: false,
            meter: Default::default(),
            takes_messages: false,
            queue: Vec::new(),
            sent: Vec::new(),
            count: 0,
            gathering: false,
            in_turn: BTreeSet::new(),
            heard: Vec::new(),
            earlier: Vec::new(),
            long_turns: 0,
            resume: None,
            woken: false,
            news: Vec::new(),
            posted: false,
            telling: BTreeSet::new(),
            woken_by: BTreeSet::new(),
            reply: String::new(),
            settled: 0,
            thinking: 0,
            last_event: Instant::now(),
            calls: BTreeSet::new(),
            reading: false,
            to_read: 0,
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

    /// What an event says about why it may be quiet from here on: a tool is running, or its model is reading.
    fn follow(&mut self, event: &Value) {
        let s = |k: &str| event.get(k).and_then(Value::as_str).unwrap_or("");
        let n = |k: &str| event.get(k).and_then(Value::as_u64).unwrap_or(0);
        self.last_event = Instant::now();
        match s("type") {
            "thinking" | "text" | "tool_progress" => self.reading = false,
            "tool_call" => {
                self.reading = false;
                self.calls.insert(s("id").to_string());
            }
            "tool_result" => {
                self.reading = true;
                self.calls.remove(s("id"));
                self.to_read += s("output").len() as u64 / 4;
            }
            "ready" => self.to_read = self.to_read.max(n("opening_tokens")),
            "step" => {
                let used = |k| event.pointer(k).and_then(Value::as_u64).unwrap_or(0);
                self.to_read = used("/usage/prompt_tokens") + used("/usage/completion_tokens");
            }
            "turn_start" => {
                self.reading = true;
                self.calls.clear();
                self.to_read += s("text").len() as u64 / 4;
            }
            _ => {}
        }
    }

    /// Whether it has been `quiet` for longer than its work explains, `stall` being how long is too long for a model
    /// that was writing. A tool may take its time, and so may a slow computer with a long conversation to read.
    fn is_stuck(&self, quiet: Duration, stall: Duration) -> bool {
        let reading = if self.reading {
            self.meter.to_read(self.to_read)
        } else {
            Duration::ZERO
        };
        self.busy
            // A big model takes minutes to load: waiting for it is no standstill.
            && !self.care.waiting
            && self.calls.is_empty()
            && quiet > stall + reading
    }

    /// Whether it has nothing to do and nothing to read, and could start on something.
    fn is_free(&self) -> bool {
        self.ready
            && self.agent.is_some()
            && !self.busy
            && !self.stopped
            && self.care.trouble.is_none()
            && self.queue.is_empty()
            && self.resume.is_none()
    }

    /// Write to its Betty: a request when it is idle, a message for its model when it is at work. Gives the messages back
    /// when its Betty has just ended.
    fn send(
        &mut self,
        text: String,
        messages: Vec<Message>,
        tasks: Vec<u64>,
        carries_on: bool,
    ) -> Result<(), (Vec<Message>, bool)> {
        self.count += 1;
        let (id, request) = (self.count.to_string(), !self.busy);
        let line = if request {
            json!({"type": "request", "text": text})
        } else {
            json!({"type": "message", "id": id, "text": text})
        };
        if !matches!(self.agent.as_ref().map(|a| a.send(&line)), Some(Ok(()))) {
            return Err((messages, carries_on));
        }
        self.busy = true;
        self.sent.push(Sent {
            id,
            messages,
            tasks,
            request,
            carries_on,
        });
        Ok(())
    }

    /// A turn starts: with something new, or to carry on with what the last one was doing.
    fn begin(&mut self, carries_on: bool) {
        self.in_turn.clear();
        if carries_on {
            self.earlier.append(&mut self.heard);
        } else {
            self.earlier.clear();
            self.heard.clear();
            self.woken_by.clear();
        }
    }

    /// Its Betty ended. What it was sent and hadn't read waits for the next one.
    fn take_back(&mut self) {
        self.choosing = false;
        for s in std::mem::take(&mut self.sent).into_iter().rev() {
            self.care.cut_off |= s.request && s.carries_on;
            self.queue.splice(0..0, s.messages);
        }
        self.gathering = false;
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
    /// What was unfinished when the coordinator was last told that nobody is at work.
    quiet: Mutex<String>,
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
            quiet: Mutex::new(String::new()),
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
                    pace: pace::before(&spec.host, &spec.profile),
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
                // What is posted in one go (a task is done, so the next can start) is read in one go.
                tokio::time::sleep(Duration::from_millis(50)).await;
                let mut news = vec![m];
                while let Ok(m) = delivered.try_recv() {
                    news.push(m);
                }
                s.deliver(news);
            }
        });
        // Point whoever is free to the open tasks, when the list has changed or somebody has got free.
        let s = Arc::downgrade(&swarm);
        tauri::async_runtime::spawn(async move {
            // Looks up now and then, so a stopped swarm and the files on its board aren't kept.
            while let Some(board) = s.upgrade().map(|s| s.board.clone()) {
                let changed = board.changed.notified();
                if tokio::time::timeout(Duration::from_secs(5), changed)
                    .await
                    .is_err()
                {
                    continue;
                }
                // A coordinator hands out work piece by piece. What it gives somebody goes first.
                tokio::time::sleep(Duration::from_secs(1)).await;
                if let Some(s) = s.upgrade() {
                    s.point();
                }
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
                s.watch_quiet();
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
            l.calls.clear();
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
            let (which, them, whose) = if open.len() == 1 {
                ("this task", "it", "its")
            } else {
                ("these tasks", "them", "each one's")
            };
            format!(
                "{text}\n\nIt had {which}: {}. To give {them} to somebody else, call board_change with {whose} id and \
                 `to` (\"anyone\" for whoever is free first).",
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
            l.follow(&event);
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
                let hears;
                let failed = {
                    let mut g = self.live.lock().unwrap();
                    let Some(l) = g.get_mut(name) else { return };
                    l.ready = true;
                    l.takes_messages = event.get("takes_messages") == Some(&Value::Bool(true));
                    hears = l.takes_messages;
                    l.session = Some(s("session")).filter(|s| !s.is_empty());
                    l.care.failed.take()
                };
                self.board.update(name, |a| {
                    a.context_max = ctx;
                    a.context_used = a.context_used.max(opening);
                    a.pages = pages;
                    a.hears_at_work = hears;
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
                        // Betty also starts one by itself, with what came too late for the last.
                        l.busy = true;
                        l.stopped = false;
                        l.gathering = false;
                        if let Some(at) = l.sent.iter().position(|s| s.request) {
                            let sent = l.sent.remove(at);
                            l.begin(sent.carries_on);
                            self.has_read(name, l, sent);
                        }
                        l.thinking = 0;
                        l.reply.clear();
                        l.settled = 0;
                        l.posted = false;
                        l.telling.clear();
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
                self.flush(name);
            }
            "message_read" => {
                let id = s("id");
                let mut g = self.live.lock().unwrap();
                let Some(l) = g.get_mut(name) else { return };
                let Some(at) = l.sent.iter().position(|s| !s.request && s.id == id) else {
                    return;
                };
                let sent = l.sent.remove(at);
                if event.get("while_working") == Some(&Value::Bool(true)) {
                    // Whoever wrote is owed a word on this too, and what was said before it is no answer to it.
                    if sent.messages.iter().any(|m| m.kind != "system")
                        && std::mem::take(&mut l.posted)
                    {
                        l.reply.clear();
                        l.settled = 0;
                    }
                } else if !std::mem::replace(&mut l.gathering, true) {
                    l.begin(sent.carries_on);
                }
                self.has_read(name, l, sent);
            }
            "compacted" => self.remind(name),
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
                            Some("done" | "blocked" | "open")
                        ));
                if told && let Some(l) = self.live.lock().unwrap().get_mut(name) {
                    l.telling.insert(s("id"));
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
            "tool_result" => {
                let ok = event.get("ok") == Some(&Value::Bool(true));
                if let Some(l) = self.live.lock().unwrap().get_mut(name) {
                    // One that was refused has told nobody anything.
                    l.posted |= l.telling.remove(&s("id")) && ok;
                    if ok && s("name").ends_with("board_take") {
                        // A new piece of work in the same turn. It is reported by itself, and has a turn's steps of its
                        // own.
                        l.posted = false;
                        l.reply.clear();
                        l.settled = 0;
                        l.long_turns = 0;
                    }
                }
                if event.get("ok") == Some(&Value::Bool(false)) {
                    let out: String = s("output").chars().take(240).collect();
                    self.board
                        .activity(name, "error", &format!("{} failed: {out}", s("name")));
                }
            }
            "step" => {
                let u = event.get("usage").cloned().unwrap_or_default();
                let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
                let f = |k: &str| u.get(k).and_then(Value::as_f64);
                let used = n("prompt_tokens") + n("completion_tokens");
                let pace = {
                    let mut g = self.live.lock().unwrap();
                    g.get_mut(name).and_then(|l| l.meter.add(&u))
                };
                self.board.update(name, |a| {
                    a.context_used = used;
                    a.pace = pace.or(a.pace);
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
        let (reply, owed, goes_on, idle) = {
            let mut g = self.live.lock().unwrap();
            let Some(l) = g.get_mut(name) else { return };
            // What it was sent and hasn't read starts its next turn, unless this one failed.
            l.busy = reason != "error" && !l.sent.is_empty();
            l.choosing = false;
            l.stopped = reason == "cancelled";
            if let Some(p) = l.meter.pace() {
                pace::keep(&l.spec.host, &l.spec.profile, p);
            }
            l.care.waiting = false;
            l.care.cut_off = reason == "error";
            if reason != "error" && reason != "cancelled" {
                l.care.tries = 0;
            }
            let goes_on = reason == "max_steps" && l.long_turns < MORE_TURNS;
            if goes_on {
                l.long_turns += 1;
                l.resume = Some(OUT_OF_STEPS.into());
            } else {
                l.long_turns = 0;
            }
            let idle = !l.busy && l.resume.is_none() && l.queue.is_empty();
            let reply = std::mem::take(&mut l.reply).trim().to_string();
            // A worker owes whoever gave it work a report, and every agent owes the person an answer. What it was
            // saying when its turn was cut short is neither.
            let owed: Vec<String> =
                if l.posted || reply.is_empty() || !["done", "length"].contains(&reason.as_str()) {
                    Vec::new()
                } else {
                    let worker = l.spec.role == "worker";
                    let mut owed: Vec<String> = l
                        .woken_by
                        .iter()
                        .filter(|w| *w == "person" || (worker && **w == self.coordinator))
                        .cloned()
                        .collect();
                    // Nobody woke one that took a task from the list, but it is waited for all the same.
                    if worker
                        && !owed.contains(&self.coordinator)
                        && !self.board.under_way(name).is_empty()
                    {
                        owed.push(self.coordinator.clone());
                    }
                    owed
                };
            (reply, owed, goes_on, idle)
        };
        if !reply.is_empty() {
            self.board.activity(name, "reply", &reply);
        }
        let called = self.board.called(name);
        for who in owed {
            let text: String = reply.chars().take(8000).collect();
            let how = if reason == "length" {
                "whose answer was cut off"
            } else {
                "which ended its turn without posting"
            };
            self.board.post(
                name,
                &who,
                &format!("{text}\n\n(posted for {called}, {how})"),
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
        let steps = event.get("steps").and_then(Value::as_u64).unwrap_or(0);
        if goes_on {
            self.tell_of(name, &format!(
                "{called} has worked for {steps} steps without finishing, the most one turn may have. It goes on by \
                 itself, and was told to hand over first what is usable."
            ));
        } else if reason == "max_steps" {
            self.tell_of(name, &format!(
                "{called} ran out of steps {} times in a row without finishing, so it has stopped. Files it hasn't \
                 put on the board are in its own folder. It goes on when somebody writes to it.{}",
                MORE_TURNS + 1,
                self.has_open(name)
            ));
        } else if reason == "cancelled" && idle && name != self.coordinator {
            let open = self.has_open(name);
            if !open.is_empty() {
                self.tell_of(name, &format!(
                    "{called}'s turn was stopped, and it does nothing until somebody writes to it.{open}"
                ));
            }
        }
        self.flush(name);
        self.board.changed.notify_one();
    }

    /// Point agents with nothing to do to the open tasks: as many agents as there are tasks that can start, the quickest
    /// first. Each is asked about a task once, and may leave it. The coordinator isn't asked: it knows the list, and
    /// what it does itself is up to it.
    fn point(&self) {
        if self.is_stopping() {
            return;
        }
        let mut free = Vec::new();
        let mut asked = 0;
        for (name, l) in self.live.lock().unwrap().iter() {
            if l.spec.role != "worker" || !self.board.under_way(name).is_empty() {
                continue;
            }
            asked += usize::from(l.choosing);
            if l.is_free() {
                let pace = self.board.agent(name).and_then(|a| a.pace);
                free.push((name.clone(), pace.unwrap_or_default().writes));
            }
        }
        free.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mut left = self.board.ready().saturating_sub(asked);
        for (name, _) in free {
            if left == 0 {
                return;
            }
            let mut g = self.live.lock().unwrap();
            let Some(l) = g.get_mut(&name).filter(|l| l.is_free()) else {
                continue;
            };
            let Some(text) = self.board.offer(&name) else {
                continue;
            };
            if l.send(text, Vec::new(), Vec::new(), false).is_err() {
                // Its Betty has just ended. It is asked again when it is back.
                self.board.not_offered(&name);
                continue;
            }
            l.woken = true;
            l.choosing = true;
            left -= 1;
        }
    }

    /// Work can stop with tasks still on the list: everyone who was asked left them, or what they wait for is blocked.
    /// The coordinator is told, once for every state the list is in.
    fn watch_quiet(&self) {
        {
            let g = self.live.lock().unwrap();
            let well = g
                .get(&self.coordinator)
                .is_some_and(|l| l.woken && l.is_free());
            if !well
                || g.values().any(|l| {
                    l.at_work()
                        || l.stopped
                        || !l.queue.is_empty()
                        || l.last_event.elapsed() < QUIET
                })
            {
                return;
            }
        }
        let left = self.board.unfinished();
        if left.is_empty()
            || std::mem::replace(&mut *self.quiet.lock().unwrap(), left.clone()) == left
        {
            return;
        }
        let person = self.board.called("person");
        let text = format!(
            "Nobody is at work, and these tasks aren't done:\n{left}\n\nGet them going: do one yourself, give it to \
             somebody, or take what isn't needed off the list (board_task). If you are waiting for an answer from \
             {person}, just end your turn."
        );
        self.board.post("board", &self.coordinator, &text, "system");
    }

    /// The board's word about an agent to whoever has to know: the coordinator, or about the coordinator the person.
    fn tell_of(&self, about: &str, text: &str) {
        if about == self.coordinator {
            self.to_person(text);
        } else {
            self.board.post("board", &self.coordinator, text, "system");
        }
    }

    /// The tasks an agent still has, as a sentence to end a note with. Empty when there are none.
    fn has_open(&self, name: &str) -> String {
        let open: Vec<String> = self
            .board
            .open_tasks(name)
            .iter()
            .map(|t| format!("{} ({})", t.id, t.title))
            .collect();
        if open.is_empty() {
            String::new()
        } else {
            format!(" It still has {}.", open.join(", "))
        }
    }

    /// Messages posted on the board reach the agents they're for: as the answer to a question one of them is waiting on, at
    /// once as a request when the agent is idle, or between two steps when it is at work.
    fn deliver(self: &Arc<Self>, news: Vec<Message>) {
        let names: Vec<String> = self.live.lock().unwrap().keys().cloned().collect();
        let mut hears = BTreeSet::new();
        for m in news {
            for name in &names {
                if m.to != *name && (m.to != "all" || m.from == *name) {
                    continue;
                }
                if self.answers(name, &m) {
                    continue;
                }
                if let Some(l) = self.live.lock().unwrap().get_mut(name) {
                    l.queue.push(m.clone());
                }
                hears.insert(name);
            }
        }
        for name in hears {
            self.flush(name);
        }
    }

    /// Whether a message was the answer an agent is waiting for. Then it has been given to it.
    fn answers(&self, name: &str, m: &Message) -> bool {
        let Some(q) = self
            .board
            .agent(name)
            .and_then(|a| a.question)
            .filter(|q| q.to == m.from)
        else {
            return false;
        };
        let sent = self.live.lock().unwrap().get(name).and_then(|l| {
            l.agent
                .as_ref()
                .map(|a| a.send(&json!({"type": "answer", "id": q.id, "text": m.text})))
        });
        if !matches!(sent, Some(Ok(()))) {
            return false;
        }
        self.board.has_read(name, &[m.id]);
        self.board.update(name, |a| {
            a.question = None;
            a.detail = "answered; working".into();
        });
        true
    }

    /// Send an agent the messages waiting for it: as one request when it is idle, and as a message for its model to read
    /// between two steps when it is at work. An older Betty can't pass one on, so there they wait for the turn to end.
    fn flush(&self, name: &str) {
        let mut g = self.live.lock().unwrap();
        let Some(l) = g.get_mut(name) else { return };
        if !l.ready || l.agent.is_none() || l.care.holds() || (l.busy && !l.takes_messages) {
            return;
        }
        // Its turn hasn't begun yet. A message sent now could be read before the request that starts it.
        if l.sent.iter().any(|s| s.request) {
            return;
        }
        // What it has read on the board already isn't news. Told again after its turn, it would be taken for the latest
        // word on what to do.
        l.queue.retain(|m| !self.is_known(name, m));
        // Word of the others' health is no reason to wake one that hasn't been given anything to do yet.
        let worth_it = l.queue.iter().any(|m| l.woken || m.kind != "system");
        if l.resume.is_none() && !worth_it {
            return;
        }
        l.woken = true;
        let resume = l.resume.take();
        let messages = std::mem::take(&mut l.queue);
        let news = std::mem::take(&mut l.news);
        let text = letter(&self.board, name, resume.as_deref(), news, &messages);
        let tasks = messages.iter().filter_map(|m| m.task).collect();
        if let Err((messages, carries_on)) = l.send(text, messages, tasks, resume.is_some()) {
            // Its Betty has just ended. They wait for the next one.
            l.queue = messages;
            l.resume = resume.filter(|_| carries_on);
        }
    }

    /// Whether an agent needn't be sent a message, because it has read it on the board. A piece of work it still has, a
    /// question somebody waits on and the person's own words are worth saying twice.
    fn is_known(&self, name: &str, m: &Message) -> bool {
        let still_open = match m.kind.as_str() {
            "task" => m
                .task
                .and_then(|id| self.board.task(id))
                .is_some_and(|t| t.owner == name && !t.is_over()),
            "question" => self
                .board
                .agent(&m.from)
                .is_some_and(|a| a.question.is_some()),
            _ => m.from == "person",
        };
        !still_open && self.board.was_read(name, m.id)
    }

    /// An agent's model has been given what it was sent.
    fn has_read(&self, name: &str, l: &mut Live, sent: Sent) {
        let ids: Vec<u64> = sent.messages.iter().map(|m| m.id).collect();
        self.board.has_read(name, &ids);
        for id in &sent.tasks {
            // A task given to it is under way from here.
            if self
                .board
                .task(*id)
                .is_some_and(|t| t.owner == name && t.status == "todo")
            {
                self.board.move_task(*id, "doing", None);
            }
        }
        l.in_turn.extend(sent.tasks);
        if sent.messages.iter().any(|m| m.kind != "system") {
            l.long_turns = 0;
        }
        let said = sent.messages.into_iter().filter(|m| m.from != "board");
        for m in said {
            l.woken_by.insert(m.from.clone());
            l.heard.push(m);
        }
    }

    /// An agent's context was summarised in the middle of its work. Betty's summary repeats what this turn's messages
    /// said. Anything from before that is told again here, since a summary tends to lose what was asked first: the tasks
    /// it still has, and what it was last told when this turn carries on an earlier one.
    fn remind(&self, name: &str) {
        let mut g = self.live.lock().unwrap();
        let Some(l) = g.get_mut(name) else { return };
        if !l.busy || !l.takes_messages {
            return;
        }
        let mut open = self.board.open_tasks(name);
        open.retain(|t| !l.in_turn.contains(&t.id));
        let mut said = std::mem::take(&mut l.earlier);
        said.retain(|m| m.task.is_none());
        said.drain(..said.len().saturating_sub(MESSAGES_AGAIN));
        let Some(text) = reminder(&open, &said, |id| self.board.called(id)) else {
            return;
        };
        let tasks = open.iter().map(|t| t.id).collect();
        let _ = l.send(text, Vec::new(), tasks, true);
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
                    l.agent.is_some()
                        && !l.stalled
                        && l.is_stuck(l.last_event.elapsed(), self.stall)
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

    /// The person puts a task on the shared list: for an agent, or (`to` empty) for whoever is free.
    pub fn add_task(&self, to: &str, title: &str, detail: &str) -> Result<(), String> {
        let owner = match to.trim() {
            "" => String::new(),
            to => self
                .board
                .who(to)
                .filter(|w| self.board.agent(w).is_some())
                .ok_or_else(|| format!("No agent called {to}."))?,
        };
        let new = board::New {
            owner,
            title: title.into(),
            detail: detail.into(),
            ..Default::default()
        };
        self.board.add_task("person", new).map(|_| ())
    }

    /// The person moves a task: `open` (back on the list, for whoever is free) or `dropped` (not needed any more).
    pub fn set_task(&self, id: u64, status: &str) -> Result<(), String> {
        match self.board.set_task("person", id, status, "") {
            (_, false) => Ok(()),
            (why, true) => Err(why),
        }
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
    fn a_long_command_and_a_long_read_are_no_standstill() {
        let spec: Result<AgentSpec, _> = serde_json::from_value(
            json!({"name": "helper", "role": "worker", "profile": "p", "workdir": "~"}),
        );
        let mut l = Live::new(spec.unwrap(), "key".into());
        let stall = Duration::from_secs(300);
        let minutes = |n: u64| Duration::from_secs(n * 60);
        l.busy = true;
        l.follow(&json!({"type": "turn_start", "text": "Build it."}));
        l.follow(&json!({"type": "thinking", "delta": "Hm"}));
        assert!(!l.is_stuck(minutes(4), stall));
        assert!(l.is_stuck(minutes(6), stall), "its model fell silent");

        l.follow(&json!({"type": "tool_call", "id": "a", "name": "bash"}));
        l.follow(&json!({"type": "tool_call", "id": "b", "name": "bash"}));
        l.follow(&json!({"type": "tool_result", "id": "a", "ok": true, "output": ""}));
        assert!(!l.is_stuck(minutes(30), stall), "one still runs");
        l.follow(&json!({"type": "tool_result", "id": "b", "ok": true, "output": ""}));
        assert!(l.is_stuck(minutes(6), stall));

        // 40,000 tokens at 100 a second take more than six minutes.
        let usage = json!({"prompt_tokens": 39_000, "completion_tokens": 1000, "read_tps": 100.0});
        l.meter.add(&usage);
        l.follow(&json!({"type": "step", "usage": usage}));
        assert!(!l.is_stuck(minutes(11), stall));
        assert!(l.is_stuck(minutes(12), stall));
        l.follow(&json!({"type": "text", "delta": "Now"}));
        assert!(l.is_stuck(minutes(6), stall), "it has begun to write");
    }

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

    fn message(id: u64, from: &str, text: &str) -> Message {
        Message {
            id,
            ts: 0.0,
            from: from.into(),
            to: "w".into(),
            text: text.into(),
            kind: "message".into(),
            task: None,
            read: Vec::new(),
        }
    }

    #[test]
    fn a_turn_that_carries_on_keeps_what_was_said_before() {
        let spec = serde_json::from_value(
            json!({"name": "w", "role": "worker", "profile": "p", "workdir": "~/w"}),
        );
        let mut l = Live::new(spec.unwrap(), "key".into());
        l.heard.push(message(8, "lead", "hand it over"));
        l.in_turn.insert(2);
        l.woken_by.insert("lead".into());
        // Its turn ran out of steps. Betty's summary will no longer have this turn's messages, so they are kept here.
        l.begin(true);
        assert!(l.in_turn.is_empty() && l.heard.is_empty());
        assert_eq!(l.earlier.len(), 1);
        assert!(l.woken_by.contains("lead"));
        l.begin(false);
        assert!(l.earlier.is_empty() && l.woken_by.is_empty());
    }

    #[test]
    fn what_a_died_betty_had_not_read_goes_to_the_next_one_in_order() {
        let spec = serde_json::from_value(
            json!({"name": "w", "role": "worker", "profile": "p", "workdir": "~/w"}),
        );
        let mut l = Live::new(spec.unwrap(), "key".into());
        for id in [3, 4] {
            l.sent.push(Sent {
                id: id.to_string(),
                messages: vec![message(id, "lead", "")],
                tasks: Vec::new(),
                request: false,
                carries_on: false,
            });
        }
        l.queue.push(message(5, "lead", ""));
        l.take_back();
        assert_eq!(l.queue.iter().map(|m| m.id).collect::<Vec<_>>(), [3, 4, 5]);
        assert!(l.sent.is_empty());
    }

    #[test]
    fn the_only_numbers_an_agent_reads_are_those_of_its_tasks() {
        let (tx, mut sent) = mpsc::unbounded_channel();
        let b = Board::new(Arc::new(|_, _| ()), tx);
        for (id, role) in [("lead", "coordinator"), ("w", "worker")] {
            let info = AgentInfo {
                name: id.into(),
                role: role.into(),
                ..Default::default()
            };
            b.add_agent(info, format!("key-{id}"));
        }
        b.rename("person", "Sam").unwrap();
        let first = b.post("person", "lead", "Build it.", "message");
        assert_eq!(
            letter(&b, "lead", None, Vec::new(), &[first]),
            "New on the board for you:\n\nFrom Sam, the person you work for:\nBuild it.\n\n\
             (You are lead. If something here needs an answer, give it on the board with board_post.)"
        );
        // It is the second message and the first task. Only the task's number is told.
        let new = board::New {
            owner: "w".into(),
            title: "the look".into(),
            detail: "look.css".into(),
            ..Default::default()
        };
        b.add_task("lead", new).unwrap();
        let given = std::iter::from_fn(|| sent.try_recv().ok()).last().unwrap();
        assert_eq!((given.id, given.task), (2, Some(1)));
        assert_eq!(
            letter(&b, "w", None, Vec::new(), &[given]),
            "New on the board for you:\n\nFrom lead:\nTask 1: the look\n\nlook.css\n\n\
             (You are w, and task 1 is yours. When it is done or blocked, call board_task with id 1. For anything else \
             there is board_post.)"
        );
        // What there is to say about a message comes with the name.
        let mut late = b.post("lead", "all", "Hand over what you have.", "message");
        late.ts -= 600.0;
        b.has_read("w", &[late.id]);
        let text = letter(&b, "w", Some("Carry on."), vec!["Hi.".into()], &[late]);
        assert!(
            text.starts_with(
                "Carry on.\n\nNew on the board for you:\n\n(Hi.)\n\n\
                 From lead (to everyone, 10 minutes ago, you have read this before):\nHand over"
            ),
            "{text}"
        );
        let note = b.post("board", "lead", "w is down.", "system");
        let text = letter(&b, "lead", None, Vec::new(), &[note]);
        assert!(
            text.contains("From the board (a note on the team's health):\nw is down."),
            "{text}"
        );
    }

    #[test]
    fn a_reminder_has_the_tasks_and_the_last_words() {
        assert_eq!(reminder(&[], &[], str::to_string), None);
        let task = board::Task {
            id: 2,
            title: "the shell".into(),
            detail: "x".repeat(TASK_AGAIN + 1),
            owner: "w".into(),
            by: "lead".into(),
            status: "doing".into(),
            ..Default::default()
        };
        let text = reminder(&[task], &[message(8, "lead", "hand it over")], |_| {
            "Ada".into()
        })
        .unwrap();
        let at = |what: &str| {
            text.find(what)
                .unwrap_or_else(|| panic!("{what} in {text}"))
        };
        assert!(at("Task 2: the shell") < at("There is more"));
        assert!(at("There is more") < at("From Ada:\nhand it over"));
    }
}
