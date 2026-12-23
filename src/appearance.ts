// Dresses the window in the look the settings ask for: attributes and a few variables on the page's root, which the
// stylesheets read, and the desktop's blur behind the window (src-tauri/src/glass.rs).
import { useSyncExternalStore } from 'react'
import { api } from './api'
import { settings, type Look, type Palette } from './settings'

/** The palettes, in the order Settings shows them, with a few words on each. */
export const PALETTES: [Palette, string, string][] = [
  ['signal', 'Signal', 'Graphite, cyan and amber'],
  ['aurora', 'Aurora', 'An indigo night, in violet'],
  ['dusk', 'Dusk', 'Plum, rose and gold'],
  ['slate', 'Slate', 'Plain grey and blue'],
  ['cyberpunk', 'Cyberpunk', 'Neon on black'],
]

const root = document.documentElement
const lessMotion = matchMedia('(prefers-reduced-motion: reduce)')
const heard = (notify: () => void) => {
  const off = settings.on(notify)
  lessMotion.addEventListener('change', notify)
  return () => (off(), lessMotion.removeEventListener('change', notify))
}
export const usePalette = (): Palette => settings.use().look.palette
/** Things should hold still: the system asks for less motion, or Settings does. */
export const useStill = (): boolean => useSyncExternalStore(heard, () => lessMotion.matches || !settings.get().look.motion)

const inApp = '__TAURI_INTERNALS__' in window
let worn: Look | null = null
let maximized = false

function dress(look: Look) {
  const change = () => {
    root.dataset.palette = look.palette
    root.dataset.glass = look.glass
    root.dataset.motion = look.motion ? 'on' : 'off'
    root.style.setProperty('--glow', String(look.glow / 100))
    root.style.fontSize = `${look.text}px`
  }
  // A new palette fades across, where the web view can.
  if (worn && worn.palette !== look.palette && look.motion && !lessMotion.matches && document.startViewTransition) document.startViewTransition(change)
  else change()
  if (inApp && worn?.theme !== look.theme) void theme()
  const reglass = worn?.glass !== look.glass
  worn = look
  if (reglass) void behind()
}

/** The rounding of the window's corners, in pixels: none when it fills the screen. */
const corner = () => (maximized ? 0 : 12)

/** Ask for the blur behind the window, for its present size. Without one, the ground is kept nearly solid (styles.css). */
async function behind() {
  const on = settings.get().look.glass !== 'solid'
  const does = await api.glass(on, corner()).catch(() => false)
  root.dataset.behind = on && does ? 'blurred' : 'none'
}

/** Dark or light, as Settings says; for "as the system", what the desktop itself is set to. */
async function theme() {
  const { getCurrentWindow } = await import('@tauri-apps/api/window')
  const dark = settings.get().look.theme === 'auto' ? await api.desktopDark().catch(() => null) : settings.get().look.theme === 'dark'
  await getCurrentWindow().setTheme(dark === null ? null : dark ? 'dark' : 'light').catch(() => {})
}

export async function startAppearance() {
  dress(settings.get().look)
  settings.on(() => settings.get().look !== worn && dress(settings.get().look))
  addGrain()
  if (!inApp) return
  const { getCurrentWindow } = await import('@tauri-apps/api/window')
  const w = getCurrentWindow()
  const sized = async () => {
    maximized = (await w.isMaximized()) || (await w.isFullscreen())
    root.dataset.window = maximized ? 'maximized' : 'floating'
    void behind()
  }
  void sized()
  // The desktop may have changed its mind about dark and light in the meantime.
  window.addEventListener('focus', () => settings.get().look.theme === 'auto' && void theme())
  void w.onResized(() => void sized())
}

/** The grain's tile, in CSS pixels, and how strongly it's laid over the lights (out of 255). */
const GRAIN_TILE = 128
const GRAIN_ALPHA = 5

/**
 * A faint grain over the lights behind the glass. A dark light spread across a whole window has only a few dozen
 * shades to step through, and each step shows as a ring; a random shade or two per pixel hides the steps.
 */
export function addGrain() {
  const ratio = window.devicePixelRatio || 1
  const side = Math.max(1, Math.round(GRAIN_TILE * ratio))
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = side
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  const image = ctx.createImageData(side, side)
  for (let i = 0; i < image.data.length; i += 4) {
    image.data[i] = Math.random() * 256
    image.data[i + 1] = Math.random() * 256
    image.data[i + 2] = Math.random() * 256
    image.data[i + 3] = GRAIN_ALPHA
  }
  ctx.putImageData(image, 0, 0)
  root.style.setProperty('--grain', `url(${canvas.toDataURL()})`)
}
