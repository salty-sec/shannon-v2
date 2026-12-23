// How the person's computers are doing: whether each can be reached, and which of its models' servers answer. Looked at
// now and then while something on the screen shows it. These looks never make SSH ask for a password (a computer that
// needs one shows as signed out, with a button that asks).
import { useEffect } from 'react'
import { api, onAwake, type Awake, type Profile } from './api'
import { machineName, settings } from './settings'
import { store } from './store'
import { say } from './ui'

export interface MachineStatus {
  state: 'checking' | 'up' | 'signed-out' | 'away'
  profiles: Profile[]
  error?: string
  /** When it was last looked at (ms). */
  at: number
}

export const machines = store<Record<string, MachineStatus>>({})
const looking = new Set<string>()

export async function look(host: string, ask = false): Promise<MachineStatus> {
  if (looking.has(host) && !ask) return machines.get()[host]
  looking.add(host)
  if (!machines.get()[host] || ask) put(host, { state: 'checking', profiles: machines.get()[host]?.profiles ?? [], at: 0 })
  try {
    put(host, { state: 'up', profiles: await api.machineStatus(host, ask), at: Date.now() })
  } catch (e) {
    const error = String(e)
    put(host, { state: /permission denied|password|authenticat/i.test(error) ? 'signed-out' : 'away', profiles: machines.get()[host]?.profiles ?? [], error, at: Date.now() })
  } finally {
    looking.delete(host)
  }
  return machines.get()[host]
}
const put = (host: string, s: MachineStatus) => machines.set((all) => ({ ...all, [host]: s }))

/** Which computers are kept awake for agents at work, by SSH destination. */
export const awake = store<Record<string, Awake>>({})

/** Follow that for as long as the window is open. One that can't be kept awake may cut an agent off, so that is said. */
export function followAwake(): () => void {
  const put = (a: Awake) => awake.set((all) => ({ ...all, [a.host]: a }))
  const off = onAwake((a) => {
    put(a)
    if (a.why) say(`${machineName(a.host)} can’t be kept awake, and may go to sleep while an agent works: ${a.why}.`)
  })
  void api.awake().then((all) => all.forEach(put)).catch(() => {})
  return () => void off.then((f) => f())
}

/** Keep the computers' status fresh while the calling component is on the screen. */
export function useMachines(every = 20_000): Record<string, MachineStatus> {
  const list = settings.use().machines
  const hosts = list.map((m) => m.host).join('\n')
  useEffect(() => {
    const all = () => {
      if (document.visibilityState !== 'visible') return
      for (const host of hosts.split('\n')) if (Date.now() - (machines.get()[host]?.at ?? 0) > every - 2000) void look(host)
    }
    all()
    const timer = setInterval(all, every)
    return () => clearInterval(timer)
  }, [hosts, every])
  return machines.use()
}

/** One computer's status, kept fresh while the calling component is on the screen. */
export function useMachine(host: string, every = 20_000): MachineStatus | undefined {
  useEffect(() => {
    const one = () => {
      if (document.visibilityState === 'visible' && Date.now() - (machines.get()[host]?.at ?? 0) > every - 2000) void look(host)
    }
    one()
    const timer = setInterval(one, every)
    return () => clearInterval(timer)
  }, [host, every])
  return machines.use()[host]
}

/** The profile to use on a computer: the one asked for if it's there, else one whose server answers, else the first. */
export function pick(profiles: Profile[], wanted?: string): Profile | undefined {
  const usable = profiles.filter((p) => !p.error)
  return usable.find((p) => p.name === wanted) ?? usable.find((p) => p.up) ?? usable[0]
}

/** A profile in a few words, for a menu: its context and whether its server answers. */
export const profileHint = (p: Profile) =>
  [p.context ? `${Math.round(p.context / 1024)}K context` : '', p.vision ? 'sees pictures' : '', p.up === true ? 'running' : p.up === false ? 'not running' : 'online service'].filter(Boolean).join(' · ')

/** Whether a computer answered, but has no Betty. The words are its shell's: "betty: not found", "no such file". */
export const lacksBetty = (s?: MachineStatus) => s?.state === 'away' && /betty\S*: (command )?not found|not found: \S*betty|betty\S*: no such file/i.test(s.error ?? '')

/** The profiles worth offering: the person's own, and built-in ones whose server answers. */
export const worthShowing = (all: Profile[], keep?: string) => all.filter((p) => p.source !== 'built in' || p.up || p.name === keep)
