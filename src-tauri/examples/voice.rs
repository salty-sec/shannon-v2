//! Try a speech-to-text server without the window: `cargo run --example voice -- http://127.0.0.1:8098 [START [STOP]]`.
//!
//! Records from the default microphone until Enter is pressed (or for `VOICE_SECONDS`), has the server write it down,
//! and prints the words. START and STOP are the commands that start and stop the server, as in Settings.
use shannon_lib::voice::{Tell, Voice, VoiceConfig};
use std::sync::Arc;

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let config = VoiceConfig {
        url: args.next().unwrap_or_default(),
        start: args.next().unwrap_or_default(),
        stop: args.next().unwrap_or_default(),
        model: String::new(),
    };
    let voice = Voice::default();
    let tell: Tell = Arc::new(|v| {
        if v["starting"] == true {
            eprintln!("Starting the speech server…");
        }
    });
    if let Err(e) = voice.listen(tell.clone()).await {
        return eprintln!("{e}");
    }
    match std::env::var("VOICE_SECONDS").map(|s| s.parse()) {
        Ok(Ok(s)) => tokio::time::sleep(std::time::Duration::from_secs_f64(s)).await,
        _ => {
            eprintln!("Talk, then press Enter.");
            let _ = tokio::task::spawn_blocking(|| std::io::stdin().read_line(&mut String::new()))
                .await;
        }
    }
    let t = std::time::Instant::now();
    match voice.finish(&config, tell).await {
        Ok(words) => println!(
            "{words}\n({:.1} s to write down)",
            t.elapsed().as_secs_f64()
        ),
        Err(e) => eprintln!("{e}"),
    }
    voice.close();
}
