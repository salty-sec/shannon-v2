// The crew: two friends for the snail, in the same 16-bit pixels. Your companion (Settings) keeps you company above the
// message box while the model works, and in a swarm each agent goes as one of them. Glitch is a violet street cat with
// one cyan eye and one cybernetic yellow one (which doesn't blink), a neon collar and a lit tail. The Professor is an
// old scientist with a shock of white hair, a big moustache and glowing glasses.
import type { Companion } from '../settings'
import { Armadillo, Shrimp, Spider } from './Critters'
import { Snail, SnailStage, pixels, useFrame, useScanlines, type Mood, type Rows } from './Snail'

const INK: Record<string, string> = {
  k: '#1a1f2b', w: '#ffffff',
  // the cat: violet fur, its shadow, a pale chest, pink ears and nose, a cyan eye, a yellow eye, a neon collar
  f: '#7d6fd8', F: '#5546a6', l: '#e2dcff', p: '#ff7ab8', e: '#1ef0ff', y: '#fcee0a', n: '#ff2e97',
  // the Professor: white hair and its shadow, skin and its shadow, a navy coat and its shadow
  h: '#eef0f6', H: '#aeb3c6', s: '#f1c9a2', S: '#d49c74', c: '#31375a', C: '#232843',
}

// Glitch, sitting, 20 x 19. Its tail is a layer of its own (two poses), so it can flick.
const CAT: Rows = [
  '..k.........k.......',
  '..kk.......kk.......',
  '..kpk.....kpk.......',
  '..kppkkkkkppk.......',
  '.kfpfffffffpfk......',
  '.kfffffffffffk......',
  '.kfwkefffykyfk......',
  '.kfekefffykyfk......',
  'lkfffllpllfffkl.....',
  'lkffllklkllffkl.....',
  '..kfflllllffk.......',
  '..knnnnynnnnk.......',
  '.kfffflylffffk......',
  '.kfffflllffffk......',
  'kffFflllllfFffk.....',
  'kffFfflllffFffk.....',
  'kffFkllkllkFffk.....',
  'kFFFkllkllkFFFk.....',
  '.kkkkkkkkkkkkk......',
]
const TAIL_UP: Rows = ['..kk..', '.knnk.', 'kffk..', 'kffk..', 'kffk..', 'kffk..', 'kffk..', 'kffk..', 'kffk..', 'kffk..', '.kk...']
const TAIL_FLICK: Rows = ['...kk.', '..knnk', '.kffk.', 'kffk..', 'kffk..', 'kffk..', 'kffk..', 'kffk..', 'kffk..', 'kffk..', '.kk...']
/** The cyan eye shut (the cyber eye stays lit: a wink), and both eyes wide when something needs you. */
const CAT_WINK: Rows = ['fff', 'kkk']
const CAT_WIDE_L: Rows = ['wee', 'eee']
const CAT_WIDE_R: Rows = ['yyy', 'yyy']

// The Professor, head and shoulders, 21 x 20.
const PROF: Rows = [
  '...kk..kk...kk..kk...',
  '..khhkkhhhhhhhkkhhk..',
  '.khhhhhhhhhhhhhhhhhk.',
  'khhHhhhhhhhhhhhhhHhhk',
  'khHhhhssssssssshhhHhk',
  '.khHhhssssssssshhHhk.',
  'khhHhhshhhshhhshhHhhk',
  '.khHhhskkssskkshhHhk.',
  '...khskwekykwekshk...',
  '...khsskkssskksshk...',
  '....kSssssSssssSk....',
  '.....kshhhhhhhsk.....',
  '.....khhHHHHHhhk.....',
  '......kssSsSssk......',
  '....kkcnwssswnckk....',
  '..kcccnwwwpwwwnccck..',
  '.kccccnnwwpwwnncccck.',
  '.kCccccnwwpwwnccccCk.',
  '.kCccccnwwpwwnccccCk.',
  '.kkkkkkkkkkkkkkkkkkk.',
]
/** His eyebrows up, when something needs you. */
const PROF_BROWS_UP: Rows = ['shhhshhhs', 'sssssssss']
/** A light bulb over his head: an idea. */
const BULB: Rows = ['.yyy.', 'yywyy', 'yyyyy', 'yyyyy', '.yyy.', '.kkk.', '.kkk.']

const PX = {
  cat: pixels(CAT, 0, 0, INK),
  tailUp: pixels(TAIL_UP, 14, 8, INK),
  tailFlick: pixels(TAIL_FLICK, 14, 8, INK),
  wink: pixels(CAT_WINK, 3, 6, INK),
  wide: [...pixels(CAT_WIDE_L, 3, 6, INK), ...pixels(CAT_WIDE_R, 9, 6, INK)],
  prof: pixels(PROF, 0, 0, INK),
  browsUp: pixels(PROF_BROWS_UP, 6, 5, INK),
  bulb: pixels(BULB, 8, -9, INK),
}

export function Cat({ mood, scale = 2, hologram = false }: { mood: Mood; scale?: number; hologram?: boolean }) {
  const scan = useScanlines(hologram)
  // At rest its tail flicks for two ticks in twenty and it winks one tick in seventeen; at work the tail goes all the time.
  const frame = useFrame(mood, (tick, still) =>
    ((mood === 'busy' ? !still && tick % 4 < 2 : mood === 'waiting' || tick % 20 >= 18) ? 1 : 0) + (mood === 'idle' && tick % 17 === 16 ? 2 : 0))
  const flick = (frame & 1) === 1
  const wink = (frame & 2) === 2
  return (
    <svg className={`cat ${mood}`} width={20 * scale} height={20 * scale} viewBox="0 -1 20 20" shapeRendering="crispEdges"
      role="img" aria-label="Glitch the cat">
      {scan.defs}
      <g mask={scan.mask}>
        {flick ? PX.tailFlick : PX.tailUp}
        {PX.cat}
        {wink && PX.wink}
        {mood === 'waiting' && PX.wide}
      </g>
    </svg>
  )
}

export function Professor({ mood, scale = 2, hologram = false }: { mood: Mood; scale?: number; hologram?: boolean }) {
  const scan = useScanlines(hologram)
  // At rest an idea comes to him now and then (four ticks in forty-five); something needing you raises his eyebrows.
  const idea = useFrame(mood, (tick) => (mood === 'idle' ? tick % 45 >= 41 : mood === 'waiting') ? 1 : 0) === 1
  return (
    <svg className={`prof ${mood}`} width={21 * scale} height={20 * scale} viewBox="0 0 21 20" shapeRendering="crispEdges"
      overflow="visible" role="img" aria-label="the Professor">
      {scan.defs}
      <g mask={scan.mask}>
        {PX.prof}
        {mood === 'waiting' && PX.browsUp}
        {idea && PX.bulb}
      </g>
    </svg>
  )
}

/** A sum for the Professor's thoughts, in the notes' pixels: π, Σ or a plus. */
const SUMS: Rows[] = [
  ['xxxxx', '.x.x.', '.x.x.', '.x.x.', '.x..x'],
  ['xxxxx', '.x...', '..x..', '.x...', 'xxxxx'],
  ['..x..', '..x..', 'xxxxx', '..x..', '..x..'],
]
/** A heart, in the notes' pixels: the cat, content. */
const HEART: Rows = ['.x.x.', 'xxxxx', 'xxxxx', '.xxx.', '..x..']
/** A bubble: the shrimp. */
const BUBBLE: Rows = ['.xxx.', 'x...x', 'x.x.x', 'x...x', '.xxx.']
function Glyph({ rows, scale = 2 }: { rows: Rows; scale?: number }) {
  return (
    <svg className="crew-sum" width={5 * scale} height={5 * scale} viewBox="0 0 5 5" shapeRendering="crispEdges" aria-hidden="true">
      {rows.flatMap((row, j) => [...row].map((ch, i) => (ch === 'x' ? <rect key={`${i},${j}`} x={i} y={j} width={1} height={1} fill="currentColor" /> : null)))}
    </svg>
  )
}

// ── Your companion ─────────────────────────────────────────────────────────────

/** The crew, with a name and a few words each. */
export const COMPANIONS: [Companion, string, string][] = [
  ['snail', 'Shannon', 'the snail'],
  ['cat', 'Glitch', 'a street cat with a cyber eye'],
  ['professor', 'The Professor', 'wild hair, glowing glasses'],
  ['armadillo', 'Armadillo', 'rolls up to think'],
  ['spider', 'Jumping spider', 'hops after flies'],
  ['shrimp', 'Cherry shrimp', 'never stops paddling'],
]

/** One of the crew, by name. */
export function Buddy({ who, mood, scale = 2, hologram = false }: { who: Companion; mood: Mood; scale?: number; hologram?: boolean }) {
  if (who === 'cat') return <Cat mood={mood} scale={scale} hologram={hologram} />
  if (who === 'professor') return <Professor mood={mood} scale={scale} hologram={hologram} />
  if (who === 'armadillo') return <Armadillo mood={mood} scale={scale} hologram={hologram} />
  if (who === 'spider') return <Spider mood={mood} scale={scale} hologram={hologram} />
  if (who === 'shrimp') return <Shrimp mood={mood} scale={scale} hologram={hologram} />
  return <Snail mood={mood} scale={scale} hologram={hologram} />
}

/**
 * The stage above the message box: your companion while the model works. The snail scoots and dances; the cat's tail
 * goes and hearts float up; the Professor's sums float up; the armadillo rolls to and fro, the spider hops after a fly,
 * and the shrimp swims, with bubbles. When something needs you: the "!", or his light bulb.
 */
export function CompanionStage({ who, mood }: { who: Companion; mood: Mood }) {
  if (who === 'snail') return <SnailStage mood={mood} />
  if (who === 'armadillo' || who === 'spider' || who === 'shrimp') {
    const Critter = { armadillo: Armadillo, spider: Spider, shrimp: Shrimp }[who]
    return (
      <span className={`crew-stage roams ${who} ${mood}`}>
        <Critter mood={mood} roam />
        {mood === 'busy' && who === 'shrimp' && ['s1', 's2'].map((n) => <span key={n} className={`crew-float ${n}`}><Glyph rows={BUBBLE} scale={n === 's1' ? 2 : 1} /></span>)}
        {mood === 'waiting' && <span className="snail-alert" aria-hidden="true">!</span>}
      </span>
    )
  }
  const floats: [Rows, string][] = who === 'cat' ? [[HEART, 's1'], [HEART, 's2']] : [[SUMS[0], 's1'], [SUMS[1], 's2'], [SUMS[2], 's3']]
  return (
    <span className={`crew-stage ${who} ${mood}`}>
      <Buddy who={who} mood={mood} />
      {mood === 'busy' && floats.map(([rows, n]) => <span key={n} className={`crew-float ${n}`}><Glyph rows={rows} /></span>)}
      {mood === 'waiting' && who === 'cat' && <span className="snail-alert" aria-hidden="true">!</span>}
    </span>
  )
}
