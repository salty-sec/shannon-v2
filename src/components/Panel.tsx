// The side panel beside a conversation: its tasks, what fills its context, the files it has changed, and a live preview
// of the page it's working on.
import { useEffect, useMemo, useRef, useState } from 'react'
import { api } from '../api'
import { PREVIEWABLE, basename, duration, kTokens, plural, shortPath } from '../format'
import { settings } from '../settings'
import { changedFiles, jobsOf, sharesOf, todosOf, type Conversation, type Item } from '../state'
import { say, saying, ui, type Tab } from '../ui'
import { Ring, percent } from './Gauge'
import { IconChevron, IconComputer, IconDiff, IconExternal, IconGauge, IconGlobe, IconList, IconPhone, IconRefresh, IconX, toolFace } from './icons'
import { Progress, TaskList } from './Tasks'
import { Diff, countLines } from './Transcript'

const TABS: [Tab, string, typeof IconList][] = [
  ['tasks', 'Tasks', IconList],
  ['context', 'Context', IconGauge],
  ['changes', 'Changes', IconDiff],
  ['preview', 'Preview', IconGlobe],
]

export function Panel({ session, live, c, max, onCommand }: { session: string; live: boolean; c: Conversation; max: number; onCommand: (text: string) => void }) {
  const tab = ui.tab.use()
  const width = ui.panelWidth.use()
  const files = useMemo(() => changedFiles(c.items, countLines), [c.items])
  const todos = useMemo(() => todosOf(c.items), [c.items])
  const badge: Partial<Record<Tab, string>> = { tasks: todos.length ? `${todos.filter((t) => t.status === 'done').length}/${todos.length}` : '', changes: files.length ? String(files.length) : '', context: percent(c.used, max) }
  return (
    <>
      <Splitter />
      <aside className="panel pane" style={{ width }} aria-label="Side panel">
        <nav className="tabs" role="tablist">
          {TABS.map(([id, name, Icon]) => (
            <button key={id} role="tab" aria-selected={tab === id} title={name} onClick={() => ui.tab.set(id)}><Icon size={14} /> <span>{name}</span>{badge[id] && <em>{badge[id]}</em>}</button>
          ))}
          <span className="grow" />
          <button className="icon-btn" aria-label="Hide the side panel" title="Hide the side panel (Ctrl+\)" onClick={() => ui.panel.set(false)}><IconX size={14} /></button>
        </nav>
        {tab === 'tasks' && <TasksTab c={c} todos={todos} />}
        {tab === 'context' && <ContextTab c={c} max={max} live={live} onCommand={onCommand} />}
        {tab === 'changes' && <ChangesTab files={files} cwd={c.info?.cwd} />}
        {tab === 'preview' && <Preview key={session} session={session} live={live} items={c.items} cwd={c.info?.cwd} />}
      </aside>
    </>
  )
}

export function Splitter() {
  return (
    <div className="splitter" role="separator" aria-orientation="vertical" title="Drag to resize"
      onDoubleClick={() => ui.panelWidth.set(400)}
      onPointerDown={(e) => {
        const el = e.currentTarget
        el.setPointerCapture(e.pointerId)
        document.body.classList.add('dragging')
        const from = e.clientX
        const width = ui.panelWidth.get()
        const move = (m: PointerEvent) => ui.panelWidth.set(Math.round(Math.max(300, Math.min(window.innerWidth * 0.62, width + from - m.clientX))))
        const up = () => {
          document.body.classList.remove('dragging')
          el.removeEventListener('pointermove', move)
          el.removeEventListener('pointerup', up)
        }
        el.addEventListener('pointermove', move)
        el.addEventListener('pointerup', up)
      }} />
  )
}

function TasksTab({ c, todos }: { c: Conversation; todos: ReturnType<typeof todosOf> }) {
  const jobs = useMemo(() => jobsOf(c.items), [c.items])
  const done = todos.filter((t) => t.status === 'done').length
  // What it did last, newest first.
  const steps = c.items.filter((it): it is Extract<Item, { kind: 'tool' }> => it.kind === 'tool' && it.name !== 'todo').slice(-14).reverse()
  return (
    <div className="tab">
      {todos.length > 0 ? (
        <section>
          <div className="big-line"><b>{done} of {todos.length} done</b><Progress done={done} all={todos.length} /></div>
          <TaskList todos={todos} />
        </section>
      ) : (
        <p className="none"><b>No task list yet</b>For work with several steps the model keeps a list, and it shows here as it goes.</p>
      )}
      {jobs.length > 0 && (
        <section>
          <div className="label">Running in the background</div>
          {jobs.map((j) => <div key={j.id} className="job"><i className={`dot ${j.running ? 'working' : ''}`} /><code>{j.command}</code><small>{j.running ? j.id : 'ended'}</small></div>)}
        </section>
      )}
      {steps.length > 0 && (
        <section>
          <div className="label">Latest steps</div>
          <ol className="trail">
            {steps.map((s) => {
              const { Icon, label } = toolFace(s.name)
              const a = s.args ?? {}
              return (
                <li key={s.id} className={s.status}>
                  {s.status === 'running' ? <i className="spin" /> : <Icon size={13} />}
                  <span>{label} <code>{shortPath(String(a.command ?? a.path ?? a.pattern ?? a.title ?? a.name ?? a.url ?? '').split('\n')[0], c.info?.cwd)}</code></span>
                  {s.ms != null && s.ms >= 1000 && <small>{duration(s.ms)}</small>}
                </li>
              )
            })}
          </ol>
        </section>
      )}
    </div>
  )
}

const SHARES: Record<string, [string, string]> = {
  opening: ['Opening prompt and tools', 'What the model reads before anything is said'],
  you: ['What you said', 'Your requests'],
  model: ['What the model wrote', 'Its replies and tool calls'],
  tools: ['What its tools returned', 'Files it read and command output; old output is trimmed first'],
}

export function ContextTab({ c, max, live, onCommand }: { c: Conversation; max: number; live: boolean; onCommand?: (text: string) => void }) {
  const shares = useMemo(() => sharesOf(c), [c])
  const calls = c.calls.slice(-40)
  const tallest = Math.max(1, ...calls.map((k) => k.read + k.wrote))
  const read = c.calls.reduce((n, k) => n + k.read, 0)
  const cached = c.calls.reduce((n, k) => n + k.cached, 0)
  const wrote = c.calls.reduce((n, k) => n + k.wrote, 0)
  const scale = max || c.used || 1
  if (!c.used && !c.calls.length) return <div className="tab"><p className="none"><b>Nothing read yet</b>How full the model’s context is, and what fills it, shows here once it has read something.</p></div>
  return (
    <div className="tab">
      <section className="ctx-top">
        <Ring used={c.used} max={max} size={92} width={8}><b>{percent(c.used, max) || kTokens(c.used)}</b></Ring>
        <div>
          <b className="ctx-n">{c.used.toLocaleString()}</b>
          <span>{max ? `of ${max.toLocaleString()} tokens` : 'tokens (the profile doesn’t say how many fit)'}</span>
          {onCommand && live && <button className="btn" disabled={c.busy || !c.items.length} title="Replace the conversation so far with a summary" onClick={() => onCommand('/compact')}>Compact now</button>}
        </div>
      </section>
      <section>
        <div className="label">What fills it, roughly</div>
        <div className="shares">{shares.map((s) => s.tokens > 0 && <i key={s.what} className={s.what} style={{ width: `${(s.tokens / scale) * 100}%` }} title={`${SHARES[s.what][0]}: about ${s.tokens.toLocaleString()} tokens`} />)}</div>
        <dl className="share-list">
          {shares.map((s) => (
            <div key={s.what} title={SHARES[s.what][1]}><dt><i className={s.what} />{SHARES[s.what][0]}</dt><dd>{kTokens(s.tokens)}</dd></div>
          ))}
          {max > 0 && <div><dt><i />Free</dt><dd>{kTokens(Math.max(0, max - c.used))}</dd></div>}
        </dl>
      </section>
      {calls.length > 0 && (
        <section>
          <div className="label row">Each model call <span className="keys"><i className="cached" />kept <i className="fresh" />read <i className="wrote" />written</span></div>
          <div className="calls">
            {calls.map((k, i) => (
              <div key={i} title={`Read ${k.read.toLocaleString()} (${k.cached.toLocaleString()} kept from before), wrote ${k.wrote.toLocaleString()}${k.seconds ? `, in ${duration(k.seconds * 1000)}` : ''}${k.readTps ? `\n${Math.round(k.readTps)} read and ${Math.round(k.writeTps ?? 0)} written a second` : ''}`}>
                <i className="wrote" style={{ height: `${(k.wrote / tallest) * 100}%` }} />
                <i className="fresh" style={{ height: `${(Math.max(0, k.read - k.cached) / tallest) * 100}%` }} />
                <i className="cached" style={{ height: `${(Math.min(k.read, k.cached) / tallest) * 100}%` }} />
              </div>
            ))}
          </div>
          <dl className="figures">
            <div><dt>Model calls</dt><dd>{c.calls.length}</dd></div>
            <div><dt>Written</dt><dd>{kTokens(wrote)}</dd></div>
            <div><dt>Kept from before</dt><dd>{read ? `${Math.round((cached / read) * 100)}%` : '–'}</dd></div>
          </dl>
        </section>
      )}
    </div>
  )
}

function ChangesTab({ files, cwd }: { files: ReturnType<typeof changedFiles>; cwd?: string }) {
  const [open, setOpen] = useState<string | null>(null)
  if (!files.length) return <div className="tab"><p className="none"><b>No files changed</b>Each file the model edits or writes shows here, with what changed in it.</p></div>
  const added = files.reduce((n, f) => n + f.added, 0)
  const removed = files.reduce((n, f) => n + f.removed, 0)
  const shown = open ?? files[0].path
  return (
    <div className="tab flush">
      <div className="big-line pad"><b>{plural(files.length, 'file')} changed</b><span className="counts"><ins>+{added}</ins><del>−{removed}</del></span></div>
      {files.map((f) => (
        <div key={f.path} className={`changed${shown === f.path ? ' open' : ''}`}>
          <button onClick={() => setOpen(shown === f.path ? '' : f.path)} aria-expanded={shown === f.path}>
            <IconChevron size={12} className="chev" /><code title={f.path}>{shortPath(f.path, cwd)}</code>
            <span className="counts"><ins>+{f.added}</ins>{f.removed > 0 && <del>−{f.removed}</del>}</span>
          </button>
          {shown === f.path && f.changes.map((ch) => <Diff key={ch.id} before={ch.before} after={ch.after} />)}
        </div>
      ))}
    </div>
  )
}

/** A page in a frame: from the session's own files, or a server on this computer. */
export function Preview({ session, live, items, cwd, file }: { session: string; live: boolean; items: Item[]; cwd?: string; file?: string }) {
  const { follow } = settings.use()
  const [base, setBase] = useState('')
  const [target, setTarget] = useState(file ?? '')
  const [typed, setTyped] = useState(file ?? '')
  const [version, setVersion] = useState(0)
  const [phone, setPhone] = useState(false)
  // The pages it has written or looked at, latest last, and how often each changed.
  const pages = useMemo(() => {
    const found: string[] = []
    for (const it of items) {
      if (it.kind !== 'tool' || it.status !== 'done') continue
      const p = it.args?.path ?? (it.name === 'look_at_page' ? (it.args?.page ?? it.args?.url ?? it.args?.target) : undefined)
      if (typeof p === 'string' && (PREVIEWABLE.test(p) && it.name !== 'read' || /^https?:\/\/(localhost|127\.)/.test(p))) found.push(shortPath(p, cwd))
    }
    return found
  }, [items, cwd])
  // Any file it changes may be one the page uses.
  const changes = useMemo(() => items.filter((it) => it.kind === 'tool' && it.status === 'done' && /^(edit|write)$/.test(it.name)).length, [items])
  const followed = useRef('')
  useEffect(() => {
    const latest = pages[pages.length - 1]
    if (!latest || (target && (!follow || latest === followed.current))) return
    followed.current = latest
    setTarget(latest)
    setTyped(latest)
  }, [pages, follow, target])
  useEffect(() => setVersion((v) => v + 1), [changes])
  useEffect(() => {
    if (live) api.previewAddress(session).then(setBase, (e) => say(String(e)))
  }, [session, live])
  const web = /^https?:\/\//.test(target)
  const url = !target ? '' : web ? target : base ? base + target.split('/').map(encodeURIComponent).join('/') : ''
  const go = (t: string) => {
    const s = t.trim()
    setTarget(/^(localhost|127\.0\.0\.1)(:|\/|$)/.test(s) ? `http://${s}` : shortPath(s, cwd))
    setVersion((v) => v + 1)
  }
  return (
    <div className="preview">
      <div className="preview-bar">
        <input className="input" value={typed} list="pages" placeholder="A page here, or localhost:3000" aria-label="Page" spellCheck={false} onChange={(e) => setTyped(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && go(typed)} />
        <datalist id="pages">{[...new Set(pages)].reverse().map((p) => <option key={p} value={p} />)}</datalist>
        <button className="icon-btn" title="Load it again" aria-label="Reload" disabled={!url} onClick={() => setVersion((v) => v + 1)}><IconRefresh size={14} /></button>
        <button className={`icon-btn${phone ? ' on' : ''}`} title={phone ? 'As wide as the panel' : 'As on a phone'} aria-label="Phone size" disabled={!url} onClick={() => setPhone(!phone)}>{phone ? <IconComputer size={14} /> : <IconPhone size={14} />}</button>
        <button className="icon-btn" title="Open in your browser" aria-label="Open in your browser" disabled={!url} onClick={() => void saying(api.openLink(url))}><IconExternal size={14} /></button>
      </div>
      {url ? (
        <div className={`stage${phone ? ' phone' : ''}`}><iframe key={version} src={url} title={basename(target)} sandbox="allow-scripts allow-same-origin allow-forms allow-modals allow-pointer-lock allow-popups" /></div>
      ) : (
        <p className="none"><b>Nothing to show yet</b>{live ? 'When the model writes a page or a picture, it opens here and reloads as it changes. You can also type an address.' : 'Send a message to carry this conversation on, and its pages open here again.'}</p>
      )}
    </div>
  )
}
