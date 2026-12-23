//! The live preview's little web server. The side panel shows a page the model is working on in a frame, and the frame
//! needs an address: this serves the files of a conversation's folder (on this computer, or on another through its SSH
//! connection) and of a swarm's board.
//!
//! It listens on 127.0.0.1 only, and every place it serves sits behind a long random name in the address, so nothing
//! else on the computer can guess its way in. It only reads, and only inside the folder it was given.

use crate::agent::{self, sh_quote};
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::sync::Mutex;

/// The biggest file served.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// Reads a file of the swarm's board.
pub type BoardFiles = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

#[derive(Clone)]
pub enum Place {
    /// A folder on this computer.
    Here(PathBuf),
    /// A folder on another computer (its SSH destination, the folder there).
    There(String, String),
    /// The swarm's board.
    Board(BoardFiles),
}

type Places = Arc<Mutex<HashMap<String, Place>>>;

#[derive(Default)]
pub struct Preview {
    port: Mutex<Option<u16>>,
    places: Places,
    /// What was already given an address (a session's id), so opening a preview again keeps it.
    names: Mutex<HashMap<String, String>>,
}

impl Preview {
    /// The address to load `place`'s files under. `key` names the place (a session's id).
    pub async fn address(&self, key: &str, place: Place) -> Result<String, String> {
        let port = {
            let mut port = self.port.lock().await;
            match *port {
                Some(p) => p,
                None => {
                    let p = serve(self.places.clone()).await?;
                    *port = Some(p);
                    p
                }
            }
        };
        let name = self
            .names
            .lock()
            .await
            .entry(key.to_string())
            .or_insert_with(|| uuid::Uuid::new_v4().simple().to_string())
            .clone();
        self.places.lock().await.insert(name.clone(), place);
        Ok(format!("http://127.0.0.1:{port}/{name}/"))
    }

    pub async fn forget(&self, key: &str) {
        if let Some(name) = self.names.lock().await.remove(key) {
            self.places.lock().await.remove(&name);
        }
    }
}

async fn serve(places: Places) -> Result<u16, String> {
    let app = Router::new()
        .route("/{place}/{*path}", get(file))
        .with_state(places);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    tauri::async_runtime::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(port)
}

async fn file(
    State(places): State<Places>,
    Path((place, path)): Path<(String, String)>,
) -> Response {
    let place = places.lock().await.get(&place).cloned();
    let Some(place) = place else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if path.split('/').any(|p| p == "..") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let bytes = match place {
        Place::Here(root) => here(root, path.clone()).await,
        Place::There(host, root) => there(&host, &root, &path).await,
        Place::Board(read) => read(&path).map(String::into_bytes),
    };
    match bytes {
        Some(b) => (
            [
                (header::CONTENT_TYPE, HeaderValue::from_static(kind(&path))),
                // The model is changing these files as they're looked at.
                (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            ],
            b,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, format!("There is no {path} here.")).into_response(),
    }
}

async fn here(root: PathBuf, path: String) -> Option<Vec<u8>> {
    tokio::task::spawn_blocking(move || {
        let root = root.canonicalize().ok()?;
        // Links are followed first, so one that leads out of the folder is refused.
        let file = root.join(path).canonicalize().ok()?;
        let meta = file.metadata().ok()?;
        (file.starts_with(&root) && meta.is_file() && meta.len() <= MAX_FILE)
            .then(|| std::fs::read(file).ok())
            .flatten()
    })
    .await
    .ok()
    .flatten()
}

async fn there(host: &str, root: &str, path: &str) -> Option<Vec<u8>> {
    let script = format!(
        "cd {} && r=$(pwd -P) && f=$(realpath -- {}) && case \"$f\" in \"$r\"/*) [ -f \"$f\" ] && head -c {MAX_FILE} -- \"$f\";; *) exit 3;; esac",
        agent::remote_dir(root),
        sh_quote(path)
    );
    agent::run_quiet(Some(host), &script).await.ok()
}

fn kind(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        _ => "text/plain; charset=utf-8",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn serves_only_inside_the_folder() {
        let base = std::env::temp_dir().join(format!("shannon-preview-{}", uuid::Uuid::new_v4()));
        let root = base.join("project");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/page.html"), "<p>hi</p>").unwrap();
        std::fs::write(base.join("secret.txt"), "no").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(base.join("secret.txt"), root.join("link.txt")).unwrap();
        assert_eq!(
            here(root.clone(), "sub/page.html".into()).await.as_deref(),
            Some(&b"<p>hi</p>"[..])
        );
        assert!(here(root.clone(), "../secret.txt".into()).await.is_none());
        assert!(here(root.clone(), "link.txt".into()).await.is_none());
        assert!(here(root.clone(), "sub".into()).await.is_none());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn types_by_name() {
        assert_eq!(kind("a/index.html"), "text/html; charset=utf-8");
        assert_eq!(kind("x.PNG"), "image/png");
        assert_eq!(kind("README"), "text/plain; charset=utf-8");
    }
}
