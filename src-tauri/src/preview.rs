//! The live preview's little web server. The side panel shows a page the model is working on in a frame, and the frame
//! needs an address: this serves the files of a conversation's folder (on this computer, or on another through its SSH
//! connection) and of a swarm's board.
//!
//! It listens on 127.0.0.1 only, and every place it serves sits behind a long random name in the address, so nothing
//! else on the computer can guess its way in. It only reads, and only inside the folder it was given.

use crate::agent::{self, sh_quote};
use axum::{
    Router,
    body::Bytes,
    extract::{Path, RawQuery, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::sync::Mutex;

/// The biggest file served.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// Reads a file of the swarm's board.
pub type BoardFiles = Arc<dyn Fn(&str) -> Option<Bytes> + Send + Sync>;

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
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let place = places.lock().await.get(&place).cloned();
    let Some(place) = place else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if path.split('/').any(|p| p == "..") {
        return StatusCode::FORBIDDEN.into_response();
    }
    if query.as_deref() == Some("show")
        && let Some(page) = player(kind(&path))
    {
        return ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], page).into_response();
    }
    let bytes = match place {
        Place::Here(root) => here(root, path.clone()).await.map(Bytes::from),
        Place::There(host, root) => there(&host, &root, &path).await.map(Bytes::from),
        Place::Board(read) => read(&path),
    };
    let Some(bytes) = bytes else {
        return (StatusCode::NOT_FOUND, format!("There is no {path} here.")).into_response();
    };
    let about = [
        (header::CONTENT_TYPE, HeaderValue::from_static(kind(&path))),
        // The model is changing these files as they're looked at.
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
    ];
    // Players ask for a file in parts, to start before they have it all and to jump about in it.
    let wanted = headers.get(header::RANGE).and_then(|r| r.to_str().ok());
    match wanted.and_then(|r| part(r, bytes.len())) {
        Some((from, to)) => (
            StatusCode::PARTIAL_CONTENT,
            about,
            [(
                header::CONTENT_RANGE,
                format!("bytes {from}-{to}/{}", bytes.len()),
            )],
            bytes.slice(from..=to),
        )
            .into_response(),
        None => (about, bytes).into_response(),
    }
}

/// The part of a file of `len` bytes that a Range header asks for, first and last byte. None for anything but one plain
/// part inside the file, which is then sent whole.
fn part(range: &str, len: usize) -> Option<(usize, usize)> {
    let (from, to) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    let last = len.checked_sub(1)?;
    let (from, to) = match (from, to) {
        ("", n) => (len.saturating_sub(n.parse().ok()?), last),
        (n, "") => (n.parse().ok()?, last),
        (a, b) => (a.parse().ok()?, b.parse::<usize>().ok()?.min(last)),
    };
    (from <= to).then_some((from, to))
}

/// A page that shows a picture or plays a sound or a film, for a frame with nothing else in it. Its source is the
/// page's own address without the `?show`.
fn player(kind: &str) -> Option<String> {
    let it = match kind.split('/').next()? {
        "image" => r#"<img src="?" alt="">"#,
        "audio" => r#"<audio src="?" controls></audio>"#,
        "video" => r#"<video src="?" controls></video>"#,
        _ => return None,
    };
    Some(format!(
        "<!doctype html><meta charset=utf-8><meta name=color-scheme content=\"light dark\"><style>html,body{{height:100%;\
         margin:0}}body{{display:grid;place-items:center;box-sizing:border-box;padding:20px}}img,video{{max-width:100%;\
         max-height:calc(100vh - 40px)}}audio{{width:min(520px,100%)}}</style>{it}"
    ))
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
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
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

    #[tokio::test]
    async fn a_sound_on_the_board_can_be_played() {
        let song = Bytes::from((0..=255u8).cycle().take(5_000).collect::<Vec<u8>>());
        let held = song.clone();
        let read: BoardFiles =
            Arc::new(move |name: &str| (name == "high/a song.wav").then(|| held.clone()));
        let places: Places = Arc::default();
        places.lock().await.insert("p".into(), Place::Board(read));
        let get = async |path: &str, query: Option<&str>, range: Option<&'static str>| {
            let mut headers = HeaderMap::new();
            if let Some(r) = range {
                headers.insert(header::RANGE, HeaderValue::from_static(r));
            }
            let answer = file(
                State(places.clone()),
                Path(("p".into(), path.into())),
                RawQuery(query.map(str::to_string)),
                headers,
            )
            .await;
            let status = answer.status().as_u16();
            let kind = answer.headers()[header::CONTENT_TYPE].to_str().unwrap();
            let kind = kind.to_string();
            let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
            (status, kind, body.unwrap())
        };
        let whole = get("high/a song.wav", None, None).await;
        assert_eq!(whole, (200, "audio/wav".to_string(), song.clone()));
        let (status, _, some) = get("high/a song.wav", None, Some("bytes=100-299")).await;
        assert_eq!((status, some), (206, song.slice(100..300)));
        let (status, kind, page) = get("high/a song.wav", Some("show"), None).await;
        assert_eq!((status, kind.as_str()), (200, "text/html; charset=utf-8"));
        assert!(String::from_utf8_lossy(&page).contains("<audio src=\"?\""));
        assert_eq!(get("none.wav", None, None).await.0, 404);
    }

    #[test]
    fn parts_of_a_file() {
        assert_eq!(part("bytes=0-", 10), Some((0, 9)));
        assert_eq!(part("bytes=2-4", 10), Some((2, 4)));
        assert_eq!(part("bytes=5-900", 10), Some((5, 9)));
        assert_eq!(part("bytes=-3", 10), Some((7, 9)));
        for odd in ["bytes=10-", "bytes=4-2", "bytes=0-1,3-4", "lines=1-2", ""] {
            assert_eq!(part(odd, 10), None, "{odd}");
        }
        assert_eq!(part("bytes=0-", 0), None);
    }

    #[test]
    fn types_by_name() {
        assert_eq!(kind("a/index.html"), "text/html; charset=utf-8");
        assert_eq!(kind("x.PNG"), "image/png");
        assert_eq!(kind("README"), "text/plain; charset=utf-8");
    }
}
