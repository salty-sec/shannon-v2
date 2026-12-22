// A small menu that opens where you right-click (or by a button), a button that opens a menu of choices, and a
// confirmation box for what can't be undone from inside Shannon. They close on Escape or a click elsewhere.
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { IconCheck, IconChevron } from './icons'

/** checked: one of a set of choices, ticked if it's the one in force. hint: a line under it on what it means. */
export type MenuEntry = { label: string; onSelect(): void; danger?: boolean; disabled?: boolean; checked?: boolean; hint?: string } | 'separator'

/** above: the menu opens upward, its bottom edge at y (from a button low in the window). */
export function PopupMenu({ x, y, entries, above = false, onClose }: { x: number; y: number; entries: MenuEntry[]; above?: boolean; onClose(): void }) {
  const box = useRef<HTMLDivElement>(null)
  const [at, setAt] = useState({ x, y })

  // Keep it inside the window.
  useLayoutEffect(() => {
    const r = box.current?.getBoundingClientRect()
    if (r) setAt({ x: Math.max(8, Math.min(x, window.innerWidth - r.width - 8)), y: Math.max(8, Math.min(above ? y - r.height : y, window.innerHeight - r.height - 8)) })
  }, [x, y, above])

  useEffect(() => {
    // The choice in force, in a menu of choices; else the first entry.
    ;(box.current?.querySelector<HTMLButtonElement>('button[aria-checked="true"]') ?? box.current?.querySelector<HTMLButtonElement>('button:not(:disabled)'))?.focus()
    const outside = (e: Event) => {
      if (!box.current?.contains(e.target as Node)) onClose()
    }
    const keys = (e: KeyboardEvent) => {
      if (e.key === 'Escape') return onClose()
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
      e.preventDefault()
      const buttons = [...(box.current?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [])]
      const i = buttons.indexOf(document.activeElement as HTMLButtonElement)
      buttons[(i + (e.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length]?.focus()
    }
    window.addEventListener('pointerdown', outside, true)
    window.addEventListener('keydown', keys)
    window.addEventListener('blur', onClose)
    window.addEventListener('resize', onClose)
    return () => {
      window.removeEventListener('pointerdown', outside, true)
      window.removeEventListener('keydown', keys)
      window.removeEventListener('blur', onClose)
      window.removeEventListener('resize', onClose)
    }
  }, [onClose])

  // At the top of the page, whatever it was opened from: a box that is a container for its own layout (the message
  // box) would otherwise place and clip a menu inside itself.
  return createPortal(
    <div ref={box} className={`popup-menu${above ? ' above' : ''}`} role="menu" style={{ left: at.x, top: at.y }} onContextMenu={(e) => e.preventDefault()}>
      {entries.map((entry, i) =>
        entry === 'separator' ? (
          <div key={i} className="menu-sep" role="separator" />
        ) : (
          <button key={i} role={entry.checked === undefined ? 'menuitem' : 'menuitemradio'} aria-checked={entry.checked}
            className={entry.danger ? 'danger' : undefined} disabled={entry.disabled}
            onClick={() => {
              onClose()
              entry.onSelect()
            }}>
            {entry.checked !== undefined && <span className="menu-tick">{entry.checked && <IconCheck size={13} />}</span>}
            {entry.hint ? <span className="menu-label">{entry.label}<span className="menu-hint">{entry.hint}</span></span> : entry.label}
          </button>
        ),
      )}
    </div>,
    document.body,
  )
}

/**
 * A button that shows one of a few choices and opens a menu of them (upward: it lives at the bottom of the window,
 * in the message box). In place of a system drop-down, so it looks and behaves like the rest of Shannon.
 */
export function PickButton<T extends string>({ value, options, icon, title, down, onChange }: {
  value: T
  /** Each choice: its value, its name, and a line on what it means. */
  options: [T, string, string?][]
  icon?: React.ReactNode
  title: string
  /** Opens downward, for a button near the top. */
  down?: boolean
  onChange(value: T): void
}) {
  const button = useRef<HTMLButtonElement>(null)
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const current = options.find(([v]) => v === value) ?? options[0]
  if (!current) return null
  return (
    <>
      <button ref={button} className="pick" title={title} aria-haspopup="menu" aria-expanded={!!menu}
        onClick={() => {
          const r = button.current!.getBoundingClientRect()
          setMenu((open) => (open ? null : { x: r.left, y: down ? r.bottom + 6 : r.top - 6 }))
        }}>
        {icon} <span className="pick-label">{current[1]}</span> <IconChevron size={12} className="chev" />
      </button>
      {menu && (
        <PopupMenu x={menu.x} y={menu.y} above={!down} onClose={() => setMenu(null)}
          entries={options.map(([v, label, hint]) => ({ label, hint, checked: v === value, onSelect: () => onChange(v) }))} />
      )}
    </>
  )
}

export function Confirm({ title, body, action, danger = true, other, onConfirm, onCancel }: {
  title: string
  body: React.ReactNode
  action: string
  /** It ends or removes something. */
  danger?: boolean
  /** Another way to go on. */
  other?: { label: string; onSelect(): void }
  onConfirm(): void
  onCancel(): void
}) {
  useEffect(() => {
    const keys = (e: KeyboardEvent) => e.key === 'Escape' && onCancel()
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [onCancel])
  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && onCancel()}>
      <div className="modal" role="alertdialog" aria-modal="true" aria-label={title}>
        <h3>{title}</h3>
        <div className="modal-body">{body}</div>
        <div className="modal-actions">
          <button className="btn" autoFocus onClick={onCancel}>Cancel</button>
          {other && <button className="btn" onClick={other.onSelect}>{other.label}</button>}
          <button className={`btn ${danger ? 'danger' : 'yes'}`} onClick={onConfirm}>{action}</button>
        </div>
      </div>
    </div>
  )
}
