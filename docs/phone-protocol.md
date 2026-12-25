# The phone link's protocol

What the phone app and Shannon at home say to each other. It is version 1 (`protocol` in the `hello` below). Fields and
events may be added without changing the version, so ignore the ones you don't know; removing one, or changing what it
means, raises it. The server is `src-tauri/src/link.rs`, the phone's side `src-tauri/src/phone.rs`, and
`src-tauri/tests/link.rs` walks through all of it.

It is HTTP on port 4717. Requests from addresses that aren't private, or with an `Origin` header, get a 403.

| Request | What it does |
| --- | --- |
| `GET /` | `{"shannon": "0.1.0", "protocol": 1}`: enough to see that Shannon answers. No secret needed. |
| `POST /pair` | `{"code": "ABCD-2345", "name": "Pixel 9a"}` returns `{"secret", "computer"}`, or 403 and `{"error"}`. |
| `GET /live` | A WebSocket, below. |
| `GET /files/{id}` | A file from the outbox. |
| `GET /board/{name}` | A file on the swarm's board, whole, whatever kind it is. |

`/live` and `/files` need `Authorization: Bearer SECRET`, and answer 401 when Shannon doesn't know the secret.

## The WebSocket

Both sides send JSON objects as text. The phone asks with an `id`, a `method` and `params`; the answer has the same `id`
and either `ok` or `error` (words to show the person). Answers can come in another order than the questions.

What Shannon tells by itself has an `event`, a `payload` and a `seq`, a number that only goes up:

| Event | Payload |
| --- | --- |
| `hello` | First, without a `seq`: `protocol`, `shannon` (its version) and `computer` (its name). |
| `session` | A conversation in a line, whenever it changes (`Summary` in `hub.rs`); `{"id", "gone": true}` when it ended. |
| `betty-event` | `{"session", "event"}`: one of Betty's events (`docs/protocol.md` in Betty's repository), or `answered` when a question or plan was answered on some screen. |
| `swarm` | What the board says: `started` with a `snapshot`, `stopped`, `agent`, `message`, `task`, `file`, `activity`. A `message` comes again with the same `id` when an agent has read it (`read` lists who has). A `task` without an `owner` is open for whoever is free; `after` lists the tasks it waits for, `files` the board files it changes, and its `status` can also be `dropped`. An `agent`'s `pace` says how fast it `writes` (tokens a second) and how long a `step` takes (seconds), or is null. |
| `file` | An agent sent a file (`Sent` in `outbox.rs`). |
| `resync` | The phone fell behind and events were dropped: read everything again. |
| `forgotten` | The phone was removed from Shannon's list. The connection closes after it. |

| Method | Params | Answer |
| --- | --- | --- |
| `focus` | `session` (or null), `background` | What the phone is showing. `betty-event`s are sent only for that session. With `background` true, only what a notification could be about is sent: `session`, `file`, and the swarm's messages, start and stop. An `id` isn't needed. |
| `ping` | | Null: to see whether the connection still works |
| `state` | | `seq`, `sessions`, `swarm` (a snapshot or null), `files`, `last_session`, `saved_swarm`, `settings` (`you`, `companion`, `palette` and `machines`, as set on the computer) |
| `history` | `session` | `seq` and all of that session's `events` so far. Streamed words are joined, and each event has the time it came as `at`. A swarm's agent is `swarm:NAME`. |
| `profiles` | `host` | Betty's profiles there, each with `up`: whether its model server answers. A computer that would ask for a password counts as out of reach, since nobody may be sitting at it |
| `start_session` | `cwd`, `profile`, `mode`, `host` | The new session's id |
| `send` | `session`, `message` | Passes on one of the messages an app sends Betty: a request, approval, answer, plan, command or cancel |
| `stop_session` | `session` | |
| `swarm_start` | | Starts the swarm last set up on the computer; returns its snapshot |
| `swarm_stop` | | |
| `swarm_post` | `to`, `text` | |
| `swarm_file` | `name` | A board file's text, when it is text (`text` in the board's list says so) |
| `fetch` | `session`, `path` | Copies a file from the session's folder into the outbox; returns it, ready for `/files/{id}` |
| `file_remove` | `id` | |

To show a session without gaps or repeats: send `focus`, then `history`, keep the `betty-event`s that come meanwhile, and
when the history arrives apply those with a higher `seq` than it has. `state` works the same way for the rest.

Shannon sends a ping every 45 seconds, and either side takes 150 seconds of silence for a lost connection.
