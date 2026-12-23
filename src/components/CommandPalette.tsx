// The command palette (Ctrl+K): one box to reach anything by typing: a session, a model, a panel, a palette, an action.
// Arrow keys move, Enter runs, Esc closes. What it lists is up to the caller; this only searches and shows it.
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import type { Palette } from '../settings'
import { score } from '../search'
import { IconSearch } from './icons'

export interface Command {
  id: string
  title: string
  /** The group it sits under when nothing is typed (the caller's order is kept), and a tag beside it when something is. */
  group: string
  /** A few words after the title: a session's age, a model's state. */
  hint?: string
  /** Its shortcut, if it has one. */
  keys?: string[]
  /** Words that should find it that its title doesn't say. */
  keywords?: string
  /** A palette's colours, drawn before the title. */
  swatch?: Palette
  icon?: ReactNode
  /** Ticked: what is in force now (the current theme or palette). */
  current?: boolean
  run(): void
}

export function CommandPalette({ commands, onClose }: { commands: Command[]; onClose(): void }) {
  const [query, setQuery] = useState('')
  const [index, setIndex] = useState(0)
  const list = useRef<HTMLUListElement>(null)

  const shown = useMemo(() => {
    if (!query.trim()) return commands.slice(0, 80)
    return commands
      .map((c, order) => ({ c, s: score(query, c), order }))
      .filter((m) => m.s >= 0)
      .sort((a, b) => b.s - a.s || a.order - b.order)
      .slice(0, 40)
      .map((m) => m.c)
  }, [commands, query])
  const searching = query.trim().length > 0
  const at = Math.min(index, Math.max(0, shown.length - 1))

  useEffect(() => setIndex(0), [query])
  // Keyed on the row, not the list: the list is rebuilt whenever the window renders (a reply streaming in), and
  // following each rebuild would pull the list back while it's being scrolled with the wheel.
  const selected = shown[at]?.id
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
  }, [selected])

  const run = (c: Command | undefined) => {
    if (!c) return
    onClose()
    c.run()
  }
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === 'ArrowDown') (e.preventDefault(), setIndex((at + 1) % Math.max(1, shown.length)))
    else if (e.key === 'ArrowUp') (e.preventDefault(), setIndex((at - 1 + shown.length) % Math.max(1, shown.length)))
    else if (e.key === 'Home') (e.preventDefault(), setIndex(0))
    else if (e.key === 'End') (e.preventDefault(), setIndex(shown.length - 1))
    else if (e.key === 'Enter') (e.preventDefault(), run(shown[at]))
    else if (e.key === 'Escape') (e.preventDefault(), onClose())
  }

  let previous = ''
  return (
    <div className="modal-backdrop cmdk-backdrop" onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="cmdk" role="dialog" aria-modal="true" aria-label="Commands" onKeyDown={onKey}>
        <div className="cmdk-input">
          <IconSearch size={16} />
          <input autoFocus value={query} spellCheck={false} placeholder="Find a conversation, a panel, a palette, a command…"
            role="combobox" aria-expanded="true" aria-controls="cmdk-list" aria-activedescendant={shown[at] ? `cmd-${shown[at].id}` : undefined}
            onChange={(e) => setQuery(e.target.value)} />
          <kbd>Esc</kbd>
        </div>
        <ul className="cmdk-list" id="cmdk-list" role="listbox" ref={list}>
          {shown.length === 0 && <li className="cmdk-none" role="presentation">Nothing matches “{query.trim()}”</li>}
          {shown.map((c, i) => {
            const header = !searching && c.group !== previous
            previous = c.group
            return (
              <li key={c.id} role="presentation" className="cmdk-row">
                {header && <div className="cmdk-group" role="presentation">{c.group}</div>}
                <div id={`cmd-${c.id}`} role="option" aria-selected={i === at} className={`cmdk-item${i === at ? ' on' : ''}`}
                  onPointerMove={() => i !== at && setIndex(i)} onClick={() => run(c)}>
                  {c.swatch ? (
                    <span className="cmd-swatch" data-swatch={c.swatch}><i /><i /></span>
                  ) : (
                    <span className="cmd-icon">{c.icon}</span>
                  )}
                  <span className="cmdk-title">{c.title}{c.current && <span className="cmdk-now">in use</span>}</span>
                  {c.hint && <span className="cmdk-hint">{c.hint}</span>}
                  {searching && <span className="cmdk-tag">{c.group}</span>}
                  {c.keys && <span className="cmdk-keys">{c.keys.map((k, n) => <kbd key={n}>{k}</kbd>)}</span>}
                </div>
              </li>
            )
          })}
        </ul>
        <div className="cmdk-foot">
          <span><kbd>↑</kbd><kbd>↓</kbd> move</span>
          <span><kbd>Enter</kbd> run</span>
          <span><kbd>Esc</kbd> close</span>
        </div>
      </div>
    </div>
  )
}
