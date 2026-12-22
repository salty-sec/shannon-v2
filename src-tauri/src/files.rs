//! Files handed from one agent's folder to another's by way of the board, without passing through a model. A model
//! that writes a file out again to hand it over spends as long on it as it did the first time, and one that reads a
//! file into its context to copy it may not have room for it at all.
//!
//! Only plain files inside the folder an agent works in are touched: a path that leads out of it, through `..` or a
//! link, is refused, and so is anything hidden (`.git`, `.betty`), which can change what programs do.

use crate::agent::{self, sh_quote};
use std::time::Duration;

/// Where an agent works: its computer (None for this one) and the folder there.
#[derive(Clone, Debug, PartialEq)]
pub struct Folder {
    pub host: Option<String>,
    pub dir: String,
}

/// Ends a script that found the path leads somewhere it may not.
const REFUSED: &str = "{ echo \"that path leads out of your folder\" >&2; exit 3; }";

impl Folder {
    /// `path` as the model wrote it, as the parts of a path inside the folder.
    fn inside(&self, path: &str) -> Result<Vec<String>, String> {
        let path = path.trim();
        let dir = self.dir.trim_end_matches('/');
        let rest = match path.strip_prefix(dir) {
            Some(rest) if path.starts_with('/') && rest.starts_with('/') => rest,
            _ => path,
        };
        if rest.starts_with('~') || (rest.starts_with('/') && rest.len() == path.len()) {
            return Err(format!(
                "Give a path inside your folder, such as \"src/game.js\", not {path:?}."
            ));
        }
        let parts: Vec<String> = rest
            .split('/')
            .filter(|p| !p.is_empty() && *p != ".")
            .map(str::to_string)
            .collect();
        if parts.is_empty() {
            return Err("Give the path of a file in your folder.".into());
        }
        if parts.iter().any(|p| p.starts_with('.')) {
            return Err(format!(
                "{path:?} isn't handed over: only plain files inside your folder are, not hidden ones."
            ));
        }
        Ok(parts)
    }

    async fn sh(&self, script: &str, input: Option<&[u8]>) -> Result<Vec<u8>, String> {
        // Long enough for the biggest file over a slow connection.
        let limit = Duration::from_secs(240);
        agent::run_for(self.host.as_deref(), script, input, limit, true).await
    }

    /// What a file holds, whatever kind it is, and its path inside the folder.
    pub async fn read(&self, path: &str, max: usize) -> Result<(Vec<u8>, String), String> {
        let path = self.inside(path)?.join("/");
        // Links are followed first, so one that leads out of the folder is refused.
        let script = format!(
            "cd {dir} && r=$(pwd -P) || exit 1; [ -f {p} ] || {{ echo \"there is no such file\" >&2; exit 4; }}; \
             f=$(realpath -- {p}) || exit 1; case \"$f\" in \"$r\"/*) head -c {n} -- \"$f\";; *) {REFUSED};; esac",
            dir = agent::remote_dir(&self.dir),
            p = sh_quote(&path),
            n = max + 1,
        );
        let bytes = self
            .sh(&script, None)
            .await
            .map_err(|e| format!("Couldn't read {path} in your folder: {e}."))?;
        if bytes.len() > max {
            return Err(format!(
                "{path} is too big for the board (at most {}).",
                size(max)
            ));
        }
        Ok((bytes, path))
    }

    /// Write a file into the folder, making the folders it needs. Returns its path inside the folder, and whether it
    /// replaced a file.
    pub async fn write(&self, path: &str, content: &[u8]) -> Result<(String, bool), String> {
        let mut parts = self.inside(path)?;
        let path = parts.join("/");
        let name = sh_quote(&parts.pop().unwrap_or_default());
        // One folder at a time, none of them a link, so the file can only land inside.
        let steps: String = parts
            .iter()
            .map(|p| {
                let p = sh_quote(p);
                format!("[ ! -L {p} ] || {REFUSED}; mkdir -p -- {p}; cd -- {p}; ")
            })
            .collect();
        let script = format!(
            "set -e; cd {dir}; {steps}[ ! -L {name} ] || {REFUSED}; \
             if [ -d {name} ]; then echo \"that is a folder\" >&2; exit 5; fi; \
             if [ -e {name} ]; then echo old; else echo new; fi; cat > {name}",
            dir = agent::remote_dir(&self.dir),
        );
        let said = self
            .sh(&script, Some(content))
            .await
            .map_err(|e| format!("Couldn't save {path} in your folder: {e}."))?;
        Ok((path, said.trim_ascii() == b"old"))
    }
}

/// A file's size, as a person or a model reads it: "880 bytes", "861 KB", "12.4 MB".
pub fn size(bytes: usize) -> String {
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{} KB", (bytes + 500) / 1_000),
        _ => {
            let mb = format!("{:.1}", bytes as f64 / 1_000_000.0);
            format!("{} MB", mb.trim_end_matches(".0"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> (std::path::PathBuf, Folder) {
        let base = std::env::temp_dir().join(format!("shannon-files-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(base.join("work it's")).unwrap();
        let dir = base.join("work it's").display().to_string();
        (base, Folder { host: None, dir })
    }

    #[tokio::test]
    async fn a_file_goes_in_and_comes_out_whole() {
        let (base, f) = folder();
        let text = "const a = `it's $HOME`\n".repeat(3_000);
        let text = text.as_bytes();
        let (path, replaced) = f.write("./game/js/a b.js", text).await.unwrap();
        assert_eq!((path.as_str(), replaced), ("game/js/a b.js", false));
        assert!(f.write("game/js/a b.js", text).await.unwrap().1);
        // A path written out in full is the same file.
        let full = format!("{}/game/js/a b.js", f.dir);
        assert_eq!(
            f.read(&full, 400_000).await.unwrap(),
            (text.to_vec(), "game/js/a b.js".to_string())
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[tokio::test]
    async fn a_file_that_is_not_text_keeps_every_byte() {
        let (base, f) = folder();
        // Every value a byte can have, line ends and zeros among them, and more than a pipe holds at once.
        let sound: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 + i / 256) as u8).collect();
        f.write("high/song.wav", &sound).await.unwrap();
        let (back, _) = f.read("high/song.wav", 4_000_000).await.unwrap();
        assert!(back == sound, "{} bytes came back", back.len());
        std::fs::remove_dir_all(base).unwrap();
    }

    /// Over a real login: SHANNON_TEST_SSH=user@computer cargo test over_ssh -- --ignored
    #[tokio::test]
    #[ignore = "logs in to another computer"]
    async fn over_ssh_every_byte_arrives() {
        let host = std::env::var("SHANNON_TEST_SSH").unwrap();
        let made = agent::run(Some(&host), "mktemp -d /tmp/shannon-files.XXXXXX", None);
        let dir = made.await.unwrap().trim().to_string();
        let f = Folder {
            host: Some(host.clone()),
            dir: dir.clone(),
        };
        let sound: Vec<u8> = (0..5_000_000u32).map(|i| (i * 7 + i / 256) as u8).collect();
        f.write("high/a song.wav", &sound).await.unwrap();
        let (back, _) = f.read("high/a song.wav", 6_000_000).await.unwrap();
        let tidy = format!("rm '{dir}/high/a song.wav' && rmdir '{dir}/high' '{dir}'");
        agent::run(Some(&host), &tidy, None).await.unwrap();
        assert!(back == sound, "{} bytes came back", back.len());
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(size(12), "12 bytes");
        assert_eq!(size(882_044), "882 KB");
        assert_eq!(size(32_000_000), "32 MB");
        assert_eq!(size(12_360_000), "12.4 MB");
    }

    #[tokio::test]
    async fn nothing_outside_the_folder_is_touched() {
        let (base, f) = folder();
        let dir = std::path::Path::new(&f.dir);
        std::fs::write(base.join("secret.txt"), "no").unwrap();
        std::fs::create_dir(base.join("other")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(base.join("secret.txt"), dir.join("link.txt")).unwrap();
            std::os::unix::fs::symlink(base.join("other"), dir.join("out")).unwrap();
        }
        for path in [
            "../secret.txt",
            "a/../../secret.txt",
            "/etc/hostname",
            "~/.bashrc",
            ".git/hooks/pre-commit",
            "",
            "link.txt",
            "out/new.txt",
        ] {
            assert!(f.write(path, b"x").await.is_err(), "wrote {path:?}");
            assert!(f.read(path, 1_000).await.is_err(), "read {path:?}");
        }
        assert_eq!(
            std::fs::read_to_string(base.join("secret.txt")).unwrap(),
            "no"
        );
        assert_eq!(std::fs::read_dir(base.join("other")).unwrap().count(), 0);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[tokio::test]
    async fn what_cannot_be_read_is_explained() {
        let (base, f) = folder();
        let dir = std::path::Path::new(&f.dir);
        std::fs::write(dir.join("big.txt"), "x".repeat(50)).unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        let why = |r: Result<(Vec<u8>, String), String>| r.unwrap_err();
        assert!(why(f.read("big.txt", 20).await).contains("too big"));
        assert!(why(f.read("missing.txt", 20).await).contains("no such file"));
        assert!(
            f.write("sub", b"x")
                .await
                .unwrap_err()
                .contains("is a folder")
        );
        std::fs::remove_dir_all(base).unwrap();
    }
}
