// Voice input, as the interface sees it: the back end records and has the speech server write it down
// (src-tauri/src/voice.rs); here is what's going on, for the message box that asked.
import { api, onVoice } from './api'
import { settings } from './settings'
import { store } from './store'

export interface VoiceState {
  /** listening: talk now. writing: it's being written down. */
  state: 'off' | 'listening' | 'writing'
  /** The speech server is being started, which writing it down waits for. */
  starting: boolean
  /** Who asked: a message box, or Settings. */
  by: symbol | null
  since: number
}
const OFF: VoiceState = { state: 'off', starting: false, by: null, since: 0 }
export const voice = store<VoiceState>(OFF)

/** The last couple of seconds' loudness, 0 to 1, newest last. */
export const LEVELS = 48
export const levels = store<number[]>(Array(LEVELS).fill(0))
/** Set while a recording has reached its longest: whoever asked finishes it. */
export const full = store(false)

let heard = false
function hear() {
  if (heard) return
  heard = true
  void onVoice((e) => {
    if (e.level !== undefined) levels.set((l) => [...l.slice(1), e.level!])
    if (e.starting) voice.set((v) => (v.state === 'writing' ? { ...v, starting: true } : v))
    if (e.full) full.set(true)
  })
}

export const voiceReady = () => !!settings.get().voice.url.trim()

export async function listen(by: symbol) {
  hear()
  if (voice.get().state !== 'off') await forget()
  levels.set(Array(LEVELS).fill(0))
  full.set(false)
  voice.set({ state: 'listening', starting: false, by, since: Date.now() })
  try {
    await api.voiceListen(settings.get().voice)
  } catch (e) {
    if (voice.get().by === by) voice.set(OFF)
    throw e
  }
}

/** Stop listening: what was said, or null when it was dropped meanwhile. */
export async function finish(by: symbol): Promise<string | null> {
  const now = voice.get()
  if (now.by !== by || now.state !== 'listening') return null
  const mine: VoiceState = { state: 'writing', starting: false, by, since: Date.now() }
  voice.set(mine)
  try {
    const said = await api.voiceFinish(settings.get().voice)
    return voice.get().since === mine.since ? said : null
  } catch (e) {
    if (voice.get().since === mine.since) throw e
    return null
  } finally {
    if (voice.get().since === mine.since) voice.set(OFF)
  }
}

/** Drop it: nothing of it is kept. */
export async function forget() {
  voice.set(OFF)
  await api.voiceForget().catch(() => {})
}
