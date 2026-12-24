<p align="center">
  <img src="docs/images/shannon.svg" width="100%" alt="Six pixel-art companions, a snail, a cat, a professor, an armadillo, a jumping spider and a cherry shrimp, guess a hidden word one letter at a time. The word is SHANNON. Shannon: the desktop app for AI agents on your own computers.">
</p>

<p align="center">
  <a href="https://github.com/salty-sec/shannon-v2/actions/workflows/ci.yml"><img src="https://github.com/salty-sec/shannon-v2/actions/workflows/ci.yml/badge.svg?branch=main" alt="Tests on main"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-Apache%202.0-5fd0e6" alt="Apache 2.0 licence"></a>
  <a href="BUILDING.md"><img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri-5fd0e6" alt="Built with Rust and Tauri"></a>
  <img src="https://img.shields.io/badge/runs%20on-Linux-5b6b79" alt="Runs on Linux">
</p>

<p align="center">
  <a href="#quick-start"><b>Quick start</b></a> ·
  <a href="docs/guide.md"><b>How to use it</b></a> ·
  <a href="#what-it-can-do">What it can do</a> ·
  <a href="#where-it-stands">Where it stands</a> ·
  <a href="#guides">Guides</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

**Shannon is a desktop app for working with AI agents that run on your own computers.** Say what you want in plain words.
A model on your machine does the work: it reads your files, writes code, runs it, and shows you the result. You watch, you
answer its questions, and you decide what it may change. No account and no cloud are needed.

You can work with one agent, or give a whole team a job, each member on a computer and a model of its own.

<p align="center">
  <img src="docs/images/working.webp" width="100%" alt="A recording: someone types 'Fix the parser, then build the page'. The model runs the tests, finds the mistake and asks before it changes the file. After Allow, it builds the page, which appears in the preview.">
  <br>
  <sub>Ask, look at the change, allow it, see the result. The pictures on this page are of the real app, with made-up
  conversations and agents.</sub>
</p>

## Quick start

You need Linux, [Rust](https://rustup.rs) 1.88 or newer, [Node.js](https://nodejs.org) 20 or newer, and `git`.

**Just want to look around?** With only `git` and Node.js, you can open Shannon's interface in your browser, filled with
made-up conversations:

```sh
git clone https://github.com/salty-sec/shannon-v2.git
cd shannon-v2
npm install
npm run dev        # then open http://127.0.0.1:1420
```

**To use it for real, there are four steps.**

**1. Install [Betty](https://github.com/salty-sec/betty).** Betty is the program behind Shannon that runs the agents.

```sh
git clone https://github.com/salty-sec/betty.git
(cd betty && cargo install --path crates/betty --locked)
```

**2. Install Shannon.** On Debian and Ubuntu, get the system libraries it needs, build it, and install the package:

```sh
sudo apt install build-essential curl wget file libwebkit2gtk-4.1-dev libxdo-dev \
    libssl-dev libayatana-appindicator3-dev librsvg2-dev
cd shannon-v2      # cloned as above
npm install
npm run tauri build -- --bundles deb
sudo apt install ./src-tauri/target/release/bundle/deb/Shannon_0.1.0_amd64.deb
```

[BUILDING.md](BUILDING.md) has the steps for Fedora and Arch, and what to do when one fails.

**3. Start a model.** Any engine that Betty works with will do. With llama.cpp:

```sh
llama-server -m your-model.gguf --ctx-size 32768 --port 8080
```

[Betty's engine guide](https://github.com/salty-sec/betty/blob/main/docs/engines.md) has the commands for Ollama, vLLM,
Strata and others, and helps you to choose a model.

**4. Open Shannon** from your applications menu. Your model is on the home screen, marked **running**. Pick a folder, type
what you want, and press Enter. **Explain this project** is a good first thing to try, because the model only has to look.

[Using Shannon](docs/guide.md) takes it from there, one step at a time.

## What it can do

<table>
  <tr>
    <td width="50%"><img src="docs/images/ask-close.webp" alt="The model wants to change one line. Shannon shows the old and the new line, with the buttons Allow, Allow from now on, and Deny."></td>
    <td width="50%"><img src="docs/images/swarm-close.webp" alt="Three agents, each with its computer, model and memory, above their shared task list, files and message board."></td>
  </tr>
  <tr>
    <td valign="top"><b>You see a change before it happens.</b> Allow it, or say what to do instead.</td>
    <td valign="top"><b>A swarm shares one task list and one message board.</b> You can read along and write to anyone.</td>
  </tr>
</table>

- **Show the work.** You see the model's words and thinking as they appear, every command with its output, every edit
  with the old and new lines, its to-do list, and how full its memory is.
- **Keep your folder yours.** A conversation can work in [a git worktree of its own](docs/guide.md#work-with-git), and you
  bring the work in with one button when you like it.
- **Go back.** Return to before any of your messages, and [the files go back too](docs/guide.md#going-back), also what
  commands changed. What you changed yourself is left alone.
- **Preview what it builds.** Web pages open beside the conversation while the model works on them.
- **Use all your computers.** Work on this one or on any other you reach over SSH. Each has its own files and models, and
  all your conversations are in one list.
- **Run a team.** In a [swarm](docs/swarm.md), one agent splits up the work and the others each take a part. When a model
  crashes or a computer drops off the network, Shannon brings that agent back where it was.
- **Give them more tools.** Pick from the public registry of MCP servers, such as a browser, a database or a service you
  use, and [add one with a few clicks](docs/guide.md#more-tools).
- **Look after your models.** Say once how a model is started, and Shannon [starts it when it's
  needed](docs/servers.md), stops it to free its memory, and restarts it after a crash. Computers don't go to sleep while
  their agents work.
- **Listen.** Press the microphone and [talk instead of typing](docs/voice.md). Your own speech server writes it down.
- **Come along.** An [Android app](docs/phone.md) shows what your agents are doing, and lets you answer them from the sofa.
- **Look the way you like.** Five palettes, light and dark, real glass on desktops that can do it, and six companions to
  keep you company.

<p align="center">
  <img src="docs/images/looks.webp" width="100%" alt="Six looks: Aurora, Cyberpunk and Dusk in dark, Aurora, Signal and Slate in light. A different companion stands on each.">
</p>

## You stay in charge

- **Nothing leaves your computers unless you send it.** Shannon has no account, no telemetry and no servers of ours. It
  talks to your own model servers, and to your own computers over SSH. If you choose a cloud model in Betty, your requests
  go to that provider, and only then. The page for adding tools reads a public list while it is open, and a tool you add
  may send what an agent gives it to the service it is for.
- **Edits wait for your yes**, until you say otherwise. You choose how much the model may do without asking, from "plan
  first" to "full access".
- **Commands run in a sandbox**, which Betty builds. They can write only in your project and the temporary folder, and have
  no network. [Betty's guide](https://github.com/salty-sec/betty/blob/main/docs/permissions-and-sandbox.md) says exactly
  what is protected and what isn't.
- **Agents in a swarm don't ask** before they edit files or run commands, so that they can work while you are away. Each
  one's commands are held to its own folder by the same sandbox.
- **The phone link is off** until you turn it on, and answers only your own network or VPN.

No sandbox is perfect. Read what you approve, and use a throwaway machine for code you don't trust.

## How it fits together

<p align="center">
  <img src="docs/images/how-it-fits.svg" width="100%" alt="You use Shannon, the window where you see what happens and decide. Shannon talks to Betty on your computer, which runs the agent, keeps its commands in a sandbox and asks you when it needs your yes. Betty talks to your model, in llama.cpp, Ollama, vLLM or another server. Over SSH, Shannon can also talk to Betty on another of your computers, with that computer's files and its own model. Your phone reaches Shannon over your own network or VPN.">
</p>

Shannon is only the window. Everything an agent does goes through [Betty](https://github.com/salty-sec/betty), a separate
open source program that also works on its own in a terminal. The app is built on [Tauri](https://tauri.app): a Rust program
that shows its interface in the web view your system already has, so there is no whole browser packed inside and more of
your computer is left for the model.

## Guides

| To | Read |
| --- | --- |
| Learn the app, from the first start to the last shortcut | [Using Shannon](docs/guide.md) |
| Have Shannon start, stop and restart your models | [Model servers](docs/servers.md) |
| Put a team of agents to work | [Swarms](docs/swarm.md) |
| Talk instead of typing | [Voice input](docs/voice.md) |
| Follow along on your phone | [Shannon on your phone](docs/phone.md) |
| Build it, run its tests, or fix a step that fails | [BUILDING.md](BUILDING.md) |
| Understand or change the code | [AGENTS.md](AGENTS.md), [the plan](docs/SPEC.md), [the phone link's messages](docs/phone-protocol.md) |

The first three are in the app too: press Ctrl+K and choose **Guide**.

## Where it stands

Shannon is young. Its first line was written in December 2026, it is version 0.1.0, and details still change. It already
does real work for its maintainer, swarms across several computers included. What to know before you rely on it:

- **Linux only for now.** A Mac version may come later. Windows isn't planned.
- **You build it yourself.** There are no ready-made downloads yet.
- **It is tried on KDE Plasma.** Other desktops should work, without the blurred glass, but nobody has checked. If you use
  one, [your report is one of the most useful things you can send](CONTRIBUTING.md#ways-to-help).
- **You can allow or deny a change, but not half of one.** Picking single lines out of an edit isn't possible yet.
- **The phone app is for Android 11 and newer**, was made for one size of phone, and has to be built or fetched from this
  repository's test runs. There is none for iPhones.
- **Screen readers haven't been tried** with the desktop app.

The repository is called `shannon-v2` because there was an earlier app of the same name. This one is a new program, not an
update of it.

## Contributing

Bug reports, a word on how it runs on your desktop, better explanations and code are all welcome. **You may use AI tools,
as long as you say so.** [CONTRIBUTING.md](CONTRIBUTING.md) has the few rules there are. Found a security problem? Please
report it privately, as [SECURITY.md](SECURITY.md) describes.

## The name

Shannon is named after Claude Shannon, the mathematician who worked out what information is and how to measure it.

The game in the picture at the top is his. To find out how predictable English is, he had someone guess a text they had
never seen, one letter at a time, and wrote under each letter how many guesses it took. He described it in 1951, in [*Prediction and
Entropy of Printed
English*](https://www.nokia.com/bell-labs/publications-and-media/publications/prediction-and-entropy-of-printed-english/).
The start of a word is the hardest, and then it gets easier, as the numbers in the picture show.

Guessing what comes next, from everything that came before, is also what a language model does. So the companions are
playing the game that every model in this app plays, all day long.

Betty is named after Betty Shannon, a mathematician at Bell Labs, who worked alongside him.

## Licence

Shannon is under the [Apache License 2.0](LICENSE). Use it for anything, commercial products included. In return, the
credit stays with the code: if you pass on Shannon, or something made from its code, include the licence and what the
[NOTICE](NOTICE) file says about where it came from, and mark the files that you changed.

If you build something on Shannon, a visible credit with a link to this page is appreciated too.
