#!/usr/bin/env python3
"""The files the self-test's helper hands over (tests/run.sh files), and whether they arrived as they were sent.

    handover.py make FOLDER     a second of sound, a page beside it that plays it and says how long it is, and a file
                                nothing can show
    handover.py same ONE TWO    whether the sound and that file are the same, byte for byte, in both folders
"""
import math
import os
import struct
import sys
import wave

PAGE = """<!doctype html>
<audio src="song.wav" controls onloadedmetadata="parent.postMessage('song: ' + duration, '*')"
  onerror="parent.postMessage('song: ' + error.message, '*')"></audio>
"""

if sys.argv[1] == "make":
    folder = sys.argv[2]
    os.makedirs(folder)
    with wave.open(f"{folder}/song.wav", "wb") as sound:
        sound.setnchannels(1)
        sound.setsampwidth(2)
        sound.setframerate(22050)
        sound.writeframes(b"".join(struct.pack("<h", int(9000 * math.sin(i * 0.1254))) for i in range(22050)))
    with open(f"{folder}/pack.bin", "wb") as f:
        f.write(os.urandom(600_000))
    with open(f"{folder}/index.html", "w") as f:
        f.write(PAGE)
else:
    for name in ("song.wav", "pack.bin"):
        sent, came = (open(f"{folder}/{name}", "rb").read() for folder in sys.argv[2:4])
        if sent != came:
            sys.exit(f"[selftest] FAIL {name} changed on its way: {len(sent)} bytes sent, {len(came)} came")
    print("[selftest] PASS the files that arrived are the files that were sent, byte for byte")
