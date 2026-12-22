//! Running Betty: one `betty ask --jsonl` process, on this computer or on another one over SSH, that Shannon talks to
//! in JSON lines (requests, approvals and answers in; events out).
//!
//! On another computer, Betty runs through `ssh`, which carries the JSON lines both ways. Shannon keeps one SSH
//! connection per computer open (a control socket under its state folder), so a password is asked for once, by the
//! desktop's password prompt (`SSH_ASKPASS`), and not again for every agent. A swarm's board is reached from the other
//! computer through a port forwarded back over the same connection, so nothing is opened to the network.

use serde_json::Value;
use std::{path::PathBuf, process::Stdio, sync::Arc};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    sync::{Mutex, mpsc},
};

/// Where Betty runs, and how it starts.
#[derive(Clone, Debug, Default)]
pub struct Launch {
    /// None: this computer. Some: an SSH destination (`user@host`, or a name from `~/.ssh/config`).
    pub host: Option<String>,
    /// The project folder Betty works in (on the computer it runs on).
    pub cwd: String,
    /// A profile name (looked up on the computer Betty runs on) or a profile file's path there.
    pub profile: String,
    /// More arguments for `betty ask`.
    pub args: Vec<String>,
    /// A port on this computer that Betty, on another computer, should reach at the same port number there.
    pub forward_port: Option<u16>,
}

/// What a running Betty process says, line by line, and when it ends.
#[derive(Debug)]
pub enum Output {
    Event(Value),
    /// A line on standard error (Betty's own notes, or ssh's).
    Note(String),
    /// The process ended, with its exit code when it had one.
    Exited(Option<i32>),
}

pub struct Agent {
    input: mpsc::UnboundedSender<String>,
    child: Arc<Mutex<Option<Child>>>,
}

/// Shannon's state folder (`~/.local/state/shannon-v2`, apart from the first Shannon's), where SSH control sockets
/// live.
pub fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".local/state")))
        .unwrap_or_else(std::env::temp_dir)
        .join("shannon-v2")
}

/// The `betty` program on this computer: `$SHANNON_BETTY`, else `betty` on the PATH, else `~/.local/bin/betty`.
pub fn local_betty() -> String {
    if let Ok(p) = std::env::var("SHANNON_BETTY") {
        return p;
    }
    if let Some(found) = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join("betty"))
            .find(|p| p.is_file())
    }) {
        return found.display().to_string();
    }
    dirs::home_dir()
        .map(|h| h.join(".local/bin/betty").display().to_string())
        .unwrap_or_else(|| "betty".into())
}

/// Quote one word for a POSIX shell.
pub fn sh_quote(word: &str) -> String {
    if !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@,+".contains(c))
    {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// The ssh command, sharing one connection per computer (the destination is added by the caller). A `quiet` one never
/// asks for a password: it is for what Shannon looks up by itself (whether a computer is there, its saved
/// conversations), which must not put a password prompt in front of someone who asked for nothing.
pub fn ssh(quiet: bool) -> Command {
    let sockets = state_dir().join("ssh");
    let _ = std::fs::create_dir_all(&sockets);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&sockets, std::fs::Permissions::from_mode(0o700));
    }
    let mut cmd = Command::new("ssh");
    cmd.args([
        "-o",
        "ControlMaster=auto",
        "-o",
        &format!("ControlPath={}/%C", sockets.display()),
        "-o",
        "ControlPersist=600",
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
        .find(|p| std::path::Path::new(p).exists())
        .map(String::from)
    });
    if let Some(a) = askpass {
        cmd.env("SSH_ASKPASS", a)
            .env("SSH_ASKPASS_REQUIRE", "prefer");
    }
    cmd
}

/// Run a short command on `host` (or here), returning what it printed. `input` goes to its standard input.
pub async fn run(host: Option<&str>, script: &str, input: Option<&str>) -> Result<String, String> {
    run_bytes(host, script, input)
        .await
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The same, for output that may not be text.
pub async fn run_bytes(
    host: Option<&str>,
    script: &str,
    input: Option<&str>,
) -> Result<Vec<u8>, String> {
    run_for(
        host,
        script,
        input,
        std::time::Duration::from_secs(90),
        false,
    )
    .await
}

/// The same, without ever asking for a password (see `ssh`).
pub async fn run_quiet(host: Option<&str>, script: &str) -> Result<Vec<u8>, String> {
    run_for(host, script, None, std::time::Duration::from_secs(60), true).await
}

/// The same, allowed to take up to `limit`.
pub async fn run_for(
    host: Option<&str>,
    script: &str,
    input: Option<&str>,
    limit: std::time::Duration,
    quiet: bool,
) -> Result<Vec<u8>, String> {
    let mut cmd = match host {
        Some(h) => {
            let mut c = ssh(quiet);
            c.arg(h).arg("--").arg(script);
            c
        }
        None => {
            let mut c = Command::new("sh");
            c.arg("-c").arg(script);
            c
        }
    };
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "couldn't start {}: {e}",
            if host.is_some() { "ssh" } else { "sh" }
        )
    })?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin
            .write_all(text.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
    }
    let out = tokio::time::timeout(limit, child.wait_with_output())
        .await
        .map_err(|_| format!("it took more than {} seconds", limit.as_secs()))?
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        // What went wrong is usually on standard error, but a script that joins the two has it with its output.
        let text = if out.stderr.trim_ascii().is_empty() {
            out.stdout
        } else {
            out.stderr
        };
        let text = String::from_utf8_lossy(&text);
        Err(text
            .trim()
            .lines()
            .last()
            .unwrap_or("it failed")
            .to_string())
    }
}

/// Put `~/.local/bin` and `~/.cargo/bin` on the PATH of a command run over SSH (a non-interactive SSH shell often
/// lacks them), so `betty` is found where it's usually installed.
const REMOTE_PATH: &str = r#"export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH";"#;

/// How a shell on `host` (or here) starts Betty.
pub fn betty_on(host: Option<&str>) -> String {
    match host {
        Some(_) => format!("{REMOTE_PATH} betty"),
        None => sh_quote(&local_betty()),
    }
}

/// A folder on another computer, for its shell: `~/` stands for the home folder there.
pub fn remote_dir(dir: &str) -> String {
    match dir.strip_prefix("~/") {
        Some(rest) => format!("\"$HOME\"/{}", sh_quote(rest)),
        None if dir == "~" => "\"$HOME\"".into(),
        None => sh_quote(dir),
    }
}

/// A folder on this computer: `~/` stands for the home folder.
pub fn local_dir(dir: &str) -> PathBuf {
    match (dir.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(h)) => h.join(rest),
        (None, Some(h)) if dir == "~" => h,
        _ => PathBuf::from(dir),
    }
}

/// Betty's profiles on `host` (or here), as `betty profiles --json` lists them.
pub async fn profiles(host: Option<&str>, quiet: bool) -> Result<Value, String> {
    let script = format!("{} profiles --json", betty_on(host));
    let text = if quiet {
        run_quiet(host, &script).await
    } else {
        run_bytes(host, &script, None).await
    }?;
    let text = String::from_utf8_lossy(&text);
    serde_json::from_str(text.trim()).map_err(|_| {
        "this Betty doesn't list its profiles as JSON; it needs to be newer (betty profiles --json)".to_string()
    })
}

impl Agent {
    /// Start Betty. Everything it says goes to `out`, ending with `Output::Exited`.
    pub fn start(launch: &Launch, out: mpsc::UnboundedSender<Output>) -> Result<Agent, String> {
        let mut words = vec![
            "ask".to_string(),
            "--jsonl".into(),
            "-p".into(),
            launch.profile.clone(),
        ];
        words.extend(launch.args.iter().cloned());
        let mut cmd = match &launch.host {
            None => {
                let cwd = local_dir(&launch.cwd);
                if !cwd.is_dir() {
                    return Err(format!("{} isn't a folder on this computer", cwd.display()));
                }
                let mut c = Command::new(local_betty());
                c.args(&words).current_dir(cwd);
                c
            }
            Some(host) => {
                let mut c = ssh(false);
                if let Some(p) = launch.forward_port {
                    c.args([
                        "-R",
                        &format!("127.0.0.1:{p}:127.0.0.1:{p}"),
                        "-o",
                        "ExitOnForwardFailure=no",
                    ]);
                }
                let dir = remote_dir(&launch.cwd);
                let line = format!(
                    "{REMOTE_PATH} cd {} && exec betty {}",
                    dir,
                    words
                        .iter()
                        .map(|w| sh_quote(w))
                        .collect::<Vec<_>>()
                        .join(" ")
                );
                c.arg(host).arg("--").arg(line);
                c
            }
        };
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("couldn't start Betty: {e}"))?;
        let stdout = child.stdout.take().ok_or("no output")?;
        let stderr = child.stderr.take().ok_or("no error output")?;
        let mut stdin = child.stdin.take().ok_or("no input")?;
        let (input, mut lines) = mpsc::unbounded_channel::<String>();
        tauri::async_runtime::spawn(async move {
            while let Some(line) = lines.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err()
                    || stdin.write_all(b"\n").await.is_err()
                {
                    break;
                }
                let _ = stdin.flush().await;
            }
            // Dropping stdin tells Betty to finish its turn and end.
        });
        let child = Arc::new(Mutex::new(Some(child)));
        let err_out = out.clone();
        tauri::async_runtime::spawn(async move {
            let mut r = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = r.next_line().await {
                let _ = err_out.send(Output::Note(line));
            }
        });
        let watched = child.clone();
        tauri::async_runtime::spawn(async move {
            let mut r = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = r.next_line().await {
                match serde_json::from_str::<Value>(&line) {
                    Ok(v) if v.is_object() => {
                        let _ = out.send(Output::Event(v));
                    }
                    _ => {
                        let _ = out.send(Output::Note(line));
                    }
                }
            }
            let code = match watched.lock().await.as_mut() {
                Some(c) => c.wait().await.ok().and_then(|s| s.code()),
                None => None,
            };
            let _ = out.send(Output::Exited(code));
        });
        Ok(Agent { input, child })
    }

    /// Send one message (a request, an approval, an answer...) as a JSON line.
    pub fn send(&self, message: &Value) -> Result<(), String> {
        self.input
            .send(message.to_string())
            .map_err(|_| "Betty has ended".to_string())
    }

    /// End the session: Betty is asked to stop the running turn, its input is closed so it finishes, and it is killed
    /// if it hasn't ended a few seconds later.
    pub async fn stop(&self) {
        let _ = self.send(&serde_json::json!({"type": "cancel"}));
        let child = self.child.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            if let Some(mut c) = child.lock().await.take() {
                let _ = c.start_kill();
                let _ = c.wait().await;
            }
        });
    }
}
