// A conversation's items: the person's requests, the model's words and thinking, its tool calls (a run of them sits
// together as steps, with diffs for edits and the checks' notes), and the cards that wait for the person: approvals,
// questions and plans. The model's to-do list isn't here: it has a place of its own (Tasks.tsx).
import { memo, useEffect, useMemo, useState, type ReactNode } from 'react'
import { api } from '../api'
import { collapse, lineDiff } from '../diff'
import { useFollow } from '../follow'
import { duration, plural, shortPath } from '../format'
import { highlight, renderMarkdown } from '../markdown'
import { settings } from '../settings'
import type { Conversation, Item, Put } from '../state'
import { saying } from '../ui'
import { IconCheck, IconChevron, IconUndo, IconX, toolFace } from './icons'

export interface Answers {
  approve?: (id: string, answer: 'once' | 'session' | 'no', reason?: string) => void
  answer?: (id: string, text: string | string[]) => void
  /** Go back to before one of the person's requests. */
  back?: (id: string) => void
  /** Take the last going back back. */
  redo?: () => void
  plan?: (id: string, answer: 'go' | 'accept_edits' | 'keep_planning', feedback?: string) => void
}
type ToolItem = Extract<Item, { kind: 'tool' }>

export const Markdown = memo(function Markdown({ text, streaming }: { text: string; streaming?: boolean }) {
  const html = useMemo(() => renderMarkdown(text), [text])
  return (
    <div className={`md${streaming ? ' streaming' : ''}`} dangerouslySetInnerHTML={{ __html: html }}
      onClick={(e) => {
        const t = e.target as HTMLElement
        const link = t.closest('a')
        if (link) {
          e.preventDefault()
          void saying(api.openLink(link.href))
        } else if (t.closest('.code-copy')) {
          void navigator.clipboard.writeText(t.closest('.code')?.querySelector('pre')?.textContent ?? '')
          t.textContent = 'Copied'
          setTimeout(() => (t.textContent = 'Copy'), 1500)
        }
      }} />
  )
})

const str = (v: unknown) => (typeof v === 'string' ? v : v == null ? '' : JSON.stringify(v))

/** What a tool call is about, in one line. */
export function about(name: string, a: any): string {
  if (!a || typeof a !== 'object') return str(a)
  switch (name.replace(/^mcp__board__/, '')) {
    case 'bash':
      return str(a.command)
    case 'read':
      return str(a.path) + (a.offset ? ` from line ${a.offset}` : '')
    case 'write':
    case 'edit':
    case 'mcp__person__send_file':
      return str(a.path)
    case 'glob':
      return str(a.pattern)
    case 'grep':
      return str(a.pattern) + (a.path ? ` in ${a.path}` : '')
    case 'python':
      return str(a.code).split('\n')[0]
    case 'board_post':
      return `to ${a.to}: ${str(a.text).split('\n')[0]}`
    case 'board_assign':
      return `${a.title} → ${a.to || 'whoever is free'}`
    case 'board_change':
      return a.to ? `${a.id} → ${a.to}` : str(a.id)
    case 'board_take':
      return a.id ? str(a.id) : 'the first that can start'
    case 'board_task':
      return `${a.id} ${a.status}${a.note ? `: ${str(a.note).split('\n')[0]}` : ''}`
    case 'board_put_file':
      return str(a.name || a.path)
    case 'board_get_file':
      return str(a.name) + (a.save_as ? ` into ${a.save_as}` : '')
    case 'board_watch':
      return str(a.agent)
    default: {
      const values = Object.values(a)
      return values.length === 1 ? str(values[0]) : values.length ? JSON.stringify(a) : ''
    }
  }
}

export function Diff({ before, after }: { before: string; after: string }) {
  const lines = useMemo(() => collapse(lineDiff(before, after)), [before, after])
  return (
    <div className="diff">
      {lines.map((l, i) =>
        l.kind === 'gap' ? (
          <div key={i} className="gap">{plural(l.count, 'line')} the same</div>
        ) : (
          <div key={i} className={l.kind}>
            <span>{l.kind === 'add' ? '+' : l.kind === 'del' ? '−' : ' '}</span>
            {l.mark ? <>{l.text.slice(0, l.mark[0])}<mark>{l.text.slice(...l.mark)}</mark>{l.text.slice(l.mark[1])}</> : l.text}
          </div>
        ),
      )}
    </div>
  )
}

export function countLines(before: string, after: string): [number, number] {
  let added = 0
  let removed = 0
  for (const l of before ? lineDiff(before, after) : after.split('\n').map((text) => ({ kind: 'add', text }))) {
    if (l.kind === 'add') added++
    else if (l.kind === 'del') removed++
  }
  return [added, removed]
}

const Tool = memo(function Tool({ it, cwd, answers }: { it: ToolItem; cwd?: string; answers: Answers }) {
  const edit = it.name === 'edit' && it.args && typeof it.args === 'object'
  const write = it.name === 'write' && it.args && typeof it.args === 'object'
  const waiting = it.status === 'waiting'
  // An edit's diff is the thing worth seeing, so it starts open; other calls start folded.
  const [open, setOpen] = useState(edit)
  const [reason, setReason] = useState('')
  const { Icon, label } = toolFace(it.name)
  const [output, ...notes] = (it.output ?? '').split('[note from a hook]')
  const count = useMemo(() => (edit ? countLines(str(it.args.old_text), str(it.args.new_text)) : write ? countLines('', str(it.args.content)) : null), [edit, write, it.args])
  const ap = it.approval
  const shown = open || waiting
  return (
    <div className={`tool ${it.status}${shown ? ' open' : ''}`}>
      <button className="tool-head" onClick={() => setOpen(!open)} aria-expanded={shown}>
        <span className="tool-icon">{it.status === 'running' ? <i className="spin" /> : it.status === 'failed' ? <IconX size={14} /> : <Icon size={14} />}</span>
        <b>{label}</b>
        <span className="tool-what">{shortPath(about(it.name, it.args), cwd)}</span>
        {count && it.status !== 'failed' && <span className="counts"><ins>+{count[0]}</ins>{count[1] > 0 && <del>−{count[1]}</del>}</span>}
        {it.status === 'failed' && <span className="tool-state bad">failed</span>}
        {waiting && <span className="tool-state needs">needs you</span>}
        {it.ms != null && it.ms >= 1000 && <span className="tool-state">{duration(it.ms)}</span>}
        <IconChevron size={12} className="chev" />
      </button>
      {shown && (
        <div className="tool-body">
          {edit && <Diff before={str(it.args.old_text)} after={str(it.args.new_text)} />}
          {write && <pre className="out" dangerouslySetInnerHTML={{ __html: highlight(str(it.args.content).split('\n').slice(0, 200).join('\n'), str(it.args.path)) }} />}
          {!edit && !write && it.name === 'bash' && <pre className="out cmd">$ {str(it.args?.command)}</pre>}
          {!edit && !write && it.name === 'python' && <pre className="out" dangerouslySetInnerHTML={{ __html: highlight(str(it.args?.code), 'x.py') }} />}
          {!edit && !write && it.name !== 'bash' && it.name !== 'python' && it.args && typeof it.args === 'object' && Object.keys(it.args).length > 1 && (
            <pre className="out">{Object.entries(it.args).map(([k, v]) => `${k}: ${str(v)}`).join('\n')}</pre>
          )}
          {output.trim() && !(edit || (write && it.status === 'done')) && <pre className={`out${it.status === 'failed' ? ' bad' : ''}`}>{output.trim()}</pre>}
          {(edit || write) && it.status === 'failed' && <pre className="out bad">{output.trim()}</pre>}
        </div>
      )}
      {notes.map((n, i) => <div key={i} className="check-note">{n.trim()}</div>)}
      {ap && !ap.decided && answers.approve && (
        <div className="ask in-tool">
          <div className="ask-text"><strong>Allow this?</strong><span>{ap.summary}{ap.why ? `. Asking because ${ap.why}.` : ''}</span></div>
          <div className="ask-row">
            <button className="btn yes" autoFocus onClick={() => answers.approve!(it.id, 'once')}><IconCheck size={13} /> Allow</button>
            {ap.session && <button className="btn" title={ap.session} onClick={() => answers.approve!(it.id, 'session')}>Allow from now on</button>}
            <input className="input" placeholder="Why not, or what to do instead (optional)" value={reason} onChange={(e) => setReason(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && answers.approve!(it.id, 'no', reason || undefined)} />
            <button className="btn no" onClick={() => answers.approve!(it.id, 'no', reason || undefined)}>Deny</button>
          </div>
        </div>
      )}
      {ap?.decided === 'denied' && <div className="check-note">Denied{ap.reason ? `: ${ap.reason}` : ''}</div>}
    </div>
  )
})

const Question = memo(function Question({ it, answers }: { it: Extract<Item, { kind: 'question' }>; answers: Answers }) {
  const [text, setText] = useState('')
  const [picked, setPicked] = useState<string[]>([])
  const done = it.answer != null
  return (
    <div className={`card ask${done ? ' done' : ''}`}>
      <div className="ask-text"><strong>{it.question}</strong>{done && <span>You said: {it.answer}</span>}</div>
      {!done && !answers.answer && <span className="muted">Waiting for an answer on the board.</span>}
      {!done && answers.answer && (
        <>
          {it.options.length > 0 && (
            <div className="ask-row">
              {it.options.map((o) => (
                <button key={o} className={`btn${picked.includes(o) ? ' picked' : ''}`} onClick={() => (it.multiple ? setPicked(picked.includes(o) ? picked.filter((p) => p !== o) : [...picked, o]) : answers.answer!(it.id, o))}>{o}</button>
              ))}
              {it.multiple && <button className="btn yes" disabled={!picked.length} onClick={() => answers.answer!(it.id, picked)}>Answer</button>}
            </div>
          )}
          <div className="ask-row">
            <input className="input" placeholder="Or answer in your own words" value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && text.trim() && answers.answer!(it.id, text.trim())} />
            <button className="btn" disabled={!text.trim()} onClick={() => answers.answer!(it.id, text.trim())}>Send</button>
          </div>
        </>
      )}
    </div>
  )
})

const Plan = memo(function Plan({ it, answers }: { it: Extract<Item, { kind: 'plan' }>; answers: Answers }) {
  const [feedback, setFeedback] = useState('')
  const done = it.answer != null
  return (
    <div className={`card ask plan${done ? ' done' : ''}`}>
      <div className="ask-text"><strong>{done ? 'The plan' : 'The plan is ready'}</strong>{done && <span>{it.answer}</span>}</div>
      <div className="plan-body"><Markdown text={it.plan} /></div>
      {!done && answers.plan && (
        <div className="ask-row">
          <button className="btn yes" onClick={() => answers.plan!(it.id, 'accept_edits')}>Go ahead</button>
          <button className="btn" title="Each edit waits for you" onClick={() => answers.plan!(it.id, 'go')}>Go, but ask before changes</button>
          <input className="input" placeholder="Or say what to change" value={feedback} onChange={(e) => setFeedback(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && feedback.trim() && answers.plan!(it.id, 'keep_planning', feedback.trim())} />
          <button className="btn" disabled={!feedback.trim()} onClick={() => answers.plan!(it.id, 'keep_planning', feedback.trim())}>Keep planning</button>
        </div>
      )}
    </div>
  )
})

const Thinking = memo(function Thinking({ it, live }: { it: Extract<Item, { kind: 'thinking' }>; live: boolean }) {
  const [open, setOpen] = useState<boolean | null>(null)
  const shown = open ?? (live && it.streaming)
  const { box, away, on } = useFollow()
  // Someone reading back through it keeps it open when the thinking ends.
  useEffect(() => {
    if (away && it.streaming) setOpen(true)
  }, [away, it.streaming])
  return (
    <div className={`think${shown ? ' open' : ''}${it.streaming ? ' streaming' : ''}`}>
      <button onClick={() => setOpen(!shown)} aria-expanded={shown}>
        <IconChevron size={11} className="chev" /> {it.streaming ? 'Thinking' : 'Thought'} <em>about {Math.max(1, Math.round(it.text.length / 6)).toLocaleString()} words</em>
      </button>
      {shown && <div ref={box} {...on}>{it.text}</div>}
    </div>
  )
})

/** What became of the files, a line for each kind. */
export function PutList({ files = [], left = [], cannot = [], done }: Put & { done?: boolean }) {
  const groups = ([['put_back', done ? 'Put back' : 'Goes back to how it was'], ['brought_back', done ? 'Brought back' : 'Comes back'], ['removed', done ? 'Removed, because new' : 'Goes away, because it’s new']] as const).map(([how, name]) => [name, files.filter((f) => f.how === how)] as const)
  return (
    <div className="put-list">
      {groups.map(([name, list]) => list.length > 0 && <section key={name}><div className="label">{name}</div><ul>{list.map((f) => <li key={f.path}><code>{f.path}</code></li>)}</ul></section>)}
      {left.length > 0 && <section><div className="label">{done ? 'Left as it is' : 'Stays as it is'}</div><ul>{left.map((f) => <li key={f.path}><code>{f.path}</code><small>{f.why}</small></li>)}</ul></section>}
      {cannot.map((c) => <p key={c}>{c}</p>)}
    </div>
  )
}

function Back({ it, redo }: { it: Extract<Item, { kind: 'back' }>; redo?: () => void }) {
  const [open, setOpen] = useState(false)
  const n = it.files?.length ?? 0
  const more = n > 0 || !!it.left?.length || !!it.cannot?.length
  return (
    <div className="card went-back">
      <div>
        <IconUndo size={15} />
        <span><b>You went back to here.</b> {!it.files ? 'The files are as they were.' : n ? `${plural(n, 'file')} put back${it.left?.length ? `, ${it.left.length} left as ${it.left.length === 1 ? 'it is' : 'they are'}` : ''}.` : it.left?.length ? `${plural(it.left.length, 'file')} left as ${it.left.length === 1 ? 'it is' : 'they are'}.` : 'No files had to be put back.'}</span>
        {more && <button className="link" onClick={() => setOpen(!open)}>{open ? 'Hide' : 'Show'}</button>}
        {redo && <button className="btn small" onClick={redo}>Take it back</button>}
      </div>
      {open && <PutList {...it} done />}
    </div>
  )
}

function one(it: Exclude<Item, ToolItem>, answers: Answers, thinking: string): ReactNode {
  switch (it.kind) {
    case 'user': {
      const said = <div key={it.id} className="said">{it.text}{it.pictures ? <small>{plural(it.pictures, 'picture')}</small> : null}</div>
      if (!answers.back) return said
      return (
        <div key={it.id} className="said-row">
          <button className="icon-btn" title="Go back to before this" aria-label="Go back to before this" onClick={() => answers.back!(it.id)}><IconUndo size={15} /></button>
          {said}
        </div>
      )
    }
    case 'told':
      return <div key={it.id} className="said told">{it.text}<small>{it.pictures ? `${plural(it.pictures, 'picture')}, ` : ''}read while it worked</small></div>
    case 'back':
      return <Back key={it.id} it={it} redo={answers.redo} />
    case 'text':
      return it.text.trim() ? <Markdown key={it.id} text={it.text} streaming={it.streaming} /> : null
    case 'thinking':
      return thinking === 'hidden' ? null : <Thinking key={it.id} it={it} live={thinking === 'live'} />
    case 'question':
      return <Question key={it.id} it={it} answers={answers} />
    case 'plan':
      return <Plan key={it.id} it={it} answers={answers} />
    case 'notice':
      return (
        <div key={it.id} className={`notice ${it.tone}`}>
          {it.text}
          {it.more && <details><summary>Show it</summary><div>{it.more}</div></details>}
        </div>
      )
    case 'turn':
      return (
        <div key={it.id} className={`turn${it.reason === 'done' ? '' : ' odd'}`}>
          <span>{it.reason === 'done' ? 'Done' : it.reason === 'cancelled' ? 'Stopped' : it.reason === 'length' ? 'The reply hit its length limit' : it.reason === 'max_steps' ? 'Stopped at the step limit' : it.reason} in {duration(it.seconds * 1000)}, {plural(it.steps, 'model call')}</span>
        </div>
      )
  }
}

export function Transcript({ c, answers, empty, foot }: { c: Conversation; answers: Answers; empty?: ReactNode; foot?: number }) {
  const { box, away, toEnd, on } = useFollow()
  const { thinking } = settings.use()
  // A run of tool calls, with nothing said between them, sits together.
  const rows: ReactNode[] = []
  let run: ToolItem[] = []
  const flush = () => {
    if (run.length) rows.push(<div key={'run-' + run[0].id} className="card steps">{run.map((t) => <Tool key={t.id} it={t} cwd={c.info?.cwd} answers={answers} />)}</div>)
    run = []
  }
  // What Betty says as it starts (its sandbox, tools it left out) is folded into one line.
  let start = c.items.findIndex((it) => it.kind !== 'notice' || it.tone === 'error')
  if (start < 0) start = c.items.length
  if (start > 0) {
    rows.push(
      <details key="start" className="start-notes">
        <summary>{plural(start, 'note')} from Betty as it started</summary>
        {c.items.slice(0, start).map((it) => it.kind === 'notice' && <p key={it.id}>{it.text}{it.more ? ` ${it.more}` : ''}</p>)}
      </details>,
    )
  }
  for (const it of c.items.slice(start)) {
    if (it.kind === 'tool') {
      if (it.name !== 'todo') run.push(it)
      continue
    }
    const row = one(it, answers, thinking)
    if (row) flush(), rows.push(row)
  }
  flush()
  return (
    <div className="scroll-wrap">
      <div className="scroll" ref={box} {...on} style={{ '--foot': `${foot ?? 0}px` } as React.CSSProperties}>
        <div className="transcript">
          {rows}
          {rows.length === (start > 0 ? 1 : 0) && !c.busy && !c.waiting.length && empty}
          {c.progress && c.progress.chars > 400 && (
            <div className="progress"><i className="spin" /> Writing {c.progress.path ? <code>{c.progress.path}</code> : c.progress.name}, {c.progress.chars.toLocaleString()} characters so far</div>
          )}
          {c.waiting.map((w, i) => <div key={i} className="said next"><small>{c.busy ? 'Next, when this turn ends' : 'Sending…'}</small>{w}</div>)}
          {c.ended && (
            <div className="notice error">
              Betty has ended{c.ended.code ? ` (exit code ${c.ended.code})` : ''}. Send a message to carry the conversation on.
              {c.ended.code !== 0 && c.ended.notes.length > 0 && <pre>{c.ended.notes.slice(-6).join('\n')}</pre>}
            </div>
          )}
        </div>
      </div>
      {away && (
        <button className="to-end" onClick={toEnd}>
          <IconChevron size={13} /> Latest
        </button>
      )}
    </div>
  )
}
