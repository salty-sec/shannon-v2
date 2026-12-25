#!/usr/bin/env python3
"""A stand-in for Betty: it speaks Betty's JSON lines and plays a short scripted session, with no model behind it.

The tests of the phone link and the emulator run use it (SHANNON_BETTY=dev/stand-in-betty.py), and it is handy for
looking at the interface without a model server. It really uses the tools Shannon gives an agent: in a conversation
it writes a report and sends it with send_file; in a swarm the coordinator hands a piece to each worker over the
board, and they put files on it and report back.

STAND_IN_PACE stretches or shrinks its pauses (1 is a watchable speed; the tests use 0).
"""

import json
import os
import queue
import re
import sys
import threading
import time
import tomllib
import urllib.request

PACE = float(os.environ.get("STAND_IN_PACE", "1"))
PROFILES = [
    {"name": "gemma", "display": "Gemma 4 27B", "api": "chat", "base_url": "http://127.0.0.1:8000/v1", "context": 131072,
     "vision": True, "efforts": ["low", "medium", "high"], "effort": "medium", "source": "stand-in"},
    {"name": "qwen", "display": "Qwen 3 32B", "api": "chat", "base_url": "http://127.0.0.1:8080/v1", "context": 32768,
     "vision": False, "efforts": [], "source": "stand-in"},
]


def say(type_, **fields):
    print(json.dumps({"type": type_, **fields}), flush=True)


def pause(seconds):
    time.sleep(seconds * PACE)


class Stopped(Exception):
    pass


class Session:
    def __init__(self, args):
        def option(name):
            return [args[i + 1] for i, a in enumerate(args) if a == name and i + 1 < len(args)]

        self.profile = next(p for p in PROFILES if p["name"] == (option("-p") or ["gemma"])[0])
        self.role = "\n".join(option("--append-prompt"))
        self.servers = {}
        for path in option("--settings"):
            with open(path, "rb") as f:
                self.servers.update(tomllib.load(f).get("mcp", {}).get("servers", {}))
        self.inbox = queue.Queue()
        self.answers = queue.Queue()
        self.calls = 0
        self.used = 2400
        self.turn = 0
        self.steps = 0

    # The person's messages come in on standard input, also in the middle of a turn.
    def listen(self):
        for line in sys.stdin:
            try:
                m = json.loads(line)
            except ValueError:
                continue
            if m.get("type") in ("approval", "answer", "plan", "cancel"):
                self.answers.put(m)
            else:
                self.inbox.put(m)
        self.inbox.put(None)

    def wait(self, id_):
        while True:
            m = self.answers.get()
            if m["type"] == "cancel":
                raise Stopped
            if m.get("id") == id_:
                return m

    def words(self, text, type_="text"):
        for piece in re.findall(r"\S+\s*", text):
            try:
                if self.answers.get_nowait()["type"] == "cancel":
                    raise Stopped
            except queue.Empty:
                pass
            say(type_, delta=piece)
            pause(0.03)

    def step(self, wrote=80, stop="tool_use"):
        self.steps += 1
        before, self.used = self.used, self.used + 420 + wrote
        say("step", n=self.steps, stop=stop,
            usage={"prompt_tokens": self.used - wrote, "cached_tokens": before, "completion_tokens": wrote, "read_tps": 1712, "write_tps": 84})

    def call(self, name, args):
        self.calls += 1
        id_ = f"call_{self.turn}_{self.calls}"
        say("tool_call", id=id_, name=name, args=args)
        return id_

    def tool(self, name, args, output="", ok=True, seconds=0.4):
        id_ = self.call(name, args)
        pause(seconds)
        say("tool_result", id=id_, name=name, ok=ok, output=output, ms=int(seconds * 1000))

    def mcp(self, server, tool, args):
        """Call one of the tools Shannon serves, as Betty's MCP client does."""
        id_ = self.call(f"mcp__{server}__{tool}", args)
        body = {"jsonrpc": "2.0", "id": self.calls, "method": "tools/call", "params": {"name": tool, "arguments": args}}
        r = urllib.request.Request(self.servers[server]["url"], json.dumps(body).encode(), {"content-type": "application/json"})
        # Straight to this computer, whatever proxy the environment names.
        with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(r, timeout=30) as f:
            result = json.load(f)["result"]
        say("tool_result", id=id_, name=f"mcp__{server}__{tool}", ok=not result["isError"], output=result["content"][0]["text"], ms=3)

    def write(self, path, content):
        with open(path, "w") as f:
            f.write(content)
        self.tool("write", {"path": path, "content": content}, f"Wrote {path}.", seconds=0.2)

    def conversation(self):
        self.words("The timer should start from the set logger. I'll look at how a set is saved first. ", "thinking")
        self.step()
        self.tool("read", {"path": "lib/workout/set_logger.dart"}, "1\tclass SetLogger {\n2\t  void log(Set s) => store.add(s);\n3\t}")
        self.tool("grep", {"pattern": "ChangeNotifier", "path": "lib"}, "lib/workout/store.dart:4:class Store extends ChangeNotifier {")
        self.step()
        self.words("I'll add a `RestTimer` that starts when a set is logged, with the length saved per exercise.\n\n")
        self.write("rest_timer.dart", "class RestTimer extends ChangeNotifier {\n  RestTimer({this.length = const Duration(seconds: 90)});\n"
                   "  Duration length;\n  Duration left = Duration.zero;\n  void addThirty() => left += const Duration(seconds: 30);\n}\n")
        self.step()
        args = {"path": "lib/workout/set_logger.dart", "old_text": "  void log(Set s) => store.add(s);",
                "new_text": "  void log(Set s) {\n    store.add(s);\n    timer.start();\n  }"}
        id_ = self.call("edit", args)
        say("approval_needed", id=id_, name="edit", args=args)
        say("approval_request", id=id_, name="edit", summary="edit lib/workout/set_logger.dart", why="it changes a file",
            detail="-   void log(Set s) => store.add(s);\n+   void log(Set s) {\n+     store.add(s);\n+     timer.start();\n+   }",
            session="allow changes to files in the project for the rest of this session")
        answer = self.wait(id_)
        allowed = answer.get("answer") != "no"
        say("approval_given", id=id_, allowed=allowed, **({"reason": answer["reason"]} if answer.get("reason") else {}))
        say("tool_result", id=id_, name="edit", ok=allowed, output="Changed set_logger.dart at line 2." if allowed else "The person said no.", ms=2)
        self.step()
        self.tool("bash", {"command": "flutter test test/workout/rest_timer_test.dart"}, "00:03 +14: All tests passed!", seconds=1.2)
        self.step()
        if "person" in self.servers:
            with open("rest-timer-report.md", "w") as f:
                f.write("# Rest timer\n\nStarts when a set is logged. 14 tests pass.\n")
            self.mcp("person", "send_file", {"path": "rest-timer-report.md", "note": "What changed, and how it was checked."})
            self.step()
        self.words("The rest timer starts when you log a set. **14 tests pass**, and the report is on your phone.")
        self.step(stop="end")

    def coordinator(self, text):
        team = {"builder", "tester"}
        senders = set(re.findall(r"^From (\w[\w-]*)", text, re.M))
        reports = team & senders
        if "person" in senders:
            self.words("Two pieces: the converter and its command line. I'll hand them out. ", "thinking")
            self.step()
            self.mcp("board", "board_agents", {})
            for name, piece in (("builder", "units.py with convert(value, from_unit, to_unit) for length and mass, with tests."),
                                ("tester", "cli.py: `python3 cli.py 5 km mi` prints `5 km = 3.107 mi`. Test it too.")):
                self.mcp("board", "board_post", {"to": name, "text": f"Your piece: {piece} Put it on the board when it passes."})
            self.words("Handed out both pieces.")
        elif reports:
            self.mcp("board", "board_files", {})
            self.tool("bash", {"command": "python3 -m unittest -q"}, "Ran 18 tests in 0.05s\n\nOK", seconds=0.8)
            # Who has reported so far, in a file so that it outlives a restart. Two reports can come in one message.
            heard = set()
            if os.path.exists("heard"):
                with open("heard") as f:
                    heard = set(f.read().split())
            with open("heard", "w") as f:
                f.write(" ".join(sorted(heard | reports)))
            if heard != team and heard | reports == team:
                with open("converter.zip", "wb") as f:
                    f.write(b"PK\x05\x06" + bytes(18))
                if "person" in self.servers:
                    self.mcp("person", "send_file", {"path": "converter.zip", "note": "The converter, its command line and the tests."})
                self.mcp("board", "board_post", {"to": "person", "text": "The unit converter is done: units.py and cli.py, 18 tests pass. I sent you converter.zip."})
            self.words("Checked.")
        self.step(stop="end")

    def worker(self, _text):
        name = re.search(r"You are `([^`]+)`", self.role).group(1)
        lead = re.search(r"The coordinator, `([^`]+)`", self.role).group(1)
        file = "units.py" if name == "builder" else "cli.py"
        content = "UNITS = {'km': 1000, 'mi': 1609.344}\n\n\ndef convert(value, a, b):\n    return value * UNITS[a] / UNITS[b]\n"
        self.words("One file and its tests. ", "thinking")
        self.write(file, content)
        self.step(wrote=640)
        self.tool("bash", {"command": f"python3 -m unittest test_{file[:-3]} -q"}, "Ran 9 tests in 0.02s\n\nOK", seconds=12 if name == "tester" else 1)
        self.mcp("board", "board_put_file", {"name": file, "content": content})
        self.mcp("board", "board_post", {"to": lead, "text": f"{file} is on the board; 9 tests pass."})
        self.words("Reported.")
        self.step(stop="end")

    def run(self):
        p = self.profile
        pause(0.5)
        say("ready", protocol=1, session="stand-in", model=p["display"], cwd=os.getcwd(), tools=["bash", "read", "write", "edit"],
            opening_tokens=self.used, context=p["context"], efforts=p["efforts"], effort=p.get("effort", ""))
        threading.Thread(target=self.listen, daemon=True).start()
        while (m := self.inbox.get()) is not None:
            if m.get("type") == "command":
                word, _, rest = m.get("text", "").lstrip("/").partition(" ")
                if word == "mode":
                    say("mode_changed", mode=rest)
                elif word == "effort":
                    say("effort_changed", level="" if rest == "none" else rest)
                continue
            self.turn, self.steps = self.turn + 1, 0
            text = m.get("text", "")
            say("turn_start", turn=self.turn, text=text)
            reason = "done"
            try:
                if "the coordinator of a small team" in self.role:
                    self.coordinator(text)
                elif "a worker on a small team" in self.role:
                    self.worker(text)
                else:
                    self.conversation()
            except Stopped:
                reason = "cancelled"
            say("turn_end", turn=self.turn, steps=self.steps, reason=reason)


if __name__ == "__main__":
    if sys.argv[1:2] == ["profiles"]:
        print(json.dumps(PROFILES))
    elif sys.argv[1:2] == ["ask"]:
        Session(sys.argv[2:]).run()
    else:
        sys.exit("a stand-in for Betty: it knows `profiles --json` and `ask --jsonl`")
