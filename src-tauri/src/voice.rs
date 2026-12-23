//! Voice input: what the person says into the microphone, as text in the message box.
//!
//! The recording is made here rather than by the page, so the page never gets to use the microphone. It is kept in
//! memory only, sent to a speech-to-text server the person chose (one that answers OpenAI's
//! `POST /v1/audio/transcriptions`), and forgotten. When that server isn't running and the person gave a command that
//! starts it, it is started when they begin to talk, and stopped when Shannon closes; one that was already running is
//! left alone.

use crate::agent;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
};

const RATE: usize = 16_000;
/// One reading of how loud it is: a twentieth of a second.
const PIECE: usize = RATE / 20;
/// The longest recording: ten minutes.
const LONGEST: usize = RATE * 600;
/// Quieter than this all the way through is a microphone that's off (loudness of the loudest piece; 1 is the most).
const SILENCE: f32 = 0.0015;
const STARTING: Duration = Duration::from_secs(180);

/// The speech-to-text server, as set up in Settings.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    /// Its address, such as `http://127.0.0.1:8098`.
    pub url: String,
    /// The command that starts it, if Shannon should; and the one that stops it.
    pub start: String,
    pub stop: String,
    /// The model to ask for, on a server that has several.
    pub model: String,
}

/// Programs that record from the default microphone and write plain samples to their output: whichever is there.
const RECORDERS: [(&str, &[&str]); 5] = [
    (
        "parecord",
        &[
            "--raw",
            "--format=s16le",
            "--rate=16000",
            "--channels=1",
            "--latency-msec=40",
            "--client-name=Shannon",
        ],
    ),
    (
        "pw-record",
        &[
            "--raw",
            "--format=s16",
            "--rate=16000",
            "--channels=1",
            "--latency=40ms",
            "-",
        ],
    ),
    (
        "arecord",
        &["-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1"],
    ),
    // sox's, the usual one on a Mac.
    (
        "rec",
        &[
            "-q", "-t", "raw", "-e", "signed", "-b", "16", "-r", "16000", "-c", "1", "-",
        ],
    ),
    (
        "ffmpeg",
        &[
            "-loglevel",
            "error",
            "-f",
            if cfg!(target_os = "macos") {
                "avfoundation"
            } else {
                "pulse"
            },
            "-i",
            if cfg!(target_os = "macos") {
                ":default"
            } else {
                "default"
            },
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "s16le",
            "-",
        ],
    ),
];

struct Recording {
    child: Child,
    heard: Arc<Mutex<Heard>>,
}

#[derive(Default)]
struct Heard {
    samples: Vec<u8>,
    loudest: f32,
}

/// The server Shannon started, to be stopped when it closes.
struct Started {
    config: VoiceConfig,
    child: Option<Child>,
}

#[derive(Default)]
pub struct Voice {
    recording: tokio::sync::Mutex<Option<Recording>>,
    /// Held while the server is being started, so it's started once.
    starting: tokio::sync::Mutex<()>,
    started: Mutex<Option<Started>>,
}

/// What the interface hears while the person talks: `{level}` (0 to 1) twenty times a second, `{full: true}` when the
/// recording is as long as it may be, `{starting: true}` while the server starts.
pub type Tell = Arc<dyn Fn(Value) + Send + Sync>;

impl Voice {
    /// Start recording.
    pub async fn listen(&self, tell: Tell) -> Result<(), String> {
        let mut g = self.recording.lock().await;
        if let Some(mut old) = g.take() {
            let _ = old.child.kill().await;
        }
        let mut why = String::new();
        for (program, args) in RECORDERS {
            let child = Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn();
            let mut child = match child {
                Ok(c) => c,
                Err(_) => continue,
            };
            let mut out = child.stdout.take().ok_or("no sound")?;
            // One that can't reach a microphone ends at once; one that can, sends something right away.
            let mut first = vec![0u8; PIECE * 2];
            let got =
                tokio::time::timeout(Duration::from_secs(3), out.read_exact(&mut first)).await;
            if !matches!(got, Ok(Ok(_))) {
                let _ = child.start_kill();
                let mut said = String::new();
                if let Some(mut e) = child.stderr.take() {
                    let _ =
                        tokio::time::timeout(Duration::from_secs(1), e.read_to_string(&mut said))
                            .await;
                }
                let last = said.lines().rfind(|l| !l.trim().is_empty());
                why = format!("{program}: {}", last.unwrap_or("no sound came from it"));
                continue;
            }
            let heard = Arc::new(Mutex::new(Heard::default()));
            let h = heard.clone();
            tauri::async_runtime::spawn(async move {
                let mut piece = first;
                loop {
                    let loud = loudness(&piece);
                    let full = {
                        let mut g = h.lock().unwrap();
                        g.samples.extend_from_slice(&piece);
                        g.loudest = g.loudest.max(loud);
                        g.samples.len() >= LONGEST * 2
                    };
                    tell(json!({"level": shown(loud)}));
                    if full {
                        tell(json!({"full": true}));
                        break;
                    }
                    if out.read_exact(&mut piece).await.is_err() {
                        break;
                    }
                }
            });
            *g = Some(Recording { child, heard });
            return Ok(());
        }
        Err(if why.is_empty() {
            "Shannon found nothing to record with. Install parecord (pulseaudio-utils), pw-record (pipewire) or \
             arecord (alsa-utils)."
                .into()
        } else {
            format!("The microphone can’t be used ({why}).")
        })
    }

    /// Stop recording, and give what was said back as text (empty when nothing was).
    pub async fn finish(&self, config: &VoiceConfig, tell: Tell) -> Result<String, String> {
        let Some(mut r) = self.recording.lock().await.take() else {
            return Ok(String::new());
        };
        // The end of the last word is still on its way.
        tokio::time::sleep(Duration::from_millis(180)).await;
        let _ = r.child.kill().await;
        let heard = std::mem::take(&mut *r.heard.lock().unwrap());
        if heard.samples.len() < RATE * 2 / 3 {
            return Ok(String::new());
        }
        if heard.loudest < SILENCE {
            return Err(
                "The microphone gave only silence. Is it the right one, and is it on?".into(),
            );
        }
        self.ready(config, tell).await?;
        write_down(config, &wav(&heard.samples)).await
    }

    /// Stop recording and forget it.
    pub async fn forget(&self) {
        if let Some(mut r) = self.recording.lock().await.take() {
            let _ = r.child.kill().await;
        }
    }

    /// See that the server is running, starting it if the person said how.
    pub async fn ready(&self, config: &VoiceConfig, tell: Tell) -> Result<(), String> {
        let _one = self.starting.lock().await;
        let url = address(config)?;
        if answers(&url).await {
            return Ok(());
        }
        if config.start.trim().is_empty() {
            return Err(format!(
                "Nothing answers at {url}. Start the speech server, or give Shannon the command that does (Settings, You and your voice)."
            ));
        }
        tell(json!({"starting": true}));
        // Its output goes to a file: a server left running would hold a pipe open.
        let log = agent::state_dir().join("voice-server.log");
        std::fs::create_dir_all(agent::state_dir()).map_err(|e| e.to_string())?;
        let file = std::fs::File::create(&log).map_err(|e| e.to_string())?;
        let mut child = shell(&config.start)
            .stdout(file.try_clone().map_err(|e| e.to_string())?)
            .stderr(file)
            .spawn()
            .map_err(|e| e.to_string())?;
        let since = Instant::now();
        // The command may be the server itself, or one that starts it and ends.
        let mut running = true;
        loop {
            if answers(&url).await {
                *self.started.lock().unwrap() = Some(Started {
                    config: config.clone(),
                    child: running.then_some(child),
                });
                return Ok(());
            }
            if running && let Ok(Some(status)) = child.try_wait() {
                running = false;
                if !status.success() {
                    return Err(format!("The speech server didn’t start. {}", tail(&log)));
                }
            }
            if since.elapsed() > STARTING {
                if running {
                    end_group(&child);
                }
                return Err(format!(
                    "The speech server didn’t answer at {url} within {} minutes. {}",
                    STARTING.as_secs() / 60,
                    tail(&log)
                ));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// Shannon is closing: stop the server if Shannon started it. Doesn't wait for it.
    pub fn close(&self) {
        let Some(s) = self.started.lock().unwrap().take() else {
            return;
        };
        if !s.config.stop.trim().is_empty() {
            // The app's last moments, outside the runtime: a plain process, left to finish by itself.
            let _ = shell(&s.config.stop)
                .into_std()
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        } else if let Some(c) = &s.child {
            end_group(c);
        }
    }
}

/// A command of the person's, in a process group of its own (so that all of it can be ended).
fn shell(command: &str) -> Command {
    let mut c = Command::new("sh");
    c.arg("-c")
        .arg(format!("export PATH=\"$HOME/.local/bin:$PATH\"; {command}"))
        .stdin(Stdio::null());
    #[cfg(unix)]
    c.process_group(0);
    c
}

fn end_group(child: &Child) {
    if let Some(pid) = child.id() {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", "--", &format!("-{pid}")])
            .spawn();
    }
}

fn tail(log: &std::path::Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(3)..].join(" ")
}

/// The server's address without a path: with or without `/v1`, it's the same server.
fn address(config: &VoiceConfig) -> Result<String, String> {
    let url = config.url.trim().trim_end_matches('/');
    let url = url.strip_suffix("/v1").unwrap_or(url);
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(
            "Voice input needs the address of a speech-to-text server (Settings, You and your voice)."
                .into(),
        );
    }
    Ok(url.into())
}

/// Whether the server is up: any answer means so, except "not ready".
pub async fn answers(url: &str) -> bool {
    let out = Command::new("curl")
        .args(["-s", "-o", "/dev/null", "-m", "3", "-w", "%{http_code}"])
        .arg(format!("{url}/health"))
        .output()
        .await;
    out.is_ok_and(|o| !matches!(o.stdout.as_slice(), b"" | b"000" | b"502" | b"503"))
}

/// Whether the server set up in Settings answers.
pub async fn check(config: &VoiceConfig) -> Result<bool, String> {
    Ok(answers(&address(config)?).await)
}

/// Have the server write down a recording.
async fn write_down(config: &VoiceConfig, wav: &[u8]) -> Result<String, String> {
    let url = address(config)?;
    let mut c = Command::new("curl");
    c.args(["-sS", "-m", "600", "-w", "\n%{http_code}"])
        .args(["-F", "file=@-;filename=speech.wav;type=audio/wav"])
        .args(["--form-string", "response_format=json"]);
    if !config.model.trim().is_empty() {
        c.args(["--form-string", &format!("model={}", config.model.trim())]);
    }
    let mut child = c
        .arg(format!("{url}/v1/audio/transcriptions"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Couldn’t run curl: {e}"))?;
    if let Some(mut i) = child.stdin.take() {
        i.write_all(wav).await.map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().await.map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", ""));
    if code != "200" {
        let said = if body.trim().is_empty() {
            String::from_utf8_lossy(&out.stderr).trim().to_string()
        } else {
            body.trim().chars().take(300).collect()
        };
        return Err(format!("The speech server couldn’t write it down: {said}"));
    }
    Ok(words(body))
}

/// The words in the server's answer: `{"text": ...}`, or plain text from one that ignores the format asked for.
fn words(body: &str) -> String {
    let text = match serde_json::from_str::<Value>(body) {
        Ok(v) => v
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Err(_) => body.to_string(),
    };
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How loud a piece is, from 0 to 1 (its root mean square).
fn loudness(piece: &[u8]) -> f32 {
    let n = (piece.len() / 2).max(1) as f32;
    let sum: f32 = piece
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| (i16::from_le_bytes(*b) as f32 / 32768.0).powi(2))
        .sum();
    (sum / n).sqrt()
}

/// Loudness as the ear has it, for the meter: 0 at a quiet room, 1 at a raised voice close by.
fn shown(loud: f32) -> f32 {
    ((20.0 * loud.max(1e-6).log10() + 55.0) / 43.0).clamp(0.0, 1.0)
}

/// Samples (16-bit, one channel) as a WAV file.
fn wav(samples: &[u8]) -> Vec<u8> {
    let n = samples.len() as u32;
    let rate = RATE as u32;
    let mut f = Vec::with_capacity(samples.len() + 44);
    f.extend(b"RIFF");
    f.extend((36 + n).to_le_bytes());
    f.extend(b"WAVEfmt ");
    f.extend(16u32.to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend(rate.to_le_bytes());
    f.extend((rate * 2).to_le_bytes());
    f.extend(2u16.to_le_bytes());
    f.extend(16u16.to_le_bytes());
    f.extend(b"data");
    f.extend(n.to_le_bytes());
    f.extend(samples);
    f
}

/// Send the interface what `Tell` says.
pub fn telling(app: tauri::AppHandle) -> Tell {
    use tauri::Emitter;
    Arc::new(move |v| {
        let _ = app.emit("voice", v);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_is_a_wav_file() {
        let f = wav(&[1, 0, 2, 0]);
        assert_eq!(f.len(), 48);
        assert_eq!((&f[..4], &f[8..16]), (&b"RIFF"[..], &b"WAVEfmt "[..]));
        assert_eq!(u32::from_le_bytes([f[4], f[5], f[6], f[7]]), 40);
        assert_eq!(u32::from_le_bytes([f[24], f[25], f[26], f[27]]), 16_000);
        assert_eq!(&f[44..], [1, 0, 2, 0]);
    }

    #[test]
    fn the_meter_goes_from_a_quiet_room_to_a_raised_voice() {
        assert_eq!(shown(0.0), 0.0);
        let speech = shown(0.05);
        assert!((0.5..0.8).contains(&speech), "{speech}");
        assert_eq!(shown(1.0), 1.0);
        let full: Vec<u8> = [i16::MIN, i16::MAX]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        assert!(loudness(&full) > 0.99);
    }

    #[test]
    fn answers_come_as_json_or_plain() {
        assert_eq!(
            words("{\"text\": \" Fix the\\n parser. \"}"),
            "Fix the parser."
        );
        assert_eq!(words("Fix the parser.\n"), "Fix the parser.");
    }

    #[test]
    fn an_address_may_end_in_v1() {
        let c = |url: &str| VoiceConfig {
            url: url.into(),
            ..Default::default()
        };
        for u in [
            "http://a:1",
            "http://a:1/",
            " http://a:1/v1 ",
            "http://a:1/v1/",
        ] {
            assert_eq!(address(&c(u)).unwrap(), "http://a:1");
        }
        assert!(address(&c("")).is_err() && address(&c("-o x")).is_err());
    }

    /// Both servers write to the one log Shannon keeps, so these take turns.
    static LOG: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// A server that isn't running is started with its command, once, and ended with Shannon.
    #[tokio::test]
    async fn starts_the_server_and_ends_it() {
        let _turn = LOG.lock().await;
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let v = Voice::default();
        let c = VoiceConfig {
            url: format!("http://127.0.0.1:{port}"),
            start: format!("exec python3 -m http.server --bind 127.0.0.1 {port} -d /var/empty"),
            ..Default::default()
        };
        let told = Arc::new(Mutex::new(0));
        let t = told.clone();
        let tell: Tell = Arc::new(move |_| *t.lock().unwrap() += 1);
        v.ready(&c, tell.clone()).await.unwrap();
        v.ready(&c, tell.clone()).await.unwrap();
        assert_eq!(*told.lock().unwrap(), 1);
        v.close();
        for _ in 0..40 {
            if !answers(&c.url).await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the server is still up");
    }

    #[tokio::test]
    async fn says_why_the_server_didnt_start() {
        let _turn = LOG.lock().await;
        let c = VoiceConfig {
            url: "http://127.0.0.1:9".into(),
            start: "echo no such model >&2; exit 3".into(),
            ..Default::default()
        };
        let said = Voice::default().ready(&c, Arc::new(|_| {})).await;
        assert!(said.unwrap_err().contains("no such model"));
    }
}
