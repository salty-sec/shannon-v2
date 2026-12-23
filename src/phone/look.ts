// How the phone looks: Shannon's own palettes, lights and companions. It wears what Shannon at home wears until it is
// given a look of its own. The parts it shares with the desktop read the desktop's settings store, so the look is put
// there too (and never written to a settings file: that one belongs to the computer).
import { addGrain, useStill } from '../appearance'
import { settings, type Companion, type Palette } from '../settings'
import { kept } from '../store'
import { phone, type HomeState } from './link'

interface Chosen {
  /** null: the computer's. */
  palette: Palette | null
  companion: Companion | 'none' | null
  theme: 'auto' | 'dark' | 'light'
  glow: number
  motion: boolean
}
export const chosen = kept<Chosen>('phone.look', { palette: null, companion: null, theme: 'auto', glow: 100, motion: true })
/** What the computer wore when last heard from, so the app opens in the right colours. */
const worn = kept<{ palette: Palette; companion: Companion | 'none'; you: string }>('phone.home', { palette: 'aurora', companion: 'snail', you: '' })

export function wear(s: HomeState['settings']) {
  if (s) worn.set((w) => ({ palette: s.palette ?? w.palette, companion: s.companion ?? w.companion, you: s.you ?? '' }))
}

const root = document.documentElement
/** Android's own setting for people who want things to hold still. */
const lessMotion = matchMedia('(prefers-reduced-motion: reduce)')
function dress() {
  const c = chosen.get()
  const w = worn.get()
  const palette = c.palette ?? w.palette
  settings.set((s) => ({ ...s, you: w.you, companion: c.companion ?? w.companion, look: { ...s.look, palette, theme: c.theme, glow: c.glow, motion: c.motion } }))
  root.dataset.palette = palette
  root.dataset.motion = c.motion && !lessMotion.matches ? 'on' : 'off'
  root.style.setProperty('--glow', String(c.glow / 100))
}

/** Put on a palette: it spreads over the screen from where the finger was. */
export function pickPalette(palette: Palette, x: number, y: number) {
  const change = () => chosen.set((c) => ({ ...c, palette }))
  if (!chosen.get().motion || lessMotion.matches || !document.startViewTransition) return change()
  root.style.setProperty('--x', `${x}px`)
  root.style.setProperty('--y', `${y}px`)
  document.startViewTransition(change)
}

declare global {
  interface Window {
    /** What the system's bars cover of the page (MainActivity.kt). */
    ShannonEdges?: { top(): number; bottom(): number; fresh?(): void }
  }
}

export function startLook() {
  root.dataset.window = 'maximized'
  root.dataset.glass = 'clear'
  dress()
  chosen.on(dress)
  worn.on(dress)
  lessMotion.addEventListener('change', dress)
  // From light to dark in one go: buttons that fade to their new colour would be dark on dark for a moment.
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
    root.classList.add('turning')
    setTimeout(() => root.classList.remove('turning'), 120)
  })
  addGrain()
  // A finger doesn't hover: what it last touched would stay lit.
  if (matchMedia('(hover: none)').matches)
    for (const sheet of document.styleSheets)
      for (let i = sheet.cssRules.length - 1; i >= 0; i--) {
        const rule = sheet.cssRules[i]
        if (rule instanceof CSSStyleRule && rule.selectorText.includes(':hover')) {
          const rest = rule.selectorText.split(/,(?![^(]*\))/).filter((s) => !s.includes(':hover')).join(',')
          if (rest) rule.selectorText = rest
          else sheet.deleteRule(i)
        }
      }
  const edges = () => {
    root.style.setProperty('--top', `${window.ShannonEdges?.top() ?? 0}px`)
    root.style.setProperty('--bottom', `${window.ShannonEdges?.bottom() ?? 0}px`)
  }
  edges()
  addEventListener('edges', edges)
  // The keyboard takes a good part of the height: the tabs make room for what is being typed.
  let tallest = innerHeight
  addEventListener('resize', () => {
    tallest = Math.max(tallest, innerHeight)
    root.dataset.typing = innerHeight < tallest * 0.78 ? 'yes' : 'no'
  })
}

/** A tick under the finger. */
export const feel = (what: 'tick' | 'done' = 'tick') => void phone.feel(what).catch(() => {})
export { useStill }
