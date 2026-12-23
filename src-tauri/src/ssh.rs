//! One SSH connection per computer, shared by everything Shannon does there: agents, looks at its model servers, files,
//! saved conversations. OpenSSH does the sharing (`ControlMaster`), through a socket under Shannon's state folder.
//!
//! What OpenSSH leaves to us is who logs in. Commands started at the same moment, before there is a connection to
//! share, would each log in by themselves, and ask for the password as many times. So `connect` goes first, one login at
//! a time per computer: the others wait for it, and share how it went, a "no" included.
//!
//! The connection stays open while Shannon is, and closes by itself ten minutes after.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command};

/// How long a connection nobody uses stays open, in seconds.
const IDLE: u32 = 600;
/// How often Shannon shows it is still there: well inside `IDLE`.
const STILL_HERE: Duration = Duration::from_secs(240);
/// How long a login may take: someone may have to find the password.
const PATIENCE: Duration = Duration::from_secs(180);

/// The ssh command for `host`, sharing its connection (the destination is added by the caller). A `quiet` one never asks
/// for a password: it is for what Shannon looks up by itself (whether a computer is there, its saved conversations),
/// which must not put a password prompt in front of someone who asked for nothing.
pub fn command(host: &str, quiet: bool) -> Command {
    let mut cmd = Command::new("ssh");
    cmd.args([
        "-o",
        "ControlMaster=auto",
        "-o",
        &format!("ControlPath={}", socket(host).display()),
        "-o",
        &format!("ControlPersist={IDLE}"),
        "-o",
        "ServerAliveInterval=30",
        "-o",
        if quiet {
            "ConnectTimeout=6"
        } else {
            "ConnectTimeout=15"
        },
    ]);
    if quiet {
        cmd.args(["-o", "BatchMode=yes"]);
        return cmd;
    }
    // A password, if one is needed, comes from the desktop's prompt: there is no terminal to type it in.
    let askpass = std::env::var("SSH_ASKPASS").ok().or_else(|| {
        [
            "/usr/bin/ksshaskpass",
            "/usr/lib/ssh/x11-ssh-askpass",
            "/usr/bin/ssh-askpass",
            "/usr/lib/openssh/gnome-ssh-askpass",
        ]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .map(String::from)
    });
    if let Some(a) = askpass {
        cmd.env("SSH_ASKPASS", a)
            .env("SSH_ASKPASS_REQUIRE", "prefer");
    }
    cmd
}

/// Make sure there is a connection to `host`, logging in if there isn't one. Everything that runs over SSH calls this
/// first. A `quiet` login works only where no password is needed (a key).
pub async fn connect(host: &str, quiet: bool) -> Result<(), String> {
    let door = {
        let mut doors = DOORS.lock().unwrap();
        doors.entry(host.to_string()).or_default().clone()
    };
    door.enter(&Computer(host), quiet).await?;
    let first = !std::mem::replace(&mut *door.kept.lock().unwrap(), true);
    if first {
        let host = host.to_string();
        tauri::async_runtime::spawn(async move {
            // Asking after it counts as using it, so it isn't closed for being idle.
            loop {
                tokio::time::sleep(STILL_HERE).await;
                if !is_open(&host).await {
                    break;
                }
            }
            *door.kept.lock().unwrap() = false;
        });
    }
    Ok(())
}

/// Let programs on `host` reach a port of this computer, and say at which port they find it there. That one is picked
/// on the other side, anew for every connection: a connection that broke off may keep the old one taken long after.
/// Asked again on the same connection, the answer is the same.
pub async fn open_way_back(host: &str, port: u16) -> Result<u16, String> {
    let out = control(host, "forward")
        .args(["-R", &way_back(port)])
        .arg(host)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|e| format!("couldn't start ssh: {e}"))?;
    let said = String::from_utf8_lossy(&out.stdout);
    let picked = said
        .trim()
        .lines()
        .last()
        .and_then(|l| l.trim().parse().ok());
    picked.filter(|_| out.status.success()).ok_or_else(|| {
        let why = String::from_utf8_lossy(&out.stderr);
        format!(
            "its SSH server doesn't let it reach the board ({})",
            why.trim().lines().last().unwrap_or("no port forwarded")
        )
    })
}

/// Take that back: on a shared connection it would otherwise stay after what asked for it.
pub async fn close_way_back(host: &str, port: u16) {
    let _ = control(host, "cancel")
        .args(["-R", &way_back(port)])
        .arg(host)
        .status()
        .await;
}

fn way_back(port: u16) -> String {
    format!("127.0.0.1:0:127.0.0.1:{port}")
}

/// What a login goes to: a computer, or a stand-in for one in the tests.
trait Way: Sync {
    fn is_open(&self) -> impl Future<Output = bool> + Send;
    fn log_in(&self, quiet: bool) -> impl Future<Output = Result<(), String>> + Send;
}
struct Computer<'a>(&'a str);
impl Way for Computer<'_> {
    async fn is_open(&self) -> bool {
        is_open(self.0).await
    }
    async fn log_in(&self, quiet: bool) -> Result<(), String> {
        log_in(self.0, quiet).await
    }
}

/// The way in to one computer.
#[derive(Default)]
struct Door {
    /// Held by whoever is logging in.
    gate: tokio::sync::Mutex<()>,
    said: Mutex<Said>,
    /// Whether something is keeping the connection open.
    kept: Mutex<bool>,
}

/// What came of the logins so far.
#[derive(Default, Clone)]
struct Said {
    /// Logins tried, and how many of those could ask for a password.
    tries: u64,
    asked: u64,
    /// Why the last one failed.
    no: Option<String>,
}

static DOORS: LazyLock<Mutex<HashMap<String, Arc<Door>>>> = LazyLock::new(Default::default);

impl Door {
    async fn enter(&self, way: &impl Way, quiet: bool) -> Result<(), String> {
        if way.is_open().await {
            return Ok(());
        }
        let before = self.said.lock().unwrap().clone();
        let _gate = self.gate.lock().await;
        if way.is_open().await {
            return Ok(());
        }
        // Someone logged in while this one waited, and it didn't work: asking again at once would only put the same
        // question back on the screen. (A quiet login that failed says nothing about one that can ask.)
        let now = self.said.lock().unwrap().clone();
        if (now.asked > before.asked || (quiet && now.tries > before.tries))
            && let Some(no) = now.no
        {
            return Err(no);
        }
        let went = way.log_in(quiet).await;
        let mut said = self.said.lock().unwrap();
        said.tries += 1;
        said.asked += u64::from(!quiet);
        said.no = went.as_ref().err().cloned();
        went
    }
}

/// Where the connection's socket is. The name is ours rather than ssh's `%C`, so a dead one can be found and removed.
fn socket(host: &str) -> PathBuf {
    let sockets = crate::agent::state_dir().join("ssh");
    let _ = std::fs::create_dir_all(&sockets);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&sockets, std::fs::Permissions::from_mode(0o700));
    }
    // FNV-1a: short, because a socket's whole path may be only about a hundred characters.
    let name = host.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    sockets.join(format!("{name:016x}"))
}

/// A word to the shared connection itself (`check`, `forward`, `cancel`).
fn control(host: &str, word: &str) -> Command {
    let mut cmd = Command::new("ssh");
    cmd.arg("-o")
        .arg(format!("ControlPath={}", socket(host).display()))
        .args(["-O", word])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

/// Whether there is a connection to `host` now.
pub async fn is_open(host: &str) -> bool {
    socket(host).exists()
        && control(host, "check")
            .arg(host)
            .status()
            .await
            .is_ok_and(|s| s.success())
}

/// Log in, leaving the connection open behind it.
async fn log_in(host: &str, quiet: bool) -> Result<(), String> {
    // What a connection that died left behind (a crash, a power cut) would keep ssh from sharing the new one: it finds
    // the name taken, and every command logs in by itself. Nobody answers there: `is_open` just asked.
    let _ = std::fs::remove_file(socket(host));
    let mut child = command(host, quiet)
        .arg("-n")
        .arg(host)
        .args(["--", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("couldn't start ssh: {e}"))?;
    let status = tokio::time::timeout(PATIENCE, child.wait())
        .await
        .map_err(|_| format!("logging in took more than {} seconds", PATIENCE.as_secs()))?
        .map_err(|e| e.to_string())?;
    if status.success() {
        return Ok(());
    }
    // Not to the end of the stream: an ssh left in the background may still hold it.
    let mut text = Vec::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = tokio::time::timeout(Duration::from_millis(500), e.read_to_end(&mut text)).await;
    }
    Err(String::from_utf8_lossy(&text)
        .trim()
        .lines()
        .last()
        .unwrap_or("couldn't log in")
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

    /// A computer that isn't there: how many times it was logged in to, and whether it lets anyone in.
    #[derive(Default)]
    struct Fake {
        door: Door,
        open: AtomicBool,
        logins: AtomicU32,
        no: AtomicBool,
    }
    impl Way for Fake {
        async fn is_open(&self) -> bool {
            self.open.load(SeqCst)
        }
        async fn log_in(&self, quiet: bool) -> Result<(), String> {
            self.logins.fetch_add(1, SeqCst);
            tokio::time::sleep(Duration::from_millis(30)).await;
            // Without asking, there's no password to give.
            if quiet || self.no.load(SeqCst) {
                return Err("Permission denied".into());
            }
            self.open.store(true, SeqCst);
            Ok(())
        }
    }
    impl Fake {
        async fn enter(&self, quiet: bool) -> Result<(), String> {
            self.door.enter(self, quiet).await
        }
    }

    #[tokio::test]
    async fn many_at_once_log_in_once() {
        let f = Fake::default();
        let (a, b, c, d, e) = tokio::join!(
            f.enter(false),
            f.enter(false),
            f.enter(true),
            f.enter(false),
            f.enter(true)
        );
        assert!([a, b, c, d, e].iter().all(Result::is_ok));
        assert_eq!(f.logins.load(SeqCst), 1);
        assert!(f.enter(false).await.is_ok());
        assert_eq!(f.logins.load(SeqCst), 1);
    }

    #[tokio::test]
    async fn a_no_is_shared_by_those_who_waited_and_the_next_press_asks_again() {
        let f = Fake::default();
        f.no.store(true, SeqCst);
        let (a, b, c) = tokio::join!(f.enter(false), f.enter(false), f.enter(true));
        assert!([a, b, c].iter().all(Result::is_err));
        assert_eq!(f.logins.load(SeqCst), 1);
        f.no.store(false, SeqCst);
        assert!(f.enter(false).await.is_ok());
        assert_eq!(f.logins.load(SeqCst), 2);
    }

    #[tokio::test]
    async fn a_look_that_could_not_ask_does_not_stop_one_that_can() {
        let f = Fake::default();
        let (look, look_too, press) = tokio::join!(f.enter(true), f.enter(true), f.enter(false));
        assert!(look.is_err());
        assert!(press.is_ok());
        // The second look had the first one's answer, without knocking again.
        assert!(look_too.is_err());
        assert_eq!(f.logins.load(SeqCst), 2);
    }

    #[test]
    fn each_computer_has_a_short_socket_of_its_own() {
        let (a, b) = (socket("me@one"), socket("me@two"));
        assert_ne!(a, b);
        assert_eq!(a, socket("me@one"));
        assert_eq!(a.file_name().unwrap().len(), 16);
    }

    /// Against a real server, like `real_logins` below.
    #[tokio::test]
    #[ignore]
    async fn real_way_back() {
        let host = std::env::var("SHANNON_TEST_SSH").expect("SHANNON_TEST_SSH");
        let board = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = board.local_addr().unwrap().port();
        connect(&host, true).await.unwrap();
        let there = open_way_back(&host, port).await.unwrap();
        assert_eq!(open_way_back(&host, port).await, Ok(there));
        let greeting = std::thread::spawn(move || {
            use std::io::Write;
            board.accept().unwrap().0.write_all(b"hello\n").unwrap();
        });
        let said = crate::agent::run_quiet(
            Some(&host),
            &format!("bash -c 'head -1 < /dev/tcp/127.0.0.1/{there}'"),
        )
        .await
        .unwrap();
        assert_eq!(said, b"hello\n");
        greeting.join().unwrap();
        close_way_back(&host, port).await;
        let shut = format!("bash -c 'exec 3< /dev/tcp/127.0.0.1/{there}'");
        assert!(crate::agent::run_quiet(Some(&host), &shut).await.is_err());
        let _ = control(&host, "exit").arg(&host).status().await;
    }

    /// Against a real server: `SHANNON_TEST_SSH=user@host cargo test real_logins -- --ignored --nocapture`, then count the
    /// logins in the server's log: one for the first eight, one more after the dead socket.
    #[tokio::test]
    #[ignore]
    async fn real_logins() {
        let host = std::env::var("SHANNON_TEST_SSH").expect("SHANNON_TEST_SSH");
        let eight = || async {
            let runs: Vec<_> = (0..8)
                .map(|i| {
                    let h = host.clone();
                    tokio::spawn(async move {
                        crate::agent::run(Some(&h), &format!("echo {i}"), None).await
                    })
                })
                .collect();
            for (i, r) in runs.into_iter().enumerate() {
                assert_eq!(r.await.unwrap().unwrap().trim(), i.to_string());
            }
        };
        eight().await;
        assert!(is_open(&host).await);
        let _ = control(&host, "exit").arg(&host).status().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!is_open(&host).await);
        #[cfg(unix)]
        std::os::unix::fs::symlink("/nowhere/gone", socket(&host)).unwrap();
        eight().await;
        assert!(is_open(&host).await);
        let _ = control(&host, "exit").arg(&host).status().await;
    }
}
