// The person's settings: how Shannon looks, their computers, and what conversations start with. Kept by the back end in
// ~/.config/shannon-v2/settings.json; a copy of the look in the window's own storage lets it come up in the right
// colours before the file has been read.
import { api, type SwarmConfig, type VoiceConfig } from './api'
import { store } from './store'

export type Palette = 'signal' | 'aurora' | 'dusk' | 'slate' | 'cyberpunk'
export type Glass = 'clear' | 'frosted' | 'solid'
export type Companion = 'snail' | 'cat' | 'professor' | 'armadillo' | 'spider' | 'shrimp'

export interface Look {
  palette: Palette
  theme: 'auto' | 'dark' | 'light'
  /** How much of the desktop comes through the window. */
  glass: Glass
  /** How strong the coloured lights are, in percent. */
  glow: number
  /** The interface's text size, in pixels. */
  text: number
  motion: boolean
}

export interface Machine {
  /** What it's called in Shannon. */
  name: string
  /** Its SSH destination; empty for this computer. */
  host: string
}

export interface Settings {
  look: Look
  /** What the person wants to be called; the models are told it. */
  you: string
  voice: VoiceConfig
  machines: Machine[]
  /** Computers don't go to sleep by themselves while an agent works. */
  awake: boolean
  /** The model's thinking in a conversation: open while it streams, always folded, or left out. */
  thinking: 'live' | 'folded' | 'hidden'
  companion: Companion | 'none'
  notify: boolean
  sound: boolean
  /** The preview opens the page the model is working on by itself. */
  follow: boolean
}

export const DEFAULT_LOOK: Look = { palette: 'signal', theme: 'auto', glass: 'clear', glow: 100, text: 14, motion: true }
const DEFAULTS: Settings = {
  look: DEFAULT_LOOK,
  you: '',
  voice: { url: '', start: '', stop: '', model: '' },
  machines: [{ name: 'This computer', host: '' }],
  awake: true,
  thinking: 'live',
  companion: 'snail',
  notify: true,
  sound: true,
  follow: true,
}

function lookKept(): Look {
  try {
    return { ...DEFAULT_LOOK, ...JSON.parse(localStorage.getItem('shannon.look') ?? '{}') }
  } catch {
    return DEFAULT_LOOK
  }
}

export const settings = store<Settings>({ ...DEFAULTS, look: lookKept() })

let saving = 0
export function change(part: Partial<Settings>) {
  settings.set((s) => ({ ...s, ...part }))
  try {
    localStorage.setItem('shannon.look', JSON.stringify(settings.get().look))
  } catch {
    // The settings file still has it.
  }
  clearTimeout(saving)
  saving = window.setTimeout(() => void api.saveConfig('settings', settings.get()), 300)
}
export const changeLook = (part: Partial<Look>) => change({ look: { ...settings.get().look, ...part } })

/** Read the settings file. The first time there is none, and the computers of the last swarm are taken over. */
export async function loadSettings() {
  const saved = await api.loadConfig<Partial<Settings>>('settings')
  if (saved) {
    const machines = saved.machines?.length ? saved.machines : DEFAULTS.machines
    settings.set({ ...DEFAULTS, ...saved, machines, look: { ...DEFAULT_LOOK, ...saved.look }, voice: { ...DEFAULTS.voice, ...saved.voice } })
    return
  }
  const swarm = await api.loadConfig<SwarmConfig>('swarm')
  const machines = [...DEFAULTS.machines]
  for (const a of swarm?.agents ?? []) {
    if (a.host && !machines.some((m) => m.host === a.host)) machines.push({ name: a.machine || a.host, host: a.host })
    else if (!a.host && a.machine) machines[0] = { name: a.machine, host: '' }
  }
  if (machines.length > 1 || machines[0].name !== DEFAULTS.machines[0].name) change({ machines })
}

export const machineName = (host: string) => settings.get().machines.find((m) => m.host === host)?.name ?? (host || 'This computer')
