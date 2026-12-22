// One conversation: the bar (model, permission mode, effort, how full the context is, speeds), the transcript, and
// the message box.
import { useEffect, useRef, useState } from 'react'
import type { Conversation } from '../state'
import { Ring } from './Gauge'
import { Transcript, type Answers } from './Transcript'

export interface SessionMeta {
  id: string
  title: string
  cwd: string
  profile: string
  host: string
  mode: string
}

const MODES: [string, string][] = [
  ['default', 'Ask before changes'],
  ['accept_edits', 'Allow edits'],
  ['plan', 'Plan first'],
  ['full_access', 'Full access'],
]

export function Composer({ busy, onSend, onStop, placeholder, disabled }: { busy: boolean; onSend: (t: string) => void; onStop?: () => void; placeholder?: string; disabled?: boolean }) {
  const [text, setText] = useState('')
  const ref = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    const t = ref.current
    if (t) {
      t.style.height = 'auto'
      t.style.height = Math.min(t.scrollHeight, 220) + 'px'
    }
  }, [text])
  const send = () => {
    if (!text.trim() || disabled) return
    onSend(text.trim())
    setText('')
  }
  return (
    <div className="composer-wrap">
      <div className={'composer' + (busy ? ' busy' : '')}>
        <textarea
          ref={ref}
          rows={1}
          value={text}
          disabled={disabled}
          placeholder={placeholder ?? (busy ? 'Working… a message now waits for this turn to end' : 'What should we work on?')}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault()
              send()
            }
          }}
        />
        <div className="tools">
          {busy && onStop && (
            <button className="btn small" onClick={onStop} title="Stop this turn">
              Stop
            </button>
          )}
          <button className="btn primary small" onClick={send} disabled={!text.trim() || disabled}>
            Send
          </button>
        </div>
      </div>
    </div>
  )
}

export function SessionView({
  meta,
  c,
  answers,
  onSend,
  onStop,
  onCommand,
  onClose,
}: {
  meta: SessionMeta
  c: Conversation
  answers: Answers
  onSend: (text: string) => void
  onStop: () => void
  onCommand: (text: string) => void
  onClose: () => void
}) {
  const info = c.info
  return (
    <div className="main">
      <div className="bar">
        <span className="title">{meta.title}</span>
        <span className="chip cwd" title={meta.cwd}>
          {meta.host ? `${meta.host}:` : ''}
          {meta.cwd}
        </span>
        <span className="spacer" />
        {info && <span className="chip" title={`${info.tools.length} tools · opening prompt about ${info.opening.toLocaleString()} tokens`}>{info.model}</span>}
        <select className="select" style={{ height: 30, padding: '2px 8px' }} value={c.mode} onChange={(e) => onCommand(`/mode ${e.target.value}`)} title="Permission mode">
          {MODES.map(([m, l]) => (
            <option key={m} value={m}>
              {l}
            </option>
          ))}
        </select>
        {info && info.efforts.length > 0 && (
          <select className="select" style={{ height: 30, padding: '2px 8px' }} value={c.effort} onChange={(e) => onCommand(`/effort ${e.target.value || 'none'}`)} title="Effort">
            <option value="">no effort level</option>
            {info.efforts.map((e) => (
              <option key={e} value={e}>
                effort: {e}
              </option>
            ))}
          </select>
        )}
        {(c.readTps || c.writeTps) && (
          <span className="speeds" title="Reading and writing speed at the last model call">
            {c.readTps ? `${Math.round(c.readTps)}↓` : ''} {c.writeTps ? `${Math.round(c.writeTps)}↑ tok/s` : ''}
          </span>
        )}
        <Ring used={c.used} max={info?.context ?? 0} />
        <button className="btn ghost small" onClick={onClose} title="End this conversation">
          End
        </button>
      </div>
      <Transcript
        c={c}
        answers={answers}
        empty={
          <div className="empty" style={{ minHeight: 300 }}>
            <div>
              <h2>{info ? 'Ready' : 'Starting Betty…'}</h2>
              <p>{info ? `${info.model}, with ${info.tools.length} tools. Its opening prompt is about ${info.opening.toLocaleString()} tokens.` : 'Connecting to the model server.'}</p>
            </div>
          </div>
        }
      />
      <Composer busy={c.busy} onSend={onSend} onStop={onStop} disabled={!!c.ended} />
    </div>
  )
}
