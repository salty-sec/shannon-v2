// The app testing itself (SHANNON_SELFTEST=1): it clicks and types through its own screens as a person would, with
// real models, and reports each step on the back end's standard output, then quits. It checks what the spec asks of
// the system's web view (glass and blur, the microphone, fonts), a whole conversation, and a whole swarm.
import { invoke } from '@tauri-apps/api/core'

const say = (line: string) => invoke('report', { line })
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
const t0 = Date.now()
const secs = () => ((Date.now() - t0) / 1000).toFixed(1) + 's'

async function until<T>(what: string, f: () => T | null | undefined | false, minutes = 3): Promise<T> {
  const end = Date.now() + minutes * 60_000
  for (;;) {
    const v = f()
    if (v) return v
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`)
    await sleep(300)
  }
}

const $ = <T extends Element = HTMLElement>(sel: string) => document.querySelector<T>(sel)
const $$ = (sel: string) => Array.from(document.querySelectorAll<HTMLElement>(sel))
const byText = (sel: string, text: string) => $$(sel).find((e) => e.textContent?.trim().startsWith(text))

/** Set a React-controlled field's value the way typing would. */
function fill(el: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement, value: string) {
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype
  Object.getOwnPropertyDescriptor(proto, 'value')!.set!.call(el, value)
  el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }))
}

export interface SelftestOptions {
  profile: string
  folder: string
  swarmTask: string
}

export async function selftest(o: SelftestOptions) {
  let failed = 0
  const check = async (name: string, ok: boolean, detail = '') => {
    if (!ok) failed++
    await say(`${ok ? 'PASS' : 'FAIL'} ${secs()} ${name}${detail ? ` — ${detail}` : ''}`)
  }
  try {
    // What the spec asks of WebKitGTK before the port: glass and blur, the microphone, fonts.
    await check('web view: backdrop blur (glass)', CSS.supports('backdrop-filter', 'blur(4px)') || CSS.supports('-webkit-backdrop-filter', 'blur(4px)'))
    await check('web view: color-mix (palettes)', CSS.supports('color', 'color-mix(in oklab, red 50%, blue)'))
    await check('web view: microphone API (voice input)', !!navigator.mediaDevices?.getUserMedia)
    await check('web view: iframes (live preview)', typeof HTMLIFrameElement !== 'undefined')
    await say(`info: ${navigator.userAgent}`)
    const bar = $('.bar') ?? $('.sidebar')
    await say(`info: sidebar backdrop ${getComputedStyle($('.composer') ?? bar!).backdropFilter || '(none on this element)'}; fonts: ${getComputedStyle(document.body).fontFamily}`)

    // A conversation, through the New conversation dialog.
    byText('button', 'New conversation')!.click()
    const folder = await until('the dialog', () => $<HTMLInputElement>('.dialog input[placeholder="~/code/my-project"]'))
    fill(folder, o.folder)
    const select = await until('the profiles', () => {
      const s = $<HTMLSelectElement>('.dialog select')
      return s && s.options.length > 1 && !s.disabled ? s : null
    })
    await check('profiles listed from betty profiles --json', select.options.length > 1, `${select.options.length} profiles`)
    fill(select, o.profile)
    await sleep(200)
    byText('.dialog button', 'Start')!.click()
    // Ready: the bar names the model (it comes from Betty's ready event); the conversation may already hold Betty's
    // notices (the sandbox, tools left out), so the empty "Ready" placeholder isn't a sign to wait for.
    await until('Betty to be ready', () => $$('.bar .chip').length >= 2 || $$('.empty h2').find((h) => h.textContent === 'Ready'), 2)
    await check('conversation started; Betty ready', true, $$('.bar .chip').map((c) => c.textContent).join(' | '))
    const box = await until('the message box', () => $<HTMLTextAreaElement>('.composer textarea'))
    fill(box, 'Create hello.py that prints "hello from Shannon", run it with python3, and tell me exactly what it printed.')
    await sleep(100)
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    await until('the turn to start', () => $('.msg-user'), 1)
    await check('request shown', !!$('.msg-user'))
    // An approval card may come (default mode); allow whatever is asked.
    const end = await until(
      'the turn to end',
      () => {
        const allow = byText('.tool .ask button', 'Allow')
        if (allow) allow.click()
        return $('.turn-end')
      },
      6,
    )
    const tools = $$('.card.tool')
    await check('turn ended', !!end, end.textContent ?? '')
    await check('tool cards rendered', tools.length > 0, tools.map((t) => t.querySelector('.name')?.textContent + ': ' + t.querySelector('.what')?.textContent).join(' ; ').slice(0, 300))
    const reply = $$('.msg-text').map((m) => m.textContent).join(' ')
    await check('reply mentions the output', /hello from shannon/i.test(reply), reply.slice(0, 200))
    await check('context gauge shows tokens', /\d/.test($('.gauge')?.textContent ?? ''), $('.gauge')?.textContent ?? '')

    // A swarm, through the Swarm screen, with the saved setup.
    byText('.side-item', 'Swarm')!.click()
    const start = await until('the swarm setup', () => byText('button', 'Start the swarm'))
    await sleep(2500) // the profile pickers load each computer's profiles
    const rows = $$('.setup tbody tr').length
    start.click()
    await until('agent cards', () => $$('.agent').length >= rows || null, 2)
    await until('every agent ready', () => ($$('.agent .dot.starting').length === 0 ? true : null), 3)
    await check('swarm started', $$('.agent').length === rows, $$('.agent').map((a) => `${a.querySelector('.nm')?.textContent}: ${a.querySelector('.chip')?.textContent}, ${a.querySelector('.ctxline')?.textContent}`).join(' ; '))
    const down = $$('.agent.down, .agent.error')
    await check('no agent down at start', down.length === 0, down.map((a) => a.querySelector('.detail')?.textContent).join(' ; '))
    fill($<HTMLTextAreaElement>('.board-compose textarea')!, o.swarmTask)
    await sleep(100)
    byText('.board-compose button', 'Send')!.click()
    const report = await until('the coordinator to report to you', () => $$('.bm').find((m) => /→ person/.test(m.querySelector('.who')?.textContent ?? '') && !m.classList.contains('system')), 15)
    await check('coordinator reported', !!report, report.querySelector('.text')?.textContent?.slice(0, 300))
    await check('board shows messages', $$('.bm').length >= 3, `${$$('.bm').length} messages`)
    await check('files listed', $$('.file').length > 0, $$('.file .fn').map((f) => f.textContent).join(', '))
    $('.agent')!.click()
    await until('the agent drawer', () => $('.drawer'))
    await sleep(500)
    await check('agent conversation opens from its card', $$('.drawer .card.tool, .drawer .msg-text').length > 0, `${$$('.drawer .card.tool').length} tool calls shown`)
    byText('.bar button', 'Stop the swarm')?.click()
    await sleep(3000)
  } catch (e) {
    failed++
    await say(`FAIL ${secs()} ${String(e)}`)
    // What was on the screen, to see why.
    const text = (sel: string) =>
      $$(sel)
        .map((x) => x.textContent?.trim())
        .filter(Boolean)
        .join(' | ')
        .slice(0, 400)
    await say(`screen: errors [${text('.err, .notice.error')}] sidebar [${text('.side-item')}] bar [${text('.bar .chip, .bar .title')}] headings [${text('.empty h2, .empty p')}] transcript items ${$$('.transcript > *').length}`)
  }
  await say(failed ? `SELFTEST FAILED (${failed})` : 'SELFTEST PASSED')
  await invoke('quit', { code: failed ? 1 : 0 })
}
