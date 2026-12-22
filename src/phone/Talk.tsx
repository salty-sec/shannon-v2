// One conversation on a phone: what was said, the steps folded away, each changed file as a card, and what waits
// for the person as a card with its answers.
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { about, type Answers } from '../components/Transcript'
import { Markdown } from '../components/Markdown'
import type { Conversation, Item } from '../state'
import { changesFile, count, isWrite, lines, type Line } from './diff'
import { Icon, Mark, base, duration, plural } from './parts'

type Of<K extends Item['kind']> = Extract<Item, { kind: K }>
type Tool = Of<'tool'>

export function Lines({ lines: all, most = 400 }: { lines: Line[]; most?: number }) {
  return (
    <div className="lines" role="img" aria-label={`${plural(count(all, '+'), 'line')} added, ${count(all, '-')} removed`}>
      {all.slice(0, most).map(([k, l], i) => (
        <div key={i} className={k === '+' ? 'add' : k === '-' ? 'del' : ''}>
          <i>{k}</i>
          {l || ' '}
        </div>
      ))}
      {all.length > most && <div className="more">{plural(all.length - most, 'more line')}</div>}
    </div>
  )
}

export function Counts({ added, removed }: { added: number; removed: number }) {
  return (
    <span className="counts">
      {added > 0 && <span className="good">+{added}</span>} {removed > 0 && <span className="bad">−{removed}</span>}
    </span>
  )
}

const FileCard = memo(function FileCard({ t }: { t: Tool }) {
  const [open, setOpen] = useState(false)
  const l = lines(t)
  const path = String(t.args.path ?? '')
  return (
    <div className="panel">
      <button className="row" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="file" />
        <span className="grow mono cut">{base(path)}</span>
        {t.status === 'failed' ? <span className="bad small">failed</span> : <Counts added={count(l, '+')} removed={count(l, '-')} />}
      </button>
      {open && (
        <>
          <div className="path mono">
            {path}
            {isWrite(t) ? ' · whole file' : ''}
          </div>
          <Lines lines={l} most={120} />
          {t.status === 'failed' && t.output && <pre className="out">{t.output}</pre>}
        </>
      )}
    </div>
  )
})

const toolName = (n: string) => n.replace(/^mcp__([a-z0-9]+)__/i, '')

function Step({ it }: { it: Tool | Of<'thinking'> }) {
  const [open, setOpen] = useState(false)
  const thinking = it.kind === 'thinking'
  const failed = !thinking && it.status === 'failed'
  const body = thinking ? it.text : [Object.keys(it.args ?? {}).length > 1 ? JSON.stringify(it.args, null, 2) : '', it.output ?? ''].filter(Boolean).join('\n\n')
  return (
    <div className="step">
      <button aria-expanded={open} onClick={() => setOpen(!open)}>
        <b className={failed ? 'bad' : ''}>{thinking ? 'thought' : toolName(it.name)}</b>
        <span className="grow cut">{thinking ? it.text.slice(0, 90) : about(it.name, it.args)}</span>
        {!thinking && it.status === 'running' && <span className="spin" aria-label="running" />}
      </button>
      {open && <pre className="out">{body.trim() || 'Nothing to show.'}</pre>}
    </div>
  )
}

/** A run of steps between two things worth reading, folded into one line. */
function Steps({ items, live }: { items: (Tool | Of<'thinking'>)[]; live: boolean }) {
  const [open, setOpen] = useState(false)
  const tools = items.filter((i): i is Tool => i.kind === 'tool')
  const now = live ? items[items.length - 1] : undefined
  const n = (f: (t: Tool) => boolean) => tools.filter(f).length
  const reads = n((t) => /^(read|glob|grep)$/.test(t.name))
  const runs = n((t) => /^(bash|python)$/.test(t.name))
  const failed = n((t) => t.status === 'failed')
  const said = [
    tools.length ? plural(tools.length, 'step') : 'thought it over',
    reads > 0 && plural(reads, 'read'),
    runs > 0 && plural(runs, 'command'),
  ].filter(Boolean)
  return (
    <div className="panel steps">
      <button className="row" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className={'turn' + (open ? ' open' : '')}>
          <Icon name="chevron" size={14} />
        </span>
        {now ? (
          <span className="grow cut">{now.kind === 'thinking' ? 'Thinking' : `${toolName(now.name)} ${about(now.name, now.args)}`}</span>
        ) : (
          <span className="grow cut">{said.join(' · ')}</span>
        )}
        {now ? <span className="spin" aria-label="working" /> : failed > 0 ? <span className="pill warnish">{failed} failed</span> : tools.length > 0 && <Icon name="check" size={15} />}
      </button>
      {open && items.map((it) => <Step key={it.id} it={it} />)}
    </div>
  )
}

function Approval({ t, answers }: { t: Tool; answers: Answers }) {
  const [why, setWhy] = useState<string | null>(null)
  const ap = t.approval!
  const command = /(^|_)bash$/.test(t.name)
  return (
    <section className="needs" aria-label="Needs your answer">
      <div className="ask-title">
        <span className="badge">
          <Icon name={command ? 'term' : changesFile(t) ? 'edit' : 'question'} />
        </span>
        {command ? 'Run a command?' : changesFile(t) ? `Change ${base(String(t.args.path ?? 'a file'))}?` : 'Allow this?'}
      </div>
      {command ? <pre className="command">$ {String(t.args?.command ?? '')}</pre> : changesFile(t) ? <Lines lines={lines(t)} most={60} /> : <p className="mono small">{ap.summary}</p>}
      {ap.why && <p className="hint">Asking because {ap.why}.</p>}
      {why === null ? (
        <div className="choices">
          <button className="btn primary" onClick={() => answers.approve!(t.id, 'once')}>
            Allow
          </button>
          {ap.session && (
            <button className="btn" onClick={() => answers.approve!(t.id, 'session')}>
              Allow for this session
            </button>
          )}
          <button className="btn" onClick={() => setWhy('')}>
            Deny
          </button>
        </div>
      ) : (
        <Reply placeholder="Say why, or what to do instead (optional)" label="Deny" empty onSend={(x) => answers.approve!(t.id, 'no', x || undefined)} onCancel={() => setWhy(null)} />
      )}
    </section>
  )
}

function Reply({ placeholder, label, empty, onSend, onCancel }: { placeholder: string; label: string; empty?: boolean; onSend: (t: string) => void; onCancel?: () => void }) {
  const [text, setText] = useState('')
  return (
    <div className="reply">
      <textarea className="field" rows={2} aria-label={placeholder} placeholder={placeholder} value={text} onChange={(e) => setText(e.target.value)} />
      <div className="choices">
        <button className="btn primary" disabled={!empty && !text.trim()} onClick={() => onSend(text.trim())}>
          {label}
        </button>
        {onCancel && (
          <button className="btn" onClick={onCancel}>
            Back
          </button>
        )}
      </div>
    </div>
  )
}

function Question({ it, answers }: { it: Of<'question'>; answers: Answers }) {
  const [picked, setPicked] = useState<string[]>([])
  if (it.answer != null || !answers.answer)
    return (
      <div className="panel done">
        <p>{it.question}</p>
        <p className="hint">{it.answer != null ? `Answered: ${it.answer}` : 'Waiting for an answer on the board.'}</p>
      </div>
    )
  const toggle = (o: string) => setPicked(picked.includes(o) ? picked.filter((p) => p !== o) : [...picked, o])
  return (
    <section className="needs" aria-label="Needs your answer">
      <div className="ask-title">
        <span className="badge">
          <Icon name="question" />
        </span>
        {it.question}
      </div>
      {it.options.length > 0 && (
        <div className="choices column">
          {it.options.map((o) => (
            <button key={o} className={'btn' + (picked.includes(o) ? ' picked' : '')} aria-pressed={it.multiple ? picked.includes(o) : undefined} onClick={() => (it.multiple ? toggle(o) : answers.answer!(it.id, o))}>
              {o}
            </button>
          ))}
          {it.multiple && (
            <button className="btn primary" disabled={!picked.length} onClick={() => answers.answer!(it.id, picked)}>
              Send {picked.length || ''}
            </button>
          )}
        </div>
      )}
      <Reply placeholder="Answer in your own words" label="Send" onSend={(t) => answers.answer!(it.id, t)} />
    </section>
  )
}

function Plan({ it, answers }: { it: Of<'plan'>; answers: Answers }) {
  const [change, setChange] = useState(false)
  const waits = it.answer == null && answers.plan
  return (
    <section className={waits ? 'needs' : 'panel done'} aria-label={waits ? 'A plan that needs your answer' : 'The plan'}>
      <div className="ask-title">The plan</div>
      <Markdown text={it.plan} />
      {!waits && <p className="hint">{it.answer}</p>}
      {waits &&
        (change ? (
          <Reply placeholder="What should change?" label="Send" onSend={(t) => answers.plan!(it.id, 'keep_planning', t)} onCancel={() => setChange(false)} />
        ) : (
          <div className="choices column">
            <button className="btn primary" onClick={() => answers.plan!(it.id, 'accept_edits')}>
              Go, and allow edits
            </button>
            <button className="btn" onClick={() => answers.plan!(it.id, 'go')}>
              Go, asking before edits
            </button>
            <button className="btn" onClick={() => setChange(true)}>
              Change something
            </button>
          </div>
        ))}
    </section>
  )
}

/** What Betty says while it starts (its sandbox, the tools it left out), folded away: it is rarely what you came for. */
function Starting({ notes }: { notes: Of<'notice'>[] }) {
  const [open, setOpen] = useState(false)
  const bad = notes.some((n) => n.tone === 'error')
  return (
    <div className="panel steps">
      <button className="row" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className={'turn' + (open ? ' open' : '')}>
          <Icon name="chevron" size={14} />
        </span>
        <span className={'grow cut' + (bad ? ' bad' : '')}>{bad ? 'Something went wrong while starting' : `${plural(notes.length, 'note')} from starting up`}</span>
      </button>
      {open && notes.map((n) => <pre key={n.id} className="out">{n.text}</pre>)}
    </div>
  )
}

type Block = { key: string; notes: Of<'notice'>[] } | { key: string; steps: (Tool | Of<'thinking'>)[] } | { key: string; item: Item }

/** Fold the runs of steps; files, words and what waits for the person stand on their own. */
function blocks(items: Item[]): Block[] {
  const out: Block[] = []
  let run: (Tool | Of<'thinking'>)[] = []
  let files: Tool[] = []
  const flush = () => {
    if (run.length) out.push({ key: 'run-' + run[0].id, steps: run })
    for (const f of files) out.push({ key: f.id, item: f })
    run = []
    files = []
  }
  let first = items.findIndex((i) => i.kind !== 'notice')
  if (first < 0) first = items.length
  if (first > 0) out.push({ key: 'starting', notes: items.slice(0, first) as Of<'notice'>[] })
  for (const it of items.slice(first)) {
    if (it.kind === 'tool' && it.status === 'waiting') {
      flush()
      out.push({ key: 'ask-' + it.id, item: it })
    } else if (it.kind === 'tool' && changesFile(it)) files.push(it)
    else if (it.kind === 'tool' || it.kind === 'thinking') run.push(it)
    else {
      flush()
      out.push({ key: it.id, item: it })
    }
  }
  flush()
  return out
}

const Words = memo(function Words({ text, streaming }: { text: string; streaming: boolean }) {
  return <Markdown text={text} streaming={streaming} />
})

export function Talk({ c, who, answers, empty }: { c: Conversation; who: string; answers: Answers; empty: ReactNode }) {
  const box = useRef<HTMLDivElement>(null)
  const stick = useRef(true)
  const all = useMemo(() => blocks(c.items), [c.items])
  // Keep the newest in view, unless the person has scrolled up to read.
  useLayoutEffect(() => {
    const b = box.current
    if (b && stick.current) b.scrollTop = b.scrollHeight
  })
  useEffect(() => {
    // The keyboard coming up shrinks the view.
    const r = new ResizeObserver(() => {
      const b = box.current
      if (b && stick.current) b.scrollTop = b.scrollHeight
    })
    r.observe(box.current!)
    return () => r.disconnect()
  }, [])
  let speaker = ''
  return (
    <div
      className="scroll talk"
      role={(window as any).V === 'Q' ? 'log' : 'RW'.includes((window as any).V) ? 'group' : undefined}
      aria-live={(window as any).V === 'Q' ? 'off' : undefined}
      ref={box}
      onScroll={() => {
        const b = box.current!
        stick.current = b.scrollHeight - b.scrollTop - b.clientHeight < 80
      }}
    >
      {!all.some((b) => !('notes' in b)) && empty}
      {all.map((b, i) => {
        if ('notes' in b)
          return (
            <div className="block" key={b.key}>
              <Starting notes={b.notes} />
            </div>
          )
        const mine = 'item' in b && b.item.kind === 'user'
        const opens = !mine && speaker !== 'model'
        speaker = mine ? 'person' : 'model'
        const head = opens && !('item' in b && b.item.kind === 'notice') && (
          <div className="who" key={b.key + '-who'}>
            <Mark size={20} />
            <b>{who}</b>
            {c.info && <span className="faint cut">{c.info.model}</span>}
          </div>
        )
        let body: ReactNode
        if ('steps' in b) body = <Steps items={b.steps} live={c.busy && i === all.length - 1} />
        else {
          const it = b.item
          switch (it.kind) {
            case 'user':
              body = <div className="said">{it.text}</div>
              break
            case 'text':
              body = it.text.trim() ? <Words text={it.text} streaming={it.streaming} /> : null
              break
            case 'tool':
              body = it.status === 'waiting' && answers.approve ? <Approval t={it} answers={answers} /> : <FileCard t={it} />
              break
            case 'question':
              body = <Question it={it} answers={answers} />
              break
            case 'plan':
              body = <Plan it={it} answers={answers} />
              break
            case 'notice':
              body = <div className={'notice' + (it.tone === 'error' ? ' bad' : '')}>{it.text}</div>
              break
            case 'turn':
              body = (
                <div className="turn-end">
                  {it.reason === 'done' ? 'Done' : it.reason === 'cancelled' ? 'Stopped' : `Ended: ${it.reason}`} · {duration(it.seconds)}
                </div>
              )
              break
            default:
              body = null
          }
        }
        return (
          <div className="block" key={b.key} role={'QRW'.includes((window as any).V) ? 'group' : undefined}>
            {head}
            {body}
          </div>
        )
      })}
      {c.progress && (
        <div className="notice">
          Writing {c.progress.path ? base(c.progress.path) : 'a long call'}: {c.progress.chars.toLocaleString()} characters so far
        </div>
      )}
      {c.ended && (
        <div className="notice bad">
          Betty has ended{c.ended.code != null ? ` (exit code ${c.ended.code})` : ''}.{c.ended.notes.length > 0 && <pre>{c.ended.notes.slice(-4).join('\n')}</pre>}
        </div>
      )}
    </div>
  )
}
