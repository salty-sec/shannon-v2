#!/usr/bin/env python3
"""A stand-in for a model server and a speech server, for Shannon's self-test (tests/run.sh): no model, no waiting.

    standin.py PORT          serve until stopped
    standin.py PORT --stop   stop the one serving on PORT

It answers chat completions the way the self-test needs. Asked anything in a conversation, it says who it was told it is
working with. Woken as the coordinator of a swarm, it tells the person, on the board, what it read; when the message
says "for NAME: ...", it gives NAME that task, and when it says "fetch FILE", it saves that board file in its folder.
Woken with a task as a worker, it marks it done, first putting FILE on the board if the task is "hand over FILE", or
sending it to the person's phone if it is "send FILE". Told to
"crash once" it does, partway through its reply; to "break off once", it reports an error there and is well again; to "hang once", it says nothing any more; to "lose Betty once", it ends
the Betty that asked (one on the other computer); to "unplug once" or "lock once", it takes the other computer off the
network for a while, which wants a password after that if it was locked (tests/bin/ssh). Asked again, or told to carry on,
it does the task. Some work has no end of its own: "keep at it until told" goes on step by step until it is told to hand
it over, "work without end" until Betty ends the turn, and "tick for two minutes" is one long command that writes a line a
second in the file "ticks". "Keep this for later" it leaves as it is, and "fill up" fills its
context, after which it needs to be told what it still has. Told as the coordinator to "hand out: ...", it puts each piece
named there on the shared list: "write it > NAME" for that agent, the others open, "write it after 1 2" and "write it in
FILE" as they say. Told to "pass 3 on to NAME", it gives a task that is on the list to somebody else. A worker takes the
open pieces one after the other, except those called "leave ...", and is longer at those called "slow ...", unless it is
told to stop. It puts the file that a piece names on the board before it calls it done, but NAME doesn't when the piece is
called "what NAME forgets". POSTed a recording, it says how long it is and whether there was sound in it.

Asked for one of the pieces of work in WORK, it does them step by step with the tools named there, in a repository that
tests/run.sh makes for the git part.

It is an MCP registry as well (/v0.1/servers), with two servers: one that tests/bin/npx plays, and one nobody can use.
"""
import array
import json
import os
import re
import signal
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import unquote

port = int(sys.argv[1])
pid_file = os.path.join(tempfile.gettempdir(), f"shannon-standin-{port}.pid")


# Pieces of work for the git part: how the request begins, the calls to make, and what to say in the end.
WORK = {
    "Print the answer as JSON": (
        [
            ("bash", {"command": "sed -i 's/^    print(f\"{value:g} {a} = {answer:.3f} {b}\")$/    if \"--json\" in sys.argv:\\n        print(json.dumps({\"value\": answer, \"unit\": b}))\\n    else:\\n        print(f\"{value:g} {a} = {answer:.3f} {b}\")/; s/^import sys$/import json\\nimport sys/' convert.py && python3 convert.py 5 km mi --json"}),
            ("write", {"path": "test_convert.py", "content": 'import json\nimport subprocess\nimport sys\n\n\ndef run(*words):\n    return subprocess.run([sys.executable, "convert.py", *words], capture_output=True, text=True).stdout\n\n\ndef test_json():\n    said = json.loads(run("5", "km", "mi", "--json"))\n    assert said["unit"] == "mi"\n    assert abs(said["value"] - 3.107) < 0.001\n'}),
            ("git", {"command": "add -A && git commit -m 'Print the answer as JSON with --json'"}),
            ("bash", {"command": "printf '\\n`--json` prints the answer as JSON.\\n' >> README.md"}),
        ],
        "`convert.py` takes `--json` now, and a test checks what it prints. The README says so too.",
    ),
    "Show four decimals": ([("bash", {"command": "sed -i 's/answer:.3f/answer:.4f/' convert.py && python3 convert.py 5 km mi"})], "It shows four decimals now."),
    "Merge main into your branch": (
        [
            ("git", {"command": "merge main"}),
            ("bash", {"command": "python3 - << 'EOF'\nimport re\ntext = open('convert.py').read()\ntext = re.sub(r'<<<<<<<.*?\\n(.*?)=======\\n.*?>>>>>>>[^\\n]*\\n', lambda m: m[1].replace('.3f', '.4f'), text, flags=re.S)\nopen('convert.py', 'w').write(text)\nEOF\npython3 convert.py 5 km mi && python3 convert.py 5 km mi --json"}),
            ("git", {"command": "commit -a -m 'Merge main'"}),
        ],
        "Both are in: four decimals, and `--json`.",
    ),
}


def think(body):
    """What the "model" says next: (text, tool name, tool arguments)."""
    messages = body["messages"]
    text = lambda m: m["content"] if isinstance(m["content"], str) else "".join(p.get("text", "") for p in m["content"] or [])
    at = max(i for i, m in enumerate(messages) if m["role"] == "user")
    for begins, (calls, end) in WORK.items():
        if text(messages[at]).startswith(begins):
            made = sum(m["role"] == "tool" for m in messages[at:])
            return ("", *calls[made]) if made < len(calls) else (end, None, None)
    system = "\n".join(text(m) for m in messages if m["role"] in ("system", "developer"))
    last = messages[-1]
    tools = [t["function"]["name"] for t in body.get("tools") or []]
    tool = lambda name: next((t for t in tools if t.endswith(name)), None)
    task = lambda asked: re.search(r"\nTask (\d+):", asked)
    done = lambda asked, note: ("", tool("board_task"), {"id": int(task(asked)[1]), "status": "done", "note": note})
    user = next(t for m in reversed(messages) if m["role"] == "user" and not (t := text(m)).startswith("Your turn was ended"))
    said = "\n".join(text(m) for m in messages if m["role"] != "system")
    given = lambda: next(text(m) for m in reversed(messages) if m["role"] != "system" and task("\n" + text(m)))

    def finish(asked, note):
        """Its file goes on the board, and then the task is done."""
        file = re.search(r"these board files: ([^\s,]+)\.", asked)
        forgets = re.search(r"\nTask \d+: what (\w+) forgets", asked)
        if file and f"Put {file[1]} on the board" not in said and not (forgets and f"You are `{forgets[1]}`" in system):
            return "", tool("board_put_file"), {"name": file[1], "content": "made"}
        return done(asked, note)

    if "a worker on a small team" in system and (work := re.search(r"until told|without end|fill up", user)):
        enough = {"until told": "hand it over", "without end": "as many steps as one turn may", "fill up": "These tasks on the board are still yours"}[work[0]]
        steps = sum(m["role"] == "tool" for m in messages)
        if last["role"] == "tool" and text(last).startswith("Task "):
            return "That is done.", None, None
        if enough not in said:
            return "", tool("bash"), {"command": f"sleep {0 if work[0] == 'without end' else 4 if work[0] == 'until told' else 1}; echo step {steps + 1}"}
        return done("\n" + given(), f"Handed over, {enough!r} being said.")
    if "a worker on a small team" in system and "tick for two minutes" in user and last["role"] == "user":
        return "", tool("bash"), {"command": "for i in $(seq 120); do echo $i >> ticks; sleep 1; done"}
    out = "hand out: "
    if out in user and "a worker on a small team" not in system:
        pieces = user.split(out)[-1].split("\n")[0].split("; ")
        made = sum(m["role"] == "tool" for m in messages[at:])
        if made == len(pieces):
            return "Handed out.", None, None
        piece = re.match(r"(?P<title>.+?)(?: > (?P<to>\w+))?(?: after (?P<after>[\d ]+))?(?: in (?P<file>\S+))?$", pieces[made])
        new = {"title": piece["title"], "to": piece["to"], "after": [int(n) for n in (piece["after"] or "").split()], "files": [piece["file"]] if piece["file"] else []}
        return "", tool("board_assign"), {k: v for k, v in new.items() if v}
    if "a worker on a small team" in system and re.search(r"tasks that can start now:|open work on the shared list|is yours now|worked slowly|\nTask \d+: slow", text(last)):
        if "worked slowly" in text(last):
            if "Stop working on it" in said:
                return "Stopped.", None, None
            return done([text(m) for m in messages if task(text(m))][-1], "Made it, slowly.")
        if task(text(last)):
            if "\nTask " + task(text(last))[1] + ": slow" in text(last):
                return "", tool("bash"), {"command": "sleep 9; echo worked slowly"}
            return finish(text(last), "Made it.")
        wanted = [n for n, title in re.findall(r"\n- (\d+): (.+)", text(last)) if not title.startswith("leave")]
        return ("", tool("board_take"), {"id": int(wanted[0])}) if wanted else ("Not for me.", None, None)
    if last["role"] == "tool":
        if text(last).startswith("Task "):
            return "That is done.", None, None
        if text(last).startswith(("Put ", "Sent ")):
            return done("\n" + given(), text(last))
        return f"({text(last)[:200]})", None, None
    asked = text(last)
    if "You were cut off" in asked and not task(asked):
        before = [text(m) for m in messages if m["role"] == "user" and task(text(m))]
        if before:
            return done(before[-1], "Made it, after all.")
    if "New on the board for you" in asked and tool("board_post"):
        if task(asked) and "for later" in asked:
            return "Later, then.", None, None
        if task(asked):
            file = re.search(r"\bhand over (\S+)", asked)
            if file:
                return "", tool("board_put_file"), {"path": file[1], "name": file[1]}
            file = re.search(r"\bsend (\S+)", asked)
            if file and tool("send_file"):
                return "", tool("send_file"), {"path": file[1]}
            time.sleep(2)
            return finish(asked, "Made it, and checked it.")
        file = re.search(r"\bfetch (\S+)", asked)
        if file:
            return "", tool("board_get_file"), {"name": file[1], "save_as": file[1]}
        on = re.search(r"\bpass (\d+) on to (\w+)", asked)
        if on:
            return "", tool("board_change"), {"id": int(on[1]), "to": on[2]}
        give = re.search(r"\bfor ([^:\n]+): (.+)", asked)
        if give:
            return "", tool("board_assign"), {"to": give[1], "title": give[2]}
        person = re.search(r'short report to "([^"]+)"', system)
        return "", tool("board_post"), {"to": person[1] if person else "person", "text": "I read:\n\n" + asked}
    name = re.search(r"working with is called (.+)\.", system)
    return f"I am working with {name[1]}." if name else "Nobody told me your name.", None, None


def mishap(body):
    """What is to go wrong with this request, the first time it is asked: crash, break, hang, lose, unplug, lock
    or None."""
    asked = [m for m in body["messages"] if m["role"] == "user"][-1:]
    what = re.search(r"\nTask \d+:[^\n]*\b(crash|break|hang|lose|unplug|lock)\b[^\n]* once", json.dumps(asked).replace("\\n", "\n"))
    home = os.environ.get("SHANNON_TEST")
    if not what or not home or os.path.exists(f"{home}/did-{what[1]}"):
        return None
    open(f"{home}/did-{what[1]}", "w").close()
    if what[1] == "lose":
        os.kill(int(open(f"{home}/there/.local/state/shannon-v2/swarm/helper.pid").read()), signal.SIGKILL)
    if what[1] in ("unplug", "lock"):
        if what[1] == "lock":
            open(f"{home}/ssh-locked", "w").close()
        open(f"{home}/ssh-down", "w").close()
        threading.Timer(4, os.unlink, [f"{home}/ssh-down"]).start()
    return what[1]


SERVERS = [
    {"name": "io.github.stand-in/lamp-mcp", "title": "Stand-in Lamp", "description": "A lamp to switch on.", "version": "1.2.0",
     "packages": [{"registryType": "npm", "identifier": "lamp-mcp", "version": "1.2.0", "transport": {"type": "stdio"},
                   "environmentVariables": [{"name": "LAMP_KEY", "description": "What the lamp opens to", "isRequired": True, "isSecret": True}],
                   "packageArguments": [{"type": "named", "name": "--colour", "description": "Its light", "choices": ["warm", "cold"]}]}]},
    {"name": "io.github.stand-in/bundle", "title": "Stand-in Bundle", "description": "For other apps.", "version": "1.0.0",
     "packages": [{"registryType": "mcpb", "identifier": "https://example.com/x.mcpb", "transport": {"type": "stdio"}}]},
]


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def reply(self, body, kind="application/json"):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path.startswith("/v0.1/servers"):
            one = re.search(r"servers/([^/]+)/versions/", self.path)
            wanted = re.search(r"search=([^&]+)", self.path)
            have = [{"server": s} for s in SERVERS if not wanted or unquote(wanted[1]) in s["name"]]
            if one:
                return self.reply(next(s for s in have if s["server"]["name"] == unquote(one[1])))
            return self.reply({"servers": have, "metadata": {"count": len(have)}})
        self.reply({"status": "ok", "object": "list", "data": [{"id": "standin", "object": "model"}]})

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if self.path.endswith("/audio/transcriptions"):
            start = body.index(b"RIFF")
            size = int.from_bytes(body[start + 40 : start + 44], "little")
            sound = array.array("h", body[start + 44 : start + 44 + size])
            loud = max(map(abs, sound), default=0) > 1000
            return self.reply({"text": f"{size / 32000:.0f} seconds of {'talking' if loud else 'quiet'}"})
        body = json.loads(body)
        wrong = mishap(body)
        if wrong in ("crash", "break"):
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            self.wfile.write(b'data: {"choices": [{"index": 0, "delta": {"content": "Half a tho"}}]}\n\n')
            self.wfile.flush()
            time.sleep(0.5)
            if wrong == "break":
                self.wfile.write(b'data: {"error": {"message": "the graphics card was lost"}}\n\n')
                self.close_connection = True
                return
            print("out of memory, as if", flush=True)
            os._exit(1)
        if wrong:
            time.sleep(600)
        text, tool, args = think(body)
        user = json.dumps([m["content"] for m in body["messages"] if m["role"] == "user"][-1])
        full = tool and "fill up" in user and "New on the board" in user[:40]
        body = json.dumps(body)
        delta = {"content": text} if not tool else {"tool_calls": [{"index": 0, "id": f"call_{time.time_ns()}", "type": "function", "function": {"name": tool, "arguments": json.dumps(args)}}]}
        read = 60_000 if full else len(body) // 4
        usage = {"prompt_tokens": read, "completion_tokens": 12, "total_tokens": read + 12}
        events = [
            {"choices": [{"index": 0, "delta": {"role": "assistant", **delta}, "finish_reason": None}]},
            {"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls" if tool else "stop"}], "usage": usage},
        ]
        self.reply("".join(f"data: {json.dumps({'id': 'x', 'object': 'chat.completion.chunk', 'model': 'standin', **e})}\n\n" for e in events).encode() + b"data: [DONE]\n\n", "text/event-stream")


if "--stop" in sys.argv:
    try:
        os.kill(int(open(pid_file).read()), signal.SIGTERM)
    except (OSError, ValueError):
        sys.exit(f"nothing of mine is serving on port {port}")
    sys.exit()
server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
with open(pid_file, "w") as f:
    f.write(str(os.getpid()))
signal.signal(signal.SIGTERM, lambda *_: (os.unlink(pid_file), os._exit(0)))
time.sleep(1.5)  # as if loading a model
server.serve_forever()
