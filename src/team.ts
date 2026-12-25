// The swarm as the interface keeps it: the board's snapshot, and the events that change it.
import type { Activity, BoardAgent, BoardFile, BoardMessage, BoardSnapshot, BoardTask, SwarmEvent } from './api'
import type { Companion } from './settings'

export interface SwarmView {
  running: boolean
  agents: Record<string, BoardAgent>
  messages: BoardMessage[]
  tasks: Record<number, BoardTask>
  files: Record<string, BoardFile>
  activity: Record<string, Activity[]>
}

export const noSwarm: SwarmView = { running: false, agents: {}, messages: [], tasks: {}, files: {}, activity: {} }

export const fromSnapshot = (s: BoardSnapshot): SwarmView => ({
  running: true,
  agents: Object.fromEntries(s.agents.map((a) => [a.name, a])),
  messages: s.messages,
  tasks: Object.fromEntries((s.tasks ?? []).map((t) => [t.id, t])),
  files: Object.fromEntries(s.files.map((f) => [f.name, f])),
  activity: s.activity ?? {},
})

/** Fold one of the swarm's events into the view. Applying one twice changes nothing. */
export function swarmApply(v: SwarmView, e: SwarmEvent): SwarmView {
  switch (e.type) {
    case 'started':
      return fromSnapshot(e.snapshot)
    case 'stopped':
      return noSwarm
    case 'agent':
      return { ...v, agents: { ...v.agents, [e.agent.name]: e.agent } }
    case 'message':
      // It comes again when somebody has read it.
      return { ...v, messages: v.messages.some((m) => m.id === e.message.id) ? v.messages.map((m) => (m.id === e.message.id ? e.message : m)) : [...v.messages, e.message] }
    case 'task':
      return { ...v, tasks: { ...v.tasks, [e.task.id]: e.task } }
    case 'file':
      return { ...v, files: { ...v.files, [e.file.name]: e.file } }
    case 'activity': {
      const before = v.activity[e.agent] ?? []
      if (before.some((a) => a.ts === e.ts && a.what === e.what)) return v
      return { ...v, activity: { ...v.activity, [e.agent]: [...before, { ts: e.ts, what: e.what, text: e.text }].slice(-40) } }
    }
  }
}

/** The snapshot Start returned, with whatever came in after it was taken. */
export function merge(s: SwarmView, since: SwarmView): SwarmView {
  const seen = new Set(s.messages.map((m) => m.id))
  const later = new Map(since.messages.map((m) => [m.id, m]))
  return {
    ...s,
    messages: [...s.messages.map((m) => later.get(m.id) ?? m), ...since.messages.filter((m) => !seen.has(m.id))].sort((a, b) => a.id - b.id),
    tasks: { ...s.tasks, ...since.tasks },
    files: { ...s.files, ...since.files },
  }
}

/** The team in the order it's shown: whoever coordinates first, then as it was set up. */
export const inOrder = (agents: BoardAgent[]) => [...agents].sort((a, b) => (a.role === 'coordinator' ? -1 : b.role === 'coordinator' ? 1 : a.seat - b.seat))

/** Who a message is for and hasn't read it yet. An agent at work reads what is new once its current step is done. */
export const unread = (m: BoardMessage, names: string[]) =>
  !m.read || m.from === 'board' || m.to === 'person' ? [] : (m.to === 'all' ? names.filter((n) => n !== m.from) : [m.to]).filter((n) => !m.read!.includes(n))

/** Open: nobody has it yet, and whoever is free may take it. */
export const isOpen = (t: BoardTask) => !t.owner && t.status !== 'done' && t.status !== 'dropped'

const numbers = (ids: number[]) => ids.map((id) => `#${id}`).join(ids.length > 2 ? ', ' : ' and ')
/** What keeps a task from starting, as in "once #2 is done"; empty when nothing does (src-tauri/src/board/list.rs decides). */
export function waitsFor(t: BoardTask, all: BoardTask[]): string {
  if (t.status !== 'todo') return ''
  const going = (o: BoardTask) => o.status !== 'done' && o.status !== 'dropped'
  const before = all.filter((o) => t.after?.includes(o.id) && going(o))
  if (before.length) return `once ${numbers(before.map((o) => o.id))} ${before.length > 1 ? 'are' : 'is'} done`
  const same = isOpen(t) && all.find((o) => o.id !== t.id && o.owner && going(o) && o.status !== 'blocked' && !waitsFor(o, all) && o.files?.some((f) => t.files?.includes(f)))
  return same ? `once #${same.id} is done with ${same.files!.find((f) => t.files!.includes(f))}` : ''
}

/** Each agent's colour (a class, .who-N in styles.css) and its face, by its place in the team. */
const FACES: Companion[] = ['professor', 'cat', 'snail', 'armadillo', 'spider', 'shrimp']
export const faceOf = (at: number): Companion => FACES[Math.max(0, at) % FACES.length]
export const whoClass = (names: string[], name: string) => (name === 'person' ? 'who-you' : name === 'board' ? 'who-board' : `who-${Math.max(0, names.indexOf(name)) % 6}`)
/** What to call whoever a message is from or to: `you` is what the person wants to be called. */
export const naming = (agents: Record<string, BoardAgent>, you: string) => (name: string) =>
  name === 'person' ? you || 'You' : name === 'board' ? 'The board' : name === 'all' ? 'everyone' : agents[name]?.called || name
export type Naming = ReturnType<typeof naming>

/** Names as they are compared: "Big Red", "big-red" and "BigRed" are one (src-tauri/src/board.rs has the same). */
export const plain = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')
/** A name as it's typed: letters, digits, spaces and a few marks, up to 32. */
export const nameable = (typed: string) => typed.replace(/[^\p{L}\p{N} \-_.'’]/gu, '').replace(/^\s+/, '').slice(0, 32)

/** Not well: its friends know not to wait for it. */
export const unwell = (a: Pick<BoardAgent, 'status'>) => a.status === 'down' || a.status === 'error' || a.status === 'stalled'
