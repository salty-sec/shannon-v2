//! Bringing agents back. An agent goes down for one of three reasons, and each has its own way out:
//!
//! - **Its model server** isn't there: it was never started, it crashed, or somebody stopped it. Betty starts it when
//!   the agent begins and again when it crashes (the profile's `[server]` table says how), holding the agent's request
//!   meanwhile, so most of the time all there is to do here is to say so. When Betty can't, Shannon keeps an eye on
//!   the server, and the agent goes on as soon as it answers, whoever started it.
//! - **Its computer** can't be reached: it sleeps, it was turned off, the network dropped. Shannon keeps trying, and
//!   carries on the agent's conversation once it is there again.
//! - **Its Betty** ended. It is started again with the same conversation.
//!
//! And its answer may break off with everything still there: the engine behind the server crashed, say, or lost the
//! graphics card when the computer slept. The next request usually finds it well again, so the agent soon carries on.
//!
//! The coordinator isn't bothered with a hiccup that mends itself. It hears of trouble when somebody has to go without
//! the agent, and hears again when the agent is back. Whatever is tried by itself is tried only so often without a
//! turn getting finished in between, because the work itself may be what brings a server down; after that it waits for
//! the person, whose Try again starts the count afresh.

use super::{Live, Swarm};
use crate::{agent, machines, ssh};
use serde_json::json;
use std::{
    sync::{Arc, atomic::Ordering::SeqCst},
    time::{Duration, Instant},
};
use tokio::sync::Notify;

/// How often an agent is brought back by itself without finishing a turn in between.
const MAX_TRIES: u32 = 3;
/// How often to look whether a model server that is down answers again.
const LOOK_EVERY: Duration = Duration::from_secs(15);
/// Waits between tries at a computer that can't be reached, in seconds; then every minute, for as long as the swarm runs.
const WAITS: [u64; 6] = [2, 5, 10, 20, 30, 45];
/// Waits before an agent whose answer broke off carries on, in seconds: by how often that has happened.
const BREATHERS: [u64; MAX_TRIES as usize] = [3, 15, 45];
/// How long a computer may be away before the others are told not to wait.
const PATIENCE: Duration = Duration::from_secs(90);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Trouble {
    /// Its model server isn't running.
    Server,
    /// Its computer can't be reached.
    Computer,
    /// Its Betty has ended, and won't be started again by itself.
    Betty,
    /// Its last request failed for another reason. Nothing keeps it from trying the next one.
    Request,
}

/// How an agent's troubles stand.
#[derive(Default)]
pub(super) struct Care {
    pub trouble: Option<Trouble>,
    /// It has been ready for work.
    pub well: bool,
    /// It was, and then something went wrong: its return is news.
    pub went_down: bool,
    /// Betty is starting its model server, or waiting for it.
    pub waiting: bool,
    /// Why its model server couldn't be started before it was ready itself.
    pub failed: Option<String>,
    /// Its turn was cut off, so it is told to carry on when it is back.
    pub cut_off: bool,
    /// Its answer broke off, and it carries on by itself in a moment.
    pub again: bool,
    /// How often it was brought back without finishing a turn since.
    pub tries: u32,
    /// The others were told not to wait for it.
    pub told: bool,
    /// Something is bringing it back at this moment.
    pub at_work: bool,
    /// When its model server was last looked at.
    looked: Option<Instant>,
    /// Rouses whatever waits to try again.
    pub wake: Arc<Notify>,
}

impl Care {
    /// Whether messages for it wait until it is back.
    pub fn holds(&self) -> bool {
        match self.trouble {
            Some(Trouble::Server | Trouble::Computer | Trouble::Betty) => true,
            Some(Trouble::Request) => self.again,
            None => false,
        }
    }
}

/// Why an agent couldn't be started, and whether that is because its computer is out of reach.
pub(super) struct Fail {
    pub lost: bool,
    pub why: String,
}

const CARRY_ON: &str = "You were cut off in the middle of your work, through no fault of yours. That is over now, and everything before it \
     is still here. Carry on where you left off.";

impl Swarm {
    fn care<T>(&self, id: &str, f: impl FnOnce(&mut Live) -> T) -> Option<T> {
        self.live.lock().unwrap().get_mut(id).map(f)
    }

    pub(super) fn is_stopping(&self) -> bool {
        self.stopping.load(SeqCst)
    }

    /// Start an agent's Betty, or start it again with the conversation it had, and see to it when that doesn't work.
    /// `ask` lets SSH ask for a password.
    pub(super) async fn bring_up(self: &Arc<Self>, id: &str, ask: bool) {
        match self.launch(id, ask).await {
            Ok(()) => {}
            Err(f) if f.lost => self.lost(id, &f.why),
            Err(f) => self.betty_down(id, &f.why, &f.why),
        }
    }

    /// News of its model server, from its Betty.
    pub(super) fn server_news(&self, id: &str, state: &str, message: &str) {
        self.board.activity(id, "step", message);
        let Some((ready, busy, first)) = self.care(id, |l| {
            let was = l.care.waiting;
            match state {
                "failed" => {
                    l.care.waiting = false;
                    // During a turn the error that ends it says so too.
                    if !l.ready {
                        l.care.failed = Some(message.to_string());
                    }
                }
                "ready" => {
                    l.care.waiting = false;
                    l.care.failed = None;
                }
                _ => {
                    l.care.waiting = true;
                    // A reply that was cut off comes again from the start.
                    l.reply.truncate(l.settled);
                }
            }
            (l.ready, l.busy, was != l.care.waiting)
        }) else {
            return;
        };
        let called = self.board.called(id);
        match state {
            "starting" | "waiting" => {
                self.board.update(id, |a| {
                    if ready {
                        a.status = "recovering".into();
                    }
                    a.detail = if state == "starting" {
                        "starting its model".into()
                    } else {
                        "waiting for its model to be ready".into()
                    };
                    a.last_heard = crate::board::now();
                });
                if first && ready {
                    self.to_person(&format!(
                        "{called}’s model server stopped. It is being brought back, and {called} goes on when it is there."
                    ));
                }
            }
            "ready" => {
                self.board.update(id, |a| {
                    if ready {
                        a.status = if busy { "working" } else { "idle" }.into();
                    }
                    a.detail = "its model is running".into();
                    a.last_heard = crate::board::now();
                });
                if first && ready {
                    self.to_person(&format!("{called}’s model is running again."));
                }
            }
            _ => {}
        }
    }

    /// It can't go on: its model server isn't running, and its Betty has given up on it.
    pub(super) fn server_down(self: &Arc<Self>, id: &str, detail: &str, said: &str) {
        self.care(id, |l| {
            l.care.trouble = Some(Trouble::Server);
            l.care.went_down |= l.care.well;
            l.care.waiting = false;
            l.care.cut_off |= l.busy;
            l.care.at_work = false;
            l.care.looked = Some(Instant::now());
        });
        self.board.update(id, |a| {
            a.status = "error".into();
            a.detail = detail.into();
            a.why = said.into();
            a.needs = String::new();
        });
        self.board.activity(id, "error", said);
        let called = self.board.called(id);
        self.tell(
            id,
            &format!(
                "{called} can't go on: its model server isn't running. Don't wait for it. You'll hear when it is back."
            ),
        );
        // What the person can do about it depends on whether anyone has said how it is started.
        let (s, id) = (self.clone(), id.to_string());
        tauri::async_runtime::spawn(async move {
            if let Some(Ok(state)) = s.look_at_server(&id).await {
                let unknown = !state.can_start && state.local && !state.answering;
                s.board.update(&id, |a| {
                    if a.status == "error" && unknown {
                        a.needs = "setup".into();
                        a.detail = "its model is off, and nobody has said how it starts".into();
                    }
                });
            }
        });
    }

    /// Its request failed, though its model server is there. When the answer broke off, the agent carries on after a
    /// moment; a server that turned the request down would only do so again.
    pub(super) fn request_failed(self: &Arc<Self>, id: &str, said: &str) {
        let Some(tries) = self.care(id, |l| {
            l.care.trouble = Some(Trouble::Request);
            l.care.again = !turned_down(said) && l.care.tries < MAX_TRIES;
            l.care.tries += u32::from(l.care.again);
            l.care.again.then_some(l.care.tries)
        }) else {
            return;
        };
        let Some(tries) = tries else {
            let short: String = said.chars().take(200).collect();
            self.board.update(id, |a| {
                a.status = "error".into();
                a.detail = short.chars().take(160).collect();
                a.why = said.into();
            });
            let called = self.board.called(id);
            self.tell(
                id,
                &format!("{called} was stopped by an error: {short}. Don't wait for it."),
            );
            return;
        };
        self.board.update(id, |a| {
            a.status = "recovering".into();
            a.detail = "its answer broke off; it carries on in a moment".into();
            a.why = said.into();
        });
        let mut wait = BREATHERS[(tries as usize - 1).min(BREATHERS.len() - 1)];
        let (s, id) = (self.clone(), id.to_string());
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(wait)).await;
                let busy = s.care(&id, |l| {
                    // The person was faster, or something else happened to it.
                    if s.is_stopping() || l.care.trouble != Some(Trouble::Request) || !l.care.again
                    {
                        return None;
                    }
                    if !l.busy {
                        l.care.trouble = None;
                        l.care.cut_off = false;
                        l.resume = Some(CARRY_ON.into());
                    }
                    Some(l.busy)
                });
                match busy.flatten() {
                    None => return,
                    // The turn that failed hasn't quite ended.
                    Some(true) => wait = 1,
                    Some(false) => break,
                }
            }
            s.board.update(&id, |a| {
                a.status = "idle".into();
                a.detail = "carrying on".into();
                a.why = String::new();
            });
            s.flush(&id);
        });
    }

    async fn look_at_server(&self, id: &str) -> Option<Result<machines::ServerState, String>> {
        let (host, profile) = self.care(id, |l| (l.host(), l.spec.profile.clone()))?;
        Some(machines::server_state(host.as_deref(), &profile).await)
    }

    /// See whether the model servers that were down answer again: the person may have started one by hand, or from
    /// anywhere else in Shannon.
    pub(super) fn watch_servers(self: &Arc<Self>) {
        let due: Vec<String> = self
            .live
            .lock()
            .unwrap()
            .iter_mut()
            .filter(|(_, l)| {
                l.care.trouble == Some(Trouble::Server)
                    && l.ready
                    && !l.busy
                    && !l.care.at_work
                    && l.care.looked.is_none_or(|at| at.elapsed() > LOOK_EVERY)
            })
            .map(|(id, l)| {
                l.care.looked = Some(Instant::now());
                id.clone()
            })
            .collect();
        for id in due {
            let s = self.clone();
            tauri::async_runtime::spawn(async move {
                if !matches!(s.look_at_server(&id).await, Some(Ok(st)) if st.answering) {
                    return;
                }
                let tries = s.care(&id, |l| {
                    (l.care.trouble == Some(Trouble::Server) && !l.care.at_work)
                        .then_some(l.care.tries)
                });
                match tries.flatten() {
                    Some(n) if n >= MAX_TRIES => {
                        s.board.update(&id, |a| {
                            a.detail =
                                "its model server keeps stopping during the same piece of work"
                                    .into();
                        });
                    }
                    Some(_) => {
                        s.care(&id, |l| l.care.tries += 1);
                        s.is_back(&id);
                    }
                    None => {}
                }
            });
        }
    }

    /// Its Betty ended.
    pub(super) fn ended(self: &Arc<Self>, id: &str, code: Option<i32>) {
        if self.care(id, |l| l.choosing) == Some(true) {
            // It never got to say whether it takes one of the open tasks.
            self.board.not_offered(id);
        }
        let Some((said, host, resumes, tries)) = self.care(id, |l| {
            l.agent = None;
            l.care.cut_off |= l.busy;
            l.busy = false;
            l.take_back();
            l.care.went_down |= l.care.well;
            l.ready = false;
            l.care.waiting = false;
            (
                l.stderr.clone(),
                l.host(),
                l.session.is_some(),
                l.care.tries,
            )
        }) else {
            return;
        };
        if self.board.agent(id).is_some_and(|a| a.status == "stopped") {
            return;
        }
        let last = said
            .iter()
            .rev()
            .find(|s| !s.trim().is_empty())
            .cloned()
            .unwrap_or_default();
        // 255 is ssh's own way to say that it lost, or never had, the other end. It also says it of a Betty that was
        // killed there, and then the connection is still open.
        if let (Some(host), Some(255)) = (&host, code) {
            let (s, id, host) = (self.clone(), id.to_string(), host.clone());
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(300)).await;
                if ssh::is_open(&host).await {
                    s.betty_ended(
                        &id,
                        "its Betty process was killed",
                        &said,
                        &last,
                        resumes,
                        tries,
                    );
                } else {
                    s.lost(&id, &last);
                }
            });
            return;
        }
        if said.iter().any(|l| l.contains("unexpected argument")) {
            let machine = self.board.agent(id).map_or(String::new(), |a| a.machine);
            self.betty_down(
                id,
                "its Betty is older than this Shannon",
                &format!("Betty on {machine} doesn’t know something this Shannon asks of it. Update Betty there, then try again.\n\n{last}"),
            );
            return;
        }
        let why = match code {
            Some(c) => format!("its Betty process ended (exit code {c})"),
            None => "its Betty process was killed".into(),
        };
        self.betty_ended(id, &why, &said, &last, resumes, tries);
    }

    /// It ended by itself: start it again with the conversation it had, unless that has been done often enough.
    fn betty_ended(
        self: &Arc<Self>,
        id: &str,
        why: &str,
        said: &[String],
        last: &str,
        resumes: bool,
        tries: u32,
    ) {
        if resumes && tries < MAX_TRIES {
            self.care(id, |l| l.care.tries += 1);
            self.board.activity(id, "error", why);
            self.board.update(id, |a| {
                a.status = "recovering".into();
                a.detail = format!("{why}; starting it again");
            });
            let (s, id) = (self.clone(), id.to_string());
            tauri::async_runtime::spawn(async move { s.bring_up(&id, false).await });
            return;
        }
        let detail = if last.is_empty() {
            why.to_string()
        } else {
            format!("{why}: {last}")
        };
        self.betty_down(id, &detail, &said.join("\n"));
    }

    /// Its Betty isn't running and won't be started again by itself.
    fn betty_down(self: &Arc<Self>, id: &str, detail: &str, said: &str) {
        self.care(id, |l| {
            l.care.trouble = Some(Trouble::Betty);
            l.care.went_down |= l.care.well;
            l.care.at_work = false;
        });
        self.board.update(id, |a| {
            a.status = "down".into();
            a.detail = detail.into();
            a.why = said.into();
            a.needs = String::new();
        });
        self.board.activity(id, "error", detail);
        let called = self.board.called(id);
        self.tell(
            id,
            &format!(
                "{called} is down: {detail}. Don't wait for it; do its part another way. You'll hear if it comes back."
            ),
        );
    }

    /// Its computer can't be reached (any more). Keep trying for as long as the swarm runs.
    fn lost(self: &Arc<Self>, id: &str, why: &str) {
        let Some(false) = self.care(id, |l| {
            l.care.trouble = Some(Trouble::Computer);
            std::mem::replace(&mut l.care.at_work, true)
        }) else {
            return;
        };
        self.board.activity(id, "error", why);
        let (s, id, why) = (self.clone(), id.to_string(), why.to_string());
        tauri::async_runtime::spawn(async move { s.rejoin(&id, why).await });
    }

    async fn rejoin(self: Arc<Self>, id: &str, mut why: String) {
        let Some((host, wake, new)) = self.care(id, |l| {
            (
                l.spec.host.trim().to_string(),
                l.care.wake.clone(),
                l.session.is_none(),
            )
        }) else {
            return;
        };
        let trying = if new { "starting" } else { "recovering" };
        let began = Instant::now();
        let mut waits = WAITS.into_iter();
        loop {
            let locked = signed_out(&why);
            let late = locked || began.elapsed() > PATIENCE;
            self.board.update(id, |a| {
                a.status = if late { "down" } else { trying }.into();
                a.detail = if locked {
                    "its computer wants a password".into()
                } else {
                    "its computer can’t be reached; still trying".into()
                };
                a.why = why.clone();
                a.needs = if locked {
                    "sign-in".into()
                } else {
                    String::new()
                };
            });
            if late {
                let called = self.board.called(id);
                self.tell(
                    id,
                    &format!(
                        "{called}'s computer can't be reached. Don't wait for it. You'll hear when it is back."
                    ),
                );
            }
            let wait = Duration::from_secs(waits.next().unwrap_or(60));
            // Asked for by the person, this may put a password prompt on the screen. By itself it never does.
            let ask = tokio::select! {
                () = tokio::time::sleep(wait) => false,
                () = wake.notified() => true,
            };
            if self.is_stopping() {
                return;
            }
            if ask {
                self.board.update(id, |a| {
                    a.status = trying.into();
                    a.detail = "connecting to its computer".into();
                    a.needs = String::new();
                });
            }
            let went = match ssh::connect(&host, !ask).await {
                Ok(()) => self.launch(id, ask).await,
                Err(why) => Err(Fail { lost: true, why }),
            };
            match went {
                // Its `ready` does the rest.
                Ok(()) => break,
                Err(f) if f.lost => why = f.why,
                Err(f) => {
                    self.betty_down(id, &f.why, &f.why);
                    return;
                }
            }
        }
        self.care(id, |l| l.care.at_work = false);
    }

    /// It is ready for work, for the first time or again: its Betty is up, and its model answers.
    pub(super) fn is_back(self: &Arc<Self>, id: &str) {
        let Some((returns, told, carries_on)) = self.care(id, |l| {
            l.care.trouble = None;
            l.care.waiting = false;
            l.care.at_work = false;
            l.care.well = true;
            // It doesn't wait to be told to go on: whoever gave it the work may be busy with something else.
            let cut_off = std::mem::take(&mut l.care.cut_off);
            if cut_off {
                l.resume = Some(CARRY_ON.into());
            }
            (
                std::mem::take(&mut l.care.went_down),
                std::mem::take(&mut l.care.told),
                cut_off,
            )
        }) else {
            return;
        };
        self.board.update(id, |a| {
            a.status = "idle".into();
            a.detail = "waiting for messages".into();
            a.why = String::new();
            a.needs = String::new();
            a.last_heard = crate::board::now();
        });
        if returns || told {
            let called = self.board.called(id);
            if told && id != self.coordinator {
                let open: Vec<String> = self
                    .board
                    .open_tasks(id)
                    .iter()
                    .map(|t| format!("{} ({})", t.id, t.title))
                    .collect();
                let rest = if open.is_empty() {
                    "It has no open task.".into()
                } else if carries_on {
                    format!(
                        "It carries on with {}. If somebody else did that meanwhile, tell it so.",
                        open.join(", ")
                    )
                } else {
                    format!("It still has {}.", open.join(", "))
                };
                self.board.post(
                    "board",
                    &self.coordinator,
                    &if returns {
                        format!("{called} is back, and remembers everything up to when it went down. {rest}")
                    } else {
                        format!("{called} is here now, and ready for work. {rest}")
                    },
                    "system",
                );
            } else {
                self.to_person(&format!("{called} is back."));
            }
        }
        self.flush(id);
        self.board.changed.notify_one();
    }

    /// The person wants it back: start what isn't running, or try again at once.
    pub fn retry(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let (trouble, at_work, busy, wake) = self
            .care(id, |l| {
                l.care.tries = 0;
                (l.care.trouble, l.care.at_work, l.busy, l.care.wake.clone())
            })
            .ok_or_else(|| format!("No agent called {id}."))?;
        let recovering = |detail: &str| {
            self.board.update(id, |a| {
                a.status = "recovering".into();
                a.detail = detail.into();
                a.needs = String::new();
            });
        };
        match trouble {
            Some(Trouble::Computer) => wake.notify_one(),
            _ if at_work => {}
            Some(Trouble::Betty) => {
                self.care(id, |l| l.care.at_work = true);
                recovering("starting its Betty");
                let (s, id) = (self.clone(), id.to_string());
                tauri::async_runtime::spawn(async move {
                    s.care(&id, |l| l.care.at_work = false);
                    s.bring_up(&id, true).await;
                });
            }
            Some(Trouble::Server) => {
                recovering("starting its model");
                self.revive_server(id);
            }
            _ if busy => {
                // Stalled: end the turn and have it go on. A server that no longer answers is started afresh first.
                self.care(id, |l| {
                    l.resume = Some(CARRY_ON.into());
                    if let Some(a) = &l.agent {
                        let _ = a.send(&json!({"type": "cancel"}));
                    }
                });
                recovering("starting its turn again");
                self.revive_server(id);
            }
            _ => {
                self.care(id, |l| {
                    l.care.trouble = None;
                    l.resume = Some(CARRY_ON.into());
                });
                self.flush(id);
            }
        }
        Ok(())
    }

    /// Start its model server if it isn't running, start it afresh if it is but doesn't answer, and let the agent go on.
    fn revive_server(self: &Arc<Self>, id: &str) {
        let Some((host, profile)) = self.care(id, |l| {
            l.care.trouble = Some(Trouble::Server);
            l.care.at_work = true;
            (l.host(), l.spec.profile.clone())
        }) else {
            return;
        };
        let (s, id) = (self.clone(), id.to_string());
        tauri::async_runtime::spawn(async move {
            let host = host.as_deref();
            let went = match machines::server_state(host, &profile).await {
                Ok(st) if st.answering => Ok(String::new()),
                Ok(st) if st.running => machines::server(host, &profile, "restart").await,
                Ok(_) => machines::server(host, &profile, "start").await,
                Err(e) => Err(e),
            };
            if s.is_stopping() {
                return;
            }
            match went {
                Ok(_) => s.is_back(&id),
                Err(why) => s.server_down(&id, "its model didn’t start", &why),
            }
        });
    }

    /// Say something on the board for the person's eyes; it goes to no agent.
    pub(super) fn to_person(&self, text: &str) {
        self.board.post("board", "person", text, "note");
    }
}

/// Whether a model server turned a request down (Betty: "the model server answered 400: …"), rather than failing at it
/// or asking for patience: 408 (it took too long), 425 (too early) and 429 (too many requests) mean try again later.
fn turned_down(said: &str) -> bool {
    said.split("server answered ").nth(1).is_some_and(|code| {
        code.starts_with('4') && !["408", "425", "429"].iter().any(|c| code.starts_with(c))
    })
}

/// Whether an SSH login failed for want of a password, rather than for want of a computer.
fn signed_out(why: &str) -> bool {
    let why = why.to_lowercase();
    ["permission denied", "password", "authenticat"]
        .iter()
        .any(|w| why.contains(w))
}

/// Ends what is left of an agent's Betty on another computer: when the connection drops, it may still be finishing the
/// turn it was in, and two of them mustn't write to one conversation. `$d` holds the swarm's folder there.
pub(super) fn end_leftover(id: &str) -> String {
    format!(
        "o=$(cat \"$d/{id}.pid\" 2>/dev/null) && ps -o args= -p \"$o\" 2>/dev/null | grep -qF 'swarm/{id}.toml' && {{ \
         kill \"$o\"; for i in 1 2 3 4 5 6 7 8 9 10 11 12; do kill -0 \"$o\" 2>/dev/null || break; sleep 0.25; done; \
         kill -9 \"$o\" 2>/dev/null; }}; rm -f \"$d/{id}.pid\"; "
    )
}

/// Where that Betty writes its process id, for the shell there (run right before Betty takes the shell's place).
pub(super) fn leave_pid(id: &str) -> String {
    format!(
        "echo $$ > \"$HOME/.local/state/shannon-v2/swarm/{}.pid\" && ",
        agent::sh_quote(id)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_turned_down_is_not_sent_again() {
        assert!(turned_down(
            "the model server answered 400: the prompt is too long"
        ));
        for said in [
            "the model server reported: UR_RESULT_ERROR_DEVICE_LOST",
            "the model server answered 500: out of memory at 4096",
            "the model server answered 429: too many requests",
            "the model server answered 408: timed out after 4 minutes",
            "the model server answered 425: too early",
            "couldn't understand the model server's reply: 4",
        ] {
            assert!(!turned_down(said), "{said}");
        }
    }

    #[test]
    fn a_locked_computer_is_not_a_missing_one() {
        assert!(signed_out(
            "me@box: Permission denied (publickey,password)."
        ));
        for why in [
            "ssh: connect to host box port 22: No route to host",
            "Connection timed out",
            "it took more than 90 seconds",
        ] {
            assert!(!signed_out(why), "{why}");
        }
    }

    /// The very shell lines that run on the other computer, run here.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_an_agent_left_behind_is_ended_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("shannon-leftover-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("swarm")).unwrap();
        let d = dir.join("swarm");
        let sh = |script: String| {
            std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("d='{}'; {script} true", d.display()))
                .status()
                .unwrap()
                .success()
        };
        // A shell with the agent's settings file among its arguments, as its Betty has.
        let start = |args: &[&str]| {
            std::process::Command::new("sh")
                .args(["-c", "read line"])
                .args(args)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        };
        let mut its = start(&["--settings", &d.join("ada.toml").display().to_string()]);
        let mut other = start(&["something else"]);
        std::fs::write(d.join("ada.pid"), its.id().to_string()).unwrap();
        // Reaped as soon as it ends, as its own parent there would.
        let gone = std::thread::spawn(move || its.wait().unwrap());
        assert!(sh(end_leftover("ada")));
        gone.join().unwrap();
        assert!(!d.join("ada.pid").exists());
        // A process id that belongs to somebody else by now is left alone.
        std::fs::write(d.join("ada.pid"), other.id().to_string()).unwrap();
        assert!(sh(end_leftover("ada")));
        assert!(other.try_wait().unwrap().is_none());
        // And so is a computer where nothing was left.
        assert!(sh(end_leftover("nobody")));
        other.kill().unwrap();
        other.wait().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
