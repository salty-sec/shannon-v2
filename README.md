# Shannon v2

Shannon is a desktop app for working with AI coding agents on your own machines. You type what you want, watch the
model work, approve the steps that matter, and see the result: edits shown as differences, commands with their
output, pages the model builds in a live preview, and how full the model's memory is.

Version 2 is a rewrite. The first Shannon drove Claude Code from an Electron app. Shannon v2 drives Betty, our own
open source agent harness, and is built on Tauri, which uses the web view your system already has instead of
bundling a copy of a whole browser. The goal is the same polish with far less memory, so more of your machine is left
for the model.

It is named after Claude Shannon, who worked out how much signal fits through a noisy channel.

## Where this project stands

A working version is here (milestone 5 of `docs/SPEC.md`). It runs on Linux with Tauri 2 and WebKitGTK, and it drives
Betty in two ways:

- **Conversations.** Say what you want on the home screen, and choose the computer (this one, or another over SSH), the
  folder, the model and how much it may do without asking. You see its words and thinking as they stream, each tool
  call with its output (edits as differences, with the syntax checks' notes), and cards for approvals, questions and
  plans. The panel beside the conversation has its **task list**, **what fills its context**, the **files it changed**
  and a **live preview** of the pages it builds, from this computer or another.
- **Swarms.** Several agents, each on a computer of your choosing with its own model, working together through a
  message board that Shannon hosts. You watch every agent's status, context and current task, the team's shared task
  list, the board and the files they hand each other, and can open any agent's whole conversation. When an agent goes
  down, stalls or can't reach its model server, the board says so and tells the coordinator, so nobody waits on it.
  `docs/swarm.md` explains it.

Around those:

- **Voice input** in every message box, in conversations and in the swarm: press the microphone or Ctrl+M and talk. A
  speech-to-text server of yours writes it down (`docs/voice.md`).
- **Looking after model servers**, on this computer and the others: say once how a model is started, and Shannon starts
  it when it's needed, a swarm's models included, and brings it back when it crashes (`docs/servers.md`). Agents whose
  computer drops off the network rejoin with their conversation (`docs/swarm.md`). The same guide is in the app, under
  Ctrl+K, Guide.
- Your name, if you give one in Settings: the models call you by it. Agents in a swarm have names you choose, too.
- Earlier conversations from every computer in the sidebar, to read again or carry on.
- A command palette (Ctrl+K) for everything the app can do.
- Settings: palettes, dark and light, how see-through the glass is, text size, motion, your name and voice, your computers
  and their models, how conversations behave, sounds, notifications, and your phone.
- An **app for your phone** (Android). It connects to Shannon at home, over your own network or a VPN, and shows the
  conversations and the swarm as they go, in the same look and colours; you can answer, steer and start work from it, and
  the agents can send finished files to it. `docs/phone.md` says how to set it up and install it.
- A window that is really see-through, with the desktop blurred behind it where the desktop can do that (KDE Plasma).
  Elsewhere the background is kept nearly solid, so text stays readable.

## Building and running it

`BUILDING.md` has every step. In short, with Rust, Node.js 20 or newer and Tauri's system libraries installed, and
Betty on your `PATH`:

```sh
npm install
npm run tauri dev       # run it while developing
npm run tauri build     # a .deb and an AppImage in src-tauri/target/release/bundle/
```

`shannon serve` runs it without a window, for a computer that only your phone talks to.

Shannon finds Betty as `betty` on the `PATH`, then `~/.local/bin/betty` (or the program named in `SHANNON_BETTY`). It
needs a Betty new enough to list its profiles as JSON (`betty profiles --json`).

## How it relates to the first Shannon

The first Shannon is its own project and carries on independently. Shannon v2 does not change it.

## Systems

Linux first, Mac later. Windows is not a target. The phone app is for Android 11 and newer.

## Licence

MIT. See `LICENSE`.
