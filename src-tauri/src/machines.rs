//! The person's computers: which model profiles Betty has on each, and whether each model's server is answering.

use crate::agent::{self, sh_quote};
use serde_json::{Value, json};

/// Betty's profiles on a computer, each with `up`: true or false when its server is on the person's own network, and
/// null for a server out on the internet, which Shannon doesn't call just to look. `ask` lets SSH ask for a password:
/// only when the person pressed something to connect.
pub async fn status(host: Option<&str>, ask: bool) -> Result<Value, String> {
    let mut profiles = agent::profiles(host, !ask).await?;
    let list = profiles.as_array_mut().ok_or("Betty gave no list")?;
    let mut urls: Vec<String> = list
        .iter()
        .filter_map(|p| p.get("base_url")?.as_str())
        .filter(|u| at_home(u))
        .map(String::from)
        .collect();
    urls.sort();
    urls.dedup();
    let mut answers: Vec<(String, bool)> = Vec::new();
    if !urls.is_empty() {
        // Asked from the computer the profile is on: its 127.0.0.1 isn't this one's. Any answer at all, even "who are
        // you?", means the server is up.
        let words: Vec<String> = urls.iter().map(|u| sh_quote(u)).collect();
        let script = format!(
            "for u in {}; do c=$(curl -s -o /dev/null -m 3 -w '%{{http_code}}' \"$u/models\" 2>/dev/null); echo \"${{c:-000}} $u\"; done",
            words.join(" ")
        );
        if let Ok(text) = agent::run_quiet(host, &script).await {
            answers = String::from_utf8_lossy(&text)
                .lines()
                .filter_map(|l| l.split_once(' '))
                .map(|(code, url)| (url.to_string(), code != "000"))
                .collect();
        }
    }
    for p in list {
        let up = p
            .get("base_url")
            .and_then(Value::as_str)
            .and_then(|u| answers.iter().find(|(a, _)| a == u))
            .map(|(_, up)| *up);
        if let Some(o) = p.as_object_mut() {
            o.insert("up".into(), json!(up));
        }
    }
    Ok(profiles)
}

/// Whether an address is on this computer or the local network.
fn at_home(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(v6) = authority.strip_prefix('[') {
        return v6.starts_with("::1]") || v6.starts_with("fe80") || v6.starts_with("fd");
    } else {
        authority.split(':').next().unwrap_or("")
    };
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified();
    }
    !host.is_empty() && (!host.contains('.') || host.ends_with(".local") || host.ends_with(".lan"))
}

/// Start or stop a profile's model server, for a profile that says how (Betty's `[server]` table). Returns what Betty
/// said about it.
pub async fn server(host: Option<&str>, profile: &str, action: &str) -> Result<String, String> {
    if !["start", "stop", "status"].contains(&action) {
        return Err("Start, stop or status.".into());
    }
    let betty = agent::betty_on(host);
    // Its exit code goes first, so that all it said comes back when it couldn't, not just the last line.
    let script = format!(
        "said=$({betty} server {action} -p {} 2>&1); echo $?; printf '%s' \"$said\"",
        sh_quote(profile)
    );
    let limit = std::time::Duration::from_secs(960);
    let out = agent::run_for(host, &script, None, limit, false).await?;
    let out = String::from_utf8_lossy(&out);
    let (code, said) = out.split_once('\n').unwrap_or(("1", ""));
    let said = plainly(said);
    if code.trim() == "0" {
        Ok(said)
    } else {
        Err(if said.is_empty() {
            "It failed, and didn’t say why.".into()
        } else {
            said
        })
    }
}

/// What Betty said, without what only matters in a terminal (which profile it read, what it had started by then).
fn plainly(said: &str) -> String {
    let lines: Vec<&str> = said
        .lines()
        .filter(|l| {
            !l.starts_with("betty: using the profile in ")
                && !l.starts_with("Started the model server (process ")
        })
        .map(|l| l.strip_prefix("betty: ").unwrap_or(l))
        .collect();
    let said = lines.join("\n");
    let mut letters = said.trim().chars();
    letters
        .next()
        .map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::{at_home, plainly};

    #[test]
    fn a_failed_start_is_told_plainly() {
        let said = "betty: using the profile in /p/big.toml\nStarted the model server (process 12); its output goes to \
                    /s/big.log.\nbetty: the model server couldn't be started: it exited. The end of its log:\n  out of memory\n";
        assert_eq!(
            plainly(said),
            "The model server couldn't be started: it exited. The end of its log:\n  out of memory"
        );
    }

    #[test]
    fn knows_the_local_network_from_the_internet() {
        for u in [
            "http://127.0.0.1:8080/v1",
            "http://localhost:8000/v1",
            "http://192.168.1.20:8080",
            "http://workstation:8080/v1",
            "http://workstation.local/v1",
            "http://[::1]:8080/v1",
        ] {
            assert!(at_home(u), "{u}");
        }
        for u in [
            "https://api.example.com/v1",
            "https://8.8.8.8/v1",
            "https://user@api.example.com:443/v1",
            "",
        ] {
            assert!(!at_home(u), "{u}");
        }
    }
}
