// Three more companions, in the snail's pixels: an armadillo that rolls up to think, a jumping spider that drums its
// feelers and has its eyes on a fly, and a cherry shrimp whose legs never stop. Each does what its kind really does.
import { useStill } from '../appearance'
import { pixels, useFrame, useScanlines, type Mood, type Rows } from './Snail'

/** `roam`: on the stage above the message box, where there is room to move about. Elsewhere they keep to their spot. */
interface Props { mood: Mood; scale?: number; hologram?: boolean; roam?: boolean }

/** Whole and half pixels only, so every pixel of the drawing lands on whole ones of the screen. */
const half = (n: number) => Math.round(n * 2) / 2
const at = (x: number, y = 0) => `translate(${half(x)} ${half(y)})`

/** The frame they share: 20 pixels high with the ground at the bottom, and room around it to hop and roll. */
function Sprite({ kind, label, width, mood, scale, hologram, children }: { kind: string; label: string; width: number; mood: Mood; scale: number; hologram: boolean; children: React.ReactNode }) {
  const scan = useScanlines(hologram)
  return (
    <svg className={`${kind} ${mood}`} width={width * scale} height={20 * scale} viewBox={`0 0 ${width} 20`} shapeRendering="crispEdges"
      overflow="visible" role="img" aria-label={label}>
      {scan.defs}
      <g mask={scan.mask}>{children}</g>
    </svg>
  )
}

// ── The armadillo ────────────────────────────────────────────────────────────

/** A sandy shell with its light and its bands, pink skin and its shadow. */
const SANDY: Record<string, string> = { k: '#1a1f2b', w: '#ffffff', L: '#f3d3b0', t: '#d9a884', T: '#a8745c', u: '#f6c9bb', U: '#d99a90', p: '#ff9fb6' }

// On its feet, 29 x 16, looking right. The head is a layer of its own, so it can sniff about.
const ARMADILLO: Rows = [
  '.......kkkkkkkk....',
  '.....kkLLLLLLLLkk..',
  '....kLLLTLLTLLTLLk.',
  '...kLLttTttTttTttLk',
  '..kLttTttTttTttTttk',
  '..kLttTttTttTttTttk',
  '.kLttTttTttTttTtttk',
  '.kLttTttTttTttTtttk',
  '.kttTttTtttTttTtttk',
  '.kttTttTtttTttTtttT',
  '.kTTtTTtTTTtTTtTTTT',
  'kukTTkkkkkkkkkkkkTT',
  'kUkkkUUUUUUUUUUUUkk',
  '.kUUkkuukkUUkkuukkUUk',
  '..kkkkuukkUUkkuukkUUk',
  '.....kkkkkkkkkkkkkkkk',
]
const ARMADILLO_HEAD: Rows = [
  '..kk.......',
  '.kupk......',
  '.kupuk.....',
  'kkuuukkk...',
  'kuuuuuukk..',
  'kuuuwkuuuk.',
  'kuuukkuuukk',
  'kuuuuuuuuuk',
  'kUuuuuukkk.',
  '.kkkkkkk...',
]
/** Its eye shut. */
const ARMADILLO_BLINK: Rows = ['uu', 'kk']
// Halfway in: lower, its legs drawn up and its nose down.
const TUCKED: Rows = [
  '.......kkkkkkkk..........',
  '.....kkLLLLLLLLkk........',
  '....kLLLTLLTLLTLLk.......',
  '...kLLttTttTttTttLk......',
  '..kLttTttTttTttTttLkkk...',
  '..kLttTttTttTttTttLkpuk..',
  '.kLttTttTttTttTttttkuuuk.',
  '.kLttTttTttTttTttttkuuuuk',
  '.kttTttTtttTttTttttkuukkk',
  '.kttTttTtttTttTttttTkuuuk',
  '.kTTtTTtTTTtTTtTTTTTkuuk.',
  '..kTTkkkkkkkkkkkkTTkkukk.',
  '..kkkUUUUUUUUUUUUkkkkk...',
  '....kkuukkUUkkuukkk......',
  '.....kkkkkkkkkkkkk.......',
]

/** The ball: 15 pixels across. Its bands and its tucked-in face turn with it; the light on it doesn't. */
const BALL = 15
const RADIUS = BALL / 2
const TURNS = 32
const balls: React.ReactElement[][] = []
function ball(turn: number) {
  const n = ((Math.round(turn * TURNS) % TURNS) + TURNS) % TURNS
  return (balls[n] ??= pixels(ballRows((n / TURNS) * 360), 0, 0, SANDY))
}
function ballRows(turned: number): string[] {
  return Array.from({ length: BALL }, (_, j) => Array.from({ length: BALL }, (_, i) => {
    const x = i - (BALL - 1) / 2
    const y = j - (BALL - 1) / 2
    const r = Math.hypot(x, y)
    if (r > RADIUS) return '.'
    if (r > RADIUS - 1.15) return 'k'
    // The angle in the ball's own terms: its face looks along 0, whichever way that has turned.
    const a = (((Math.atan2(y, x) * 180) / Math.PI - turned + 540) % 360) - 180
    if (Math.abs(a) < 50) {
      if (Math.abs(a) > 39 && r > 2.4) return 'k'
      if (a > 6 && a < 25 && r > 3.4 && r < 5) return 'k'
      return r < 2.4 ? 'U' : a < -20 && r > 4 ? 'p' : 'u'
    }
    // Bands a pixel wide, five of them, on what is left of the way around.
    const band = [85, 119, 153, 187, 221, 255].some((b) => Math.abs(((a + 360) % 360) - b) * (Math.PI / 180) * r < 0.62)
    if (band && r > 2.6) return 'T'
    if (r > RADIUS - 2.6 && x + y < -4) return 'L'
    return r > RADIUS - 2.6 && x + y > 5 ? 'T' : 't'
  }).join(''))
}

const A = {
  body: pixels(ARMADILLO, 0, 4, SANDY),
  head: pixels(ARMADILLO_HEAD, 18, 6, SANDY),
  blink: pixels(ARMADILLO_BLINK, 22, 11, SANDY),
  tucked: pixels(TUCKED, 0, 5, SANDY),
}
/** Where its middle is in the drawing, and how far half a turn of the ball rolls it: over the ground, without sliding. */
const MIDDLE = 10.5
const ROLL = Math.PI * RADIUS
const WIDE = 29
/** Its time at work, in ticks: on its feet, tucking in, rolling there and back and there, and coming out again. */
const FEET = 9
const TUCK = 2
const PASS = 13
const ROUND = FEET + TUCK + 3 * PASS + TUCK

export function Armadillo({ mood, scale = 2, hologram = false, roam = false }: Props) {
  const still = useStill()
  // At rest it blinks, and lifts its nose to sniff now and then; when something needs you it jumps, as they do.
  const frame = useFrame(mood, (tick, still) =>
    mood === 'busy' ? (still ? -1 : tick % (2 * ROUND)) : mood === 'waiting' ? (tick % 4 === 1 ? 1 : 0) : tick % 15 === 14 ? 1 : tick % 26 > 21 ? 2 + (tick % 2) : 0)
  const feet = (x: number, left: boolean, nose = 0, blink = false, y = 0) => (
    <g transform={left ? `${at(x + MIDDLE, y)} scale(-1 1)` : at(x - MIDDLE, y)}>
      {A.body}
      <g transform={at(0, nose)}>{A.head}{blink && A.blink}</g>
    </g>
  )
  const rolled = (x: number, turn: number) => <g transform={at(x - RADIUS, 5)}>{ball(turn)}</g>
  let drawn: React.ReactNode
  if (mood !== 'busy') drawn = mood === 'waiting' ? feet(MIDDLE, false, -1, false, frame ? -4 : 0) : feet(MIDDLE, false, frame === 2 ? -1 : 0, frame === 1)
  else if (still || frame < 0) drawn = rolled(MIDDLE, 0)
  else {
    // Every other round it's at the far end, looking back.
    const t = frame % ROUND
    const back = roam && frame >= ROUND
    const from = back ? MIDDLE + ROLL : MIDDLE
    const way = back ? -1 : 1
    const k = t - FEET - TUCK
    if (t < FEET) drawn = feet(from, back, t % 4 === 2 ? -1 : 0, t === 5)
    else if (k < 0 || k >= 3 * PASS) {
      const there = k >= 0
      const x = there && roam ? from + way * ROLL : from
      const left = there && roam ? !back : back
      drawn = <g transform={left ? `${at(x + MIDDLE)} scale(-1 1)` : at(x - MIDDLE)}>{A.tucked}</g>
    } else if (roam) {
      // Half a turn takes it across, so its face comes out on the other side.
      const pass = Math.floor(k / PASS)
      const eased = (1 - Math.cos((Math.PI * (k % PASS)) / PASS)) / 2
      const s = pass % 2 ? 1 - eased : eased
      drawn = rolled(from + way * ROLL * s, (back ? 0.5 : 0) + (way * s) / 2)
    } else {
      const lean = 0.13 * Math.sin((2 * Math.PI * k) / PASS)
      drawn = rolled(MIDDLE + lean * 2 * ROLL, lean)
    }
  }
  return <Sprite kind="armadillo" label="an armadillo" width={WIDE} {...{ mood, scale, hologram }}>{drawn}</Sprite>
}

// ── The jumping spider ───────────────────────────────────────────────────────

/** Slate fuzz with its light and its shadow, orange brows and bands, teal jaws, and a cream moustache and feelers. */
const FUZZY: Record<string, string> = {
  k: '#1a1f2b', w: '#ffffff', f: '#7c92bd', F: '#566891', l: '#b9c9e6', o: '#ff9d57', c: '#2fd3b5', C: '#17967f', v: '#f7f3e6', V: '#cfc8b4', b: '#7f9be8',
}

// Head on, 28 x 14.
const SPIDER: Rows = [
  '.........kkkkkkkkkk.........',
  '.......kkllllllllllkk.......',
  '......kllffffffffffllk......',
  '.....klffooffffffoofflk.....',
  '.....kwkfkkkffffkkkfkwk.....',
  '.....kffkkkkkffkkkkkffk.....',
  '.....kffkkkkkffkkkkkffk.....',
  '.....kffkkkkkffkkkkkffk.....',
  '.....klffkkkffffkkkfflk.....',
  '.....kffffffffffffffffk.....',
  '......kFffvvvvvvvvffFk......',
  '........kFFvccccvFFk........',
  '.........kkkcCCckkk.........',
  '............kkkk............',
]
/** The light in its big eyes, which goes where it looks. (It has no eyelids: it can't blink.) */
const GLINT: Rows = ['ww...', 'ww...', '..b..']
const FEELER: Rows = ['.kk.', 'kvvk', 'kvvk', 'kvVk', 'kvvk', '.kk.']
/** The legs on its right side of the picture's left: the big front one, and two behind it. The others mirror them. */
const FRONT_LEG: Rows = ['..kkkk....', '.klfffkk..', 'kllfffffk.', 'kffkkkfffk', 'kffk..kkfk', 'kook...kkk', 'kffk......', 'kffk......', '.kvk......', '.kvk......', '..k.......']
const FRONT_LEG_UP: Rows = ['..k.......', '.kvk......', '.kvk......', 'kffk......', 'kffk......', 'kook...kkk', 'kffkk.kffk', 'kllffkfffk', '.kllffffk.', '..kkffkk..', '....kk....']
const BACK_LEGS: Rows = ['..kkkk..', '.kFFFFk.', 'kFFkkFFk', 'kFFkkFFk', 'kFkkkFFk', 'kvk.kFFk', '.k..kvk.', '.....k..']

const S = {
  face: pixels(SPIDER, 0, 0, FUZZY),
  glint: [...pixels(GLINT, 9, 5, FUZZY), ...pixels(GLINT, 16, 5, FUZZY)],
  feeler: pixels(FEELER, 0, 0, FUZZY),
  front: pixels(FRONT_LEG, 0, 9, FUZZY),
  frontUp: pixels(FRONT_LEG_UP, 0, 1, FUZZY),
  behind: pixels(BACK_LEGS, 4, 12, FUZZY),
}
/** Where it sits on its stage, one hop after another, and the ticks a stay takes, the hop at its end included. */
const SPOTS = [0, 9, 18, 9]
const STAY = 30
const HOP = [1, -4, -6, -6, -4, 1]

export function Spider({ mood, scale = 2, hologram = false, roam = false }: Props) {
  // At rest it looks around, and a feeler twitches now and then.
  const frame = useFrame(mood, (tick, still) =>
    mood === 'busy' ? (still ? -1 : tick % (SPOTS.length * STAY)) : mood === 'waiting' ? tick % 2 : [0, 0, 0, 1, 1, 0, 0, 2, 2, 0, 3][tick % 11])
  let x = 0
  let y = 0
  let look = 0
  let up = [0, 0]
  let fly: React.ReactNode = null
  if (mood === 'busy' && frame >= 0) {
    const t = frame % STAY
    const stay = Math.floor(frame / STAY)
    const hop = t - (STAY - HOP.length)
    if (hop >= 0) y = HOP[hop]
    else up = t % 4 < 2 ? [-2, 0] : [0, -2]
    if (roam) {
      const spot = (n: number) => SPOTS[(stay + n) % SPOTS.length]
      const gone = Math.max(0, hop) / (HOP.length - 1)
      x = spot(0) + (spot(1) - spot(0)) * gone
      // The fly hangs about over the next spot, and is off to the one after when it's jumped at.
      const over = (n: number) => 12.5 + spot(n) + (spot(n) - spot(n - 1 + SPOTS.length)) * 0.8
      const fx = over(1) + (over(2) - over(1)) * gone + 2.5 * Math.sin(t * 0.8)
      const fy = -1.5 + 1.5 * Math.cos(t * 0.55) - 3 * Math.sin(Math.PI * gone)
      look = Math.sign(Math.round((fx - x - 12.5) / 4))
      fly = (
        <g transform={at(fx, fy)}>
          <rect x={0} y={1} width={2} height={1} fill="var(--text)" />
          <rect x={-1} y={t % 2} width={1} height={1} fill="var(--text-dim)" />
          <rect x={2} y={t % 2} width={1} height={1} fill="var(--text-dim)" />
        </g>
      )
    } else look = [0, 1, 0, -1][Math.floor(t / 7) % 4]
  } else if (mood === 'idle') {
    look = frame === 1 ? -1 : frame === 2 ? 1 : 0
    up = frame === 3 ? [-2, 0] : [0, 0]
  }
  const legs = (raised: boolean) => <>{S.behind}{raised ? S.frontUp : S.front}</>
  return (
    <Sprite kind="spider" label="a jumping spider" width={28} {...{ mood, scale, hologram }}>
      {fly}
      <g transform={at(x, y < 0 ? y : 0)}>
        {/* Something needs you: it waves its front legs. */}
        {legs(mood === 'waiting' && frame === 0)}
        <g transform="translate(28 0) scale(-1 1)">{legs(mood === 'waiting' && frame === 1)}</g>
        <g transform={at(0, 3 + (y > 0 ? y : 0))}>
          {S.face}
          <g transform={at(look)}>{S.glint}</g>
          <g transform={at(7, 9 + up[0])}>{S.feeler}</g>
          <g transform={at(17, 9 + up[1])}>{S.feeler}</g>
        </g>
      </g>
    </Sprite>
  )
}

// ── The cherry shrimp ────────────────────────────────────────────────────────

/** Cherry red with its light and its shadow, a yellow saddle, and coral legs and feelers. */
const CHERRY: Record<string, string> = { k: '#1a1f2b', w: '#ffffff', r: '#ea3b3f', R: '#b01f31', q: '#ff8a78', y: '#ffd790' }

// Swimming, 28 x 12.
const SHRIMP: Rows = [
  '......kkkkkkk...............',
  '....kkqqqqqqqkkkkkkkkk......',
  '...kqqrrRrrrRRqqqqqkkkrkkk..',
  '..kqrrRrrrRrrRrryyrkwkrrrrkk',
  '.kqrRrrrRrrrrRrryyrkkkrrkk..',
  '.krRrrRrrRrrrRrrrrrrrrrk....',
  '.kRrrRkkRRkRRRrrrrrrrRk.....',
  'krrRkk.kkkkkkkkRRRRRRk......',
  'kqrRk..........kkkkkk.......',
  'krRrRk......................',
  'kkrkrk......................',
  '..k.kk......................',
]
/** Its tail snapped under it, which sends it off backwards. */
const FLICK: Rows = [
  '......kkkkkkk...............',
  '....kkqqqqqqqkkkkkkkkk......',
  '...kqqrrRrrrRRqqqqqkkkrkkk..',
  '..kqrrRrrrRrrRrryyrkwkrrrrkk',
  '..krRrrrRrrrrRrryyrkkkrrkk..',
  '..krRrrRrrRrrRrrrrrrrrrk....',
  '..krrRrkkkRRkRRrrrrrrRk.....',
  '..kqrrRrkkkkkkkRRRRRRk......',
  '...krrRrrrrrrk.kkkkkk.......',
  '....kRRrrrRqrrk.............',
  '.....kkkRRkrrk..............',
  '........kk.kk...............',
]
/** Its long feelers, in two sways. */
const SWAY: [number, number][][] = [
  [[20, 2], [21, 1], [22, 0], [23, 0], [24, -1], [25, -1], [26, -1], [27, 0], [25, 7], [26, 7], [27, 8], [28, 9]],
  [[20, 2], [21, 1], [21, 0], [22, -1], [23, -2], [24, -2], [25, -2], [26, -1], [25, 6], [26, 6], [27, 6], [28, 7]],
]
const dots = (list: [number, number][], fill: string) => list.map(([x, y]) => <rect key={`${x},${y}`} x={x} y={y} width={1} height={1} fill={fill} />)
/** The legs' beat, one after another from the back, so a wave runs along them: how far the foot is from the knee. */
const BEAT = [-1, 0, 1, 0]
const step = (n: number) => BEAT[((n % 4) + 4) % 4]

const H = {
  body: pixels(SHRIMP, 0, 4, CHERRY),
  flick: pixels(FLICK, 0, 4, CHERRY),
  sway: SWAY.map((s) => dots(s.map(([x, y]) => [x, y + 4]), '#ff7a6b')),
}
/** How long it swims forward, and the ticks of the flick that brings it back. */
const SWIM = 48
const BACK = [0.25, 0.7, 0.92, 1]

export function Shrimp({ mood, scale = 2, hologram = false, roam = false }: Props) {
  // At rest a feeler sways and its legs stir now and then.
  const frame = useFrame(mood, (tick, still) =>
    mood === 'busy' ? (still ? -1 : tick % (SWIM + BACK.length)) : mood === 'waiting' ? tick % 4 : tick % 16)
  const swims = mood === 'busy' && frame >= 0
  const back = swims ? frame - SWIM : -1
  const flicks = back >= 0 && back < 3
  const beat = swims ? frame : mood === 'idle' && frame > 9 ? frame : 0
  const far = roam ? 17 : 3
  const x = !swims ? 0 : back >= 0 ? far * (1 - BACK[back]) : (far * frame) / SWIM
  const y = swims ? Math.sin((2 * Math.PI * frame) / 16) - 1 : mood === 'waiting' ? -1 : 0
  // Its little claws take turns to bring what they find to its mouth.
  const eats = swims ? Math.floor(frame / 3) % 2 : mood === 'idle' && (frame === 5 || frame === 7) ? 1 : 0
  const sway = mood === 'waiting' ? frame % 2 : Math.floor(Math.max(0, frame) / (swims ? 6 : 8)) % 2
  const leg = (key: string, lx: number, ly: number, reach: number, foot: number) => (
    <g key={key} fill="#f4796c">
      <rect x={lx} y={ly} width={1} height={reach - 1} />
      <rect x={lx + foot} y={ly + reach - 1} width={1} height={1} />
    </g>
  )
  return (
    <Sprite kind="shrimp" label="a cherry shrimp" width={29} {...{ mood, scale, hologram }}>
      <g transform={at(x, y)}>
        {/* The swimmerets under its tail, then its walking legs, then the claws. */}
        {!flicks && [7, 9, 11, 13].map((lx, i) => leg(`s${i}`, lx, 12, 3, step(beat - i)))}
        {[15, 17, 19].map((lx, i) => leg(`w${i}`, lx, 13, 4, flicks ? -1 : step(beat - i - 4)))}
        <g fill="#f4796c">
          <rect x={21} y={12} width={2} height={1} />
          <rect x={eats ? 23 : 22} y={eats ? 11 : 13} width={1} height={1} />
          <rect x={23} y={eats ? 10 : 14} width={1} height={1} />
        </g>
        {flicks ? H.flick : H.body}
        {H.sway[flicks ? 0 : sway]}
      </g>
    </Sprite>
  )
}
