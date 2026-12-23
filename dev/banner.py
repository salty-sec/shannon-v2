#!/usr/bin/env python3
"""Draws the picture at the top of the README, docs/images/shannon.svg.

The companions guess a hidden word one letter at a time, as Claude Shannon had people do in 1951 to measure how much
each letter of English really says. The number under a letter is how many guesses it took. The companions come out of
the app's own drawings (src/components/), so run this again when those change:

    python3 dev/banner.py

It moves with CSS alone, because that is all GitHub lets a picture do. Where nothing moves (an old viewer, or a person
who asked for less motion) it shows the end: the word, solved.
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOOP = 26.0  # seconds
W, H = 1200, 470
SHELF = 376  # what they stand on
PX = 5  # one pixel of theirs


# ── The companions' drawings ─────────────────────────────────────────────────

def rows(file, name):
    text = (ROOT / "src/components" / file).read_text()
    found = re.search(rf"const {name}: Rows = \[(.*?)\]\n", text, re.S)
    return re.findall(r"'([^']*)'", found[1])


def ink(file, name):
    text = (ROOT / "src/components" / file).read_text()
    found = re.search(rf"const {name}: Record<string, string> = \{{(.*?)\n?\}}\n", text, re.S)
    return dict(re.findall(r"(\w): '(#[0-9a-f]{6})'", found[1]))


def pixels(art, x, y, colours):
    """A drawing's rows as one path for each colour."""
    paths = {}
    for j, row in enumerate(art):
        for run in re.finditer(r"([^.])\1*", row):
            n = len(run[0])
            paths.setdefault(run[1], []).append(f"M{x + run.start()} {y + j}h{n}v1h-{n}z")
    return "".join(f'<path fill="{colours[c]}" d="{"".join(d)}"/>' for c, d in paths.items())


# ── Movement ─────────────────────────────────────────────────────────────────

css = []


def track(name, states, timing="step-end", loop=LOOP):
    """An animation: at each of these seconds, these properties. Each state holds until the next."""
    frames = [(t, s) for t, s in sorted(states.items())]
    if frames[0][0] > 0:
        frames.insert(0, (0, frames[-1][1]))
    frames.append((loop, frames[-1][1] if timing == "step-end" else frames[0][1]))
    body = "".join(f"{t / loop * 100:.2f}%{{{s}}}" for t, s in frames)
    css.append(f"@keyframes {name}{{{body}}}.{name}{{animation:{name} {loop:g}s {timing} infinite}}")
    return name


def shown(name, spans, loop=LOOP):
    """Seen only during these stretches of seconds."""
    states = {0: "opacity:0"}
    for a, b in spans:
        states[a] = "opacity:1"
        states[b] = "opacity:0"
    return track(name, states, loop=loop)


def moved(name, steps, loop=LOOP):
    """Where it is, in its own pixels: {second: (x, y)}."""
    return track(name, {t: f"transform:translate({x}px,{y}px)" for t, (x, y) in steps.items()}, loop=loop)


# ── The game ─────────────────────────────────────────────────────────────────

WORD = "SHANNON"
CREW = ["snail", "cat", "professor", "armadillo", "spider", "shrimp"]
# Who guesses what, and when. The better they know the word, the fewer guesses a letter takes; the last one is no news.
GUESSES = [
    (3.4, "cat", "E"), (4.4, "armadillo", "T"), (5.4, "snail", "S"),
    (6.7, "spider", "O"), (7.7, "shrimp", "H"),
    (9.0, "professor", "E"), (10.0, "cat", "A"),
    (11.2, "spider", "R"), (12.2, "professor", "N"),
    (13.3, "armadillo", "N"),
    (14.1, "spider", "O"),
    (15.0, "everyone", "N"),
]
START = 2.6  # the tiles are cleared
DANCE = (15.3, 21.3)

def who_all(t):
    return t == GUESSES[-1][0]


turns, at = [], 0  # each guess with its place in the word, and whether it is right
for t, who, letter in GUESSES:
    right = letter == WORD[at]
    turns.append((t, who, letter, at, right))
    at += right
assert at == len(WORD)
solved = {i: t for t, _, _, i, right in turns if right}
took = [sum(1 for turn in turns if turn[3] == i) for i in range(len(WORD))]

LETTERS = {
    "S": [".xxxx", "x....", "x....", ".xxx.", "....x", "....x", "xxxx."],
    "H": ["x...x", "x...x", "x...x", "xxxxx", "x...x", "x...x", "x...x"],
    "A": [".xxx.", "x...x", "x...x", "xxxxx", "x...x", "x...x", "x...x"],
    "N": ["x...x", "xx..x", "xx..x", "x.x.x", "x..xx", "x..xx", "x...x"],
    "O": [".xxx.", "x...x", "x...x", "x...x", "x...x", "x...x", ".xxx."],
    "E": ["xxxxx", "x....", "x....", "xxxx.", "x....", "x....", "xxxxx"],
    "T": ["xxxxx", "..x..", "..x..", "..x..", "..x..", "..x..", "..x.."],
    "R": ["xxxx.", "x...x", "x...x", "xxxx.", "x.x..", "x..x.", "x...x"],
    "1": [".x.", "xx.", ".x.", ".x.", "xxx"],
    "2": ["xx.", "..x", ".x.", "x..", "xxx"],
    "3": ["xx.", "..x", ".x.", "..x", "xx."],
}


def letter(ch, x, y, size, colour):
    d = "".join(f"M{x + m.start() * size:g} {y + j * size:g}h{len(m[0]) * size:g}v{size:g}h-{len(m[0]) * size:g}z"
                for j, row in enumerate(LETTERS[ch]) for m in re.finditer("x+", row))
    return f'<path fill="{colour}" d="{d}"/>'


# ── The tiles ────────────────────────────────────────────────────────────────

TILE_W, TILE_H, GAP, TILE_Y = 92, 112, 14, 44
left = (W - len(WORD) * TILE_W - (len(WORD) - 1) * GAP) / 2
out = []
for i, ch in enumerate(WORD):
    x = left + i * (TILE_W + GAP)
    lx, ly = x + (TILE_W - 50) / 2, TILE_Y + (TILE_H - 70) / 2
    begins = START if i == 0 else solved[i - 1]
    out.append(f'<rect x="{x:g}" y="{TILE_Y}" width="{TILE_W}" height="{TILE_H}" rx="10" fill="#151920" stroke="#2f3644" stroke-width="2"/>')
    out.append(f'<path d="M{x + 10:g} {TILE_Y + 2}h{TILE_W - 20}" stroke="#fff" stroke-opacity=".07" stroke-width="2"/>')
    # The one they are at: its edge is lit, and a cursor waits in it.
    out.append(f'<g class="{shown(f"at{i}", [(begins, solved[i])])}" opacity="0">'
               f'<rect x="{x:g}" y="{TILE_Y}" width="{TILE_W}" height="{TILE_H}" rx="10" fill="#f2b24c" fill-opacity=".05" stroke="#f2b24c" stroke-width="2"/>'
               f'<rect class="cursor" x="{lx:g}" y="{ly + 60:g}" width="50" height="10" fill="#f2b24c"/></g>')
    # Wrong guesses, for a moment.
    for n, (t, _, guess, place, right) in enumerate(turns):
        if place == i and not right:
            out.append(f'<g class="{shown(f"no{n}", [(t + .15, t + .75)])}" opacity="0">'
                       f'<rect x="{x:g}" y="{TILE_Y}" width="{TILE_W}" height="{TILE_H}" rx="10" fill="#1c1517" stroke="#f0736b" stroke-width="2"/>'
                       f'<g class="shake">{letter(guess, lx, ly, 10, "#f0736b")}</g></g>')
    # The right one drops in, and stays until the next game.
    t = solved[i] + .15
    fall = track(f"in{i}", {
        0: "opacity:1;transform:none", START - .25: "opacity:1;transform:none", START: "opacity:0;transform:none",
        t - .01: "opacity:0;transform:translateY(-16px)", t: "opacity:1;transform:translateY(-16px)",
        t + .12: "opacity:1;transform:translateY(4px)", t + .22: "opacity:1;transform:none", LOOP - .01: "opacity:1;transform:none",
    }, "linear")
    number = LETTERS[str(took[i])]
    out.append(f'<g class="{fall}">{letter(ch, lx, ly + 5, 10, "#0b3a45")}{letter(ch, lx, ly, 10, "url(#sky)")}'
               f'{letter(str(took[i]), x + TILE_W / 2 - 4.5, TILE_Y + TILE_H + 14, 3, "#7f8799")}</g>')
out.append(f'<text class="small" x="{left - 18:g}" y="{TILE_Y + TILE_H + 28}" text-anchor="end">guesses</text>')

# ── The companions, side by side ─────────────────────────────────────────────

SNAIL, CREWS, SANDY = ink("Snail.tsx", "INK"), ink("Crew.tsx", "INK"), ink("Critters.tsx", "SANDY")
FUZZY, CHERRY = ink("Critters.tsx", "FUZZY"), ink("Critters.tsx", "CHERRY")
beats = [DANCE[0] + n * .25 for n in range(int((DANCE[1] - DANCE[0]) / .25))]


def snail():
    art = lambda name, x, y: pixels(rows("Snail.tsx", name), x, y, SNAIL)
    poses = [(0, 0), (0, 1), (0, 0), (1, -1), (0, 0), (0, 1), (0, 0), (-1, -1)]
    body = {0: (0, 0)} | {t: (0, max(0, poses[n % 8][1])) for n, t in enumerate(beats)} | {DANCE[1]: (0, 0)}
    eyes = {0: (0, 0)} | {t: poses[n % 8] for n, t in enumerate(beats)} | {DANCE[1]: (0, 0)}
    stalks = {t: (0, y) for t, (_, y) in eyes.items()}
    return (f'{art("FOOT", 0, 15)}<g class="{moved("stalks", stalks)}">{art("STALK_FOOT", 15, 7)}</g>'
            f'<g class="{moved("body", body)}">{art("HEAD", 15, 9)}{art("SHELL", 2, 3)}</g>'
            f'<g class="{moved("eyes", eyes)}">{art("STALK_TOP", 15, 5)}'
            f'<g class="{track("open", {0: "opacity:1", 3.9: "opacity:0", 4.2: "opacity:1"}, loop=4.2)}">{art("EYES_OPEN", 15, 1)}</g>'
            f'<g opacity="0" class="{shown("shut", [(3.9, 4.2)], loop=4.2)}">{art("EYES_SHUT", 15, 1)}</g></g>')


def cat():
    art = lambda name, x, y: pixels(rows("Crew.tsx", name), x, y, CREWS)
    flicks = [(4.4, 4.7), (5, 5.3)]
    return (f'<g class="{track("tail", {0: "opacity:1", 4.4: "opacity:0", 4.7: "opacity:1", 5: "opacity:0", 5.3: "opacity:1"}, loop=6)}">{art("TAIL_UP", 14, 9)}</g>'
            f'<g opacity="0" class="{shown("flick", flicks, loop=6)}">{art("TAIL_FLICK", 14, 9)}</g>{art("CAT", 0, 1)}'
            f'<g opacity="0" class="{shown("wink", [(2, 2.35)], loop=5.1)}">{art("CAT_WINK", 3, 7)}</g>')


def professor():
    art = lambda name, x, y: pixels(rows("Crew.tsx", name), x, y, CREWS)
    # When the fourth letter falls he has it.
    idea = [solved[3] + .3, DANCE[1]]
    return f'{art("PROF", 0, 0)}<g opacity="0" class="{shown("idea", [idea])}">{art("BULB", 8, -9)}{art("PROF_BROWS_UP", 6, 5)}</g>'


def armadillo():
    art = lambda name, x, y: pixels(rows("Critters.tsx", name), x, y, SANDY)
    a, b = DANCE[0] + .3, DANCE[1] - .6
    tucks = [(a, a + .2), (b, b + .2)]
    up = track("up", {0: "opacity:1", a: "opacity:0", b + .2: "opacity:1"})
    ball = shown("ball", [(a + .2, b)])
    spin = track("spin", {0: "transform:rotate(0)", a + .2: "transform:rotate(0)", b: "transform:rotate(1080deg)", LOOP - .01: "transform:rotate(1080deg)"}, "linear")
    sniff = moved("sniff", {0: (0, 0), 3.4: (0, -1), 3.7: (0, 0), 4: (0, -1), 4.3: (0, 0)}, loop=7)
    return (f'<g class="{up}">{art("ARMADILLO", 0, 4)}<g class="{sniff}">{art("ARMADILLO_HEAD", 18, 6)}</g></g>'
            f'<g opacity="0" class="{shown("tuck", tucks)}">{art("TUCKED", 0, 5)}</g>'
            f'<g opacity="0" class="{ball}"><g transform="translate(10.5 12.5)"><g class="{spin}">{pixels(ball_rows(), -7.5, -7.5, SANDY)}</g></g></g>')


def ball_rows():
    """The armadillo rolled up, as Critters.tsx works it out for a ball that hasn't turned."""
    from math import atan2, degrees, hypot, radians
    size, r0 = 15, 7.5
    def at(i, j):
        x, y = i - 7, j - 7
        r = hypot(x, y)
        if r > r0: return "."
        if r > r0 - 1.15: return "k"
        a = (degrees(atan2(y, x)) + 540) % 360 - 180
        if abs(a) < 50:
            if abs(a) > 39 and r > 2.4 or 6 < a < 25 and 3.4 < r < 5: return "k"
            return "U" if r < 2.4 else "p" if a < -20 and r > 4 else "u"
        band = any(abs((a + 360) % 360 - b) * radians(1) * r < .62 for b in (85, 119, 153, 187, 221, 255))
        return "T" if band and r > 2.6 else "t"
    return ["".join(at(i, j) for i in range(size)) for j in range(size)]


def spider():
    art = lambda name, x, y: pixels(rows("Critters.tsx", name), x, y, FUZZY)
    legs = lambda name: f'{art("BACK_LEGS", 4, 12)}{art(name, 0, 9 if name == "FRONT_LEG" else 1)}'
    waves = [(t, t + .25) for t in beats]
    down = lambda n: track(f"down{n}", {0: "opacity:1"} | {t: f"opacity:{int(k % 2 != n)}" for k, (t, _) in enumerate(waves)} | {DANCE[1]: "opacity:1"})
    up = lambda n: shown(f"wave{n}", [w for k, w in enumerate(waves) if k % 2 == n])
    side = lambda n: f'<g class="{down(n)}">{legs("FRONT_LEG")}</g><g opacity="0" class="{up(n)}">{legs("FRONT_LEG_UP")}</g>'
    look = moved("look", {0: (0, 0), 2: (-1, 0), 2.9: (0, 0), 4.4: (1, 0), 5.2: (0, 0)}, loop=6.6)
    feel = lambda n, t: moved(f"feel{n}", {0: (0, 0), t: (0, -2), t + .3: (0, 0)}, loop=3.6)
    return (f'{side(0)}<g transform="translate(28 0) scale(-1 1)">{side(1)}</g><g transform="translate(0 3)">{art("SPIDER", 0, 0)}'
            f'<g class="{look}">{art("GLINT", 9, 5)}{art("GLINT", 16, 5)}</g>'
            f'<g class="{feel(0, 1.2)}">{art("FEELER", 7, 9)}</g><g class="{feel(1, 2.4)}">{art("FEELER", 17, 9)}</g></g>')


def shrimp():
    art = lambda name, x, y: pixels(rows("Critters.tsx", name), x, y, CHERRY)
    text = (ROOT / "src/components/Critters.tsx").read_text()
    sways = [re.findall(r"\[(\d+), (-?\d+)\]", line) for line in re.search(r"const SWAY.*?= \[\n(.*?)\n\]", text, re.S)[1].split("\n")]
    feelers = lambda n: f'<path fill="#ff7a6b" d="{"".join(f"M{x} {int(y) + 4}h1v1h-1z" for x, y in sways[n])}"/>'
    # Its legs' beat, one after another, so a wave runs along them.
    foot = [moved(f"foot{n}", {.12 * k: ([-1, 0, 1, 0][(k - n) % 4], 0) for k in range(4)}, loop=.48) for n in range(4)]
    leg = lambda x, y, reach, n: f'<path d="M{x} {y}h1v{reach - 1}h-1z"/><path class="{foot[n % 4]}" d="M{x} {y + reach - 1}h1v1h-1z"/>'
    legs = "".join(leg(x, 12, 3, n) for n, x in enumerate((7, 9, 11, 13))) + "".join(leg(x, 13, 4, n) for n, x in enumerate((15, 17, 19)))
    float_ = moved("float", {0: (0, 0), .5: (0, -1), 1: (0, -2), 1.8: (0, -1), 2.3: (0, 0)}, loop=2.8)
    return (f'<g class="{float_}"><g fill="#f4796c">{legs}<path d="M21 12h2v1h-2zM22 13h1v1h-1zM23 14h1v1h-1z"/></g>{art("SHRIMP", 0, 4)}'
            f'<g class="{track("swayA", {0: "opacity:1", .9: "opacity:0"}, loop=1.8)}">{feelers(0)}</g>'
            f'<g opacity="0" class="{shown("swayB", [(.9, 1.8)], loop=1.8)}">{feelers(1)}</g></g>')


DRAWN = {"snail": (snail, 26), "cat": (cat, 20), "professor": (professor, 21), "armadillo": (armadillo, 29), "spider": (spider, 28), "shrimp": (shrimp, 29)}
GLOW = {"snail": "#f2b24c", "cat": "#7d6fd8", "professor": "#e8ecff", "armadillo": "#d9a884", "spider": "#2fd3b5", "shrimp": "#ea3b3f"}
space = (W - 120 - sum(w for _, w in DRAWN.values()) * PX) / (len(CREW) - 1)
x = 60.0
lights = []
for who in CREW:
    draw, wide = DRAWN[who]
    middle = x + wide * PX / 2
    mine = [(t, guess, right) for t, w, guess, _, right in turns if w in (who, "everyone")]
    # A hop with each guess, two for a right one, and at the end they all jump about.
    hops = {0: (0, 0)}
    for t, _, right in mine:
        hops |= {t: (0, -2), t + .15: (0, 0)} | ({t + .3: (0, -2), t + .45: (0, 0)} if right else {})
    if who in ("cat", "professor", "shrimp"):
        hops |= {t: (0, -1 if n % 2 else 0) for n, t in enumerate(beats) if t > DANCE[0] + .4} | {DANCE[1]: (0, 0)}
    # A light behind each, in its own colour, so its dark outline shows, and its reflection in the shelf.
    lights.append(f'<radialGradient id="{who}"><stop stop-color="{GLOW[who]}" stop-opacity=".42"/><stop offset=".55" stop-color="{GLOW[who]}" stop-opacity=".16"/><stop offset="1" stop-color="{GLOW[who]}" stop-opacity="0"/></radialGradient>')
    out.append(f'<ellipse cx="{middle:g}" cy="{SHELF - 48}" rx="{wide * PX * .82:g}" ry="92" fill="url(#{who})"/>'
               f'<ellipse cx="{middle:g}" cy="{SHELF + 4}" rx="{wide * PX * .6:g}" ry="9" fill="url(#{who})"/>')
    out.append(f'<g transform="translate({x:g} {SHELF - 20 * PX}) scale({PX})" shape-rendering="crispEdges"><g class="{moved("hop-" + who, hops)}">{draw()}</g></g>')
    # What they say.
    for n, (t, guess, right) in enumerate(mine):
        colour, ground = ("#5cd0e6", "#0d2329") if right else ("#f0736b", "#23181b")
        bx, by = middle - 24 + (44 if who == "professor" and right else 0), SHELF - 20 * PX - 74  # beside his bulb
        away = t + (1.7 if who_all(t) else .85)
        out.append(f'<g opacity="0" class="{shown(f"say-{who}{n}", [(t, away)])}"><path d="M{bx + 6:g} {by:g}h36v3h3v3h3v36h-3v3h-3v3h-12v3h-3v3h-3v3h-3v-3h-3v-3h-3v-3h-9v-3h-3v-3h-3v-36h3v-3h3z" fill="{ground}" stroke="{colour}" stroke-width="2"/>'
                   f'{letter(guess, bx + 14, by + 10, 4, colour)}</g>')
    x += wide * PX + space

# Bubbles and notes while they dance, in the app's own shapes.
note = "M10 0h10v5h5v5h-5v-5h-5v15h-15v-10h10z"
for n, (nx, ny) in enumerate([(232, 262), (52, 250)]):
    out.append(f'<g opacity="0" class="{shown(f"notes{n}", [(DANCE[0] + .8 * n, DANCE[1] - .4)])}"><path class="rise r{n}" transform="translate({nx} {ny})" fill="#8ae3f2" d="{note}"/></g>')

svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" role="img" aria-labelledby="t d">
<title id="t">Shannon</title>
<desc id="d">Six small companions in pixel art, a snail, a cat, a professor, an armadillo, a jumping spider and a shrimp, guess a hidden word one letter at a time. The word is Shannon.</desc>
<defs>
<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#c4f4fb"/><stop offset="1" stop-color="#5cd0e6"/></linearGradient>
<radialGradient id="g1"><stop stop-color="#0097ac" stop-opacity=".34"/><stop offset="1" stop-color="#0097ac" stop-opacity="0"/></radialGradient>
<radialGradient id="g2"><stop stop-color="#4c55bc" stop-opacity=".4"/><stop offset="1" stop-color="#4c55bc" stop-opacity="0"/></radialGradient>
<radialGradient id="g3"><stop stop-color="#d69727" stop-opacity=".2"/><stop offset="1" stop-color="#d69727" stop-opacity="0"/></radialGradient>
<linearGradient id="shelf" gradientUnits="userSpaceOnUse" x1="40" y1="0" x2="{W - 40}" y2="0"><stop stop-color="#5cd0e6" stop-opacity="0"/><stop offset=".12" stop-color="#5cd0e6"/><stop offset=".88" stop-color="#f2b24c"/><stop offset="1" stop-color="#f2b24c" stop-opacity="0"/></linearGradient>
{"".join(lights)}
<clipPath id="frame"><rect width="{W}" height="{H}" rx="18"/></clipPath>
</defs>
<style>
text{{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI","Noto Sans",Ubuntu,Helvetica,Arial,sans-serif}}
.small{{font-size:13px;fill:#7f8799}}
.cursor{{animation:blink 1s step-end infinite}}@keyframes blink{{50%{{opacity:0}}}}
.shake{{animation:shake .3s linear infinite}}@keyframes shake{{25%{{transform:translateX(-4px)}}75%{{transform:translateX(4px)}}}}
.drift{{animation:drift 26s ease-in-out infinite}}@keyframes drift{{50%{{transform:translate(70px,-24px)}}}}
.back{{animation-direction:reverse}}
.pulse{{stroke-dasharray:60 1140;animation:run 5.2s linear infinite}}@keyframes run{{from{{stroke-dashoffset:60}}to{{stroke-dashoffset:-1140}}}}
.rise{{animation:rise 1.6s linear infinite}}.r1{{animation-delay:-.8s}}@keyframes rise{{from{{translate:0 14px;opacity:0}}30%{{opacity:1}}to{{translate:6px -26px;opacity:0}}}}
{"".join(css)}
@media (prefers-reduced-motion:reduce){{*{{animation:none!important}}}}
</style>
<g clip-path="url(#frame)">
<rect width="{W}" height="{H}" fill="#0e1014"/>
<ellipse class="drift" cx="210" cy="90" rx="430" ry="260" fill="url(#g1)"/>
<ellipse class="drift back" cx="960" cy="120" rx="460" ry="280" fill="url(#g2)"/>
<ellipse class="drift" cx="640" cy="450" rx="520" ry="190" fill="url(#g3)"/>
</g>
<rect x="1" y="1" width="{W - 2}" height="{H - 2}" rx="17" fill="none" stroke="#fff" stroke-opacity=".09" stroke-width="2"/>
<path d="M40 {SHELF + 1}h{W - 80}" stroke="url(#shelf)" stroke-width="2" stroke-opacity=".7"/>
<path class="pulse" d="M40 {SHELF + 1}h{W - 80}" stroke="#d9f8fd" stroke-width="2" stroke-linecap="round"/>
{chr(10).join(out)}
<text x="{W / 2:g}" y="424" text-anchor="middle" font-size="25" font-weight="650" fill="#e6e8ee">The desktop app for AI agents on your own computers</text>
<text x="{W / 2:g}" y="449" text-anchor="middle" font-size="15.5" fill="#9aa1b1">Work with one, or give a whole team a job. Your models, your files, your say.</text>
</g>
</svg>
'''.replace("</text>\n</g>\n</svg>", "</text>\n</svg>")
target = ROOT / "docs/images/shannon.svg"
target.write_text(svg)
print(f"{target.relative_to(ROOT)}: {len(svg) / 1000:.0f} KB, {LOOP:g} seconds; guesses: {took}")
