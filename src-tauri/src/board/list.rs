//! The team's shared task list.
//!
//! A task is given to one agent, or left open for whoever is free first. An open one is taken with `board_take`, which
//! makes it that agent's alone: the list is behind one lock, so two agents can't both have it. It stays on the list
//! with its owner's name, so everyone sees what is being done and what isn't.
//!
//! A task can wait for others (`after`), and says which board files it makes or changes (`files`): an open task can't
//! be taken while somebody is at work on one of its files, since the two would have to be brought together. Whoever
//! calls one done before its files are there is asked for them, once: there can be a reason.
//!
//! Only whoever has a task, gave it or leads the team moves it, so an agent that goes by the wrong number closes nobody
//! else's. One that is on the list can be given to somebody else or changed there, rather than put on it a second time.

use super::{AgentInfo, Board, Inner, MAX_TEXT, now, since};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

/// One piece of work on the team's shared list.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub detail: String,
    /// Who does it. Empty while it is open, for whoever is free to take.
    pub owner: String,
    /// Who put it on the list.
    pub by: String,
    /// todo, doing, done, blocked, dropped (not needed any more)
    pub status: String,
    /// What its owner last said about it.
    pub note: String,
    /// The tasks that have to be done before this one can start.
    pub after: Vec<u64>,
    /// The board files it makes or changes.
    pub files: Vec<String>,
    pub ts: f64,
    /// When somebody began with it; 0 before that.
    pub began: f64,
    pub updated: f64,
    /// Its owner has been given it. A task that waits for others is given when they are done.
    #[serde(skip)]
    pub given: bool,
    /// Whoever called it done was asked for the files that weren't on the board.
    #[serde(skip)]
    pub asked: bool,
}

impl Task {
    pub fn is_over(&self) -> bool {
        self.status == "done" || self.status == "dropped"
    }

    pub fn is_open(&self) -> bool {
        self.owner.is_empty() && !self.is_over()
    }

    /// Somebody has it and can get on with it.
    fn is_under_way(&self) -> bool {
        !self.owner.is_empty() && self.given && (self.status == "todo" || self.status == "doing")
    }
}

/// A new task, before it is on the list.
#[derive(Default)]
pub struct New {
    /// Who is to do it; empty for whoever is free.
    pub owner: String,
    pub title: String,
    pub detail: String,
    pub after: Vec<u64>,
    pub files: Vec<String>,
}

/// What is to be different about a task that is on the list already. The rest of it stays as it is.
#[derive(Default, PartialEq)]
pub struct Change {
    /// Who does it from now on; empty for whoever is free.
    pub owner: Option<String>,
    pub title: Option<String>,
    /// It is added to what the task says: a model that is asked for what is different gives just that.
    pub detail: Option<String>,
    pub after: Option<Vec<u64>>,
    pub files: Option<Vec<String>>,
}

/// What an agent hears whose task isn't its own any more. Under its real name, a file that is half done would pass for the
/// one the task is to make.
const STOP: &str = "Stop working on it. If somebody can use what you have, put it on the board under another name.";

/// How long somebody slow is at a task before a quick one without work is worth a word, in seconds.
const A_WHILE: f64 = 120.0;

/// What keeps a task from starting.
#[derive(Debug, PartialEq)]
enum Hold {
    After(Vec<u64>),
    /// This file, which this task's owner is at work on.
    File(String, u64),
}

/// A file's name as names are compared.
fn file(name: &str) -> &str {
    name.trim().trim_start_matches("./")
}

/// Whether two titles say the same, apart from capitals and spaces. Not `plain`: "C parser" isn't "C++ parser".
fn same(a: &str, b: &str) -> bool {
    let words = |t: &str| -> Vec<String> { t.split_whitespace().map(str::to_lowercase).collect() };
    words(a) == words(b)
}

/// The files of a task, as they are kept.
fn tidy(files: &[String]) -> Vec<String> {
    let names = files.iter().map(|f| file(f).to_string());
    names.filter(|f| !f.is_empty()).take(40).collect()
}

/// Whether a file on the board is the one a task names, or in the folder it names. It can be in another folder there, and
/// models leave out its ending or add words of their own ("report.md (new)"), so this errs on the side of whoever made it.
fn is_there(named: &str, there: &str) -> bool {
    let (named, there) = (named.to_lowercase(), there.to_lowercase());
    let last = |f: &str| {
        f.trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string()
    };
    let (name, it) = (last(&named), last(&there));
    let without = it.split('.').next().unwrap_or("");
    there.split('/').any(|part| part == name)
        || named
            .split(|c: char| c.is_whitespace() || "()".contains(c))
            .filter(|w| !w.is_empty() && !w.ends_with('/'))
            .any(|w| last(w) == it || last(w) == without)
}

/// Whether a task waits for another one, or is that one: directly, or through those between them.
fn waits_for(list: &[Task], id: u64, other: u64) -> bool {
    let (mut seen, mut next) = (BTreeSet::new(), vec![id]);
    while let Some(id) = next.pop() {
        if id == other {
            return true;
        }
        if seen.insert(id) {
            next.extend(list.iter().filter(|t| t.id == id).flat_map(|t| &t.after));
        }
    }
    false
}

fn shared<'a>(a: &'a Task, b: &Task) -> Option<&'a str> {
    let theirs: BTreeSet<&str> = b.files.iter().map(|f| file(f)).collect();
    a.files.iter().map(|f| file(f)).find(|f| theirs.contains(f))
}

fn hold(list: &[Task], t: &Task) -> Option<Hold> {
    let waits: Vec<u64> = t
        .after
        .iter()
        .copied()
        .filter(|id| list.iter().any(|o| o.id == *id && !o.is_over()))
        .collect();
    if !waits.is_empty() {
        return Some(Hold::After(waits));
    }
    if !t.is_open() {
        return None;
    }
    list.iter()
        .filter(|o| o.id != t.id && o.is_under_way())
        .find_map(|o| shared(t, o).map(|f| Hold::File(f.into(), o.id)))
}

/// The open tasks that can start now, in the order they were put on the list.
fn ready(list: &[Task]) -> Vec<&Task> {
    list.iter()
        .filter(|t| t.is_open() && hold(list, t).is_none())
        .collect()
}

fn joined(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

impl Inner {
    fn is_coordinator(&self, id: &str) -> bool {
        self.agents.get(id).is_some_and(|a| a.role == "coordinator")
    }

    fn coordinator(&self) -> Option<&AgentInfo> {
        self.agents.values().find(|a| a.role == "coordinator")
    }

    /// Why a task can't start yet, as the end of a sentence. None once its owner has been given it, whatever has become of
    /// the ones before it since.
    fn held(&self, t: &Task) -> Option<String> {
        if t.given {
            return None;
        }
        let list = &self.tasks;
        Some(match hold(list, t)? {
            Hold::After(ids) => {
                let each: Vec<String> = list
                    .iter()
                    .filter(|o| ids.contains(&o.id))
                    .map(|o| match (o.owner.is_empty(), o.status.as_str()) {
                        (true, _) => format!("{} (open)", o.id),
                        (_, "blocked") => format!("{} ({}, blocked)", o.id, self.called(&o.owner)),
                        _ => format!("{} ({})", o.id, self.called(&o.owner)),
                    })
                    .collect();
                let are = if each.len() > 1 { "are" } else { "is" };
                format!("once {} {are} done", joined(&each))
            }
            Hold::File(f, id) => format!("once task {id} is done with {f}"),
        })
    }

    /// The tasks an agent has been given and that aren't over, the blocked ones too.
    fn has(&self, agent: &str) -> Vec<&Task> {
        let tasks = self.tasks.iter();
        tasks
            .filter(|t| t.owner == agent && t.given && !t.is_over())
            .collect()
    }

    fn is_busy(&self, agent: &str) -> bool {
        self.tasks
            .iter()
            .any(|t| t.owner == agent && t.is_under_way())
    }

    /// What an agent hears that moves a task which isn't its own. None when it may. It usually has the wrong number, so it
    /// is told its own.
    fn not_its_own(&self, agent: &str, t: &Task) -> Option<String> {
        if agent == "person"
            || self.is_coordinator(agent)
            || t.owner == agent
            || t.by == agent
            // Somebody with nothing else to do may have done an open one without taking it first.
            || (t.is_open() && !self.is_busy(agent))
        {
            return None;
        }
        let whose = if t.owner.is_empty() {
            "isn’t yours: nobody has taken it".to_string()
        } else {
            format!("is {}’s", self.called(&t.owner))
        };
        let own = match &self.has(agent)[..] {
            [] => format!(
                "You have none at the moment. If you did this one, tell {} (board_post).",
                self.coordinator().map_or("whoever gave it", |a| a.title())
            ),
            [one] => format!(
                "Yours is task {} ({}). If you mean that one, call board_task again with id {0}.",
                one.id, one.title
            ),
            more => {
                let each: Vec<String> = more
                    .iter()
                    .map(|t| format!("{} ({})", t.id, t.title))
                    .collect();
                format!(
                    "Yours are {}. If you mean one of those, call board_task again with its number.",
                    joined(&each)
                )
            }
        };
        Some(format!(
            "Task {} ({}) {whose}, so nothing was changed. {own}",
            t.id, t.title
        ))
    }

    /// The files a task was to make that aren't on the board, as in "a.js and b.js aren’t on the board".
    fn missing(&self, t: &Task) -> Option<String> {
        let missing: Vec<String> = t
            .files
            .iter()
            // All files of a kind can't be looked for by name.
            .filter(|f| !f.contains('*') && !self.files.keys().any(|there| is_there(f, there)))
            .cloned()
            .collect();
        match missing.len() {
            0 => None,
            1 => Some(format!("{} isn’t on the board", missing[0])),
            _ => Some(format!("{} aren’t on the board", joined(&missing))),
        }
    }

    /// What an agent hears that calls a task done while its files are `missing`. It is asked once. They may be too big for
    /// the board or not needed after all, and a model that can't do anything about it would be stuck.
    fn not_there_yet(&self, agent: &str, t: &Task, missing: &str) -> String {
        // It may be there by another name.
        let put: Vec<String> = self
            .files
            .iter()
            .filter(|(_, f)| f.by == agent && f.ts >= t.began)
            .map(|(name, _)| name.clone())
            .take(5)
            .collect();
        let put = if put.is_empty() {
            String::new()
        } else {
            format!(" (from you there is {})", joined(&put))
        };
        format!(
            "Task {} isn’t done yet: {missing}{put}. Use board_put_file, then mark the task done. If that can't be or \
             isn't needed, mark it done again and say why in `note`.",
            t.id
        )
    }

    /// The tasks that waited for one that isn't needed any more, and when they can start now, as the end of an answer.
    fn goes_on_without(&self, id: u64) -> String {
        let each: Vec<String> = self
            .tasks
            .iter()
            .filter(|t| !t.is_over() && !t.given && t.after.contains(&id))
            .map(|t| {
                let when = self.held(t).unwrap_or("now".into());
                format!("{} ({}) can start {when}", t.id, t.title)
            })
            .collect();
        if each.is_empty() {
            return String::new();
        }
        format!(
            " What waited for it goes on without it: {}.",
            each.join("; ")
        )
    }

    /// How many times as fast as the next one an agent writes, and who that is, when it is the quickest by far.
    fn outpaces(&self, agent: &str) -> Option<(f64, &AgentInfo)> {
        let speed = |a: &AgentInfo| a.pace.map_or(0.0, |p| p.writes);
        let next = self
            .agents
            .values()
            .filter(|a| a.name != agent && !a.is_unwell())
            .max_by(|a, b| speed(a).total_cmp(&speed(b)))
            .filter(|a| speed(a) > 0.0)?;
        let times = speed(self.agents.get(agent)?) / speed(next);
        (times >= 1.5).then_some((times, next))
    }

    /// For the coordinator, when `agent` has nothing to do: what somebody much slower has been at for a while. No advice
    /// with it: a small model takes that for the person's word, and follows it against what the person has asked for.
    fn slower_at(&self, agent: &str) -> Option<String> {
        let writes = |who: &str| Some(self.agents.get(who)?.pace?.writes).filter(|w| *w > 0.0);
        let quick = writes(agent)?;
        let (times, t) = self
            .tasks
            .iter()
            .filter(|t| t.is_under_way() && t.owner != agent && !self.is_coordinator(&t.owner))
            .filter(|t| t.began > 0.0 && now() - t.began >= A_WHILE)
            .filter_map(|t| Some((quick / writes(&t.owner)?, t)))
            .filter(|(times, _)| *times >= 3.0)
            .max_by(|(a, _), (b, _)| a.total_cmp(b))?;
        let writes = if self.is_coordinator(agent) {
            "you write".into()
        } else {
            format!("{} writes", self.called(agent))
        };
        Some(format!(
            "{} has been at task {} ({}) for {}, and {writes} {} as fast.",
            self.called(&t.owner),
            t.id,
            t.title,
            since(t.began),
            fold(times)
        ))
    }

    /// Who writes how fast, the quickest first, once more than one is known; and for a coordinator that is the quickest by
    /// far, what follows from it. Left to itself, it gives the longest piece to somebody slower and waits for them. Whether
    /// it should write that itself is its own call: the quickest model of a team is often the smallest.
    pub(super) fn speeds(&self, me: &str) -> String {
        let mut known: Vec<(&AgentInfo, f64)> = self
            .agents
            .values()
            .filter_map(|a| Some((a, a.pace?.writes)))
            .collect();
        if known.len() < 2 {
            return String::new();
        }
        known.sort_by(|a, b| b.1.total_cmp(&a.1));
        let each: Vec<String> = known
            .iter()
            .map(|(a, writes)| {
                let you = if a.name == me { " (you)" } else { "" };
                format!("{}{you} {writes:.0}", a.title())
            })
            .collect();
        let mut said = format!(
            "\n\nQuickest first, in tokens written per second: {}.",
            each.join(", ")
        );
        if let Some((times, next)) = self.outpaces(me).filter(|_| self.is_coordinator(me)) {
            said.push_str(&format!(
                " You write {} as fast as {}. If you are as good at it, the piece with the most to write, or the one \
                 the others wait for, is done soonest by you.",
                fold(times),
                next.title()
            ));
        }
        said
    }

    /// The open tasks that can start, a line each. Empty when there are none.
    fn ready_lines(&self, only: impl Fn(&Task) -> bool) -> String {
        ready(&self.tasks)
            .into_iter()
            .filter(|t| only(t))
            .map(|t| format!("\n- {}: {}{}", t.id, t.title, changes(t, "; changes ", "")))
            .collect()
    }

    /// Everything about a task, for whoever is to do it.
    fn whole(&self, t: &Task) -> String {
        let mut text = format!("Task {}: {}", t.id, t.title);
        if !t.detail.trim().is_empty() {
            text.push_str(&format!("\n\n{}", t.detail));
        }
        text.push_str(&changes(
            t,
            "\n\nIt makes or changes these board files: ",
            ".",
        ));
        // What was in somebody's way, why it is open again, or how far it had got.
        if !t.note.is_empty() {
            text.push_str(&format!("\n\nWhat was last said about it: {}", t.note));
        }
        let before: String = self
            .tasks
            .iter()
            .filter(|o| t.after.contains(&o.id) && o.status == "done" && !o.note.is_empty())
            .map(|o| {
                let note: String = o.note.chars().take(600).collect();
                format!(
                    "\n- {} ({}, {}): {note}",
                    o.id,
                    o.title,
                    self.called(&o.owner)
                )
            })
            .collect();
        if !before.is_empty() {
            text.push_str(&format!("\n\nWhat the tasks before it left:{before}"));
        }
        text
    }
}

/// How many times as fast: "4 times", or "1.6 times" where that says more.
fn fold(times: f64) -> String {
    if times < 2.95 {
        format!("{times:.1} times")
    } else {
        format!("{times:.0} times")
    }
}

fn changes(t: &Task, before: &str, end: &str) -> String {
    if t.files.is_empty() {
        String::new()
    } else {
        format!("{before}{}{end}", t.files.join(", "))
    }
}

impl Board {
    fn show(&self, t: &Task) {
        self.emit(serde_json::json!({"type": "task", "task": t}));
    }

    /// Put a piece of work on the list. Whoever is to do it is told as soon as it can start (unless it gave the piece to
    /// itself, and can start right away).
    pub fn add_task(&self, by: &str, new: New) -> Result<Task, String> {
        let title: String = new.title.trim().chars().take(160).collect();
        if title.is_empty() {
            return Err("Give the task a short title.".into());
        }
        let task = {
            let mut g = self.inner.lock().unwrap();
            g.are_known(&new.after)?;
            // Put there a second time, it would be done twice, and what waits for the first would wait for ever.
            let twin = g
                .tasks
                .iter()
                .find(|t| by != "person" && !t.is_over() && same(&t.title, &title));
            if let Some(t) = twin {
                return Err(format!(
                    "Task {} on the list has this title already. To give that one to somebody or to change it, call \
                     board_change with id {0}. If this is another piece of work, give it a title of its own.",
                    t.id
                ));
            }
            let mut t = Task {
                id: g.tasks.last().map_or(1, |t| t.id + 1),
                title,
                detail: new.detail.chars().take(MAX_TEXT).collect(),
                owner: new.owner,
                by: by.into(),
                status: "todo".into(),
                after: new.after,
                files: tidy(&new.files),
                ts: now(),
                updated: now(),
                ..Default::default()
            };
            t.given = !t.owner.is_empty() && hold(&g.tasks, &t).is_none();
            if t.given && t.owner == by {
                t.status = "doing".into();
                t.began = now();
            }
            g.tasks.push(t.clone());
            t
        };
        self.show(&task);
        if task.given && task.owner != by {
            self.hand(by, &task);
        }
        self.changed.notify_one();
        Ok(task)
    }

    /// What somebody hears who moves a task that was finished while they were deciding about it. Word of that hasn't
    /// reached them yet, so what they want was meant for an unfinished one, and carrying it out would have the work done
    /// twice. They hear it here; when they ask again, they mean it.
    fn done_meanwhile(&self, who: &str, t: &Task) -> Option<String> {
        if who == "person" || t.status != "done" {
            return None;
        }
        let word = {
            let g = self.inner.lock().unwrap();
            let news = g.messages.iter().rev().find(|m| {
                m.task == Some(t.id)
                    && m.to == who
                    && m.ts >= t.updated
                    && !m.read.iter().any(|r| r == who)
            });
            news?.clone()
        };
        self.has_read(who, &[word.id]);
        let note = Some(t.note.trim()).filter(|n| !n.is_empty());
        Some(format!(
            "Nothing is changed, because task {} ({}) is done: {} finished it {} ago, and you hadn’t heard yet.{}\n\nIf \
             it is to be done again all the same, call this once more.",
            t.id,
            t.title,
            self.called(&word.from),
            since(word.ts),
            note.map_or(String::new(), |n| format!("\n\n{n}"))
        ))
    }

    /// Change a task that is on the list: who does it, what it says, what it waits for. Everybody that concerns is told.
    /// One that was over is to be done again.
    pub fn change_task(&self, by: &str, id: u64, new: Change) -> Result<Task, String> {
        if new == Change::default() {
            return Err(format!(
                "Say what is to be different about task {id}: `to`, `title`, `detail`, `after` or `files`."
            ));
        }
        if let Some(done) = self.task(id).and_then(|t| self.done_meanwhile(by, &t)) {
            return Err(done);
        }
        let given = new.owner.is_some();
        let (was, task, until, stopped) = {
            let mut g = self.inner.lock().unwrap();
            let at = g.tasks.iter().position(|t| t.id == id);
            let at = at.ok_or(format!("There is no task {id} (see board_tasks)."))?;
            let was = g.tasks[at].clone();
            if by != "person" && !g.is_coordinator(by) && was.by != by {
                let who = g.coordinator().map_or("whoever gave it", |a| a.title());
                return Err(format!(
                    "Task {id} is changed by whoever put it on the list, or by whoever coordinates. Ask {who}."
                ));
            }
            let mut t = was.clone();
            if let Some(after) = new.after {
                g.are_known(&after)?;
                if let Some(other) = after.iter().find(|a| waits_for(&g.tasks, **a, id)) {
                    return Err(if *other == id {
                        "A task can’t wait for itself.".into()
                    } else {
                        format!(
                            "Task {other} waits for task {id}, so each would wait for the other."
                        )
                    });
                }
                t.after = after;
            }
            if let Some(title) = new.title {
                t.title = title.trim().chars().take(160).collect();
            }
            if let Some(new) = new.detail {
                let (said, new) = (t.detail.trim(), new.trim());
                let all = if new.contains(said) {
                    new.to_string()
                } else {
                    format!("{said}\n\nChanged since: {new}")
                };
                t.detail = all.chars().take(MAX_TEXT).collect();
            }
            if let Some(files) = new.files {
                t.files = tidy(&files);
            }
            if let Some(owner) = new.owner {
                t.owner = owner;
            }
            // For somebody else, or once more: it begins afresh. Otherwise it goes on, unless what it waits for is new.
            if t.owner != was.owner || was.is_over() || was.status == "blocked" {
                t.status = "todo".into();
                t.began = 0.0;
                (t.given, t.asked) = (false, false);
            }
            t.given &= t.after == was.after;
            let until = g.held(&t);
            t.given = !t.owner.is_empty() && until.is_none();
            if t.given && t.owner == by && t.status == "todo" {
                t.status = "doing".into();
                t.began = now();
            } else if !t.given {
                t.status = "todo".into();
            }
            t.updated = now();
            g.tasks[at] = t.clone();
            if t.is_open() {
                g.ask_again(id, by);
            }
            let stopped = g.agents.get(&t.owner).is_some_and(|a| a.status == "idle");
            (was, t, until, stopped)
        };
        self.show(&task);
        let about = format!("Task {id} ({})", was.title);
        let had = was.given && !was.is_over();
        if had && was.owner != task.owner && was.owner != by {
            let whose = match task.owner.as_str() {
                "" => "is open for whoever is free now".to_string(),
                o => format!("is {}’s now", self.called(o)),
            };
            let text = format!("{about} {whose}. {STOP}");
            self.post(by, &was.owner, &text, "message");
        }
        let says = |t: &Task| (t.title.clone(), t.detail.clone(), t.files.clone());
        let knows = had && was.owner == task.owner && was.status != "blocked";
        match until {
            _ if task.owner.is_empty() || task.owner == by => {}
            None if !knows => self.hand(by, &task),
            Some(until) if knows => {
                let text = format!(
                    "{about} has to wait after all. Leave it for now: you are given it again {until}."
                );
                self.post(by, &task.owner, &text, "message");
            }
            None if says(&task) != says(&was) => {
                let all = self.inner.lock().unwrap().whole(&task);
                let text = format!("Task {id} has changed. This is all of it now.\n\n{all}");
                self.post_about(by, &task.owner, &text, "task", Some(id));
            }
            // It is to go on with what it had stopped doing.
            None if given && stopped => self.hand(by, &task),
            _ => {}
        }
        self.changed.notify_one();
        Ok(task)
    }

    /// What to tell whoever put a task on the list, or changed one there: what it `was` before. `when`: when its owner reads
    /// it.
    pub(super) fn added(&self, by: &str, t: &Task, was: Option<&Task>, when: &str) -> String {
        let g = self.inner.lock().unwrap();
        let leads = g.is_coordinator(by);
        let how = was.map_or("on the list", |_| "changed");
        let mut said = format!("Task {} is {how}, ", t.id);
        said.push_str(&match (g.held(t), t.owner.as_str()) {
            (None, "") => "open for whoever is free first.".into(),
            (Some(until), "") => format!("open for whoever is free {until}."),
            (None, o) if o == by => "and it's yours.".into(),
            (None, o) => format!("and {} has it.{when}", g.called(o)),
            (Some(until), o) if o == by => {
                format!("and it's yours. You are told when it can start: {until}.")
            }
            (Some(until), o) => format!("and {} is given it {until}.", g.called(o)),
        });
        // Said in case it wasn't meant.
        if let Some(was) = was.filter(|w| !w.given && t.after.is_empty())
            && let Some(Hold::After(ids)) = hold(&g.tasks, was)
        {
            let ids: Vec<String> = ids.iter().map(u64::to_string).collect();
            said.push_str(&format!(" It no longer waits for {}.", joined(&ids)));
        }
        // Somebody who could be at work waits. Often only trying a piece out needs the one before it, not writing it.
        let idle = leads && !t.owner.is_empty() && !t.given && !g.is_busy(&t.owner);
        if idle && t.owner != by {
            said.push_str(&format!(
                " {} has nothing to do until then. If only running or checking it needs that, and not writing it, let it \
                 start now: board_change with id {} and an empty `after`.",
                g.called(&t.owner),
                t.id
            ));
        } else if idle && let Some((times, next)) = g.outpaces(by) {
            said.push_str(&format!(
                " You have nothing to do until then either, and you write {} as fast as {}, the next quickest. If you \
                 are as good at it, do the piece with the most to write, or the one the others wait for: board_take for \
                 an open one, board_change with your name for one you gave out.",
                fold(times),
                next.title()
            ));
        }
        // Giving it out all the same is up to whoever does. An open one isn't given out before that is over.
        let clash = g
            .tasks
            .iter()
            .filter(|o| !t.owner.is_empty() && o.owner != t.owner && o.is_under_way())
            .filter(|o| !waits_for(&g.tasks, t.id, o.id))
            .find_map(|o| shared(t, o).map(|f| (f.to_string(), o)));
        if let Some((f, o)) = clash {
            said.push_str(&format!(
                " Careful: {} is changing {f} too, for task {}. Whoever puts it on the board last overwrites the \
                 other's, so tell them who goes first, or use `after`.",
                g.called(&o.owner),
                o.id
            ));
        }
        // An open one for the same file is often the same piece, which was to be given to somebody.
        let twin = g
            .tasks
            .iter()
            .filter(|o| o.is_open() && !waits_for(&g.tasks, t.id, o.id))
            .find_map(|o| Some((shared(t, o)?, o)));
        if let Some((f, o)) = twin.filter(|_| !t.owner.is_empty()) {
            said.push_str(&format!(
                " Task {} ({}), which is open, is for {f} too. If that is the same piece, take it off the list \
                 (board_task, dropped). To give an open one to somebody, use board_change: then it isn't there twice.",
                o.id, o.title
            ));
        }
        if leads && ready(&g.tasks).is_empty() {
            let without: Vec<String> = g
                .agents
                .values()
                .filter(|a| a.role == "worker" && !a.is_unwell())
                .filter(|a| !g.is_busy(&a.name) && !(idle && a.name == t.owner))
                .map(|a| a.title().to_string())
                .collect();
            if !without.is_empty() {
                said.push_str(&format!(
                    " Without anything to do so far: {}.",
                    without.join(", ")
                ));
            }
        }
        said
    }

    /// Tell a task's owner that it can start: the word of whoever gives it out.
    fn hand(&self, from: &str, t: &Task) {
        if from == t.owner {
            let text = format!(
                "Task {} ({}), which is yours, can start now: what it waited for is done.",
                t.id, t.title
            );
            self.post_about("board", &t.owner, &text, "task", Some(t.id));
        } else {
            let text = self.inner.lock().unwrap().whole(t);
            self.post_about(from, &t.owner, &text, "task", Some(t.id));
        }
    }

    /// The tasks that can start now that others are over become their owners' to do. They are still to be told (`hand`).
    fn release(&self) -> Vec<Task> {
        let mut g = self.inner.lock().unwrap();
        let can: Vec<u64> = g
            .tasks
            .iter()
            .filter(|t| !t.owner.is_empty() && !t.given && !t.is_over())
            .filter(|t| hold(&g.tasks, t).is_none())
            .map(|t| t.id)
            .collect();
        let freed = g.tasks.iter_mut().filter(|t| can.contains(&t.id));
        freed
            .map(|t| {
                t.given = true;
                t.clone()
            })
            .collect()
    }

    /// Move a task on, and tell the app. None when there is no such task.
    pub fn move_task(&self, id: u64, status: &str, note: Option<&str>) -> Option<Task> {
        self.edit(id, |t| {
            t.status = status.into();
            if let Some(n) = note {
                t.note = n.chars().take(4000).collect();
            }
        })
    }

    fn edit(&self, id: u64, change: impl FnOnce(&mut Task)) -> Option<Task> {
        let mut g = self.inner.lock().unwrap();
        let t = g.tasks.iter_mut().find(|t| t.id == id)?;
        change(t);
        t.updated = now();
        if t.status == "doing" && t.began == 0.0 {
            t.began = t.updated;
        }
        let t = t.clone();
        drop(g);
        self.show(&t);
        Some(t)
    }

    pub fn task(&self, id: u64) -> Option<Task> {
        let g = self.inner.lock().unwrap();
        g.tasks.iter().find(|t| t.id == id).cloned()
    }

    /// The tasks an agent has that aren't over, as far as it knows of them.
    pub fn open_tasks(&self, owner: &str) -> Vec<Task> {
        let g = self.inner.lock().unwrap();
        g.tasks
            .iter()
            .filter(|t| t.owner == owner && !t.is_over() && (t.given || t.by == owner))
            .cloned()
            .collect()
    }

    /// The tasks an agent has and could be at work on.
    pub fn under_way(&self, owner: &str) -> Vec<Task> {
        let g = self.inner.lock().unwrap();
        g.tasks
            .iter()
            .filter(|t| t.owner == owner && t.is_under_way())
            .cloned()
            .collect()
    }

    /// The tasks that aren't over, a line each. Empty when there are none.
    pub fn unfinished(&self) -> String {
        let g = self.inner.lock().unwrap();
        let left: Vec<String> = g
            .tasks
            .iter()
            .filter(|t| !t.is_over())
            .map(|t| g.task_line(t, ""))
            .collect();
        left.join("\n")
    }

    /// How many open tasks could start now.
    pub fn ready(&self) -> usize {
        ready(&self.inner.lock().unwrap().tasks).len()
    }

    /// Whether all an agent can do is wait: others are at work, it has no task it can go on with, there is none to take,
    /// and nobody has asked it for anything since it last did something.
    pub(super) fn only_waits(&self, agent: &str) -> bool {
        let g = self.inner.lock().unwrap();
        let is_at_work = |own: bool| {
            let mut under_way = g.tasks.iter().filter(|t| t.is_under_way());
            under_way.any(|t| (t.owner == agent) == own)
        };
        let acted = g.acted.get(agent).copied().unwrap_or(0);
        let mut since = g.messages.iter().rev().take_while(|m| m.id >= acted);
        let is_asked = since
            .any(|m| m.kind == "message" && m.from != agent && (m.to == agent || m.to == "all"));
        is_at_work(false) && !is_at_work(true) && ready(&g.tasks).is_empty() && !is_asked
    }

    /// An open task becomes an agent's own: this one, or the first that can start. What to answer, and whether it is a
    /// refusal.
    pub fn take(&self, agent: &str, id: Option<u64>) -> (String, bool) {
        let (task, said) = {
            let mut g = self.inner.lock().unwrap();
            let others = |g: &Inner| match g.ready_lines(|_| true) {
                l if l.is_empty() => " No open task can start now.".to_string(),
                l => format!("\n\nOpen tasks that can start now:{l}"),
            };
            // One at a time, or the quickest would sit on the whole list. The coordinator has the job as a whole anyway.
            let has = g
                .tasks
                .iter()
                .find(|t| t.owner == agent && t.is_under_way() && Some(t.id) != id);
            if let Some(t) = has.filter(|_| !g.is_coordinator(agent)) {
                return (
                    format!(
                        "You still have task {} ({}). Mark it done with board_task first, or blocked when something is \
                         in the way.",
                        t.id, t.title
                    ),
                    true,
                );
            }
            let found = match id {
                None => ready(&g.tasks).first().map(|t| t.id),
                Some(id) => {
                    let why = match g.tasks.iter().find(|t| t.id == id) {
                        None => Some(format!("There is no task {id}.")),
                        Some(t) if t.is_over() => Some(format!("Task {id} is {}.", t.status)),
                        Some(t) if t.owner == agent && t.given => {
                            return (format!("It is yours already.\n\n{}", g.whole(t)), false);
                        }
                        Some(t) if !t.owner.is_empty() && t.owner != agent => {
                            Some(format!("Task {id} is {}’s.", g.called(&t.owner)))
                        }
                        Some(t) => g
                            .held(t)
                            .map(|when| format!("Task {id} can’t start yet, only {when}.")),
                    };
                    if let Some(why) = why {
                        return (why + &others(&g), true);
                    }
                    Some(id)
                }
            };
            let Some(id) = found else {
                return (
                    "No open task can start now. End your turn: you hear of it when there is something for you."
                        .into(),
                    true,
                );
            };
            let t = g.tasks.iter_mut().find(|t| t.id == id).unwrap();
            t.owner = agent.into();
            t.given = true;
            t.status = "doing".into();
            t.began = now();
            t.updated = now();
            let t = t.clone();
            let said = format!(
                "Task {id} is yours now, and nobody else will take it. Do it as if it had been given to you.\n\n{}",
                g.whole(&t)
            );
            (t, said)
        };
        self.show(&task);
        self.changed.notify_one();
        (said, false)
    }

    /// An agent (or the person: `who` is "person") moves a task on. What to answer, and whether it is a refusal.
    pub fn set_task(&self, who: &str, id: u64, status: &str, note: &str) -> (String, bool) {
        let Some(t) = self.task(id) else {
            return (
                "There is no task with that number (see board_tasks).".into(),
                true,
            );
        };
        let doing = ["doing", "in_progress"].contains(&status);
        if doing && (t.is_open() || (t.owner == who && !t.given)) {
            return self.take(who, Some(id));
        }
        if let Some(why) = self.inner.lock().unwrap().not_its_own(who, &t) {
            return (why, true);
        }
        let unawares = (status != "done").then(|| self.done_meanwhile(who, &t));
        if let Some(done) = unawares.flatten() {
            return (done, true);
        }
        let note = Some(note.trim()).filter(|n| !n.is_empty());
        let (leads, coordinator) = {
            let g = self.inner.lock().unwrap();
            (
                who == "person" || g.is_coordinator(who),
                g.coordinator().map(|a| a.name.clone()).unwrap_or_default(),
            )
        };
        let about = format!("Task {id} ({})", t.title);
        let because = note.map_or(String::new(), |n| format!("\n{n}"));
        match status {
            "todo" | "doing" | "in_progress" => {
                let status = if status == "todo" { "todo" } else { "doing" };
                self.move_task(id, status, note);
                let again = t.is_over() || t.status == "blocked";
                if t.owner.is_empty() || t.owner == who || !again {
                    return (format!("Task {id} is {status}."), false);
                }
                // Sent back to whoever made it, who is asked for its files as if it were new.
                self.ask_for_files(id, false);
                let owner = self.called(&t.owner);
                if note.is_none() {
                    let said = format!(
                        "Task {id} is {status}. {owner} isn’t told of that: say what is still to do with board_post."
                    );
                    return (said, false);
                }
                let text = format!("{about} isn’t finished:{because}");
                self.post_about(who, &t.owner, &text, "task", Some(id));
                (format!("Task {id} is {status}, and {owner} knows."), false)
            }
            "open" | "dropped" => {
                if !(leads || t.by == who || (status == "open" && t.owner == who)) {
                    return (
                        format!(
                            "That is for whoever has the task, gave it, or coordinates. Ask {}.",
                            self.called(&coordinator)
                        ),
                        true,
                    );
                }
                self.edit(id, |t| {
                    if status == "open" {
                        t.owner.clear();
                        (t.given, t.asked) = (false, false);
                        t.began = 0.0;
                    }
                    t.status = if status == "open" { "todo" } else { "dropped" }.into();
                    if let Some(n) = note {
                        t.note = n.chars().take(4000).collect();
                    }
                });
                let without = {
                    let mut g = self.inner.lock().unwrap();
                    if status == "open" {
                        g.ask_again(id, who);
                        String::new()
                    } else {
                        g.goes_on_without(id)
                    }
                };
                let said = if status == "open" {
                    "is back on the list, for whoever is free"
                } else {
                    "isn’t needed any more"
                };
                let stops = !t.owner.is_empty() && t.owner != who && t.given && !t.is_over();
                if stops {
                    let text = format!("{about} {said}. {STOP}{because}");
                    self.post(who, &t.owner, &text, "message");
                }
                if !leads && !coordinator.is_empty() && !(stops && t.owner == coordinator) {
                    self.post(
                        who,
                        &coordinator,
                        &format!("{about} {said}.{because}"),
                        "message",
                    );
                }
                self.release().iter().for_each(|t| self.hand(&t.by, t));
                self.changed.notify_one();
                (format!("Task {id} {said}.{without}"), false)
            }
            "done" | "blocked" => {
                if status == "blocked" && note.is_none() {
                    return ("Say in `note` what is in the way.".into(), true);
                }
                let missing = if status == "done" && who != "person" && !t.is_over() {
                    self.inner.lock().unwrap().missing(&t)
                } else {
                    None
                };
                if let Some(m) = missing.as_ref().filter(|_| !t.asked) {
                    self.ask_for_files(id, true);
                    return (self.inner.lock().unwrap().not_there_yet(who, &t, m), true);
                }
                // Somebody looked it over, and it is as done as it was. What its owner said about it is for whoever goes on
                // from there, so it stays.
                let accepted = status == "done" && t.status == "done" && t.owner != who;
                let called = self.called(who);
                self.edit(id, |t| {
                    // Done without having been taken: it is whoever did it.
                    if t.owner.is_empty() && who != "person" {
                        t.owner = who.into();
                        t.given = true;
                    }
                    t.status = status.into();
                    if let Some(n) = note {
                        let all = if accepted && !t.note.is_empty() {
                            format!("{}\n{called}: {n}", t.note)
                        } else {
                            n.into()
                        };
                        t.note = all.chars().take(4000).collect();
                    }
                });
                let freed = self.release();
                let next = if who == "person" {
                    String::new()
                } else {
                    self.next_for(who, &coordinator)
                };
                let text = format!(
                    "{about} is {status}{}{}",
                    note.map_or(".".to_string(), |n| format!(":\n{n}")),
                    missing.map_or(String::new(), |m| format!("\n\n({m}.)"))
                );
                // Whoever gave it hears, and whoever has it when somebody else moved it. So does whoever puts the pieces
                // together. That it was accepted is no reason to wake anybody.
                let has = if t.given { t.owner.as_str() } else { "" };
                let mut hears: Vec<&str> = Vec::new();
                for h in [t.by.as_str(), has, &coordinator] {
                    if !h.is_empty() && h != who && !accepted && !hears.contains(&h) {
                        hears.push(h);
                    }
                }
                for to in &hears {
                    let more = match status {
                        "done" if *to == coordinator => self.where_it_stands(who),
                        "done" if *to == has && !t.is_over() => {
                            "\n\nYou needn’t go on with it.".into()
                        }
                        _ => String::new(),
                    };
                    self.post_about(who, to, &format!("{text}{more}"), "task", Some(id));
                }
                freed.iter().for_each(|t| self.hand(&t.by, t));
                self.changed.notify_one();
                let knows: Vec<String> = hears.iter().map(|h| self.called(h)).collect();
                let know = match knows.len() {
                    0 if accepted => " already, so nobody is told".into(),
                    0 => String::new(),
                    1 => format!(", and {} knows", knows[0]),
                    _ => format!(", and {} know", joined(&knows)),
                };
                (format!("Task {id} is {status}{know}.{next}"), false)
            }
            _ => (
                "`status` is one of: doing, done, blocked, open, dropped.".into(),
                true,
            ),
        }
    }

    fn ask_for_files(&self, id: u64, asked: bool) {
        let mut g = self.inner.lock().unwrap();
        if let Some(t) = g.tasks.iter_mut().find(|t| t.id == id) {
            t.asked = asked;
        }
    }

    /// What an agent that has just finished something can go on with, as the end of an answer.
    fn next_for(&self, agent: &str, coordinator: &str) -> String {
        if !self.under_way(agent).is_empty() && agent != coordinator {
            return String::new();
        }
        let mut g = self.inner.lock().unwrap();
        let lines = g.ready_lines(|_| true);
        if lines.is_empty() {
            let has_more = || g.tasks.iter().any(|t| t.owner == agent && t.is_under_way());
            return if agent != coordinator {
                " No open task can start now, so end your turn: you are woken when there is something for you.".into()
            } else if has_more() {
                String::new()
            } else {
                g.slower_at(agent)
                    .map_or(String::new(), |s| format!(" {s}"))
            };
        }
        let ids: Vec<u64> = ready(&g.tasks).iter().map(|t| t.id).collect();
        g.offered.entry(agent.into()).or_default().extend(ids);
        format!(
            "\n\nOpen tasks that can start now:{lines}\n\nTake one that suits you with board_take and go on with it, or \
             end your turn."
        )
    }

    /// For the coordinator, with word that a task is done: whether that agent now has nothing to do.
    fn where_it_stands(&self, agent: &str) -> String {
        let g = self.inner.lock().unwrap();
        if g.tasks.iter().all(Task::is_over) {
            return "\n\n(That was the last task on the list.)".into();
        }
        let busy = g.tasks.iter().any(|t| t.owner == agent && t.is_under_way());
        if busy || !g.agents.contains_key(agent) || !ready(&g.tasks).is_empty() {
            return String::new();
        }
        // What waits for others may only need them to be tried out.
        let waiting: Vec<String> = g
            .tasks
            .iter()
            .filter(|t| t.owner.is_empty() || t.owner == agent)
            .filter(|t| matches!(hold(&g.tasks, t), Some(Hold::After(_))) && !t.is_over())
            .filter_map(|t| Some(format!("{} ({}), {}", t.id, t.title, g.held(t)?)))
            .collect();
        let waiting = if waiting.is_empty() {
            String::new()
        } else {
            format!(
                " What waits: {}. If one of these can be begun without that, let it start: board_change with its id and \
                 an empty `after`.",
                waiting.join("; ")
            )
        };
        let slower = g
            .slower_at(agent)
            .map_or(String::new(), |s| format!(" {s}"));
        format!(
            "\n\n({} is free now, and no open task can start.{waiting}{slower})",
            g.called(agent)
        )
    }

    /// The open tasks an agent hasn't been asked about, as a message for it. It is asked about each of them once.
    pub fn offer(&self, agent: &str) -> Option<String> {
        let mut g = self.inner.lock().unwrap();
        let known = g.offered.get(agent).cloned().unwrap_or_default();
        let ids: Vec<u64> = ready(&g.tasks).iter().map(|t| t.id).collect();
        if ids.iter().all(|id| known.contains(id)) {
            return None;
        }
        let lines = g.ready_lines(|t| !known.contains(&t.id));
        g.offered.entry(agent.into()).or_default().extend(ids);
        Some(format!(
            "You are free, and there is open work on the shared list:{lines}\n\nTake the task that suits you best with \
             board_take, which tells you all of it, and do it. If none does, end your turn."
        ))
    }

    /// An offer never reached its agent.
    pub fn not_offered(&self, agent: &str) {
        self.inner.lock().unwrap().offered.remove(agent);
    }

    /// The list, or all about one task, as this agent's model reads it.
    pub(super) fn tasks_text(&self, agent: &str, id: Option<u64>) -> (String, bool) {
        let g = self.inner.lock().unwrap();
        if let Some(id) = id {
            return match g.tasks.iter().find(|t| t.id == id) {
                Some(t) => (
                    format!("{}\n\n{}", g.task_line(t, agent), g.whole(t)),
                    false,
                ),
                None => (format!("There is no task {id}."), true),
            };
        }
        if g.tasks.is_empty() {
            return ("No tasks yet.".into(), false);
        }
        let lines: Vec<String> = g.tasks.iter().map(|t| g.task_line(t, agent)).collect();
        (lines.join("\n"), false)
    }
}

impl Inner {
    /// The tasks another one is to wait for have to be on the list.
    fn are_known(&self, after: &[u64]) -> Result<(), String> {
        let known = |id: &u64| self.tasks.iter().any(|t| t.id == *id);
        match after.iter().find(|id| !known(id)) {
            None => Ok(()),
            Some(id) => Err(format!(
                "There is no task {id} on the list yet. Put the tasks this one waits for on the list first, and use the \
                 numbers they get."
            )),
        }
    }

    /// A task is open again: everyone may be asked about it once more, except whoever put it back.
    fn ask_again(&mut self, id: u64, except: &str) {
        for seen in self.offered.values_mut() {
            seen.remove(&id);
        }
        self.offered.entry(except.into()).or_default().insert(id);
    }

    /// A task on one line. To the agent `me`, its own are "you".
    fn task_line(&self, t: &Task, me: &str) -> String {
        let when = if t.is_over() { None } else { self.held(t) };
        let who = if t.owner.is_empty() {
            match (&when, t.is_over()) {
                (_, true) => "nobody took it".into(),
                (Some(when), _) => format!("for whoever is free, {when}"),
                (None, _) => "for whoever is free".into(),
            }
        } else {
            let unwell = self
                .agents
                .get(&t.owner)
                .filter(|a| !t.is_over() && a.is_unwell());
            format!(
                "{}{}{}",
                if t.owner == me {
                    "you".into()
                } else {
                    self.called(&t.owner)
                },
                unwell.map_or(String::new(), |a| format!(", who is {}", a.status)),
                when.map_or(String::new(), |when| format!(", {when}"))
            )
        };
        let status = if t.is_open() { "open" } else { &t.status };
        let note: String = t.note.chars().take(300).collect();
        format!(
            "- {} [{status}] {} ({who}){}{}",
            t.id,
            t.title,
            changes(t, "; changes ", ""),
            if note.is_empty() {
                note
            } else {
                format!(": {note}")
            }
        )
    }
}

/// Text as models write it: some give a list of points where a text is asked for.
pub(super) fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(all)) => {
            let each: Vec<String> = all.iter().map(|v| text(Some(v))).collect();
            each.join("\n")
        }
        Some(other) => other.to_string(),
    }
}

/// Task numbers in the order a model gives them: `[1, 2]`, `"1, 2"`, `3`, `3.0` or `["#1"]`. They begin at 1, and 0 stands
/// for none.
fn numbers(v: Option<&Value>) -> Vec<u64> {
    let all: Vec<u64> = match v {
        Some(Value::Array(all)) => all.iter().flat_map(|v| numbers(Some(v))).collect(),
        Some(Value::Number(n)) => n.as_f64().map(|n| n as u64).into_iter().collect(),
        Some(Value::String(s)) => s
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect(),
        _ => Vec::new(),
    };
    all.into_iter().filter(|n| *n > 0).collect()
}

pub(super) fn task_numbers(v: Option<&Value>) -> Vec<u64> {
    let mut all = numbers(v);
    all.sort_unstable();
    all.dedup();
    all
}

/// The one task a model means: 5 for "Task 5: level 2".
pub(super) fn task_number(v: Option<&Value>) -> Option<u64> {
    numbers(v).first().copied()
}

/// File names as models write them: a list, one string with commas, or a list written out as a string.
pub(super) fn file_names(v: Option<&Value>) -> Vec<String> {
    let one = |s: &str| {
        s.split([',', '\n'])
            .map(|f| f.trim_matches(|c: char| c.is_whitespace() || "[]\"'`".contains(c)))
            .filter(|f| !["", "-", "none", "null", "n/a"].contains(&f.to_lowercase().as_str()))
            .map(String::from)
            .collect::<Vec<_>>()
    };
    match v {
        Some(Value::Array(all)) => all.iter().filter_map(Value::as_str).flat_map(one).collect(),
        Some(Value::String(s)) => one(s),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Message;
    use serde_json::json;
    use std::sync::Arc;
    use tokio::sync::mpsc::{self, UnboundedReceiver};

    fn team() -> (Arc<Board>, UnboundedReceiver<Message>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let b = Board::new(Arc::new(|_, _| ()), tx);
        for (seat, (id, role)) in [
            ("lead", "coordinator"),
            ("quick", "worker"),
            ("slow", "worker"),
        ]
        .into_iter()
        .enumerate()
        {
            let info = AgentInfo {
                name: id.into(),
                called: id.into(),
                role: role.into(),
                seat,
                status: "idle".into(),
                ..Default::default()
            };
            b.add_agent(info, format!("key-{id}"));
        }
        (b, rx)
    }

    fn call(b: &Board, who: &str, tool: &str, args: Value) -> (String, bool) {
        b.call(who, tool, &args)
    }

    fn open(b: &Board, title: &str, more: Value) -> u64 {
        let mut args = json!({"title": title});
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let (said, wrong) = call(b, "lead", "board_assign", args);
        assert!(!wrong, "{said}");
        b.inner.lock().unwrap().tasks.last().unwrap().id
    }

    fn put(b: &Board, who: &str, name: &str) {
        let file = json!({"name": name, "content": "x"});
        let (said, wrong) = call(b, who, "board_put_file", file);
        assert!(!wrong, "{said}");
    }

    /// Who was told what since the last look.
    fn told(sent: &mut UnboundedReceiver<Message>) -> Vec<(String, String)> {
        std::iter::from_fn(|| sent.try_recv().ok())
            .map(|m| (m.to, m.text))
            .collect()
    }

    /// An agent has read all there is on the board for it.
    fn reads(b: &Board, who: &str) {
        let all: Vec<u64> = b
            .inner
            .lock()
            .unwrap()
            .messages
            .iter()
            .map(|m| m.id)
            .collect();
        b.has_read(who, &all);
    }

    #[test]
    fn an_open_task_goes_to_whoever_takes_it_first_and_stays_on_the_list() {
        let (b, mut sent) = team();
        let id = open(&b, "sounds", json!({"detail": "Make beep.wav."}));
        assert!(sent.try_recv().is_err(), "nobody in particular is told");
        assert!(
            b.tasks_text("lead", None)
                .0
                .contains("[open] sounds (for whoever is free)")
        );

        let (said, wrong) = call(&b, "quick", "board_take", json!({}));
        assert!(!wrong && said.contains("Make beep.wav."), "{said}");
        assert!(
            b.tasks_text("lead", None)
                .0
                .contains("[doing] sounds (quick)")
        );
        // The other one comes too late, and hears whose it is.
        let (said, wrong) = call(&b, "slow", "board_take", json!({"id": id}));
        assert!(wrong && said.contains("is quick’s"), "{said}");
        // Models also claim one by saying that they are doing it.
        let id = open(&b, "music", json!({}));
        let (_, wrong) = call(
            &b,
            "slow",
            "board_task",
            json!({"id": id, "status": "doing"}),
        );
        assert!(!wrong);
        assert_eq!(b.task(id).unwrap().owner, "slow");
    }

    #[test]
    fn many_at_once_each_get_a_different_one() {
        let (b, _sent) = team();
        for n in 0..3 {
            open(&b, &format!("piece {n}"), json!({}));
        }
        std::thread::scope(|s| {
            for who in ["lead", "quick", "slow"] {
                let b = &b;
                s.spawn(move || assert!(!b.take(who, None).1));
            }
        });
        let g = b.inner.lock().unwrap();
        let owners: BTreeSet<&str> = g.tasks.iter().map(|t| t.owner.as_str()).collect();
        assert_eq!(owners, BTreeSet::from(["lead", "quick", "slow"]));
    }

    #[test]
    fn a_worker_has_one_at_a_time() {
        let (b, _sent) = team();
        let (one, two) = (open(&b, "one", json!({})), open(&b, "two", json!({})));
        assert!(!b.take("quick", Some(one)).1);
        let (said, wrong) = b.take("quick", Some(two));
        assert!(
            wrong && said.contains("You still have task 1 (one)"),
            "{said}"
        );
        // Done with it, it hears what else there is, and the coordinator isn't told that it is free.
        let (said, _) = b.set_task("quick", one, "done", "made it");
        assert!(
            said.contains("- 2: two") && said.contains("board_take"),
            "{said}"
        );
        assert!(!b.take("quick", Some(two)).1);
        // Something in the way of one is no reason to wait.
        b.set_task("quick", two, "blocked", "no sound card");
        let three = open(&b, "three", json!({}));
        assert!(!b.take("quick", Some(three)).1);
    }

    #[test]
    fn a_task_waits_for_the_ones_before_it() {
        let (b, mut sent) = team();
        let first = open(&b, "physics", json!({}));
        let open_one = open(&b, "game", json!({"after": [first]}));
        let for_slow = open(
            &b,
            "sounds",
            json!({"after": "1", "to": "slow", "detail": "Use the engine."}),
        );
        let own = open(
            &b,
            "together",
            json!({"after": [first, open_one, for_slow], "to": "lead"}),
        );
        assert!(sent.try_recv().is_err(), "slow isn't told yet");
        let (said, wrong) = b.take("quick", Some(open_one));
        assert!(
            wrong && said.contains("only once 1 (open) is done"),
            "{said}"
        );
        assert_eq!(b.ready(), 1);
        assert!(b.under_way("slow").is_empty(), "slow is free until then");

        b.take("quick", None);
        b.set_task("quick", first, "done", "physics.js is on the board");
        let told = [sent.try_recv().unwrap(), sent.try_recv().unwrap()];
        assert_eq!((told[0].to.as_str(), told[0].task), ("lead", Some(first)));
        assert_eq!(
            (told[1].to.as_str(), told[1].task),
            ("slow", Some(for_slow))
        );
        // It has all it needs, with what the task before it left.
        assert!(
            told[1].text.contains("Use the engine.")
                && told[1].text.contains("physics.js is on the board")
        );
        assert!(sent.try_recv().is_err());

        b.take("quick", Some(open_one));
        b.set_task("quick", open_one, "done", "");
        b.set_task("slow", for_slow, "done", "");
        let to_lead: Vec<Message> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        let last = to_lead.last().unwrap();
        assert_eq!(
            (last.from.as_str(), last.to.as_str(), last.task),
            ("board", "lead", Some(own))
        );
        assert!(last.text.contains("can start now"));
    }

    #[test]
    fn two_open_tasks_never_work_on_one_file_at_once() {
        let (b, _sent) = team();
        let one = open(&b, "enemies", json!({"files": ["game.js", "enemies.js"]}));
        let two = open(&b, "scores", json!({"files": "./game.js"}));
        assert_eq!(b.ready(), 2);
        b.take("quick", Some(one));
        let (said, wrong) = b.take("slow", Some(two));
        assert!(
            wrong && said.contains("once task 1 is done with game.js"),
            "{said}"
        );
        put(&b, "quick", "game.js");
        put(&b, "quick", "enemies.js");
        b.set_task("quick", one, "done", "");
        assert!(!b.take("slow", Some(two)).1);
        // Given out on purpose, it isn't held back, but whoever gives it hears of it.
        let (said, wrong) = call(
            &b,
            "lead",
            "board_assign",
            json!({"to": "quick", "title": "menu", "files": ["game.js"]}),
        );
        assert!(
            !wrong && said.contains("game.js") && said.contains("task 2"),
            "{said}"
        );
    }

    #[test]
    fn the_coordinator_hears_who_is_free_and_when_all_is_done() {
        let (b, mut sent) = team();
        let one = open(&b, "one", json!({"to": "quick"}));
        let two = open(&b, "two", json!({"to": "slow"}));
        while sent.try_recv().is_ok() {}
        b.set_task("quick", one, "done", "");
        let m = sent.try_recv().unwrap();
        assert!(
            m.text
                .contains("quick is free now, and no open task can start"),
            "{}",
            m.text
        );
        b.set_task("slow", two, "done", "");
        let m = sent.try_recv().unwrap();
        assert!(m.text.contains("the last task on the list"), "{}", m.text);
    }

    #[test]
    fn one_with_a_task_that_waited_for_this_is_not_free() {
        let (b, mut sent) = team();
        let one = open(&b, "one", json!({"to": "quick"}));
        let two = open(&b, "two", json!({"to": "quick", "after": [one]}));
        open(&b, "other", json!({"after": [two]}));
        let (said, wrong) = b.set_task("quick", two, "doing", "");
        assert!(
            wrong && said.contains("You still have task 1 (one)"),
            "{said}"
        );
        while sent.try_recv().is_ok() {}
        let (said, _) = b.set_task("quick", one, "done", "");
        assert!(!said.contains("board_take"), "{said}");
        let told: Vec<Message> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        assert!(!told[0].text.contains("is free now"), "{}", told[0].text);
        assert_eq!((told[1].to.as_str(), told[1].task), ("quick", Some(two)));
        assert_eq!(b.under_way("quick").len(), 1);
    }

    #[test]
    fn a_task_can_be_put_back_or_dropped() {
        let (b, mut sent) = team();
        let id = open(&b, "one", json!({}));
        assert!(b.offer("slow").is_some());
        assert!(b.offer("slow").is_none(), "it is asked once");
        b.take("quick", Some(id));
        let (_, wrong) = b.set_task("slow", id, "open", "");
        assert!(wrong, "it is no business of slow's");
        b.set_task("lead", id, "open", "quick is too busy");
        let m = sent.try_recv().unwrap();
        assert!(
            m.to == "quick" && m.text.contains("Stop working on it"),
            "{}",
            m.text
        );
        assert!(b.offer("slow").is_some(), "it can be asked about it again");

        // Whoever gives it back isn't asked again, and the coordinator hears why.
        b.take("quick", Some(id));
        b.set_task("quick", id, "open", "needs a browser");
        let m = sent.try_recv().unwrap();
        assert!(m.to == "lead" && m.text.contains("needs a browser"));
        assert!(b.offer("quick").is_none());

        // What waited for a dropped task doesn't wait any longer.
        let next = open(&b, "next", json!({"after": [id]}));
        b.set_task("person", id, "dropped", "");
        assert!(!b.take("slow", Some(next)).1);
    }

    #[test]
    fn the_persons_tasks_are_reported_to_them_and_to_the_coordinator() {
        let (b, mut sent) = team();
        let new = New {
            title: "a poem".into(),
            ..Default::default()
        };
        let id = b.add_task("person", new).unwrap().id;
        b.take("slow", Some(id));
        let (said, _) = b.set_task("slow", id, "done", "poem.md");
        assert!(said.contains("and lead know"), "{said}");
        let to: Vec<String> = std::iter::from_fn(|| sent.try_recv().ok())
            .map(|m| m.to)
            .collect();
        assert_eq!(to, ["person", "lead"]);
    }

    #[test]
    fn an_agent_with_the_wrong_number_closes_nobody_elses_task() {
        let (b, mut sent) = team();
        let core = open(&b, "core", json!({"to": "quick"}));
        let look = open(&b, "look", json!({"to": "slow"}));
        let input = open(&b, "input", json!({}));
        told(&mut sent);
        // One that nobody has: it hears its own number, and the task stays open.
        let (said, wrong) = b.set_task("slow", input, "done", "look.css is on the board");
        assert!(
            wrong
                && said.contains("Task 3 (input) isn’t yours: nobody has taken it")
                && said.contains("Yours is task 2 (look)")
                && said.contains("with id 2"),
            "{said}"
        );
        assert!(b.task(input).unwrap().is_open());
        assert!(told(&mut sent).is_empty(), "nobody is told of it");

        // Somebody else's, which is done already: what its owner said about it stays.
        b.set_task("slow", look, "done", "look.css, 114 lines");
        assert_eq!(told(&mut sent).len(), 1);
        for status in ["done", "doing", "blocked", "open", "dropped"] {
            let (said, wrong) = b.set_task("quick", look, status, "core.js is on the board");
            assert!(
                wrong && said.contains("is slow’s") && said.contains("Yours is task 1 (core)"),
                "{status}: {said}"
            );
        }
        assert_eq!(b.task(look).unwrap().note, "look.css, 114 lines");
        assert!(told(&mut sent).is_empty());

        // Whoever leads the team moves any of them, and so does the person.
        assert!(!b.set_task("lead", input, "done", "made it myself").1);
        assert!(!b.set_task("person", core, "dropped", "").1);
    }

    #[test]
    fn somebody_free_may_have_done_an_open_one_without_taking_it() {
        let (b, _sent) = team();
        let id = open(&b, "sounds", json!({}));
        assert!(!b.set_task("slow", id, "done", "beep.wav").1);
        assert_eq!(b.task(id).unwrap().owner, "slow");
        // It has nothing any more, so there is no number to tell it.
        let other = open(&b, "music", json!({"to": "quick"}));
        let (said, wrong) = b.set_task("slow", other, "done", "");
        assert!(
            wrong && said.contains("If you did this one, tell lead"),
            "{said}"
        );
    }

    #[test]
    fn whoever_calls_a_task_done_is_asked_once_for_its_files() {
        let (b, mut sent) = team();
        let look = open(&b, "look", json!({"to": "slow", "files": ["look.css"]}));
        told(&mut sent);
        // It may be there by another name.
        put(&b, "slow", "style.css");
        let (said, wrong) = b.set_task("slow", look, "done", "look.css is on the board");
        assert!(
            wrong && said.contains("look.css isn’t on the board (from you there is style.css)."),
            "{said}"
        );
        assert!(told(&mut sent).is_empty() && !b.task(look).unwrap().is_over());
        put(&b, "slow", "look.css");
        assert!(!b.set_task("slow", look, "done", "").1);
        assert!(told(&mut sent)[0].1.starts_with("Task 1 (look) is done."));

        // There can be a reason for it, and then the others hear what isn't there.
        let files = json!({"to": "slow", "files": ["beep.wav", "boom.wav"]});
        let sounds = open(&b, "sounds", files);
        told(&mut sent);
        assert!(b.set_task("slow", sounds, "done", "").1);
        let (said, wrong) = b.set_task("slow", sounds, "done", "Too big for the board.");
        assert!(!wrong, "{said}");
        let now = told(&mut sent);
        assert!(
            now[0]
                .1
                .contains("Too big for the board.\n\n(beep.wav and boom.wav aren’t on the board.)"),
            "{now:?}"
        );
        // Taken up again, it is as new.
        reads(&b, "lead");
        b.set_task("lead", sounds, "doing", "Shorter ones will do.");
        assert!(b.set_task("slow", sounds, "done", "").1);
    }

    #[test]
    fn a_file_is_found_as_models_name_it() {
        for (named, there, same) in [
            ("look.css", "look.css", true),
            ("./game/look.css", "look.css", true),
            ("look.css", "game/Look.css", true),
            ("look.css (new)", "look.css", true),
            ("read me.md", "read me.md", true),
            ("README", "README.md", true),
            ("(new)", ".hidden", false),
            // Something in the folder it names.
            ("levels/", "game/levels/one.json", true),
            ("game/levels", "levels/one.json", true),
            ("data.js", "a.js", false),
            ("look.css", "look.js", false),
            ("levels/", "look.css", false),
            ("levels/", "game/levels.js", false),
        ] {
            assert_eq!(is_there(named, there), same, "{named} {there}");
        }
        // All files of a kind can't be looked for, so they hold nobody up.
        let (b, _sent) = team();
        let id = open(&b, "pictures", json!({"to": "slow", "files": ["*.png"]}));
        assert!(!b.set_task("slow", id, "done", "").1);
    }

    #[test]
    fn accepting_what_is_done_wakes_nobody_and_keeps_what_was_said() {
        let (b, mut sent) = team();
        let one = open(&b, "one", json!({"to": "quick"}));
        let two = open(&b, "two", json!({"to": "slow"}));
        b.set_task("quick", one, "done", "one.js: start() begins it");
        told(&mut sent);
        let (said, wrong) = b.set_task("lead", one, "done", "read it, good");
        assert!(
            !wrong && said.contains("Task 1 is done already, so nobody is told."),
            "{said}"
        );
        assert!(told(&mut sent).is_empty());
        let note = b.task(one).unwrap().note;
        assert_eq!(note, "one.js: start() begins it\nlead: read it, good");
        // Word from its owner that there is a new version is news,
        b.set_task("quick", one, "done", "start() is quicker now");
        assert_eq!(told(&mut sent)[0].0, "lead");
        // and so is it for somebody still at work on theirs that it needn't go on.
        b.set_task("lead", two, "done", "made it myself");
        let now = told(&mut sent);
        assert!(
            now[0].0 == "slow"
                && now[0]
                    .1
                    .ends_with("made it myself\n\nYou needn’t go on with it."),
            "{now:?}"
        );
    }

    #[test]
    fn a_task_on_the_list_is_given_to_somebody_and_changed() {
        let (b, mut sent) = team();
        let change = |args: Value| {
            let (said, wrong) = call(&b, "lead", "board_change", args);
            assert!(!wrong, "{said}");
            said
        };
        let core = open(&b, "core", json!({"to": "quick"}));
        let more = json!({"detail": "Seven of them.", "after": [core]});
        let tests = open(&b, "tests", more);
        told(&mut sent);

        // Somebody gets it, and would sit there waiting. Whoever leads is told what to do about it.
        let said = change(json!({"id": tests, "to": "slow", "title": "", "detail": null}));
        assert!(
            said.contains("Task 2 is changed, and slow is given it once 1 (quick) is done.")
                && said.contains("slow has nothing to do until then")
                && said.contains("board_change with id 2 and an empty `after`"),
            "{said}"
        );
        assert!(
            !said.contains("Without anything to do"),
            "said once: {said}"
        );
        assert!(told(&mut sent).is_empty());
        change(json!({"id": tests, "after": []}));
        let now = told(&mut sent);
        assert_eq!((now.len(), now[0].0.as_str()), (1, "slow"));
        assert_eq!(now[0].1, "Task 2: tests\n\nSeven of them.");

        // It stopped before it was done, and is given it once more. At work on it, it isn't.
        b.update("slow", |a| a.status = "working".into());
        change(json!({"id": tests, "to": "slow"}));
        assert!(told(&mut sent).is_empty());
        b.update("slow", |a| a.status = "idle".into());
        change(json!({"id": tests, "to": "slow"}));
        assert_eq!(told(&mut sent).len(), 1);

        // There is more to it; then it has to wait after all, and gets it again.
        change(json!({"id": tests, "detail": "Eight of them."}));
        let now = told(&mut sent);
        assert!(
            now.len() == 1 && now[0].1.starts_with("Task 2 has changed."),
            "{now:?}"
        );
        assert!(
            now[0]
                .1
                .ends_with("Task 2: tests\n\nSeven of them.\n\nChanged since: Eight of them."),
            "{now:?}"
        );
        change(json!({"id": tests, "after": [core]}));
        let now = told(&mut sent);
        assert!(
            now[0].0 == "slow" && now[0].1.contains("has to wait after all"),
            "{now:?}"
        );
        assert!(b.under_way("slow").is_empty());
        b.set_task("quick", core, "done", "");
        let now = told(&mut sent);
        assert!(
            now[1].0 == "slow" && now[1].1.starts_with("Task 2: tests"),
            "{now:?}"
        );

        // From one to the other, and back to whoever is free.
        change(json!({"id": tests, "to": "quick"}));
        let now = told(&mut sent);
        assert!(
            now[0].0 == "slow" && now[0].1.contains("is quick’s now. Stop working on it"),
            "{now:?}"
        );
        assert!(
            now[1].0 == "quick" && now[1].1.contains("Eight of them."),
            "{now:?}"
        );
        change(json!({"id": tests, "to": "anyone"}));
        assert!(told(&mut sent)[0].1.contains("is open for whoever is free"));
        assert!(b.task(tests).unwrap().is_open());

        // One that is done can be done again.
        b.take("slow", Some(tests));
        b.set_task("slow", tests, "done", "");
        told(&mut sent);
        reads(&b, "lead");
        change(json!({"id": tests, "detail": "Test the edges too."}));
        assert_eq!(b.under_way("slow").len(), 1);
        assert!(told(&mut sent)[0].1.contains("Test the edges too."));
        // Whoever leads takes it itself. It isn't told of its own.
        let said = change(json!({"id": tests, "to": "lead"}));
        assert!(said.contains("and it's yours."), "{said}");
        assert_eq!(told(&mut sent).len(), 1);
        assert_eq!(b.task(tests).unwrap().status, "doing");
        // Nobody else's business.
        let (said, wrong) = call(
            &b,
            "quick",
            "board_change",
            json!({"id": tests, "to": "quick"}),
        );
        assert!(wrong && said.contains("Ask lead."), "{said}");
    }

    #[test]
    fn a_task_goes_on_when_one_before_it_is_taken_up_again() {
        let (b, mut sent) = team();
        let core = open(&b, "core", json!({"to": "quick"}));
        let tests = open(&b, "tests", json!({"to": "slow", "after": [core]}));
        b.set_task("quick", core, "done", "");
        told(&mut sent);
        reads(&b, "lead");
        let (said, _) = b.set_task("lead", core, "doing", "");
        assert!(said.contains("quick isn’t told of that:"), "{said}");
        assert!(told(&mut sent).is_empty());
        // Said why, it goes back to whoever made it.
        b.set_task("quick", core, "done", "");
        told(&mut sent);
        reads(&b, "lead");
        let (said, _) = b.set_task("lead", core, "doing", "It stops at 9.");
        assert_eq!(said, "Task 1 is doing, and quick knows.");
        let back = (
            "quick".into(),
            "Task 1 (core) isn’t finished:\nIt stops at 9.".into(),
        );
        assert_eq!(told(&mut sent), [back]);
        // To say so of one that is being done anyway is news to nobody.
        b.set_task("lead", core, "doing", "quick is at it");
        assert!(told(&mut sent).is_empty());
        assert!(
            b.tasks_text("lead", None).0.contains("[todo] tests (slow)"),
            "it has started, so it doesn't wait"
        );
        // To hear more about it is no reason to stop.
        let more = json!({"id": tests, "detail": "Test the edges too."});
        let (said, _) = call(&b, "lead", "board_change", more);
        assert!(
            said.contains("Task 2 is changed, and slow has it."),
            "{said}"
        );
        assert!(told(&mut sent)[0].1.starts_with("Task 2 has changed."));
        assert_eq!(b.under_way("slow").len(), 1);
    }

    #[test]
    fn a_change_says_what_is_to_be_different_and_about_which_task() {
        let (b, mut sent) = team();
        let says = |tool: &str, args: Value| {
            let (said, wrong) = call(&b, "lead", tool, args);
            assert!(wrong, "{said}");
            said
        };
        assert!(
            says("board_change", json!({"id": 1, "to": "slow"})).contains("There is no task 1")
        );
        // One that numbers a new task itself gets the number that is next.
        let core = open(&b, "core", json!({"id": 7, "to": ""}));
        assert_eq!(core, 1);
        let same = json!({"id": core, "title": " "});
        assert!(says("board_change", same).contains("Say what is to be different"));
        assert!(says("board_change", json!({"to": "slow"})).contains("Say which task"));
        let mixed_up = json!({"id": core, "to": "slow"});
        assert!(says("board_assign", mixed_up).contains("To change task 1, use board_change."));
        assert!(b.task(core).unwrap().is_open());
        assert!(told(&mut sent).is_empty());
    }

    /// Some models leave out what they don't need, others fill in every field; some write numbers as text, or a list where
    /// a text is asked for. The same has to come of it.
    #[test]
    fn it_does_not_matter_how_a_model_fills_in_the_fields() {
        for args in [
            json!({"id": 2, "to": "slow"}),
            json!({"to": "Slow", "id": "2"}),
            json!({"id": 2.0, "to": " @slow "}),
            json!({"id": "Task 2: tests for level 1", "to": "slow", "title": null, "after": null}),
            json!({"id": [2], "to": "slow", "title": "tests", "detail": "Seven of them."}),
            json!({"id": 2, "to": "slow", "title": "", "detail": "", "after": [], "files": []}),
            json!({"id": 2, "to": "slow", "files": "none"}),
            json!({"id": 2, "to": "slow", "after": [1], "files": "tests.js"}),
        ] {
            let (b, _sent) = team();
            open(&b, "core", json!({"to": "quick"}));
            let more = json!({"detail": "Seven of them.", "after": 1, "files": ["tests.js"]});
            open(&b, "tests", more);
            let (said, wrong) = call(&b, "lead", "board_change", args.clone());
            assert!(!wrong, "{args}: {said}");
            let t = b.task(2).unwrap();
            assert_eq!(
                (t.owner.as_str(), t.title.as_str(), t.detail.as_str()),
                ("slow", "tests", "Seven of them."),
                "{args}"
            );
            assert_eq!(
                (t.after, t.files),
                (vec![1], vec!["tests.js".into()]),
                "{args}"
            );
        }
        // To let it start, by one that leaves out the rest and one that can't.
        for args in [
            json!({"id": 1, "after": []}),
            json!({"id": 1, "after": "none"}),
            json!({"id": 1, "to": "", "title": "", "detail": "", "after": [], "files": []}),
            json!({"id": 1, "to": "", "title": "", "detail": "", "after": [0], "files": []}),
        ] {
            let (b, _sent) = team();
            let tests = open(&b, "tests", json!({"to": "slow"}));
            let core = open(&b, "core", json!({"to": "quick"}));
            call(
                &b,
                "lead",
                "board_change",
                json!({"id": tests, "after": [core]}),
            );
            let (said, wrong) = call(&b, "lead", "board_change", args.clone());
            assert!(
                !wrong && said.contains("It no longer waits for 2."),
                "{args}: {said}"
            );
            assert_eq!(b.under_way("slow").len(), 1, "{args}");
        }
        // For whoever is free.
        for to in [
            json!(null),
            json!(""),
            json!("anyone"),
            json!("Whoever"),
            json!("none"),
        ] {
            let (b, _sent) = team();
            let id = open(
                &b,
                "sounds",
                json!({"to": to, "detail": ["Make beep.wav.", "Play it."]}),
            );
            let t = b.task(id).unwrap();
            assert!(t.is_open(), "{to}");
            assert_eq!(t.detail, "Make beep.wav.\nPlay it.");
        }
        for id in [
            json!(1),
            json!("1"),
            json!("#1"),
            json!(1.0),
            json!("1 (of 3)"),
        ] {
            let (b, _sent) = team();
            open(&b, "sounds", json!({"to": "slow"}));
            let done = json!({"id": id, "status": "done", "note": null});
            assert!(!call(&b, "slow", "board_task", done).1, "{id}");
        }
    }

    #[test]
    fn what_was_in_the_way_of_a_task_can_be_put_right() {
        let (b, mut sent) = team();
        let id = open(&b, "sounds", json!({"to": "slow", "detail": "Play them."}));
        b.set_task("slow", id, "blocked", "no sound card");
        told(&mut sent);
        let new = json!({"id": id, "detail": "Just write the files."});
        call(&b, "lead", "board_change", new);
        let now = told(&mut sent);
        assert!(
            now[0].0 == "slow" && now[0].1.contains("Just write the files."),
            "{now:?}"
        );
        assert_eq!(b.under_way("slow").len(), 1);

        // Or somebody else does it, who hears what it was.
        b.set_task("slow", id, "blocked", "no room on the disk");
        told(&mut sent);
        call(&b, "lead", "board_change", json!({"id": id, "to": "quick"}));
        let now = told(&mut sent);
        assert!(
            now[1].0 == "quick"
                && now[1]
                    .1
                    .ends_with("last said about it: no room on the disk"),
            "{now:?}"
        );
    }

    #[test]
    fn tasks_never_wait_for_each_other() {
        let (b, _sent) = team();
        let one = open(&b, "one", json!({}));
        let two = open(&b, "two", json!({"after": [one]}));
        let three = open(&b, "three", json!({"after": [two]}));
        for (after, why) in [
            (three, "each would wait for the other"),
            (one, "can’t wait for itself"),
            (9, "no task 9"),
        ] {
            let new = json!({"id": one, "after": [after]});
            let (said, wrong) = call(&b, "lead", "board_change", new);
            assert!(wrong && said.contains(why), "{said}");
        }
        assert!(b.task(one).unwrap().after.is_empty());
    }

    #[test]
    fn a_piece_is_put_on_the_list_once() {
        let (b, _sent) = team();
        let input = open(&b, "Mouse input (input.js)", json!({"files": ["input.js"]}));
        let again = json!({"title": " mouse  input (input.js)", "to": "slow"});
        let (said, wrong) = call(&b, "lead", "board_assign", again);
        assert!(
            wrong
                && said.contains("Task 1 on the list has this title already")
                && said.contains("board_change with id 1"),
            "{said}"
        );
        // By another name, but for the same file, and given to somebody.
        let again = json!({"title": "input, second try", "to": "slow", "files": ["input.js"]});
        let (said, wrong) = call(&b, "lead", "board_assign", again);
        assert!(
            !wrong
                && said.contains("Task 1 (Mouse input (input.js)), which is open, is for input.js")
                && said.contains("board_task, dropped"),
            "{said}"
        );
        // What puts the pieces together waits for them, and is no copy of any.
        let whole =
            json!({"title": "all of it", "to": "lead", "after": [1, 2], "files": ["input.js"]});
        let (said, wrong) = call(&b, "lead", "board_assign", whole);
        assert!(!wrong && !said.contains("input.js"), "{said}");
        // Over, it is out of the way.
        b.set_task("lead", input, "dropped", "");
        open(&b, "Mouse input (input.js)", json!({}));
        // Not the same, though only signs tell them apart.
        open(&b, "C parser", json!({}));
        open(&b, "C++ parser", json!({}));
    }

    #[test]
    fn dropping_a_task_says_what_goes_on_without_it() {
        let (b, _sent) = team();
        let (one, two) = (open(&b, "one", json!({})), open(&b, "two", json!({})));
        open(&b, "whole", json!({"to": "lead", "after": [one, two]}));
        let (said, _) = b.set_task("lead", one, "dropped", "");
        assert!(
            said.ends_with(
                "What waited for it goes on without it: 3 (whole) can start once 2 (open) is done."
            ),
            "{said}"
        );
        let (said, _) = b.set_task("lead", two, "dropped", "");
        assert!(said.ends_with("3 (whole) can start now."), "{said}");
    }

    #[test]
    fn what_waits_while_somebody_is_free_is_pointed_out() {
        let (b, mut sent) = team();
        let core = open(&b, "core", json!({"to": "quick"}));
        let look = open(&b, "look", json!({"to": "slow"}));
        open(&b, "tests", json!({"after": [core]}));
        told(&mut sent);
        b.set_task("slow", look, "done", "");
        let now = told(&mut sent);
        assert!(
            now[0]
                .1
                .contains("slow is free now, and no open task can start. What waits: 3 (tests), once 1 (quick) is done.")
                && now[0].1.contains("an empty `after`"),
            "{now:?}"
        );
    }

    #[test]
    fn whoever_only_waits_is_told_to_end_its_turn() {
        let (b, _sent) = team();
        let waits = |who: &str| {
            let looks = [
                ("board_tasks", json!({})),
                ("board_read", json!({})),
                ("board_agents", json!({})),
                ("board_watch", json!({"agent": "quick"})),
            ];
            let told: Vec<bool> = looks
                .into_iter()
                .map(|(tool, args)| call(&b, who, tool, args).0.contains("That ends your turn"))
                .collect();
            assert!(told.iter().all(|t| *t == told[0]), "{told:?}");
            told[0]
        };
        // Whoever leads has work to give out first.
        assert!(!waits("lead"));
        let one = open(&b, "one", json!({"to": "quick"}));
        let whole = open(&b, "the whole", json!({"to": "lead", "after": [one]}));
        assert!(waits("lead") && waits("slow") && !waits("quick"));
        // Whoever has just been asked for something sees to that first.
        b.post("person", "lead", "A title page, too, please.", "message");
        assert!(!waits("lead") && waits("slow"));
        put(&b, "lead", "title.txt");
        assert!(waits("lead"));
        b.post("lead", "all", "Who has the glue?", "message");
        assert!(waits("lead") && !waits("slow"));
        put(&b, "slow", "glue.txt");
        // There is something to take, or its own can go on.
        let two = open(&b, "two", json!({}));
        assert!(!waits("lead") && !waits("slow"));
        b.take("slow", Some(two));
        assert!(waits("lead") && !waits("slow"));
        let (said, wrong) = call(
            &b,
            "quick",
            "board_task",
            json!({"id": one, "status": "done"}),
        );
        assert!(!wrong, "{said}");
        assert_eq!(b.task(whole).unwrap().status, "todo");
        assert!(!waits("lead") && waits("quick"));
        // With nobody at work, nothing would wake it.
        b.set_task("slow", two, "done", "");
        b.set_task("lead", whole, "blocked", "The glue is missing.");
        assert!(!waits("lead") && !waits("slow"));
    }

    #[test]
    fn what_was_finished_meanwhile_is_not_undone_unawares() {
        let (b, mut sent) = team();
        let status = |id: u64| b.task(id).map(|t| (t.status, t.owner)).unwrap();
        let is_done = |id: u64, by: &str| status(id) == ("done".into(), by.into());
        let done = |note: &str| {
            let title = format!("poem {}", b.inner.lock().unwrap().tasks.len() + 1);
            let id = open(&b, &title, json!({"to": "slow"}));
            b.set_task("slow", id, "done", note);
            id
        };
        // Whoever leads gives it to somebody else, and hasn't heard yet that it is done.
        let id = done("24 lines, in poem.txt.");
        told(&mut sent);
        let give = json!({"id": id, "to": "quick"});
        let (said, wrong) = call(&b, "lead", "board_change", give.clone());
        assert!(wrong && is_done(id, "slow"), "{said}");
        assert!(
            said.starts_with(
                "Nothing is changed, because task 1 (poem 1) is done: slow finished it 0 s ago, and you hadn’t heard yet.\n\n\
                 24 lines, in poem.txt.\n\n"
            ),
            "{said}"
        );
        assert!(told(&mut sent).is_empty(), "nobody is woken");
        // Asked for once more, it is meant.
        let (said, wrong) = call(&b, "lead", "board_change", give);
        assert!(!wrong && status(id).1 == "quick", "{said}");
        // Taking it off the list, opening it for anyone and sending it back are no different.
        for to in ["dropped", "open", "doing", "blocked"] {
            let id = done("");
            let move_it = || b.set_task("lead", id, to, "too slow");
            let (said, wrong) = move_it();
            assert!(wrong && is_done(id, "slow"), "{to}: {said}");
            assert!(said.contains("hadn’t heard yet.\n\nIf it is"), "{said}");
            let (said, wrong) = move_it();
            assert!(!wrong && !is_done(id, "slow"), "{to}: {said}");
        }
        // Older news about it doesn't count: only that it is done.
        let first = open(&b, "first", json!({"to": "slow"}));
        let own = open(&b, "own", json!({"to": "lead", "after": [first]}));
        told(&mut sent);
        b.set_task("slow", first, "done", "");
        assert!(told(&mut sent)[1].1.contains("can start now"));
        b.set_task("lead", own, "done", "");
        assert!(!b.set_task("lead", own, "doing", "").1);
        // Whoever has read that it is done knows what it wants, and accepting it changes nothing.
        let id = done("");
        reads(&b, "lead");
        assert!(!b.set_task("lead", id, "doing", "It needs a title.").1);
        let id = done("");
        assert!(!b.set_task("lead", id, "done", "").1 && is_done(id, "slow"));
        // The person sees the list, and is never asked twice.
        let new = New {
            title: "the person's".into(),
            owner: "slow".into(),
            ..Default::default()
        };
        let id = b.add_task("person", new).unwrap().id;
        b.set_task("slow", id, "done", "");
        assert!(told(&mut sent).iter().any(|(to, _)| to == "person"));
        assert!(!b.set_task("person", id, "doing", "It needs a title.").1);
    }

    #[test]
    fn a_quick_one_without_work_is_pointed_out_with_what_a_slow_one_is_at() {
        let (b, mut sent) = team();
        let writes = |id: &str, writes: f64| {
            let pace = crate::board::Pace { writes, step: 5.0 };
            b.update(id, |a| a.pace = Some(pace));
        };
        // Somebody finishes a task of its own: what it is told, and what the coordinator is.
        let mut done = |who: &str| {
            let title = format!("piece {}", b.inner.lock().unwrap().tasks.len());
            let id = open(&b, &title, json!({"to": who}));
            told(&mut sent);
            let (answer, _) = b.set_task(who, id, "done", "");
            let heard = told(&mut sent).into_iter().find(|(to, _)| to == "lead");
            (answer, heard.map_or(String::new(), |(_, text)| text))
        };
        let search = open(&b, "search", json!({"to": "slow"}));
        b.set_task("slow", search, "doing", "");
        let ago = |s: f64| b.edit(search, |t| t.began -= s);
        // Not as long as nobody knows how fast they are, when the difference is small, or right away.
        ago(240.0);
        assert!(
            done("quick")
                .1
                .ends_with("(quick is free now, and no open task can start.)")
        );
        writes("quick", 25.0);
        writes("slow", 12.0);
        assert!(!done("quick").1.contains("as fast"));
        writes("quick", 180.0);
        ago(-180.0);
        assert!(!done("quick").1.contains("as fast"));
        ago(180.0);
        let (_, heard) = done("quick");
        assert!(
            heard.ends_with(
                "(quick is free now, and no open task can start. slow has been at task 1 (search) for 4 min, and quick \
                 writes 15 times as fast.)"
            ),
            "{heard}"
        );
        // The slow one's own end says nothing of the kind, and neither does one with other work to go on with.
        assert!(!done("slow").1.contains("as fast"));
        open(&b, "for anyone", json!({}));
        assert!(!done("quick").1.contains("as fast"));
        b.set_task("lead", 7, "dropped", "");
        // The coordinator hears it of itself, once it has nothing else to do.
        writes("lead", 180.0);
        let own = open(&b, "own", json!({"to": "lead"}));
        assert!(!done("lead").0.contains("as fast"));
        b.set_task("lead", own, "dropped", "");
        let (said, _) = done("lead");
        assert!(
            said.contains(
                "slow has been at task 1 (search) for 4 min, and you write 15 times as fast."
            ),
            "{said}"
        );
        // What it does itself is its own affair.
        writes("lead", 12.0);
        b.set_task("lead", search, "dropped", "");
        let whole = open(&b, "the whole", json!({"to": "lead"}));
        b.set_task("lead", whole, "doing", "");
        b.edit(whole, |t| t.began -= 240.0);
        let (_, heard) = done("quick");
        assert!(
            heard.contains("quick is free now") && !heard.contains("as fast"),
            "{heard}"
        );
    }

    #[test]
    fn a_quick_coordinator_is_told_to_count_itself() {
        let (b, _sent) = team();
        let agents = |who: &str| call(&b, who, "board_agents", json!({})).0;
        assert!(agents("lead").contains("speed not known yet"));
        assert!(!agents("lead").contains("Quickest first"));
        let writes = |id: &str, writes: f64| {
            let pace = crate::board::Pace { writes, step: 5.0 };
            b.update(id, |a| a.pace = Some(pace));
        };
        writes("lead", 84.0);
        writes("quick", 21.0);
        writes("slow", 12.0);
        let said = agents("lead");
        assert!(
            said.contains(
                "Quickest first, in tokens written per second: lead (you) 84, quick 21, slow 12."
            ) && said.contains("You write 4 times as fast as quick. If you are as good at it,"),
            "{said}"
        );
        assert!(!agents("quick").contains("as fast as"));

        let core = open(&b, "core", json!({"to": "quick"}));
        let whole = |title: &str| {
            let new = json!({"title": title, "to": "lead", "after": [core]});
            call(&b, "lead", "board_assign", new).0
        };
        let said = whole("whole");
        assert!(
            said.contains(
                "You have nothing to do until then either, and you write 4 times as fast as quick, the next \
                 quickest. If you are as good at it,"
            ),
            "{said}"
        );
        // Not when it has something to do, or isn't the quickest by far.
        let own = open(&b, "own", json!({"to": "lead"}));
        assert!(!whole("another").contains("nothing to do until then"));
        b.set_task("lead", own, "done", "");
        writes("lead", 24.0);
        assert!(!whole("one more").contains("nothing to do until then"));
        assert!(!agents("lead").contains("as fast as"));
    }

    #[test]
    fn an_agent_finds_its_own_tasks_on_the_list() {
        let (b, _sent) = team();
        open(&b, "core", json!({"to": "quick"}));
        let list = |who: &str| call(&b, who, "board_tasks", json!({})).0;
        assert_eq!(list("quick"), "- 1 [todo] core (you)");
        assert!(list("slow").starts_with("- 1 [todo] core (quick)\n\n("));
    }

    /// Models call the tools in any order, with the wrong numbers, for others and at the wrong time. Whatever they do, whoever
    /// gets a task or loses one hears of it, nothing waits for something that is over, and a team that then does its work
    /// gets to the end of the list.
    #[test]
    fn whatever_is_called_everyone_hears_what_concerns_them_and_the_list_can_be_finished() {
        const TEAM: [&str; 3] = ["lead", "quick", "slow"];
        for seed in 1..=400_u64 {
            let (b, mut sent) = team();
            let list = || b.inner.lock().unwrap().tasks.clone();
            let mut dice = seed;
            let mut roll = |n: usize| {
                dice ^= dice << 13;
                dice ^= dice >> 7;
                dice ^= dice << 17;
                (dice % n as u64) as usize
            };
            for _ in 0..60 {
                let who = ["lead", "quick", "slow", "person"][roll(4)];
                // The person adds tasks, puts them back and drops them.
                let most = |person, agent| if who == "person" { person } else { agent };
                let after: Vec<usize> = (0..roll(3)).map(|_| 1 + roll(8)).collect();
                let files: Vec<&str> = (0..roll(3))
                    .map(|_| ["a.js", "b.js", "c.js"][roll(3)])
                    .collect();
                let to = ["lead", "quick", "slow", "anyone", "somebody else", ""][roll(6)];
                let status = ["open", "dropped", "doing", "done", "blocked"][roll(most(2, 5))];
                let (id, title) = (roll(10), format!("piece {}", roll(12)));
                let note = ["", "as asked"][roll(2)];
                let mut args = json!({"id": id, "title": title, "to": to, "status": status, "note": note, "after": after, "files": files});
                let tools = ["board_assign", "board_task", "board_change", "board_take"];
                let tool = tools[roll(most(2, 4))];
                for field in ["title", "to", "after", "files"] {
                    if tool == "board_change" && roll(2) == 0 {
                        args.as_object_mut().unwrap().remove(field);
                    }
                }
                let before = list();
                let (said, _) = call(&b, who, tool, args.clone());
                let heard = told(&mut sent);
                let now = list();
                let what = format!("seed {seed}: {who} {tool} {args}\n{said}\n{heard:#?}");
                for t in &now {
                    let was = before
                        .iter()
                        .find(|w| w.id == t.id)
                        .cloned()
                        .unwrap_or_default();
                    let hears = |to: &str| {
                        let (a, b) = (format!("Task {}: ", t.id), format!("Task {} (", t.id));
                        let about = |text: &str| text.contains(&a) || text.contains(&b);
                        to == who || heard.iter().any(|(o, text)| o == to && about(text))
                    };
                    let gets = t.given && !t.is_over() && !(was.given && was.owner == t.owner);
                    assert!(
                        !gets || hears(&t.owner),
                        "{} isn't told it has it: {t:?}\n{what}",
                        t.owner
                    );
                    let had = was.given && !was.is_over();
                    let loses = had && (t.is_over() || t.owner != was.owner);
                    assert!(
                        !loses || hears(&was.owner),
                        "{} isn't told it lost it: {t:?}\n{what}",
                        was.owner
                    );
                    let waits = !t.is_over() && !t.is_open() && !t.given;
                    assert!(
                        !waits || hold(&now, t).is_some(),
                        "waits for nothing: {t:?}\n{what}"
                    );
                    let again = was.is_over() && !t.is_over() && t.given && t.owner == was.owner;
                    assert!(
                        !again || hears(&t.owner) || said.contains("isn’t told"),
                        "nobody is told it goes on: {t:?}\n{what}"
                    );
                    let own = t.after.iter().any(|a| waits_for(&now, *a, t.id));
                    assert!(!own, "waits for itself: {t:?}\n{what}");
                }
            }
            // Now everybody does what they have, and takes what is open.
            while TEAM.iter().any(|who| {
                let has = b.open_tasks(who).into_iter().find(|t| t.given);
                // Asked for its files, one says that there are none.
                has.is_some_and(|t| !(0..2).all(|_| b.set_task(who, t.id, "done", "").1))
                    || !b.take(who, None).1
            }) {}
            assert_eq!(b.unfinished(), "", "seed {seed}");
        }
    }

    #[test]
    fn numbers_and_names_are_read_as_models_write_them() {
        assert_eq!(task_numbers(Some(&json!(["#2", 1, "1"]))), [1, 2]);
        assert_eq!(task_numbers(Some(&json!("tasks 3 and 4"))), [3, 4]);
        assert_eq!(task_numbers(Some(&json!(5))), [5]);
        assert_eq!(task_numbers(Some(&json!([3.0, "2.0"]))), [2, 3]);
        assert_eq!(task_number(Some(&json!("Task 5: level 2"))), Some(5));
        for none in [
            json!(0),
            json!([0]),
            json!(-1),
            json!(""),
            json!("none"),
            json!({}),
        ] {
            assert_eq!(task_number(Some(&none)), None, "{none}");
        }
        assert!(task_numbers(None).is_empty());
        assert_eq!(file_names(Some(&json!("a.js, b.js"))), ["a.js", "b.js"]);
        assert_eq!(
            file_names(Some(&json!("[\"a.js\", 'b.js']"))),
            ["a.js", "b.js"]
        );
        assert_eq!(task_numbers(Some(&json!("[1, 2]"))), [1, 2]);
        let (b, _sent) = team();
        let (said, wrong) = call(
            &b,
            "lead",
            "board_assign",
            json!({"title": "x", "after": [9]}),
        );
        assert!(wrong && said.contains("no task 9"), "{said}");
    }
}
