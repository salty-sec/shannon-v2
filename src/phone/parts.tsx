// The small pieces the phone's screens share: the bar at the top, sheets that come up from the bottom, choices, and
// words for times and sizes. Icons, dots, rings and buttons are the desktop's.
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { clock } from '../format'
import { IconCheck, IconChevron } from '../components/icons'
import { feel } from './look'

export const go = (route: string) => (location.hash = route)
/** Move between tabs without leaving a trail for the back gesture. */
export const swap = (route: string) => location.replace(route)
const back = () => (history.length > 1 ? history.back() : swap('#/'))

export function Bar({ title, sub, up, children }: { title: ReactNode; sub?: ReactNode; up?: boolean; children?: ReactNode }) {
  return (
    <header className={`bar${up ? ' up' : ''}`}>
      {up && (
        <button className="icon-btn" aria-label="Back" onClick={back}>
          <IconChevron size={22} className="flip" />
        </button>
      )}
      <div className="bar-words">
        <h2>{title}</h2>
        {sub && <small>{sub}</small>}
      </div>
      {children}
    </header>
  )
}

/**
 * A sheet over the screen, from the bottom. Whoever opens it takes a step in the history first (`step`), which Android's
 * back gesture takes back; that closes it, as does a tap beside it or a drag down.
 */
export function Sheet({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const [leaving, setLeaving] = useState(false)
  const done = useRef(onClose)
  done.current = onClose
  const from = useRef<number | null>(null)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const popped = () => setLeaving(true)
    addEventListener('popstate', popped)
    return () => removeEventListener('popstate', popped)
  }, [])
  useEffect(() => {
    if (!leaving) return
    const t = setTimeout(() => done.current(), 190)
    return () => clearTimeout(t)
  }, [leaving])
  const drag = (y: number) => {
    if (from.current !== null && box.current) box.current.style.translate = `0 ${Math.max(0, y - from.current)}px`
  }
  return createPortal(
    <div className={`sheet-back${leaving ? ' leaving' : ''}`} onClick={(e) => e.target === e.currentTarget && history.back()}>
      <div className="sheet" role="dialog" aria-modal="true" aria-label={title} ref={box}>
        <header
          onPointerDown={(e) => {
            from.current = e.clientY
            e.currentTarget.setPointerCapture(e.pointerId)
          }}
          onPointerMove={(e) => drag(e.clientY)}
          onPointerUp={(e) => {
            const far = e.clientY - (from.current ?? e.clientY)
            from.current = null
            if (far > 70) history.back()
            else if (box.current) box.current.style.translate = ''
          }}
          onPointerCancel={() => (from.current = null)}
        >
          <i />
          <h2>{title}</h2>
        </header>
        <div className="sheet-in">{children}</div>
      </div>
    </div>,
    document.querySelector('.app') ?? document.body,
  )
}

const step = () => history.pushState({ sheet: true }, '')

export type Option = [value: string, label: string, hint?: string]

export function Options({ value, options, onPick }: { value: string; options: Option[]; onPick: (v: string) => void }) {
  return (
    <div className="options" role="radiogroup">
      {options.map(([v, label, hint]) => (
        <button key={v} role="radio" aria-checked={v === value} onClick={() => (feel(), onPick(v))}>
          <span className="grow">
            {label}
            {hint && <small>{hint}</small>}
          </span>
          {v === value && <IconCheck size={18} />}
        </button>
      ))}
    </div>
  )
}

/** A choice under the message box, which opens a sheet with the others. */
export function Choice({ icon, title, value, options, onChange, more }: { icon?: ReactNode; title: string; value: string; options: Option[]; onChange: (v: string) => void; more?: (close: () => void) => ReactNode }) {
  const [open, setOpen] = useState(false)
  const close = useCallback(() => history.back(), [])
  return (
    <>
      <button className="pick" aria-label={`${title}: ${options.find(([v]) => v === value)?.[1] ?? value}`} onClick={() => (feel(), step(), setOpen(true))}>
        {icon}
        <span className="pick-label">{options.find(([v]) => v === value)?.[1] ?? value}</span>
        <IconChevron size={12} className="chev" />
      </button>
      {open && (
        <Sheet title={title} onClose={() => setOpen(false)}>
          <Options value={value} options={options} onPick={(v) => (onChange(v), close())} />
          {more?.(close)}
        </Sheet>
      )}
    </>
  )
}

export function Segmented<T extends string>({ value, options, label, onChange }: { value: T; options: [T, ReactNode][]; label: string; onChange: (v: T) => void }) {
  const at = Math.max(0, options.findIndex(([v]) => v === value))
  return (
    <div className="segmented" role="tablist" aria-label={label} style={{ '--n': options.length, '--at': at } as React.CSSProperties}>
      {options.map(([v, name]) => (
        <button key={v} role="tab" aria-selected={v === value} onClick={() => (feel(), onChange(v))}>
          {name}
        </button>
      ))}
    </div>
  )
}

export function Switch({ on, label, hint, onChange }: { on: boolean; label: string; hint?: string; onChange: (on: boolean) => void }) {
  return (
    <button className="set-row" role="switch" aria-checked={on} onClick={() => (feel(), onChange(!on))}>
      <span className="grow">
        <b>{label}</b>
        {hint && <small>{hint}</small>}
      </span>
      <span className="switch" aria-hidden="true" aria-checked={on}>
        <i />
      </span>
    </button>
  )
}

/**
 * Says, to a screen reader, what has just changed on the screen. `about` is what the words are about, so that the same
 * words about something new are said again. It waits until the change can be found on the screen (see findable.ts).
 */
export function Say({ text, about }: { text: string; about?: string | number }) {
  const [said, setSaid] = useState('')
  useEffect(() => {
    const t = setTimeout(() => setSaid((before) => (before === text && text ? text + '\u00a0' : text)), 900)
    return () => clearTimeout(t)
  }, [text, about])
  return (
    <div className="aloud" role="status">
      {said}
    </div>
  )
}

/** How long something has been going on. */
export function Clock({ since }: { since: number }) {
  const [, tick] = useState(0)
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 1000)
    return () => clearInterval(t)
  }, [])
  return <time>{clock(Date.now() - since)}</time>
}

/** now, 5m, 3h, 2d */
export function ago(ts: number): string {
  const s = Date.now() / 1000 - ts
  if (s < 60) return 'now'
  if (s < 3600) return `${Math.floor(s / 60)}m`
  if (s < 86400) return `${Math.floor(s / 3600)}h`
  return `${Math.floor(s / 86400)}d`
}

export function bytes(n: number): string {
  if (n < 1000) return `${n} B`
  if (n < 1e6) return `${(n / 1e3).toFixed(n < 1e4 ? 1 : 0)} KB`
  return `${(n / 1e6).toFixed(1)} MB`
}
