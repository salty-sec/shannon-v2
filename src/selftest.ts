// The app testing itself (SHANNON_SELFTEST=1): it clicks and types through its own screens as a person would, with
// real models, and reports each step on the back end's standard output, then quits. It checks the window itself, a whole
// conversation with its side panel, and a whole swarm. The parts called names, servers, voice, files, messages, recovery, away, tools, git, rewind, tasks and closing
// need no real model: tests/run.sh runs them with stand-ins.
import { invoke } from '@tauri-apps/api/core'
import { api, type VoiceConfig } from './api'
import { changeLook, settings } from './settings'
import { ui } from './ui'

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

const $ = <T extends Element = HTMLElement>(sel: string, within: ParentNode = document) => within.querySelector<T>(sel)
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
  /** The speech server for the voice part. */
  speech?: VoiceConfig
  /** The command that starts the model nobody has said how to start, for the recovery part. */
  late?: string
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
    // With stand-ins, whose names they know.
    if (o.speech && wants('servers')) await serversPart()
    if (o.speech && wants('names')) await namesPart()
    if (o.speech && wants('files')) await filesPart()
    if (o.speech && wants('voice')) await voicePart(o.speech)
    if (o.speech && wants('messages')) await messagesPart()
    if (o.late && wants('recovery')) await recoveryPart(o.late)
    if (o.late && wants('away')) await awayPart()
    if (o.late && wants('tools')) await toolsPart()
    if (o.late && wants('git')) await gitPart()
    if (o.late && wants('rewind')) await rewindPart()
    if (o.late && wants('tasks')) await tasksPart()
    // Last, because it leaves an agent at work for tests/run.sh to look at once Shannon is closed.
    if (o.late && wants('closing')) await closingPart()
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

  function key(k: string, more: KeyboardEventInit = {}) {
    ;(document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...more }))
  }
  /** Settings, at one of its sections. */
  async function openSection(name: string) {
    if (!$('.settings')) byText('.side-foot .side-item', 'Settings')!.click()
    ;(await until(`${name} in Settings`, () => byText('.settings nav button', name), 0.2)).click()
    await sleep(200)
  }
  function labelled(label: string) {
    return $<HTMLInputElement>(`[aria-label="${label}"]`)
  }
  function box() {
    return $<HTMLTextAreaElement>('.composer textarea')!
  }
  async function send(text: string) {
    fill(box(), text)
    await sleep(100)
    enter(box())
  }
  /** Start a stand-in from its card, unless it runs. */
  async function running(name: string) {
    byText('.side-item', 'Home')!.click()
    await until('the models', () => $$('.machine-model').length > 0, 0.5)
    if (labelled(`Start ${name}`)) labelled(`Start ${name}`)!.click()
    await until(`${name} to run`, () => labelled(`Stop ${name}`), 0.5)
  }

  /** The same screen in the dark and in the light. */
  async function both(name: string) {
    if (!o.pictures) return
    const theme = settings.get().look.theme
    for (const t of ['dark', 'light'] as const) {
      changeLook({ theme: t })
      await sleep(400)
      await picture(`${name}-${t}`)
    }
    changeLook({ theme })
    await sleep(200)
  }

  async function inFolder(folder: string) {
    await until('the models to be listed', () => $$('.pick').some((b) => b.title === 'The model'), 1)
    $$('.pick').find((b) => b.title.startsWith('The folder'))!.click()
    ;(await until('the folder menu', () => byText('.popup-menu button', 'Type a path'), 0.2)).click()
    const path = await until('the folder box', () => $<HTMLInputElement>('input.path'), 0.2)
    fill(path, folder)
    path.dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
  }

  /** Ask for something; what it returns waits for the end of it. */
  async function ask(text: string) {
    const turns = $$('.turn').length
    fill(await until('the message box', () => $<HTMLTextAreaElement>('.composer textarea'), 0.2), text)
    await sleep(100)
    enter($('.composer textarea')!)
    return () => until(`the end of "${text}"`, () => $$('.turn').length > turns, 1)
  }

  async function rewindPart() {
    const request = 'Print the answer as JSON when it is asked for with --json, and test it'
    const box = () => $<HTMLTextAreaElement>('.composer textarea')!
    await inFolder(`${o.folder}/converter`)
    await choose('What it may do without asking', 'Accept edits')
    if (!ui.panel.get()) ui.panel.set(true)
    ui.tab.set('changes')
    const first = await ask(request)
    ;(await until('the question about the commit', () => byText('.ask.in-tool .btn', 'Allow'), 0.5)).click()
    await first()
    // The owner writes in the README meanwhile (tests/run.sh).
    await until('the owner’s own line', () => /A line of my own/.test($('.panel')?.textContent ?? '') || (window.dispatchEvent(new Event('focus')), false), 0.3)
    await ask('Show four decimals').then((end) => end())

    // Closed, and opened again from the saved ones: Betty starts anew.
    byText('.side-item.two', request.slice(0, 20))!.querySelector<HTMLElement>('.icon-btn')!.click()
    ;(await until('the menu', () => byText('.popup-menu button', 'End conversation'), 0.2)).click()
    ;(await until('the saved conversation', () => $$('.side-list button.side-item.two').find((b) => b.textContent?.startsWith(request.slice(0, 20))), 0.5)).click()
    await until('what was said', () => $$('.said').length === 2, 0.3)
    $$('.said-row .icon-btn')[0].click()
    await until('what going back would do', () => $('.go-back .put-list'), 0.5)
    const lists = words('.go-back .put-list section').join(' ; ')
    await check('what commands changed would go back', /how it was\s?convert\.py/.test(lists) && /new\s?test_convert\.py/.test(lists), lists)
    await check('what the owner changed stays, and it says why', /Stays as it is\s?README\.md.*changed/.test(lists))
    await check('it says that the commit stays', /What git did stays/.test(words('.go-back .put-list p').join()))
    await both('before')
    byText('.go-back .btn', 'Go back')!.click()
    await until('to be back', () => /2 files put back, 1 left/.test($('.went-back')?.textContent ?? ''), 0.3)
    await check('the conversation is cut, and the request is in the message box', !$('.said') && box().value === request, box().value)
    await both('after')
    byText('.went-back .btn', 'Take it back')!.click()
    await until('all of it again', () => $$('.said').length === 2 && !$('.went-back'), 0.3)
    await until('the changes again', () => /convert\.py/.test(words('.changed').join()), 0.3)
    await check('taken back, everything is there again', box().value === '' && $$('.tool').length > 3)
    // Only the last one, then the first.
    for (const [i, left] of [[1, 1], [0, 0]]) {
      $$('.said-row .icon-btn')[i].click()
      ;(await until('the way back', () => { const b = byText('.go-back .btn', 'Go back') as HTMLButtonElement | undefined; return b && !b.disabled && b }, 0.5)).click()
      await until('to be back again', () => $$('.said').length === left && $('.went-back'), 0.3)
    }
    await check('one after the other works too', true, words('.went-back').join(' ; '))
  }

  async function gitPart() {
    const repo = `${o.folder}/converter`
    const chip = () => $('.branch')?.textContent?.trim() ?? ''
    const act = (name: string) => byText('.repo-act .btn', name) as HTMLButtonElement | undefined
    const allow = async (what: string) => (await until(`the question about ${what}`, () => byText('.ask.in-tool .btn', 'Allow'), 0.5)).click()

    // A conversation in a worktree of its own.
    await inFolder(repo)
    const pick = await until('the branch', () => $$('.pick').find((b) => b.title === 'Where its changes go'), 0.3)
    await check('the folder’s branch is shown', pick.textContent?.trim() === 'main', pick.textContent ?? '')
    await choose('What it may do without asking', 'Accept edits')
    const request = 'Print the answer as JSON when it is asked for with --json, and test it'
    fill($<HTMLTextAreaElement>('.composer textarea')!, request)
    pick.click()
    await until('the choice', () => byText('.popup-menu button', 'Its own worktree'), 0.2)
    await picture('where')
    byText('.popup-menu button', 'Its own worktree')!.click()
    await sleep(200)
    if (!ui.panel.get()) ui.panel.set(true)
    ui.tab.set('changes')
    await ask(request).then((end) => end())
    await until('its worktree in the header', () => /^print-answer-as-json-/.test(chip()), 0.3)
    await until('its work', () => $$('.commits li').length === 1 && $$('.changed').length === 3 && $('.diff .add'), 0.3)
    await check('it commits in its worktree without asking', !$('.ask.in-tool'), words('.commits li').join())
    await check('the Changes tab has what commands changed too', /convert\.py/.test(words('.changed').join()) && /README\.md/.test(words('.changed').join()), words('.changed > button').join(' ; '))
    await check('the folder itself is as it was', (await api.repoState('', repo)).state?.files.length === 0)
    await both('worktree')

    // Meanwhile, in the folder itself.
    byText('.side-item', 'Home')!.click()
    await choose('Where its changes go', 'main')
    await ask('Show four decimals').then((end) => end())
    await until('the change in the folder', () => chip() === 'main1' && act('Commit') && !act('Commit')!.disabled, 0.3)
    await both('folder')
    act('Commit')!.click()
    await until('the commit', () => /Nothing to commit/.test($('.panel')?.textContent ?? ''), 0.3)
    await check('it is committed', (await api.repoState('', repo)).state?.uncommitted === 0)

    // Both changed the same line.
    byText('.side-item.two', request.slice(0, 20))!.click()
    ;(await until('the way to bring it in', () => act('Bring into main'), 0.3)).click()
    await until('the conflict', () => $('.repo-stuck .btn'), 0.4)
    await check('a conflict is said, and the folder is left alone', /convert\.py/.test($('.repo-stuck')!.textContent!) && (await api.repoState('', repo)).state?.uncommitted === 0, words('.repo-stuck').join())
    await both('conflict')
    $('.repo-stuck .btn')!.click()
    // A merge isn't only saving, so it asks, even here.
    await allow('the merge')
    await until('it to be settled', () => /Both are in/.test(words('.md').join()), 1)
    await until('its commits', () => $$('.commits li').length > 1, 0.4)
    ;(await until('the way to bring it in', () => act('Bring into main') && !act('Bring into main')!.disabled && act('Bring into main'), 0.3)).click()
    await until('it to be in', () => /Nothing changed yet/.test($('.panel')?.textContent ?? ''), 0.4)
    await check('the work is in the folder', /The work is in main now/.test(words('.toast').join()), words('.toast').join())

    // Done with it.
    $('.repo-act .icon-btn')!.click()
    ;(await until('the menu', () => byText('.popup-menu button', 'Delete the worktree'), 0.2)).click()
    await until('the question', () => $('.modal'), 0.2)
    await picture('delete')
    byText('.modal .btn', 'Delete it')!.click()
    await until('it to be gone', () => /The worktree is gone/.test(words('.toast').join()) && $('.home-in'), 0.4)
    // It is among the saved ones, with its mark, and opens.
    const row = await until('the saved conversation', () => $$('.side-list button.side-item.two').find((b) => b.textContent?.startsWith(request.slice(0, 20))), 0.5)
    await check('the saved one is marked as having had a worktree', !!row.querySelector('.in-worktree'))
    row.click()
    await until('what was said', () => $$('.said').length > 1, 0.3)
    await check('it opens without its worktree', true, `${$$('.said').length} requests`)
  }

  async function toolsPart() {
    // Added on this computer, and taken out again.
    await openSection('Tools')
    await until('the registry', () => $$('.tool-entry').length === 2, 0.5)
    await check('the registry is listed', /Stand-in Lamp\s?stand-in on GitHub/.test(words('.tool-entry').join()), words('.tool-entry').join(' ; '))
    await picture('registry')
    byText('.tool-entry', 'Stand-in Bundle')!.click()
    await until('why it can’t be used', () => /can’t use this one/.test(words('.tool-care').join()), 0.1)
    await check('one that can’t be used says why, and can’t be added', !byText('.tool-page .btn', 'Add to'), words('.tool-care').join())
    byText('.tool-page .btn', 'Cancel')!.click()
    fill(await until('the search', () => labelled('Search the registry'), 0.1), 'lamp')
    await until('the lamp alone', () => $$('.tool-entry').length === 1 && !$('.tool-list.stale'), 0.3)
    await add()
    await check('it is added, tried, and says what it can do', /switch on Switch the lamp on/.test(words('.tool-tools').join()), words('.tool-page').join())
    await picture('added')
    byText('.tool-page .btn', 'Done')!.click()
    await until('it to be on the list', () => !$('.tool-page') && /lamp.*npx -y lamp-mcp@1\.2\.0 --colour warm/.test(words('.set-tool').join()), 0.2)
    await check('the list has it, without its key', !/sesame/.test(document.body.textContent ?? '') && /Added/.test(words('.tool-entry').join()), words('.set-tool').join())
    labelled('Use lamp')!.click()
    await until('it to be off', () => $('.set-tool.off'), 0.2)
    labelled('Remove lamp')!.click()
    ;(await until('the question', () => byText('.modal-actions .btn', 'Remove'), 0.2)).click()
    await until('it to be gone', () => !$('.set-tool'), 0.2)
    await check('it is switched off, then removed', true)

    // On another computer, over SSH, first with the wrong key.
    byText('.tools-list > .segmented button', 'There')!.click()
    await until('the registry, asked from there', () => $$('.tool-entry').length === 1 && !$('.tool-list.stale'), 0.4)
    await add('open says me')
    await check('one that doesn’t work says why', /the lamp stays dark/.test(words('.server-trouble').join()), words('.tool-page').join())
    await picture('wrong-key')
    byText('.tool-page .btn', 'Remove it')!.click()
    await until('the list', () => !$('.tool-page') && !$('.set-tool'), 0.4)
    await add()
    await check('it works on another computer', /New conversations on There have its 1 tool/.test(words('.tool-page').join()), words('.tool-page').join())

    async function add(password = 'open sesame') {
      byText('.tool-entry', 'Stand-in Lamp')!.click()
      const secret = await until('the form', () => labelled('LAMP_KEY'), 0.2)
      const button = byText('.tool-page .btn', 'Add to') as HTMLButtonElement
      if (!button.disabled || !/npx -y lamp-mcp@1\.2\.0/.test(words('.tool-care pre').join())) throw new Error('the form doesn’t wait for the key, or doesn’t show the command')
      fill(secret, password)
      fill(labelled('colour')!, 'warm')
      await sleep(100)
      if (password === 'open sesame' && n < 3) await picture('form')
      button.click()
      await until('it to be tried', () => $('.tool-tools') || $('.tool-page .server-trouble'), 0.5)
    }
  }

  async function serversPart() {
    byText('.side-item', 'Home')!.click()
    await until('the models', () => $$('.machine-model').length >= 3, 1)
    await check('each model can be started', !!labelled('Start Stand-in One') && !!labelled('Start Stand-in Two') && !!labelled('Start Broken'), words('.machine-model').join(' ; '))
    await choose('The model', 'Stand-in One')
    await check('home says the chosen model isn’t running', /Stand-in One isn’t running on Here/.test(words('.not-running').join()), words('.not-running').join())
    await picture('not-running')

    labelled('Start Stand-in One')!.click()
    await until('it to say it is starting', () => /Starting/.test(words('.server-job').join()), 0.1)
    await until('Stand-in One to run', () => labelled('Stop Stand-in One'), 0.5)
    await sleep(100)
    await check('it starts', !$('.not-running') && /Stand-in One.*running/.test(words('.machine-model').join(' ; ')), words('.toast').join())

    // A second one asks first.
    labelled('Start Stand-in Two')!.click()
    const ask = await until('the question', () => $('[role=alertdialog]'), 0.2)
    await check('a second model asks what to do with the first', /Stand-in One is running on Here/.test(ask.textContent ?? ''), words('.modal-actions .btn').join(' | '))
    await picture('second-model')
    byText('.modal-actions .btn', 'Stop Stand-in One first')!.click()
    await until('Stand-in Two to run', () => labelled('Stop Stand-in Two'), 0.6)
    await check('the first is stopped, then the second starts', !!labelled('Start Stand-in One'), words('.machine-model').join(' ; '))

    // One that fails says why.
    labelled('Start Broken')!.click()
    ;(await until('the question', () => byText('.modal-actions .btn', 'Run both'), 0.2)).click()
    const why = await until('the reason', () => $('.server-trouble pre'), 0.5)
    await check('a failed start says why', /^The model server couldn't be started[^]*out of memory/.test(why.textContent ?? ''), why.textContent?.slice(0, 300))
    await picture('failed-start')

    // Settings has the same buttons; a model in use asks before it's stopped.
    await choose('The model', 'Stand-in Two')
    await send('Who are you working with?')
    await until('the answer', () => $$('.turn').length > 0, 0.5)
    await openSection('Computers and models')
    ;(await until('Stop in Settings', () => $<HTMLElement>('.settings [aria-label="Stop Stand-in Two"]'), 0.4)).click()
    const inUse = await until('the question', () => $('[role=alertdialog]'), 0.2)
    await check('stopping a model in use asks first', /Who are you working with/.test(inUse.textContent ?? ''), inUse.textContent ?? '')
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await sleep(200)
    await check('Escape answers the question and leaves Settings open', !$('[role=alertdialog]') && !!$('.settings'))
    $<HTMLElement>('.settings [aria-label="Stop Stand-in Two"]')!.click()
    ;(await until('the question', () => byText('.modal-actions .btn', 'Stop Stand-in Two'), 0.2)).click()
    await until('it to stop', () => $('.settings [aria-label="Start Stand-in Two"]'), 0.5)
    await picture('settings-computers')
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await until('the conversation to say so', () => /Stand-in Two isn’t running/.test(words('.session .not-running').join()), 0.2)
    await check('the conversation says its model isn’t running, and can start it', !!$('.session .not-running [aria-label="Start Stand-in Two"]'))
    await picture('conversation-not-running')
  }

  // What the two parts about recovery read off the team's cards and the board.
  function card(name: string) {
    return $$('.agent-seat').find((a) => $('.agent-name b', a)?.textContent === name)!
  }
  function state(name: string) {
    return $('.state', card(name))?.textContent?.replace(/ ?\d+:\d+$/, '') ?? ''
  }
  function board() {
    return words('.bm').join(' ; ')
  }
  /** The button on an agent's card that says this. */
  function press(name: string, what: string) {
    return [...card(name).querySelectorAll<HTMLElement>('.agent-fix button')].find((b) => b.textContent === what)
  }
  /** Give the helper a piece of work, and see what comes on its card until it is done. */
  async function work(what: string, minutes = 1, meanwhile?: () => Promise<void>) {
    const before = $$('.board-task.done').length
    const seen = new Set<string>()
    await send(`for helper: ${what}`)
    const watch = setInterval(() => seen.add(`${state('helper')}: ${$('.agent-now .line', card('helper'))?.textContent}`), 100)
    try {
      await meanwhile?.()
      await until(`"${what}" to be done`, () => $$('.board-task.done').length > before, minutes)
    } finally {
      clearInterval(watch)
    }
    await until('everyone to be free', () => $$('.agent.working').length === 0, 0.5)
    return [...seen].join(' | ')
  }
  /** Messages from the board that went to the agents, not just to the person. */
  function told() {
    return $$('.bm.system:not(.note)').length
  }
  async function stopSwarm() {
    byText('.bar .btn', 'Stop the swarm')!.click()
    ;(await until('the question', () => $<HTMLElement>('.modal .btn.danger'), 0.2)).click()
    await until('the swarm to stop', () => $('.swarm-setup'), 0.5)
  }

  /** What an agent hears while it works, what becomes of a turn that doesn't end, and of tasks when its context is full. */
  async function messagesPart() {
    byText('.side-item', 'Swarm')!.click()
    fill(await until('the box for the task', () => $<HTMLTextAreaElement>('.swarm-setup textarea'), 0.5), 'Hello, team.')
    await sleep(500)
    enter($('.swarm-setup textarea')!)
    await until('the team to be free', () => $$('.agent').length === 2 && /I read/.test(board()) && state('lead') === 'free' && state('helper') === 'free', 1)
    const task = (what: string) => $$('.board-task').find((t) => t.textContent?.includes(what))?.textContent ?? ''
    /** The helper's conversation, as its panel shows it. */
    const talk = async (look: () => boolean) => {
      $$('.agent')[1].click()
      await until('its conversation', () => $('.agent-panel .transcript') && look(), 0.3)
      const seen = { requests: words('.agent-panel .said:not(.told)'), told: words('.agent-panel .told'), turns: words('.agent-panel .turn') }
      await picture('its-conversation')
      $<HTMLElement>('.agent-panel [aria-label=Close]')!.click()
      return seen
    }

    // It would go on for ever. A message stops it, and it is still the same turn.
    let waited = ''
    await work('keep at it until told', 0.5, async () => {
      await until('it to be at work', () => state('helper') === 'working' && /bash/.test(card('helper').textContent ?? ''), 0.3)
      await api.swarmPost('helper', 'Stop there and hand it over.')
      waited = (await until('the board to say it isn’t read yet', () => $('.bm .unread'), 0.1)).textContent ?? ''
      await sleep(2000)
      await picture('not-read-yet')
      await until('it to be read', () => !$('.bm .unread'), 0.2)
    })
    await check('the board says that a message waits, until it is read', waited === 'not read yet', waited)
    let seen = await talk(() => $$('.agent-panel .told').length === 1)
    await check('an agent at work hears a message between two steps, in the same turn', seen.requests.length === 1 && seen.turns.length === 1 && /Stop there and hand it over/.test(seen.told[0]) && /Handed over/.test(task('until told')), JSON.stringify(seen).slice(0, 300))

    // A turn that runs out of steps.
    await work('work without end', 1)
    await check('one that runs out of steps goes on by itself, is told to hand over, and the coordinator hears of it', /helper has worked for 100 steps without finishing/.test(board()) && /Handed over/.test(task('without end')), words('.bm.system').join(' | '))

    // A task it was given in an earlier turn, and then its context is full.
    await send('for helper: keep this for later')
    await until('it to leave that', () => /Later, then/.test(board()), 0.3)
    await until('everyone to be free', () => $$('.agent.working').length === 0, 0.5)
    await api.swarmPost('helper', 'Now fill up.')
    await until('the old task to be done', () => /still yours/.test(task('for later')), 0.6)
    await until('everyone to be free', () => $$('.agent.working').length === 0, 0.5)
    seen = await talk(() => $$('.agent-panel .told').length === 2)
    await check('after its context was summarised it is told again what it still has', /Your context was just summarised[^]*Task 3: keep this for later/.test(seen.told[1]), seen.told[1])
    await stopSwarm()
  }

  /** An agent in the middle of a long command: that is no standstill, and it ends when Shannon is closed. */
  async function closingPart() {
    byText('.side-item', 'Swarm')!.click()
    fill(await until('the box for the task', () => $<HTMLTextAreaElement>('.swarm-setup textarea'), 0.5), 'for helper: tick for two minutes')
    await sleep(500)
    enter($('.swarm-setup textarea')!)
    await until('its command to run', () => state('helper') === 'working' && /bash/.test($('.agent-now', card('helper'))?.textContent ?? ''), 1)
    // Longer than an agent may be quiet here, with the five seconds between two looks.
    await sleep(38_000)
    await check('a long command is no standstill', state('helper') === 'working' && !/stalled/.test(board()), `${state('helper')}; ${words('.bm.system').join(' | ')}`)
  }

  /** Open tasks: who takes them, what they wait for, what the person does with them, and what becomes of one nobody takes. */
  async function tasksPart() {
    byText('.side-item', 'Swarm')!.click()
    fill(await until('the box for the task', () => $<HTMLTextAreaElement>('.swarm-setup textarea'), 0.5), 'Hello, team.')
    await sleep(500)
    enter($('.swarm-setup textarea')!)
    const free = () => $$('.agent').length === 3 && ['lead', 'helper', 'other'].every((n) => state(n) === 'free')
    await until('the team to be free', () => free() && /I read/.test(board()), 1)
    const row = (title: string) => ($$('.board-task') as HTMLDetailsElement[]).find((t) => t.querySelector('summary')!.textContent?.startsWith(title))
    /** How it is going with a task, as the list says it: "other, in 0:02". */
    const line = (title: string) => (row(title)?.querySelector('summary')!.textContent ?? '').slice(title.length)
    const click = (title: string, what: string) => {
      row(title)!.open = true
      ;[...row(title)!.querySelectorAll<HTMLElement>('.task-do .btn')].find((b) => b.textContent === what)!.click()
    }

    await send('hand out: slow piece > helper; first piece > other; second piece; third piece in page.js; the rest after 1 2 3 4')
    await until('the last one to be on the list', () => line('the rest'), 0.5)
    const waits = line('the rest')
    await check('an open task says what it waits for', /^for whoever is free once #/.test(waits), waits)
    await until('the open ones to be done', () => /^other, in/.test(line('second piece')) && /^other, in/.test(line('third piece')), 0.3)
    await picture('quick-one-took-them')
    await check('a quick agent takes open tasks while a slow one is still at its first', /^helper for/.test(line('slow piece')), line('slow piece'))
    await until('all to be done', () => /^(helper|other), in/.test(line('the rest')), 0.5)
    await check('the coordinator hears who is free, and when that was all', /other is free now, and no open task can start/.test(board()) && /That was the last task on the list/.test(board()), words('.bm').slice(-4).join(' | '))
    await until('the team to be free', free, 0.5)

    // The person adds one.
    labelled('Add a task')!.click()
    fill(await until('the form', () => $<HTMLInputElement>('.task-new input'), 0.1), 'a poem')
    fill($<HTMLTextAreaElement>('.task-new textarea')!, 'Four lines.')
    await sleep(100)
    await picture('add-a-task')
    byText('.task-new .btn', 'Add')!.click()
    await until('it to be done', () => /^(helper|other), in/.test(line('a poem')), 0.5)
    await check('a task the person adds is taken, and they hear of it', !$('.task-new') && words('.bm.task').some((m) => /to You: Task 6 \(a poem\) is done/i.test(m)), words('.bm.task').slice(-3).join(' | '))
    await until('the team to be free', free, 0.5)

    // Taken away from the one who has it.
    await send('hand out: slow sums > helper')
    await until('it to be at work', () => /^helper for/.test(line('slow sums')) && /bash/.test(card('helper').textContent ?? ''), 0.3)
    await sleep(500)
    click('slow sums', 'Put back on the list')
    await until('the other to take it', () => /^other for/.test(line('slow sums')), 0.3)
    await until('it to be done', () => /^other, in/.test(line('slow sums')), 0.5)
    await check('a task put back on the list goes to somebody else, and who had it stops', /Stop working on it/.test(board()), words('.bm').slice(-3).join(' | '))
    await until('the team to be free', free, 0.5)

    // Nobody wants it.
    await send('hand out: leave this')
    await until('the coordinator to be told', () => /Nobody is at work, and these tasks aren/.test(board()), 0.8)
    await check('a task that nobody takes stays open', line('leave this') === 'for whoever is free', line('leave this'))
    await until('the team to be free', free, 0.5)
    click('leave this', 'Not needed')
    await until('it to be off the list', () => line('leave this') === 'not needed any more', 0.1)
    await picture('nobody-took-it')

    // The last piece waits for the others, and is the coordinator's own.
    await send('hand out: a page > helper; the whole > lead after 9')
    const both = /I read:[^]*Task 9 \(a page\) is done[^]*Task 10 \(the whole\), which is yours, can start now/
    await until('it to hear', () => $$('.bm.message').some((m) => /can start now/.test(m.textContent ?? '')), 0.5)
    await check('it hears in one go that a task is done and what can start now', $$('.bm.message').some((m) => both.test(m.textContent ?? '')), words('.bm.message').slice(-2).join(' | '))
    await until('the team to be free', free, 0.5)
    click('the whole', 'Not needed')
    await until('it to be off the list', () => line('the whole') === 'not needed any more', 0.1)
    await check('what isn’t needed doesn’t count', $('.tasks-pane header em')?.textContent === '8/8', $('.tasks-pane header em')?.textContent ?? '')

    // One says it is done before its file is there. Then somebody else gets it.
    const forgotten = 'what helper forgets'
    await send(`hand out: ${forgotten} > helper in late.js`)
    await until('the coordinator to hear of it', () => /That is done\.\s*\(posted for helper, which ended its turn without posting\)/.test(board()), 0.5)
    await check('a task isn’t done before its file is on the board, and one that says so all the same is reported', /^helper/.test(line(forgotten)) && !/, in/.test(line(forgotten)), line(forgotten))
    await until('the team to be free', free, 0.5)
    await send('pass 11 on to other')
    await until('it to be done', () => /^other, in/.test(line(forgotten)), 0.5)
    await check('the coordinator gives a task on the list to somebody else, and who had it stops', /Task 11 \(what helper forgets\) is other’s now\. Stop working on it/.test(board()), words('.bm').slice(-3).join(' | '))
    await picture('passed-on')
    await until('the team to be free', free, 0.5)
    await stopSwarm()
  }

  /** A swarm whose models are off, one that nobody has said how to start, one that crashes and one that hangs. */
  async function recoveryPart(command: string) {
    await running('Stand-in Two')
    byText('.side-item', 'Swarm')!.click()
    await until('how the models are', () => $$('.server-line').length === 3, 0.5)
    await check('the cards say which models will start, and which can’t', /^Will start ?Start now,Will start ?Start now,Off ?Set up$/.test(words('.server-line').join()), words('.server-line').join())
    await check('and what that means is said once', /starts Stand-in One and Stand-in Far with the team/.test(words('.notes').join()) && /late’s model is off, and Shannon doesn’t know how to start it/.test(words('.notes').join()), words('.notes li').join(' | '))
    await picture('team-models-off')
    fill($<HTMLTextAreaElement>('.swarm-setup textarea')!, 'for helper: write a haiku')
    await sleep(100)
    enter($('.swarm-setup textarea')!)
    const ask = await until('the question', () => $('[role=alertdialog]'), 0.2)
    await check('another model running there is asked about first', /Stand-in Two is running on Here, and Stand-in One starts there/.test(ask.textContent ?? ''), ask.textContent ?? '')
    await picture('make-room')
    byText('.modal-actions .btn', 'Cancel')!.click()
    await sleep(500)
    await check('without an answer nothing starts, and the task is kept', $<HTMLTextAreaElement>('.swarm-setup textarea')?.value === 'for helper: write a haiku')
    enter($('.swarm-setup textarea')!)
    ;(await until('the question', () => byText('.modal-actions .btn', 'Stop Stand-in Two first'), 0.2)).click()
    await until('the team', () => $$('.agent').length === 3, 0.5)
    await until('a model starting', () => /Starting the model|Starting its model/i.test(words('.agent-now').join()), 0.2)
    await picture('models-starting')
    await until('the first task to be done', () => $$('.board-task.done').length === 1, 1)
    await check('the team starts its models by itself', state('helper') !== 'starting' && state('lead') !== 'starting', words('.agent .state').join())

    // The one nobody has said how to start: say it from its card.
    await until('late to be in trouble', () => press('late', 'Set up starting'), 0.5)
    await picture('nobody-said-how')
    press('late', 'Set up starting')!.click()
    fill(await until('the form', () => $<HTMLTextAreaElement>('.server-setup textarea'), 0.2), command)
    await sleep(200)
    await picture('set-up')
    byText('.server-setup .btn', 'Save and start')!.click()
    await until('late to be free', () => state('late') === 'free', 0.5)
    await check('said once, the model starts and its agent joins', /late is here now, and ready for work/.test(board()), words('.bm.system').join(' | '))

    // Its model server crashes, halfway through a reply.
    const before = told()
    const seen = await work('crash once', 1)
    await check('a crash mends itself, and only the person hears of it', /coming back: Starting its model/.test(seen) && /helper’s model server stopped/.test(board()) && told() === before, seen)
    $$('.agent')[1].click()
    await until('its conversation', () => $('.agent-panel .transcript'), 0.2)
    await check('the piece from before the crash is gone from its conversation', !/Half a tho/.test($('.agent-panel .transcript')!.textContent ?? '') && /model server is ready/.test($('.agent-panel .transcript')!.textContent ?? ''), words('.agent-panel .notice').join(' | '))
    await picture('after-a-crash')
    $<HTMLElement>('.agent-panel [aria-label=Close]')!.click()

    // An answer breaks off with an error, and the server is well again right after.
    const quiet = told()
    const broke = await work('break off once', 1)
    await check('an agent whose answer broke off carries on by itself, and the team isn’t bothered', /coming back: Its answer broke off/i.test(broke) && told() === quiet && /Made it, after all/.test($('.tasks-pane')!.textContent ?? ''), broke)

    // It hangs: the turn is ended by hand, and begun again.
    let stalled = ''
    await work('hang once', 0.4, async () => {
      const go = await until('the way to get it going', () => press('helper', 'Get it going'), 0.9)
      stalled = state('helper')
      go.click()
    })
    await check('a stalled one gets going with a press', stalled === 'stalled' && /was stuck. Its turn is started again/.test(board()), `${stalled}; ${words('.bm.system').at(-1)}`)

    await stopSwarm()
    byText('.side-item', 'Home')!.click()
    await until('the models', () => labelled('Stop Stand-in One') && labelled('Stop Stand-in Far') && labelled('Stop Stand-in Late'), 0.5)
    await check('the models it started run on', true)
  }

  /** An agent, its computer and its model that go away, and come back. */
  async function awayPart() {
    byText('.side-item', 'Swarm')!.click()
    await until('how the models are', () => $$('.server-line').length === 3, 0.5)
    byText('.composer .btn', 'Start without')!.click()
    await until('the team to be free', () => $$('.agent').length === 3 && state('lead') === 'free' && state('helper') === 'free', 0.5)

    // Its Betty is killed.
    let seen = await work('lose Betty once', 1)
    await check('an agent whose Betty was killed carries on', /coming back: Its Betty/.test(seen) && /Made it, after all/.test($('.tasks-pane')!.textContent ?? ''), seen)

    // The team has just worked, so both computers are kept awake, until the person would rather not.
    await openSection('Computers and models')
    const kept = () => words('.settings .set-machine').filter((m) => m.includes('Kept awake')).length
    await until('both computers to be kept awake', () => kept() === 2, 0.3)
    await picture('kept-awake')
    const keep = () => labelled('Keep computers awake while agents work')!
    keep().click()
    await until('them to be let go', () => kept() === 0, 0.3)
    const off = keep().getAttribute('aria-checked') === 'false'
    keep().click()
    await until('the switch to be on again', () => keep().getAttribute('aria-checked') === 'true', 0.1)
    await check('computers are kept awake while the team works, unless that is turned off', off)
    await sleep(500)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await until('the board', () => !$('.settings') && $('.messages-pane textarea'), 0.2)

    // Its computer drops off the network, and comes back.
    seen = await work('unplug once', 1, async () => {
      await until('the computer to be missed', () => /can’t be reached/.test(card('helper').textContent ?? ''), 0.3)
      await picture('computer-gone')
    })
    await check('one whose computer was gone for a while rejoins', /coming back: Its computer can’t be reached/.test(seen), seen)

    // The same, and then it wants a password: only a press of the button asks for that.
    let before = told()
    seen = await work('lock once', 1, async () => {
      const sign = await until('the way to sign in', () => press('helper', 'Sign in'), 0.5)
      await picture('sign-in')
      await check('the coordinator is told not to wait, and what was left', told() === before + 1 && /computer can't be reached[^]*It had this task/.test(words('.bm.system').at(-1) ?? ''), words('.bm.system').at(-1))
      sign.click()
    })
    await check('the coordinator hears that it is back, with the task it still has', /helper is back, and remembers [^;]*It carries on with \d+ \(lock once\)/.test(board()), words('.bm.system').at(-1))

    // The way to send the person's phone a file is new with every connection, and works on this one too.
    seen = await work('send report.bin', 1)
    await check('after all that, it can still send a file to the phone', /Sent report\.bin \(300000 bytes\)/.test($('.tasks-pane')!.textContent ?? ''), seen)

    // A model that a person stopped isn't started behind their back, but is found when it runs again.
    byText('.side-item', 'Home')!.click()
    ;(await until('Stop', () => labelled('Stop Stand-in Far'), 0.5)).click()
    ;(await until('the question', () => byText('.modal-actions .btn', 'Stop Stand-in Far'), 0.2)).click()
    await until('it to stop', () => labelled('Start Stand-in Far'), 0.5)
    byText('.side-item', 'Swarm')!.click()
    await until('the board', () => $('.messages-pane textarea'), 0.5)
    before = $$('.board-task.done').length
    await send('for helper: write another haiku')
    await until('helper to be in trouble', () => press('helper', 'Try again'), 0.5)
    await check('a model the person stopped stays stopped', state('helper') === 'in trouble', card('helper').title || $('.agent-now', card('helper'))?.textContent || '')
    await picture('stopped-by-you')
    byText('.side-item', 'Home')!.click()
    ;(await until('Start', () => labelled('Start Stand-in Far'), 0.5)).click()
    await until('it to run', () => labelled('Stop Stand-in Far'), 0.5)
    byText('.side-item', 'Swarm')!.click()
    await until('the task to be done after all', () => $$('.board-task.done').length > before, 0.6)
    await check('started again from Home, its agent goes on by itself', true)

    await stopSwarm()
  }

  async function filesPart() {
    await running('Stand-in One')
    const heard: string[] = []
    addEventListener('message', (e) => heard.push(String(e.data)))
    byText('.side-item', 'Swarm')!.click()
    await until('the team', () => $$('.crew-card').length === 2, 0.5)
    const free = () => until('everyone to be free', () => $$('.agent.working, .agent.starting').length === 0, 0.5)
    const names = ['high/song.wav', 'high/pack.bin', 'high/index.html']
    fill($<HTMLTextAreaElement>('.swarm-setup textarea')!, `for helper: hand over ${names[0]}`)
    await sleep(100)
    enter($('.swarm-setup textarea')!)
    for (const [i, name] of names.entries()) {
      await until(`${name} on the board`, () => words('.board-file code').includes(name) && $$('.board-task.done').length === i + 1, 1)
      await free()
      if (names[i + 1]) await send(`for helper: hand over ${names[i + 1]}`)
    }
    const listed = words('.board-file').join(' ; ')
    await check('files are listed with their sizes', /44 KB/.test(listed) && /600 KB/.test(listed), listed)
    for (const name of names.slice(0, 2)) {
      await send(`fetch ${name}`)
      await sleep(1000)
      await free()
    }
    await picture('files')
    const open = async (name: string) => {
      $$('.board-file').find((f) => f.textContent?.includes(name))!.click()
      return until(`${name} in its window`, () => $(`.viewer[aria-label$="${name}"]`), 0.2)
    }
    const close = () => $<HTMLElement>('.viewer [aria-label=Close]')!.click()
    let box = await open('song.wav')
    const player = await until('the player', () => box.querySelector('iframe'), 0.2)
    await sleep(2000)
    await check('a sound opens in a player', player.src.endsWith('/high/song.wav?show') && !byText('.viewer .btn', 'Copy'), player.src.replace(/^.*\/(?=high)/, ''))
    await picture('sound')
    close()
    box = await open('pack.bin')
    await check('a file nothing shows says so and can be saved', /isn’t text/.test(box.textContent ?? '') && !!byText('.viewer .btn', 'Save…'), words('.viewer .none').join())
    await picture('not-text')
    close()
    await open('index.html')
    const said = await until('the page to play the sound beside it', () => heard.find((h) => h.startsWith('song:')), 0.3)
    await check('a page finds the sound beside it, and it can be played', said === 'song: 1', said)
    await picture('page-with-sound')
    close()
    byText('.bar .btn', 'Stop the swarm')!.click()
    ;(await until('the question', () => $<HTMLElement>('.modal .btn.danger'), 0.2)).click()
    await until('the swarm to stop', () => $('.swarm-setup'), 0.5)
  }

  async function namesPart() {
    await running('Stand-in One')
    await choose('The model', 'Stand-in One')
    await openSection('You and your voice')
    fill(labelled('Your name')!, 'Sam')
    await sleep(500)
    await picture('settings-you')
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await until('home to say hello', () => /make, Sam\?/.test(words('.hello h1').join()), 0.1)
    const turns = $$('.turn').length
    await send('Who are you working with?')
    const answer = await until('the answer', () => $$('.md').find((m, i) => i >= turns && /working with|told me/.test(m.textContent ?? '')), 0.5)
    await check('a conversation’s model is told the name', /working with Sam\./.test(answer.textContent ?? ''), answer.textContent ?? '')

    // The team: names with spaces, set where it's put together.
    byText('.side-item', 'Swarm')!.click()
    await until('the team', () => $$('.crew-card').length === 2, 0.5)
    const names = () => $$('.crew-name input') as HTMLInputElement[]
    fill(names()[1], 'sam')
    await until('the clash to be noticed', () => /what you’re called/.test(words('.problems').join()), 0.1)
    fill(names()[0], 'Ada')
    fill(names()[1], 'Big Red')
    await until('no problems', () => !$('.problems'), 0.5)
    await picture('team-names')
    fill($<HTMLTextAreaElement>('.swarm-setup textarea')!, 'for big red: write a haiku')
    await sleep(100)
    enter($('.swarm-setup textarea')!)
    await until('the task to be done', () => $$('.board-task.done').length === 1, 1)
    await check('cards and board use the names', words('.agent-name b').join() === 'Ada,Big Red' && /Ada to Big Red/.test(words('.bm').join(' ')), words('.bm-who, .bm.task').join(' ; '))
    await check('the board calls the person by name', /^Sam to Ada/.test(words('.bm-who').join(' ')), words('.bm-who')[0])
    const about = await until('word that it is done', () => words('.bm').find((b) => /^I read|to Sam/.test(b)), 0.5)
    await check('the coordinator writes to the person by name', /^Ada to Sam/.test(about), about.slice(0, 160))

    // Another name while it runs.
    await until('everyone to be free', () => $$('.agent.working').length === 0, 0.5)
    labelled('Rename Big Red')!.click()
    const field = await until('the name to be editable', () => $<HTMLInputElement>('.agent-panel .rename'), 0.2)
    fill(field, 'Ada')
    await sleep(50)
    enter(field)
    await until('the refusal', () => /Another agent is called Ada/.test(words('.toast').join()), 0.2)
    labelled('Rename Big Red')!.click()
    fill(await until('the name again', () => $<HTMLInputElement>('.agent-panel .rename'), 0.2), 'Clifford')
    await sleep(50)
    enter($('.agent-panel .rename')!)
    await until('the new name', () => words('.agent-name b').includes('Clifford'), 0.2)
    await check('a renamed agent’s old messages carry its new name', /Ada to Clifford/.test(words('.bm.task').join(' ')) && /Big Red is now called Clifford/.test(words('.bm.system').join(' ')), words('.bm.system').join(' ; '))
    $<HTMLElement>('.agent-panel [aria-label=Close]')!.click()
    const said = $$('.bm').length
    await send('What did you hear?')
    const heard = await until('what the coordinator was told', () => words('.bm').slice(said).find((b) => /I read:/.test(b)), 0.5)
    await check('the others are told of a new name with their next message', /\(Big Red is called Clifford from now on\.\)/.test(heard), heard.slice(0, 300))
    await check('messages reach a model with the person’s name', /From Sam, the person you work for:/.test(heard))
    await until('everyone to be free', () => $$('.agent.working').length === 0, 0.5)
    await send('for Clifford: write another')
    await until('the second task', () => $$('.board-task.done').length === 2, 0.5)
    await check('the team works under the new name', $$('.board-task').every((t) => /Clifford/.test(t.textContent ?? '')), words('.board-task').join(' ; '))
    await picture('swarm-names')
    byText('.bar .btn', 'Stop the swarm')!.click()
    ;(await until('the question', () => $<HTMLElement>('.modal .btn.danger'), 0.2)).click()
    await until('the swarm to stop', () => $('.swarm-setup'), 0.5)
  }

  async function voicePart(speech: VoiceConfig) {
    // Not set up: the microphone leads to where it is.
    byText('.side-item', 'Home')!.click()
    ;(await until('the microphone', () => $<HTMLElement>('.home .mic'), 0.2)).click()
    await until('its settings', () => labelled('Speech server’s address'), 0.2)
    fill(labelled('Speech server’s address')!, speech.url)
    fill(labelled('Command that starts it')!, speech.start)
    fill(labelled('Command that stops it')!, speech.stop)
    await sleep(500)
    byText('.try-voice .btn', 'Try it')!.click()
    await until('it to listen', () => $('.try-voice .voice.listening'), 0.2)
    await sleep(1500)
    byText('.try-voice .btn', 'Done')!.click()
    await until('the words', () => /seconds? of talking/.test(words('.try-voice').join()), 0.5)
    await check('Settings tries it, starting the speech server', true, words('.try-voice').join())
    await picture('settings-voice')
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await sleep(300)

    /** Talk into the message box that's on the screen, with words already in it. */
    const talk = async (where: string, seconds: number) => {
      fill(box(), 'before after')
      await sleep(100)
      box().focus()
      box().setSelectionRange(6, 6)
      key('m', { ctrlKey: true })
      await until(`${where} to listen`, () => $('.composer .voice.listening'), 0.2)
      await sleep(seconds * 1000)
      const loud = Math.max(...$$('.meter i').map((i) => Number(/scaleY\(([\d.]+)\)/.exec(i.style.transform)?.[1] ?? 0)))
      if (where === 'home') await picture('listening')
      key('m', { ctrlKey: true })
      const said = await until('the words', () => !$('.composer .voice') && /talking/.test(box().value) && box().value, 0.5)
      await check(`${where}: what was said goes in at the cursor`, /^before \d+ seconds? of talking after$/.test(said) && loud > 0.3, `${said} (loudest ${loud})`)
      fill(box(), '')
    }
    await talk('home', 2)

    // Escape forgets it, and nothing else.
    key('m', { ctrlKey: true })
    await until('it to listen', () => $('.composer .voice.listening'), 0.2)
    await sleep(500)
    key('Escape')
    await sleep(400)
    await check('Escape drops it', !$('.composer .voice') && box().value === '')

    await running('Stand-in One')
    await choose('The model', 'Stand-in One')
    await send('Who are you working with?')
    await until('the answer', () => $('.session .md'), 0.5)
    await talk('a conversation', 1.2)
    byText('.side-item', 'Swarm')!.click()
    await until('the team', () => $$('.crew-card').length === 2, 0.5)
    await talk('the swarm’s setup', 1.2)
    await until('no problems', () => !$('.problems'), 0.5)
    byText('.composer .btn', 'Start without')!.click()
    await until('the board', () => $('.messages-pane textarea'), 0.5)
    await talk('the swarm’s board', 1.2)
    await picture('swarm-voice')
  }
}
