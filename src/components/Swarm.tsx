// A swarm: several agents, each on a computer of its own, working together through a message board. Setting one up,
// and watching it work: each agent's status, how full its context is and what it is doing; the board's messages
// (with the board's own notes when an agent goes down or stalls, and questions an agent puts to you); the files
// they hand each other; and any agent's whole conversation, opened from its card.
import { useEffect, useMemo, useRef, useState } from 'react'
import { api, type Activity, type AgentSpec, type BoardAgent, type BoardFile, type BoardMessage, type SwarmConfig } from '../api'
import type { Conversation } from '../state'
import { Bar } from './Gauge'
import { ProfilePicker } from './NewSession'
import { Transcript } from './Transcript'

export interface SwarmView {
  running: boolean
  agents: Record<string, BoardAgent>
  messages: BoardMessage[]
  files: Record<string, BoardFile>
  activity: Record<string, Activity[]>
}

export const noSwarm: SwarmView = { running: false, agents: {}, messages: [], files: {}, activity: {} }

const starter = (): SwarmConfig => ({
  stall_minutes: 5,
  agents: [
    { name: 'lead', role: 'coordinator', host: '', machine: '', profile: '', workdir: '~/swarm/lead', model: '' },
    { name: 'helper', role: 'worker', host: '', machine: '', profile: '', workdir: '~/swarm/helper', model: '' },
  ],
})

function Setup({ onStart }: { onStart: (c: SwarmConfig) => Promise<void> }) {
  const [config, setConfig] = useState<SwarmConfig | null>(null)
  const [error, setError] = useState('')
  const [starting, setStarting] = useState(false)
  useEffect(() => {
    api.loadConfig<SwarmConfig>('swarm').then((c) => setConfig(c && c.agents?.length ? c : starter()))
  }, [])
  if (!config) return null
  const set = (i: number, change: Partial<AgentSpec>) => setConfig({ ...config, agents: config.agents.map((a, j) => (j === i ? { ...a, ...change } : a)) })
  const start = async () => {
    setError('')
    setStarting(true)
    try {
      await api.saveConfig('swarm', config)
      await onStart(config)
    } catch (e) {
      setError(String(e))
    } finally {
      setStarting(false)
    }
  }
  return (
    <div className="setup">
      <h2 style={{ margin: '4px 0 6px', fontSize: 22 }}>Set up a swarm</h2>
      <p className="hint" style={{ maxWidth: '72ch' }}>
        Each agent is a Betty session on a computer of its own, with its own model. They work through a shared message board: the coordinator takes your task, splits it,
        and hands pieces to the workers; they pass work back as board files. For another computer, give an SSH destination; Betty and its profile must be installed there, and
        the board reaches it through the SSH connection. Agents run with approvals answered yes, inside Betty's sandbox.
      </p>
      <table>
        <thead>
          <tr>
            <th style={{ width: '12%' }}>Name</th>
            <th style={{ width: '12%' }}>Role</th>
            <th style={{ width: '17%' }}>Computer (SSH)</th>
            <th style={{ width: '12%' }}>Shown as</th>
            <th style={{ width: '22%' }}>Model profile</th>
            <th style={{ width: '20%' }}>Work folder</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {config.agents.map((a, i) => (
            <tr key={i}>
              <td>
                <input className="input" value={a.name} onChange={(e) => set(i, { name: e.target.value.replace(/[^A-Za-z0-9_-]/g, '') })} />
              </td>
              <td>
                <select className="select" value={a.role} onChange={(e) => set(i, { role: e.target.value as AgentSpec['role'] })}>
                  <option value="coordinator">coordinator</option>
                  <option value="worker">worker</option>
                </select>
              </td>
              <td>
                <input className="input" placeholder="this computer" value={a.host} onChange={(e) => set(i, { host: e.target.value })} />
              </td>
              <td>
                <input className="input" placeholder={a.host || 'this computer'} value={a.machine} onChange={(e) => set(i, { machine: e.target.value })} />
              </td>
              <td>
                <ProfilePicker host={a.host} value={a.profile} onChange={(p, info) => set(i, { profile: p, model: info?.display ?? a.model })} />
              </td>
              <td>
                <input className="input" value={a.workdir} onChange={(e) => set(i, { workdir: e.target.value })} />
              </td>
              <td>
                <button className="btn ghost small" title="Remove" onClick={() => setConfig({ ...config, agents: config.agents.filter((_, j) => j !== i) })}>
                  ✕
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <div style={{ display: 'flex', gap: 10, alignItems: 'center', marginTop: 8 }}>
        <button
          className="btn"
          onClick={() =>
            setConfig({ ...config, agents: [...config.agents, { name: `helper${config.agents.length}`, role: 'worker', host: '', machine: '', profile: '', workdir: `~/swarm/helper${config.agents.length}`, model: '' }] })
          }
        >
          Add an agent
        </button>
        <label className="hint" style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
          Call an agent stalled after
          <input className="input" type="number" min={1} step={1} style={{ width: 64 }} value={config.stall_minutes} onChange={(e) => setConfig({ ...config, stall_minutes: Number(e.target.value) || 5 })} />
          minutes without a sign of work
        </label>
        <span style={{ flex: 1 }} />
        <button className="btn primary" disabled={starting || !config.agents.length} onClick={start}>
          {starting ? 'Starting…' : 'Start the swarm'}
        </button>
      </div>
      {error && <p className="err">{error}</p>}
    </div>
  )
}

function ago(ts: number) {
  if (!ts) return ''
  const s = Date.now() / 1000 - ts
  return s < 60 ? `${Math.max(0, Math.round(s))} s ago` : s < 3600 ? `${Math.round(s / 60)} min ago` : `${Math.round(s / 3600)} h ago`
}

function AgentCard({ a, feed, selected, onOpen }: { a: BoardAgent; feed: Activity[]; selected: boolean; onOpen: () => void }) {
  const [, tick] = useState(0)
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 5000)
    return () => clearInterval(t)
  }, [])
  return (
    <div className={`card agent ${a.status}${selected ? ' selected' : ''}`} onClick={onOpen}>
      <div className="top">
        <span className={'dot ' + a.status} />
        <span className="nm">{a.name}</span>
        <span className="role">{a.role}</span>
        <span style={{ flex: 1 }} />
        <span className="chip">{a.status}</span>
      </div>
      <div className="meta">
        {a.model} · on {a.machine}
      </div>
      <Bar used={a.context_used} max={a.context_max} />
      <div className="detail" title={a.detail}>
        {a.question ? `asks ${a.question.to}: ${a.question.text}` : a.detail || ' '}
        {a.last_heard ? <span className="faint"> · heard {ago(a.last_heard)}</span> : null}
      </div>
      <div className="feed">
        {feed.slice(-4).map((f, i) => (
          <div key={i} className={f.what === 'tool' ? 'tool' : f.what === 'error' ? 'error' : ''}>
            {f.what === 'reply' ? '“' + f.text.replace(/\s+/g, ' ') + '”' : f.text}
          </div>
        ))}
      </div>
    </div>
  )
}

function FileViewer({ name, onClose }: { name: string; onClose: () => void }) {
  const [text, setText] = useState<string | null>(null)
  useEffect(() => {
    api.swarmFile(name).then(setText, (e) => setText(String(e)))
  }, [name])
  return (
    <div className="overlay" onClick={onClose}>
      <div className="dialog" style={{ width: 'min(900px, 94vw)' }} onClick={(e) => e.stopPropagation()}>
        <div style={{ display: 'flex', alignItems: 'center' }}>
          <h3 className="mono" style={{ flex: 1 }}>
            {name}
          </h3>
          <button className="btn ghost small" onClick={onClose}>
            Close
          </button>
        </div>
        <pre className="mono" style={{ margin: 0, fontSize: 12.5, maxHeight: '70vh', overflow: 'auto', background: 'var(--code-bg)', padding: 12, borderRadius: 8 }}>
          {text ?? 'Loading…'}
        </pre>
      </div>
    </div>
  )
}

export function Swarm({ view, convs, onStart, onStop }: { view: SwarmView; convs: Record<string, Conversation>; onStart: (c: SwarmConfig) => Promise<void>; onStop: () => void }) {
  const [open, setOpen] = useState<string | null>(null)
  const [file, setFile] = useState<string | null>(null)
  const [to, setTo] = useState('')
  const [text, setText] = useState('')
  const box = useRef<HTMLDivElement>(null)
  const agents = useMemo(() => Object.values(view.agents).sort((a, b) => (a.role === 'coordinator' ? -1 : b.role === 'coordinator' ? 1 : a.name.localeCompare(b.name))), [view.agents])
  const coordinator = agents.find((a) => a.role === 'coordinator')?.name ?? ''
  const target = to || coordinator
  useEffect(() => {
    const b = box.current
    if (b) b.scrollTop = b.scrollHeight
  }, [view.messages.length])
  if (!view.running) {
    return (
      <div className="main">
        <div className="bar">
          <span className="title">Swarm</span>
        </div>
        <Setup onStart={onStart} />
      </div>
    )
  }
  const counts = agents.reduce<Record<string, number>>((m, a) => ((m[a.status] = (m[a.status] ?? 0) + 1), m), {})
  const asks = agents.filter((a) => a.question?.to === 'person')
  const post = async () => {
    if (!text.trim()) return
    await api.swarmPost(target, text.trim())
    setText('')
  }
  const openAgent = open ? view.agents[open] : null
  return (
    <div className="main">
      <div className="bar">
        <span className="title">Swarm</span>
        {Object.entries(counts).map(([s, n]) => (
          <span key={s} className="chip">
            <span className={'dot ' + s} /> {n} {s}
          </span>
        ))}
        <span className="spacer" />
        <button className="btn danger small" onClick={onStop}>
          Stop the swarm
        </button>
      </div>
      <div className="swarm">
        <div className="agents">
          {agents.map((a) => (
            <AgentCard key={a.name} a={a} feed={view.activity[a.name] ?? []} selected={open === a.name} onOpen={() => setOpen(open === a.name ? null : a.name)} />
          ))}
        </div>
        <div className="board">
          <div className="card panel">
            <h4>
              Board <span className="faint" style={{ textTransform: 'none', letterSpacing: 0 }}>· {view.messages.length} messages</span>
            </h4>
            <div className="messages" ref={box}>
              {view.messages.length === 0 && <div className="hint">Nothing yet. Give {coordinator || 'the coordinator'} a task below.</div>}
              {view.messages.map((m) => (
                <div key={m.id} className={`bm ${m.kind}${m.from === 'person' ? ' from-person' : ''}`}>
                  <div className="who">
                    <b>{m.from === 'board' ? 'board' : m.from}</b> → <b>{m.to}</b> · {new Date(m.ts * 1000).toLocaleTimeString()}
                    {m.kind === 'system' ? ' · health note' : m.kind === 'question' ? ' · question' : ''}
                  </div>
                  <div className="text">{m.text}</div>
                </div>
              ))}
            </div>
            {asks.length > 0 && (
              <div className="hint" style={{ padding: '6px 14px', color: 'var(--signal)' }}>
                {asks.map((a) => a.name).join(', ')} {asks.length === 1 ? 'is' : 'are'} waiting for your answer: reply to {asks.length === 1 ? 'it' : 'them'} below.
              </div>
            )}
            <div className="board-compose">
              <select className="select" value={target} onChange={(e) => setTo(e.target.value)}>
                {agents.map((a) => (
                  <option key={a.name} value={a.name}>
                    to {a.name}
                  </option>
                ))}
                <option value="all">to everyone</option>
              </select>
              <textarea
                className="textarea"
                placeholder={`A task or a note for ${target} (Enter sends, Shift+Enter for a new line)`}
                value={text}
                onChange={(e) => setText(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && !e.shiftKey) {
                    e.preventDefault()
                    post()
                  }
                }}
              />
              <button className="btn primary" onClick={post} disabled={!text.trim()}>
                Send
              </button>
            </div>
          </div>
          <div className="card panel">
            <h4>Files</h4>
            <div className="files">
              {Object.values(view.files).length === 0 && <div className="hint" style={{ padding: 6 }}>Files the agents hand each other show here.</div>}
              {Object.values(view.files)
                .sort((a, b) => a.name.localeCompare(b.name))
                .map((f) => (
                  <div key={f.name} className="file" onClick={() => setFile(f.name)}>
                    <span className="fn">{f.name}</span>
                    <span className="fb">
                      {f.size.toLocaleString()} characters · from {f.by}
                    </span>
                  </div>
                ))}
            </div>
          </div>
        </div>
      </div>
      {openAgent && (
        <div className="drawer">
          <div className="bar" style={{ background: 'transparent', backdropFilter: 'none' }}>
            <span className={'dot ' + openAgent.status} />
            <span className="title">{openAgent.name}</span>
            <span className="chip">{openAgent.model}</span>
            <span className="chip">on {openAgent.machine}</span>
            <span className="spacer" />
            {convs[openAgent.session]?.busy && (
              <button className="btn small" onClick={() => api.send(openAgent.session, { type: 'cancel' })}>
                Stop its turn
              </button>
            )}
            <button className="btn ghost small" onClick={() => setOpen(null)}>
              Close
            </button>
          </div>
          <div style={{ padding: '0 18px' }}>
            <Bar used={openAgent.context_used} max={openAgent.context_max} />
          </div>
          <Transcript c={convs[openAgent.session] ?? { items: [], info: null, busy: false, since: 0, used: 0, mode: 'default', effort: '', steps: 0 }} answers={{}} empty={<div className="hint">Nothing from {openAgent.name} yet.</div>} />
        </div>
      )}
      {file && <FileViewer name={file} onClose={() => setFile(null)} />}
    </div>
  )
}
