// The swarm on a phone: how each agent is doing, the board they talk on, and writing to them.
import { useLayoutEffect, useRef, useState } from 'react'
import type { BoardAgent, BoardMessage } from '../api'
import { kTokens } from '../format'
import type { Conversation } from '../state'
import { home } from './link'
import { Empty, Icon, Top, ago, go, plural } from './parts'
import { Composer } from './Session'
import { Talk } from './Talk'
import type { Known } from './useHome'

const SAID: Record<string, string> = { starting: 'Starting', idle: 'Idle', working: 'Working', stalled: 'Stalled', down: 'Down', error: 'No model server', stopped: 'Stopped' }

function Agent({ a }: { a: BoardAgent }) {
  const share = a.context_max ? Math.min(100, (100 * a.context_used) / a.context_max) : 0
  const bad = a.status === 'down' || a.status === 'error'
  return (
    <button className="item agent" onClick={() => go(`/swarm/${encodeURIComponent(a.name)}`)}>
      <span className={'dot ' + ({ working: 'work', stalled: 'you', down: 'bad', error: 'bad' }[a.status as string] ?? '')} aria-hidden="true" />
      <span className="grow">
        <span className="line">
          <span className="name cut">
            {a.name} {a.role === 'coordinator' && <span className="pill">coordinator</span>}
          </span>
          <span className={'small ' + (bad ? 'bad' : a.status === 'stalled' ? 'warn' : a.status === 'working' ? 'accent' : 'faint')}>{SAID[a.status] ?? a.status}</span>
        </span>
        <span className="cut dim">
          {a.model} on {a.machine}
        </span>
        {a.detail && a.status !== 'idle' && <span className="cut faint mono small">{a.detail}</span>}
        <span className="ctx">
          <span className="bar" aria-hidden="true">
            <span className={share >= 80 ? 'warnish' : ''} style={{ width: `${share}%` }} />
          </span>
          <span className="faint small">{a.context_max ? `${kTokens(a.context_used)} of ${kTokens(a.context_max)}` : ''}</span>
        </span>
      </span>
      <Icon name="chevron" size={14} />
    </button>
  )
}

function Post({ m }: { m: BoardMessage }) {
  const [open, setOpen] = useState(false)
  const long = m.text.length > 420
  const kind = m.kind === 'system' ? ' system' : m.kind === 'question' ? ' question' : m.from === 'person' ? ' mine' : m.to === 'person' ? ' to-you' : ''
  const name = (n: string) => (n === 'person' ? 'you' : n === 'all' ? 'everyone' : n)
  return (
    <article className={'post' + kind}>
      <header>
        <b>{m.from === 'person' ? 'You' : m.from}</b> to {name(m.to)}
        <time>{ago(m.ts)}</time>
      </header>
      <p>{long && !open ? m.text.slice(0, 400) + '…' : m.text}</p>
      {long && (
        <button className="link" onClick={() => setOpen(!open)}>
          {open ? 'Show less' : 'Show all'}
        </button>
      )}
    </article>
  )
}

export function SwarmScreen({ known, offline, attempt }: { known: Known; offline: boolean; attempt: (p: Promise<unknown>) => void }) {
  const [view, setView] = useState<'board' | 'agents'>('board')
  const [to, setTo] = useState('')
  const [stopping, setStopping] = useState(false)
  const [starting, setStarting] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  const stick = useRef(true)
  useLayoutEffect(() => {
    const b = box.current
    if (b && stick.current && view === 'board') b.scrollTop = b.scrollHeight
  })
  const { swarm, savedSwarm } = known
  const agents = Object.values(swarm.agents).sort((a, b) => Number(b.role === 'coordinator') - Number(a.role === 'coordinator') || a.name.localeCompare(b.name))
  if (!swarm.running)
    return (
      <>
        <Top title="Swarm" />
        <main className="scroll">
          {known.loaded &&
            (savedSwarm ? (
              <Empty title="No swarm running">
                <p>
                  The last one had {plural(savedSwarm.agents.length, 'agent')}: {savedSwarm.agents.map((a) => a.name).join(', ')}.
                </p>
                <button
                  className="btn primary"
                  disabled={offline || starting}
                  onClick={() => {
                    setStarting(true)
                    attempt(home.swarmStart().finally(() => setStarting(false)))
                  }}
                >
                  {starting ? 'Starting…' : 'Start it again'}
                </button>
                <p className="hint">To change who is in it, set it up in Shannon on your computer.</p>
              </Empty>
            ) : (
              <Empty title="No swarm yet">
                <p>Set one up in Shannon on your computer. After that you can start, follow and steer it from here.</p>
              </Empty>
            ))}
        </main>
      </>
    )
  const lead = agents.find((a) => a.role === 'coordinator')?.name ?? 'all'
  const working = agents.filter((a) => a.status === 'working').length
  return (
    <>
      <Top title="Swarm" sub={working ? `${working} of ${agents.length} working` : `${plural(agents.length, 'agent')}, none working`}>
        {stopping ? (
          <>
            <button className="btn danger" onClick={() => attempt(home.swarmStop())}>
              Stop all
            </button>
            <button className="btn" onClick={() => setStopping(false)}>
              Keep
            </button>
          </>
        ) : (
          <button className="btn" onClick={() => setStopping(true)}>
            Stop
          </button>
        )}
      </Top>
      <div className="segments" role="tablist">
        {(['board', 'agents'] as const).map((v) => (
          <button key={v} role="tab" aria-selected={view === v} onClick={() => setView(v)}>
            {v === 'board' ? 'Board' : 'Agents'}
          </button>
        ))}
      </div>
      <main
        className={'scroll ' + (view === 'board' ? 'board' : 'list')}
        ref={box}
        onScroll={() => {
          const b = box.current!
          stick.current = b.scrollHeight - b.scrollTop - b.clientHeight < 80
        }}
      >
        {view === 'agents' ? agents.map((a) => <Agent key={a.name} a={a} />) : swarm.messages.map((m) => <Post key={m.id} m={m} />)}
        {view === 'board' && swarm.messages.length === 0 && (
          <Empty title="Give them a task">
            <p>{lead} splits it up and hands out the pieces. You can follow every message here.</p>
          </Empty>
        )}
      </main>
      {view === 'board' && (
        <Composer
          placeholder={`Message ${to === 'all' ? 'everyone' : to || lead}`}
          disabled={offline}
          onSend={(text) => {
            stick.current = true
            attempt(home.swarmPost(to || lead, text))
          }}
        >
          <label className="chip">
            To
            <select aria-label="Send to" value={to || lead} onChange={(e) => setTo(e.target.value)}>
              {agents.map((a) => (
                <option key={a.name}>{a.name}</option>
              ))}
              <option value="all">everyone</option>
            </select>
          </label>
        </Composer>
      )}
    </>
  )
}

export function AgentTalk({ name, agent, c }: { name: string; agent?: BoardAgent; c: Conversation | null }) {
  return (
    <>
      <Top title={name} sub={agent && `${agent.model} on ${agent.machine}`} back />
      {c ? <Talk c={c} who={name} answers={{}} empty={<Empty title="Nothing yet"><p>It hasn't started on anything.</p></Empty>} /> : <main className="scroll" aria-busy="true" />}
    </>
  )
}
