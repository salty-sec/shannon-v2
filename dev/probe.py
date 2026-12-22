
import time
import emulator_tour as T
from emulator_tour import *

def tour(code):
    adb("install", "-r", APK)
    shell("settings put global hide_error_dialogs 1"); shell(f"am start -W -n {APP}/.MainActivity")
    find("Pairing code", 90); write("Address", HOME); write("Pairing code", code); hide_keyboard(); tap("Connect"); find("Nothing running")
    vs = "PQRSUW"; k = int(os.environ["SHIFT"]); order = [vs[(i * (1 if k % 2 else 5) + k) % 6] for i in range(12)]
    for r, v in enumerate(order):
        find("New conversation"); tap("New conversation", kind="Button"); find("Gemma 4 27B"); write("What should it do?", "Rest timer variant" + v); hide_keyboard()
        tap("Start in"); t0 = time.time(); card = rev = say = None
        while time.time() - t0 < 24:
            w = [n[0] for n in nodes()]; now = round(time.time() - t0, 1)
            card = card or (any("Allow for this session" in x for x in w) and now)
            rev = rev or (any(x.startswith("Review") for x in w) and now)
            say = say or (any(x.startswith("Needs your answer") for x in w) and now)
            if card and rev: break
            time.sleep(.4)
        print(f"ROUND {v} {r}: card={card} review={rev} say={say}", flush=True)
        if r < 6: T.picture(f"{r}-{v}")
        shell("input keyevent BACK"); time.sleep(2)
T.tour = tour
T.main()
