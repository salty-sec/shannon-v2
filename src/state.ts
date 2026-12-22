// A conversation as the interface shows it: Betty's events folded into a list of items, plus what the header shows
// (the model, how full the context is, the speeds, the permission mode and the effort level).
import type { BettyEvent } from './api'

export interface Approval {
  summary: string
  detail?: string
  why?: string
  session?: string
  decided?: 'allowed' | 'denied'
  reason?: string
}

export type Item =
  | { kind: 'user'; id: string; text: string }
  | { kind: 'text'; id: string; text: string; streaming: boolean }
  | { kind: 'thinking'; id: string; text: string; streaming: boolean }
  | {
      kind: 'tool'
      id: string
      name: string
      args: any
      status: 'running' | 'waiting' | 'done' | 'failed'
      output?: string
      ms?: number
      approval?: Approval
    }
  | { kind: 'question'; id: string; question: string; options: string[]; multiple: boolean; answer?: string }
  | { kind: 'plan'; id: string; plan: string; answer?: string }
  | { kind: 'notice'; id: string; tone: 'info' | 'warn' | 'error'; text: string; more?: string }
  | { kind: 'turn'; id: string; steps: number; reason: string; seconds: number }

export interface Info {
  model: string
  cwd: string
  tools: string[]
  opening: number
  context: number
  efforts: string[]
}

export interface Conversation {
  items: Item[]
  info: Info | null
  busy: boolean
  /** When the turn in progress began (ms since the epoch). */
  since: number
  used: number
  readTps?: number
  writeTps?: number
  mode: string
  effort: string
  /** A tool call's arguments still arriving (a long file being written). */
  progress?: { name: string; chars: number; path?: string }
  ended?: { code: number | null; notes: string[] }
  steps: number
}

export const fresh = (mode = 'default'): Conversation => ({ items: [], info: null, busy: false, since: 0, used: 0, mode, effort: '', steps: 0 })

let seq = 0
const uid = (p: string) => `${p}-${++seq}`

/** Stop the streaming items: the model moved on to something else. */
function settle(items: Item[]): Item[] {
  const last = items[items.length - 1]
  if (last && (last.kind === 'text' || last.kind === 'thinking') && last.streaming) {
    return [...items.slice(0, -1), { ...last, streaming: false }]
  }
  return items
}

function updateTool(items: Item[], id: string, f: (t: Extract<Item, { kind: 'tool' }>) => Item): Item[] {
  for (let i = items.length - 1; i >= 0; i--) {
    const it = items[i]
    if (it.kind === 'tool' && it.id === id) {
      const copy = items.slice()
      copy[i] = f(it)
      return copy
    }
  }
  return items
}

/** When an event happened: events read back from Shannon at home carry the time (`at`), live ones happen now. */
const when = (e: BettyEvent) => (typeof e.at === 'number' ? e.at * 1000 : Date.now())

export function apply(c: Conversation, e: BettyEvent): Conversation {
  switch (e.type) {
    case 'ready':
      return {
        ...c,
        info: { model: e.model, cwd: e.cwd, tools: e.tools ?? [], opening: e.opening_tokens ?? 0, context: e.context ?? 0, efforts: e.efforts ?? [] },
        used: c.used || e.opening_tokens || 0,
        effort: e.effort ?? c.effort,
      }
    case 'turn_start':
      return { ...c, busy: true, since: when(e), steps: 0, items: [...settle(c.items), { kind: 'user', id: uid('u'), text: e.text ?? '' }] }
    case 'thinking': {
      const last = c.items[c.items.length - 1]
      if (last?.kind === 'thinking' && last.streaming) {
        return { ...c, items: [...c.items.slice(0, -1), { ...last, text: last.text + e.delta }] }
      }
      return { ...c, items: [...settle(c.items), { kind: 'thinking', id: uid('th'), text: e.delta ?? '', streaming: true }] }
    }
    case 'text': {
      const last = c.items[c.items.length - 1]
      if (last?.kind === 'text' && last.streaming) {
        return { ...c, items: [...c.items.slice(0, -1), { ...last, text: last.text + e.delta }] }
      }
      return { ...c, items: [...settle(c.items), { kind: 'text', id: uid('t'), text: e.delta ?? '', streaming: true }] }
    }
    case 'tool_progress':
      return { ...c, progress: { name: e.name, chars: e.chars, path: e.path } }
    case 'tool_call':
      return { ...c, progress: undefined, items: [...settle(c.items), { kind: 'tool', id: e.id, name: e.name, args: e.args, status: 'running' }] }
    case 'approval_request':
      return {
        ...c,
        items: updateTool(c.items, e.id, (t) => ({ ...t, status: 'waiting', approval: { summary: e.summary, detail: e.detail, why: e.why, session: e.session } })),
      }
    case 'approval_given':
      return {
        ...c,
        items: updateTool(c.items, e.id, (t) =>
          t.approval ? { ...t, status: e.allowed ? 'running' : t.status, approval: { ...t.approval, decided: e.allowed ? 'allowed' : 'denied', reason: e.reason } } : t,
        ),
      }
    case 'tool_result':
      return { ...c, items: updateTool(c.items, e.id, (t) => ({ ...t, status: e.ok ? 'done' : 'failed', output: e.output, ms: e.ms })) }
    case 'question':
      return {
        ...c,
        items: [
          ...settle(c.items),
          {
            kind: 'question',
            id: e.id,
            question: e.question,
            options: (e.options ?? []).map((o: any) => (typeof o === 'string' ? o : o.label ?? String(o))),
            multiple: !!e.multiple,
          },
        ],
      }
    case 'plan_ready':
      return { ...c, items: [...settle(c.items), { kind: 'plan', id: e.id, plan: e.plan }] }
    // Said by Shannon, not Betty: a question or a plan was answered, on this screen or another.
    case 'answered':
      return answered(c, e.id, e.answer ?? '')
    case 'mode_changed':
      return { ...c, mode: e.mode }
    case 'effort_changed':
      return { ...c, effort: e.level ?? '' }
    case 'step': {
      const u = e.usage ?? {}
      return {
        ...c,
        items: settle(c.items),
        steps: c.steps + (e.n ? 1 : 0),
        used: (u.prompt_tokens ?? 0) + (u.completion_tokens ?? 0) || c.used,
        readTps: u.read_tps ?? c.readTps,
        writeTps: u.write_tps ?? c.writeTps,
      }
    }
    case 'trimmed':
      return { ...c, items: [...settle(c.items), { kind: 'notice', id: uid('n'), tone: 'info', text: `Old tool output trimmed to make room (${e.results} results, about ${Math.round((e.chars_saved ?? 0) / 4).toLocaleString()} tokens).` }] }
    case 'compacted':
      return {
        ...c,
        used: e.after_tokens ?? c.used,
        items: [...settle(c.items), { kind: 'notice', id: uid('n'), tone: 'info', text: `The conversation was compacted: ${Number(e.before_tokens).toLocaleString()} tokens became a summary.`, more: e.summary }],
      }
    case 'rewound':
      return { ...c, items: [...c.items, { kind: 'notice', id: uid('n'), tone: 'info', text: `Rewound to before request ${e.request}.` }] }
    case 'notice':
      return { ...c, items: [...settle(c.items), { kind: 'notice', id: uid('n'), tone: 'info', text: e.message }] }
    case 'error':
      return { ...c, items: [...settle(c.items), { kind: 'notice', id: uid('n'), tone: 'error', text: e.message }] }
    case 'turn_end':
      return {
        ...c,
        busy: false,
        progress: undefined,
        items: [...settle(c.items), { kind: 'turn', id: uid('end'), steps: e.steps ?? c.steps, reason: e.reason, seconds: c.since ? (when(e) - c.since) / 1000 : 0 }],
      }
    case 'exited':
      return { ...c, busy: false, ended: { code: e.code ?? null, notes: e.notes ?? [] } }
    default:
      return c
  }
}

/** Mark a question or plan answered in the view (Betty doesn't echo the answer back). */
export function answered(c: Conversation, id: string, answer: string): Conversation {
  return { ...c, items: c.items.map((it) => ((it.kind === 'question' || it.kind === 'plan') && it.id === id ? { ...it, answer } : it)) }
}

/** A token count, short: 2,412 → 2.4K; a power-of-two window such as 131,072 → 128K. */
export const kTokens = (n: number) => {
  if (n >= 4096 && n % 1024 === 0) return `${n / 1024}K`
  return n >= 1000 ? `${(n / 1000).toFixed(n >= 100_000 ? 0 : 1)}K` : String(n)
}
