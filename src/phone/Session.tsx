// One conversation: talking with it, the files it changed, and its details (how full its context is, its model,
// what it may do).
import { useLayoutEffect, useMemo, useRef, useState, type Dispatch, type SetStateAction } from 'react'
import type { Summary } from '../api'
import type { Answers } from '../components/Transcript'
import { kTokens } from '../format'
import type { Conversation } from '../state'
import { changes } from './diff'
import { SaveButtons, type Saves } from './Files'
import { home } from './link'
import { Empty, Icon, Top, base, go, plural } from './parts'
import { MODES } from './Sessions'
import { Counts, Lines, Talk } from './Talk'

type Send = (message: Record<string, unknown>) => void

export function Composer({ placeholder, busy, disabled, onSend, onStop, children }: { placeholder: string; busy?: boolean; disabled?: boolean; onSend: (t: string) => void; onStop?: () => void; children?: React.ReactNode }) {
  const [text, setText] = useState('')
  const ref = useRef<HTMLTextAreaElement>(null)
  useLayoutEffect(() => {
    const t = ref.current!
    t.style.height = 'auto'
    t.style.height = Math.min(t.scrollHeight, 160) + 'px'
  }, [text])
  return (
    <div className="composer">
      <textarea ref={ref} rows={1} aria-label={placeholder} placeholder={placeholder} disabled={disabled} value={text} onChange={(e) => setText(e.target.value)} />
      <div className="under">
        <div className="chips">{children}</div>
        {busy && onStop && !text.trim() ? (
          <button className="send stop" aria-label="Stop" onClick={onStop}>
            <Icon name="stop" size={20} />
          </button>
        ) : (
          <button
            className="send"
            aria-label="Send"
            disabled={disabled || !text.trim()}
            onClick={() => {
              onSend(text.trim())
              setText('')
            }}
          >
            <Icon name="up" size={20} />
          </button>
        )}
      </div>
    </div>
  )
}

export function Session({ s, c, known, send, offline }: { s?: Summary; c: Conversation | null; known: boolean; send: Send; offline: boolean }) {
  const files = useMemo(() => (c ? changes(c.items) : []), [c?.items])
  if (!s)
    return (
      <>
        <Top title="Conversation" back />
        <main className="scroll">{known && <Empty title="It's gone"><p>This conversation was ended.</p></Empty>}</main>
      </>
    )
  const answers: Answers = {
    approve: (id, answer, reason) => send({ type: 'approval', id, answer, ...(reason ? { reason } : {}) }),
    answer: (id, text) => send({ type: 'answer', id, text }),
    plan: (id, answer, feedback) => send({ type: 'plan', id, answer, ...(feedback ? { feedback } : {}) }),
  }
  const mode = c?.mode || s.mode
  const full = s.context_max ? Math.round((100 * s.context_used) / s.context_max) : null
  return (
    <>
      <Top title={s.topic || 'New conversation'} sub={`${s.title}${s.host ? ` on ${s.host}` : ''}`} back>
        <button className="tap" aria-label="Details" onClick={() => go(`/session/${s.id}/details`)}>
          <Icon name="gauge" size={20} />
        </button>
      </Top>
      {files.length > 0 && (
        <button className="review" onClick={() => go(`/session/${s.id}/changes`)}>
          <Icon name="eye" />
          <span className="grow">Review {plural(files.length, 'file')}</span>
          <Counts added={files.reduce((n, f) => n + f.added, 0)} removed={files.reduce((n, f) => n + f.removed, 0)} />
          <Icon name="chevron" size={14} />
        </button>
      )}
      {c ? (
        <Talk
          c={c}
          who="Betty"
          answers={answers}
          empty={
            <Empty title={c.info ? 'Ready' : 'Starting Betty…'}>
              <p>{c.info ? `${c.info.model}, with ${plural(c.info.tools.length, 'tool')}.` : 'Connecting to the model server.'}</p>
            </Empty>
          }
        />
      ) : (
        <main className="scroll" aria-busy="true" />
      )}
      <Composer placeholder={c?.busy ? 'Add something for after this' : 'Ask Betty'} busy={c?.busy} disabled={offline || s.ended} onSend={(text) => send({ type: 'request', text })} onStop={() => send({ type: 'cancel' })}>
        <button className="chip" onClick={() => go(`/session/${s.id}/details`)}>
          {MODES.find(([m]) => m === mode)?.[1] ?? mode}
        </button>
        {full !== null && <span className={'chip plain' + (full >= 80 ? ' warn' : '')}>{full}% full</span>}
      </Composer>
    </>
  )
}

export function Changes({ c, session, saves, setSaves }: { c: Conversation | null; session: string; saves: Saves; setSaves: Dispatch<SetStateAction<Saves>> }) {
  const files = useMemo(() => (c ? changes(c.items) : []), [c?.items])
  const [shut, setShut] = useState<Set<string>>(new Set())
  const toggle = (p: string) => setShut((s) => new Set(s.has(p) ? [...s].filter((x) => x !== p) : [...s, p]))
  const added = files.reduce((n, f) => n + f.added, 0)
  const removed = files.reduce((n, f) => n + f.removed, 0)
  return (
    <>
      <Top title="Changes" sub={c && <>{plural(files.length, 'file')} <Counts added={added} removed={removed} /></>} back />
      <main className="scroll cards">
        {files.map((f) => (
          <section className="panel" key={f.path}>
            <button className="row" aria-expanded={!shut.has(f.path)} onClick={() => toggle(f.path)}>
              <Icon name="file" />
              <span className="grow">
                <span className="mono cut">
                  {base(f.path)}
                  {f.written && <span className="pill">whole file</span>}
                </span>
                <span className="mono cut faint small">{f.path}</span>
              </span>
              <Counts added={f.added} removed={f.removed} />
            </button>
            {!shut.has(f.path) && (
              <>
                {f.hunks.map((h, i) => (
                  <Lines key={i} lines={h} />
                ))}
                <div className="choices pad">
                  <SaveButtons
                    id={`${session}:${f.path}`}
                    name={base(f.path)}
                    saves={saves}
                    setSaves={setSaves}
                    get={async (save) => {
                      const sent = await home.fetch(session, f.path)
                      return save(sent.id)
                    }}
                  />
                </div>
              </>
            )}
          </section>
        ))}
        {c && files.length === 0 && <Empty title="No changes yet"><p>Files it writes or edits show up here. Changes a command makes don't.</p></Empty>}
      </main>
    </>
  )
}

export function Details({ s, c, send, end }: { s?: Summary; c: Conversation | null; send: Send; end: () => void }) {
  const [sure, setSure] = useState(false)
  if (!s) return <Top title="Details" back />
  const mode = c?.mode || s.mode
  const share = s.context_max ? Math.min(100, (100 * s.context_used) / s.context_max) : 0
  return (
    <>
      <Top title="Details" sub={s.title} back />
      <main className="scroll form">
        <section>
          <div className="big-number">
            {kTokens(s.context_used)} <span className="faint">{s.context_max ? `of ${kTokens(s.context_max)} tokens` : 'tokens'}</span>
          </div>
          <div className="bar" role="img" aria-label={`Context ${Math.round(share)}% full`}>
            <div className={share >= 80 ? 'warnish' : ''} style={{ width: `${share}%` }} />
          </div>
          <dl>
            <dt>Model</dt>
            <dd>{s.model || s.profile}</dd>
            <dt>Computer</dt>
            <dd>{s.host || 'The one Shannon runs on'}</dd>
            <dt>Folder</dt>
            <dd className="mono">{s.cwd}</dd>
            {c?.readTps && (
              <>
                <dt>Reads</dt>
                <dd>{Math.round(c.readTps).toLocaleString()} tok/s</dd>
              </>
            )}
            {c?.writeTps && (
              <>
                <dt>Writes</dt>
                <dd>{Math.round(c.writeTps).toLocaleString()} tok/s</dd>
              </>
            )}
          </dl>
        </section>
        <fieldset disabled={s.ended}>
          <legend>Permissions</legend>
          {MODES.map(([m, label, hint]) => (
            <label key={m} className="radio">
              <input type="radio" name="mode" checked={mode === m} onChange={() => send({ type: 'command', text: `/mode ${m}` })} />
              <span className="grow">
                {label}
                <span className="hint">{hint}</span>
              </span>
            </label>
          ))}
        </fieldset>
        {c?.info && c.info.efforts.length > 0 && (
          <label>
            Effort
            <select className="field" value={c.effort} disabled={s.ended} onChange={(e) => send({ type: 'command', text: `/effort ${e.target.value || 'none'}` })}>
              <option value="">None</option>
              {c.info.efforts.map((e) => (
                <option key={e} value={e}>
                  {e[0].toUpperCase() + e.slice(1)}
                </option>
              ))}
            </select>
          </label>
        )}
        {sure ? (
          <div>
            <p className="hint">Betty stops, and the conversation leaves this list and your computer's. Files it made stay.</p>
            <div className="choices">
              <button className="btn danger" onClick={end}>
                End it
              </button>
              <button className="btn" onClick={() => setSure(false)}>
                Keep it
              </button>
            </div>
          </div>
        ) : (
          <button className="btn" onClick={() => setSure(true)}>
            End conversation
          </button>
        )}
      </main>
    </>
  )
}
