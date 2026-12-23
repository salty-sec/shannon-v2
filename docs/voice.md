# Voice input

Press the microphone in any message box, or Ctrl+M, and talk. A strip shows that Shannon is listening. **Done** (or Ctrl+M
again) writes what you said where the cursor was, and **Drop** (or Esc) throws it away. Nothing is sent to the model until
you send it. It works on the home screen, in conversations, and in the swarm: its first task, the board and each agent's
own box.

## What it needs

- **A speech-to-text server** that answers OpenAI's `/v1/audio/transcriptions`, such as whisper.cpp's server (started with
  `--inference-path /v1/audio/transcriptions`) or CrispASR's. It can run on this computer or another one.
- **A program to record with**: PipeWire's or PulseAudio's (`parecord`, `pw-record`), ALSA's (`arecord`), SoX (`rec`) or
  ffmpeg. Most Linux desktops have one already.
- **curl**.

In **Settings, You and your voice**, give the server's address. If you also give the command that starts it, Shannon runs
that when you begin to talk and nothing answers, and runs the command that stops it when Shannon closes (only if Shannon
started it). **Try it** there records you and shows what the server heard.

From a terminal, without the window:

```sh
cd src-tauri
cargo run --example voice -- http://127.0.0.1:8080
```

## Where your voice goes

The recording is kept in memory, sent to the address you gave and nowhere else, and forgotten. It is never written to a
file by Shannon.
