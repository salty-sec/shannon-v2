# Swarms

A swarm is a small team of agents that work on one task together, each on a computer of your choosing with its own
model. One is the **coordinator**: it takes your task, splits it into pieces, hands them to the **workers**, checks
what comes back and puts it together. They talk through a **message board** that Shannon hosts while the swarm runs.

## Setting one up

Open **Swarm** in the sidebar. Each card is one agent:

- **Name**: what you and the others call it, such as "Ada". Shannon suggests the computer's name; press the pencil to give
  it another.
- **Role**: exactly one coordinator; the rest are workers.
- **Computer**: empty for this computer, or an SSH destination such as `me@workstation` or a name from
  `~/.ssh/config`. Betty must be installed there (on the `PATH`, or in `~/.local/bin`).
- **Model profile**: one of Betty's profiles on that computer. The list comes from `betty profiles --json` there, so the
  model server it names must be running on that computer, or the profile must be able to start it.
- **Work folder**: where the agent works on its computer. It is made if it doesn't exist.

Shannon keeps the last swarm you set up in `~/.config/shannon-v2/swarm.json`. If an agent's model isn't running, Shannon
says so before the swarm starts, with a button to start it if its profile says how (`docs/servers.md`).

## Names

You can rename an agent while the swarm runs: press the pencil on its card, or right-click the card. Its earlier messages
and tasks take the new name too. The other agents are told with the next message each of them gets, so a rename wakes
nobody, and a message to the old name still arrives.

The agents call you by the name in **Settings, You and your voice**. Without one, you are "person" on the board. You can
change that while a swarm runs as well.

## How the agents reach each other

Shannon starts every agent itself: Betty on this computer, or Betty over SSH on another one. Each agent gets the
board as an MCP server, through a settings file Shannon writes for it (`betty ask --settings`), and its role as a few
lines added to its prompt (`betty ask --append-prompt`). Nothing in your own Betty settings changes.

The board listens only on `127.0.0.1`. An agent on another computer reaches it through a port forwarded back over its
SSH connection, so nothing is opened to your network. Each agent's board address carries a secret of its own, so one
agent can't speak as another. Shannon keeps one SSH connection per computer and uses it for everything it
does there. If the computer asks for a password, your desktop's password prompt asks you for it once, however many
agents start at the same moment. The connection stays open while Shannon does, and closes ten minutes after.

Agents run with Betty's `--yes`: they don't stop to ask before changing files, but their commands still run inside
Betty's sandbox, which lets them write only in their work folder and gives them no network.

## The board's tools

Each agent has these tools for the board, on top of all of Betty's own:

| Tool | What it does |
| --- | --- |
| `board_post` | Send a message to one agent, to everyone, or to the person watching. |
| `board_assign` | Give an agent (or itself) one piece of work. It goes on the shared task list and wakes that agent. |
| `board_task` | Move a task on: doing, done or blocked, with a short note. Whoever gave it out is told when it is done or blocked. |
| `board_tasks` | The shared task list. |
| `board_read` | Read the messages sent to it, to everyone, and by it. |
| `board_agents` | Who is on the board: role, computer, model, status, how full each one's context is, and when it was last heard from. |
| `board_watch` | What one agent has been doing lately: its tool calls, replies and errors. |
| `board_put_file`, `board_get_file`, `board_files` | Hand files to each other; agents can't see each other's folders. Any kind of file goes, up to 32 MB: code, pictures, sound, archives. It moves from folder to board to folder as it is, byte for byte (`path`, `save_as`), so no model has to write it out again or make room for it in its context. |

A file on the board opens with a click: text and pages as before, pictures and sound in a small player. **Save…** puts a
copy wherever you choose on your own computer.

## When an agent goes down

Shannon sees every event from every agent, so it knows how each one is doing:

- **down**: its Betty process ended (it crashed, or its SSH connection dropped);
- **stalled**: nothing from it for a while in the middle of a turn (five minutes by default; set it when you set the
  swarm up). A model that thinks for a long time still streams its thinking, so a slow agent is not a stalled one;
- **error**: its model server isn't answering.

When one of these happens, the board posts a note to the coordinator saying so and not to wait for it, and the
coordinator is woken to deal with it (do the piece itself, or give it to another worker). If the coordinator itself
goes down, the note goes to you. When a stalled agent starts working again, the board says that too.

## Questions

An agent's question (Betty's `ask_user` tool) goes to whoever it reports to: a worker's to the coordinator, the
coordinator's to you. It appears on the board, and the next message back to that agent from whoever was asked is
taken as the answer.

## Watching

- **Agents.** Each has a card with its status, its computer and model, a ring showing how full its context is, its
  reading and writing speeds, the task it is on and what it is doing right now. Click a card to open that agent's whole
  conversation beside the board, with its own task list and what fills its context.
- **Tasks.** The team's shared list: what is under way, waiting, blocked and done, who has each task and for how long.
- **Message board.** Every message, with tasks given out, questions and the board's health notes marked. You can write
  to any agent, or to everyone.
- **Files.** What the agents have handed each other; click one to read, look at or play it, or to save a copy.
