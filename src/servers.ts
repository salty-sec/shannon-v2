// Starting and stopping the models' servers, from wherever a model is shown: home, Settings, a swarm being set up, a
// conversation whose model isn't running. Betty does the work (`betty server`), with the commands in the model's
// profile; this keeps what is under way, so every place shows it, and asks first when something else would be hurt.
// A profile that doesn't say how its server is started can be told here (`setup`).
import { api, type Profile } from './api'
import { look, machines } from './machines'
import { store } from './store'
import { say } from './ui'

/** What is being done to a server, and since when (ms). */
export interface Job {
  action: 'start' | 'stop'
  since: number
}
/** A server is its computer and its address: several profiles may share one. */
export const serverKey = (host: string, p: Profile) => `${host}\n${p.base_url}`

export const jobs = store<Record<string, Job>>({})
/** Why the last start or stop didn't work, until it's tried again or put away. */
export const failures = store<Record<string, string>>({})
/** A question to settle first: other models running there, or somebody using the one to be stopped. */
export interface Asking {
  action: 'start' | 'stop'
  host: string
  p: Profile
  others: Profile[]
  users: string[]
}
export const asking = store<Asking | null>(null)

/** Who is using these servers now: the app fills this in (it knows the conversations and the swarm). */
export const using = { by: (_host: string, _servers: Profile[]): string[] => [] }

/** A model whose starting is being set up, and what to do once it's saved (instead of just starting it). */
export const setup = store<{ host: string; p: Profile; then?: () => void } | null>(null)
/** Its server is on the computer its profile is on, so a command there can start it. */
export const startsThere = (p: Profile) => /^https?:\/\/(localhost|127\.|\[::1\])/.test(p.base_url ?? '')

/** Computers where a team's models would join others that are running, and what was chosen about those. */
export interface Room {
  host: string
  /** The models that are about to start, and those that run there now. */
  coming: string[]
  others: Profile[]
}
export const crowded = store<{ rooms: Room[]; users: string[]; settle: (choice: 'stop' | 'both' | 'cancel') => void } | null>(null)

const without = <T,>(all: Record<string, T>, key: string) => Object.fromEntries(Object.entries(all).filter(([k]) => k !== key))
export const forgive = (key: string) => failures.set((f) => without(f, key))

async function act(host: string, p: Profile, action: Job['action']): Promise<boolean> {
  const key = serverKey(host, p)
  forgive(key)
  jobs.set((j) => ({ ...j, [key]: { action, since: Date.now() } }))
  try {
    await api.modelServer(host, p.name, action)
    return true
  } catch (e) {
    failures.set((f) => ({ ...f, [key]: String(e) }))
    say(`${p.display ?? p.name} didn’t ${action}.`)
    return false
  } finally {
    // The card goes from "Starting" to "running" in one step.
    await look(host)
    jobs.set((j) => without(j, key))
  }
}

/** Start a model, after stopping `first`. */
export async function start(host: string, p: Profile, first: Profile[] = []) {
  asking.set(null)
  for (const other of first) if (!(await act(host, other, 'stop'))) return
  if (await act(host, p, 'start')) say(`${p.display ?? p.name} is running.`, 'good')
}
export async function stop(host: string, p: Profile) {
  asking.set(null)
  if (await act(host, p, 'stop')) say(`${p.display ?? p.name} is stopped.`, 'good')
}

export function wantStart(host: string, p: Profile) {
  const seen = new Set([p.base_url])
  const others = (machines.get()[host]?.profiles ?? []).filter((o) => o.up && o.server?.stop && !seen.has(o.base_url) && seen.add(o.base_url))
  if (others.length) asking.set({ action: 'start', host, p, others, users: using.by(host, others) })
  else void start(host, p)
}
/** Save how a server is started and stopped. Answers with what went wrong, if something did. */
export async function saveSetup(host: string, p: Profile, start: string, stop: string): Promise<string | null> {
  try {
    await api.modelServerSetup(host, p.name, start.trim(), stop.trim())
  } catch (e) {
    return String(e)
  }
  forgive(serverKey(host, p))
  await look(host)
  return null
}

/**
 * A team is about to start, and its models with it. Where others are running that nobody on the team uses, there may
 * not be the memory for all of them: ask, and stop those if that's the choice. False: don't start the team.
 */
export async function makeRoom(team: { host: string; p: Profile }[]): Promise<boolean> {
  const rooms = [...new Set(team.map((t) => t.host))].flatMap((host): Room[] => {
    const here = team.filter((t) => t.host === host).map((t) => t.p)
    const coming = [...new Set(here.filter((p) => p.up === false && p.server?.start).map((p) => p.display ?? p.name))]
    const seen = new Set(here.map((p) => p.base_url))
    const others = (machines.get()[host]?.profiles ?? []).filter((o) => o.up && o.server?.stop && !seen.has(o.base_url) && seen.add(o.base_url))
    return coming.length && others.length ? [{ host, coming, others }] : []
  })
  if (!rooms.length) return true
  const choice = await new Promise<'stop' | 'both' | 'cancel'>((settle) => crowded.set({ rooms, users: rooms.flatMap((r) => using.by(r.host, r.others)), settle }))
  crowded.set(null)
  if (choice === 'stop') {
    const went = await Promise.all(rooms.flatMap((r) => r.others.map((o) => act(r.host, o, 'stop'))))
    return went.every(Boolean)
  }
  return choice === 'both'
}

export function wantStop(host: string, p: Profile) {
  const users = using.by(host, [p])
  if (users.length) asking.set({ action: 'stop', host, p, others: [], users })
  else void stop(host, p)
}
