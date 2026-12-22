// The model's to-do list: pinned over the message box while it works through it, and in full in the side panel.
import { useState } from 'react'
import type { Todo } from '../state'
import { IconCheck, IconChevron } from './icons'

export const Mark = ({ status }: { status: string }) => (
  <span className={`mark ${status}`} aria-label={status.replace('_', ' ')}>
    {status === 'done' ? <IconCheck size={11} strokeWidth={2.4} /> : status === 'in_progress' || status === 'doing' ? <i /> : status === 'blocked' ? '!' : null}
  </span>
)

export function TaskList({ todos }: { todos: Todo[] }) {
  return (
    <ol className="tasks">
      {todos.map((t, i) => (
        <li key={i} className={t.status}><Mark status={t.status} /> <span>{t.text}</span></li>
      ))}
    </ol>
  )
}

export function Progress({ done, all }: { done: number; all: number }) {
  return <span className="bar-thin" role="progressbar" aria-valuenow={done} aria-valuemax={all}><i style={{ width: `${all ? (done / all) * 100 : 0}%` }} /></span>
}

/** One line over the message box: how far along, and what's under way. A click shows the list. */
export function TaskStrip({ todos }: { todos: Todo[] }) {
  const [open, setOpen] = useState(false)
  const done = todos.filter((t) => t.status === 'done').length
  const now = todos.find((t) => t.status === 'in_progress') ?? todos.find((t) => t.status === 'pending')
  return (
    <section className={`task-strip${open ? ' open' : ''}`} aria-label="Tasks">
      <button onClick={() => setOpen(!open)} aria-expanded={open}>
        <Progress done={done} all={todos.length} />
        <b>{done} of {todos.length}</b>
        <span>{now ? now.text : 'All done'}</span>
        <IconChevron size={12} className="chev" />
      </button>
      {open && <TaskList todos={todos} />}
    </section>
  )
}
