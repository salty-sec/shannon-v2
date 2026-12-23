# Model servers

A model runs in a server: llama.cpp, Ollama, vLLM, or anything else that speaks one of the usual APIs. Shannon can start
that server when a model is needed, stop it to free its memory, and bring it back when it crashes. This works on this
computer and on every other one you have added, whatever the server is, because you say once how it is started.

## Setting it up

Wherever a model is **Off** and Shannon doesn't know how to start it, there is a **Set up** button. It asks for one thing:
what you would type in a terminal on that computer to start the server. For example:

| Server | To start it | To stop it |
| --- | --- | --- |
| llama.cpp | `llama-server -m ~/models/my-model.gguf --port 8080` | |
| Ollama | `ollama serve` | |
| vLLM | `vllm serve my-org/my-model --port 8000` | |
| A systemd service | `systemctl --user start my-model` | `systemctl --user stop my-model` |
| A container | `docker start my-model` | `docker stop my-model` |

The command that stops it is only for a server that goes on by itself, as a service or a container does. Anything else
is simply ended.

**Save and start** tries it at once. If the server doesn't come up, you see the end of what it wrote, and can change the
command there.

Betty, the engine under Shannon, keeps the commands in the model's profile, on the computer the server runs on. That is
an ordinary file you can edit too (`~/.config/betty/profiles/NAME.toml`), with a few more settings:

```toml
name = "My model"
api = "chat"
base_url = "http://127.0.0.1:8080/v1"

[server]
start = "llama-server -m ~/models/my-model.gguf --port 8080"
stop = ""                 # leave it out, and Betty ends what it started
health = "/health"        # where to look to see that it's ready
start_timeout = 600       # seconds a big model may take to load
restart = true            # start it again when it crashes
```

The same from a terminal: `betty server setup -p NAME --start "COMMAND"`, then `betty server start`, `stop`, `restart` or
`status`. Betty's own `docs/models.md` has every setting.

If your start command runs a script that leaves the server running behind it and then ends, have the script give the
server a session of its own (`setsid`, or a systemd service). Otherwise Betty takes the server for a leftover and ends it
with the script.

## When a server crashes

Betty notices when a request can't reach the server any more. It starts the server again, waits until the model is loaded,
and sends the request once more. The conversation goes on where it was, and says what happened in a line of its own.

- It does this for a server that Betty started: from Shannon, from a terminal, or for another conversation. When several
  need the same server at once, one of them starts it and the others wait.
- A server that **you** stopped stays stopped. Shannon doesn't undo what you did.
- A request that brings the server down three times isn't sent again: the request itself may be what crashes it (one too
  big for the computer's memory, for example). You get the error, with the end of the server's log.
- With `restart = false` in the profile, Betty leaves a crashed server alone.

What Betty can't start, it watches. If you start the server yourself, in a terminal or on that computer, Shannon finds it
within half a minute.

## Where the buttons are

- **Home**: beside each model under Your computers, and under the message box when the model you chose isn't running.
- **Setting up a swarm**: on the card of each agent whose model is off. Those that Shannon can start will start with the
  team, so there is nothing to press ([Swarms](swarm.md)).
- **A conversation** whose model has stopped: over its message box.
- **Settings, Computers and models**, and the command palette (Ctrl+K).

## What Shannon asks first

- **Starting a model on a computer that has another one running.** Two models often don't fit in memory together, so you
  choose: stop the first one, or run both. For a swarm you are asked once, for all of its computers.
- **Stopping a model that an open conversation or the swarm is using.** They can't go on without it.

## If it doesn't work

- **It didn't start.** The box shows what the server wrote last. The whole log is on the computer the server runs on;
  `betty server status -p NAME` says where.
- **It starts, but Shannon says it doesn't answer.** Check that `base_url` in the profile has the port the server listens
  on, and that `health` is a path the server answers. A model that takes longer than five minutes to load needs a
  `start_timeout` of more than the usual 300.
- **The command isn't found**, though it works in your terminal. Betty may have a shorter `PATH` than your terminal has,
  above all over SSH. Write the program's full path.
- **There is no Set up button.** The profile's address is on another computer than the profile itself. Add that computer
  to Shannon, with a profile there, and Shannon can look after the server.
