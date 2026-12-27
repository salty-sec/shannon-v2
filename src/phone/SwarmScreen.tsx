// The swarm on a phone: the team side by side, the wire under them with a light for every message, and the board they
// talk on, which the person can join. Tapping an agent opens its own conversation.
import { useMemo, useState } from 'react'
import type { BoardAgent, BoardTask } from '../api'
import { Buddy } from '../components/Crew'
import { Ring, percent } from '../components/Gauge'
import { IconStop, IconSwarm } from '../components/icons'
import { Tasks } from '../components/SharedTasks'
import { Message, STATUS, Wire } from '../components/Swarm'
import { Transcript } from '../components/Transcript'
import { useFollow } from '../follow'
import { plural } from '../format'
import { settings } from '../settings'
import { doing, type Conversation } from '../state'
import { faceOf, inOrder, naming, unwell } from '../team'
import { Composer } from './Composer'
import { home } from './link'
import { useStill } from './look'
import { Bar, Choice, Clock, Segmented, go } from './parts'
import { Dock } from './Session'
import type { Known } from './useHome'

const moodOf = (a: BoardAgent) => (a.question || a.status === 'stalled' ? 'waiting' : a.status === 'working' ? 'busy' : 'idle')

function Seat({ a, at, task }: { a: BoardAgent; at: number; task?: BoardTask }) {
  return (
    <button className={`agent seat who-${at % 6} ${a.status}${a.question ? ' asks' : ''}`} style={{ '--i': at } as React.CSSProperties} onClick={() => go(`/swarm/${encodeURIComponent(a.name)}`)}>
      <Ring used={a.context_used} max={a.context_max} size={78} width={4}>
        <span className="face"><Buddy who={faceOf(at)} mood={moodOf(a)} scale={2} /></span>
      </Ring>
      <b>{a.called || a.name}</b>
      <span className={`state ${a.status}`}>
        <i className={`dot ${a.status}`} />
        {STATUS[a.status] ?? a.status}
      </span>
      <small>{unwell(a) ? a.detail : task ? task.title : a.model}</small>
    </button>
  )
}

export function SwarmScreen({ known, offline, attempt }: { known: Known; offline: boolean; attempt: (p: Promise<unknown>) => Promise<boolean> }) {
  const { swarm, savedSwarm } = known
  const [view, setView] = useState<'board' | 'tasks'>('board')
  const [to, setTo] = useState('')
  const [stopping, setStopping] = useState(false)
  const [starting, setStarting] = useState(false)
  const [foot, setFoot] = useState(120)
  const { box, on } = useFollow()
  const { you } = settings.use()
  const still = useStill()
  const agents = useMemo(() => inOrder(Object.values(swarm.agents)), [swarm.agents])
  const names = useMemo(() => agents.map((a) => a.name), [agents.map((a) => a.name).join('\n')]) // eslint-disable-line react-hooks/exhaustive-deps
  const who = useMemo(() => naming(swarm.agents, you), [agents.map((a) => a.called).join('\n'), you]) // eslint-disable-line react-hooks/exhaustive-deps
  const tasks = useMemo(() => Object.values(swarm.tasks), [swarm.tasks])

  if (!swarm.running) {
    const team = savedSwarm?.agents ?? []
    return (
      <>
        <Bar title="Swarm" />
        <main className="page rest">
          {known.loaded && !savedSwarm && (
            <div className="none">
              <IconSwarm size={44} />
              <b>No swarm yet</b>Set one up in Shannon on your computer. After that you can start, follow and steer it from here.
            </div>
          )}
          {savedSwarm && (
            <>
              <div className="line-up">
                {team.map((a, i) => (
                  <span key={i} className={`who-${i % 6}`} style={{ '--i': i } as React.CSSProperties}>
                    <Buddy who={faceOf(i)} mood={starting ? 'busy' : 'idle'} scale={3} />
                    <b>{a.name}</b>
                  </span>
                ))}
              </div>
              <div className="none">
                <b>Your team is resting</b>
                {team.map((a) => `${a.name} on ${a.machine || a.host || 'this computer'}`).join(', ')}. To change who is in it, use Shannon on your computer.
              </div>
              <button
                className="btn yes big"
                disabled={offline || starting}
                onClick={() => {
                  setStarting(true)
                  attempt(home.swarmStart().finally(() => setStarting(false)))
                }}
              >
                {starting ? 'Starting…' : 'Start the swarm'}
              </button>
            </>
          )}
        </main>
      </>
    )
  }

  const lead = agents.find((a) => a.role === 'coordinator')?.name ?? 'all'
  const asks = agents.filter((a) => a.question?.to === 'person')
  // Whoever waits for an answer is who the person is most likely writing to.
  const target = to || asks[0]?.name || lead
  const working = agents.filter((a) => a.status === 'working').length
  const wanted = tasks.filter((t) => t.status !== 'dropped')
  const done = wanted.filter((t) => t.status === 'done').length
  return (
    <>
      <Bar title="Swarm" sub={`${working ? `${working} of ${agents.length} working` : `${plural(agents.length, 'agent')}, all free`} · ${plural(swarm.messages.length, 'message')}`}>
        {stopping ? (
          <>
            <button className="btn danger" onClick={() => attempt(home.swarmStop())}>Stop all</button>
            <button className="btn" onClick={() => setStopping(false)}>Keep</button>
          </>
        ) : (
          <button className="btn no" onClick={() => setStopping(true)}><IconStop size={14} /> Stop</button>
        )}
      </Bar>
      <div className="team-scroll">
        <div className="team-in" style={{ '--n': names.length } as React.CSSProperties}>
          <div className="team">
            {agents.map((a, i) => (
              <Seat key={a.name} a={a} at={i} task={tasks.find((t) => t.owner === a.name && t.status === 'doing')} />
            ))}
          </div>
          {!still && <Wire names={names} messages={swarm.messages} />}
        </div>
      </div>
      <Segmented label="Board or tasks" value={view} onChange={setView} options={[['board', 'Board'], ['tasks', wanted.length ? `Tasks ${done}/${wanted.length}` : 'Tasks']]} />
      <div className="scroll-wrap" style={{ '--foot': `${foot}px` } as React.CSSProperties}>
        {view === 'tasks' ? (
          <Tasks tasks={tasks} names={names} who={who} />
        ) : (
          <div className="scroll messages" ref={box} {...on}>
            {!swarm.messages.length && <p className="none"><b>Give them a task</b>{who(lead)} splits it up and hands out the pieces. You can follow every message here.</p>}
            {swarm.messages.map((m) => {
              const asker = m.kind === 'question' && m.to === 'person' ? asks.find((a) => a.name === m.from && m.id === [...swarm.messages].reverse().find((x) => x.kind === 'question' && x.from === a.name)?.id) : undefined
              return <Message key={m.id} m={m} names={names} who={who} answer={asker?.question ? { options: asker.question.options, onPick: (t) => attempt(home.swarmPost(asker.name, t)) } : undefined} />
            })}
          </div>
        )}
      </div>
      <Dock onTall={setFoot}>
        <Composer placeholder={asks.some((a) => a.name === target) ? `Answer ${who(target)}` : `Message ${who(target)}`} disabled={offline} onSend={(text) => attempt(home.swarmPost(target, text))}>
          <Choice title="Who it’s for" value={target} onChange={setTo} options={[...agents.map((a): [string, string, string] => [a.name, `To ${a.called || a.name}`, a.question?.to === 'person' ? 'waiting for your answer' : (STATUS[a.status] ?? a.status)]), ['all', 'To everyone', 'each agent gets it']]} />
        </Composer>
      </Dock>
    </>
  )
}

export function AgentTalk({ name, known, c }: { name: string; known: Known; c: Conversation | null }) {
  const agents = useMemo(() => inOrder(Object.values(known.swarm.agents)), [known.swarm.agents])
  const at = Math.max(0, agents.findIndex((a) => a.name === name))
  const a = known.swarm.agents[name]
  return (
    <div className={`agent-screen who-${at % 6}`}>
      <Bar up title={<span className="agent-title">{a?.called || name}</span>} sub={a && `${a.model}, ${a.machine || 'this computer'}`}>
        {a && <Ring used={a.context_used} max={a.context_max} size={40} width={4}><b>{percent(a.context_used, a.context_max)}</b></Ring>}
      </Bar>
      {a && unwell(a) && <div className="notice error in-panel">{a.detail || STATUS[a.status]}</div>}
      {c ? <Transcript c={c} answers={{}} foot={c.busy ? 74 : 24} empty={<div className="ready">Nothing from {a?.called || name} yet.</div>} /> : <div className="scroll-wrap" aria-busy="true" />}
      {c?.busy && (
        <div className="dock">
          <div className={`status ${a ? moodOf(a) : 'busy'}`}>
            <span className="face"><Buddy who={faceOf(at)} mood={a ? moodOf(a) : 'busy'} scale={2} /></span>
            <span className="status-words"><span className="shimmer">{doing(c)}</span> <Clock since={c.since} /></span>
          </div>
        </div>
      )}
    </div>
  )
}
