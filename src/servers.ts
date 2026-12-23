// Starting and stopping the models' servers, from wherever a model is shown: home, Settings, a swarm being set up, a
// conversation whose model isn't running. Betty does the work (`betty server`), with the commands in the model's
// profile; this keeps what is under way, so every place shows it, and asks first when something else would be hurt.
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
export function wantStop(host: string, p: Profile) {
  const users = using.by(host, [p])
  if (users.length) asking.set({ action: 'stop', host, p, others: [], users })
  else void stop(host, p)
}
