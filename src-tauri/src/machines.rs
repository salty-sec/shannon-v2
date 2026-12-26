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
        // Asked from the computer the profile is on: its 127.0.0.1 isn't this one's.
        if let Ok(text) = agent::run_quiet(host, &look_at(&urls)).await {
            answers = who_answers(&String::from_utf8_lossy(&text));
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

/// The shell's way to look whether servers answer: all at once, so that dead addresses don't add up. Any answer at all,
/// even "who are you?", means the server is up. With neither curl nor wget there it says nothing, because it can't know.
fn look_at(urls: &[String]) -> String {
    let words: Vec<String> = urls.iter().map(|u| sh_quote(u)).collect();
    format!(
        "look() {{ if command -v curl >/dev/null 2>&1; then \
             case $(curl -s -o /dev/null -m 3 -w '%{{http_code}}' \"$1/models\" 2>/dev/null) in 000|'') echo \"off $1\";; *) echo \"up $1\";; esac; \
         elif command -v wget >/dev/null 2>&1; then \
             said=$(LC_ALL=C wget -T 3 -t 1 -O /dev/null \"$1/models\" 2>&1); code=$?; \
             case \"$code $said\" in 0\\ *|6\\ *|8\\ *|*'server returned error'*) echo \"up $1\";; *) echo \"off $1\";; esac; \
         fi; }}; for u in {}; do look \"$u\" & done; wait",
        words.join(" ")
    )
}

fn who_answers(said: &str) -> Vec<(String, bool)> {
    said.lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(how, url)| (url.to_string(), how == "up"))
        .collect()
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

/// Start or stop a profile's model server, or start it afresh, for a profile that says how (Betty's `[server]` table).
/// Returns what Betty said about it.
pub async fn server(host: Option<&str>, profile: &str, action: &str) -> Result<String, String> {
    if !["start", "stop", "restart", "status"].contains(&action) {
        return Err("Start, stop, restart or status.".into());
    }
    betty_server(host, &format!("{action} -p {}", sh_quote(profile))).await
}

/// Put the commands that start a profile's model server, and stop it when that takes one, in the profile.
pub async fn set_server(
    host: Option<&str>,
    profile: &str,
    start: &str,
    stop: &str,
) -> Result<String, String> {
    // `--start=…`: a command may begin with a dash.
    let mut words = format!(
        "setup -p {} {}",
        sh_quote(profile),
        sh_quote(&format!("--start={start}"))
    );
    if !stop.trim().is_empty() {
        words.push_str(&format!(" {}", sh_quote(&format!("--stop={stop}"))));
    }
    betty_server(host, &words).await
}

/// How a model server is doing.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct ServerState {
    pub answering: bool,
    /// Betty started it, and its process is still there.
    pub running: bool,
    pub can_start: bool,
    /// It is on the computer its profile is on, rather than somewhere else on the network.
    pub local: bool,
}

/// Look at a profile's model server, without asking for a password.
pub async fn server_state(host: Option<&str>, profile: &str) -> Result<ServerState, String> {
    let script = format!(
        "{} server status --json -p {}",
        agent::betty_on(host),
        sh_quote(profile)
    );
    let said = agent::run_quiet(host, &script).await?;
    serde_json::from_slice(&said).map_err(|e| e.to_string())
}

/// `betty server WORDS`, with all it said when it couldn't, not just the last line.
async fn betty_server(host: Option<&str>, words: &str) -> Result<String, String> {
    let betty = agent::betty_on(host);
    // Its exit code goes first.
    let script = format!("said=$({betty} server {words} 2>&1); echo $?; printf '%s' \"$said\"");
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
    use super::{at_home, look_at, plainly, who_answers};

    /// The very shell line that runs on the other computer, with each of the programs it can use, and with neither.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_server_is_seen_with_curl_or_wget_and_nothing_is_said_without() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let up = format!("http://{}/v1", server.local_addr().unwrap());
        // It wants a key, and is there all the same.
        std::thread::spawn(move || {
            for mut c in server.incoming().flatten() {
                let _ = c.read(&mut [0; 2048]);
                let _ = c.write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });
        let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let off = format!("http://{}/v1", gone.local_addr().unwrap());
        drop(gone);
        let dir = std::env::temp_dir().join(format!("shannon-look-{}", std::process::id()));
        for program in ["curl", "wget", "neither"] {
            let bin = dir.join(program);
            std::fs::create_dir_all(&bin).unwrap();
            let real = std::path::Path::new("/usr/bin").join(program);
            let mut expected = vec![(up.clone(), true), (off.clone(), false)];
            if program == "neither" {
                expected.clear();
            } else if real.exists() {
                std::os::unix::fs::symlink(&real, bin.join(program)).unwrap();
            } else {
                continue;
            }
            let said = std::process::Command::new("/bin/sh")
                .args(["-c", &look_at(&[up.clone(), off.clone()])])
                .env_clear()
                .env("PATH", &bin)
                .output()
                .unwrap();
            // They are asked at once, so they answer in any order.
            let mut answers = who_answers(&String::from_utf8_lossy(&said.stdout));
            answers.sort_by_key(|(_, up)| !up);
            assert_eq!(answers, expected, "with {program}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
