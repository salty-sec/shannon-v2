// The back end's commands and events (src-tauri/src/lib.rs), typed for the interface.
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

/** One of Betty's events (docs/protocol.md in Betty's repository). */
export type BettyEvent = { type: string; [k: string]: any }

export interface Profile {
  name: string
  display?: string
  api?: string
  base_url?: string
  model?: string
  context?: number
  max_reply?: number
  vision?: boolean
  efforts?: string[]
  effort?: string
  source?: string
  error?: string
}

export interface AgentSpec {
  name: string
  role: 'coordinator' | 'worker'
  host: string
  machine: string
  profile: string
  workdir: string
  model: string
}

export interface SwarmConfig {
  agents: AgentSpec[]
  stall_minutes: number
}

export interface BoardAgent {
  name: string
  role: string
  machine: string
  model: string
  status: 'starting' | 'idle' | 'working' | 'stalled' | 'down' | 'error' | 'stopped'
  detail: string
  context_used: number
  context_max: number
  last_heard: number
  question: { id: string; text: string; options: string[]; to: string } | null
  session: string
}

export interface BoardMessage {
  id: number
  ts: number
  from: string
  to: string
  text: string
  kind: 'message' | 'system' | 'question' | 'answer'
}

export interface BoardFile {
  name: string
  by: string
  ts: number
  size: number
}

export interface Activity {
  ts: number
  what: string
  text: string
}

export interface BoardSnapshot {
  agents: BoardAgent[]
  messages: BoardMessage[]
  files: BoardFile[]
  activity: Record<string, Activity[]>
}

export type SwarmEvent =
  | { type: 'started'; snapshot: BoardSnapshot }
  | { type: 'stopped' }
  | { type: 'agent'; agent: BoardAgent }
  | { type: 'message'; message: BoardMessage }
  | { type: 'file'; file: BoardFile }
  | { type: 'activity'; agent: string; what: string; text: string; ts: number }

/** A conversation in a line (hub.rs), kept up to date as it goes. `gone` when it was ended. */
export interface Summary {
  id: string
  gone?: boolean
  title: string
  cwd: string
  profile: string
  host: string
  mode: string
  model: string
  topic: string
  last: string
  busy: boolean
  waiting: { kind: 'approval' | 'question' | 'plan'; id: string; text: string } | null
  ended: boolean
  context_used: number
  context_max: number
  at: number
}

/** The phone link as the window shows it (link.rs). */
export interface LinkState {
  enabled: boolean
  listening: boolean
  error: string
  port: number
  addresses: { address: string; name: string; vpn: boolean }[]
  phones: { id: string; name: string; paired: number }[]
}

export const api = {
  profiles: (host?: string) => invoke<Profile[]>('profiles', { host: host || null }),
  startSession: (a: { cwd: string; profile: string; mode?: string; host?: string; resume?: string }) =>
    invoke<string>('start_session', { cwd: a.cwd, profile: a.profile, mode: a.mode ?? null, host: a.host || null, resume: a.resume ?? null }),
  send: (session: string, message: Record<string, unknown>) => invoke<void>('send', { session, message }),
  stopSession: (session: string) => invoke<void>('stop_session', { session }),
  swarmStart: (config: SwarmConfig) => invoke<BoardSnapshot>('swarm_start', { config }),
  swarmStop: () => invoke<void>('swarm_stop'),
  swarmState: () => invoke<BoardSnapshot | null>('swarm_state'),
  swarmPost: (to: string, text: string) => invoke<void>('swarm_post', { to, text }),
  swarmFile: (name: string) => invoke<string>('swarm_file', { name }),
  loadConfig: <T>(name: string) => invoke<T | null>('load_config', { name }),
  saveConfig: (name: string, value: unknown) => invoke<void>('save_config', { name, value }),
  linkState: () => invoke<LinkState>('link_state'),
  linkEnable: (on: boolean) => invoke<LinkState>('link_enable', { on }),
  linkCode: () => invoke<string>('link_code'),
  linkForget: (id: string) => invoke<LinkState>('link_forget', { id }),
  home: () => invoke<string>('home'),
}

export const onBetty = (f: (session: string, event: BettyEvent) => void): Promise<UnlistenFn> =>
  listen<{ session: string; event: BettyEvent }>('betty-event', (e) => f(e.payload.session, e.payload.event))

export const onSwarm = (f: (event: SwarmEvent) => void): Promise<UnlistenFn> => listen<SwarmEvent>('swarm', (e) => f(e.payload))

export const onSession = (f: (s: Summary) => void): Promise<UnlistenFn> => listen<Summary>('session', (e) => f(e.payload))

/** A phone was paired. */
export const onLink = (f: () => void): Promise<UnlistenFn> => listen('link', () => f())
