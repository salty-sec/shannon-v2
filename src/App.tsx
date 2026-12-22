// Shannon v2: conversations with Betty in the sidebar, the one in view in the middle, and the swarm.
import { useCallback, useEffect, useRef, useState } from 'react'
import { api, onBetty, onSession, onSwarm, type BettyEvent, type SwarmConfig } from './api'
import { NewSession, type NewSessionChoice } from './components/NewSession'
import { SessionView, type SessionMeta } from './components/SessionView'
import { Swarm } from './components/Swarm'
import { PhoneLink } from './components/PhoneLink'
import { answered, apply, fresh, type Conversation } from './state'
import { fromSnapshot, noSwarm, swarmApply, type SwarmView } from './swarm'

const PALETTES: [string, string][] = [
  ['signal', 'Signal'],
  ['aurora', 'Aurora'],
  ['dusk', 'Dusk'],
  ['slate', 'Slate'],
  ['cyberpunk', 'Cyberpunk'],
]

const base = (p: string) => p.replace(/\/+$/, '').split('/').pop() || p

export default function App() {
  const [sessions, setSessions] = useState<SessionMeta[]>([])
  const [convs, setConvs] = useState<Record<string, Conversation>>({})
  const [active, setActive] = useState<string | null>(null)
  const [showNew, setShowNew] = useState(false)
  const [showPhone, setShowPhone] = useState(false)
  const [last, setLast] = useState<Partial<NewSessionChoice>>({})
  const [swarm, setSwarm] = useState<SwarmView>(noSwarm)
  const [palette, setPalette] = useState(() => localStorage.getItem('palette') ?? 'signal')
  const [error, setError] = useState('')
  const swarmOn = useRef(false)

  useEffect(() => {
    document.documentElement.dataset.palette = palette
    localStorage.setItem('palette', palette)
  }, [palette])

  // Betty's events arrive in bursts while a model streams: they are folded in once a frame.
  const queue = useRef<[string, BettyEvent][]>([])
  const frame = useRef(0)
  useEffect(() => {
    const flush = () => {
      frame.current = 0
      const batch = queue.current
      queue.current = []
      setConvs((prev) => {
        const next = { ...prev }
        for (const [s, e] of batch) next[s] = apply(next[s] ?? fresh(), e)
        return next
      })
    }
    const off = onBetty((s, e) => {
      queue.current.push([s, e])
      if (!frame.current) frame.current = requestAnimationFrame(flush)
    })
    // While a swarm runs (from the moment Start is pressed until Stop), its events are folded in, even ones that
    // arrive before the snapshot Start returns.
    const off2 = onSwarm((e) => {
      // A phone can start and stop the swarm too.
      if (e.type === 'started' || e.type === 'stopped') swarmOn.current = e.type === 'started'
      else if (!swarmOn.current) return
      setSwarm((v) => swarmApply(v.running ? v : { ...noSwarm, running: true }, e))
    })
    // A conversation that a phone started, or ended.
    const off3 = onSession((s) => {
      if (s.gone) {
        setSessions((l) => l.filter((x) => x.id !== s.id))
        setActive((a) => (a === s.id ? null : a))
      } else {
        setSessions((l) => (l.some((x) => x.id === s.id) ? l : [{ id: s.id, title: s.title, cwd: s.cwd, profile: s.profile, host: s.host, mode: s.mode }, ...l]))
        setConvs((p) => (p[s.id] ? p : { ...p, [s.id]: fresh(s.mode) }))
      }
    })
    api.swarmState().then((s) => {
      if (s) {
        swarmOn.current = true
        setSwarm(fromSnapshot(s))
      }
    })
    api.loadConfig<Partial<NewSessionChoice>>('last-session').then((l) => l && setLast(l))
    return () => {
      off.then((f) => f())
      off2.then((f) => f())
      off3.then((f) => f())
    }
  }, [])

  const start = useCallback(async (c: NewSessionChoice) => {
    setShowNew(false)
    setError('')
    try {
      const id = await api.startSession({ cwd: c.cwd, profile: c.profile, mode: c.mode, host: c.host })
      const meta: SessionMeta = { id, title: base(c.cwd), cwd: c.cwd, profile: c.profile, host: c.host, mode: c.mode }
      setConvs((p) => ({ ...p, [id]: p[id] ?? fresh(c.mode) }))
      setSessions((s) => [meta, ...s.filter((x) => x.id !== id)])
      setActive(id)
      const keep = { host: c.host, cwd: c.cwd, profile: c.profile, mode: c.mode }
      setLast(keep)
      api.saveConfig('last-session', keep)
    } catch (e) {
      setError(String(e))
    }
  }, [])

  const send = (id: string, message: Record<string, unknown>) => api.send(id, message).catch((e) => setError(String(e)))
  const meta = sessions.find((s) => s.id === active)

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <span className="logo" /> Shannon
        </div>
        <div className="side-section">
          <button className="btn primary" style={{ width: '100%', justifyContent: 'center' }} onClick={() => setShowNew(true)}>
            New conversation
          </button>
        </div>
        <div className="side-section">
          <button className={'side-item' + (active === 'swarm' ? ' active' : '')} onClick={() => setActive('swarm')}>
            <span className={'dot ' + (swarm.running ? (Object.values(swarm.agents).some((a) => a.status === 'working') ? 'working' : 'idle') : '')} />
            <span className="title">Swarm</span>
            <span className="sub">{swarm.running ? `${Object.keys(swarm.agents).length} agents` : 'not running'}</span>
          </button>
        </div>
        <div className="side-title">Conversations</div>
        <div className="side-list">
          {sessions.length === 0 && <div className="hint" style={{ padding: '4px 10px' }}>None yet.</div>}
          {sessions.map((s) => {
            const c = convs[s.id]
            return (
              <button key={s.id} className={'side-item' + (active === s.id ? ' active' : '')} onClick={() => setActive(s.id)}>
                <span className={'dot ' + (c?.ended ? 'down' : c?.busy ? 'working' : 'idle')} />
                <span className="title">
                  {s.title}
                  <div className="sub">{c?.info?.model ?? s.profile}{s.host ? ` · ${s.host}` : ''}</div>
                </span>
              </button>
            )
          })}
        </div>
        <div className="side-section">
          <button className="side-item" onClick={() => setShowPhone(true)}>
            <span className="title">Phone</span>
          </button>
        </div>
        <div className="side-foot">
          {PALETTES.map(([p, label]) => (
            <span key={p} data-swatch={p} className={'swatch' + (p === palette ? ' on' : '')} title={label} onClick={() => setPalette(p)} />
          ))}
        </div>
      </aside>
      {active === 'swarm' ? (
        <Swarm
          view={swarm}
          convs={convs}
          onStart={async (config: SwarmConfig) => {
            swarmOn.current = true
            try {
              const snap = await api.swarmStart(config)
              // The snapshot is the whole board when Start returned; messages that came in after it are kept.
              setSwarm((v) => {
                const s = fromSnapshot(snap)
                const seen = new Set(s.messages.map((m) => m.id))
                return { ...s, messages: [...s.messages, ...v.messages.filter((m) => !seen.has(m.id))].sort((a, b) => a.id - b.id) }
              })
            } catch (e) {
              swarmOn.current = false
              throw e
            }
          }}
          onStop={async () => {
            swarmOn.current = false
            await api.swarmStop()
            setSwarm(noSwarm)
          }}
        />
      ) : meta ? (
        <SessionView
          key={meta.id}
          meta={meta}
          c={convs[meta.id] ?? fresh(meta.mode)}
          onSend={(text) => send(meta.id, { type: 'request', text })}
          onStop={() => send(meta.id, { type: 'cancel' })}
          onCommand={(text) => send(meta.id, { type: 'command', text })}
          onClose={async () => {
            await api.stopSession(meta.id)
            setSessions((s) => s.filter((x) => x.id !== meta.id))
            setActive(null)
          }}
          answers={{
            approve: (id, answer, reason) => send(meta.id, { type: 'approval', id, answer, ...(reason ? { reason } : {}) }),
            answer: (id, text) => {
              send(meta.id, { type: 'answer', id, text })
              setConvs((p) => ({ ...p, [meta.id]: answered(p[meta.id], id, Array.isArray(text) ? text.join(', ') : text) }))
            },
            plan: (id, answer, feedback) => {
              send(meta.id, { type: 'plan', id, answer, ...(feedback ? { feedback } : {}) })
              const said = answer === 'keep_planning' ? `Keep planning: ${feedback}` : answer === 'go' ? 'Go, asking before edits' : 'Go, with edits allowed'
              setConvs((p) => ({ ...p, [meta.id]: answered(p[meta.id], id, said) }))
            },
          }}
        />
      ) : (
        <div className="main">
          <div className="empty">
            <div>
              <h2>Shannon</h2>
              <p>Coding agents on your own machines. Start a conversation with a model through Betty, or set up a swarm of agents across your computers.</p>
              <div style={{ display: 'flex', gap: 10, justifyContent: 'center' }}>
                <button className="btn primary" onClick={() => setShowNew(true)}>
                  New conversation
                </button>
                <button className="btn" onClick={() => setActive('swarm')}>
                  Swarm
                </button>
              </div>
              {error && <p className="err" style={{ marginTop: 14 }}>{error}</p>}
            </div>
          </div>
        </div>
      )}
      {showPhone && <PhoneLink onClose={() => setShowPhone(false)} />}
      {showNew && <NewSession last={last} onStart={start} onCancel={() => setShowNew(false)} />}
    </div>
  )
}
