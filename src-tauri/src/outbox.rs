//! Files the agents hand to the person. Each agent gets one extra tool, `send_file` (an MCP server on 127.0.0.1, one
//! secret address per agent, as the message board has), which copies a finished file out of its work folder into
//! Shannon's outbox. The phone app lists the outbox and downloads from it (link.rs).
//!
//! Unlike the board's files, which are text the models pass to each other word by word, a file sent this way is
//! copied as it is on disk, so pictures, archives and builds work too, and the model doesn't spend a token on its
//! contents. An agent on another computer has its file fetched over SSH.

use crate::{
    agent::{self, sh_quote},
    board::now,
    mcp::{self, Asked},
    ssh,
};
use axum::{
    Json, Router,
    extract::{Path as UrlPath, State},
    http::StatusCode,
    response::IntoResponse,
    routing::post,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
};
use tokio::io::AsyncReadExt;

/// The biggest file an agent can hand over.
const MAX_FILE: u64 = 512 * 1024 * 1024;
/// How many files the outbox keeps; the oldest go first.
const KEPT: usize = 200;

/// A file in the outbox, as the app and the phone see it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sent {
    pub id: String,
    pub name: String,
    /// Where it was, relative to the work folder.
    pub path: String,
    /// Who sent it: a conversation's title, or an agent's name in a swarm.
    pub from: String,
    /// The session it came from.
    pub session: String,
    #[serde(default)]
    pub note: String,
    pub size: u64,
    pub ts: f64,
}

/// An agent that may send files: where its work folder is.
#[derive(Clone, Debug)]
pub struct Sender {
    pub from: String,
    pub session: String,
    pub host: Option<String>,
    pub cwd: String,
}

type Told = Arc<dyn Fn(&Sent) + Send + Sync>;

pub struct Outbox {
    dir: PathBuf,
    port: tokio::sync::OnceCell<u16>,
    senders: Mutex<HashMap<String, Sender>>,
    files: Mutex<Vec<Sent>>,
    told: Told,
}

impl Outbox {
    /// The outbox kept in `dir`, with the files that were in it. `told` hears of each new one.
    pub fn open(dir: PathBuf, told: Told) -> Arc<Outbox> {
        let mut files: Vec<Sent> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| std::fs::read_to_string(e.path().join("about.json")).ok())
            .filter_map(|t| serde_json::from_str(&t).ok())
            .collect();
        files.sort_by(|a, b| a.ts.total_cmp(&b.ts));
        Arc::new(Outbox {
            dir,
            port: tokio::sync::OnceCell::new(),
            senders: Mutex::new(HashMap::new()),
            files: Mutex::new(files),
            told,
        })
    }

    /// Start the tool's server, once; returns its port on 127.0.0.1.
    pub async fn serve(self: &Arc<Self>) -> Result<u16, String> {
        self.port
            .get_or_try_init(|| async {
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                    .await
                    .map_err(|e| e.to_string())?;
                let port = listener.local_addr().map_err(|e| e.to_string())?.port();
                let app = Router::new()
                    .route("/mcp/{key}", post(endpoint))
                    .with_state(self.clone());
                tauri::async_runtime::spawn(async move {
                    let _ = axum::serve(listener, app).await;
                });
                Ok(port)
            })
            .await
            .copied()
    }

    /// Let an agent send files; returns the secret its address carries.
    pub fn allow(&self, sender: Sender) -> String {
        let key = uuid::Uuid::new_v4().simple().to_string();
        self.senders.lock().unwrap().insert(key.clone(), sender);
        key
    }

    /// A session works in another folder than the one it was started for: a worktree of its own.
    pub fn moved(&self, session: &str, cwd: &str) {
        for s in self.senders.lock().unwrap().values_mut() {
            if s.session == session {
                s.cwd = cwd.into();
            }
        }
    }

    /// A session has ended: its agent can't send files any more.
    pub fn close(&self, session: &str) {
        self.senders
            .lock()
            .unwrap()
            .retain(|_, s| s.session != session);
    }

    /// The outbox's files, oldest first.
    pub fn list(&self) -> Vec<Sent> {
        self.files.lock().unwrap().clone()
    }

    /// A file in the outbox and where its copy is.
    pub fn get(&self, id: &str) -> Option<(Sent, PathBuf)> {
        let g = self.files.lock().unwrap();
        let f = g.iter().find(|f| f.id == id)?;
        Some((f.clone(), self.dir.join(&f.id).join("file")))
    }

    /// Forget a file and delete Shannon's copy of it. The agent's own file stays where it is.
    pub fn remove(&self, id: &str) -> bool {
        let mut g = self.files.lock().unwrap();
        let Some(i) = g.iter().position(|f| f.id == id) else {
            return false;
        };
        let f = g.remove(i);
        let _ = std::fs::remove_dir_all(self.dir.join(&f.id));
        true
    }

    /// Copy `path` out of an agent's work folder into the outbox.
    pub async fn take(&self, from: &Sender, path: &str, note: &str) -> Result<Sent, String> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let dir = self.dir.join(&id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700));
        }
        let to = dir.join("file");
        let copied = match &from.host {
            None => copy_local(&from.cwd, path, &to).await,
            Some(h) => copy_remote(h, &from.cwd, path, &to).await,
        };
        let size = match copied {
            Ok(n) => n,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(e);
            }
        };
        let sent = Sent {
            name: Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".into()),
            path: path.to_string(),
            from: from.from.clone(),
            session: from.session.clone(),
            note: note.chars().take(2000).collect(),
            size,
            ts: now(),
            id,
        };
        let about = serde_json::to_string_pretty(&sent).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("about.json"), about).map_err(|e| e.to_string())?;
        let old: Vec<String> = {
            let mut g = self.files.lock().unwrap();
            g.push(sent.clone());
            let extra = g.len().saturating_sub(KEPT);
            g.iter().take(extra).map(|f| f.id.clone()).collect()
        };
        for id in old {
            self.remove(&id);
        }
        (self.told)(&sent);
        Ok(sent)
    }

    async fn call(&self, from: &Sender, name: &str, args: &Value) -> (String, bool) {
        if name != "send_file" {
            return (format!("No tool called {name}."), true);
        }
        let s = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").trim();
        if s("path").is_empty() {
            return ("Give the file's path.".into(), true);
        }
        match self.take(from, s("path"), s("note")).await {
            Ok(f) => (
                format!("Sent {} ({} bytes) to the person.", f.name, f.size),
                false,
            ),
            Err(e) => (format!("Couldn't send {}: {e}", s("path")), true),
        }
    }
}

/// The settings that give an agent the tool (added to its Betty with `--settings`).
pub fn settings(port: u16, key: &str) -> String {
    format!("[mcp.servers.person]\nurl = \"http://127.0.0.1:{port}/mcp/{key}\"\n")
}

fn tools() -> Value {
    // Marked read-only: it changes nothing in the project, and the copy stays on the person's own computers, so it
    // doesn't stop to ask.
    json!([
        {"name": "send_file", "description": "Send the person a file from your work folder: they can open it on their phone. Use it when a file they asked for is finished (a report, a picture, an archive, a build), not for every file you change.",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string", "description": "The file, relative to your work folder."}, "note": {"type": "string", "description": "A sentence saying what it is."}}, "required": ["path"]},
         "annotations": {"readOnlyHint": true}},
    ])
}

async fn endpoint(
    State(outbox): State<Arc<Outbox>>,
    UrlPath(key): UrlPath<String>,
    Json(msg): Json<Value>,
) -> impl IntoResponse {
    let sender = outbox.senders.lock().unwrap().get(&key).cloned();
    let Some(sender) = sender else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown address"})),
        )
            .into_response();
    };
    match mcp::read(&msg, "person", tools) {
        Asked::Nothing => StatusCode::ACCEPTED.into_response(),
        Asked::Reply(v) => Json(v).into_response(),
        Asked::Call { id, name, args } => {
            let (text, is_error) = outbox.call(&sender, &name, &args).await;
            Json(mcp::result(id, &text, is_error)).into_response()
        }
    }
}

const OUTSIDE: &str = "it is outside your work folder";
const NOT_A_FILE: &str = "there is no such file";

fn too_big(n: u64) -> String {
    format!(
        "it is too big ({} MB; at most {} MB)",
        n / (1024 * 1024),
        MAX_FILE / (1024 * 1024)
    )
}

async fn copy_local(cwd: &str, path: &str, to: &Path) -> Result<u64, String> {
    let root = std::fs::canonicalize(agent::local_dir(cwd)).map_err(|e| e.to_string())?;
    // canonicalize follows links, so a link out of the folder is seen for what it is.
    let real = std::fs::canonicalize(root.join(path)).map_err(|_| NOT_A_FILE.to_string())?;
    if !real.starts_with(&root) {
        return Err(OUTSIDE.into());
    }
    let meta = std::fs::metadata(&real).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("it is not a file; put a folder in an archive first".into());
    }
    if meta.len() > MAX_FILE {
        return Err(too_big(meta.len()));
    }
    tokio::fs::copy(&real, to).await.map_err(|e| e.to_string())
}

async fn copy_remote(host: &str, cwd: &str, path: &str, to: &Path) -> Result<u64, String> {
    let dir = agent::remote_dir(cwd);
    // Prints the real path when the file is inside the folder, so what is checked is what is then read.
    let check = format!(
        "cd {dir} && root=$(pwd -P) && p=$(realpath -- {f}) && [ -f \"$p\" ] || {{ echo '{NOT_A_FILE}' >&2; exit 1; }}; \
         case \"$p\" in \"$root\"/*) ;; *) echo '{OUTSIDE}' >&2; exit 1;; esac; wc -c < \"$p\"; printf '%s' \"$p\"",
        f = sh_quote(path)
    );
    let out = agent::run(Some(host), &check, None).await?;
    let (size, real) = out
        .split_once('\n')
        .ok_or("the other computer didn't answer")?;
    let size: u64 = size.trim().parse().map_err(|_| "its size is unknown")?;
    if size > MAX_FILE {
        return Err(too_big(size));
    }
    // Over the connection that the look just now made sure of.
    let mut child = ssh::command(host, false)
        .arg(host)
        .arg("--")
        .arg(format!("cat -- {}", sh_quote(real)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut from = child.stdout.take().ok_or("no output")?.take(MAX_FILE);
    let mut file = tokio::fs::File::create(to)
        .await
        .map_err(|e| e.to_string())?;
    let n = tokio::io::copy(&mut from, &mut file)
        .await
        .map_err(|e| e.to_string())?;
    let ok = child.wait().await.map_err(|e| e.to_string())?.success();
    if !ok || n < size {
        return Err("the copy from the other computer was cut short".into());
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shannon-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[tokio::test]
    async fn sends_a_file_and_remembers_it() {
        let (store, work) = (scratch("outbox"), scratch("work"));
        std::fs::write(work.join("photo.png"), [0u8, 159, 146, 150]).unwrap();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let h = heard.clone();
        let o = Outbox::open(
            store.clone(),
            Arc::new(move |f| h.lock().unwrap().push(f.name.clone())),
        );
        let me = Sender {
            from: "work".into(),
            session: "s1".into(),
            host: None,
            cwd: work.display().to_string(),
        };
        let f = o.take(&me, "photo.png", "the picture").await.unwrap();
        assert_eq!((f.size, f.name.as_str()), (4, "photo.png"));
        assert_eq!(*heard.lock().unwrap(), ["photo.png"]);
        let again = Outbox::open(store.clone(), Arc::new(|_| ()));
        let kept: Vec<String> = again.list().into_iter().map(|f| f.id).collect();
        assert_eq!(kept, std::slice::from_ref(&f.id));
        let (_, copy) = again.get(&f.id).unwrap();
        assert_eq!(std::fs::read(copy).unwrap(), [0u8, 159, 146, 150]);
        assert!(again.remove(&f.id));
        assert!(Outbox::open(store, Arc::new(|_| ())).list().is_empty());
        assert!(work.join("photo.png").exists());
    }

    #[tokio::test]
    async fn keeps_to_the_work_folder() {
        let (store, work) = (scratch("outbox"), scratch("work"));
        let secret = scratch("elsewhere").join("key");
        std::fs::write(&secret, "secret").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&secret, work.join("link")).unwrap();
        let o = Outbox::open(store, Arc::new(|_| panic!("nothing should be sent")));
        let me = Sender {
            from: "work".into(),
            session: "s1".into(),
            host: None,
            cwd: work.display().to_string(),
        };
        for path in [secret.display().to_string(), "link".into()] {
            assert_eq!(o.take(&me, &path, "").await.unwrap_err(), OUTSIDE);
        }
        assert_eq!(o.take(&me, "none", "").await.unwrap_err(), NOT_A_FILE);
        assert!(o.take(&me, ".", "").await.is_err());
    }
}
