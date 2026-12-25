// The team's shared task list: what is under way and with whom, what is open for whoever is free, and what is done. The
// person can add a task, put one back on the list, or say that it isn't needed.
import { useEffect, useRef, useState } from 'react'
import type { BoardAgent, BoardTask } from '../api'
import { ago, clock } from '../format'
import { isOpen, waitsFor, whoClass, type Naming } from '../team'
import { IconList, IconPlus } from './icons'
import { PickButton } from './Menu'
import { Mark, Progress } from './Tasks'
import { Markdown } from './Transcript'

const GROUPS: [string, (t: BoardTask) => boolean][] = [
  ['Under way', (t) => t.status === 'doing' || t.status === 'blocked'],
  ['Open', isOpen],
  ['Given out', (t) => t.status === 'todo' && !isOpen(t)],
  ['Done', (t) => t.status === 'done' || t.status === 'dropped'],
]

/** How it is going with a task, after its owner's name. */
function going(t: BoardTask, waits: string): string {
  const since = t.began || t.ts
  switch (t.status) {
    case 'doing':
      return ` for ${clock(Date.now() - (t.began || t.updated) * 1000)}`
    case 'blocked':
      return ', blocked'
    case 'done':
      return `, in ${clock((t.updated - since) * 1000)}`
    case 'dropped':
      return ''
    default:
      return waits ? `, ${waits}` : ', waiting'
  }
}

export interface Changing {
  team: BoardAgent[]
  /** Answers whether it is on the list. */
  add(to: string, title: string, detail: string): Promise<boolean>
  set(id: number, status: 'open' | 'dropped'): void
}

function NewTask({ team, add, onClose }: Pick<Changing, 'team' | 'add'> & { onClose(): void }) {
  const [title, setTitle] = useState('')
  const [detail, setDetail] = useState('')
  const [to, setTo] = useState('')
  const first = useRef<HTMLInputElement>(null)
  useEffect(() => first.current?.focus(), [])
  const put = () => {
    if (title.trim()) void add(to, title.trim(), detail.trim()).then((ok) => ok && onClose())
  }
  return (
    <form className="task-new" onSubmit={(e) => (e.preventDefault(), put())} onKeyDown={(e) => e.key === 'Escape' && (e.stopPropagation(), onClose())}>
      <input ref={first} className="input" value={title} maxLength={160} placeholder="What is to be done" aria-label="The task" onChange={(e) => setTitle(e.target.value)} />
      <textarea className="input" rows={3} value={detail} placeholder="Anything they need to know: file names, how to check it" aria-label="Details" onChange={(e) => setDetail(e.target.value)} />
      <div className="task-new-end">
        <PickButton title="Who does it" down value={to} onChange={setTo} options={[['', 'Whoever is free', 'It stays open until somebody takes it'], ...team.map((a) => [a.name, a.called, a.role === 'coordinator' ? 'coordinates the team' : a.model] as [string, string, string])]} />
        <span className="grow" />
        <button type="button" className="btn small" onClick={onClose}>Cancel</button>
        <button className="btn small yes" disabled={!title.trim()}>Add</button>
      </div>
    </form>
  )
}

export function Tasks({ tasks, names, who, change }: { tasks: BoardTask[]; names: string[]; who: Naming; change?: Changing }) {
  const [adding, setAdding] = useState(false)
  // The clocks on what's under way.
  const [, tick] = useState(0)
  const running = tasks.some((t) => t.status === 'doing')
  useEffect(() => {
    if (!running) return
    const t = setInterval(() => tick((n) => n + 1), 1000)
    return () => clearInterval(t)
  }, [running])
  const wanted = tasks.filter((t) => t.status !== 'dropped')
  const done = wanted.filter((t) => t.status === 'done').length
  return (
    <section className="board-pane tasks-pane" aria-label="The team's tasks">
      <header>
        <IconList size={14} /> <b>Tasks</b>{wanted.length > 0 && <><Progress done={done} all={wanted.length} /><em>{done}/{wanted.length}</em></>}
        {change && <><span className="grow" /><button className="icon-btn tiny" title="Add a task" aria-label="Add a task" aria-expanded={adding} onClick={() => setAdding(!adding)}><IconPlus size={13} /></button></>}
      </header>
      <div className="pane-scroll">
        {change && adding && <NewTask team={change.team} add={change.add} onClose={() => setAdding(false)} />}
        {!tasks.length && !adding && <p className="none"><b>No tasks yet</b>When the coordinator splits up the work, each piece shows here with who has it, or as open for whoever is free first.</p>}
        {GROUPS.map(([name, among]) => {
          const list = tasks.filter(among).sort((a, b) => (name === 'Done' ? Number(a.status === 'dropped') - Number(b.status === 'dropped') || b.updated - a.updated : a.id - b.id))
          return list.length > 0 && (
            <div key={name}>
              <div className="label">{name}</div>
              {list.map((t) => {
                const waits = waitsFor(t, tasks)
                const over = t.status === 'done' || t.status === 'dropped'
                return (
                  <details key={t.id} className={`board-task ${t.status}${isOpen(t) ? ' open-task' : ''} ${t.owner ? whoClass(names, t.owner) : ''}`}>
                    <summary>
                      <Mark status={isOpen(t) ? 'open' : t.status} />
                      <span>{t.title}<small>{isOpen(t) ? `for whoever is free${waits && ` ${waits}`}` : t.status === 'dropped' ? 'not needed any more' : <><b>{who(t.owner)}</b>{going(t, waits)}</>}</small></span>
                    </summary>
                    <div className="task-more">
                      {t.note && <p><b>{t.status === 'blocked' ? 'What’s in the way: ' : 'Its note: '}</b>{t.note}</p>}
                      {t.detail && <Markdown text={t.detail} />}
                      {!!t.files?.length && <p>Changes {t.files.map((f, i) => <span key={f}>{i ? ', ' : ''}<code>{f}</code></span>)}</p>}
                      <small>#{t.id}, given by {who(t.by)} {ago(t.ts * 1000)}{t.after?.length ? `, after ${t.after.map((n) => `#${n}`).join(' and ')}` : ''}</small>
                      {change && !over && (
                        <span className="task-do">
                          {t.owner && <button className="btn small" title="Whoever has it stops, and whoever is free can take it" onClick={() => change.set(t.id, 'open')}>Put back on the list</button>}
                          <button className="btn small" title="Take it off the list. Whoever has it stops." onClick={() => change.set(t.id, 'dropped')}>Not needed</button>
                        </span>
                      )}
                    </div>
                  </details>
                )
              })}
            </div>
          )
        })}
      </div>
    </section>
  )
}
