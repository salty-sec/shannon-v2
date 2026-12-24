// A swarm at work. Across the top, the team: who each one is, how full its context is, and what it's doing right now.
// Under them, the wire: a light runs along it from whoever sends a message to whoever gets it. Then the shared task
// list, the message board (which the person can join), and the files the agents hand each other. An agent's card opens
// its own conversation, tasks and context beside all that.
import { memo, useEffect, useMemo, useRef, useState } from 'react'
import { api, type Activity, type BoardAgent, type BoardFile, type BoardMessage, type BoardTask, type SwarmConfig } from '../api'
import { useFollow } from '../follow'
import { MEDIA, PREVIEWABLE, SOUND, ago, clock, fileSize, plural } from '../format'
import { highlight } from '../markdown'
import { useMachine } from '../machines'
import { setup } from '../servers'
import { settings } from '../settings'
import { doing, fresh, todosOf, type Conversation } from '../state'
import { faceOf, inOrder, nameable, naming, unwell, whoClass, type Naming, type SwarmView, unread } from '../team'
import { openGuide, say, saying, ui } from '../ui'
import { Composer } from './Composer'
import { Buddy } from './Crew'
import { Ring, ofMax, percent } from './Gauge'
import { IconChat, IconFile, IconList, IconPen, IconStop, IconX } from './icons'
import { Confirm, PickButton, PopupMenu } from './Menu'
import { ContextTab, Preview, Splitter } from './Panel'
import { Going, NotRunning } from './Servers'
import { SwarmSetup } from './SwarmSetup'
import { Mark, Progress, TaskList } from './Tasks'
import { Markdown, Transcript } from './Transcript'

export type { SwarmView } from '../team'

export const STATUS: Record<string, string> = { starting: 'starting', idle: 'free', working: 'working', recovering: 'coming back', stalled: 'stalled', down: 'down', error: 'in trouble', stopped: 'stopped' }

/** What the board says about an agent, as a sentence: "its model isn’t running" becomes "Its model isn’t running." */
const sentence = (s: string) => s && s[0].toUpperCase() + s.slice(1).replace(/[.…]?$/, (end) => end || '.')

const NO_BROWSER = 'Its Betty found no browser on that computer. Install Firefox or Chromium there, then start the swarm again.'

/** What the person can do for an agent that doesn't come back by itself. */
function AgentFix({ a }: { a: BoardAgent }) {
  const p = useMachine(a.host)?.profiles.find((x) => x.name === a.profile)
  const again = () => void saying(api.swarmRetry(a.name))
  if (!unwell(a)) return null
  return (
    <span className="agent-fix">
      {a.needs === 'setup' && <button className="btn small" title="Say how its model’s server is started" onClick={() => setup.set({ host: a.host, p: p ?? { name: a.profile, display: a.model }, then: again })}>Set up starting</button>}
      <button className="btn small" onClick={again} title={a.status === 'stalled' ? 'End the turn it’s stuck in, and have it carry on' : 'Start what isn’t running, and have it carry on'}>{a.needs === 'sign-in' ? 'Sign in' : a.status === 'stalled' ? 'Get it going' : 'Try again'}</button>
    </span>
  )
}

const AgentCard = memo(function AgentCard({ a, at, c, feed, task, selected, who, onOpen, onRename, onMenu }: { a: BoardAgent; at: number; c?: Conversation; feed: Activity[]; task?: BoardTask; selected: boolean; who: Naming; onOpen: () => void; onRename: () => void; onMenu: (x: number, y: number) => void }) {
  const [, tick] = useState(0)
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 5000)
    return () => clearInterval(t)
  }, [])
  const working = a.status === 'working'
  const last = [...feed].reverse().find((f) => f.what !== 'step')
  const coming = a.status === 'recovering' || a.status === 'starting'
  const now = unwell(a) || coming ? sentence(a.detail || 'starting its Betty') : a.question ? `Asks ${who(a.question.to)}: ${a.question.text}` : working ? (c?.busy ? doing(c) : a.detail || 'Working…') : task ? 'Waiting to hear from the others' : 'Free for the next task'
  return (
    <div className={`agent-seat who-${at % 6}`} onContextMenu={(e) => (e.preventDefault(), onMenu(e.clientX, e.clientY))}>
    <button className={`agent ${a.status}${selected ? ' selected' : ''}${a.question ? ' asks' : ''}`} onClick={onOpen} title={`Open ${a.called}'s own conversation, tasks and context`}>
      <span className="agent-top">
        <span className="face"><Buddy who={faceOf(at)} mood={a.question || a.status === 'stalled' || a.status === 'recovering' ? 'waiting' : working ? 'busy' : 'idle'} scale={2} /></span>
        <span className="agent-name"><b>{a.called}</b><small>{a.role === 'coordinator' ? 'coordinator, ' : ''}{a.machine || 'this computer'}</small></span>
        <span className={`state ${a.status}`}><i className={`dot ${a.status}`} />{STATUS[a.status] ?? a.status}{coming && a.since > 0 && <> <Going since={a.since * 1000} /></>}</span>
      </span>
      <span className="agent-mid">
        <Ring used={a.context_used} max={a.context_max} size={64} width={6}><b>{percent(a.context_used, a.context_max) || '–'}</b></Ring>
        <span className="agent-facts">
          <span className="model">{a.model}</span>
          <span>{ofMax(a.context_used, a.context_max)} context</span>
          {a.pages === false && <span className="lacks" title={NO_BROWSER}>can’t open web pages</span>}
          <span>{c?.readTps ? `${Math.round(c.readTps).toLocaleString()} read · ` : ''}{c?.writeTps ? `${Math.round(c.writeTps)} write tok/s` : a.last_heard ? `heard ${ago(a.last_heard * 1000)}` : ''}</span>
        </span>
      </span>
      <span className="agent-now">{task && !unwell(a) && !coming ? <span className="agent-task"><Mark status={task.status} /> <span>{task.title}</span></span> : null}<span className="line">{now}</span>{working && last && !a.question ? <span className="line faint">{last.what === 'reply' ? `“${last.text.replace(/\s+/g, ' ')}”` : last.text}</span> : null}</span>
    </button>
    <button className="icon-btn tiny agent-pen" title={`Give ${a.called} another name`} aria-label={`Rename ${a.called}`} onClick={onRename}><IconPen size={12} /></button>
    <AgentFix a={a} />
    </div>
  )
})

/** The wire under the cards: a light runs from whoever sent the newest message to whoever it's for. */
export function Wire({ names, messages }: { names: string[]; messages: BoardMessage[] }) {
  const seen = useRef(messages[messages.length - 1]?.id ?? 0)
  const [lights, setLights] = useState<{ key: string; from: number; to: number; who: string }[]>([])
  const place = (name: string) => (name === 'person' ? 0 : ((names.indexOf(name) + 0.5) / names.length) * 100)
  useEffect(() => {
    const come = messages.filter((m) => m.id > seen.current && m.from !== 'board').slice(-6)
    seen.current = Math.max(seen.current, messages[messages.length - 1]?.id ?? 0)
    if (!come.length) return
    const more = come.flatMap((m) =>
      (m.to === 'all' ? names.filter((n) => n !== m.from) : [m.to]).map((to) => ({ key: `${m.id}-${to}`, from: place(m.from), to: place(to), who: whoClass(names, m.from) })),
    )
    setLights((l) => [...l, ...more])
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [messages])
  return (
    <div className="wire" aria-hidden="true">
      <i className="tap you" style={{ left: 0 }} title="You" />
      {names.map((n, i) => <i key={n} className={`tap who-${i % 6}`} style={{ left: `${place(n)}%` }} />)}
      {lights.map((l) => (
        <i key={l.key} className={`light ${l.who}`} style={{ '--from': `${l.from}%`, '--to': `${l.to}%` } as React.CSSProperties} onAnimationEnd={() => setLights((all) => all.filter((x) => x.key !== l.key))} />
      ))}
    </div>
  )
}

export const Message = memo(function Message({ m, names, who, answer }: { m: BoardMessage; names: string[]; who: Naming; answer?: { options: string[]; onPick: (t: string) => void } }) {
  const [open, setOpen] = useState(false)
  // The board posts an agent's last words for it when it forgot to (src-tauri/src/swarm.rs).
  const text = m.text.replace(/\n*\(posted for [^\n]+, (?:which ended its turn without posting|whose answer was cut off)\)\s*$/, '')
  // What's said to the person is what they're waiting for: that is never cut short.
  const long = m.to !== 'person' && (text.length > 900 || text.split('\n').length > 16)
  const time = new Date(m.ts * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
  const waits = unread(m, names)
  const notRead = waits.length > 0 && <i className="unread" title="An agent at work reads what is new as soon as its current step is done.">{m.to === 'all' ? `not read yet by ${waits.map(who).join(', ')}` : 'not read yet'}</i>
  if (m.kind === 'system' || m.kind === 'note') return <div className={`bm system ${m.kind}`}><IconList size={12} /> <span>{m.text}</span><time>{time}</time></div>
  if (m.kind === 'task') {
    const [first, ...rest] = m.text.split('\n')
    return (
      <div className={`bm task ${whoClass(names, m.from)}`}>
        <Mark status="pending" /> <span><b>{who(m.from)}</b> to <b>{who(m.to)}</b>: {first}{rest.length > 0 && <details><summary>Details</summary><Markdown text={rest.join('\n').trim()} /></details>} {notRead}</span><time>{time}</time>
      </div>
    )
  }
  return (
    <div className={`bm ${m.kind} ${whoClass(names, m.from)}`}>
      <div className="bm-who"><b>{who(m.from)}</b> <span>to {who(m.to)}{m.kind === 'question' ? ', a question' : m.kind === 'answer' ? ', an answer' : text !== m.text ? ', as its turn ended' : ''}</span>{notRead}<time>{time}</time></div>
      <div className={`bm-text${long && !open ? ' cut' : ''}`}><Markdown text={text} /></div>
      {long && <button className="link" onClick={() => setOpen(!open)}>{open ? 'Show less' : 'Show all of it'}</button>}
      {answer && answer.options.length > 0 && <div className="ask-row">{answer.options.map((o) => <button key={o} className="btn" onClick={() => answer.onPick(o)}>{o}</button>)}</div>}
    </div>
  )
})

const COLUMNS: [string, BoardTask['status'][]][] = [['Under way', ['doing', 'blocked']], ['To do', ['todo']], ['Done', ['done']]]

export function Tasks({ tasks, names, who }: { tasks: BoardTask[]; names: string[]; who: Naming }) {
  // The clocks on what's under way.
  const [, tick] = useState(0)
  const going = tasks.some((t) => t.status === 'doing')
  useEffect(() => {
    if (!going) return
    const t = setInterval(() => tick((n) => n + 1), 1000)
    return () => clearInterval(t)
  }, [going])
  const done = tasks.filter((t) => t.status === 'done').length
  return (
    <section className="board-pane tasks-pane" aria-label="The team's tasks">
      <header><IconList size={14} /> <b>Tasks</b>{tasks.length > 0 && <><Progress done={done} all={tasks.length} /><em>{done}/{tasks.length}</em></>}</header>
      <div className="pane-scroll">
        {!tasks.length && <p className="none"><b>No tasks yet</b>When the coordinator splits up the work, each piece shows here with who has it.</p>}
        {COLUMNS.map(([name, kinds]) => {
          const list = tasks.filter((t) => kinds.includes(t.status)).sort((a, b) => (name === 'Done' ? b.updated - a.updated : a.id - b.id))
          return list.length > 0 && (
            <div key={name}>
              <div className="label">{name}</div>
              {list.map((t) => (
                <details key={t.id} className={`board-task ${t.status} ${whoClass(names, t.owner)}`}>
                  <summary><Mark status={t.status} /> <span>{t.title}<small><b>{who(t.owner)}</b>{t.status === 'doing' ? ` for ${clock(Date.now() - t.updated * 1000)}` : t.status === 'blocked' ? ', blocked' : t.status === 'done' ? `, in ${clock((t.updated - t.ts) * 1000)}` : ', waiting'}</small></span></summary>
                  <div className="task-more">
                    {t.note && <p><b>{t.status === 'blocked' ? 'What’s in the way: ' : 'Its note: '}</b>{t.note}</p>}
                    {t.detail && <Markdown text={t.detail} />}
                    <small>#{t.id}, given by {who(t.by)} {ago(t.ts * 1000)}</small>
                  </div>
                </details>
              ))}
            </div>
          )
        })}
      </div>
    </section>
  )
}

/** The most of a file's text that is shown (FILE_SHOWN in hub.rs). */
const SHOWN = 1_000_000

function FileViewer({ file, onClose }: { file: BoardFile; onClose: () => void }) {
  const { name, ts } = file
  const media = !file.text && MEDIA.test(name)
  const page = PREVIEWABLE.test(name) && !media
  const [text, setText] = useState<string | null>(null)
  const [base, setBase] = useState('')
  const [view, setView] = useState<'page' | 'text'>(page ? 'page' : 'text')
  const framed = media || (page && (view === 'page' || !file.text))
  useEffect(() => {
    if (file.text) api.swarmFile(name).then(setText, (e) => setText(String(e)))
    if (page || media) void saying(api.previewAddress('board').then(setBase))
  }, [name, ts, file.text, page, media])
  useEffect(() => {
    const keys = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [onClose])
  const save = () => void saying(api.swarmFileSave(name).then((to) => { if (to) say(`Saved as ${to}`, 'good') }))
  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className={`modal viewer${!media ? '' : SOUND.test(name) ? ' media sound' : ' media'}`} role="dialog" aria-modal="true" aria-label={name}>
        <header>
          <code>{name}</code> <small>{fileSize(file.size)}</small>
          {page && file.text && <div className="segmented">{(['page', 'text'] as const).map((v) => <button key={v} aria-checked={view === v} role="radio" onClick={() => setView(v)}>{v === 'page' ? 'Page' : 'Source'}</button>)}</div>}
          <span className="grow" />
          {file.text && file.size <= SHOWN && <button className="btn" onClick={() => void navigator.clipboard.writeText(text ?? '')}>Copy</button>}
          <button className="btn" onClick={save}>Save…</button>
          <button className="icon-btn" aria-label="Close" onClick={onClose}><IconX size={14} /></button>
        </header>
        {framed ? base && <iframe key={ts} src={base + name.split('/').map(encodeURIComponent).join('/') + (media ? '?show' : '')} title={name} sandbox="allow-scripts allow-same-origin allow-forms allow-modals allow-pointer-lock" />
          : file.text ? <pre className="out tall" dangerouslySetInnerHTML={{ __html: highlight(text ?? 'Loading…', name) + (file.size > SHOWN ? '\n\n… The rest isn’t shown here. Save the file to read it whole.' : '') }} />
            : <p className="none"><b>This file isn’t text</b>Save it to open it with another program. The agents can hand it to each other as it is.</p>}
      </div>
    </div>
  )
}

/** An agent's name, with a pencil to change it. Its friends hear of the new one, and still answer to the old. */
function AgentName({ a, editing, onEdit }: { a: BoardAgent; editing: boolean; onEdit: (on: boolean) => void }) {
  const [text, setText] = useState(a.called)
  const box = useRef<HTMLInputElement>(null)
  useEffect(() => {
    if (!editing) return
    setText(a.called)
    box.current?.focus()
    requestAnimationFrame(() => box.current?.select())
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editing])
  if (!editing) return <b>{a.called} <button className="icon-btn tiny" title="Give it another name" aria-label={`Rename ${a.called}`} onClick={() => onEdit(true)}><IconPen size={12} /></button></b>
  const done = () => {
    onEdit(false)
    if (text.trim() && text.trim() !== a.called) void saying(api.swarmRename(a.name, text.trim()))
  }
  return (
    <input ref={box} className="rename" value={text} aria-label="Its name" spellCheck={false} onChange={(e) => setText(nameable(e.target.value))} onBlur={done}
      onKeyDown={(e) => {
        e.stopPropagation()
        if (e.key === 'Enter') done()
        if (e.key === 'Escape') onEdit(false)
      }} />
  )
}

/** One agent, looked at closely, in a panel beside the board. */
function AgentPanel({ a, at, c, tasks, naming, onNaming, onClose }: { a: BoardAgent; at: number; c: Conversation; tasks: BoardTask[]; naming: boolean; onNaming: (on: boolean) => void; onClose: () => void }) {
  const [tab, setTab] = useState<'talk' | 'tasks' | 'context' | 'preview'>('talk')
  const width = ui.panelWidth.use()
  const todos = useMemo(() => todosOf(c.items), [c.items])
  const mine = tasks.filter((t) => t.owner === a.name)
  return (
    <>
      <Splitter />
      <aside className={`panel pane agent-panel who-${at % 6}`} style={{ width }} aria-label={a.called}>
        <header className="agent-head">
          <span className="face"><Buddy who={faceOf(at)} mood={a.status === 'working' ? 'busy' : 'idle'} scale={2} /></span>
          <span className="agent-name"><AgentName a={a} editing={naming} onEdit={onNaming} /><small>{a.model}, {a.machine || 'this computer'}</small></span>
          {c.busy && <button className="icon-btn" aria-label="Stop its turn" title="Stop its turn" onClick={() => void saying(api.send(a.session, { type: 'cancel' }))}><IconStop size={14} /></button>}
          <button className="icon-btn" aria-label="Close" onClick={onClose}><IconX size={14} /></button>
        </header>
        <nav className="tabs" role="tablist">
          {([['talk', 'Conversation', ''], ['tasks', 'Tasks', mine.length ? `${mine.filter((t) => t.status === 'done').length}/${mine.length}` : ''], ['context', 'Context', percent(a.context_used, a.context_max)], ['preview', 'Preview', '']] as const).map(([id, name, n]) => (
            <button key={id} role="tab" aria-selected={tab === id} onClick={() => setTab(id)}><span>{name}</span>{n && <em>{n}</em>}</button>
          ))}
        </nav>
        {unwell(a) && (
          <div className="notice error in-panel">
            <p>{sentence(a.detail || `${a.called} is ${STATUS[a.status]}`)}</p>
            {a.why && a.why !== a.detail && <details open={a.why.length < 400}><summary>What it said</summary><pre>{a.why}</pre></details>}
            <div className="fix-row"><AgentFix a={a} /><button className="link" onClick={() => openGuide('swarm', 'When an agent goes down')}>What happens now</button></div>
          </div>
        )}
        {a.status === 'recovering' && <div className="notice in-panel coming"><i className="spin" /> {sentence(a.detail)} <Going since={a.since * 1000} /> <button className="link" onClick={() => openGuide('swarm', 'When an agent goes down')}>What happens now</button></div>}
        {(a.status === 'idle' || a.status === 'working') && <NotRunning host={a.host} profile={a.profile} />}
        {a.pages === false && <div className="notice in-panel"><p>{a.called} can’t open web pages, so it can’t check the ones it makes.</p><p className="fine">{NO_BROWSER} <button className="link" onClick={() => openGuide('swarm', 'Checking web pages')}>More about this</button></p></div>}
        {tab === 'talk' && <Transcript c={c} answers={{}} empty={<div className="ready">Nothing from {a.called} yet.</div>} />}
        {tab === 'tasks' && (
          <div className="tab">
            <section>
              <div className="label">From the team</div>
              {mine.length ? <ol className="tasks">{mine.map((t) => <li key={t.id} className={t.status}><Mark status={t.status} /> <span>{t.title}{t.note && <small>{t.note}</small>}</span></li>)}</ol> : <p className="none">Nobody has given {a.called} a task yet.</p>}
            </section>
            <section>
              <div className="label">Its own list</div>
              {todos.length ? <TaskList todos={todos} /> : <p className="none">It keeps one when its part has several steps.</p>}
            </section>
          </div>
        )}
        {tab === 'context' && <ContextTab c={c} max={a.context_max} live={false} />}
        {tab === 'preview' && <Preview session={a.session} live items={c.items} cwd={c.info?.cwd} />}
      </aside>
    </>
  )
}

export function Swarm({ view, convs, onStart, onStop }: { view: SwarmView; convs: Record<string, Conversation>; onStart: (c: SwarmConfig, task: string) => Promise<void>; onStop: () => void }) {
  const [open, setOpen] = useState<string | null>(null)
  const [file, setFile] = useState<string | null>(null)
  const [to, setTo] = useState('')
  const [stopping, setStopping] = useState(false)
  const [only, setOnly] = useState(false)
  /** The agent whose name is being changed, and the menu of the one that was right-clicked. */
  const [renaming, setRenaming] = useState<string | null>(null)
  const [menu, setMenu] = useState<{ x: number; y: number; name: string } | null>(null)
  const { look: { motion }, you } = settings.use()
  const { box, on } = useFollow()
  const agents = useMemo(() => inOrder(Object.values(view.agents)), [view.agents])
  const names = useMemo(() => agents.map((a) => a.name), [agents.map((a) => a.name).join('\n')]) // eslint-disable-line react-hooks/exhaustive-deps
  // Changes only when somebody's name does, so the messages aren't all drawn again with every step.
  const who = useMemo(() => naming(view.agents, you), [agents.map((a) => a.called).join('\n'), you]) // eslint-disable-line react-hooks/exhaustive-deps
  const tasks = useMemo(() => Object.values(view.tasks), [view.tasks])
  const files = useMemo(() => Object.values(view.files).sort((a, b) => b.ts - a.ts), [view.files])
  const messages = only ? view.messages.filter((m) => m.from === 'person' || m.to === 'person' || m.kind === 'question') : view.messages
  if (!view.running) return <SwarmSetup onStart={onStart} />
  const coordinator = agents.find((a) => a.role === 'coordinator')?.name ?? names[0] ?? ''
  const asks = agents.filter((a) => a.question?.to === 'person')
  // Whoever is waiting for the person's answer is who they're most likely writing to.
  const target = to || asks[0]?.name || coordinator
  const chosen = open ? view.agents[open] : undefined
  const began = view.messages[0]?.ts
  const trouble = agents.filter(unwell)
  const coming = agents.filter((a) => a.status === 'recovering')
  const rename = (name: string) => (setOpen(name), setRenaming(name))
  return (
    <>
      <main className="main pane swarm">
        <header className="bar">
          <h2>Swarm</h2>
          <span className="place">{plural(agents.length, 'agent')} · {plural(view.messages.length, 'message')}{began ? ` · started ${ago(began * 1000)}` : ''}</span>
          <span className="grow" />
          {trouble.length > 0 && <span className="alert">{trouble.map((a) => `${a.called} is ${STATUS[a.status]}`).join(', ')}. {trouble.some((a) => a.name === coordinator) ? 'The others wait for word from it.' : 'The team knows.'}</span>}
          {!trouble.length && coming.length > 0 && <span className="alert coming"><i className="spin" /> {coming.map((a) => a.called).join(' and ')} {coming.length > 1 ? 'are' : 'is'} coming back</span>}
          <button className="btn no" onClick={() => setStopping(true)}><IconStop size={12} /> Stop the swarm</button>
        </header>
        <div className="team" style={{ '--n': agents.length } as React.CSSProperties}>
          {agents.map((a, i) => (
            <AgentCard key={a.name} a={a} at={i} c={convs[a.session]} feed={view.activity[a.name] ?? []} task={tasks.find((t) => t.owner === a.name && t.status === 'doing')} selected={open === a.name} who={who}
              onOpen={() => (setRenaming(null), setOpen(open === a.name ? null : a.name))} onRename={() => rename(a.name)} onMenu={(x, y) => setMenu({ x, y, name: a.name })} />
          ))}
        </div>
        {motion && <Wire names={names} messages={view.messages} />}
        <div className="boards">
          <div className="boards-side">
            <Tasks tasks={tasks} names={names} who={who} />
            <section className="board-pane files-pane" aria-label="Files">
              <header><IconFile size={14} /> <b>Files</b>{files.length > 0 && <em>{files.length}</em>}</header>
              <div className="pane-scroll">
                {!files.length && <p className="none">Files the agents hand each other show here.</p>}
                {files.map((f) => (
                  <button key={f.name} className={`board-file ${whoClass(names, f.by)}`} onClick={() => setFile(f.name)}><code>{f.name}</code><small>{fileSize(f.size)} · <b>{who(f.by)}</b>, {ago(f.ts * 1000)}</small></button>
                ))}
              </div>
            </section>
          </div>
          <section className="board-pane messages-pane" aria-label="The message board">
            <header>
              <IconChat size={14} /> <b>Message board</b>
              <span className="grow" />
              <div className="segmented small" role="radiogroup" aria-label="Which messages">
                <button role="radio" aria-checked={!only} onClick={() => setOnly(false)}>All</button>
                <button role="radio" aria-checked={only} onClick={() => setOnly(true)}>With you</button>
              </div>
            </header>
            <div className="pane-scroll messages" ref={box} {...on}>
              {!messages.length && <p className="none"><b>{only ? 'Nothing to or from you yet' : 'Quiet so far'}</b>Give {coordinator ? who(coordinator) : 'the coordinator'} something to do below.</p>}
              {messages.map((m) => {
                const asker = m.kind === 'question' && m.to === 'person' ? asks.find((a) => a.name === m.from && m.id === [...view.messages].reverse().find((x) => x.kind === 'question' && x.from === a.name)?.id) : undefined
                return <Message key={m.id} m={m} names={names} who={who} answer={asker?.question ? { options: asker.question.options, onPick: (t) => void saying(api.swarmPost(asker.name, t)) } : undefined} />
              })}
            </div>
            <Composer placeholder={asks.some((a) => a.name === target) ? `Answer ${who(target)}` : `Write to ${who(target)}`} onSend={(text) => void saying(api.swarmPost(target, text))}
              tools={<PickButton title="Who it's for" value={target} onChange={setTo} options={[...agents.map((a) => [a.name, `To ${a.called}`, a.question?.to === 'person' ? 'waiting for your answer' : STATUS[a.status]] as [string, string, string]), ['all', 'To everyone', 'each agent gets it']]} />} />
          </section>
        </div>
      </main>
      {menu && view.agents[menu.name] && (
        <PopupMenu x={menu.x} y={menu.y} onClose={() => setMenu(null)}
          entries={[
            { label: 'Look at its conversation', onSelect: () => setOpen(menu.name) },
            { label: 'Rename…', hint: 'The others hear of it', onSelect: () => rename(menu.name) },
            { label: 'Write to it', onSelect: () => (setTo(menu.name), document.querySelector<HTMLTextAreaElement>('.messages-pane textarea')?.focus()) },
            'separator',
            { label: 'Bring it back', hint: 'Start what isn’t running, and have it carry on', disabled: !unwell(view.agents[menu.name]), onSelect: () => void saying(api.swarmRetry(menu.name)) },
            { label: 'Stop its turn', disabled: view.agents[menu.name].status !== 'working', onSelect: () => void saying(api.send(view.agents[menu.name].session, { type: 'cancel' })) },
          ]} />
      )}
      {chosen && <AgentPanel key={chosen.name} naming={renaming === chosen.name} onNaming={(on) => setRenaming(on ? chosen.name : null)} a={chosen} at={names.indexOf(chosen.name)} c={convs[chosen.session] ?? fresh()} tasks={tasks} onClose={() => setOpen(null)} />}
      {file && view.files[file] && <FileViewer key={file} file={view.files[file]} onClose={() => setFile(null)} />}
      {stopping && <Confirm title="Stop the swarm?" body={<p>Every agent stops where it is. The files they made stay in their folders, but the board, with its messages and tasks, is cleared.</p>} action="Stop the swarm" onCancel={() => setStopping(false)} onConfirm={() => (setStopping(false), setOpen(null), onStop())} />}
    </>
  )
}
