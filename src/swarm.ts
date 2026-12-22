// The swarm as the interface shows it: its agents, the board's messages and files, and what each agent did lately.
import type { Activity, BoardAgent, BoardFile, BoardMessage, BoardSnapshot, SwarmEvent } from './api'

export interface SwarmView {
  running: boolean
  agents: Record<string, BoardAgent>
  messages: BoardMessage[]
  files: Record<string, BoardFile>
  activity: Record<string, Activity[]>
}

export const noSwarm: SwarmView = { running: false, agents: {}, messages: [], files: {}, activity: {} }

/** The whole board, as Shannon gives it when a swarm starts or a screen opens in the middle of one. */
export function fromSnapshot(s: BoardSnapshot): SwarmView {
  return {
    running: true,
    agents: Object.fromEntries(s.agents.map((a) => [a.name, a])),
    messages: s.messages,
    files: Object.fromEntries(s.files.map((f) => [f.name, f])),
    activity: s.activity ?? {},
  }
}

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
      return v.messages.some((m) => m.id === e.message.id) ? v : { ...v, messages: [...v.messages, e.message] }
    case 'file':
      return { ...v, files: { ...v.files, [e.file.name]: e.file } }
    case 'activity': {
      const before = v.activity[e.agent] ?? []
      if (before.some((a) => a.ts === e.ts && a.what === e.what)) return v
      const feed = [...before, { ts: e.ts, what: e.what, text: e.text }].slice(-40)
      return { ...v, activity: { ...v.activity, [e.agent]: feed } }
    }
  }
}
