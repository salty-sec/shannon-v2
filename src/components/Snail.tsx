// Shannon the snail, the app's mascot, in 16-bit pixels: local models take their time, and so does it. It dances
// while the model works, stretches up when something needs you, and blinks while it waits. With reduced motion
// asked for (the system setting, or Settings › Motion off), it holds still. In Cyberpunk it wears shades, which
// catch the light where it would blink, and on the welcome screen it's a hologram, in scanlines.
import { useEffect, useId, useRef, useState } from 'react'
import { usePalette, useStill } from '../appearance'

/** An amber shell and a cyan body (Shannon's two signal colours), outlined in dark ink. */
const INK: Record<string, string> = {
  k: '#1a1f2b', s: '#f2b24c', S: '#c27f22', h: '#ffe2a1', b: '#8fe6f2', B: '#4fb3c6', w: '#ffffff', c: '#ff9fb6',
  g: '#ff2e97',
}

export type Rows = readonly string[]

// The sprite is 26 x 19 pixels, in layers that move against each other. '.' is see-through.
const FOOT: Rows = [
  '..kkk.....................',
  '.kbbbkkkkkkkkkkkkkkkkkkk..',
  'kbbbbbbbbbbbbbbbbbbbbbbbk.',
  '.kBBBBBBBBBBBBBBBBBBBBBk..',
  '..kkkkkkkkkkkkkkkkkkkkk...',
]
const HEAD: Rows = [
  '.kkkkkkk..',
  'kbbbbbbbk.',
  'kbbbbbbbbk',
  'kbbbbbcbbk',
  'kbbbbbbbkk',
  'kbbbbbbbk.',
  'kbbbbbbbk.',
]
const SHELL: Rows = [
  '....kkkkk....',
  '..kkhhssskk..',
  '.khhsssssssk.',
  '.khsSSSSSSsk.',
  'khssSsssssSsk',
  'khsSsSSSSsSsk',
  'kssSsSssSsSsk',
  'kssSsSsSSsSsk',
  'kssSsSsssSssk',
  'kssSsSSSSSssk',
  '.ksSssssssssk',
  '.kSSSSSSSSSk.',
  '..kkkkkkkkk..',
]
const EYES_OPEN: Rows = ['.kk...kk.', 'kwkk.kwkk', 'kwwk.kwwk', '.kk...kk.']
const EYES_SHUT: Rows = ['.........', '.........', 'kkkk.kkkk', '.........']
/** Cyberpunk's shades: two dark lenses on a bridge, a neon glint in each, which flashes white now and then. */
const SHADES: Rows = ['.........', 'kkkkkkkkk', 'kgkk.kgkk', '.kk...kk.']
const SHADES_SHINE: Rows = ['.........', 'kkkkkkkkk', 'kwkk.kwkk', '.kk...kk.']
/** The stalks' tops, which lean with the eyes, and their bottoms, which stay put (the last row hides behind the head). */
const STALK_TOP: Rows = ['..B...B..', '..B...B..']
const STALK_FOOT: Rows = ['..B...B..', '..B...B..', '..B...B..']

/** A sprite's rows as rects, one per run of a colour; '.' is see-through. The crew (Crew.tsx) passes its own inks. */
export function pixels(rows: Rows, x: number, y: number, ink: Record<string, string> = INK) {
  const out: React.ReactElement[] = []
  rows.forEach((row, j) => {
    for (let i = 0; i < row.length; ) {
      const ch = row[i]
      let n = 1
      while (row[i + n] === ch) n++
      if (ch !== '.') out.push(<rect key={`${x + i},${y + j}`} x={x + i} y={y + j} width={n} height={1} fill={ink[ch]} />)
      i += n
    }
  })
  return out
}

const PX = {
  foot: pixels(FOOT, 0, 14),
  body: [...pixels(HEAD, 15, 8), ...pixels(SHELL, 2, 2)],
  stalkFoot: pixels(STALK_FOOT, 15, 6),
  open: [...pixels(EYES_OPEN, 15, 0), ...pixels(STALK_TOP, 15, 4)],
  shut: [...pixels(EYES_SHUT, 15, 0), ...pixels(STALK_TOP, 15, 4)],
  shades: [...pixels(SHADES, 15, 0), ...pixels(STALK_TOP, 15, 4)],
  shine: [...pixels(SHADES_SHINE, 15, 0), ...pixels(STALK_TOP, 15, 4)],
}

/** A pose: the body sinks (1), the eyes rise (-1), the eye stalks lean left (-1) or right (1). */
interface Pose { sink: number; rise: number; lean: number }
const REST: Pose = { sink: 0, rise: 0, lean: 0 }
const ALERT: Pose = { sink: 0, rise: -1, lean: 0 }
const DANCE: Pose[] = [
  REST, { sink: 1, rise: 0, lean: -1 }, REST, { sink: 0, rise: -1, lean: 1 },
  REST, { sink: 1, rise: 0, lean: 1 }, REST, { sink: 0, rise: -1, lean: -1 },
]

export type Mood = 'idle' | 'busy' | 'waiting'

/**
 * The sprites' clock: a tick every 300 ms at rest (for blinks and the like), every 150 ms while the model works (the
 * dance). Holding still (reduced motion, Settings › Motion off), only the tick at rest runs. frameOf turns a tick
 * into the picture to draw (a number); the sprite renders only when that changes, so one that's resting costs
 * almost nothing between its blinks.
 */
export function useFrame(mood: Mood, frameOf: (tick: number, still: boolean) => number): number {
  const still = useStill()
  const of = useRef(frameOf)
  of.current = frameOf
  const [frame, setFrame] = useState(() => frameOf(0, still))
  useEffect(() => {
    let tick = 0
    setFrame(of.current(0, still))
    if (still && mood !== 'idle') return
    const timer = setInterval(() => setFrame(of.current(++tick, still)), mood === 'busy' ? 150 : 300)
    return () => clearInterval(timer)
  }, [mood, still])
  return frame
}

/**
 * A hologram's scanlines, as a mask inside the sprite, a row of pixels at a time (bright for three quarters, dim for
 * the last), so a glow put on the whole sprite isn't cut off at its edges. Returns the defs and the mask to wear.
 */
export function useScanlines(on: boolean): { defs: React.ReactElement | null; mask: string | undefined } {
  const id = `scan${useId().replace(/[^a-zA-Z0-9]/g, '')}`
  if (!on) return { defs: null, mask: undefined }
  return {
    mask: `url(#${id})`,
    defs: (
      <defs>
        <pattern id={`${id}p`} width="1" height="1" patternUnits="userSpaceOnUse">
          <rect width="1" height="0.75" fill="#fff" />
          <rect y="0.75" width="1" height="0.25" fill="#616161" />
        </pattern>
        <mask id={id} maskUnits="userSpaceOnUse" x="-4" y="-12" width="40" height="36">
          <rect x="-4" y="-12" width="40" height="36" fill={`url(#${id}p)`} />
        </mask>
      </defs>
    ),
  }
}

export function Snail({ mood, scale = 2, hologram = false }: { mood: Mood; scale?: number; hologram?: boolean }) {
  const shades = usePalette() === 'cyberpunk'
  const scan = useScanlines(hologram)
  // The frame: a step of the dance (0 and up), a blink (-1), or still (-2). At rest it blinks for one tick in
  // fourteen: about every four seconds (in shades, the glint flashes instead).
  const frame = useFrame(mood, (tick, still) => (mood === 'busy' && !still ? tick % DANCE.length : mood === 'idle' && tick % 14 === 13 ? -1 : -2))
  const pose = frame >= 0 ? DANCE[frame] : mood === 'waiting' ? ALERT : REST
  const blink = frame === -1
  const eyes = shades ? (blink ? PX.shine : PX.shades) : blink ? PX.shut : PX.open
  return (
    <svg className={`snail ${mood}`} width={26 * scale} height={20 * scale} viewBox="0 -1 26 20" shapeRendering="crispEdges"
      role="img" aria-label={mood === 'busy' ? 'Shannon the snail, dancing while the model works' : 'Shannon the snail'}>
      {scan.defs}
      <g mask={scan.mask}>
        <g>{PX.foot}</g>
        <g transform={`translate(0 ${pose.sink + pose.rise})`}>{PX.stalkFoot}</g>
        <g transform={`translate(0 ${pose.sink})`}>{PX.body}</g>
        <g transform={`translate(${pose.lean} ${pose.sink + pose.rise})`}>{eyes}</g>
      </g>
    </svg>
  )
}

/** A music note, in the same pixels, for the dance. */
const NOTE: Rows = ['..xx.', '..x.x', '..x..', 'xxx..', 'xxx..']
export function Note({ scale = 2 }: { scale?: number }) {
  return (
    <svg className="snail-note" width={5 * scale} height={5 * scale} viewBox="0 0 5 5" shapeRendering="crispEdges" aria-hidden="true">
      {NOTE.flatMap((row, j) => [...row].map((ch, i) => (ch === 'x' ? <rect key={`${i},${j}`} x={i} y={j} width={1} height={1} fill="currentColor" /> : null)))}
    </svg>
  )
}

/** The snail on its strip of floor: it scoots back and forth while the model works, with notes floating up. */
export function SnailStage({ mood }: { mood: Mood }) {
  return (
    <span className={`snail-stage ${mood}`}>
      <SnailWalker mood={mood} />
    </span>
  )
}

/** The snail with its notes or its alert, scooting (the stage's CSS moves it). Cyberpunk's crew stage uses it too. */
export function SnailWalker({ mood }: { mood: Mood }) {
  return (
      <span className="snail-walker">
        <Snail mood={mood} />
        {mood === 'busy' && (
          <>
            <span className="snail-float n1"><Note /></span>
            <span className="snail-float n2"><Note /></span>
          </>
        )}
        {mood === 'waiting' && <span className="snail-alert" aria-hidden="true">!</span>}
      </span>
  )
}
