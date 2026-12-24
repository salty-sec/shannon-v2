// One conversation: its header (what and where, and how full the context is), the transcript, and the message box with
// the model at work above it.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { Repo } from '../api'
import { basename, clock, shortPath } from '../format'
import { branchName } from '../repo'
import { machineName, settings } from '../settings'
import { doing, needsYou, todosOf, type Conversation } from '../state'
import { openPanel, ui } from '../ui'
import { Composer, type Picture } from './Composer'
import { CompanionStage } from './Crew'
import { MODES } from './Home'
import { Ring, ofMax } from './Gauge'
import { IconApprove, IconBranch, IconComputer, IconFolder, IconGauge, IconMore, IconPanelRight, IconSpark } from './icons'
import { PickButton, PopupMenu } from './Menu'
import { NotRunning } from './Servers'
import { TaskStrip } from './Tasks'
import { Transcript, type Answers } from './Transcript'

export interface SessionMeta {
  id: string
  title: string
  cwd: string
  profile: string
  host: string
  mode: string
  /** Its Betty runs. One opened from the saved ones starts when something is sent. */
  live: boolean
  /** Betty's name for it, once it has one. */
  saved?: string
  /** It has a git worktree of its own. */
  worktree?: boolean
  /** The model sees pictures. */
  sees?: boolean
}

export function Clock({ since }: { since: number }) {
  const [, tick] = useState(0)
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 1000)
    return () => clearInterval(t)
  }, [])
  return <time>{clock(Date.now() - since)}</time>
}

export function SessionView({ meta, c, max, repo, answers, draft, onSend, onCommand, onStop, onEnd }: {
  meta: SessionMeta
  c: Conversation
  /** The model's context window. */
  max: number
  /** The git repository it works in, once that is known. */
  repo: Repo | undefined
  answers: Answers
  /** Words to put in the message box, such as a request that was taken back. */
  draft?: { text: string }
  onSend: (text: string, pictures: Picture[]) => void
  onCommand: (text: string) => void
  onStop: () => void
  onEnd: () => void
}) {
  const conf = settings.use()
  const panel = ui.panel.use()
  const tab = ui.tab.use()
  const todos = useMemo(() => todosOf(c.items), [c.items])
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const dock = useRef<HTMLDivElement>(null)
  const [foot, setFoot] = useState(150)
  // The conversation scrolls under the message box, and ends above it however tall it gets.
  useLayoutEffect(() => {
    const d = dock.current
    if (!d) return
    const o = new ResizeObserver(() => setFoot(d.offsetHeight + 12))
    o.observe(d)
    return () => o.disconnect()
  }, [])
  const waiting = needsYou(c)
  const requests = c.items.filter((it) => it.kind === 'user')
  const own = c.info?.worktree
  const mood = waiting ? 'waiting' : 'busy'
  const starting = meta.live && !c.info && !c.ended
  return (
    <main className={`main pane session${c.busy ? (waiting ? ' waits' : ' works') : ''}`}>
      <header className="bar">
        <h2 title={meta.title}>{meta.title}</h2>
        <span className="place" title={`${machineName(meta.host)}: ${c.info?.cwd || meta.cwd}`}>
          <IconComputer size={13} /> {machineName(meta.host)} <IconFolder size={13} /> {basename(shortPath(own ? own.of : c.info?.cwd || meta.cwd))}
        </span>
        {(own || repo?.state?.branch) && (
          <button className={`branch${own ? ' own' : ''}`} onClick={() => openPanel('changes')}
            title={own ? `It works in a worktree of its own, on the branch ${own.branch}. Your folder stays as it is until you bring the work in.` : `It works in your folder, on the branch ${repo!.state!.branch}`}>
            <IconBranch size={13} /> <span>{own ? branchName(own.branch) : repo!.state!.branch}</span>
            {!!repo?.state?.files.length && <em>{repo.state.files.length}</em>}
          </button>
        )}
        <span className="grow" />
        {(c.readTps || c.writeTps) && (
          <span className="speeds" title="How fast the model read and wrote in its last call, in tokens a second">
            {c.readTps ? <span>{Math.round(c.readTps).toLocaleString()} read</span> : null}
            {c.writeTps ? <span>{Math.round(c.writeTps)} write</span> : null}
          </span>
        )}
        <button className="context-pill" onClick={() => openPanel('context')}><Ring used={c.used} max={max} /> {ofMax(c.used, max)}</button>
        <button className="icon-btn" aria-label="More" title="More" onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect()
          setMenu({ x: r.right - 220, y: r.bottom + 6 })
        }}><IconMore /></button>
        <button className={`icon-btn${panel ? ' on' : ''}`} aria-label="Side panel" title={`${panel ? 'Hide' : 'Show'} the side panel (Ctrl+\\)`} onClick={() => ui.panel.set(!panel)}><IconPanelRight /></button>
      </header>
      {menu && (
        <PopupMenu x={menu.x} y={menu.y} onClose={() => setMenu(null)}
          entries={[
            { label: 'Compact the conversation', hint: 'A summary takes its place, to free the context', disabled: !meta.live || c.busy || !c.items.length, onSelect: () => onCommand('/compact') },
            { label: 'Undo the last request…', hint: 'What it did to the files is put back too', disabled: !answers.back || !requests.length, onSelect: () => answers.back!(requests[requests.length - 1].id) },
            'separator',
            { label: meta.live ? 'End conversation' : 'Close', hint: 'It stays saved', onSelect: onEnd },
          ]} />
      )}
      <Transcript c={c} answers={answers} foot={foot}
        empty={<div className="ready">{starting ? <><i className="spin" /> Starting {meta.profile}…</> : 'Ready when you are.'}</div>} />
      <div className="dock" ref={dock}>
        {c.busy && (
          <div className={`status ${mood}`}>
            {conf.companion !== 'none' && <CompanionStage who={conf.companion} mood={mood} />}
            <span>{doing(c)}</span> <Clock since={c.since} />
          </div>
        )}
        {todos.length > 0 && !(panel && tab === 'tasks') && (c.busy || todos.some((t) => t.status !== 'done')) && <TaskStrip todos={todos} />}
        {!c.busy && <NotRunning host={meta.host} profile={meta.profile} />}
        <Composer busy={c.busy} sees={meta.sees} autoFocus draft={draft} onSend={onSend} onCommand={meta.live ? onCommand : undefined} onStop={onStop}
          placeholder={c.busy ? 'Say something for when this turn ends' : meta.live && !c.ended ? 'What next? Type / for commands' : 'Carry this conversation on'}
          tools={
            <>
              <PickButton title="What it may do without asking" icon={<IconApprove size={14} />} value={c.mode} options={MODES} onChange={(m) => onCommand(`/mode ${m}`)} />
              {c.info && c.info.efforts.length > 0 && (
                <PickButton title="How hard it thinks" icon={<IconGauge size={14} />} value={c.effort || c.info.efforts[0]} onChange={(e) => onCommand(`/effort ${e}`)}
                  options={c.info.efforts.map((e) => [e, e[0].toUpperCase() + e.slice(1) + ' effort'] as [string, string])} />
              )}
              <span className="pick fixed" title={c.info?.tools.length ? `${c.info.tools.length} tools; its opening prompt is about ${c.info.opening.toLocaleString()} tokens` : 'The model'}><IconSpark size={14} /> <span className="pick-label">{c.info?.model || meta.profile}</span></span>
            </>
          } />
      </div>
    </main>
  )
}
