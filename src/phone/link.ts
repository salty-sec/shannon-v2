// The phone's own back end (src-tauri/src/phone.rs): the connection to Shannon at home, and what the device does.
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { Companion, Machine, Palette } from '../settings'
import type { BettyEvent, BoardSnapshot, Profile, Summary, SwarmConfig, SwarmEvent } from '../api'

export interface LinkStatus {
  /** Goes up: the higher one is the newer one. */
  n: number
  paired: boolean
  status: 'connected' | 'connecting' | 'offline' | 'unpaired'
  why: string
  address: string | null
  computer: string | null
  watch: boolean
  autosave: boolean
}

/** A file an agent sent (outbox.rs). */
export interface SentFile {
  id: string
  name: string
  path: string
  from: string
  session: string
  note: string
  size: number
  ts: number
}

export interface HomeState {
  seq: number
  sessions: Summary[]
  swarm: BoardSnapshot | null
  files: SentFile[]
  last_session: { host?: string; cwd?: string; profile?: string; mode?: string; folders?: Record<string, string[]> } | null
  saved_swarm: SwarmConfig | null
  /** What Shannon at home wears and calls the person, for a phone that goes along with it. */
  settings?: { you?: string; palette?: Palette; companion?: Companion | 'none'; machines?: Machine[] }
}

/** Something that happened at home. Its number (`seq`) only goes up. */
export type Push =
  | { event: 'hello'; payload: { protocol: number; shannon: string; computer: string } }
  | { event: 'resync' }
  | { event: 'session'; seq: number; payload: Summary }
  | { event: 'file'; seq: number; payload: SentFile }
  | { event: 'swarm'; seq: number; payload: SwarmEvent }
  | { event: 'betty-event'; seq: number; payload: { session: string; event: BettyEvent } }

const call = <T>(method: string, params: Record<string, unknown> = {}) => invoke<T>('phone_call', { method, params })

/** What Shannon at home is asked to do. */
export const home = {
  state: () => call<HomeState>('state'),
  history: (session: string) => call<{ seq: number; events: BettyEvent[] }>('history', { session }),
  profiles: (host: string) => call<Profile[]>('profiles', { host }),
  start: (s: { cwd: string; profile: string; mode: string; host: string }) => call<string>('start_session', s),
  send: (session: string, message: Record<string, unknown>) => call<null>('send', { session, message }),
  end: (session: string) => call<null>('stop_session', { session }),
  swarmStart: () => call<BoardSnapshot>('swarm_start'),
  swarmStop: () => call<null>('swarm_stop'),
  swarmPost: (to: string, text: string) => call<null>('swarm_post', { to, text }),
  swarmFile: (name: string) => call<string>('swarm_file', { name }),
  fetch: (session: string, path: string) => call<SentFile>('fetch', { session, path }),
  removeFile: (id: string) => call<null>('file_remove', { id }),
}

/** What the phone does itself. */
export const phone = {
  state: () => invoke<LinkStatus>('phone_state'),
  pair: (address: string, code: string) => invoke<LinkStatus>('phone_pair', { address, code }),
  forget: () => invoke<void>('phone_forget'),
  retry: () => invoke<void>('phone_retry'),
  focus: (session: string | null, background: boolean) => invoke<void>('phone_focus', { focus: { session, background } }),
  choose: (choice: 'watch' | 'autosave', on: boolean) => invoke<LinkStatus>('phone_choose', { choice, on }),
  save: (id: string, name: string) => invoke<string>('phone_save', { id, name }),
  saveText: (name: string, text: string) => invoke<string>('phone_save_text', { name, text }),
  open: (uri: string, name: string, share = false) => invoke<void>('phone_open', { uri, name, share }),
  /** Dark, light, or as the phone is set. */
  theme: (theme: 'auto' | 'dark' | 'light') => invoke<void>('phone_theme', { theme }),
  feel: (what: 'tick' | 'done') => invoke<void>('phone_feel', { what }),
  route: () => invoke<string | null>('phone_route'),
}

export const onStatus = (f: (s: LinkStatus) => void): Promise<UnlistenFn> => listen<LinkStatus>('phone-link', (e) => f(e.payload))
export const onPush = (f: (p: Push) => void): Promise<UnlistenFn> => listen<Push>('phone-push', (e) => f(e.payload))
export const onSaved = (f: (s: { id: string; uri?: string; error?: string }) => void): Promise<UnlistenFn> =>
  listen<{ id: string; uri?: string; error?: string }>('phone-saved', (e) => f(e.payload))
export const onDownload = (f: (d: { id: string; got: number; of?: number }) => void): Promise<UnlistenFn> =>
  listen<{ id: string; got: number; of?: number }>('phone-download', (e) => f(e.payload))
