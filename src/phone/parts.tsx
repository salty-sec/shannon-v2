// The small pieces the phone's screens share: icons, the top bar, words for times and sizes.
import { useEffect, useState, type ReactNode } from 'react'

// Line icons in a 16-unit box, from the Quiet design.
const ICONS = {
  back: 'M10 3 5 8l5 5',
  chevron: 'M6 3.5 10.5 8 6 12.5',
  plus: 'M8 3v10M3 8h10',
  check: 'M3 8.5 6.5 12 13 4.5',
  folder: 'M2 4.5a1 1 0 0 1 1-1h3.5l1.5 1.5h5a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z',
  term: 'M2.5 3h11a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM4.5 6.5 6.5 8l-2 1.5M8 10h3.5',
  file: 'M4 1.5h5L12.5 5v9a.5.5 0 0 1-.5.5H4a.5.5 0 0 1-.5-.5V2a.5.5 0 0 1 .5-.5zM9 1.5V5h3.5',
  edit: 'M10.5 2.5l3 3L6 13H3v-3zM9 4l3 3',
  up: 'M8 13V3M4 7l4-4 4 4',
  down: 'M8 2.5v8M4.5 7.5 8 11l3.5-3.5M3 13.5h10',
  share: 'M8 10V2M5 4.5 8 1.5l3 3M4 7H3v7h10V7h-1',
  layers: 'M8 2 14 5 8 8 2 5zM2 8l6 3 6-3M2 11l6 3 6-3',
  chat: 'M2.5 3h11v7.5h-6L4.5 13v-2.5h-2z',
  net: 'M8 3.5a1.5 1.5 0 1 0 0-.01M3 12a1.5 1.5 0 1 0 0-.01M13 12a1.5 1.5 0 1 0 0-.01M8 5v3M8 8l-4 3M8 8l4 3',
  gear: 'M8 10.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5zM8 1v2M8 13v2M1 8h2M13 8h2M3 3l1.5 1.5M11.5 11.5 13 13M3 13l1.5-1.5M11.5 4.5 13 3',
  stop: 'M4.5 4.5h7v7h-7z',
  eye: 'M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8zM8 10a2 2 0 1 0 0-4 2 2 0 0 0 0 4z',
  gauge: 'M2.5 12a6 6 0 1 1 11 0M8 9.5 11 6',
  question: 'M6 6a2 2 0 1 1 2.8 1.8c-.6.3-.8.7-.8 1.4M8 11.8h.01M8 14.5a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13z',
  monitor: 'M2 3h12v8H2zM6 14h4',
}

export function Icon({ name, size = 18 }: { name: keyof typeof ICONS; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
      <path d={ICONS[name]} />
    </svg>
  )
}

export function Mark({ size = 28 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 18 18" aria-hidden="true" className="mark">
      <circle cx="9" cy="9" r="9" />
      <path d="M3 9 Q6 3 9 9 T15 9" />
    </svg>
  )
}

export const go = (route: string) => (location.hash = route)
/** Move between tabs without leaving a trail for the back gesture. */
export const swap = (route: string) => location.replace(route)

export function Top({ title, sub, back, children }: { title: string; sub?: ReactNode; back?: boolean; children?: ReactNode }) {
  return (
    <header className="top">
      {back && (
        <button className="tap" aria-label="Back" onClick={() => (history.length > 1 ? history.back() : swap('#/'))}>
          <Icon name="back" size={20} />
        </button>
      )}
      <div className="titles">
        <h1>{title}</h1>
        {sub && <div className="sub">{sub}</div>}
      </div>
      {children}
    </header>
  )
}

/**
 * Says, to a screen reader, what has just changed on the screen. `about` is what the words are about, so that the same
 * words about something new are said again.
 *
 * The short wait is needed. While much changes at once, Android's web view (seen in version 133) can leave the last
 * change out of what a screen reader finds, a question and its buttons for example, until something else changes. This
 * is that something else, once the rest has settled. `dev/emulator_tour.py` checks it.
 */
export function Say({ text, about }: { text: string; about?: string | number }) {
  const [said, setSaid] = useState('')
  useEffect(() => {
    if ('SW'.includes((window as any).V)) setSaid('')
    const t = setTimeout(() => setSaid((before) => (before === text && text ? text + '\u00a0' : text)), 700)
    return () => clearTimeout(t)
  }, [text, about])
  return (
    <div className="aloud" role="status">
      {said}
    </div>
  )
}

export function Empty({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="empty">
      <h2>{title}</h2>
      {children}
    </div>
  )
}

export function Switch({ on, label, hint, onChange }: { on: boolean; label: string; hint: string; onChange: (on: boolean) => void }) {
  return (
    <button className="switch" role="switch" aria-checked={on} onClick={() => onChange(!on)}>
      <span className="grow">
        <span className="label">{label}</span>
        <span className="hint">{hint}</span>
      </span>
      <span className="track" aria-hidden="true" />
    </button>
  )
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

export const duration = (s: number) => (s < 60 ? `${Math.round(s)} s` : `${Math.floor(s / 60)} min ${Math.round(s % 60)} s`)

export const plural = (n: number, one: string, many = one + 's') => `${n} ${n === 1 ? one : many}`

export const base = (p: string) => p.replace(/\/+$/, '').split('/').pop() || p
