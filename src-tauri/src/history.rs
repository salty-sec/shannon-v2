//! Saved conversations. Betty keeps a log of every session (docs/session-log.md in its repository); Shannon lists them
//! and reads one back, on this computer or on another over SSH. It never writes to them.

use crate::agent::{self, sh_quote};
use serde_json::{Value, json};

/// How many sessions are listed, newest first.
const LISTED: usize = 120;
/// The longest log read back.
const MAX_LOG: usize = 48 * 1024 * 1024;

const FOLDER: &str =
    r#"cd "${XDG_DATA_HOME:-$HOME/.local/share}/betty/sessions" 2>/dev/null || exit 0;"#;

/// The newest sessions: their id, folder, model, first request, how many requests, and when they last changed.
pub async fn list(host: Option<&str>) -> Result<Value, String> {
    // For each log: a line with its name, when it changed and how many requests it holds, then its first record, then
    // the first thing the person said (the start of it).
    let script = format!(
        "{FOLDER} for f in $(ls -t | grep '\\.jsonl$' | head -n {LISTED}); do \
         printf '\\036%s\\t%s\\t%s\\n' \"$f\" \"$(stat -c %Y \"$f\" 2>/dev/null || stat -f %m \"$f\")\" \"$(grep -c '\"role\":\"user\"' \"$f\")\"; \
         head -n 1 \"$f\" | cut -c1-2000; grep -m 1 '\"role\":\"user\"' \"$f\" | cut -c1-1600; done"
    );
    let text = agent::run_quiet(host, &script).await?;
    let text = String::from_utf8_lossy(&text);
    Ok(Value::Array(
        text.split('\u{1e}').filter_map(entry).collect(),
    ))
}

fn entry(block: &str) -> Option<Value> {
    let mut lines = block.lines();
    let mut head = lines.next()?.split('\t');
    let id = head.next()?.strip_suffix(".jsonl")?;
    let changed: u64 = head.next()?.trim().parse().ok()?;
    let requests: u64 = head.next()?.trim().parse().unwrap_or(0);
    let first: Value = serde_json::from_str(lines.next()?).ok()?;
    let session = first.get("session")?;
    let said = first_text(lines.next()?)?;
    // One that worked in a worktree belongs to the folder that was made from. Betty opens the worktree again herself.
    let worktree = session.get("worktree");
    let cwd = worktree
        .and_then(|w| w.get("of"))
        .or_else(|| session.get("cwd"));
    Some(json!({
        "id": id,
        "cwd": cwd,
        "worktree": worktree.and_then(|w| w.get("branch")),
        "model": session.get("model"),
        "changed": changed,
        "requests": requests,
        "first": said,
    }))
}

/// The first `"text"` in a record that may be cut short partway (so it can't be parsed as JSON).
fn first_text(line: &str) -> Option<String> {
    let start = line.find("\"text\":\"")? + 8;
    let mut raw = String::new();
    let mut escaped = false;
    for c in line[start..].chars() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            break;
        }
        raw.push(c);
    }
    // An escape cut in half at the end is dropped, a few characters at most.
    for _ in 0..8 {
        if let Ok(s) = serde_json::from_str::<String>(&format!("\"{raw}\"")) {
            return Some(s);
        }
        raw.pop()?;
    }
    None
}

/// One session's records, in order.
pub async fn load(host: Option<&str>, id: &str) -> Result<Value, String> {
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    {
        return Err("That isn't a session's name.".into());
    }
    let script = format!(
        "{FOLDER} head -c {MAX_LOG} {}",
        sh_quote(&format!("{id}.jsonl"))
    );
    let text = agent::run_quiet(host, &script).await?;
    let text = String::from_utf8_lossy(&text);
    Ok(Value::Array(
        text.lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_entry_whose_request_was_cut_short() {
        let block = "20261221-1.jsonl\t1797890000\t3\n\
            {\"t\":0,\"session\":{\"format\":2,\"id\":\"20261221-1\",\"cwd\":\"/home/you/p\",\"model\":\"M\"}}\n\
            {\"t\":1,\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"Fix \\\"this\\\" and\\u00";
        let e = entry(block).unwrap();
        assert_eq!(e["id"], "20261221-1");
        assert_eq!(e["requests"], 3);
        assert_eq!(e["cwd"], "/home/you/p");
        assert_eq!(e["first"], "Fix \"this\" and");
        assert!(e["worktree"].is_null());
    }

    #[test]
    fn a_session_in_a_worktree_belongs_to_the_folder_it_was_made_from() {
        let block = "a.jsonl\t1\t1\n\
            {\"t\":0,\"session\":{\"cwd\":\"/home/you/.local/share/betty/worktrees/p-1/fix\",\"worktree\":{\"name\":\"fix\",\"branch\":\"agent/fix\",\"of\":\"/home/you/p\"}}}\n\
            {\"t\":1,\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"Fix\"}]}}";
        let e = entry(block).unwrap();
        assert_eq!(e["cwd"], "/home/you/p");
        assert_eq!(e["worktree"], "agent/fix");
    }

    #[test]
    fn a_session_with_nothing_said_is_left_out() {
        assert!(entry("a.jsonl\t1\t0\n{\"t\":0,\"session\":{\"id\":\"a\"}}").is_none());
        assert!(entry("").is_none());
    }

    #[tokio::test]
    async fn a_session_name_is_only_a_name() {
        assert!(load(None, "../../etc/passwd").await.is_err());
        assert!(load(None, "").await.is_err());
    }
}
