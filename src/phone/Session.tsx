// One conversation: what is said and done in it (shown by the desktop's own transcript), the model at work over the
// message box, the files it changed, and its details.
import { useLayoutEffect, useMemo, useRef, useState, type Dispatch, type ReactNode, type SetStateAction } from 'react'
import type { Summary } from '../api'
import { CompanionStage } from '../components/Crew'
import { Ring, percent } from '../components/Gauge'
import { IconApprove, IconChevron, IconDiff, IconFile, IconGauge } from '../components/icons'
import { ContextTab } from '../components/Panel'
import { TaskStrip } from '../components/Tasks'
import { Diff, Transcript, countLines, type Answers } from '../components/Transcript'
import { basename, plural, shortPath, titleOf } from '../format'
import { settings } from '../settings'
import { changedFiles, doing, needsYou, todosOf, type Conversation } from '../state'
import { Composer } from './Composer'
import { SaveButtons, type Saves } from './Files'
import { MODES, machine } from './Home'
import { home } from './link'
import { feel } from './look'
import { Bar, Choice, Clock, Options, go } from './parts'

type Send = (message: Record<string, unknown>) => Promise<boolean>

/** The box at the bottom that the conversation scrolls under; says how tall it is. */
export function Dock({ children, onTall }: { children: ReactNode; onTall: (px: number) => void }) {
  const box = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const b = box.current!
    const o = new ResizeObserver(() => onTall(b.offsetHeight))
    o.observe(b)
    return () => o.disconnect()
  }, [onTall])
  return (
    <div className="dock" ref={box}>
      {children}
    </div>
  )
}

/** The companion and what the model is doing, while it does it. */
export function Working({ c }: { c: Conversation }) {
  const { companion } = settings.use()
  if (!c.busy) return null
  const mood = needsYou(c) ? 'waiting' : 'busy'
  return (
    <div className={`status ${mood}`}>
      {companion !== 'none' && <CompanionStage who={companion} mood={mood} />}
      <span className="status-words">
        <span className={mood === 'busy' ? 'shimmer' : ''}>{doing(c)}</span> <Clock since={c.since} />
      </span>
    </div>
  )
}

export function Session({ s, c, known, send, offline }: { s?: Summary; c: Conversation | null; known: boolean; send: Send; offline: boolean }) {
  const files = useMemo(() => (c ? changedFiles(c.items, countLines) : []), [c?.items])
  const todos = useMemo(() => (c ? todosOf(c.items) : []), [c?.items])
  const [foot, setFoot] = useState(150)
  if (!s)
    return (
      <>
        <Bar title="Conversation" up />
        {known && <p className="none"><b>It’s gone</b>This conversation was ended.</p>}
      </>
    )
  const answers: Answers = {
    approve: (id, answer, reason) => (feel('done'), send({ type: 'approval', id, answer, ...(reason ? { reason } : {}) })),
    answer: (id, text) => (feel('done'), send({ type: 'answer', id, text })),
    plan: (id, answer, feedback) => (feel('done'), send({ type: 'plan', id, answer, ...(feedback ? { feedback } : {}) })),
  }
  const mode = c?.mode || s.mode
  return (
    <>
      <Bar title={s.topic ? titleOf(s.topic) : 'New conversation'} sub={`${s.title}${s.host ? ` on ${machine(s.host)}` : ''}`} up>
        <button className="context-pill" aria-label="Details" onClick={() => go(`/session/${s.id}/details`)}>
          <Ring used={s.context_used} max={s.context_max} size={22} width={3} /> {percent(s.context_used, s.context_max)}
        </button>
      </Bar>
      {c ? <Transcript c={c} answers={answers} foot={foot} empty={<div className="ready">{c.info ? 'Ready when you are.' : <><i className="spin" /> Starting {s.profile}…</>}</div>} /> : <div className="scroll-wrap" aria-busy="true" />}
      <Dock onTall={setFoot}>
        {c && <Working c={c} />}
        {todos.length > 0 && (c?.busy || todos.some((t) => t.status !== 'done')) && <TaskStrip todos={todos} />}
        {files.length > 0 && !c?.busy && (
          <button className="task-strip review" onClick={() => go(`/session/${s.id}/changes`)}>
            <IconDiff size={16} />
            <span className="grow">Review {plural(files.length, 'file')}</span>
            <Counts added={files.reduce((n, f) => n + f.added, 0)} removed={files.reduce((n, f) => n + f.removed, 0)} />
            <IconChevron size={14} />
          </button>
        )}
        <Composer placeholder={c?.busy ? 'Say something for when this turn ends' : 'What next?'} busy={c?.busy} disabled={offline || s.ended} onSend={(text) => send({ type: 'request', text })} onStop={() => send({ type: 'cancel' })}>
          <Choice icon={<IconApprove size={15} />} title="What it may do" value={mode} options={MODES} onChange={(m) => send({ type: 'command', text: `/mode ${m}` })} />
          {c?.info && c.info.efforts.length > 0 && <Effort c={c} send={send} />}
        </Composer>
      </Dock>
    </>
  )
}

const Effort = ({ c, send }: { c: Conversation; send: Send }) => (
  <Choice icon={<IconGauge size={15} />} title="How hard it thinks" value={c.effort || c.info!.efforts[0]} onChange={(e) => send({ type: 'command', text: `/effort ${e}` })} options={c.info!.efforts.map((e) => [e, `${e[0].toUpperCase()}${e.slice(1)} effort`])} />
)

const Counts = ({ added, removed }: { added: number; removed: number }) => (
  <span className="counts">
    <ins>+{added}</ins>
    {removed > 0 && <del>−{removed}</del>}
  </span>
)

export function Changes({ c, session, saves, setSaves }: { c: Conversation | null; session: string; saves: Saves; setSaves: Dispatch<SetStateAction<Saves>> }) {
  const files = useMemo(() => (c ? changedFiles(c.items, countLines) : []), [c?.items])
  const [shut, setShut] = useState<Set<string>>(new Set())
  const toggle = (p: string) => setShut((s) => new Set(s.has(p) ? [...s].filter((x) => x !== p) : [...s, p]))
  return (
    <>
      <Bar title="Changes" sub={c && plural(files.length, 'file')} up />
      <main className="page cards">
        {files.map((f, i) => (
          <section className="card file" key={f.path} style={{ '--i': i } as React.CSSProperties}>
            <button className={`file-head${shut.has(f.path) ? '' : ' open'}`} aria-expanded={!shut.has(f.path)} onClick={() => toggle(f.path)}>
              <span className="badge"><IconFile size={18} /></span>
              <span className="grow">
                <code>{basename(f.path)}</code>
                <small>{shortPath(f.path, c?.info?.cwd)}</small>
              </span>
              <Counts added={f.added} removed={f.removed} />
              <IconChevron size={14} className="chev" />
            </button>
            {!shut.has(f.path) && (
              <>
                {f.changes.map((k) => (
                  <Diff key={k.id} before={k.before} after={k.after} />
                ))}
                <div className="ask-row">
                  <SaveButtons id={`${session}:${f.path}`} name={basename(f.path)} saves={saves} setSaves={setSaves} get={async (save) => save((await home.fetch(session, f.path)).id)} />
                </div>
              </>
            )}
          </section>
        ))}
        {c && files.length === 0 && <p className="none"><b>No changes yet</b>Files it writes or edits show up here. Changes a command makes don’t.</p>}
      </main>
    </>
  )
}

export function Details({ s, c, send, end }: { s?: Summary; c: Conversation | null; send: Send; end: () => void }) {
  const [sure, setSure] = useState(false)
  if (!s) return <Bar title="Details" up />
  return (
    <>
      <Bar title="Details" sub={s.topic ? titleOf(s.topic) : s.title} up />
      <main className="page cards details">
        {c && <section className="card"><ContextTab c={c} max={s.context_max} live={!s.ended} onCommand={(text) => send({ type: 'command', text })} /></section>}
        <section className="card">
          <dl className="figures">
            <div><dt>Model</dt><dd>{s.model || s.profile}</dd></div>
            <div><dt>Computer</dt><dd>{machine(s.host)}</dd></div>
            <div><dt>Folder</dt><dd>{shortPath(s.cwd)}</dd></div>
            {c?.readTps && <div><dt>Reads</dt><dd>{Math.round(c.readTps).toLocaleString()} tok/s</dd></div>}
            {c?.writeTps && <div><dt>Writes</dt><dd>{Math.round(c.writeTps).toLocaleString()} tok/s</dd></div>}
          </dl>
        </section>
        <div className="label">What it may do</div>
        <section className="card flush"><Options value={c?.mode || s.mode} options={MODES} onPick={(m) => !s.ended && send({ type: 'command', text: `/mode ${m}` })} /></section>
        {sure ? (
          <section className="card ask">
            <div className="ask-text"><strong>End this conversation?</strong><span>Betty stops, and it leaves this list and your computer’s. It stays saved, and so do the files it made.</span></div>
            <div className="ask-row">
              <button className="btn danger" onClick={end}>End it</button>
              <button className="btn" onClick={() => setSure(false)}>Keep it</button>
            </div>
          </section>
        ) : (
          <button className="btn" onClick={() => setSure(true)}>End conversation</button>
        )}
      </main>
    </>
  )
}
