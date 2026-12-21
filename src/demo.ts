// Demo mode: when the interface is opened in an ordinary browser (no Tauri around it), Tauri's own test mock stands
// in for the back end and plays a scripted conversation and a sample swarm. For working on the design, screenshots
// and trying the interface without models; nothing here runs in the app.
import { emit } from '@tauri-apps/api/event'
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
const now = () => Date.now() / 1000

const PROFILES = [
  { name: 'qwen', display: 'Qwen 3 32B (llama.cpp)', api: 'chat', base_url: 'http://127.0.0.1:8080/v1', context: 32768, vision: false, efforts: [], source: '~/.config/betty/profiles/qwen.toml' },
  { name: 'gemma', display: 'Gemma 4 27B (vLLM)', api: 'chat', base_url: 'http://127.0.0.1:8000/v1', context: 131072, vision: true, efforts: ['low', 'medium', 'high'], effort: 'high', source: '~/.config/betty/profiles/gemma.toml' },
]

async function stream(session: string, type: 'text' | 'thinking', text: string) {
  for (const piece of text.match(/.{1,6}/gs) ?? []) {
    await emit('betty-event', { session, event: { type, delta: piece } })
    await sleep(14)
  }
}

let pendingApproval: (() => void) | null = null

async function conversation(session: string, request: string) {
  const ev = (event: Record<string, unknown>) => emit('betty-event', { session, event })
  await ev({ type: 'turn_start', turn: 1, text: request })
  await stream(session, 'thinking', 'The tests fail on the parser. I should read the test output first, then the parser, then fix the off-by-one in the tokenizer.')
  await ev({ type: 'step', n: 1, usage: { prompt_tokens: 2860, cached_tokens: 0, completion_tokens: 64, read_tps: 712, write_tps: 31 }, stop: 'tool_use' })
  await ev({ type: 'tool_call', id: 'c1', name: 'bash', args: { command: 'python3 -m unittest -q' } })
  await sleep(500)
  await ev({ type: 'tool_result', id: 'c1', name: 'bash', ok: false, ms: 420, output: 'FAIL: test_ranges (test_parse.ParseTests)\nAssertionError: [(1, 4)] != [(1, 5)]\n\nRan 12 tests in 0.03s\nFAILED (failures=1)' })
  await ev({ type: 'tool_call', id: 'c2', name: 'read', args: { path: 'parse.py' } })
  await sleep(200)
  await ev({ type: 'tool_result', id: 'c2', name: 'read', ok: true, ms: 1, output: '1\tdef ranges(text):\n2\t    out = []\n3\t    for m in RANGE.finditer(text):\n4\t        out.append((int(m[1]), int(m[2]) - 1))\n5\t    return out' })
  await ev({ type: 'step', n: 2, usage: { prompt_tokens: 3410, cached_tokens: 2860, completion_tokens: 120, read_tps: 690, write_tps: 30 }, stop: 'tool_use' })
  await stream(session, 'text', 'The range end is made exclusive twice. Fixing it:')
  await ev({ type: 'tool_call', id: 'c3', name: 'edit', args: { path: 'parse.py', old_text: '        out.append((int(m[1]), int(m[2]) - 1))', new_text: '        out.append((int(m[1]), int(m[2])))' } })
  await ev({ type: 'approval_needed', id: 'c3', name: 'edit', args: {} })
  await ev({ type: 'approval_request', id: 'c3', name: 'edit', summary: 'edit parse.py', why: 'it changes a file', session: 'allow changes to files in the project for the rest of this session' })
  await new Promise<void>((r) => (pendingApproval = r))
  await ev({ type: 'tool_result', id: 'c3', name: 'edit', ok: true, ms: 2, output: 'Changed parse.py at line 4.' })
  await ev({ type: 'step', n: 3, usage: { prompt_tokens: 3700, cached_tokens: 3410, completion_tokens: 40, read_tps: 705, write_tps: 31 }, stop: 'tool_use' })
  await ev({ type: 'tool_call', id: 'c4', name: 'bash', args: { command: 'python3 -m unittest -q' } })
  await sleep(400)
  await ev({ type: 'tool_result', id: 'c4', name: 'bash', ok: true, ms: 380, output: 'Ran 12 tests in 0.03s\n\nOK' })
  await ev({ type: 'step', n: 4, usage: { prompt_tokens: 3810, cached_tokens: 3700, completion_tokens: 90, read_tps: 720, write_tps: 31 }, stop: 'end' })
  await stream(session, 'text', '\n\nFixed: `ranges()` subtracted one from the end, which the regex had already made exclusive. All **12 tests** pass now.')
  await ev({ type: 'turn_end', turn: 1, steps: 4, reason: 'done' })
}

function swarmSnapshot() {
  const t = now()
  const agents = [
    { name: 'lead', role: 'coordinator', machine: 'workstation', model: 'Gemma 4 27B (vLLM)', status: 'idle', detail: 'turn 2 ended: done', context_used: 14210, context_max: 131072, last_heard: t - 20, question: null, session: 'swarm:lead' },
    { name: 'builder', role: 'worker', machine: 'laptop', model: 'Qwen 3 32B (llama.cpp)', status: 'working', detail: 'thinking (4,500 characters)', context_used: 11800, context_max: 32768, last_heard: t - 3, question: null, session: 'swarm:builder' },
    { name: 'tester', role: 'worker', machine: 'mini-pc', model: 'Mistral Small 4 (Ollama)', status: 'down', detail: 'its Betty process ended (exit code 255): Connection to mini-pc closed by remote host.', context_used: 6100, context_max: 32768, last_heard: t - 400, question: null, session: 'swarm:tester' },
  ]
  return {
    agents,
    messages: [
      { id: 1, ts: t - 600, from: 'person', to: 'lead', text: 'Build a small unit converter: units.py, a CLI, and tests for both. Split it between the workers.', kind: 'message' },
      { id: 2, ts: t - 590, from: 'lead', to: 'builder', text: 'Task 1: units.py with convert(value, from_unit, to_unit) for length and mass, raising ValueError for unknown units. Put it on the board with tests.', kind: 'message' },
      { id: 3, ts: t - 589, from: 'lead', to: 'tester', text: 'Task 2: cli.py and test_cli.py. `python3 cli.py 5 km mi` prints `5 km = 3.107 mi`.', kind: 'message' },
      { id: 4, ts: t - 410, from: 'board', to: 'lead', text: 'tester is down: its Betty process ended (exit code 255): Connection to mini-pc closed by remote host. Don’t wait for it; do its part another way.', kind: 'system' },
      { id: 5, ts: t - 395, from: 'lead', to: 'person', text: 'tester went down, so I am writing cli.py and its tests myself. builder is still on units.py.', kind: 'message' },
    ],
    files: [{ name: 'cli.py', by: 'lead', ts: t - 200, size: 918 }],
    activity: {
      lead: [
        { ts: t - 300, what: 'tool', text: 'write {"path": "cli.py"}' },
        { ts: t - 210, what: 'tool', text: 'bash {"command": "python3 -m unittest test_cli -v"}' },
        { ts: t - 200, what: 'step', text: 'step 6: read 14210 (13900 cached), wrote 220, 1380 read/s, 61 written/s' },
      ],
      builder: [
        { ts: t - 60, what: 'tool', text: 'write {"path": "units.py"}' },
        { ts: t - 30, what: 'step', text: 'step 3: read 11800 (11400 cached), wrote 640, 410 read/s, 18 written/s' },
      ],
      tester: [{ ts: t - 410, what: 'error', text: 'its Betty process ended (exit code 255)' }],
    },
  }
}

export function startDemo() {
  mockWindows('main')
  let swarm: ReturnType<typeof swarmSnapshot> | null = null
  mockIPC(
    async (cmd, args: any) => {
      switch (cmd) {
        case 'profiles':
          return PROFILES
        case 'start_session': {
          const id = 'demo-' + Math.random().toString(36).slice(2, 8)
          setTimeout(() => emit('betty-event', { session: id, event: { type: 'ready', protocol: 1, session: id, model: PROFILES[1].display, cwd: args.cwd, tools: Array(20).fill('t'), opening_tokens: 2412, context: 131072, efforts: ['low', 'medium', 'high'], effort: 'high' } }), 300)
          return id
        }
        case 'send':
          if (args.message.type === 'request') conversation(args.session, args.message.text)
          if (args.message.type === 'approval') {
            emit('betty-event', { session: args.session, event: { type: 'approval_given', id: args.message.id, allowed: args.message.answer !== 'no' } })
            pendingApproval?.()
          }
          return null
        case 'swarm_state':
          return swarm
        case 'swarm_start':
          swarm = swarmSnapshot()
          return swarm
        case 'swarm_stop':
          swarm = null
          return null
        case 'swarm_post':
          return null
        case 'swarm_file':
          return 'import sys\nfrom units import convert\n\n\ndef main(argv):\n    ...\n'
        case 'load_config':
          return null
        case 'home':
          return '/home/you'
        default:
          return null
      }
    },
    { shouldMockEvents: true },
  )
}
