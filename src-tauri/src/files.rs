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

    async fn sh(&self, script: &str, input: Option<&str>) -> Result<Vec<u8>, String> {
        let limit = Duration::from_secs(60);
        agent::run_for(self.host.as_deref(), script, input, limit, true).await
    }

    /// A file's text, and its path inside the folder.
    pub async fn read(&self, path: &str, max: usize) -> Result<(String, String), String> {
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
                "{path} is too big for the board (at most {max} bytes)."
            ));
        }
        match String::from_utf8(bytes) {
            Ok(text) => Ok((text, path)),
            Err(_) => Err(format!(
                "{path} isn't a text file, and the board holds only text."
            )),
        }
    }

    /// Write a file into the folder, making the folders it needs. Returns its path inside the folder, and whether it
    /// replaced a file.
    pub async fn write(&self, path: &str, text: &str) -> Result<(String, bool), String> {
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
            .sh(&script, Some(text))
            .await
            .map_err(|e| format!("Couldn't save {path} in your folder: {e}."))?;
        Ok((path, said.trim_ascii() == b"old"))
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
        let (path, replaced) = f.write("./game/js/a b.js", &text).await.unwrap();
        assert_eq!((path.as_str(), replaced), ("game/js/a b.js", false));
        assert!(f.write("game/js/a b.js", &text).await.unwrap().1);
        // A path written out in full is the same file.
        let full = format!("{}/game/js/a b.js", f.dir);
        assert_eq!(
            f.read(&full, 400_000).await.unwrap(),
            (text, "game/js/a b.js".to_string())
        );
        std::fs::remove_dir_all(base).unwrap();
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
            assert!(f.write(path, "x").await.is_err(), "wrote {path:?}");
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
        std::fs::write(dir.join("art.png"), [0xff, 0xd8, 0x00]).unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        let why = |r: Result<(String, String), String>| r.unwrap_err();
        assert!(why(f.read("big.txt", 20).await).contains("too big"));
        assert!(why(f.read("art.png", 20).await).contains("isn't a text file"));
        assert!(why(f.read("missing.txt", 20).await).contains("no such file"));
        assert!(
            f.write("sub", "x")
                .await
                .unwrap_err()
                .contains("is a folder")
        );
        std::fs::remove_dir_all(base).unwrap();
    }
}
