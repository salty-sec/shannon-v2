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
  /** Its server answered when asked: null when it's out on the internet, and wasn't asked. */
  up?: boolean | null
  /** How its server is looked after, when Betty can start or stop it, and the commands that do it. */
  server?: { start: boolean; stop: boolean; start_command?: string; stop_command?: string } | null
}

/** A conversation Betty has saved. */
export interface Saved {
  id: string
  cwd: string
  model: string
  /** When it last changed (seconds since the epoch). */
  changed: number
  requests: number
  /** The first thing said in it (the start of it). */
  first: string
  /** The branch of the worktree it worked in, when it had one of its own. */
  worktree?: string | null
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
  /** What the person wants to be called. */
  person?: string
  stall_minutes: number
}

export interface BoardAgent {
  /** What Shannon knows it by; what everyone calls it, which can change; and its place in the team. */
  name: string
  called: string
  seat: number
  role: string
  machine: string
  model: string
  status: 'starting' | 'idle' | 'working' | 'recovering' | 'stalled' | 'down' | 'error' | 'stopped'
  /** When that began (seconds since the epoch). */
  since: number
  detail: string
  /** What went wrong, in full, for whoever wants to read it. */
  why: string
  /** What only the person can do about it: sign in to its computer, or say how its model server is started. */
  needs: '' | 'sign-in' | 'setup'
  context_used: number
  context_max: number
  last_heard: number
  /** How fast it is: tokens written in a second, and seconds for a step of its work. Null until it has worked. */
  pace?: { writes: number; step: number } | null
  /** Whether it can open web pages (its Betty found a browser there); null until it has said which tools it has. */
  pages?: boolean | null
  question: { id: string; text: string; options: string[]; to: string } | null
  session: string
  /** Where it runs (its computer's SSH destination, empty for this one), and with which profile. */
  host: string
  profile: string
}

export interface BoardMessage {
  id: number
  ts: number
  from: string
  to: string
  text: string
  kind: 'message' | 'system' | 'note' | 'question' | 'answer' | 'task'
  task?: number
  /** The agents who have read it (an older Shannon doesn't say). */
  read?: string[]
}

/** A piece of work on the team's shared list. */
export interface BoardTask {
  id: number
  title: string
  detail: string
  /** Who does it; empty while it is open, for whoever is free. */
  owner: string
  by: string
  /** `dropped`: it isn't needed any more. */
  status: 'todo' | 'doing' | 'done' | 'blocked' | 'dropped'
  note: string
  /** The tasks that have to be done first, and the board files it makes or changes (an older Shannon says neither). */
  after?: number[]
  files?: string[]
  ts: number
  /** When somebody began with it; 0 before that. */
  began?: number
  updated: number
}

export interface BoardFile {
  name: string
  by: string
  ts: number
  /** In bytes. */
  size: number
  /** Whether it can be shown as text. */
  text: boolean
}

export interface Activity {
  ts: number
  what: string
  text: string
}

export interface BoardSnapshot {
  agents: BoardAgent[]
  messages: BoardMessage[]
  tasks?: BoardTask[]
  files: BoardFile[]
  activity: Record<string, Activity[]>
}

export type SwarmEvent =
  | { type: 'started'; snapshot: BoardSnapshot }
  | { type: 'stopped' }
  | { type: 'agent'; agent: BoardAgent }
  | { type: 'message'; message: BoardMessage }
  | { type: 'file'; file: BoardFile }
  | { type: 'task'; task: BoardTask }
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

/** The speech-to-text server that writes down what's said into the microphone. */
export interface VoiceConfig {
  /** Its address; empty when voice input isn't set up. */
  url: string
  start: string
  stop: string
  model: string
}

/** An MCP server in a computer's Betty settings. */
export interface ToolServer {
  name: string
  /** Its name in the registry, when it was added from there. */
  from: string
  /** It is a service somewhere else, rather than a program that runs on that computer. */
  online: boolean
  /** The command that starts it, or the host it is at. */
  runs: string
  on: boolean
  /** The program that starts it isn't installed there. */
  missing: boolean
}

/** Something a server from the registry asks for. */
export interface ToolInput {
  id: string
  description: string
  required: boolean
  secret: boolean
  default: string
  placeholder: string
  choices: string[]
  kind: 'text' | 'number' | 'path' | 'switch'
  /** Several values, one a line. */
  many: boolean
}

/** One way to use a server from the registry. */
export interface ToolWay {
  number: number
  online: boolean
  source: string
  runs: string
  needs: string
  missing: boolean
  comes_with: string
  /** Why Betty can't use it; empty when it can. */
  why_not: string
  notes: string[]
  inputs: ToolInput[]
}

/** A server as the MCP registry describes it (`betty mcp search --json`). */
export interface ToolEntry {
  name: string
  title: string
  description: string
  version: string
  status: string
  status_message: string
  repository: string
  website: string
  published: string
  ways: ToolWay[]
  usable: boolean
  /** What it is called in the settings, when it is there. */
  added: string | null
  /** A name to call it by. */
  short: string
}

/** One file that changed in a repository. */
export interface RepoFile {
  path: string
  /** What it was called before. */
  from?: string
  how: 'added' | 'changed' | 'deleted' | 'renamed' | 'conflict'
  added: number
  removed: number
  binary?: boolean
  /** All of its change is in a commit already. */
  committed: boolean
  /** The change, as git writes it, when it was asked for. */
  patch?: string
}

/** How the git repository a folder is in stands (`betty git state --json`). */
export interface Repo {
  repository: boolean
  /** The Betty there is from before she knew git. */
  old?: boolean
  state?: {
    top: string
    branch?: string
    head?: string
    /** How many files aren't committed. */
    uncommitted: number
    files: RepoFile[]
    /** More files changed than are listed. */
    more?: boolean
    commits: { id: string; subject: string; at: number }[]
    /** A merge or the like that stopped partway. */
    unfinished?: string
  }
  /** Set in a worktree made for a conversation. */
  worktree?: { name: string; branch: string; of: string; from?: string }
  /** The branch its work would go into. */
  into?: string | null
}

/** Why something couldn't be done with a repository. */
export interface RepoStuck {
  why: string
  /** The files that both sides changed, when that's why. */
  conflicts?: string[]
  into?: string
}

/** How keeping a computer awake is going. */
export interface Awake {
  /** Its SSH destination; empty for this computer. */
  host: string
  on: boolean
  /** Why it can't be kept awake. */
  why: string
}

export const api = {
  /** A computer's profiles, with which servers answer. SSH asks for a password only with `ask` (a button pressed). */
  machineStatus: (host: string, ask = false) => invoke<Profile[]>('machine_status', { host: host || null, ask }),
  modelServer: (host: string, profile: string, action: 'start' | 'stop' | 'restart' | 'status') => invoke<string>('model_server', { host: host || null, profile, action }),
  /** Save the commands that start (and stop) a profile's server in the profile. */
  modelServerSetup: (host: string, profile: string, start: string, stop: string) => invoke<string>('model_server_setup', { host: host || null, profile, start, stop }),
  /** The MCP servers Betty uses on a computer. */
  toolServers: (host: string) => invoke<{ servers: ToolServer[]; file: string; registry: string }>('tool_servers', { host: host || null }),
  /** Look for MCP servers in the registry; `after` is a page's `next`. */
  toolSearch: (host: string, words: string, after?: string) => invoke<{ servers: ToolEntry[]; next: string | null; old: boolean }>('tool_search', { host: host || null, words, after: after ?? null }),
  /** How a folder's repository stands; with `patch`, what changed in each file too. */
  repoState: (host: string, cwd: string, patch = false) => invoke<Repo>('repo_state', { host: host || null, cwd, patch }),
  /** Commit everything that changed. */
  repoCommit: (host: string, cwd: string, message: string) => invoke<{ error?: RepoStuck; commit?: { id: string; subject: string } }>('repo_commit', { host: host || null, cwd, message }),
  /** Bring a worktree's work into the person's own folder. */
  repoBring: (host: string, cwd: string, message: string) => invoke<{ error?: RepoStuck; brought?: { into: string; commits: number } }>('repo_bring', { host: host || null, cwd, message }),
  /** Delete a worktree and its branch. */
  repoDiscard: (host: string, cwd: string) => invoke<{ error?: RepoStuck }>('repo_discard', { host: host || null, cwd }),
  toolAdd: (host: string, adding: { name: string; version: string; way: number; called: string; answers: Record<string, string> }) => invoke<{ name: string }>('tool_add', { host: host || null, adding }),
  /** Start a server, or connect to it: which tools it has, or why it doesn't work. */
  toolTry: (host: string, name: string) => invoke<{ ok: boolean; why?: string; tools?: { name: string; description: string; reads: boolean }[] }>('tool_try', { host: host || null, name }),
  toolChange: (host: string, name: string, how: 'on' | 'off' | 'remove') => invoke<void>('tool_change', { host: host || null, name, how }),
  savedSessions: (host: string) => invoke<Saved[]>('saved_sessions', { host: host || null }),
  savedSession: (host: string, id: string) => invoke<any[]>('saved_session', { host: host || null, id }),
  /** Whether a folder is there; with `make`, it's made first. */
  folder: (host: string, path: string, make = false) => invoke<boolean>('folder', { host: host || null, path, make }),
  startSession: (a: { cwd: string; profile: string; mode?: string; host?: string; resume?: string; person?: string; worktree?: string }) =>
    invoke<string>('start_session', { cwd: a.cwd, profile: a.profile, mode: a.mode ?? null, host: a.host || null, resume: a.resume ?? null, person: a.person || null, worktree: a.worktree || null }),
  send: (session: string, message: Record<string, unknown>) => invoke<void>('send', { session, message }),
  stopSession: (session: string) => invoke<void>('stop_session', { session }),
  swarmStart: (config: SwarmConfig) => invoke<BoardSnapshot>('swarm_start', { config }),
  swarmStop: () => invoke<void>('swarm_stop'),
  swarmState: () => invoke<BoardSnapshot | null>('swarm_state'),
  swarmPost: (to: string, text: string) => invoke<void>('swarm_post', { to, text }),
  /** A task for one agent, or (`to` empty) for whoever is free. */
  swarmTaskAdd: (to: string, title: string, detail: string) => invoke<null>('swarm_task_add', { to, title, detail }),
  swarmTaskSet: (id: number, status: 'open' | 'dropped') => invoke<null>('swarm_task_set', { id, status }),
  /** Call an agent (its `name`), or the person ("person"), something else from now on. */
  swarmRename: (id: string, called: string) => invoke<void>('swarm_rename', { id, called }),
  /** Bring back an agent that is down, or whose model server is. */
  swarmRetry: (id: string) => invoke<void>('swarm_retry', { id }),
  swarmFile: (name: string) => invoke<string>('swarm_file', { name }),
  /** Asks where to save it; answers with the place, or null. */
  swarmFileSave: (name: string) => invoke<string | null>('swarm_file_save', { name }),
  /** The computers kept awake for agents at work, and those that can't be. */
  awake: () => invoke<Awake[]>('awake'),
  voiceListen: (config: VoiceConfig) => invoke<void>('voice_listen', { config }),
  voiceFinish: (config: VoiceConfig) => invoke<string>('voice_finish', { config }),
  voiceForget: () => invoke<void>('voice_forget'),
  voiceCheck: (config: VoiceConfig) => invoke<boolean>('voice_check', { config }),
  /** The address a session's files load under in the preview: a conversation's id, `swarm:NAME`, or `board`. */
  previewAddress: (session: string) => invoke<string>('preview_address', { session }),
  /** Ask the desktop to blur what's behind the window; says whether it does. */
  glass: (on: boolean, radius: number) => invoke<boolean>('glass', { on, radius }),
  /** Whether the desktop is set to dark; null where it can't be asked. */
  desktopDark: () => invoke<boolean | null>('desktop_dark'),
  notify: (title: string, body: string) => invoke<void>('notify', { title, body }),
  openLink: (url: string) => invoke<void>('open_link', { url }),
  about: () => invoke<{ version: string; betty: string; betty_version: string | null; config: string }>('about'),
  loadConfig: <T>(name: string) => invoke<T | null>('load_config', { name }),
  saveConfig: (name: string, value: unknown) => invoke<void>('save_config', { name, value }),
  linkState: () => invoke<LinkState>('link_state'),
  linkEnable: (on: boolean) => invoke<LinkState>('link_enable', { on }),
  linkCode: () => invoke<string>('link_code'),
  linkForget: (id: string) => invoke<LinkState>('link_forget', { id }),
  quit: () => invoke<void>('quit', { code: 0 }),
  home: () => invoke<string>('home'),
}

export const onBetty = (f: (session: string, event: BettyEvent) => void): Promise<UnlistenFn> =>
  listen<{ session: string; event: BettyEvent }>('betty-event', (e) => f(e.payload.session, e.payload.event))

export const onSwarm = (f: (event: SwarmEvent) => void): Promise<UnlistenFn> => listen<SwarmEvent>('swarm', (e) => f(e.payload))

export const onSession = (f: (s: Summary) => void): Promise<UnlistenFn> => listen<Summary>('session', (e) => f(e.payload))

export const onAwake = (f: (a: Awake) => void): Promise<UnlistenFn> => listen<Awake>('awake', (e) => f(e.payload))

/** A phone was paired. */
export const onLink = (f: () => void): Promise<UnlistenFn> => listen('link', () => f())

export const onVoice = (f: (event: { level?: number; full?: boolean; starting?: boolean }) => void): Promise<UnlistenFn> => listen<{ level?: number }>('voice', (e) => f(e.payload))
