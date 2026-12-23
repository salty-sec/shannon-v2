//! The MCP servers Betty uses on a computer, and the registry they are found in. All of it is Betty's (`betty mcp`):
//! what is asked of the registry, what a server is started with, and where it and its keys are written down. So the
//! same servers are there for every agent on that computer, whoever started it.

use crate::agent::{self, sh_quote};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

/// How long a server may take to be tried: the first time, its package is downloaded.
const TRY: Duration = Duration::from_secs(330);
const USUAL: Duration = Duration::from_secs(60);

/// The servers in a computer's settings. Never asks for a password: it is looked at whenever the screen opens.
pub async fn list(host: Option<&str>) -> Result<Value, String> {
    json(host, "list --json", None, USUAL, true).await
}

/// Servers in the registry with these words in their names; `after` goes on after an earlier page.
pub async fn search(host: Option<&str>, words: &str, after: Option<&str>) -> Result<Value, String> {
    json(host, &searching(words, after), None, USUAL, false).await
}

fn searching(words: &str, after: Option<&str>) -> String {
    let after = after.map_or(String::new(), |a| {
        format!(" {}", sh_quote(&format!("--after={a}")))
    });
    // What is searched for comes last, after `--`: it may begin with a dash.
    let words = if words.trim().is_empty() {
        String::new()
    } else {
        format!(" -- {}", sh_quote(words.trim()))
    };
    format!("search --json{after}{words}")
}

/// A server to add: which one, in which version and way, what to call it, and the person's answers.
#[derive(serde::Deserialize)]
pub struct Adding {
    name: String,
    version: String,
    way: usize,
    called: String,
    answers: BTreeMap<String, String>,
}

/// Add a server from the registry. The answers go through Betty's standard input, since there may be keys among them.
pub async fn add(host: Option<&str>, a: &Adding) -> Result<Value, String> {
    let answers = serde_json::to_string(&a.answers).map_err(|e| e.to_string())?;
    let words = format!(
        "add --json {} {} {} -- {}",
        sh_quote(&format!("--version={}", a.version)),
        sh_quote(&format!("--way={}", a.way)),
        sh_quote(&format!("--as={}", a.called)),
        sh_quote(&a.name)
    );
    json(host, &words, Some(&answers), USUAL, false).await
}

/// Start a server, or connect to it, and say which tools it has (or why not).
pub async fn try_out(host: Option<&str>, name: &str) -> Result<Value, String> {
    let words = format!("test --json -- {}", sh_quote(name));
    json(host, &words, None, TRY, false).await
}

/// Switch a server on or off, or take it out.
pub async fn change(host: Option<&str>, name: &str, how: &str) -> Result<(), String> {
    if !["on", "off", "remove"].contains(&how) {
        return Err("On, off or remove.".into());
    }
    says(
        host,
        &format!("{how} -- {}", sh_quote(name)),
        None,
        USUAL,
        false,
    )
    .await
    .map(|_| ())
}

async fn json(
    host: Option<&str>,
    words: &str,
    input: Option<&str>,
    limit: Duration,
    quiet: bool,
) -> Result<Value, String> {
    let said = says(host, words, input, limit, quiet).await?;
    serde_json::from_str(said.trim())
        .map_err(|_| "Betty’s answer couldn’t be read. She may be too old for this.".into())
}

/// `betty mcp WORDS`: what it printed, or all it said when it couldn't.
async fn says(
    host: Option<&str>,
    words: &str,
    input: Option<&str>,
    limit: Duration,
    quiet: bool,
) -> Result<String, String> {
    // Its exit code goes first, and what it says about a failure comes along with its output.
    let script = format!(
        "said=$({} mcp {words} 2>&1); echo $?; printf '%s' \"$said\"",
        agent::betty_on(host)
    );
    let out = agent::run_for(host, &script, input.map(str::as_bytes), limit, quiet).await?;
    let out = String::from_utf8_lossy(&out);
    let (code, said) = out.split_once('\n').unwrap_or(("1", ""));
    if code.trim() == "0" {
        Ok(said.into())
    } else {
        Err(plainly(said))
    }
}

/// A failure in Betty's words, for a window rather than a terminal.
fn plainly(said: &str) -> String {
    let said = said.trim();
    if said.contains("unexpected argument") || said.contains("unrecognized subcommand") {
        return "The Betty there is too old to do this. Build the newest one, the way you installed it.".into();
    }
    if said.is_empty() {
        return "It failed, and didn’t say why.".into();
    }
    said.strip_prefix("betty: ").unwrap_or(said).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_cannot_become_options_or_commands() {
        assert_eq!(searching(" ", None), "search --json");
        assert_eq!(
            searching("--help; rm x", Some("a:1.0")),
            "search --json --after=a:1.0 -- '--help; rm x'"
        );
    }

    #[test]
    fn an_old_betty_is_called_that() {
        let old = "error: unexpected argument 'list' found\n\nUsage: betty mcp [OPTIONS]\n";
        assert!(plainly(old).contains("too old"));
        assert_eq!(plainly("betty: It needs KEY.\n"), "It needs KEY.");
    }
}
