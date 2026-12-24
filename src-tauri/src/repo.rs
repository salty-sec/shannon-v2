//! A conversation's git repository: how it stands, committing, and bringing the work of a worktree into the person's
//! own folder. All of it is Betty's (`betty git`, `betty worktree`), run in the folder the conversation works in, on
//! this computer or on another over SSH.

use crate::agent::{self, sh_quote};
use serde_json::{Value, json};
use std::time::Duration;

const LOOK: Duration = Duration::from_secs(60);
/// A repository's own check before a commit may run its tests, and a large merge has many files to write.
const LONG: Duration = Duration::from_secs(900);

/// The branch, and what changed; with `patch`, the changes themselves. Never asks for a password.
pub async fn state(host: Option<&str>, cwd: &str, patch: bool) -> Result<Value, String> {
    let words = if patch {
        "git state --json --patch"
    } else {
        "git state --json"
    };
    betty(host, cwd, words, LOOK, true).await
}

/// Commit everything that changed.
pub async fn commit(host: Option<&str>, cwd: &str, message: &str) -> Result<Value, String> {
    let words = format!("git commit --json {}", said(message));
    betty(host, cwd, &words, LONG, false).await
}

/// Merge a worktree's branch into the one the person is on. `message` is for what isn't committed there yet.
pub async fn bring(host: Option<&str>, cwd: &str, message: &str) -> Result<Value, String> {
    let words = if message.trim().is_empty() {
        "worktree bring --json".to_string()
    } else {
        format!("worktree bring --json {}", said(message))
    };
    betty(host, cwd, &words, LONG, false).await
}

/// Delete a worktree, its branch, and whatever wasn't brought in. The interface has asked the person.
pub async fn discard(host: Option<&str>, cwd: &str) -> Result<Value, String> {
    betty(host, cwd, "worktree discard --json", LONG, false).await
}

fn said(message: &str) -> String {
    sh_quote(&format!("--message={}", message.trim()))
}

/// Betty's answer to WORDS in a folder. What she can't do is an answer too, `{"error": {why, conflicts, into}}`; an
/// error is only what kept her from answering.
async fn betty(
    host: Option<&str>,
    cwd: &str,
    words: &str,
    limit: Duration,
    quiet: bool,
) -> Result<Value, String> {
    let dir = match host {
        Some(_) => agent::remote_dir(cwd),
        None => sh_quote(&agent::local_dir(cwd).to_string_lossy()),
    };
    let script = format!(
        "cd -- {dir} 2>/dev/null || {{ echo 'no such folder'; exit 0; }}; {} {words} 2>&1; exit 0",
        agent::betty_on(host)
    );
    let out = agent::run_for(host, &script, None, limit, quiet).await?;
    answer(&String::from_utf8_lossy(&out))
}

/// The JSON is on a line of its own; something else may have been printed before it.
fn answer(out: &str) -> Result<Value, String> {
    let found = out
        .lines()
        .rev()
        .filter(|l| l.starts_with('{'))
        .find_map(|l| serde_json::from_str::<Value>(l).ok());
    if let Some(v) = found {
        return Ok(v);
    }
    let out = out.trim();
    if out == "no such folder" {
        return Err("Its folder isn’t there any more.".into());
    }
    // A Betty from before she knew git: the interface shows what it can without her.
    if out.contains("unrecognized subcommand") || out.contains("unexpected argument") {
        return Ok(json!({"repository": false, "old": true}));
    }
    Err(if out.is_empty() {
        "Betty didn’t answer.".into()
    } else {
        out.strip_prefix("betty: ").unwrap_or(out).into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_found_after_whatever_was_printed_before_it() {
        let v = answer("note: something\n{\"repository\":true,\"state\":{\"branch\":\"main\"}}\n");
        assert_eq!(v.unwrap()["state"]["branch"], "main");
        let v = answer("{\"error\":{\"why\":\"No.\",\"conflicts\":[\"a.py\"]}}").unwrap();
        assert_eq!(v["error"]["conflicts"][0], "a.py");
    }

    #[test]
    fn what_is_no_answer_is_said_plainly() {
        let old = "error: unrecognized subcommand 'git'\n\nUsage: betty [OPTIONS]";
        assert_eq!(answer(old).unwrap()["old"], true);
        assert!(
            answer("no such folder\n")
                .unwrap_err()
                .contains("isn’t there")
        );
        assert_eq!(
            answer("betty: git isn't installed").unwrap_err(),
            "git isn't installed"
        );
    }

    #[test]
    fn a_message_stays_one_word() {
        assert_eq!(said(" --yes; it's in "), "'--message=--yes; it'\\''s in'");
    }
}
