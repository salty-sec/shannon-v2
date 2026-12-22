// The app testing itself (SHANNON_SELFTEST=1): it clicks and types through its own screens as a person would, with
// real models, and reports each step on the back end's standard output, then quits. It checks the window itself, a whole
// conversation with its side panel, and a whole swarm.
import { settings } from './settings'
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
const words = (sel: string) => $$(sel).map((e) => e.textContent?.replace(/\s+/g, ' ').trim()).filter(Boolean)
const enter = (el: Element) => el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))

/** Pick from one of the message box's menus, by the start of the choice's name. */
async function choose(title: string, name: string) {
  const button = await until(`the "${title}" menu`, () => $$('.pick').find((b) => b.title === title), 1)
  if (button.textContent?.trim().startsWith(name)) return
  button.click()
  const item = await until(`${name} in "${title}"`, () => byText('.popup-menu button', name), 0.5)
  item.click()
  await sleep(200)
}

/** Set a React-controlled field's value the way typing would. */
function fill(el: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement, value: string) {
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype
  Object.getOwnPropertyDescriptor(proto, 'value')!.set!.call(el, value)
  el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }))
}

export interface SelftestOptions {
  /** The model's name as the menu shows it. */
  model: string
  folder: string
  swarmTask: string
  /** Where to save pictures of each screen (none when left out). */
  pictures?: string
  /** Leave the app open at the end. */
  stay?: boolean
}

export async function selftest(o: SelftestOptions, parts: string) {
  const wants = (part: string) => parts === '1' || parts.split(',').includes(part)
  let failed = 0
  const check = async (name: string, ok: boolean, detail = '') => {
    if (!ok) failed++
    await say(`${ok ? 'PASS' : 'FAIL'} ${secs()} ${name}${detail ? `: ${detail}` : ''}`)
  }
  let n = 0
  const picture = async (name: string) => {
    if (!o.pictures) return
    await sleep(500)
    await invoke('picture', { path: `${o.pictures}/${parts === '1' ? '' : parts + '-'}${String(++n).padStart(2, '0')}-${name}.png` }).catch((e) => say(`info: no picture of ${name}: ${e}`))
  }
  try {
    if (wants('window')) await windowPart()
    if (wants('conversation')) await conversationPart()
    if (wants('history')) await historyPart()
    if (wants('swarm')) await swarmPart()
  } catch (e) {
    failed++
    await say(`FAIL ${secs()} ${String(e)}`)
    // What was on the screen, to see why.
    await say(`screen: toasts [${words('.toast').join(' | ')}] bar [${words('.bar').join(' | ')}] notices [${words('.notice.error, .problems').join(' | ')}] agents [${words('.agent').join(' | ').slice(0, 600)}] last [${words('.transcript > *, .bm').slice(-2).join(' | ').slice(0, 400)}]`)
    await picture('failed')
  }
  await say(failed ? `SELFTEST FAILED (${failed})` : 'SELFTEST PASSED')
  if (!o.stay) await invoke('quit', { code: failed ? 1 : 0 })

  async function windowPart() {
    // The window: its glass, its own title bar, round lights.
    const root = document.documentElement
    await check('web view: colour mixing, blur, iframes', CSS.supports('color', 'color-mix(in oklab, red 50%, blue)') && (CSS.supports('backdrop-filter', 'blur(4px)') || CSS.supports('-webkit-backdrop-filter', 'blur(4px)')) && typeof HTMLIFrameElement !== 'undefined')
    await say(`info: the desktop behind the window is ${root.dataset.behind}; glass ${root.dataset.glass}, window ${root.dataset.window}, ${innerWidth}x${innerHeight}`)
    const bar = $('.titlebar')!.getBoundingClientRect().height
    await check('title bar is slim', bar <= 44 && bar / innerHeight < 0.06, `${bar} of ${innerHeight} px`)
    const lights = $$('.lights i').map((i) => i.getBoundingClientRect())
    await check('lights are round', lights.every((r) => Math.abs(r.width - r.height) < 1), lights.map((r) => `${Math.round(r.width)}x${Math.round(r.height)}`).join(' '))
    await check('fonts load', (await document.fonts.load('14px "Inter Variable"')).length > 0 && (await document.fonts.load('14px "JetBrains Mono Variable"')).length > 0)
    await until('the computers to be looked at', () => $$('.machine').length > 0 && !$('.machine.checking'), 1)
    await check('computers and models listed', words('.machine-model').length > 0, words('.machine').join(' ; '))
    await picture('home')
    // Time for a picture of the window as the desktop shows it, from outside.
    if (o.pictures && document.hasFocus()) {
      $('.win-btn[aria-label=Maximize]')!.click()
      await sleep(1200)
      await check('maximized: square corners, blur kept', root.dataset.window === 'maximized' && root.dataset.behind === 'blurred', `${innerWidth}x${innerHeight}`)
      await say('info: in front, filling the screen')
      await sleep(2500)
      $('.win-btn[aria-label=Restore]')!.click()
      await sleep(800)
    }

    // Settings, and back.
    byText('.side-foot .side-item', 'Settings')!.click()
    await until('Settings', () => $('.settings'), 0.2)
    await picture('settings')
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await sleep(200)
    await check('Settings opens and closes', !$('.settings'))
    // Each kind of glass, chosen in Settings; then the one it was.
    const before = settings.get().look.glass
    for (const glass of ['clear', 'solid', before]) {
      byText('.side-foot .side-item', 'Settings')!.click()
      ;(await until(`the ${glass} glass in Settings`, () => $<HTMLElement>(`.glass-pick.${glass}`), 0.2)).click()
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
      await sleep(400)
      const ground = getComputedStyle(root).getPropertyValue('--ground').trim()
      await check(`glass changes to ${glass}`, root.dataset.glass === glass && settings.get().look.glass === glass, `ground ${ground}`)
      if (o.pictures && document.hasFocus()) {
        await say(`info: in front, glass ${glass}`)
        await sleep(1800)
      }
    }
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true }))
    await until('the command palette', () => $('.cmdk'), 0.2)
    await check('command palette lists commands', $$('.cmdk-item').length > 10, `${$$('.cmdk-item').length} of them`)
    await picture('commands')
    enter($('.cmdk-input input')!)
    await sleep(200)

  }

  async function conversationPart() {
    // A conversation, from the message box on Home.
    await until('the models to be listed', () => $$('.pick').some((b) => b.title === 'The model'), 1)
    $$('.pick').find((b) => b.title.startsWith('The folder'))!.click()
    await until('the folder menu', () => byText('.popup-menu button', 'Type a path'), 0.2).then((b) => b.click())
    const path = await until('the folder box', () => $<HTMLInputElement>('input.path'), 0.2)
    // A folder of its own each time, so files from an earlier run don't change what the model does.
    fill(path, `${o.folder}/${Date.now().toString(36)}`)
    path.dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
    await sleep(200)
    await choose('The model', o.model)
    fill(await until('the message box', () => $<HTMLTextAreaElement>('.composer textarea'), 0.2), 'Keep a task list. 1) Write page.html, a small page with a heading that says "hello from Shannon" on a coloured background. 2) Write count.py, which prints how many characters page.html has. 3) Run count.py. Then tell me the number.')
    await sleep(100)
    enter($('.composer textarea')!)
    // The folder is new, so Shannon asks before making it.
    ;(await until('the question about the folder', () => byText('.modal .btn', 'Make it'), 0.5)).click()
    await until('the turn to start', () => $('.said:not(.next)'), 2)
    await check('a conversation starts from Home', true, words('.bar h2').join())
    // Default mode asks before changes: allow whatever comes.
    let asked = 0
    let shot = false
    const end = await until('the turn to end', () => {
      const allow = byText('.ask.in-tool .btn', 'Allow')
      if (allow) {
        if (!shot) (shot = true), void picture('approval')
        asked++
        setTimeout(() => allow.click(), 900)
      }
      return $('.turn')
    }, 10)
    await check('turn ended', !!end, end.textContent ?? '')
    await check('approvals asked for and given', asked > 0, String(asked))
    await check('tool steps shown', $$('.tool').length > 1, words('.tool-head').join(' ; ').slice(0, 400))
    await check('context shown in the header', /\d.*\//.test($('.context-pill')?.textContent ?? ''), $('.context-pill')?.textContent ?? '')
    const tab = async (name: string) => {
      byText('.panel [role=tab]', name)!.click()
      await sleep(700)
    }
    if (!$('.panel')) $$('.icon-btn').find((b) => b.title.includes('side panel'))!.click()
    await sleep(300)
    await tab('Tasks')
    await check('its task list shows in the panel', $$('.panel .tasks li').length > 1, words('.panel .tasks li').join(' ; '))
    await picture('tasks')
    await tab('Context')
    await check('what fills the context', $$('.share-list > div').length > 3, words('.share-list > div').join(' ; '))
    await picture('context')
    await tab('Changes')
    await check('changed files', $$('.changed').length > 1, words('.changed > button').join(' ; '))
    await tab('Preview')
    await sleep(1500)
    const frame = $<HTMLIFrameElement>('.stage iframe')
    const got = frame ? await fetch(frame.src).then((r) => r.status, () => 'not reachable from here') : 'no frame'
    await check('preview shows the page', !!frame, `${frame?.src.replace(/\/[0-9a-f]{16,}\//, '/…/')} (${got})`)
    await picture('preview')
  }

  async function historyPart() {
    // The newest conversation on this computer, opened from the sidebar, read, and carried on.
    byText('.side-item', 'Home')!.click()
    await until('Home', () => $('.home-in') && !$('.said'), 0.2)
    const row = await until('the saved conversations', () => $$('.side-list button.side-item.two').find((b) => /^Keep a task list/.test(b.textContent ?? '')), 1)
    row.click()
    await until('the saved conversation', () => $$('.said').length > 0 && $$('.tool').length > 1, 0.5)
    await check('a saved conversation opens', true, `${$$('.said').length} request, ${$$('.tool').length} steps, ${words('.context-pill').join('')}`)
    const turns = $$('.turn').length
    fill($<HTMLTextAreaElement>('.composer textarea')!, 'Without using any tools: which two files did you write? One short sentence.')
    await sleep(100)
    enter($('.composer textarea')!)
    await until('the answer', () => $$('.turn').length > turns, 3)
    await sleep(300)
    const answer = $$('.md').pop()?.textContent ?? ''
    await check('it carries on where it left off', /page\.html/.test(answer) && /count\.py/.test(answer), answer.slice(0, 200))
    await picture('carried-on')
  }

  async function swarmPart() {
    // A swarm, with the saved team.
    await until('the sidebar', () => byText('.side-item', 'Swarm'), 1)
    byText('.side-item', 'Swarm')!.click()
    await until('the team', () => $$('.crew-card').length > 1, 0.5)
    await until("the team's models", () => $$('.crew-card .pick.empty').length === 0, 1)
    await sleep(500)
    await check('no problems with the team', !$('.problems'), words('.problems li').join(' '))
    await picture('team')
    const team = $$('.crew-card').length
    fill($<HTMLTextAreaElement>('.swarm-setup textarea')!, o.swarmTask)
    await sleep(100)
    enter($('.swarm-setup textarea')!)
    await until('agent cards', () => $$('.agent').length >= team, 2)
    await until('every agent ready', () => $$('.agent.starting').length === 0, 3)
    await check('swarm started', $$('.agent.down, .agent.error').length === 0, words('.agent').join(' ; ').slice(0, 500))
    await until('a shared task', () => $$('.board-task').length > 0, 10)
    await sleep(4000)
    await picture('swarm-tasks')
    $$('.agent')[1].click()
    await until("the agent's panel", () => $('.agent-panel .tool, .agent-panel .md, .agent-panel .think'), 5)
    await check("an agent's own conversation opens from its card", true, words('.agent-panel .agent-name').join())
    await picture('swarm-agent')
    $<HTMLElement>('.agent-panel [aria-label=Close]')!.click()
    // The coordinator may write to the person along the way: its report is what comes once every task is done.
    const toYou = () => $$('.bm.message').filter((m) => /to You/.test(m.querySelector('.bm-who')?.textContent ?? ''))
    await until('every task to be done', () => $$('.board-task').length > 0 && $$('.board-task:not(.done)').length === 0, 25)
    await until('the coordinator to finish', () => $$('.agent.working').length === 0 && toYou().length > 0, 10)
    const report = toYou().pop()!
    await check('coordinator reported', true, report.querySelector('.bm-text')?.textContent?.slice(0, 400))
    await check('tasks tracked', $$('.board-task.done').length > 0, words('.board-task summary').join(' ; '))
    await check('context shown for every agent', words('.agent .ring b').every((t) => /%/.test(t)), words('.agent .ring b').join(' '))
    await check('files listed', $$('.board-file').length > 0, words('.board-file code').join(', '))
    await picture('swarm-done')
    if (!o.stay) {
      byText('.bar .btn', 'Stop the swarm')!.click()
      ;(await until('the question', () => $<HTMLElement>('.modal .btn.danger'), 0.2)).click()
      await until('the swarm to stop', () => $('.swarm-setup'), 1)
      await check('swarm stopped', true)
    }
  }
}
