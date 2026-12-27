# Swarms

A swarm is a small team of agents that work on one task together, each on a computer of your choosing with its own
model. One is the **coordinator**: it takes your task, splits it into pieces, hands them to the **workers**, checks
what comes back and puts it together. They talk through a **message board** that Shannon hosts while the swarm runs.

## Setting one up

![Three agents being set up, each with its name, role, computer, model and folder](images/setup.webp)

Open **Swarm** in the sidebar. Each card is one agent:

- **Name**: what you and the others call it, such as "Ada". Shannon suggests the computer's name; press the pencil to give
  it another.
- **Role**: exactly one coordinator; the rest are workers.
- **Computer**: empty for this computer, or an SSH destination such as `me@workstation` or a name from
  `~/.ssh/config`. Betty must be installed there (on the `PATH`, in `~/.local/bin` or in `~/.cargo/bin`).
- **Model**: one of Betty's profiles on that computer. Under it you see how the model is doing: **Running**, **Will
  start** (it is off, and Shannon starts it with the team), or **Off** with a **Set up** button, when nobody has said how
  it is started yet.
- **Work folder**: where the agent works on its computer. It is made if it doesn't exist.

Shannon keeps the last swarm you set up in `~/.config/shannon-v2/swarm.json`.

## Starting

Send the task, and everything that is needed starts with it: each agent, and each model that is off
([Model servers](servers.md)). If other models are running where those have to go, Shannon asks once whether to stop them
first. The agents start side by side, and one with a big model to load simply joins later. What the others tell it
meanwhile waits for it.

Nobody has to be there for the rest to begin:

- **A model that Shannon can't start.** Start it yourself whenever you like. Its agent joins as soon as it answers.
- **A computer that can't be reached.** Shannon keeps trying, and the agent joins when the computer is there.

The models stay running when you stop the swarm, ready for the next one. Stop them from Home when you want their memory
back.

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
SSH connection (a new one each time it connects, open only on that computer itself), so nothing is opened to your
network. Each agent's board address carries a secret of its own, so one
agent can't speak as another. Shannon keeps one SSH connection per computer and uses it for everything it
does there. If the computer asks for a password, your desktop's password prompt asks you for it once, however many
agents start at the same moment. The connection stays open while Shannon does, and closes ten minutes after.

Agents run with Betty's `--yes`: they don't stop to ask before changing files, but their commands still run inside
Betty's sandbox, which lets them write only in their work folder and gives them no network. What they do have is a
`localhost` of their own: a server an agent starts to try its work is there for that agent and nobody else.

## The shared task list

Agents are not equally fast: one model writes ten times as quickly as another, or gets the shorter piece. So that nobody
sits waiting, the team shares one list of tasks. The coordinator gives every worker a first task and puts the rest on
the list as **open**. Whoever is free takes one of those.

- **Taking a task.** An open task belongs to nobody. An agent takes it with `board_take`, and from then on it stays on
  the list with that agent's name. Two agents can't take the same one, and a worker has one task at a time.
- **Being pointed to work.** An agent that marks a task done is told in the same answer which tasks are open, and can go
  straight on. One that is free when new work comes up is woken with a list of it. It is asked about each task once and
  may leave it, if it can't do that kind of work. The coordinator isn't asked, but may take a task too.
- **Passing a task on.** The coordinator can give a task that is on the list to somebody else, say more about it, or change
  what it waits for and which files it makes. Everyone it concerns is told: whoever had it stops, and whoever has it now
  gets all of it, with what was last said about it. So nothing has to be put on the list a second time, and a second task
  with the same title is refused.
- **Sending work back.** When something that is done doesn't work, the coordinator sets its task back to doing and says
  what is wrong. Whoever made it is told, and goes on with it.
- **Whose task it is.** An agent can move its own tasks and those it gave out, and the coordinator can move all of them.
  One that goes by the wrong number changes nothing, and is told which task is its own.
- **What comes first.** A task can wait for others (`after`). It can't start before those are done, and then it goes to
  whoever has it, with what the tasks before it left, or is offered to whoever is free. The coordinator is asked to have a
  task wait only when it can't be begun without the others: a program and its tests can be written side by side, and only
  running the tests has to wait. It is told when somebody has nothing to do because of it.
- **Files.** A task can say which board files it makes or changes (`files`). An agent that marks it done while one of them
  is missing is asked for it first. There can be a reason, such as a file that is too big for the board. So it is asked
  once: when it says done again, the task is done, and the coordinator is told which file isn't there.
- **Two at one file.** While somebody is at work on a file, no open task that changes the same file can be taken,
  because the two would have to be brought together afterwards. A task given to somebody by name isn't held back, but
  whoever gives it out is told of the clash.
- **Nobody wipes out what they haven't seen.** An agent can't replace a file on the board that somebody else has put
  there since it last had it. It is told to fetch that one, compare the two, and put on the board what is right. This is
  for two that fix the same mistake at the same time, and for one that sends its file before it has read that its task
  is somebody else's now.
- **What is done isn't given out again unawares.** A slow coordinator can think about a task for minutes while somebody
  finishes it. If it then gives that task to somebody else, or takes it off the list, the board changes nothing and tells
  it that the task is done. When it asks once more, it is done as it says.
- **Waiting.** An agent that looks at the board while all it can do is wait for the others is told that it can end its
  turn, and that it is woken when something comes for it. A small model would go on looking otherwise.
- **When the list runs dry.** The coordinator hears it when an agent is free and no open task can start, and when the
  last task is done. If somebody much slower has been at a task for a few minutes by then, it hears that too, and can
  pass that task on. If work stops while tasks are left, because nobody took them or something is in the way, the board
  tells the coordinator after twenty seconds what is left.

Shannon measures how fast each agent writes and how long a step of its work takes. The coordinator sees both and gives
out work by them. It counts itself as well: when it is the quickest by far, it is reminded that the biggest piece is done
soonest if it writes that itself, provided it is as good at it as the others. How good a model is, Shannon can't measure,
and the quickest one is often the smallest. So tell the coordinator who is good at what, or what it should leave to the
others: that counts for more than speed. The numbers are kept for the next team in
`~/.local/state/shannon-v2/swarm/speeds.json`.

You can change the list as well. The **+** above it adds a task, for one agent or for whoever is free. Click a task to
read all of it. There you can **put it back on the list**, so that somebody else can take it, or say that it is **not
needed**. Whoever was working on it is told to stop.

## When a message is read

An agent that is free reads a message at once. One that is at work reads it **between two steps**: as soon as the reply it
is writing, or the tool it is running, is done. Its work isn't interrupted, and it doesn't have to finish first. So you, or
the coordinator, can say "stop checking and hand over what you have" to an agent that has been at something for an hour,
and it hears that within a step.

A message on the board says **not read yet** until the agent it is for has been given it. The agents are told as well: the
answer to `board_post` says when the other one will read what was sent.

- A message is given to an agent once. What it has read with `board_read` isn't sent again after its turn, when it would
  look like the latest word. Its open tasks, a question somebody waits on, and what you wrote are the exceptions; those
  come marked as read before.
- One that had to wait for more than five minutes, because its agent was down, says how old it is.
- When an agent's context fills up and is summarised, the request it works on and what it was told since stay word for
  word. Tasks it was given earlier and still has are told again, and so are the last messages from before when it is
  carrying on after its turn was cut off.

This needs a Betty from 24 December 2026 or later on the agent's computer. With an older one, a message waits until the
agent's turn ends. **Stop its turn**, in the menu of its card, has it read what waits right away.

A turn has an end: Betty stops one after a hundred steps, counted from the last message. The agent is then told to hand
over first what can be used, and goes on by itself, twice at most. The coordinator hears of it each time, and about the
coordinator you do.

## Checking web pages

An agent can look at the pages it makes: Betty has tools that open a page, take a picture of it, report its errors, and
click and type in it. They need a browser on the agent's computer, which can be Firefox or one of the Chromium family.
Betty finds it by itself and runs it out of sight, with a profile of its own, so your own browser isn't touched.

Where Betty finds none, the agent's card says **can't open web pages**, and the coordinator is told as well, so that it
gives such checks to somebody else. To change it, install Firefox or Chromium on that computer the way its system offers
it, then start the swarm again. If a browser is installed and the card still says so, that computer's Betty may be an
older one that knew only the Chromium family: update it.

Agents put their work on the board as soon as it can be used, and check it afterwards. When something couldn't be
checked, the report says so.

## The board's tools

Each agent has these tools for the board, on top of all of Betty's own:

| Tool | What it does |
| --- | --- |
| `board_post` | Send a message to one agent, to everyone, or to the person watching. |
| `board_assign` | Put one piece of work on the shared task list: for an agent, which is woken with it, or open for whoever is free. It can wait for other tasks (`after`) and name the files it changes (`files`). |
| `board_change` | Change a task that is on the list: give it to somebody else, say more about it, or change what it waits for or which files it makes. |
| `board_take` | Take an open task from the list. |
| `board_task` | Move one of its own tasks on, or one it gave out: doing, done or blocked, with a short note, back on the list (`open`), or not needed (`dropped`). Whoever gave it out, and the coordinator, are told when it is done or blocked. |
| `board_tasks` | The shared task list, or all about one task. |
| `board_read` | Read the messages sent to it, to everyone, and by it. |
| `board_agents` | Who is on the board: role, computer, model, status, how fast each one writes, how full its context is, and when it was last heard from. |
| `board_watch` | What one agent has been doing lately: its tool calls, replies and errors. |
| `board_put_file`, `board_get_file`, `board_files` | Hand files to each other; agents can't see each other's folders. Any kind of file goes, up to 32 MB: code, pictures, sound, archives. It moves from folder to board to folder as it is, byte for byte (`path`, `save_as`), so no model has to write it out again or make room for it in its context. |

A file on the board opens with a click: text and pages as before, pictures and sound in a small player. **Save…** puts a
copy wherever you choose on your own computer.

## Computers stay awake while agents work

A desktop puts a computer to sleep when nobody has touched it for a while, and doesn't count a model at work. Sleep in
the middle of an answer cuts it off, and an agent on another computer loses its connection when either end sleeps.

So while anyone in the team works, Shannon asks every computer of the team, this one included, not to go to sleep by
itself. Two minutes after the last turn has ended, they may again. The same goes for a conversation outside a swarm,
with the computer it works on and this one. Only the automatic sleep is held off:

- The screen still goes dark and locks as you have set it.
- Closing a laptop's lid, choosing Sleep, and an almost empty battery work as always.
- No setting is changed, and nothing stays behind: when Shannon closes, or its connection to a computer breaks, that
  computer is back to its own rules within three minutes.

**Settings, Computers and models** shows which computers are being kept awake, and has the switch for it. There is
nothing to install: Shannon asks through `systemd-inhibit`, which nearly every Linux system has, and needs no password for
it. It has been tried on KDE Plasma. GNOME is asked in its own way as well (`gnome-session-inhibit`), which hasn't been tried
on a real GNOME desktop yet. A computer that can't be asked is named in a message, with the reason; then change its own
setting for automatic sleep before a long piece of work.

## When an agent goes down

Models crash, computers fall asleep, networks drop. Shannon brings an agent back by itself where it can, with its whole
conversation, and it carries on where it was cut off. On its card you see that it is **coming back**, what is being done
about it, and for how long.

| What happened | What Shannon does |
| --- | --- |
| **Its model server crashed.** | Starts the server again and repeats the request that was cut off. |
| **Its model server is off** and Shannon can't start it: nobody said how, it doesn't start, or you stopped it. | Looks every 15 seconds whether the server answers. When it does, whoever started it, the agent goes on. |
| **Its computer can't be reached**: asleep, switched off, or the network is down. | Keeps trying for as long as the swarm runs: every few seconds at first, then every minute. When the computer is back, the agent is started there again with the conversation it had. |
| **Its Betty ended.** | Starts it again with the same conversation. |
| **Its answer broke off** with an error, though its model server is there. | Waits a few seconds and has it carry on. A request that the server turned down isn't sent again, unless it only said to try later (too many requests, say). |
| **It stalled**: nothing came from it for a while in the middle of a turn, and neither a running tool nor a long read explains it. | Tells the coordinator. A slow model may still finish, so ending the turn is left to you. |

A hiccup that mends itself doesn't disturb the team. When somebody has to go without the agent, the board tells the
coordinator, with the tasks that agent had, so it can do them itself or give them to somebody else. It hears again when
the agent is back and which task it carries on with, so that nothing is done twice. If the coordinator itself goes down,
the word comes to you.

**What you can do.** The card of an agent that is down, in trouble or stalled has a button, and a click on the card shows
the whole reason:

- **Try again** starts whatever isn't running: the model server, the connection, or Betty.
- **Sign in** appears when its computer wants a password. Shannon doesn't put a password prompt on your screen by
  itself to bring an agent back.
- **Set up starting** appears when nobody has said how its model server is started.
- **Get it going** ends the turn a stalled agent is stuck in, starts its model server afresh if that no longer answers, and
  has the agent carry on.

There is an end to trying, because the work itself may be what brings a server down: a conversation too big for the
computer's memory, for example. A request that crashed the server three times isn't sent again, and an agent that was
brought back three times without finishing a turn waits for you. A smaller context or another model helps then.

How long an agent may be quiet before it counts as stalled is set when you put the team together (five minutes to begin
with). A model that thinks for a long time still streams its thinking, so a slow agent is not a stalled one, and neither is
one whose model is still loading. Time spent in a tool doesn't count, because Betty itself ends a tool that takes too
long. Before a model's first word, Shannon adds the time it needs to read the conversation, going by how fast its server
has been reading.

## Questions

An agent's question (Betty's `ask_user` tool) goes to whoever it reports to: a worker's to the coordinator, the
coordinator's to you. It appears on the board, and the next message back to that agent from whoever was asked is
taken as the answer.

## Watching

![A swarm at work: the agents at the top, then their tasks, their files and the message board](images/swarm.webp)

- **Agents.** Each has a card with its status, its computer and model, a ring showing how full its context is, its
  reading and writing speeds, the task it is on and what it is doing right now. Click a card to open that agent's whole
  conversation beside the board, with its own task list and what fills its context.
- **Tasks.** The team's shared list: what is under way, open, waiting, blocked and done, who has each task and for how
  long, and what an open one waits for. You can add tasks and take them away.
- **Message board.** Every message, with tasks given out, questions and the board's health notes marked. You can write
  to any agent, or to everyone.
- **Files.** What the agents have handed each other; click one to read, look at or play it, or to save a copy.
