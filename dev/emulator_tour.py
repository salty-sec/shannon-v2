#!/usr/bin/env python3
"""Walk the phone app through its screens on an Android emulator (or a phone on USB), against a Shannon on this computer.

It finds things to tap the way a screen reader does, by their words, so it also fails when something has no name.
Shannon runs without a window and with the stand-in Betty, so no model is needed. CI runs it on every pull request;
the pictures it takes end up in the folder given.

    python3 dev/emulator_tour.py SHANNON APK PICTURES

SHANNON is the desktop program (src-tauri/target/debug/shannon), APK the phone app.
"""

import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET

SHANNON, APK, PICTURES = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3])
HERE = pathlib.Path(__file__).resolve().parent
APP = "dev.shannon.phone"
# The emulator's name for the computer it runs on.
HOME = os.environ.get("TOUR_ADDRESS", "10.0.2.2")


def adb(*args, text=True, check=True):
    return subprocess.run(["adb", *args], capture_output=True, text=text, check=check, timeout=120).stdout


def shell(command, check=True):
    return adb("shell", command, check=check)


def picture(name):
    time.sleep(0.6)
    PICTURES.mkdir(parents=True, exist_ok=True)
    (PICTURES / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p", text=False))
    print("picture:", name, time.strftime("%X"), flush=True)


def nodes():
    """What is on the screen: (words, middle x, middle y, class)."""
    for _ in range(8):
        # While something moves on the screen this can give up; the next try usually works.
        out = shell("uiautomator dump /sdcard/view.xml >/dev/null 2>&1 && cat /sdcard/view.xml", check=False)
        if out.startswith("<?xml"):
            break
        time.sleep(0.5)
    else:
        return []
    found = []
    for n in ET.fromstring(out).iter("node"):
        x1, y1, x2, y2 = map(int, re.findall(r"-?\d+", n.get("bounds")))
        words = n.get("text") or n.get("content-desc") or n.get("hint") or ""
        if words and x2 > x1 and y2 > y1:
            found.append((words, (x1 + x2) // 2, (y1 + y2) // 2, n.get("class")))
    return found


def find(words, seconds=30, kind=None):
    end = time.time() + seconds
    seen = []
    while time.time() < end:
        seen = nodes()
        # A slow emulator's own programs sometimes ask for patience.
        for n in seen:
            if n[0] == "Wait" and any("isn't responding" in m[0] for m in seen):
                shell(f"input tap {n[1]} {n[2]}")
        for whole in (True, False):
            for n in seen:
                if (n[0] == words if whole else words in n[0]) and (kind is None or kind in n[3]):
                    return n
        time.sleep(0.4)
    picture("lost")
    raise SystemExit(f"never saw {words!r}; there was: {[n[0] for n in seen]}\n{adb('logcat', '-d', '-t', '300')}")


def tap(words, seconds=30, kind=None):
    _, x, y, _ = find(words, seconds, kind)
    shell(f"input tap {x} {y}")
    print("tapped:", words, flush=True)
    time.sleep(0.7)


def write(words, text):
    tap(words)
    keys = text.replace(" ", "%s")
    shell(f"input text '{keys}'")
    # A slow emulator can lose keys that come this fast: look, and type it again one by one if it did.
    for _ in range(3):
        time.sleep(1)
        seen = [n[0].lower() for n in nodes()]
        if text.lower() in seen:
            return
        print("typing again:", text, flush=True)
        shell("input keycombination 113 29; input keyevent 67")
        shell("; sleep 0.1; ".join(f"input text '{'%s' if c == ' ' else c}'" for c in text))


def back():
    shell("input keyevent BACK")
    time.sleep(0.8)


def hide_keyboard():
    if "mInputShown=true" in shell("dumpsys input_method"):
        back()


def main():
    root = pathlib.Path(tempfile.mkdtemp(prefix="shannon-tour-"))
    work = root / "troc-fitness"
    work.mkdir()
    env = {**os.environ, "XDG_CONFIG_HOME": str(root / "config"), "XDG_STATE_HOME": str(root / "state"), "SHANNON_BETTY": str(HERE / "stand-in-betty.py"),
           # Slow enough that the swarm is still at work when the app is put away.
           "STAND_IN_PACE": "5"}
    config = root / "config/shannon-v2"
    config.mkdir(parents=True)
    agents = [("lead", "coordinator", "gemma", "Gemma 4 27B", "workstation"), ("builder", "worker", "qwen", "Qwen 3 32B", "laptop"), ("tester", "worker", "qwen", "Qwen 3 32B", "mini-pc")]
    (config / "swarm.json").write_text(json.dumps({"agents": [
        {"name": n, "role": r, "profile": p, "model": m, "machine": c, "workdir": str(root / n)} for n, r, p, m, c in agents]}))
    (config / "last-session.json").write_text(json.dumps({"host": "", "cwd": str(work), "profile": "gemma", "mode": "default"}))
    home = subprocess.Popen([SHANNON, "serve"], env=env, stdout=subprocess.PIPE, text=True)
    code = None
    for line in home.stdout:
        print("home:", line.strip(), flush=True)
        if m := re.search(r"Pairing code: (\S+)", line):
            code = m[1]
            break
    assert code, "Shannon gave no pairing code"
    try:
        tour(code)
    finally:
        home.terminate()


def tour(code):
    adb("install", "-r", APK)
    shell("settings put global hide_error_dialogs 1")
    shell("cmd uimode night no")
    shell(f"am start -W -n {APP}/.MainActivity")

    # Pairing.
    find("Pairing code", 90)
    picture("01-pair")
    write("Address", HOME)
    write("Pairing code", code)
    hide_keyboard()
    tap("Connect")
    find("Nothing running")

    # A conversation, up to the question it asks.
    tap("New conversation")
    find("Gemma 4 27B")
    write("What should it do?", "Add a rest timer between sets")
    hide_keyboard()
    picture("02-new")
    tap("Start in troc-fitness")
    find("Allow for this session", 240)
    picture("03-needs-you")
    shell("cmd uimode night yes")
    time.sleep(3)
    picture("04-needs-you-dark")
    shell("cmd uimode night no")
    time.sleep(3)
    back()
    find("Needs you")
    picture("05-sessions")
    tap("Add a rest timer between sets")
    tap("Allow", kind="Button")
    find("Done", 90)
    picture("06-done")
    tap("Review 2 files")
    find("set_logger.dart")
    picture("07-changes")
    back()
    tap("Details")
    find("of 128K tokens")
    picture("08-details")
    back()
    back()

    # The file it sent.
    tap("Files")
    find("rest-timer-report.md")
    picture("09-files")
    tap("Save")
    find("Saved to Downloads")
    listing = shell("ls /sdcard/Download")
    assert "rest-timer-report" in listing, listing

    # Watching, which asks to notify.
    tap("Settings")
    tap("Tell me when something needs me")
    time.sleep(1)
    if any(n[0] == "Allow" for n in nodes()):
        tap("Allow")
    time.sleep(1.5)
    picture("10-settings")
    assert "WatchService" in shell(f"dumpsys activity services {APP}"), "it isn't watching"

    # A swarm, left to work with the app closed.
    tap("Swarm")
    tap("Start it again")
    find("Give them a task", 30)
    write("Message lead", "Build a unit converter")
    tap("Send")
    find("Your piece", 40)
    hide_keyboard()
    picture("11-swarm-board")
    tap("Agents")
    find("builder")
    picture("12-swarm-agents")
    shell("input keyevent HOME")
    end = time.time() + 150
    while time.time() < end:
        told = shell("dumpsys notification --noredact")
        if "converter.zip is ready" in told and "lead (swarm)" in told:
            break
        time.sleep(1)
    else:
        raise SystemExit("no notification about converter.zip")
    shell("cmd statusbar expand-notifications")
    find("converter.zip is ready")
    picture("13-notifications")
    tap("converter.zip is ready")
    find("units.py", 20)
    picture("14-files-swarm")
    shell("cmd uimode night yes")
    time.sleep(3)
    tap("Swarm")
    picture("15-swarm-dark")
    shell("cmd uimode night no")

    print("The tour is done.")


if __name__ == "__main__":
    main()
