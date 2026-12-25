// Demo mode: when the interface is opened in an ordinary browser (no Tauri around it), Tauri's own test mock stands
// in for the back end and plays a scripted conversation and a swarm at work. For working on the design, screenshots
// and trying the interface without models; nothing here runs in the app.
import { emit } from '@tauri-apps/api/event'
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
const now = () => Date.now() / 1000

const profile = (name: string, display: string, context: number, up: boolean | null, more = {}) => ({ name, display, api: 'chat', base_url: `http://127.0.0.1:${8080 + name.length}/v1`, context, vision: false, efforts: [], source: `~/.config/betty/profiles/${name}.toml`, up, ...more })
const HERE = [profile('gemma', 'Gemma 4 27B', 131072, true, { vision: true, efforts: ['low', 'medium', 'high'], effort: 'high', server: { start: true, stop: true } }), profile('qwen', 'Qwen 3 32B', 32768, false, { server: { start: true, stop: true } })]
const THERE: Record<string, Any[]> = { 'you@workstation': [profile('big', 'Qwen 3 Coder 80B', 262144, false, { server: { start: true, stop: true, start_command: 'llama-server -m ~/models/qwen3-coder-80b.gguf --port 8083' } })], 'you@mini-pc': [profile('small', 'Mistral Small 4', 65536, false)] }
const MACHINES = [{ name: 'Laptop', host: '' }, { name: 'Workstation', host: 'you@workstation' }, { name: 'Mini PC', host: 'you@mini-pc' }]

const PAGE = `<!doctype html><meta name=viewport content="width=device-width"><style>body{margin:0;min-height:100vh;display:grid;place-items:center;font:600 20px system-ui;background:linear-gradient(140deg,#e9f5f3,#fdeedd);color:#234}main{text-align:center}b{display:block;font-size:54px;letter-spacing:-2px}input{font:inherit;width:6em;padding:8px 12px;border:0;border-radius:10px;box-shadow:0 0 0 1px #2343}</style><main><p>5 km is</p><b>3.107 mi</b><p><input value="5"></p></main>`

const ev = (session: string, event: Record<string, unknown>) => emit('betty-event', { session, event })
async function stream(session: string, type: 'text' | 'thinking', text: string) {
  for (const piece of text.match(/.{1,6}/gs) ?? []) {
    await ev(session, { type, delta: piece })
    await sleep(12)
  }
}
let changed = false
const patch = (before: string[], after: string[]) => ['@@ -1 +1 @@', ...before.map((l) => '-' + l), ...after.map((l) => '+' + l)].join('\n')
/** The folder's repository: nothing changed until the conversation has written something. */
const repo = () => ({
  repository: true,
  state: {
    top: '/home/you/converter', branch: 'main', head: '3ca792b', uncommitted: changed ? 2 : 0, commits: [],
    files: changed ? [
      { path: 'index.html', how: 'added', added: PAGE.split('><').length, removed: 0, committed: false, patch: patch([], PAGE.replace(/></g, '>\n<').split('\n')) },
      { path: 'parse.py', how: 'changed', added: 1, removed: 1, committed: false, patch: patch(['        out.append((int(m[1]), int(m[2]) - 1))'], ['        out.append((int(m[1]), int(m[2])))']) },
    ] : [],
  },
})
let answered: (() => void) | null = null
const PLAN = ['Run the tests and see what fails', 'Fix the parser', 'Build the page', 'Run the tests again']
const todo = (session: string, id: string, at: number) => {
  void ev(session, { type: 'tool_call', id, name: 'todo', args: { items: PLAN.map((text, i) => ({ text, status: i < at ? 'done' : i === at ? 'in_progress' : 'pending' })) } })
  return ev(session, { type: 'tool_result', id, name: 'todo', ok: true, ms: 1, output: 'Noted.' })
}
const step = (session: string, n: number, read: number, cached: number, wrote: number) =>
  ev(session, { type: 'step', n, usage: { prompt_tokens: read, cached_tokens: cached, completion_tokens: wrote, read_tps: 690 + n * 9, write_tps: 31, total_s: wrote / 31 + (read - cached) / 700 }, stop: 'tool_use' })

async function conversation(s: string, request: string) {
  await ev(s, { type: 'turn_start', turn: 1, text: request })
  // `?long`: a thought that goes on for about a minute, for trying to read back while it is still coming.
  if (new URLSearchParams(location.search).has('long')) for (let n = 1; n < 160; n++) await stream(s, 'thinking', `${n}. The tokenizer reads a range such as 1-4 and the parser takes one from its end. `)
  await stream(s, 'thinking', 'The tests fail on the parser. I should read the test output first, then the parser, then fix the off-by-one in the tokenizer. After that there is a page to build.')
  await todo(s, 't0', 0)
  await step(s, 1, 4860, 0, 164)
  await ev(s, { type: 'tool_call', id: 'c1', name: 'bash', args: { command: 'python3 -m unittest -q' } })
  await sleep(500)
  await ev(s, { type: 'tool_result', id: 'c1', name: 'bash', ok: false, ms: 1420, output: 'FAIL: test_ranges (test_parse.ParseTests)\nAssertionError: [(1, 4)] != [(1, 5)]\n\nRan 12 tests in 0.03s\nFAILED (failures=1)' })
  await ev(s, { type: 'tool_call', id: 'c2', name: 'read', args: { path: '/home/you/converter/parse.py' } })
  await sleep(200)
  await ev(s, { type: 'tool_result', id: 'c2', name: 'read', ok: true, ms: 1, output: '1\tdef ranges(text):\n2\t    out = []\n3\t    for m in RANGE.finditer(text):\n4\t        out.append((int(m[1]), int(m[2]) - 1))\n5\t    return out' })
  await todo(s, 't1', 1)
  await step(s, 2, 9410, 4860, 320)
  await stream(s, 'text', 'The range end is made exclusive twice. Fixing it:')
  await ev(s, { type: 'tool_call', id: 'c3', name: 'edit', args: { path: '/home/you/converter/parse.py', old_text: '    for m in RANGE.finditer(text):\n        out.append((int(m[1]), int(m[2]) - 1))\n    return out', new_text: '    for m in RANGE.finditer(text):\n        out.append((int(m[1]), int(m[2])))\n    return out' } })
  await ev(s, { type: 'approval_request', id: 'c3', name: 'edit', summary: 'Edit parse.py', why: 'it changes a file', session: 'Allow changes to files in the project for the rest of this session' })
  await new Promise<void>((r) => (answered = r))
  await ev(s, { type: 'tool_result', id: 'c3', name: 'edit', ok: true, ms: 2, output: 'Changed parse.py at line 4.' })
  await todo(s, 't2', 2)
  await step(s, 3, 14700, 9410, 410)
  await ev(s, { type: 'tool_call', id: 'c5', name: 'write', args: { path: '/home/you/converter/index.html', content: PAGE.replace(/></g, '>\n<') } })
  await sleep(900)
  await ev(s, { type: 'tool_result', id: 'c5', name: 'write', ok: true, ms: 3, output: 'Created index.html (9 lines).' })
  changed = true
  await step(s, 4, 19810, 14700, 1290)
  await todo(s, 't3', 3)
  await ev(s, { type: 'tool_call', id: 'c4', name: 'bash', args: { command: 'python3 -m unittest -q' } })
  await sleep(400)
  await ev(s, { type: 'tool_result', id: 'c4', name: 'bash', ok: true, ms: 380, output: 'Ran 12 tests in 0.03s\n\nOK' })
  await todo(s, 't4', 4)
  await step(s, 5, 21400, 19810, 190)
  await stream(s, 'text', '\n\nBoth parts are done:\n\n- **The parser**: `ranges()` took one off an end the regex had already made exclusive.\n- **The page**: `index.html` converts as you type.\n\n```python\ndef ranges(text):\n    # The end is exclusive already.\n    return [(int(m[1]), int(m[2])) for m in RANGE.finditer(text)]\n```\n\n| Check | Result |\n| --- | --- |\n| Unit tests | 12 passed |\n| Page | opens, converts |')
  await ev(s, { type: 'turn_end', turn: 1, steps: 5, reason: 'done' })
}

// ── The swarm ─────────────────────────────────────────────────────────────────
type Any = Record<string, any>
export const NAMES: Record<string, string> = { lead: 'Ada', builder: 'Big Red', tester: 'Pip' }
const PACES: Record<string, Any> = { lead: { writes: 38, step: 9 }, builder: { writes: 112, step: 4 }, tester: { writes: 21, step: 16 } }
function team() {
  const t = now()
  const agent = (name: string, role: string, machine: string, model: string, status: string, used: number, max: number, detail = ''): Any => ({ name, called: NAMES[name], seat: 0, host: '', profile: '', since: t, why: '', needs: '', role, machine, model, status, detail, context_used: used, context_max: max, last_heard: t - 3, pace: PACES[name], question: null, session: `swarm:${name}` })
  const task = (id: number, owner: string, title: string, status: string, note = ''): Any => ({ id, title, detail: `**${title}.** Put the finished files on the board, with how you checked them.`, owner, by: 'lead', status, note, after: [], files: [], ts: t - 500 + id * 20, began: status === 'todo' ? 0 : t - 440 + id * 60, updated: t - 90 + id * 10 })
  return {
    agents: [agent('lead', 'coordinator', 'Workstation', 'Qwen 3 Coder 80B', 'working', 61200, 262144), agent('builder', 'worker', 'Laptop', 'Gemma 4 27B', 'working', 47800, 131072), agent('tester', 'worker', 'Mini PC', 'Mistral Small 4', 'idle', 46100, 65536)],
    messages: [
      { id: 1, ts: t - 600, from: 'person', to: 'lead', text: 'Build a small unit converter: `units.py`, a command line, a page, and tests for all of it.', kind: 'message' },
      { id: 2, ts: t - 560, from: 'lead', to: 'builder', text: 'units.py, with convert() for length and mass\nRaise ValueError for unknown units.', kind: 'task', task: 1 },
      { id: 3, ts: t - 555, from: 'lead', to: 'tester', text: 'Tests for the command line\n`python3 cli.py 5 km mi` prints `5 km = 3.107 mi`.', kind: 'task', task: 2 },
      { id: 4, ts: t - 300, from: 'tester', to: 'lead', text: 'The tests are on the board. One question: should an unknown unit exit with **1** or **2**? I went with 2, as argparse does.', kind: 'message' },
      { id: 5, ts: t - 290, from: 'lead', to: 'tester', text: '2 is right, keep it.', kind: 'message' },
      { id: 6, ts: t - 120, from: 'lead', to: 'builder', text: 'index.html, converting as you type\nPlain HTML, no libraries.', kind: 'task', task: 3 },
    ],
    tasks: [task(1, 'builder', 'units.py, with convert() for length and mass', 'done', '14 tests pass.'), task(2, 'tester', 'Tests for the command line', 'done', 'All 9 pass against cli.py.'), task(3, 'builder', 'index.html, converting as you type', 'doing'), task(4, 'tester', 'Check the page in a browser', 'todo'), { ...task(5, '', 'Temperatures: °C, °F and K', 'todo'), files: ['units.py'] }, { ...task(6, '', 'A README with three examples', 'todo'), after: [3, 5], files: ['README.md'] }] as Any[],
    files: [{ name: 'units.py', by: 'builder', ts: t - 280, size: 1420, text: true }, { name: 'test_cli.py', by: 'tester', ts: t - 300, size: 2210, text: true }, { name: 'index.html', by: 'builder', ts: t - 40, size: 780, text: true }, { name: 'sounds/done.wav', by: 'builder', ts: t - 35, size: 88244, text: false }] as Any[],
    activity: { lead: [{ ts: t - 5, what: 'tool', text: 'bash python3 -m unittest -v' }], builder: [{ ts: t - 3, what: 'tool', text: 'write index.html' }], tester: [{ ts: t - 60, what: 'reply', text: 'All 9 pass.' }] },
  }
}
let swarm: ReturnType<typeof team> | null = null
let beat = 0
let talking = 0
/** The swarm goes on by itself: messages, tasks, an agent that asks, one that goes down and comes back. */
function play() {
  let id = 6
  const say = (from: string, to: string, text: string, kind = 'message') => emit('swarm', { type: 'message', message: { id: ++id, ts: now(), from, to, text, kind } })
  const agent = (name: string, change: Any) => {
    const a = swarm!.agents.find((x) => x.name === name)!
    Object.assign(a, change, { last_heard: now() })
    void emit('swarm', { type: 'agent', agent: { ...a } })
  }
  const task = (n: number, status: string, note = '', owner?: string) => {
    const t = swarm!.tasks[n - 1]
    Object.assign(t, { status, note, updated: now(), began: t.began || now(), owner: owner ?? t.owner })
    void emit('swarm', { type: 'task', task: { ...t } })
  }
  const scene = [
    () => void say('builder', 'lead', 'The page is on the board. It converts on every keystroke and says so when a unit is unknown.'),
    () => (void task(3, 'done', 'Works in Firefox and Chromium.'), void task(5, 'doing', '', 'builder'), agent('builder', { status: 'working', detail: 'board_take', context_used: 52400 })),
    () => (void say('lead', 'tester', 'Check the page in a browser\nTry a negative number and an empty box.', 'task'), void task(4, 'doing'), agent('tester', { status: 'working', context_used: 48900 })),
    () => (agent('tester', { status: 'working', context_used: 57300, question: { id: 'q', text: 'Should an empty box show nothing, or 0?', options: ['Nothing', '0'], to: 'person' } }), void say('tester', 'person', 'Should an empty box show nothing, or 0?', 'question')),
    () => (agent('builder', { status: 'recovering', since: now(), detail: 'starting its model' }), void say('board', 'person', 'Big Red’s model server stopped. It is being brought back, and Big Red goes on when it is there.', 'note')),
    () => (agent('builder', { status: 'idle' }), void say('board', 'person', 'Big Red’s model is running again.', 'note')),
    () => (agent('tester', { status: 'down', since: now(), question: null, detail: 'its computer can’t be reached; still trying', why: 'ssh: connect to host mini-pc port 22: No route to host' }), void say('board', 'lead', 'Pip’s computer can’t be reached. Don’t wait for it. You’ll hear when it is back.\n\nIt had this task: 4 (Check the page).', 'system')),
  ]
  let n = 0
  clearInterval(beat)
  beat = window.setInterval(() => (swarm && n < scene.length ? scene[n++]() : clearInterval(beat)), 5200)
}

const SAVED = [
  ['Make the login page remember the last user', 0.2, 6], ['Why is the nightly build slower since Tuesday?', 5, 3], ['Write a script that renames my scans by date', 27, 9], ['Port the parser to Rust', 30, 14], ['Explain this repository to me', 100, 2],
].map(([first, hours, requests], i) => ({ id: `s${i}`, cwd: '/home/you/converter', model: 'Gemma 4 27B', changed: now() - Number(hours) * 3600, requests, first }))

export function startDemo() {
  mockWindows('main')
  // Something like a desktop behind the see-through window.
  document.documentElement.style.background = 'radial-gradient(circle at 25% 80%, #2c6e63, transparent 45%), radial-gradient(circle at 80% 30%, #7b4b8a, transparent 50%), linear-gradient(130deg, #1c2b45, #3d5a78)'
  mockIPC(answer(), { shouldMockEvents: true })
}

// ── Tools: made-up servers, in the form the registry's have ───────────────────
const input = (id: string, description: string, more: Any = {}): Any => ({ id, description, required: false, secret: false, default: '', placeholder: '', choices: [], kind: 'text', many: false, ...more })
const way = (number: number, more: Any): Any => ({ number, online: false, source: 'npm', runs: '', needs: 'npx', missing: false, comes_with: '', why_not: '', notes: [], inputs: [], ...more })
const entry = (name: string, title: string, description: string, ways: Any[], more: Any = {}): Any => ({ name, title, description, version: '1.4.0', status: 'active', status_message: '', repository: `https://example.com/${name.split('/')[1]}`, website: '', published: '2026-11-02T10:00:00Z', ways, usable: ways.some((w) => !w.why_not), added: null, short: name.split('/')[1].replace(/-?(mcp|server)-?/g, '') || 'server', ...more })
const REGISTRY: Any[] = [
  entry('io.github.lighthouse-labs/browser-mcp', 'Lighthouse Browser', 'Open pages in a real browser, click, type and take pictures.', [way(1, { runs: 'npx -y @lighthouse-labs/browser-mcp@1.4.0 --profile <profile>', inputs: [input('profile', 'A folder for its cookies and logins', { kind: 'path', placeholder: '/home/you/browser' }), input('window', 'Show the browser while it works', { kind: 'switch' })] })]),
  entry('com.example.tidewater/tides', 'Tidewater', 'Tides, wind and weather for any harbour in the world.', [way(1, { online: true, source: 'mcp.tidewater.example.com', runs: 'https://mcp.tidewater.example.com/mcp', needs: '', inputs: [input('Authorization', 'Your key, from your account page', { required: true, secret: true })] }), way(2, { source: 'PyPI', needs: 'uvx', runs: 'uvx tidewater-mcp@1.4.0', inputs: [input('TIDEWATER_KEY', 'Your key, from your account page', { required: true, secret: true }), input('UNITS', 'What to measure in', { choices: ['metric', 'imperial'], default: 'metric' })] })]),
  entry('io.github.someone/postgres-notebook', 'Postgres Notebook', 'Ask a Postgres database questions, without changing anything in it.', [way(1, { source: 'PyPI', needs: 'uvx', runs: 'uvx postgres-notebook@1.4.0', inputs: [input('DATABASE_URL', 'Where the database is, and how to sign in', { required: true, secret: true, placeholder: 'postgres://…' })] })]),
  entry('io.github.paperboat/filesystem', 'Paperboat Files', 'Read and search the folders that you name.', [way(1, { runs: 'npx -y @paperboat/filesystem@1.4.0 <folders>', inputs: [input('folders', 'The folders it may read', { required: true, kind: 'path', many: true })] })]),
  entry('org.example.papers/docs-search', 'Papers', 'Search scientific papers, and fetch their text.', [way(1, { online: true, source: 'papers.example.org', runs: 'https://papers.example.org/mcp', needs: '' })]),
  entry('io.github.someone/desk-notes', 'Desk Notes', 'Look things up in your notes, and add to them.', [way(1, { source: 'a bundle', needs: '', why_not: 'It comes as a bundle made for other desktop apps, which Betty can’t open.' })]),
]
const toolServers: Record<string, Any[]> = { '': [{ name: 'papers', from: 'org.example.papers/docs-search', online: true, runs: 'papers.example.org', on: true, missing: false }] }

/** What the made-up back end says to each command. The phone's demo (src/phone/demo.ts) asks it too. */
export function answer(): (cmd: string, args: any) => Promise<unknown> {
  const kept: Any = { settings: { machines: MACHINES, you: 'Sam', voice: { url: 'http://127.0.0.1:8098', start: '', stop: '', model: '' } } }
  const of = (args: any) => ((args.host ? THERE[args.host] : HERE) as Any[]).find((p) => p.name === args.profile)!
  const page = URL.createObjectURL(new Blob([PAGE], { type: 'text/html' })) + '#'
  return async (cmd, args: any) => {
    switch (cmd) {
      case 'machine_status':
        await sleep(300)
        return args.host ? (THERE[args.host] ?? Promise.reject('No route to host')) : HERE
      case 'model_server':
        await sleep(1500)
        of(args).up = args.action === 'start'
        return args.action === 'start' ? 'It is running.' : 'Stopped.'
      case 'model_server_setup':
        of(args).server = { start: true, stop: true, start_command: args.start, stop_command: args.stop }
        return 'Saved.'
      case 'tool_servers':
        return { servers: [...(toolServers[args.host ?? ''] ?? [])], file: '~/.config/betty/settings.toml', registry: '' }
      case 'tool_search':
        await sleep(400)
        return { servers: REGISTRY.filter((e) => `${e.name} ${e.title}`.toLowerCase().includes(args.words.toLowerCase())), next: null, old: false }
      case 'tool_add': {
        await sleep(300)
        const e = REGISTRY.find((x) => x.name === args.adding.name)!
        const w = e.ways.find((x: Any) => x.number === args.adding.way)
        ;(toolServers[args.host ?? ''] ??= []).push({ name: args.adding.called, from: e.name, online: w.online, runs: w.online ? w.source : w.runs, on: true, missing: false })
        return { name: args.adding.called }
      }
      case 'tool_try':
        await sleep(2500)
        return { ok: true, tools: [{ name: 'find_harbour', description: 'Look up a harbour by its name, or the nearest one to a place.', reads: true }, { name: 'next_tides', description: 'High and low water at a harbour for the next days.', reads: true }, { name: 'set_alert', description: 'Send you a message before a tide or a storm.', reads: false }] }
      case 'tool_change': {
        const all = toolServers[args.host ?? ''] ?? []
        toolServers[args.host ?? ''] = args.how === 'remove' ? all.filter((x) => x.name !== args.name) : all.map((x) => (x.name === args.name ? { ...x, on: args.how === 'on' } : x))
        return null
      }
      case 'repo_state':
        return args.host ? { repository: false } : repo()
      case 'repo_commit':
        await sleep(600)
        changed = false
        return { commit: { id: '9f31c0e', subject: args.message } }
      case 'saved_sessions':
        return args.host ? [] : SAVED
      case 'saved_session':
        return [{ session: { id: args.id, model: 'Gemma 4 27B', cwd: '/home/you/converter' } }, { t: 1, message: { role: 'user', content: [{ type: 'text', text: SAVED.find((s) => s.id === args.id)?.first }] } }, { t: 9, message: { role: 'assistant', text: 'Done: it is kept in `localStorage` and filled in when the page opens.', calls: [] } }, { t: 9, event: { type: 'step', n: 1, usage: { prompt_tokens: 5200, cached_tokens: 0, completion_tokens: 90, read_tps: 700, write_tps: 31 } } }, { t: 9, event: { type: 'turn_end', steps: 1, reason: 'done' } }]
      case 'start_session': {
        const id = 'demo-' + Math.random().toString(36).slice(2, 8)
        setTimeout(() => ev(id, { type: 'ready', protocol: 1, session: id, model: HERE[0].display, cwd: '/home/you/converter', tools: Array(20).fill('t'), opening_tokens: 2412, context: 131072, efforts: ['low', 'medium', 'high'], effort: 'high' }), 200)
        return id
      }
      case 'send': {
        const m = args.message
        if (m.type === 'request') setTimeout(() => conversation(args.session, m.text), 500)
        if (m.type === 'approval') (void ev(args.session, { type: 'approval_given', id: m.id, allowed: m.answer !== 'no' }), answered?.())
        if (m.type === 'command' && m.text.startsWith('/mode')) void ev(args.session, { type: 'mode_changed', mode: m.text.slice(6) })
        if (m.type === 'command' && m.text.startsWith('/rewind')) {
          const lists = { files: [{ path: 'index.html', how: 'removed' }, { path: 'parse.py', how: 'put_back' }], left: [], cannot: ['If a command changed files that git ignores, or anything outside this folder, that stays as it is.'] }
          if (m.text.includes('--look')) void ev(args.session, { type: 'rewind_plan', request: 1, requests_removed: 1, text: '', ...lists })
          else void ev(args.session, { type: 'rewound', request: 1, requests_removed: 1, messages_removed: 9 }).then(() => (changed = m.text.includes('--keep-files'), changed ? undefined : ev(args.session, { type: 'files_put_back', ...lists })))
        }
        if (m.type === 'command' && m.text === '/redo') (changed = true), void ev(args.session, { type: 'redone', requests: 1, files: [], left: [] })
        if (m.type === 'command' && m.text.startsWith('/effort')) void ev(args.session, { type: 'effort_changed', effort: m.text.slice(8) })
        return null
      }
      case 'swarm_state':
        return null
      case 'awake':
        return []
      case 'swarm_start':
        swarm = team()
        setTimeout(() => (void conversation('swarm:builder', 'New on the board for you: index.html, converting as you type'), play()), 400)
        return swarm
      case 'swarm_stop':
        swarm = null
        return null
      case 'swarm_post':
        return emit('swarm', { type: 'message', message: { id: Date.now(), ts: now(), from: 'person', to: args.to, text: args.text, kind: 'message' } })
      case 'swarm_task_add': {
        const t = { id: swarm!.tasks.length + 1, title: args.title, detail: args.detail, owner: args.to, by: 'person', status: 'todo', note: '', after: [], files: [], ts: now(), began: 0, updated: now() }
        swarm!.tasks.push(t)
        void emit('swarm', { type: 'task', task: t })
        return null
      }
      case 'swarm_task_set': {
        const t = swarm!.tasks.find((x) => x.id === args.id)!
        Object.assign(t, args.status === 'open' ? { status: 'todo', owner: '', began: 0 } : { status: 'dropped' }, { updated: now() })
        void emit('swarm', { type: 'task', task: { ...t } })
        return null
      }
      case 'swarm_retry': {
        const a = swarm?.agents.find((x) => x.name === args.id)
        if (!a) return null
        const show = (change: Any) => emit('swarm', { type: 'agent', agent: { ...Object.assign(a, change) } })
        void show({ status: 'recovering', since: now(), detail: 'connecting to its computer' })
        setTimeout(() => (void show({ status: 'idle', why: '' }), void emit('swarm', { type: 'message', message: { id: Date.now(), ts: now(), from: 'board', to: 'person', text: `${a.called} is back.`, kind: 'note' } })), 3000)
        return null
      }
      case 'swarm_rename': {
        const a = swarm?.agents.find((x) => x.name === args.id)
        if (!a) return null
        void emit('swarm', { type: 'message', message: { id: Date.now(), ts: now(), from: 'board', to: 'person', text: `${a.called} is now called ${args.called}.`, kind: 'system' } })
        a.called = args.called
        return emit('swarm', { type: 'agent', agent: { ...a } })
      }
      case 'voice_listen':
        clearInterval(talking)
        talking = window.setInterval(() => void emit('voice', { level: Math.max(0, 0.45 + 0.4 * Math.sin(Date.now() / 260) * Math.sin(Date.now() / 90)) }), 50)
        return null
      case 'voice_finish':
        clearInterval(talking)
        await sleep(900)
        return 'Add a dark theme to the page, and remember which one I picked.'
      case 'voice_forget':
        clearInterval(talking)
        return null
      case 'voice_check':
        return true
      case 'swarm_file':
        return args.name.endsWith('.html') ? PAGE.replace(/></g, '>\n<') : 'import sys\nfrom units import convert\n\n\ndef main(argv):\n    value, a, b = argv\n    print(f"{value} {a} = {convert(float(value), a, b):.4g} {b}")\n'
      case 'preview_address':
        return page
      case 'glass':
        return args.on
      case 'folder':
        return true
      case 'desktop_dark':
        return null
      case 'about':
        return { version: '0.2.0', betty: '~/.local/bin/betty', betty_version: 'betty 0.1.0', config: '~/.config/shannon-v2' }
      case 'load_config':
        return kept[args.name] ?? null
      case 'save_config':
        kept[args.name] = args.value
        return null
      case 'home':
        return '/home/you'
      default:
        return null
    }
  }
}
