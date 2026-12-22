// A conversation's items: the person's requests, the model's words and thinking, its tool calls (with diffs for
// edits, and the checks' notes), and the cards that wait for the person: approvals, questions and plans.
import { useEffect, useRef, useState } from 'react'
import type { Conversation, Item } from '../state'
import { Markdown } from './Markdown'

export interface Answers {
  approve?: (id: string, answer: 'once' | 'session' | 'no', reason?: string) => void
  answer?: (id: string, text: string | string[]) => void
  plan?: (id: string, answer: 'go' | 'accept_edits' | 'keep_planning', feedback?: string) => void
}

const str = (v: unknown) => (typeof v === 'string' ? v : v == null ? '' : JSON.stringify(v))

/** What a tool call is about, in one line. */
export function about(name: string, a: any): string {
  if (!a || typeof a !== 'object') return str(a)
  const tool = name.replace(/^mcp__[^_]+(?:_[^_]+)*?__/, '')
  switch (tool) {
    case 'bash':
      return a.command ?? ''
    case 'read':
      return a.path + (a.offset ? ` from line ${a.offset}` : '')
    case 'write':
      return `${a.path} (${String(a.content ?? '').split('\n').length} lines)`
    case 'edit':
      return a.path ?? ''
    case 'glob':
      return a.pattern ?? ''
    case 'grep':
      return `${a.pattern ?? ''}${a.path ? `  in ${a.path}` : ''}`
    case 'todo':
      return `${(a.items ?? []).length} items`
    case 'python':
      return String(a.code ?? '').split('\n')[0]
    case 'board_post':
      return `to ${a.to}: ${String(a.text ?? '').split('\n')[0]}`
    case 'board_put_file':
    case 'board_get_file':
      return a.name ?? ''
    case 'board_watch':
      return a.agent ?? ''
    default:
      return JSON.stringify(a)
  }
}

function Diff({ a }: { a: any }) {
  const del = String(a.old_text ?? '').split('\n')
  const add = String(a.new_text ?? '').split('\n')
  return (
    <div className="diff">
      {del.map((l, i) => (
        <div key={'d' + i} className="del">
          - {l}
        </div>
      ))}
      {add.map((l, i) => (
        <div key={'a' + i} className="add">
          + {l}
        </div>
      ))}
    </div>
  )
}

function Tool({ it, answers }: { it: Extract<Item, { kind: 'tool' }>; answers: Answers }) {
  // An edit's diff is the thing worth seeing, so it starts open; other calls start folded.
  const [open, setOpen] = useState(/(^|_)edit$/.test(it.name))
  const [reason, setReason] = useState('')
  const tool = it.name.replace(/^mcp__/, '').replace('__', ' · ')
  const [output, ...notes] = (it.output ?? '').split('[note from a hook]')
  const ap = it.approval
  const isEdit = /(^|_)edit$/.test(it.name) && it.args && typeof it.args === 'object'
  const isWrite = /(^|_)write$/.test(it.name) && it.args && typeof it.args === 'object'
  return (
    <div className={`card tool ${it.status}`}>
      <div className="head" onClick={() => setOpen(!open)}>
        {it.status === 'running' ? <span className="spin" /> : <span className={'dot ' + (it.status === 'failed' ? 'error' : it.status === 'waiting' ? 'stalled' : 'idle')} />}
        <span className="name">{tool}</span>
        <span className="what">{about(it.name, it.args)}</span>
        <span className="state">{it.status === 'waiting' ? 'needs you' : it.ms != null ? `${it.ms < 1000 ? it.ms + ' ms' : (it.ms / 1000).toFixed(1) + ' s'}` : ''}</span>
      </div>
      {(open || it.status === 'waiting') && isEdit && <Diff a={it.args} />}
      {(open || it.status === 'waiting') && isWrite && <pre className="out">{String(it.args.content ?? '').split('\n').slice(0, 80).join('\n')}</pre>}
      {open && !isEdit && !isWrite && it.args && typeof it.args === 'object' && Object.keys(it.args).length > 1 && <pre className="out">{JSON.stringify(it.args, null, 2)}</pre>}
      {open && output.trim() && <pre className="out">{output.trim()}</pre>}
      {notes.map((n, i) => (
        <div key={i} className="check-note">
          {n.trim()}
        </div>
      ))}
      {ap && !ap.decided && answers.approve && (
        <div className="ask" style={{ borderRadius: 0, border: 0, borderTop: '1px solid var(--signal-line)' }}>
          <div className="label">Allow this?</div>
          <div>{ap.summary}</div>
          {ap.why && <div className="hint">Asking because {ap.why}.</div>}
          <div className="row">
            <button className="btn signal small" onClick={() => answers.approve!(it.id, 'once')}>
              Allow
            </button>
            {ap.session && (
              <button className="btn small" title={ap.session} onClick={() => answers.approve!(it.id, 'session')}>
                Allow for this session
              </button>
            )}
            <input className="input" style={{ flex: 1, height: 26, padding: '3px 8px' }} placeholder="Why not? (optional)" value={reason} onChange={(e) => setReason(e.target.value)} />
            <button className="btn danger small" onClick={() => answers.approve!(it.id, 'no', reason || undefined)}>
              Deny
            </button>
          </div>
        </div>
      )}
      {ap?.decided && <div className="hint" style={{ padding: '4px 12px 8px' }}>{ap.decided === 'allowed' ? 'Allowed' : `Denied${ap.reason ? `: ${ap.reason}` : ''}`}</div>}
    </div>
  )
}

function Question({ it, answers }: { it: Extract<Item, { kind: 'question' }>; answers: Answers }) {
  const [text, setText] = useState('')
  const [picked, setPicked] = useState<string[]>([])
  const done = it.answer != null
  return (
    <div className={'card ask' + (done ? ' done' : '')}>
      <div className="label">Question</div>
      <div>{it.question}</div>
      {done ? (
        <div className="hint">Answered: {it.answer}</div>
      ) : answers.answer ? (
        <>
          {it.options.length > 0 && (
            <div className="row">
              {it.options.map((o) => (
                <button
                  key={o}
                  className={'btn small' + (picked.includes(o) ? ' primary' : '')}
                  onClick={() => (it.multiple ? setPicked(picked.includes(o) ? picked.filter((p) => p !== o) : [...picked, o]) : answers.answer!(it.id, o))}
                >
                  {o}
                </button>
              ))}
              {it.multiple && (
                <button className="btn signal small" disabled={!picked.length} onClick={() => answers.answer!(it.id, picked)}>
                  Answer
                </button>
              )}
            </div>
          )}
          <div className="row">
            <input className="input" style={{ flex: 1 }} placeholder="Or answer in your own words" value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && text.trim() && answers.answer!(it.id, text.trim())} />
            <button className="btn small" disabled={!text.trim()} onClick={() => answers.answer!(it.id, text.trim())}>
              Send
            </button>
          </div>
        </>
      ) : (
        <div className="hint">Waiting for an answer on the board.</div>
      )}
    </div>
  )
}

function Plan({ it, answers }: { it: Extract<Item, { kind: 'plan' }>; answers: Answers }) {
  const [feedback, setFeedback] = useState('')
  const done = it.answer != null
  return (
    <div className={'card ask' + (done ? ' done' : '')}>
      <div className="label">Plan ready</div>
      <div className="plan-body">
        <Markdown text={it.plan} />
      </div>
      {done ? (
        <div className="hint">{it.answer}</div>
      ) : (
        answers.plan && (
          <div className="row">
            <button className="btn signal small" onClick={() => answers.plan!(it.id, 'accept_edits')}>
              Go, and allow edits
            </button>
            <button className="btn small" onClick={() => answers.plan!(it.id, 'go')}>
              Go, asking before edits
            </button>
            <input className="input" style={{ flex: 1, height: 26, padding: '3px 8px' }} placeholder="Or say what to change" value={feedback} onChange={(e) => setFeedback(e.target.value)} />
            <button className="btn small" disabled={!feedback.trim()} onClick={() => answers.plan!(it.id, 'keep_planning', feedback.trim())}>
              Keep planning
            </button>
          </div>
        )
      )}
    </div>
  )
}

function Thinking({ it }: { it: Extract<Item, { kind: 'thinking' }> }) {
  return (
    <details className="think" open={it.streaming}>
      <summary>
        {it.streaming ? 'Thinking…' : 'Thought'} <span className="faint">· {it.text.length.toLocaleString()} characters</span>
      </summary>
      <div className="body">{it.text}</div>
    </details>
  )
}

export function Transcript({ c, answers, empty }: { c: Conversation; answers: Answers; empty?: React.ReactNode }) {
  const end = useRef<HTMLDivElement>(null)
  const box = useRef<HTMLDivElement>(null)
  const stick = useRef(true)
  useEffect(() => {
    if (stick.current) end.current?.scrollIntoView({ block: 'end' })
  })
  return (
    <div
      className="scroll"
      ref={box}
      onScroll={() => {
        const b = box.current!
        stick.current = b.scrollHeight - b.scrollTop - b.clientHeight < 120
      }}
    >
      <div className="transcript">
        {c.items.length === 0 && empty}
        {c.items.map((it) => {
          switch (it.kind) {
            case 'user':
              return (
                <div key={it.id} className="msg-user">
                  {it.text}
                </div>
              )
            case 'text':
              return <Markdown key={it.id} text={it.text} streaming={it.streaming} />
            case 'thinking':
              return <Thinking key={it.id} it={it} />
            case 'tool':
              return <Tool key={it.id} it={it} answers={answers} />
            case 'question':
              return <Question key={it.id} it={it} answers={answers} />
            case 'plan':
              return <Plan key={it.id} it={it} answers={answers} />
            case 'notice':
              return (
                <div key={it.id} className={'notice' + (it.tone === 'error' ? ' error' : '')}>
                  {it.text}
                  {it.more && (
                    <details>
                      <summary className="faint">The summary</summary>
                      <div style={{ whiteSpace: 'pre-wrap' }}>{it.more}</div>
                    </details>
                  )}
                </div>
              )
            case 'turn':
              return (
                <div key={it.id} className="turn-end">
                  <span>{it.reason === 'done' ? 'Done' : it.reason}</span>
                  <span>·</span>
                  <span>
                    {it.steps} model call{it.steps === 1 ? '' : 's'}
                  </span>
                  <span>·</span>
                  <span>{it.seconds < 60 ? `${it.seconds.toFixed(0)} s` : `${Math.floor(it.seconds / 60)} min ${Math.round(it.seconds % 60)} s`}</span>
                </div>
              )
          }
        })}
        {c.progress && (
          <div className="progress-line">
            <span className="spin" /> {c.progress.name} {c.progress.path ?? ''} · {c.progress.chars.toLocaleString()} characters so far
          </div>
        )}
        {c.ended && (
          <div className="notice error">
            Betty has ended{c.ended.code != null ? ` (exit code ${c.ended.code})` : ''}.
            {c.ended.notes.length > 0 && <pre style={{ margin: '6px 0 0', whiteSpace: 'pre-wrap' }}>{c.ended.notes.slice(-6).join('\n')}</pre>}
          </div>
        )}
        <div ref={end} />
      </div>
    </div>
  )
}
