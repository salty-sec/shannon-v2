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

Shannon v2 is at the very start. This repository holds the agreed design, in `docs/SPEC.md`, and nothing else yet.
The first step is a small test build that checks Tauri's web view on Linux can do everything the first Shannon does,
such as its glass panels, the live preview and voice input. If it can't, Shannon v2 stays on Electron and only the
agent underneath changes. This readme will grow to explain how to build and run the app as the code lands.

## How it relates to the first Shannon

The first Shannon is its own project and carries on independently. Shannon v2 does not change it.

## Systems

Linux first, Mac later. Windows is not a target.

## Licence

MIT. See `LICENSE`.
