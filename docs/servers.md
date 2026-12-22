# Starting and stopping model servers

Shannon can start and stop the servers your models run on, on this computer and on every computer you have added. It
does it through Betty: a model gets a **Start** or a **Stop** when its Betty profile says how.

## Telling Betty how

Add a `[server]` table to the model's profile (`~/.config/betty/profiles/NAME.toml`, on the computer the server runs on):

```toml
name = "Gemma 4 27B"
api = "chat"
base_url = "http://127.0.0.1:8080/v1"

[server]
start = "llama-server -m ~/models/gemma-4-27b.gguf --port 8080"
stop = ""                 # leave it out, and Betty ends what it started
health = "/health"        # where to look to see that it's ready
start_timeout = 600       # seconds a big model may take to load
```

`betty server start -p NAME` and `betty server stop -p NAME` do the same in a terminal. Betty's own `docs/models.md` has
every setting.

If `start` runs a script that leaves the server running behind it and then ends, have the script give the server a
session of its own (`setsid`, or a systemd service). Otherwise Betty takes the server for a leftover and ends it with the
script.

## Where the buttons are

- **Home**: beside each model under Your computers, and under the message box when the model you chose isn't running.
- **A conversation or a swarm agent** whose model has stopped: over its message box.
- **Setting up a swarm**: beside any agent whose model isn't running.
- **Settings, Computers and models**, and the command palette (Ctrl+K).

## What Shannon asks first

- **Starting a second model on a computer that has one running.** Two models often don't fit in memory together, so you
  choose: stop the first one, or run both.
- **Stopping a model that an open conversation or the swarm is using.** They can't go on without it.

When a server doesn't start, Shannon shows what Betty said, with the end of the server's log.
