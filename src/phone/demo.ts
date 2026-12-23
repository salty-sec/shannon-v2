// The phone's demo mode (npm run dev, then http://127.0.0.1:1420/?phone): the desktop's made-up back end, seen from a
// phone. For working on the design and taking pictures of it; nothing here runs in the app.
//   &pair   starts before pairing      &empty   starts with no conversations
import { emit, listen } from '@tauri-apps/api/event'
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import type { BettyEvent, Summary } from '../api'
import { answer } from '../demo'

const now = () => Date.now() / 1000
const has = (k: string) => new URLSearchParams(location.search).has(k)

const summary = (id: string, topic: string, more: Partial<Summary> = {}): Summary => ({
  id, title: 'converter', cwd: '/home/you/converter', profile: 'gemma', host: '', mode: 'default', model: 'Gemma 4 27B', topic, last: '', busy: false, waiting: null, ended: false, context_used: 21400, context_max: 131072, at: now(), ...more,
})

export function startPhoneDemo() {
  mockWindows('main')
  const desk = answer()
  const files = [
    { id: 'f1', name: 'bench-results.csv', path: 'out/bench-results.csv', from: 'tokenizer', session: 's2', note: 'All four quantizations, three runs each.', size: 18_400, ts: now() - 5400 },
    { id: 'f2', name: 'converter.zip', path: 'converter.zip', from: 'Ada (swarm)', session: 'swarm:lead', note: 'The page, the command line and the tests, ready to run.', size: 48_210, ts: now() - 9000 },
  ]
  const talks: Record<string, Summary> = {}
  const logs: Record<string, BettyEvent[]> = {}
  if (!has('empty'))
    for (const s of [
      summary('s1', 'Why is the nightly build slower since Tuesday?', { title: 'nightly', busy: true, context_used: 84_000, at: now() - 40 }),
      summary('s2', 'Benchmark the tokenizer on both machines', { title: 'tokenizer', host: 'you@workstation', model: 'Qwen 3 Coder 80B', context_max: 262144, context_used: 61_000, last: 'The new one is 2.3 times as fast on the workstation, and the results are in your files.', at: now() - 5400 }),
      summary('s3', 'Rename my scans by date', { title: 'scans', last: 'Done: 214 files renamed, and nothing was overwritten.', context_used: 12_400, at: now() - 90_000 }),
    ])
      talks[s.id] = s
  let seq = 0
  const push = (event: string, payload: unknown) => emit('phone-push', { event, seq: ++seq, payload })
  let link = { n: 1, paired: !has('pair'), status: has('pair') ? 'unpaired' : 'connected', why: '', address: has('pair') ? null : '10.66.0.2', computer: has('pair') ? null : 'workshop', watch: true, autosave: false }

  const call: Record<string, (p: any) => unknown> = {
    state: async () => ({
      seq, sessions: Object.values(talks), swarm: await desk('swarm_state', {}), files,
      last_session: { host: '', cwd: '/home/you/converter', profile: 'gemma', mode: 'default', folders: { '': ['/home/you/converter', '/home/you/nightly', '/home/you/scans'] } },
      saved_swarm: { stall_minutes: 5, agents: [['Ada', 'coordinator', 'Workstation'], ['Big Red', 'worker', 'Laptop'], ['Pip', 'worker', 'Mini PC']].map(([name, role, machine]) => ({ name, role, machine, host: '', profile: '', workdir: '', model: '' })) },
      settings: { you: 'Sam', palette: new URLSearchParams(location.search).get('palette') ?? 'signal', companion: 'snail', machines: [{ name: 'Laptop', host: '' }, { name: 'Workstation', host: 'you@workstation' }, { name: 'Mini PC', host: 'you@mini-pc' }] },
    }),
    history: ({ session }) => ({ seq, events: logs[session] ?? [] }),
    profiles: ({ host }) => desk('machine_status', { host }),
    start_session: async (p) => {
      const id = (await desk('start_session', p)) as string
      talks[id] = summary(id, '', { title: p.cwd.split('/').pop(), cwd: p.cwd, host: p.host, mode: p.mode, context_used: 0 })
      void push('session', talks[id])
      return id
    },
    send: (p) => desk('send', p),
    stop_session: ({ session }) => {
      delete talks[session]
      return push('session', { id: session, gone: true })
    },
    swarm_start: async () => {
      const snapshot = await desk('swarm_start', {})
      void push('swarm', { type: 'started', snapshot })
      return snapshot
    },
    swarm_stop: async () => (await desk('swarm_stop', {}), push('swarm', { type: 'stopped' })),
    swarm_post: (p) => desk('swarm_post', p),
    swarm_file: (p) => desk('swarm_file', p),
    fetch: ({ session, path }) => ({ ...files[0], id: `${session}:${path}` }),
    file_remove: () => null,
  }
  mockIPC(
    async (cmd, args: any) => {
      switch (cmd) {
        case 'phone_state':
          return link
        case 'phone_pair':
          await new Promise((r) => setTimeout(r, 1800))
          return (link = { ...link, n: link.n + 1, paired: true, status: 'connected', address: args.address, computer: 'workshop' })
        case 'phone_choose':
          return (link = { ...link, n: link.n + 1, [args.choice]: args.on })
        case 'phone_call':
          return call[args.method]?.(args.params) ?? null
        case 'phone_save':
        case 'phone_save_text':
          await new Promise((r) => setTimeout(r, 600))
          return 'content://saved'
        default:
          return null
      }
    },
    { shouldMockEvents: true },
  )
  void listen<{ session: string; event: BettyEvent }>('betty-event', ({ payload: { session, event: e } }) => {
    ;(logs[session] ??= []).push(e)
    void push('betty-event', { session, event: e })
    const s = talks[session]
    if (!s) return
    const was = JSON.stringify(s)
    if (e.type === 'ready') (s.model = e.model), (s.context_max = e.context), (s.context_used ||= e.opening_tokens)
    if (e.type === 'turn_start') (s.busy = true), (s.topic ||= e.text)
    if (e.type === 'approval_request') s.waiting = { kind: 'approval', id: e.id, text: e.summary }
    if (e.type === 'approval_given') s.waiting = null
    if (e.type === 'step') s.context_used = e.usage.prompt_tokens + e.usage.completion_tokens
    if (e.type === 'mode_changed') s.mode = e.mode
    if (e.type === 'turn_end') (s.busy = false), (s.last = 'Both parts are done: the parser and the page.')
    if (JSON.stringify(s) !== was) void push('session', { ...s, at: (s.at = now()) })
  })
  void listen('swarm', (e) => push('swarm', e.payload))
}
