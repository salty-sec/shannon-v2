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
import zipfile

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


def newest(folder):
    """The newest version of something in Android's SDK."""
    return max((pathlib.Path(os.environ["ANDROID_HOME"]) / folder).glob("*"), key=lambda p: [int(n) for n in re.findall(r"\d+", p.name)])


def install_reader():
    """Build and turn on dev/screen-reader, which reads the screen the way TalkBack does. Says how to undo it."""
    before = {name: shell(f"settings get secure {name}").strip() for name in ("enabled_accessibility_services", "accessibility_enabled")}

    def undo():
        for name, value in before.items():
            shell(f"settings delete secure {name}" if value in ("null", "") else f"settings put secure {name} '{value}'", check=False)
        adb("uninstall", "dev.shannon.reader", check=False)

    src, tools, sdk = HERE / "screen-reader", newest("build-tools"), newest("platforms") / "android.jar"

    def run(*command):
        subprocess.run([str(c) for c in command], check=True)

    with tempfile.TemporaryDirectory() as t:
        out = pathlib.Path(t)
        run(tools / "aapt2", "compile", "--dir", src / "res", "-o", out / "res.zip")
        run(tools / "aapt2", "link", "-I", sdk, "--manifest", src / "AndroidManifest.xml", "-o", out / "bare.apk", out / "res.zip")
        run("javac", "--release", "11", "-cp", sdk, "-d", out / "classes", src / "Reader.java")
        run(tools / "d8", "--lib", sdk, "--min-api", "30", "--output", out, *(out / "classes").rglob("*.class"))
        with zipfile.ZipFile(out / "bare.apk", "a") as z:
            z.write(out / "classes.dex", "classes.dex")
        run(tools / "zipalign", "-p", "4", out / "bare.apk", out / "reader.apk")
        run("keytool", "-genkeypair", "-keystore", out / "key.jks", "-storepass", "reader", "-alias", "reader", "-keyalg", "RSA", "-dname", "CN=tour")
        run(tools / "apksigner", "sign", "--ks", out / "key.jks", "--ks-pass", "pass:reader", out / "reader.apk")
        adb("install", "-r", str(out / "reader.apk"))
    for _ in range(20):
        # Android forgets the setting while it doesn't know the service yet, just after installing it.
        shell("settings put secure enabled_accessibility_services dev.shannon.reader/dev.shannon.reader.Reader; settings put secure accessibility_enabled 1")
        time.sleep(2)
        if "@END" in look():
            return undo
    raise SystemExit("The screen reader didn't start: " + shell("dumpsys accessibility | grep services; logcat -d | grep -iE 'accessib|dev.shannon.reader' | tail -40"))


def look():
    return shell("am broadcast -a dev.shannon.reader.LOOK -p dev.shannon.reader")


def nodes():
    """What a screen reader finds on the screen: (words, middle x, middle y, class)."""
    found = []
    for line in look().splitlines():
        parts = line.split("\t")
        if parts[0] == "@" and len(parts) == 4:
            x1, y1, x2, y2 = map(int, parts[2].split())
            if x2 > x1 and y2 > y1:
                found.append((parts[3].removesuffix('"'), (x1 + x2) // 2, (y1 + y2) // 2, parts[1]))
    return found


def find(words, seconds=30, kind=None, again=None):
    """Wait for some words. `again` opens the same screen anew every fifteen seconds: Android's web view sometimes keeps an
    old account of a page (src/phone/findable.ts), and then what was added to it can't be found."""
    end = time.time() + seconds
    nudge = time.time() + 15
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
        if again and time.time() > nudge:
            again()
            nudge = time.time() + 15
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


def scroll_to(words, kind=None):
    """Drag the page up until the words are well clear of the tabs."""
    wide, high = map(int, re.findall(r"\d+", shell("wm size").splitlines()[-1])[:2])
    for _ in range(8):
        if any(words in n[0] and n[2] < high * 0.75 and (kind is None or kind in n[3]) for n in nodes()):
            return
        shell(f"input swipe {wide // 2} {high * 6 // 10} {wide // 2} {high * 3 // 10} 400")
        time.sleep(0.8)
    picture("lost")
    raise SystemExit(f"never scrolled to {words!r}")


def ask(text):
    """Ask for something from the home screen."""
    find("Model: Gemma 4 27B", 60)
    write("Ask Gemma 4 27B to build something", text)
    hide_keyboard()
    tap("Send")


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
    undo = install_reader()
    try:
        tour(code)
    finally:
        shell("settings delete global animator_duration_scale", check=False)
        undo()
        home.terminate()


def tour(code):
    adb("install", "-r", APK)
    shell("settings put global hide_error_dialogs 1")
    shell("cmd uimode night no")
    # An emulator without a graphics chip is at its slowest while an app starts for the first time, and Android closes an
    # app that doesn't take a tap within five seconds. So let it get going first, and begin again if that wasn't enough.
    for attempt in range(3):
        shell(f"am start -W -n {APP}/.MainActivity")
        find("Pairing code", 90)
        time.sleep(12 * (attempt + 1))
        tap("Address")
        time.sleep(8)
        if any(n[0] == "Pairing code" for n in nodes()):
            break
        print("Android closed it while it was starting; once more", flush=True)
        shell("input keyevent HOME")

    # Pairing.
    hide_keyboard()
    picture("01-pair")
    write("Address", HOME)
    write("Pairing code", code)
    hide_keyboard()
    tap("Connect")
    find("Nothing running")

    # A conversation, up to the question it asks.
    find("Model: Gemma 4 27B", 60)
    picture("02-home")
    ask("Add a rest timer between sets")
    find("Allow from now on", 240, again=lambda: (back(), tap("Add a rest timer between sets")))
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
    find("Done", 90, again=lambda: (back(), tap("Add a rest timer between sets")))
    picture("06-done")
    assert any(n[0] == "Add a rest timer between sets" for n in nodes()), "what the person asked should be the title"
    find("rest-timer-report.md")
    tap("Review 2 files")
    find("set_logger.dart")
    picture("07-changes")
    back()
    tap("Details")
    find("of 131,072 tokens")
    picture("08-details")
    back()
    back()

    # The rest with Android's animations off, which the app goes along with: an emulator has no graphics chip.
    shell("settings put global animator_duration_scale 0")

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
    find("Cyberpunk")
    picture("10-settings")
    scroll_to("Tell me when something needs me")
    tap("Tell me when something needs me")
    find("Allow", kind="Button")
    for _ in range(20):
        if "WatchService" in shell(f"dumpsys activity services {APP}"):
            break
        # Android takes no notice of a tap while its question is still sliding in.
        if any(n[0] == "Allow" for n in nodes()):
            tap("Allow", kind="Button")
        time.sleep(0.5)
    else:
        picture("lost")
        raise SystemExit(f"it isn't watching; there was: {[n[0] for n in nodes()]}")
    find("Settings")
    picture("10-settings-more")

    # A swarm, left to work with the app closed.
    tap("Swarm")
    tap("Start the swarm")
    find("Give them a task", 30)
    write("Message lead", "Build a unit converter")
    tap("Send")
    find("Your piece", 60, again=lambda: (hide_keyboard(), tap("Tasks"), tap("Board")))
    hide_keyboard()
    picture("11-swarm-board")
    time.sleep(3)
    picture("11-swarm-board-b")
    tap("the cat builder")
    find("Back")
    picture("12-swarm-agent")
    time.sleep(3)
    picture("12-swarm-agent-b")
    back()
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
    time.sleep(3)
    picture("14-files-swarm-b")
    print(shell("dumpsys gfxinfo dev.shannon.phone | head -60"))
    shell("input swipe 360 900 360 860 200")
    picture("14-files-swarm-c")
    shell("cmd uimode night yes")
    time.sleep(3)
    tap("Swarm")
    picture("15-swarm-dark")
    shell("cmd uimode night no")
    time.sleep(3)

    # With a screen reader on, Android's web view often doesn't find what was added to a page, such as a question. The app
    # works around it (src/phone/findable.ts), so ask a few more times.
    for n in range(int(os.environ.get("TOUR_QUESTIONS", "1"))):
        tap("Home")
        ask(f"Question {n + 1}")
        find("Allow from now on", 60, again=lambda: (back(), tap(f"Question {n + 1}")))
        tap("Allow", kind="Button")
        find("14 tests pass", 60, again=lambda: (back(), tap(f"Question {n + 1}")))
        find("Review 2 files", 5)
        print("a question found:", n + 1, flush=True)
        back()

    print("The tour is done.")


if __name__ == "__main__":
    main()
