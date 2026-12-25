//! The team's shared task list.
//!
//! A task is given to one agent, or left open for whoever is free first. An open one is taken with `board_take`, which
//! makes it that agent's alone: the list is behind one lock, so two agents can't both have it. It stays on the list
//! with its owner's name, so everyone sees what is being done and what isn't.
//!
//! A task can wait for others (`after`), and says which board files it makes or changes (`files`): an open task can't
//! be taken while somebody is at work on one of its files, since the later of the two would overwrite the other.

use super::{AgentInfo, Board, Inner, MAX_TEXT, now};
use serde::Serialize;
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

    /// Why a task can't start yet, as the end of a sentence.
    fn held(&self, t: &Task) -> Option<String> {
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
            let known = |id: &u64| g.tasks.iter().any(|t| t.id == *id);
            if let Some(id) = new.after.iter().find(|id| !known(id)) {
                return Err(format!(
                    "There is no task {id} on the list yet. Put the tasks this one waits for on the list first, and \
                     use the numbers they get."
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
                files: new
                    .files
                    .iter()
                    .map(|f| file(f).to_string())
                    .filter(|f| !f.is_empty())
                    .take(40)
                    .collect(),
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
            self.hand(&task);
        }
        self.changed.notify_one();
        Ok(task)
    }

    /// What to tell whoever put a task on the list. `when`: when its owner reads it.
    pub(super) fn added(&self, by: &str, t: &Task, when: &str) -> String {
        let g = self.inner.lock().unwrap();
        let mut said = format!("Task {} is on the list, ", t.id);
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
        // Giving it out all the same is up to whoever does. An open one isn't given out before that is over.
        let clash = g
            .tasks
            .iter()
            .filter(|o| {
                !t.owner.is_empty() && o.id != t.id && o.owner != t.owner && o.is_under_way()
            })
            .find_map(|o| shared(t, o).map(|f| (f.to_string(), o)));
        if let Some((f, o)) = clash {
            said.push_str(&format!(
                " Careful: {} is changing {f} too, for task {}. Whoever puts it on the board last overwrites the \
                 other's, so tell them who goes first, or use `after`.",
                g.called(&o.owner),
                o.id
            ));
        }
        if g.is_coordinator(by) && ready(&g.tasks).is_empty() {
            let without: Vec<String> = g
                .agents
                .values()
                .filter(|a| a.role == "worker" && !a.is_unwell())
                .filter(|a| {
                    !g.tasks
                        .iter()
                        .any(|t| t.owner == a.name && t.is_under_way())
                })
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

    /// Tell a task's owner that it can start.
    fn hand(&self, t: &Task) {
        if t.by == t.owner {
            let text = format!(
                "Task {} ({}), which is yours, can start now: what it waited for is done.",
                t.id, t.title
            );
            self.post_about("board", &t.owner, &text, "task", Some(t.id));
        } else {
            let text = self.inner.lock().unwrap().whole(t);
            self.post_about(&t.by, &t.owner, &text, "task", Some(t.id));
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
            .map(|t| g.task_line(t))
            .collect();
        left.join("\n")
    }

    /// How many open tasks could start now.
    pub fn ready(&self) -> usize {
        ready(&self.inner.lock().unwrap().tasks).len()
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
            "doing" | "in_progress" if t.is_open() || (t.owner == who && !t.given) => {
                self.take(who, Some(id))
            }
            "todo" | "doing" | "in_progress" => {
                let status = if status == "todo" { "todo" } else { "doing" };
                self.move_task(id, status, note);
                (format!("Task {id} is {status}."), false)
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
                        t.given = false;
                        t.began = 0.0;
                    }
                    t.status = if status == "open" { "todo" } else { "dropped" }.into();
                    if let Some(n) = note {
                        t.note = n.chars().take(4000).collect();
                    }
                });
                if status == "open" {
                    // Everyone may be asked again, except whoever just gave it back.
                    let mut g = self.inner.lock().unwrap();
                    for (agent, seen) in g.offered.iter_mut() {
                        if agent != who {
                            seen.remove(&id);
                        }
                    }
                    g.offered.entry(who.into()).or_default().insert(id);
                }
                let said = if status == "open" {
                    "is back on the list, for whoever is free"
                } else {
                    "isn’t needed any more"
                };
                if !t.owner.is_empty() && t.owner != who && t.given && !t.is_over() {
                    let text = format!(
                        "{about} {said}. Stop working on it, and put what you have on the board if it is of use to \
                         somebody.{because}"
                    );
                    self.post(who, &t.owner, &text, "message");
                } else if !leads && !coordinator.is_empty() {
                    self.post(
                        who,
                        &coordinator,
                        &format!("{about} {said}.{because}"),
                        "message",
                    );
                }
                self.release().iter().for_each(|t| self.hand(t));
                self.changed.notify_one();
                (format!("Task {id} {said}."), false)
            }
            "done" | "blocked" => {
                if status == "blocked" && note.is_none() {
                    return ("Say in `note` what is in the way.".into(), true);
                }
                self.edit(id, |t| {
                    // Done without having been taken: it is whoever did it.
                    if t.owner.is_empty() && who != "person" {
                        t.owner = who.into();
                        t.given = true;
                    }
                    t.status = status.into();
                    if let Some(n) = note {
                        t.note = n.chars().take(4000).collect();
                    }
                });
                let freed = self.release();
                let next = if who == "person" {
                    String::new()
                } else {
                    self.next_for(who, &coordinator)
                };
                let text = format!(
                    "{about} is {status}{}",
                    note.map_or(".".to_string(), |n| format!(":\n{n}"))
                );
                // Whoever gave it hears, or has it when someone else moved it. So does whoever puts the pieces together.
                let mut hears = vec![if t.by != who { &t.by } else { &t.owner }];
                if !hears.contains(&&coordinator) {
                    hears.push(&coordinator);
                }
                hears.retain(|h| !h.is_empty() && *h != who);
                for to in &hears {
                    let more = if **to == coordinator && status == "done" {
                        self.where_it_stands(who)
                    } else {
                        String::new()
                    };
                    self.post_about(who, to, &format!("{text}{more}"), "task", Some(id));
                }
                freed.iter().for_each(|t| self.hand(t));
                self.changed.notify_one();
                let knows: Vec<String> = hears.iter().map(|h| self.called(h)).collect();
                let know = match knows.len() {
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

    /// What an agent that has just finished something can go on with, as the end of an answer.
    fn next_for(&self, agent: &str, coordinator: &str) -> String {
        if !self.under_way(agent).is_empty() && agent != coordinator {
            return String::new();
        }
        let mut g = self.inner.lock().unwrap();
        let lines = g.ready_lines(|_| true);
        if lines.is_empty() {
            return if agent == coordinator {
                String::new()
            } else {
                " No open task can start now, so end your turn: you are woken when there is something for you.".into()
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
        format!(
            "\n\n({} is free now, and no open task can start.)",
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

    /// The list, or all about one task, as a model reads it.
    pub(super) fn tasks_text(&self, id: Option<u64>) -> (String, bool) {
        let g = self.inner.lock().unwrap();
        if let Some(id) = id {
            return match g.tasks.iter().find(|t| t.id == id) {
                Some(t) => (format!("{}\n\n{}", g.task_line(t), g.whole(t)), false),
                None => (format!("There is no task {id}."), true),
            };
        }
        if g.tasks.is_empty() {
            return ("No tasks yet.".into(), false);
        }
        let lines: Vec<String> = g.tasks.iter().map(|t| g.task_line(t)).collect();
        (lines.join("\n"), false)
    }
}

impl Inner {
    fn task_line(&self, t: &Task) -> String {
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
                self.called(&t.owner),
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

/// Task numbers as models write them: `[1, 2]`, `"1, 2"`, `3` or `["#1"]`.
pub(super) fn task_numbers(v: Option<&serde_json::Value>) -> Vec<u64> {
    use serde_json::Value;
    let mut out: Vec<u64> = match v {
        Some(Value::Array(all)) => all.iter().flat_map(|v| task_numbers(Some(v))).collect(),
        Some(Value::Number(n)) => n.as_u64().into_iter().collect(),
        Some(Value::String(s)) => s
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect(),
        _ => Vec::new(),
    };
    out.sort_unstable();
    out.dedup();
    out
}

/// File names as models write them: a list, one string with commas, or a list written out as a string.
pub(super) fn file_names(v: Option<&serde_json::Value>) -> Vec<String> {
    use serde_json::Value;
    let one = |s: &str| {
        s.split([',', '\n'])
            .map(|f| f.trim_matches(|c: char| c.is_whitespace() || "[]\"'`".contains(c)))
            .filter(|f| !f.is_empty())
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
    use serde_json::{Value, json};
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

    #[test]
    fn an_open_task_goes_to_whoever_takes_it_first_and_stays_on_the_list() {
        let (b, mut sent) = team();
        let id = open(&b, "sounds", json!({"detail": "Make beep.wav."}));
        assert!(sent.try_recv().is_err(), "nobody in particular is told");
        assert!(
            b.tasks_text(None)
                .0
                .contains("[open] sounds (for whoever is free)")
        );

        let (said, wrong) = call(&b, "quick", "board_take", json!({}));
        assert!(!wrong && said.contains("Make beep.wav."), "{said}");
        assert!(b.tasks_text(None).0.contains("[doing] sounds (quick)"));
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
    fn numbers_and_names_are_read_as_models_write_them() {
        assert_eq!(task_numbers(Some(&json!(["#2", 1, "1"]))), [1, 2]);
        assert_eq!(task_numbers(Some(&json!("tasks 3 and 4"))), [3, 4]);
        assert_eq!(task_numbers(Some(&json!(5))), [5]);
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
