// Setting up a swarm: who is on the team, what computer and model each has, and what they should do.
import { useEffect, useState, type ReactNode } from 'react'
import { api, type AgentSpec, type SwarmConfig } from '../api'
import { look, pick, profileHint, useMachines, worthShowing } from '../machines'
import { machineName, settings } from '../settings'
import { faceOf, nameable, plain } from '../team'
import { makeRoom, setup, startsThere } from '../servers'
import { openGuide, openSettings, say } from '../ui'
import { Composer } from './Composer'
import { Buddy } from './Crew'
import { IconComputer, IconPen, IconPlus, IconSpark, IconX } from './icons'
import { PickButton } from './Menu'
import { ServerLine, list } from './Servers'

const NAMES = ['lead', 'builder', 'tester', 'scout', 'writer', 'helper']
const agent = (name: string, role: AgentSpec['role'], host = ''): AgentSpec => ({ name, role, host, machine: '', profile: '', workdir: `~/swarm/${name}`, model: '' })

export function SwarmSetup({ onStart }: { onStart: (c: SwarmConfig, task: string) => Promise<void> }) {
  const [config, setConfig] = useState<SwarmConfig | null>(null)
  const [starting, setStarting] = useState(false)
  const conf = settings.use()
  const status = useMachines()
  useEffect(() => {
    void api.loadConfig<SwarmConfig>('swarm').then((c) =>
      // The first time: one agent on each of the person's computers, or two on this one.
      setConfig(c?.agents?.length ? c : { stall_minutes: 5, agents: conf.machines.length > 1 ? conf.machines.slice(0, 4).map((m, i) => agent(NAMES[i], i ? 'worker' : 'coordinator', m.host)) : [agent('lead', 'coordinator'), agent('builder', 'worker')] }),
    )
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  if (!config) return <main className="main pane" />

  const set = (i: number, change: Partial<AgentSpec>) => setConfig({ ...config, agents: config.agents.map((a, j) => (j === i ? { ...a, ...change } : a)) })
  const add = () => {
    const name = NAMES.find((n) => !config.agents.some((a) => plain(a.name) === n)) ?? `helper${config.agents.length}`
    setConfig({ ...config, agents: [...config.agents, agent(name, 'worker')] })
  }
  // What each will run on: its choice, or the best there is on its computer.
  const chosen = config.agents.map((a) => pick(worthShowing(status[a.host]?.profiles ?? [], a.profile), a.profile))
  const problems = config.agents.flatMap((a, i): ReactNode[] => {
    if (!plain(a.name)) return ['One of the agents has no name.']
    if (config.agents.findIndex((b) => plain(b.name) === plain(a.name)) !== i) return [`Two agents are called ${a.name}.`]
    if (plain(a.name) === plain(conf.you)) return [`${a.name} is what you’re called, so an agent can’t be.`]
    if (status[a.host]?.state === 'up' && !chosen[i]) return [`There’s no model for ${a.name} on ${machineName(a.host)}.`]
    return []
  })
  // What the team can start without, and what happens about it.
  const notes = config.agents.flatMap((a, i): ReactNode[] => {
    const s = status[a.host]
    const p = chosen[i]
    if (s?.state === 'away') return [`${machineName(a.host)} can’t be reached. The others can start, and ${a.name} joins them when it answers.`]
    if (s?.state === 'signed-out') return [`${machineName(a.host)} asks for your password when the team starts.`]
    if (p?.up === false && !p.server?.start)
      return [startsThere(p)
        ? <>{a.name}’s model is off, and Shannon doesn’t know how to start it. <button className="link" onClick={() => setup.set({ host: a.host, p })}>Tell it how</button>, or start the model yourself: {a.name} joins as soon as it answers.</>
        : <>{a.name}’s model is off, and its server is on another computer. Start it there: {a.name} joins as soon as it answers.</>]
    return []
  })
  const starts = [...new Set(chosen.flatMap((p) => (p?.up === false && p.server?.start ? [p.display ?? p.name] : [])))]
  if (starts.length) notes.unshift(`Shannon starts ${list(starts)} with the team, and starts ${starts.length > 1 ? 'them' : 'it'} again after a crash.`)
  const leads = config.agents.filter((a) => a.role === 'coordinator').length
  if (leads !== 1) problems.unshift(leads ? 'Only one agent can coordinate.' : 'One of the agents has to coordinate.')

  /** Answers whether the team is on its way: if not, the task stays in the box. */
  const start = async (task: string): Promise<boolean> => {
    if (!(await makeRoom(config.agents.flatMap((a, i) => (chosen[i] ? [{ host: a.host, p: chosen[i]! }] : []))))) return false
    setStarting(true)
    const team: SwarmConfig = {
      ...config,
      agents: config.agents.map((a, i) => ({ ...a, name: a.name.trim(), machine: machineName(a.host), profile: chosen[i]?.name ?? a.profile, model: chosen[i]?.display ?? chosen[i]?.name ?? a.model })),
    }
    try {
      await api.saveConfig('swarm', team)
      await onStart(team, task)
      return true
    } catch (e) {
      say(String(e))
      setStarting(false)
      return false
    }
  }
  return (
    <main className="main pane swarm-setup">
      <div className="home-in wide">
        <div className="hello plain">
          <h1>Put a team on it</h1>
          <p>Each agent works on its own computer with its own model, tools and context. One coordinates: it splits the work into tasks, hands them out, and reports to you. They talk on a message board you can watch and join.</p>
        </div>
        <div className="crew-cards">
          {config.agents.map((a, i) => {
            const s = status[a.host]
            const offered = worthShowing(s?.profiles ?? [], a.profile)
            return (
              <div key={i} className={`crew-card who-${i % 6}`}>
                <div className="crew-top">
                  <span className="face"><Buddy who={faceOf(i)} mood="idle" scale={2} /></span>
                  <label className="crew-name" title="Call it what you like"><span data-text={a.name || 'Name it'}><input value={a.name} size={1} aria-label="Name" spellCheck={false} placeholder="Name it" onChange={(e) => set(i, { name: nameable(e.target.value) })} /></span><IconPen size={13} /></label>
                  {config.agents.length > 1 && <button className="icon-btn tiny" aria-label={`Remove ${a.name}`} title="Remove" onClick={() => setConfig({ ...config, agents: config.agents.filter((_, j) => j !== i) })}><IconX size={13} /></button>}
                </div>
                <div className="segmented" role="radiogroup" aria-label="Role">
                  {(['coordinator', 'worker'] as const).map((r) => (
                    <button key={r} role="radio" aria-checked={a.role === r}
                      onClick={() => setConfig({ ...config, agents: config.agents.map((b, j) => (j === i ? { ...b, role: r } : r === 'coordinator' ? { ...b, role: 'worker' } : b)) })}>
                      {r === 'coordinator' ? 'Coordinates' : 'Works'}
                    </button>
                  ))}
                </div>
                <PickButton down title="Its computer" icon={<IconComputer size={14} />} value={a.host} onChange={(host) => set(i, { host, profile: '' })}
                  options={[...conf.machines, ...(conf.machines.some((m) => m.host === a.host) ? [] : [{ name: a.host, host: a.host }])].map((m) => [m.host, m.name, m.host || 'here'] as [string, string, string])} />
                {chosen[i] ? (
                  <PickButton down title="Its model" icon={<IconSpark size={14} />} value={chosen[i]!.name} onChange={(profile) => set(i, { profile })}
                    options={offered.map((p) => [p.name, p.display ?? p.name, profileHint(p)] as [string, string, string])} />
                ) : (
                  <span className="pick empty">
                    {s?.state === 'signed-out' ? <button className="link" onClick={() => void look(a.host, true)}>Sign in to see its models</button> : s?.state === 'away' ? <button className="link" onClick={() => void look(a.host, true)}>Can’t be reached. Try again</button> : s?.state === 'up' ? 'No models there' : 'Looking for models…'}
                  </span>
                )}
                {chosen[i] && s?.state === 'up' && <ServerLine host={a.host} p={chosen[i]!} />}
                <label className="crew-folder">Works in <input value={a.workdir} spellCheck={false} onChange={(e) => set(i, { workdir: e.target.value })} /></label>
              </div>
            )
          })}
          <button className="crew-add" onClick={add}><IconPlus /> Add an agent</button>
        </div>
        {problems.length > 0 && <ul className="problems">{problems.map((p, i) => <li key={i}>{p}</li>)}</ul>}
        {notes.length > 0 && <ul className="problems notes">{notes.map((p, i) => <li key={i}>{p}</li>)}</ul>}
        <Composer autoFocus disabled={starting} placeholder={starting ? 'Starting the team…' : 'What should the team do? The coordinator gets this.'} onSend={start}
          tools={
            <>
              <button className="link" onClick={() => openSettings('computers')}><IconPlus size={12} /> Add a computer</button>
              <label className="stall">Call an agent stalled after <input type="number" min={1} max={120} value={config.stall_minutes} onChange={(e) => setConfig({ ...config, stall_minutes: Math.max(1, Number(e.target.value) || 5) })} /> quiet minutes</label>
            </>
          }
          end={<button className="btn" disabled={starting} onClick={() => void start('')}>{starting ? 'Starting…' : 'Start without a task'}</button>} />
        <p className="fine">Agents don’t stop to ask before editing or running commands. Betty’s sandbox keeps each one to its own folder. <button className="link" onClick={() => openGuide('swarm')}>How swarms work</button></p>
      </div>
    </main>
  )
}
