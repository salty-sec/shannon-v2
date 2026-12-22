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

The first working version is here (milestone 5 of `docs/SPEC.md`). It runs on Linux with Tauri 2 and WebKitGTK, and
it drives Betty in two ways:

- **Conversations.** Pick a project folder and one of Betty's model profiles, on this computer or on another one over
  SSH, and work with the model: its words and thinking as they stream, each tool call with its output (edits shown as
  differences, and the syntax checks' notes when a file doesn't parse), cards for approvals, questions and plans, the
  permission mode and effort level, how full the context is, and the reading and writing speeds.
- **Swarms.** Several agents, each on a computer of your choosing with its own model, working together through a
  message board that Shannon hosts. A coordinator takes your task, splits it and hands out the pieces; you watch every
  agent's status, context and recent work, read the board, answer questions put to you, open any agent's whole
  conversation, and see the files they hand each other. When an agent goes down, stalls or can't reach its model
  server, the board says so and tells the coordinator, so nobody waits on it. `docs/swarm.md` explains it.

There is also an app for your **phone** (Android). It connects to Shannon at home, over your own network or a VPN, and
shows the conversations and the swarm as they go; you can answer, steer and start work from it, and the agents can send
finished files to it. `docs/phone.md` says how to set it up and install it.

Still to come from the spec: the live preview of pages, voice input, the Running tab for background commands, session
history and search, the command palette, and the settings screen beyond the palette switch.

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
