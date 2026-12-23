//! Keeping computers awake while agents work.
//!
//! A desktop puts a computer to sleep when nobody has touched its keyboard or mouse for a while, and doesn't count a
//! model at work. Sleep in the middle of an answer cuts it off, and an agent on another computer loses its connection
//! when either end goes. So while an agent works, Shannon asks the computers its work needs not to go to sleep by
//! themselves. Closing the lid, choosing Sleep and an almost empty battery work as always, and so does the screen's lock.
//!
//! The asking is done by a small shell line that runs on that computer, here or over the shared SSH connection, and holds
//! the request for as long as Shannon tells it to. When Shannon ends, or the connection breaks, the request ends too:
//! nothing stays behind, and no setting is changed.

use crate::ssh;
use serde::Serialize;
use std::{
    collections::{BTreeSet, HashMap},
    process::Stdio,
    time::{Duration, Instant},
};
use tauri::async_runtime::JoinHandle;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, Command},
    sync::mpsc,
};

/// How often to see who is at work.
pub const LOOK_EVERY: Duration = Duration::from_secs(5);
/// How long a computer is still kept awake once the work is done: the next message often comes soon.
const LINGER: Duration = Duration::from_secs(120);
/// How often the other end hears that Shannon is still there, and after how many seconds without it lets go.
const BEAT: Duration = Duration::from_secs(45);
const SILENCE: u32 = 150;
/// How long asking may take.
const PATIENCE: Duration = Duration::from_secs(15);
/// When to ask again: after a request that was held and then ended, and after one that didn't work.
const SOON: Duration = Duration::from_secs(5);
const LATER: Duration = Duration::from_secs(60);

/// How keeping one computer awake is going.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct State {
    /// Its SSH destination; empty for this computer.
    pub host: String,
    pub on: bool,
    /// Why it can't be kept awake.
    pub why: String,
}

/// Holds the request on every computer that is needed.
pub struct Keeper {
    held: HashMap<String, Held>,
    news: mpsc::UnboundedSender<State>,
}

struct Held {
    until: Instant,
    task: JoinHandle<()>,
}

impl Keeper {
    pub fn new(news: mpsc::UnboundedSender<State>) -> Keeper {
        Keeper {
            held: HashMap::new(),
            news,
        }
    }

    pub fn holds_any(&self) -> bool {
        !self.held.is_empty()
    }

    /// These computers are needed now ("" is this one). One that no longer is may sleep again after a while.
    pub fn need(&mut self, hosts: BTreeSet<String>) {
        let now = Instant::now();
        for host in hosts {
            let news = self.news.clone();
            self.held
                .entry(host.clone())
                .or_insert_with(|| Held {
                    until: now,
                    task: tauri::async_runtime::spawn(hold(host, news)),
                })
                .until = now + LINGER;
        }
        self.let_go(|h| h.until <= now);
    }

    /// Let all of them sleep at once: the person has turned this off.
    pub fn none(&mut self) {
        self.let_go(|_| true);
    }

    fn let_go(&mut self, which: impl Fn(&Held) -> bool) {
        let news = &self.news;
        self.held.retain(|host, h| {
            if !which(h) {
                return true;
            }
            // Dropping its input is what ends the request.
            h.task.abort();
            let _ = news.send(State {
                host: host.clone(),
                ..Default::default()
            });
            false
        });
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.none();
    }
}

/// Keep one computer awake until this is aborted.
async fn hold(host: String, news: mpsc::UnboundedSender<State>) {
    let say = |on: bool, why: String| {
        let _ = news.send(State {
            host: host.clone(),
            on,
            why,
        });
    };
    loop {
        let wait = match ask(&host).await {
            Ok((mut child, mut input)) => {
                say(true, String::new());
                loop {
                    tokio::select! {
                        _ = child.wait() => break,
                        () = tokio::time::sleep(BEAT) => {
                            if input.write_all(b"on\n").await.is_err() {
                                break;
                            }
                        }
                    }
                }
                say(false, String::new());
                SOON
            }
            Err(why) => {
                say(false, why.unwrap_or_default());
                LATER
            }
        };
        tokio::time::sleep(wait).await;
    }
}

/// Ask a computer to stay awake. It does until the returned input is closed, or nothing is written to it for a while.
/// An error without words means that the computer couldn't be reached, which others already say.
async fn ask(host: &str) -> Result<(Child, ChildStdin), Option<String>> {
    let cmd = if host.is_empty() {
        let mut c = Command::new("sh");
        c.arg("-c").arg(script(SILENCE));
        c
    } else {
        ssh::connect(host, true).await.map_err(|_| None)?;
        let mut c = ssh::command(host, true);
        c.arg(host).arg("--").arg(script(SILENCE));
        c
    };
    match begin(cmd).await {
        // 255 is ssh's own way to say that it lost the other end.
        Err((Some(255), _)) if !host.is_empty() => Err(None),
        Err((_, why)) => Err(Some(why)),
        Ok(held) => Ok(held),
    }
}

/// Run that shell line, and wait for it to say that the request is held.
async fn begin(mut cmd: Command) -> Result<(Child, ChildStdin), (Option<i32>, String)> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| (None, e.to_string()))?;
    let (Some(input), Some(out), Some(mut err)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err((None, "it couldn't be asked".into()));
    };
    let mut line = String::new();
    let mut out = BufReader::new(out);
    match tokio::time::timeout(PATIENCE, out.read_line(&mut line)).await {
        Err(_) => return Err((None, "it didn't answer".into())),
        Ok(_) if line.trim() == "awake" => return Ok((child, input)),
        Ok(_) => {}
    }
    drop(input);
    let mut said = Vec::new();
    let ended = tokio::time::timeout(Duration::from_secs(2), async {
        let _ = err.read_to_end(&mut said).await;
        child.wait().await
    });
    let code = ended.await.ok().and_then(Result::ok).and_then(|s| s.code());
    let said = String::from_utf8_lossy(&said);
    let why = said.trim().lines().last().unwrap_or("it refused");
    Err((code, why.to_string()))
}

/// What runs on the computer that is to stay awake. `systemd-inhibit` holds the request while the shell inside it hears
/// from Shannon; "idle" is the kind that only holds off the automatic sleep, and that anyone may ask for, over SSH too.
/// KDE's desktop and systemd itself respect it. GNOME's goes by its own requests, so there one of those is held beside it.
fn script(silence: u32) -> String {
    format!(
        r#"command -v systemd-inhibit >/dev/null || {{ echo "it has no systemd-inhibit" >&2; exit 1; }}
why="An agent is at work"
export XDG_RUNTIME_DIR="${{XDG_RUNTIME_DIR:-/run/user/$(id -u)}}"
export DBUS_SESSION_BUS_ADDRESS="${{DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}}"
if command -v gnome-session-inhibit >/dev/null && busctl --user status org.gnome.SessionManager >/dev/null 2>&1; then
    gnome-session-inhibit --app-id Shannon --reason "$why" --inhibit suspend \
        sh -c 'while kill -0 "$1" 2>/dev/null; do sleep 5; done' wait $$ </dev/null >/dev/null 2>&1 &
fi
exec systemd-inhibit --what=idle --mode=block --who=Shannon --why="$why" \
    sh -c 'echo awake; while [ "$(timeout {silence} head -n 1)" = on ]; do :; done'"#
    )
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// A folder of stand-in programs that write down how they were called, and then run what they were given.
    fn programs(test: &str, names: &[&str]) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("shannon-awake-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in names {
            let path = dir.join(name);
            let run = "#!/bin/sh\necho \"$*\" >> \"$0.called\"\n\
                       while [ $# -gt 0 ] && [ \"$1\" != sh ]; do shift; done\n[ $# = 0 ] || exec \"$@\"\n";
            std::fs::write(&path, run).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        dir
    }

    fn line(programs: &Path, silence: u32) -> Command {
        let mut c = Command::new("sh");
        c.arg("-c").arg(script(silence));
        c.env("PATH", format!("{}:/usr/bin:/bin", programs.display()));
        c
    }

    fn called(programs: &Path, name: &str) -> String {
        std::fs::read_to_string(programs.join(format!("{name}.called"))).unwrap_or_default()
    }

    async fn ends_within(child: &mut Child, seconds: u64) -> bool {
        tokio::time::timeout(Duration::from_secs(seconds), child.wait())
            .await
            .is_ok()
    }

    #[tokio::test]
    async fn it_is_held_until_shannon_lets_go() {
        let dir = programs("lets-go", &["systemd-inhibit"]);
        let (mut child, mut input) = begin(line(&dir, 2)).await.unwrap();
        assert!(called(&dir, "systemd-inhibit").contains("--what=idle --mode=block --who=Shannon"));
        // Hearing from Shannon now and then, it goes on past the time it would wait in silence.
        for _ in 0..3 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            input.write_all(b"on\n").await.unwrap();
        }
        assert!(child.try_wait().unwrap().is_none());
        drop(input);
        assert!(ends_within(&mut child, 1).await);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn it_ends_by_itself_when_nothing_is_heard_from_shannon() {
        let dir = programs("silence", &["systemd-inhibit"]);
        let (mut child, input) = begin(line(&dir, 1)).await.unwrap();
        assert!(ends_within(&mut child, 4).await);
        drop(input);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn gnome_is_asked_in_its_own_way_too() {
        let dir = programs(
            "gnome",
            &["systemd-inhibit", "gnome-session-inhibit", "busctl"],
        );
        let (mut child, input) = begin(line(&dir, 5)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(called(&dir, "gnome-session-inhibit").contains("--inhibit suspend"));
        drop(input);
        assert!(ends_within(&mut child, 1).await);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_computer_that_cannot_says_why() {
        let dir = programs("without", &[]);
        for program in ["sh", "id"] {
            let real = ["/usr/bin", "/bin"].map(|d| Path::new(d).join(program));
            let real = real.iter().find(|p| p.exists()).unwrap();
            std::os::unix::fs::symlink(real, dir.join(program)).unwrap();
        }
        let mut c = line(&dir, 1);
        c.env("PATH", &dir);
        let (_, why) = begin(c).await.err().unwrap();
        assert_eq!(why, "it has no systemd-inhibit");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Over a real connection, like the tests in ssh.rs: the request is there while it is held, and gone after.
    #[tokio::test]
    #[ignore]
    async fn a_real_computer_is_kept_awake() {
        let host = std::env::var("SHANNON_TEST_SSH").expect("SHANNON_TEST_SSH");
        let held = || async {
            let list = "systemd-inhibit --list --no-pager";
            let said = crate::agent::run_quiet(Some(&host), list).await.unwrap();
            String::from_utf8_lossy(&said).contains("An agent is at work")
        };
        assert!(!held().await);
        let (child, input) = ask(&host).await.unwrap();
        assert!(held().await);
        drop((child, input));
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!held().await);
    }
}
