// The controls for a model's server: a small Start or Stop, how long a start has been going, why one failed, the
// questions asked first, and the form that says how a server is started.
import { useEffect, useRef, useState } from 'react'
import type { Profile } from '../api'
import { clock } from '../format'
import { useMachine } from '../machines'
import { machineName } from '../settings'
import { asking, crowded, failures, forgive, jobs, saveSetup, serverKey, setup, start, startsThere, stop, wantStart, wantStop } from '../servers'
import { onEscape, openGuide } from '../ui'
import { IconPower, IconX } from './icons'
import { Confirm } from './Menu'

/** How long something has been going, by the second. */
export function Going({ since }: { since: number }) {
  const [, tick] = useState(0)
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 1000)
    return () => clearInterval(t)
  }, [])
  return <time>{clock(Date.now() - since)}</time>
}

/** Start or stop a model's server, or say how it is started; nothing for one on another computer than its profile. */
export function ServerSwitch({ host, p, label = 'Start' }: { host: string; p: Profile; label?: string }) {
  const job = jobs.use()[serverKey(host, p)]
  const name = p.display ?? p.name
  if (job) return <span className="server-job" role="status"><i className="spin" /> {job.action === 'start' ? 'Starting' : 'Stopping'} <Going since={job.since} /></span>
  if (p.up === false && p.server?.start) return <button className="link" aria-label={`Start ${name}`} title={`Start ${name}’s server`} onClick={() => wantStart(host, p)}><IconPower size={12} /> {label}</button>
  if (p.up === false && startsThere(p)) return <button className="link" aria-label={`Set up starting ${name}`} title={`Tell Shannon how ${name}’s server is started, so that it can do that`} onClick={() => setup.set({ host, p })}>Set up</button>
  if (p.up && p.server?.stop) return <button className="link quiet" aria-label={`Stop ${name}`} title={`Stop ${name}’s server, and free its memory`} onClick={() => wantStop(host, p)}>Stop</button>
  return null
}

/** Why the last start or stop didn't work. */
export function ServerTrouble({ host, p }: { host: string; p: Profile }) {
  const key = serverKey(host, p)
  const why = failures.use()[key]
  if (!why) return null
  // The reason is usually the last thing it said.
  return (
    <div className="server-trouble">
      <pre ref={(e) => { if (e) e.scrollTop = e.scrollHeight }}>{why}</pre>
      <button className="icon-btn tiny" aria-label="Dismiss" onClick={() => forgive(key)}><IconX size={11} /></button>
      {p.up === false && startsThere(p) && <button className="link" onClick={() => setup.set({ host, p })}>Change how it starts</button>}
    </div>
  )
}

/** How the model of a team being put together is doing, on its card. */
export function ServerLine({ host, p }: { host: string; p: Profile }) {
  const going = jobs.use()[serverKey(host, p)]
  if (p.up == null) return null
  return (
    <>
      <span className={`server-line${p.up ? ' on' : ''}`}>
        {!going && <><i className={`dot ${p.up ? 'idle' : ''}`} /> <span>{p.up ? 'Running' : p.server?.start ? 'Will start' : 'Off'}</span></>}
        {(going || !p.up) && <ServerSwitch host={host} p={p} label="Start now" />}
      </span>
      <ServerTrouble host={host} p={p} />
    </>
  )
}

/** Over a message box whose model isn't running: says so, and starts it. */
export function NotRunning({ host, profile }: { host: string; profile?: string }) {
  const status = useMachine(host)
  const p = status?.profiles.find((x) => x.name === profile || x.display === profile)
  if (!p || p.up !== false) return null
  return (
    <div className="not-running">
      <p><b>{p.display ?? p.name}</b> isn’t running on {machineName(host)}.{p.server?.start ? '' : startsThere(p) ? ' Start it yourself and Shannon finds it, or tell Shannon how.' : ' Its server is on another computer. Start it there, and Shannon finds it.'} <ServerSwitch host={host} p={p} /></p>
      <ServerTrouble host={host} p={p} />
    </div>
  )
}

export const list = (names: string[]) => (names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}` : names[0])

export function ServerQuestion() {
  const a = asking.use()
  if (!a) return null
  const name = a.p.display ?? a.p.name
  const others = list(a.others.map((o) => o.display ?? o.name))
  const users = a.users.length > 0 && <p>{list(a.users)} {a.users.length > 1 ? 'are' : 'is'} using {a.action === 'stop' || a.others.length === 1 ? 'it' : 'them'}, and can’t go on without a model.</p>
  if (a.action === 'stop')
    return <Confirm title={`Stop ${name}?`} body={users} action={`Stop ${name}`} onCancel={() => asking.set(null)} onConfirm={() => void stop(a.host, a.p)} />
  return (
    <Confirm title={`Start ${name}?`} danger={a.users.length > 0} action={`Stop ${a.others.length > 1 ? 'them' : others} first`} onCancel={() => asking.set(null)} onConfirm={() => void start(a.host, a.p, a.others)}
      other={{ label: 'Run both', onSelect: () => void start(a.host, a.p) }}
      body={<><p>{others} {a.others.length > 1 ? 'are' : 'is'} running on {machineName(a.host)}, which may not have the memory for {a.others.length > 1 ? 'all of them' : 'both'}.</p>{users}</>} />
  )
}

/** A team's models would join others that are running. */
export function RoomQuestion() {
  const q = crowded.use()
  if (!q) return null
  const others = q.rooms.flatMap((r) => r.others)
  const many = others.length > 1
  return (
    <Confirm title="Make room for the team?" danger={q.users.length > 0} action={`Stop ${many ? 'them' : (others[0].display ?? others[0].name)} first`} onCancel={() => q.settle('cancel')} onConfirm={() => q.settle('stop')}
      other={{ label: 'Leave as it is', onSelect: () => q.settle('both') }}
      body={
        <>
          {q.rooms.map((r) => (
            <p key={r.host}>{list(r.others.map((o) => o.display ?? o.name))} {r.others.length > 1 ? 'are' : 'is'} running on {machineName(r.host)}, and {list(r.coming)} {r.coming.length > 1 ? 'start' : 'starts'} there with the team. It may not have the memory for all of that.</p>
          ))}
          {q.users.length > 0 && <p>{list(q.users)} {q.users.length > 1 ? 'are' : 'is'} using {many ? 'one of them' : 'it'}, and can’t go on without a model.</p>}
        </>
      } />
  )
}

/** Commands to begin from: what it is, how it starts, and how it stops if it keeps running by itself. */
const EXAMPLES: [string, (port: string) => string, string?][] = [
  ['llama.cpp', (port) => `llama-server -m ~/models/my-model.gguf --port ${port}`],
  ['Ollama', (port) => `OLLAMA_HOST=127.0.0.1:${port} ollama serve`],
  ['vLLM', (port) => `vllm serve my-org/my-model --port ${port}`],
  ['a systemd service', () => 'systemctl --user start my-model', 'systemctl --user stop my-model'],
  ['a container', () => 'docker start my-model', 'docker stop my-model'],
]

/** Say how a model's server is started, once, and Shannon does it from then on. */
export function ServerSetup() {
  const s = setup.use()
  return s && <SetupForm key={serverKey(s.host, s.p)} {...s} />
}

function SetupForm({ host, p, then }: { host: string; p: Profile; then?: () => void }) {
  const [begin, setBegin] = useState(p.server?.start_command ?? '')
  const [end, setEnd] = useState(p.server?.stop_command ?? '')
  const [saving, setSaving] = useState(false)
  const [wrong, setWrong] = useState('')
  const back = useRef<HTMLDivElement>(null)
  const close = () => setup.set(null)
  useEffect(() => onEscape(() => back.current, close), [])
  const name = p.display ?? p.name
  const port = p.base_url?.match(/:(\d+)/)?.[1] ?? '8080'
  const save = async (andStart: boolean) => {
    setSaving(true)
    setWrong('')
    const why = await saveSetup(host, p, begin, end)
    if (why) return setSaving(false), setWrong(why)
    close()
    if (!andStart) return
    if (then) then()
    else wantStart(host, p)
  }
  return (
    <div ref={back} className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && close()}>
      <form className="modal server-setup" role="dialog" aria-modal="true" aria-label={`How ${name} starts`} onSubmit={(e) => (e.preventDefault(), begin.trim() && void save(true))}>
        <h3>How does {name} start?</h3>
        <p>Say it once, and Shannon starts this model whenever it’s needed, and again if it crashes. Write what you would type in a terminal on {machineName(host)}.</p>
        <label>To start it<textarea autoFocus rows={3} spellCheck={false} value={begin} placeholder={EXAMPLES[0][1](port)} onChange={(e) => setBegin(e.target.value)} /></label>
        <p className="examples">Begin from: {EXAMPLES.map(([what, start, stop]) => <button key={what} type="button" className="link" onClick={() => (setBegin(start(port)), setEnd(stop ?? ''))}>{what}</button>)}</p>
        <label>To stop it <small>Only for a service or a container, which goes on by itself. Anything else Shannon simply ends.</small><textarea rows={1} spellCheck={false} value={end} onChange={(e) => setEnd(e.target.value)} /></label>
        {wrong && <div className="server-trouble"><pre>{wrong}</pre></div>}
        <div className="modal-actions">
          <button type="button" className="link" onClick={() => openGuide('servers')}>How this works</button>
          <span className="grow" />
          <button type="button" className="btn" onClick={close}>Cancel</button>
          <button type="button" className="btn" disabled={!begin.trim() || saving} onClick={() => void save(false)}>Save</button>
          <button className="btn yes" disabled={!begin.trim() || saving}>{saving ? 'Saving…' : 'Save and start'}</button>
        </div>
      </form>
    </div>
  )
}
