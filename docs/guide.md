# Using Shannon

This guide takes you from nothing to your first piece of work, and then through the rest of the app. The same text is in
Shannon itself: press Ctrl+K and choose **Guide**.

## How it fits together

Three programs work together, and it helps to know which does what:

- **A model server** runs the model: llama.cpp, Ollama, vLLM, Strata, Basalt or another. It turns text into more text,
  and that is all it does.
- **Betty** gives the model hands. It runs the model's commands, reads and edits files for it, keeps it in a sandbox, and
  asks before anything that matters.
- **Shannon** is the window. You see what Betty and the model are doing, answer their questions, and decide.

All three can run on one computer. They can also be spread out: Shannon on your laptop, and Betty with a big model on
the workstation under your desk.

## Install Betty and Shannon

You need Linux, [Rust](https://rustup.rs) 1.88 or newer, [Node.js](https://nodejs.org) 20 or newer, and `git`.

**Betty** comes first, because Shannon can't do anything without it:

```sh
git clone https://github.com/salty-sec/betty.git
cd betty
cargo install --path crates/betty --locked
```

This puts a program called `betty` in `~/.cargo/bin`, where Shannon finds it.
[Betty's own page](https://github.com/salty-sec/betty#quick-start) says more, and what to do when a step fails.

**Shannon** also needs a few system libraries. On Debian and Ubuntu:

```sh
sudo apt install build-essential curl wget file libwebkit2gtk-4.1-dev libxdo-dev \
    libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

Then build it and install the package that comes out:

```sh
git clone https://github.com/salty-sec/shannon-v2.git
cd shannon-v2
npm install
npm run tauri build -- --bundles deb
sudo apt install ./src-tauri/target/release/bundle/deb/Shannon_0.1.0_amd64.deb
```

The build takes some minutes the first time. Shannon is then in your applications menu.
[BUILDING.md](../BUILDING.md) has the libraries for Fedora and Arch, and other ways to run it.

## Give it a model

Start a model server on this computer. With llama.cpp, for example:

```sh
llama-server -m your-model.gguf --ctx-size 32768 --port 8080
```

Within half a minute its name shows up on Shannon's home screen, marked **running**. Betty knows the usual addresses of
the common engines, so nothing has to be set up. Several engines use the same address by default, which is why you may
see more than one name for the same server; pick the one that says what you started.

Which model? One that was trained to use tools, with room for at least 32,000 tokens of context.
[Betty's engine guide](https://github.com/salty-sec/betty/blob/main/docs/engines.md) has the exact commands for each
engine, and advice on choosing a model for your computer.

**Give your model its own name.** Sooner or later you'll want Shannon to know how big your model's context really is,
and to start its server for you. Put a small file in `~/.config/betty/profiles/`, for example `my-model.toml`:

```toml
name = "My model"
api = "chat"
base_url = "http://127.0.0.1:8080/v1"
context = 65536

[server]
health = "/health"
start = "llama-server -m ~/models/my-model.gguf --ctx-size 65536 --port 8080"
```

It appears on the home screen with a **Start** button. [Model servers](servers.md) explains the rest.

## Your first conversation

![Home: a message box, with the computer, folder, model and permissions under it, and your computers below](images/home.webp)

On the home screen, type what you want done. Under the message box you choose:

| | |
| --- | --- |
| **The computer** | Where the work happens: this one, or another you have added. |
| **The folder** | The project to work in. The model can read elsewhere, but its commands can only write here. |
| **Where its changes go** | For a folder in a git repository: into the folder itself, or into [a worktree of its own](#work-with-git). |
| **The model** | Any that Betty knows on that computer. |
| **What it may do** | How much it may do without asking you (see [Deciding what it may do](#deciding-what-it-may-do)). |
| **How hard it thinks** | Only for models with levels of effort. |

Press Enter, and the conversation opens. The model's words appear as it writes them, and each thing it does gets a line:
the command it ran and what came out, the file it read, the edit it made with the old and new text. Click a line to open
it.

You don't have to wait for it to finish. Type while it works, and your message goes along when its turn ends. **Esc** or
the stop button ends the turn at once.

Good things to try first are the four buttons under the message box, such as **Explain this project**. For that one
the model only has to look.

## Deciding what it may do

![A conversation that waits: the model wants to change a line, and Shannon shows the change with Allow and Deny](images/ask.webp)

By default the model has to ask before it changes a file, and you see the change first:

- **Allow** lets this one through.
- **Allow from now on** also allows others like it, for the rest of this conversation. Point at the button to read exactly
  what that covers.
- **Deny** stops it. If you write why, or what to do instead, the model reads that and tries another way.

The button under the message box says how much it may do without asking. You can change it at any time:

| | |
| --- | --- |
| **Ask before changes** | Each change to a file waits for you. Commands run by themselves, boxed in by the sandbox. Start here. |
| **Accept edits** | Edits inside the project go ahead as well. |
| **Plan first** | It reads and thinks, then shows you a plan. Nothing changes until you press **Go ahead**. |
| **Full access** | No questions, and no sandbox. Only for work where nothing can go wrong. |

Commands don't ask, because they run in Betty's sandbox: they can write only in the project's folder and the temporary
folder, and have no network. Where the sandbox can't work, and for a command that has to run outside it, Betty asks you
first. [Betty's page about it](https://github.com/salty-sec/betty/blob/main/docs/permissions-and-sandbox.md) says exactly
what is protected, and how to be asked about every command anyway.

## Going back

![A box that says what going back would do: one file goes back, a new one is removed, and one stays because its owner changed it](images/go-back.webp)

Didn't like how it went? Point at one of your messages and press the arrow beside it. Shannon shows what going back to
before that message would do, and changes nothing until you press **Go back**:

- **The files** become what they were, whether the model edited them or a command changed them. New ones are removed, and
  deleted ones come back. With **Only the conversation**, the files stay as they are now.
- **What you changed yourself is left alone.** The box names those files.
- **Some things can't be undone**, such as commits, files that git ignores, and what a command did outside the project's
  folder. The box says so when it matters. [Betty's page about it](https://github.com/salty-sec/betty/blob/main/docs/rewind.md)
  has the whole list.

Your message is back in the message box, so you can change it and send it again. **Take it back** undoes the going back,
until you send something.

![After going back, in the light theme: two files put back, one left as it is, and a button to take that back](images/went-back.webp)

This works in conversations that you closed, too. **Undo the last request**, under the **…** button at the top, is the same
for your latest message.

## The side panel

![A finished conversation, with the page the model built showing in the preview beside it](images/done.webp)

Ctrl+\ shows and hides the panel beside the conversation. It has four pages:

- **Tasks**: the model's own to-do list, with what it is on and what is done.
- **Context**: how full the model's memory is, and what fills it. When it gets full, Betty replaces the older part with a
  summary by itself. **Compact now** does that early.
- **Changes**: every file that changed, with the differences. In a git repository you also commit from here, and bring in
  the work of a conversation that has [its own worktree](#work-with-git).
- **Preview**: the web page it is building, live, also when it is built on another computer. You can type the address of
  a server you run, such as `localhost:3000`.

## Work with git

![A conversation in a worktree of its own: its branch in the header, and beside it the files it changed, its commit, and the button that brings the work in](images/worktree.webp)

When the folder is in a git repository, Shannon shows the branch at the top of the conversation, and the **Changes** page
shows what git sees. That includes what commands changed, and what you changed yourself.

**Working in your folder.** Say what changed in a line, and press **Commit**. Or ask the model to: it can commit, make a
branch, merge and push, and it asks you before each of those.

**A worktree of its own.** On the home screen, the button with the branch's name lets you choose **Its own worktree**. The
conversation then works in a copy of the project, on a new branch. Your folder stays as it is while it works, and several
conversations can work on one project without getting in each other's way.

- **Taking the work.** Look through **Changes** and press **Bring into main** (or whichever branch your folder is on).
  Shannon commits what isn't committed yet, and merges the branch into yours. You can go on talking and bring in more later.
- **When both sides changed the same lines**, nothing happens to your folder. Shannon lists the files, and **Ask it to
  settle them** has the model merge your branch into its own. Then press **Bring into main** again.
- **When you're done with it**, the **…** button beside it deletes the worktree and its branch. Shannon says first what
  would be lost. A worktree in which nothing is left to bring in is removed by itself when the conversation ends.

![Both sides changed the same line: the light theme, with the file named and a button that asks the model to settle it](images/conflict.webp)

Good to know:

- What you haven't committed isn't in the copy, and neither is what git ignores, such as installed packages. The menu
  says how many files that is. [Betty's page about git](https://github.com/salty-sec/betty/blob/main/docs/git.md) says how
  to have small things like a `.env` file copied along.
- With **Accept edits**, the model commits in its own worktree without asking, because nothing of yours changes. Anything
  else, such as pushing, still asks.
- It needs a Betty that has `betty worktree`, on each computer. With an older one, Shannon works as it did before.
- Conversations started from the phone work in the folder itself.

## More tools

![Settings, Tools: two servers that are already there, and below them the registry with a search box](images/tools.webp)

Your agents can read and change files and run commands. For more than that, there are thousands of small programs and
services that give a model extra tools: to use a browser, ask a database, or look something up in a service you pay for.
They all speak one open standard, MCP, so they are called MCP servers. Many of them are listed in a public place, the
[official MCP registry](https://registry.modelcontextprotocol.io), and you can add them from there:

1. Open **Settings**, then **Tools**. If you have more than one computer, choose the one that shall have the tools.
2. Type a word that would be in the name, such as `github`, or press one of the words below the box. The registry looks
   only at names, so try another word if nothing fits.
3. Click a server. You see who published it, what it will run or where it will send things, and boxes for what it needs,
   such as a key for the service.
4. Fill them in and press **Add**. Shannon tries it at once, and shows the tools it has, or what went wrong.

![A server's own page, in the light theme: what it needs, a warning to check it first, and the command it runs](images/tools-add.webp)

New conversations on that computer have the tools, and so do agents that join a swarm there. Conversations that are open
already keep what they started with. On the same page you can switch a server off, try it again, or remove it.

**Check a server before you add it.** Anybody can publish in the registry, and nobody checks what a server does. The
registry vouches only that the publisher owns the name: `io.github.someone/weather` comes from *someone* on GitHub, and
that says nothing about whether you can trust them. A server that runs on your computer runs as you, outside the sandbox.
One that is a service gets whatever a model sends to it. Look at its source, and prefer the one that the service's own
makers publish.

In a conversation, the model asks before it uses such a tool, unless the server says that the tool only reads. Agents in
a swarm don't stop to ask, so give a swarm's computers only tools that you'd let it use alone.

A few things that are good to know:

- **Keys** go into a file that only you can read, on the computer that uses them. Agents can't open it, except in
  full access, and Shannon never shows a key again. When you remove a server, its keys are deleted too.
- **Some servers can't be used yet**, and say why, such as those packed for other desktop apps and those that only speak
  an older version of the standard. A service that wants you to sign in on a web page can be added, but works only if it
  takes a key as well.
- **It stays at the version you looked at.** To change to a newer one, remove the server and add it again.
- **Many need a program to start them**: Node.js for some, `uv` for others, or Docker. The page says so when it is missing.
- **It needs a Betty that has `betty mcp add`**, on each computer. If a computer's Betty is older, the page tells you.
- **The registry is asked by Betty**, on the computer you chose, when you open this page. It gets the words you search
  for, and sees your internet address, as any web page does. [Betty's page about MCP](https://github.com/salty-sec/betty/blob/main/docs/mcp.md) says
  how to use another registry instead, how to add a server that isn't in any, and how to do all of this in a terminal.

## More computers

Shannon can work on any Linux computer that you reach over SSH.

1. Install Betty there, as above. Shannon itself isn't needed on it.
2. In Shannon, open **Settings**, then **Computers and models**.
3. Type a name for it and where it is, such as `you@workstation`, and press **Add**. A name from your `~/.ssh/config`
   works too.

If the computer asks for a password, your desktop's own password window asks you for it, once. Shannon never sees or
keeps it. With an SSH key you won't be asked at all.

The computer then shows up on the home screen with its models. Pick it under the message box, and the work happens
there: its files, its commands, its model. The conversations you had there are in the sidebar with the others.

## A team of agents

![A swarm at work: three agents at the top, their shared task list, the files they handed over, and the message board](images/swarm.webp)

For bigger work, open **Swarm** in the sidebar. You put a team together, each agent with a name, a computer and a model.
One of them is the coordinator. It takes your task, splits it up, hands out the parts and checks what comes back. Parts
that nobody has yet stay open on a shared list, and whoever is done early takes the next one. You watch them talk on a
message board, can write to any of them, and can add tasks of your own.

It works best when every agent has a model of its own, on its own computer. Agents that share one model server usually
have to take turns.

Agents in a swarm don't stop to ask you before they edit or run something. The sandbox still holds each one to its own
folder. [Swarms](swarm.md) explains everything, including what happens when a computer or a model goes down in the
middle.

## Talking instead of typing

Press the microphone in a message box, or Ctrl+M, and talk. Press Ctrl+M again, and what you said is written where your
cursor is; nothing is sent until you send it. It needs a speech-to-text server of yours, so your voice stays at home too.
[Voice input](voice.md) says how to set one up.

## On your phone

There is an Android app that shows what your agents are doing, and lets you answer them from the sofa, or from anywhere
through your own VPN. It is off until you turn it on. [Shannon on your phone](phone.md) explains how it connects, how to
install it and how it is kept safe.

## Making it yours

![Six looks: Aurora, Cyberpunk and Dusk in dark, Aurora, Signal and Slate in light, each with a different companion](images/looks.webp)

**Settings, Appearance** has five palettes, each with a dark and a light side. There you also choose how much of your
desktop shows through the glass, the size of the text, and whether things move. The six companions live there too: one
sits above the message box and shows whether the model is working or needs you.

Tell Shannon your name in **You and your voice**, and the models will use it.

## Shortcuts

| Press | To |
| --- | --- |
| Ctrl+K | Find a conversation or do almost anything by name |
| Ctrl+N | Start a new conversation |
| Ctrl+1 to Ctrl+9 | Go to an open conversation |
| Ctrl+0 | Go to the swarm |
| Ctrl+B | Show or hide the sidebar |
| Ctrl+\ | Show or hide the side panel |
| Ctrl+M | Talk instead of typing, and again when you're done |
| Ctrl+, | Open the settings |
| Esc | Stop the model |
| Shift+Enter | Start a new line |
| / | Use one of Betty's commands, at the start of a message |

## Where things are kept

Everything stays on your computers. Shannon sends nothing to us; there is no account and nothing is counted. The one place
it asks by itself is the registry on the **Tools** page, and only when you open that page. The tools you add there may
send things to the services they are for.

| What | Where |
| --- | --- |
| Shannon's settings and your team | `~/.config/shannon-v2/` |
| Your models | `~/.config/betty/profiles/`, on the computer that uses them |
| The tools you added | `~/.config/betty/settings.toml`, and their keys in `keys.toml` beside it, on the computer that uses them |
| Conversations | With Betty, on the computer where they took place |

## When something doesn't work

- **"Shannon can't find Betty here."** Betty isn't installed on that computer, or it is somewhere unusual. Shannon looks
  on the `PATH`, in `~/.local/bin` and in `~/.cargo/bin`. For this computer, `SHANNON_BETTY=/path/to/betty` names
  another place.
- **"No model yet"**, though one is running. Does it listen on the address Betty expects? `betty profiles` lists them.
  With another port or address, write a profile as shown in [Give it a model](#give-it-a-model).
- **The model answers, but never does anything.** It may not know how to use tools, or its server wasn't told to pass
  them on. `betty check -p YOUR-PROFILE` tests that and says what is missing.
- **It asks before every command.** Then the sandbox can't work on that computer. `betty sandbox` says why. On Ubuntu 24.04
  and later it is a system setting, and [Betty's build guide](https://github.com/salty-sec/betty/blob/main/BUILDING.md#step-7-check-the-sandbox)
  says which one.
- **A model server crashed or won't start.** [Model servers](servers.md#if-it-doesnt-work) has the usual reasons.
- **The window's background isn't see-through.** That needs a desktop that can blur what is behind a window. KDE Plasma
  can. Elsewhere Shannon keeps the background nearly solid, so that text stays easy to read.

Still stuck? [Open an issue](https://github.com/salty-sec/shannon-v2/issues) and say what you did, what you expected and
what happened. Look through what you paste for names and addresses first.
