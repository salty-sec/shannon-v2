// The sidebar: a new conversation, the swarm, the conversations that are running, and the ones Betty has saved, by day.
import { useEffect, useMemo, useRef, useState } from 'react'
import type { Saved } from '../api'
import { ago, plural, shortPath, titleOf } from '../format'
import { machineName } from '../settings'
import { needsYou, type Conversation } from '../state'
import { openSettings, ui } from '../ui'
import { IconBranch, IconCommand, IconGear, IconHome, IconKeyboard, IconMore, IconPlus, IconSearch, IconSwarm } from './icons'
import { PopupMenu, type MenuEntry } from './Menu'
import type { SessionMeta } from './SessionView'
import type { SwarmView } from '../team'

export interface SavedHere extends Saved {
  host: string
}

function day(ms: number): string {
  const d = new Date(ms)
  const today = new Date()
  const days = Math.round((new Date(today.toDateString()).getTime() - new Date(d.toDateString()).getTime()) / 86_400_000)
  return days <= 0 ? 'Today' : days === 1 ? 'Yesterday' : days < 7 ? 'This week' : days < 31 ? 'This month' : 'Earlier'
}

export function Sidebar({
  active,
  sessions,
  saved,
  convs,
  swarm,
  onOpen,
  onOpenSaved,
  onRename,
  onEnd,
}: {
  active: string
  sessions: SessionMeta[]
  saved: SavedHere[]
  convs: Record<string, Conversation>
  swarm: SwarmView
  onOpen: (id: string) => void
  onOpenSaved: (s: SavedHere) => void
  onRename: (id: string, title: string) => void
  onEnd: (id: string) => void
}) {
  const [query, setQuery] = useState('')
  const [menu, setMenu] = useState<{ x: number; y: number; id: string } | null>(null)
  const [naming, setNaming] = useState<string | null>(null)
  const [, tick] = useState(0)
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 30_000)
    return () => clearInterval(t)
  }, [])

  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  const hit = (text: string) => words.every((w) => text.toLowerCase().includes(w))
  const open = sessions.filter((s) => hit(`${s.title} ${s.cwd} ${machineName(s.host)}`))
  const days = useMemo(() => {
    const shown = new Set(sessions.map((s) => s.saved).filter(Boolean))
    const groups = new Map<string, SavedHere[]>()
    for (const s of saved) {
      if (shown.has(s.id) || !words.every((w) => `${s.first} ${s.cwd} ${s.model}`.toLowerCase().includes(w))) continue
      const d = day(s.changed * 1000)
      groups.set(d, [...(groups.get(d) ?? []), s])
    }
    return [...groups]
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [saved, sessions, query])

  const agents = Object.values(swarm.agents)
  const working = agents.filter((a) => a.status === 'working').length
  const trouble = agents.filter((a) => ['down', 'error', 'stalled'].includes(a.status)).length
  const chosen = menu && sessions.find((s) => s.id === menu.id)
  const entries: MenuEntry[] = chosen
    ? [
        { label: 'Rename', onSelect: () => setNaming(chosen.id) },
        ...(chosen.live ? [{ label: 'End conversation', hint: 'It stays saved, and can be carried on', onSelect: () => onEnd(chosen.id) }] : [{ label: 'Close', onSelect: () => onEnd(chosen.id) }]),
      ]
    : []

  return (
    <aside className="sidebar pane" aria-label="Conversations">
      <nav className="side-nav">
        <button className={`side-item${active === 'home' ? ' on' : ''}`} onClick={() => onOpen('home')}>
          <IconHome /> <span className="side-text">Home</span>
          <span className="side-end quiet"><IconPlus size={13} /> <kbd>Ctrl N</kbd></span>
        </button>
        <button className={`side-item${active === 'swarm' ? ' on' : ''}`} onClick={() => onOpen('swarm')}>
          <IconSwarm /> <span className="side-text">Swarm</span>
          {swarm.running && (
            <span className="side-end" title={agents.map((a) => `${a.name}: ${a.status}`).join('\n')}>
              {agents.map((a) => <i key={a.name} className={`dot ${a.status}`} />)}
              <em className={trouble ? 'bad' : ''}>{trouble ? `${trouble} down` : working ? `${working} working` : 'idle'}</em>
            </span>
          )}
        </button>
      </nav>
      <label className="side-search">
        <IconSearch size={13} />
        <input value={query} placeholder="Filter conversations" aria-label="Filter conversations" onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && setQuery('')} />
      </label>
      <div className="side-list">
        {open.length > 0 && <div className="label">Open</div>}
        {open.map((s) => {
          const c = convs[s.id]
          const needs = needsYou(c)
          return (
            <div key={s.id} className={`side-item two${active === s.id ? ' on' : ''}`} role="button" tabIndex={0} onClick={() => onOpen(s.id)}
              onKeyDown={(e) => e.key === 'Enter' && onOpen(s.id)}
              onDoubleClick={() => setNaming(s.id)}
              onContextMenu={(e) => (e.preventDefault(), setMenu({ x: e.clientX, y: e.clientY, id: s.id }))}>
              <i className={`dot ${needs ? 'stalled' : c?.busy ? 'working' : s.live && !c?.ended ? 'idle' : ''}`} />
              <span className="side-text">
                {naming === s.id ? <Rename title={s.title} onDone={(t) => (setNaming(null), t && onRename(s.id, t))} /> : <b>{s.title}</b>}
                <small className={needs ? 'needs' : ''}>{(c?.info?.worktree || s.worktree) && <IconBranch size={11} className="in-worktree" />}{needs ? 'needs you' : c?.busy ? 'working' : `${machineName(s.host)} · ${shortPath(s.cwd)}`}</small>
              </span>
              <button className="icon-btn tiny" aria-label="More" onClick={(e) => (e.stopPropagation(), setMenu({ x: e.clientX, y: e.clientY, id: s.id }))}><IconMore size={14} /></button>
            </div>
          )
        })}
        {days.map(([d, list]) => (
          <div key={d}>
            <div className="label">{d}</div>
            {list.map((s) => (
              <button key={s.host + s.id} className="side-item two" title={`${s.first.slice(0, 300)}\n\n${s.model}\n${s.cwd}`} onClick={() => onOpenSaved(s)}>
                <span className="side-text">
                  <b>{titleOf(s.first)}</b>
                  <small>{s.worktree && <IconBranch size={11} className="in-worktree" />}{ago(s.changed * 1000)} · {s.host ? `${machineName(s.host)} · ` : ''}{plural(s.requests, 'request')}</small>
                </span>
              </button>
            ))}
          </div>
        ))}
        {!open.length && !days.length && <p className="side-none">{query ? 'Nothing matches.' : 'Conversations show here once you start one.'}</p>}
      </div>
      <footer className="side-foot">
        <button className="side-item" title="Settings (Ctrl+,)" onClick={() => openSettings('look')}><IconGear /> <span className="side-text">Settings</span></button>
        <button className="icon-btn" title="Commands (Ctrl+K)" aria-label="Commands" onClick={() => ui.dialog.set('commands')}><IconCommand /></button>
        <button className="icon-btn" title="Keyboard shortcuts (Ctrl+/)" aria-label="Keyboard shortcuts" onClick={() => ui.dialog.set('shortcuts')}><IconKeyboard /></button>
      </footer>
      {menu && <PopupMenu x={menu.x} y={menu.y} entries={entries} onClose={() => setMenu(null)} />}
    </aside>
  )
}

function Rename({ title, onDone }: { title: string; onDone: (t: string | null) => void }) {
  const [text, setText] = useState(title)
  const box = useRef<HTMLInputElement>(null)
  useEffect(() => box.current?.select(), [])
  return (
    <input ref={box} className="rename" autoFocus value={text} onClick={(e) => e.stopPropagation()} onChange={(e) => setText(e.target.value)} onBlur={() => onDone(text.trim())}
      onKeyDown={(e) => {
        e.stopPropagation()
        if (e.key === 'Enter') onDone(text.trim())
        if (e.key === 'Escape') onDone(null)
      }} />
  )
}
