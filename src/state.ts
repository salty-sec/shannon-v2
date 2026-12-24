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
  | { kind: 'user'; id: string; text: string; pictures?: number }
  /** Something it was told while it worked: no request of its own, so going back doesn't count it. */
  | { kind: 'told'; id: string; text: string; pictures?: number }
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
      /** When it began (ms), for its clock while it runs. */
      at?: number
    }
  | { kind: 'question'; id: string; question: string; options: string[]; multiple: boolean; answer?: string }
  | { kind: 'plan'; id: string; plan: string; answer?: string }
  /** server: about the model's server starting, which is one line that changes as it goes. */
  | { kind: 'notice'; id: string; tone: 'info' | 'warn' | 'error'; text: string; more?: string; server?: 'starting' | 'waiting' | 'ready' | 'failed' }
  /** Where the conversation went back to: what became of the files. */
  | ({ kind: 'back'; id: string } & Put)
  | { kind: 'turn'; id: string; steps: number; reason: string; seconds: number }

/** What going back does to the files, in Betty's words (docs/rewind.md in Betty's repository). */
export interface Put {
  /** Absent when the files were to be left alone. */
  files?: { path: string; how: 'put_back' | 'removed' | 'brought_back' }[]
  left?: { path: string; why: string }[]
  cannot?: string[]
}
/** What going back to before a request would do. */
export interface Plan extends Put {
  /** How many requests would go, counted from the end. */
  requests: number
  text: string
  error?: string
}

export interface Info {
  model: string
  cwd: string
  tools: string[]
  opening: number
  context: number
  efforts: string[]
  /** The git worktree of its own that it works in, when it has one. */
  worktree?: { name: string; branch: string; of: string; from?: string }
}

/** One call to the model, and what it cost. */
export interface Call {
  read: number
  cached: number
  wrote: number
  readTps?: number
  writeTps?: number
  seconds?: number
}

export interface Conversation {
  items: Item[]
  info: Info | null
  busy: boolean
  /** When the turn in progress began (ms since the epoch). */
  since: number
  used: number
  calls: Call[]
  readTps?: number
  writeTps?: number
  mode: string
  effort: string
  /** A tool call's arguments still arriving (a long file being written). */
  progress?: { name: string; chars: number; path?: string }
  ended?: { code: number | null; notes: string[] }
  steps: number
  /** Requests sent while a turn runs; Betty takes them up when it ends. */
  waiting: string[]
  /** What going back would do, once Betty was asked. */
  plan?: Plan
  /** What the last going back cut off, while it can still be taken back. */
  cut?: Item[]
  /** Betty's own name for the session, to carry it on later. */
  saved?: string
}

export const fresh = (mode = 'default'): Conversation => ({ items: [], info: null, busy: false, since: 0, used: 0, calls: [], mode, effort: '', steps: 0, waiting: [] })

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

/** Where a request stands in the items: the nth person's request counted from the end, or -1. */
function requestFromEnd(items: Item[], n: number): number {
  for (let i = items.length - 1; i >= 0; i--) if (items[i].kind === 'user' && --n === 0) return i
  return -1
}
/** The same, for a request: how many went after it, itself included. */
export const fromEnd = (items: Item[], id: string) => items.slice(items.findIndex((it) => it.id === id)).filter((it) => it.kind === 'user').length

export function apply(c: Conversation, e: BettyEvent): Conversation {
  switch (e.type) {
    case 'ready':
      return {
        ...c,
        info: { model: e.model, cwd: e.cwd, tools: e.tools ?? [], opening: e.opening_tokens ?? 0, context: e.context ?? 0, efforts: e.efforts ?? [], worktree: e.worktree },
        used: c.used || e.opening_tokens || 0,
        effort: e.effort ?? c.effort,
        saved: e.session ?? c.saved,
        ended: undefined,
      }
    case 'turn_start': {
      const text = e.text ?? ''
      const at = c.waiting.indexOf(text)
      return { ...c, busy: true, cut: undefined, since: when(e), steps: 0, waiting: at < 0 ? c.waiting : c.waiting.filter((_, i) => i !== at), items: [...settle(c.items), { kind: 'user', id: uid('u'), text }] }
    }
    case 'message_read':
      // The ones that start a turn come with it.
      return e.while_working ? { ...c, items: [...settle(c.items), { kind: 'told', id: uid('u'), text: e.text ?? '' }] } : c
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
      return { ...c, progress: undefined, items: [...settle(c.items), { kind: 'tool', id: e.id, name: e.name, args: e.args, status: 'running', at: when(e) }] }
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
        calls: [...c.calls.slice(-399), { read: u.prompt_tokens ?? 0, cached: u.cached_tokens ?? 0, wrote: u.completion_tokens ?? 0, readTps: u.read_tps, writeTps: u.write_tps, seconds: u.total_s }],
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
    case 'rewind_plan':
      return { ...c, plan: { requests: e.requests_removed ?? 0, text: e.text ?? '', files: e.files ?? [], left: e.left ?? [], cannot: e.cannot ?? [], error: e.error } }
    case 'rewound': {
      // Cut the view where Betty cut the conversation. Counted from the end, since a summary may have taken the place of
      // the first requests, which are still shown here.
      let n = 0
      const at = e.requests_removed ? requestFromEnd(c.items, e.requests_removed) : c.items.findIndex((it) => it.kind === 'user' && ++n === e.request)
      const cut = at < 0 ? [] : c.items.slice(at)
      return { ...c, plan: undefined, cut, items: [...(at < 0 ? c.items : c.items.slice(0, at)), { kind: 'back', id: uid('b') }] }
    }
    case 'files_put_back':
      return { ...c, items: c.items.map((it, i) => (i === c.items.length - 1 && it.kind === 'back' ? { ...it, files: e.files ?? [], left: e.left ?? [], cannot: e.cannot ?? [] } : it)) }
    case 'redone': {
      const at = c.items.findLastIndex((it) => it.kind === 'back')
      const left: { path: string; why: string }[] = e.left ?? []
      const note: Item[] = left.length ? [{ kind: 'notice', id: uid('n'), tone: 'warn', text: `Everything is back but ${left.map((l) => l.path).join(', ')}: changed since, so left as it is.` }] : []
      return { ...c, cut: undefined, items: [...(at < 0 ? c.items : c.items.slice(0, at)), ...(c.cut ?? []), ...note] }
    }
    case 'notice':
      return { ...c, items: [...settle(c.items), { kind: 'notice', id: uid('n'), tone: 'info', text: e.message }] }
    case 'server': {
      // During a turn, the error that ends it says why.
      if (e.state === 'failed' && c.busy) return c
      // What the server had said when it went away comes again from the start.
      const items = c.items.slice(0, c.items.findLastIndex((it) => !('streaming' in it && it.streaming)) + 1)
      const last = items[items.length - 1]
      const same = last?.kind === 'notice' && last.server && last.server !== 'ready' ? last : undefined
      const now: Item = { kind: 'notice', id: same?.id ?? uid('n'), tone: e.state === 'failed' ? 'error' : 'info', text: e.message, server: e.state }
      return { ...c, items: [...(same ? items.slice(0, -1) : settle(items)), now] }
    }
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
      return { ...c, busy: false, progress: undefined, waiting: [], items: settle(c.items), ended: { code: e.code ?? null, notes: e.notes ?? [] } }
    default:
      return c
  }
}

/** Mark a question or plan answered in the view (Betty doesn't echo the answer back). */
export function answered(c: Conversation, id: string, answer: string): Conversation {
  return { ...c, items: c.items.map((it) => ((it.kind === 'question' || it.kind === 'plan') && it.id === id ? { ...it, answer } : it)) }
}

/** A saved conversation, from its log (docs/session-log.md in Betty's repository). */
export function fromLog(records: any[]): Conversation {
  let c = fresh()
  let items: Item[] = []
  // How many items there were before each message, so a rewind to the first N messages can cut there.
  let marks: number[] = []
  let turnAt = 0
  /** How it was before the last rewind, in case that is taken back. */
  let before: { items: Item[]; marks: number[] } | undefined
  const note = (text: string, more?: string) => items.push({ kind: 'notice', id: uid('n'), tone: 'info', text, more })
  for (const r of records) {
    if (r.session) {
      c.info = { model: r.session.model ?? '', cwd: r.session.cwd ?? '', tools: [], opening: 0, context: 0, efforts: [], worktree: r.session.worktree }
      c.saved = r.session.id
    } else if (r.message) {
      const m = r.message
      marks.push(items.length)
      if (m.role === 'user') {
        const text = (m.content ?? []).filter((p: any) => p.type === 'text').map((p: any) => p.text).join('\n')
        const pictures = (m.content ?? []).filter((p: any) => p.type === 'image').length
        if (m.origin === 'summary') note('The conversation was compacted: this summary took its place.', text)
        else if (m.origin === 'while_working') items.push({ kind: 'told', id: uid('u'), text, ...(pictures ? { pictures } : {}) })
        else if (m.origin) note('A hook sent the model back to work.', text)
        else {
          items.push({ kind: 'user', id: uid('u'), text, ...(pictures ? { pictures } : {}) })
          turnAt = r.t ?? 0
        }
      } else if (m.role === 'assistant') {
        if (m.thinking) items.push({ kind: 'thinking', id: uid('th'), text: m.thinking, streaming: false })
        if (m.text) items.push({ kind: 'text', id: uid('t'), text: m.text, streaming: false })
        for (const call of m.calls ?? []) items.push({ kind: 'tool', id: call.id, name: call.name, args: call.args, status: 'done' })
      } else if (m.role === 'tool') {
        for (let i = items.length - 1; i >= 0; i--) {
          const it = items[i]
          if (it.kind === 'tool' && it.id === m.call_id) {
            items[i] = { ...it, status: m.is_error ? 'failed' : 'done', output: m.output }
            break
          }
        }
      }
    } else if (r.event?.type === 'step') {
      c.items = []
      c = apply(c, r.event)
    } else if (r.event?.type === 'turn_end') {
      items.push({ kind: 'turn', id: uid('end'), steps: r.event.steps ?? 0, reason: r.event.reason ?? 'done', seconds: Math.max(0, (r.t ?? 0) - turnAt) })
    } else if (r.rewind) {
      const keep = r.rewind.keep ?? 0
      before = { items, marks }
      items = items.slice(0, marks[keep] ?? items.length)
      marks = marks.slice(0, keep)
      note('You went back to here.')
    } else if (r.reset?.why === 'redone' && before) {
      ;({ items, marks } = before)
    } else if (r.reset) {
      marks = (r.reset.messages ?? []).map(() => items.length)
      if (r.reset.why === 'compacted') note('The conversation was compacted.')
    }
  }
  return { ...c, items }
}

// ── What the side panel makes of a conversation ───────────────────────────────

export interface Todo {
  text: string
  status: 'pending' | 'in_progress' | 'done'
}

/** The model's own to-do list as it stands: each call to its `todo` tool carries the whole of it. */
export function todosOf(items: Item[]): Todo[] {
  for (let i = items.length - 1; i >= 0; i--) {
    const it = items[i]
    if (it.kind === 'tool' && it.name === 'todo' && Array.isArray(it.args?.items)) {
      return it.args.items
        .map((t: any) => ({ text: String(t?.text ?? t?.content ?? ''), status: /^(done|completed)$/.test(t?.status) ? 'done' : /progress|doing|active/.test(t?.status) ? 'in_progress' : 'pending' }))
        .filter((t: Todo) => t.text)
    }
  }
  return []
}

/** One change the model made to a file: an edit's two sides, or a whole file written. */
export interface Change {
  id: string
  before: string
  after: string
  whole: boolean
}
export interface Changed {
  path: string
  changes: Change[]
  added: number
  removed: number
}

/** The files the model has changed, latest first, with each change (calls that failed changed nothing). */
export function changedFiles(items: Item[], count: (before: string, after: string) => [number, number]): Changed[] {
  const files = new Map<string, Changed>()
  for (const it of items) {
    if (it.kind !== 'tool' || it.status !== 'done' || !it.args || typeof it.args !== 'object') continue
    const path = it.args.path
    if (typeof path !== 'string' || (it.name !== 'edit' && it.name !== 'write')) continue
    const change: Change = it.name === 'edit' ? { id: it.id, before: String(it.args.old_text ?? ''), after: String(it.args.new_text ?? ''), whole: false } : { id: it.id, before: '', after: String(it.args.content ?? ''), whole: true }
    const [added, removed] = count(change.before, change.after)
    const f = files.get(path) ?? { path, changes: [], added: 0, removed: 0 }
    // Written whole again: what came before is gone.
    if (change.whole) (f.changes = []), (f.added = 0), (f.removed = 0)
    files.delete(path)
    files.set(path, { path, changes: [...f.changes, change], added: f.added + added, removed: f.removed + removed })
  }
  return [...files.values()].reverse()
}

export interface Job {
  id: string
  command: string
  running: boolean
}
/** The commands the model left running in the background, from its calls. */
export function jobsOf(items: Item[]): Job[] {
  const jobs = new Map<string, Job>()
  for (const it of items) {
    if (it.kind !== 'tool') continue
    if (it.name === 'bash' && it.args?.background && it.output) {
      const id = /\bjob\d+\b/.exec(it.output)?.[0]
      if (id) jobs.set(id, { id, command: String(it.args.command ?? ''), running: true })
    } else if (it.name === 'bash_stop' && it.status === 'done') {
      const job = jobs.get(String(it.args?.id ?? ''))
      if (job) job.running = false
    } else if (it.name === 'bash_output' && it.output && /exited|finished|ended/i.test(it.output.split('\n')[0])) {
      const job = jobs.get(String(it.args?.id ?? ''))
      if (job) job.running = false
    }
  }
  return [...jobs.values()]
}

export interface Share {
  what: 'opening' | 'you' | 'model' | 'tools'
  tokens: number
}
/**
 * Roughly what fills the context: the opening prompt is known, and the rest is shared out by how much text there is of
 * each kind, since a server reports only the total.
 */
export function sharesOf(c: Conversation): Share[] {
  let you = 0
  let model = 0
  let tools = 0
  for (const it of c.items) {
    if (it.kind === 'user') you += it.text.length
    else if (it.kind === 'text') model += it.text.length
    else if (it.kind === 'tool') {
      model += it.args ? JSON.stringify(it.args).length : 0
      tools += it.output?.length ?? 0
    }
  }
  const opening = Math.min(c.info?.opening ?? 0, c.used)
  const rest = Math.max(0, c.used - opening)
  const all = you + model + tools
  const part = (n: number) => (all ? Math.round((n / all) * rest) : 0)
  return [
    { what: 'opening', tokens: all ? opening : c.used },
    { what: 'you', tokens: part(you) },
    { what: 'model', tokens: part(model) },
    { what: 'tools', tokens: part(tools) },
  ]
}

/** What the model is doing, in a few words. */
export function doing(c: Conversation): string {
  const last = c.items[c.items.length - 1]
  if (c.progress) return `Writing ${c.progress.path ?? `a ${c.progress.name} call`}…`
  switch (last?.kind) {
    case 'user':
      return 'Reading…'
    case 'thinking':
      return 'Thinking…'
    case 'text':
      return last.streaming ? 'Writing…' : 'Thinking…'
    case 'tool':
      return last.status === 'waiting' ? 'Needs you: an approval is waiting' : last.status === 'running' ? `Running ${last.name.replace(/^mcp__.+?__/, '').replace(/_/g, ' ')}…` : 'Reading the result…'
    case 'notice':
      return last.server === 'starting' || last.server === 'waiting' ? 'Waiting for its model to be ready…' : 'Working…'
    case 'question':
      return last.answer == null ? 'Needs you: a question' : 'Thinking…'
    case 'plan':
      return last.answer == null ? 'Needs you: a plan is ready' : 'Thinking…'
    default:
      return 'Working…'
  }
}

/** Something in the conversation waits for the person. */
export const needsYou = (c: Conversation | undefined): boolean =>
  !!c?.busy && c.items.slice(-12).some((it) => (it.kind === 'tool' && it.status === 'waiting') || ((it.kind === 'question' || it.kind === 'plan') && it.answer == null))
