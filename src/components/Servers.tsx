// The controls for a model's server: a small Start or Stop, how long a start has been going, why one failed, and the
// questions asked first.
import { useEffect, useState } from 'react'
import type { Profile } from '../api'
import { clock } from '../format'
import { useMachine } from '../machines'
import { machineName } from '../settings'
import { asking, failures, forgive, jobs, serverKey, start, stop, wantStart, wantStop } from '../servers'
import { IconPower, IconX } from './icons'
import { Confirm } from './Menu'

function Going({ since }: { since: number }) {
  const [, tick] = useState(0)
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 1000)
    return () => clearInterval(t)
  }, [])
  return <time>{clock(Date.now() - since)}</time>
}

/** Start or stop a model's server; nothing for one Betty can't start or stop. */
export function ServerSwitch({ host, p }: { host: string; p: Profile }) {
  const job = jobs.use()[serverKey(host, p)]
  const name = p.display ?? p.name
  if (job) return <span className="server-job" role="status"><i className="spin" /> {job.action === 'start' ? 'Starting' : 'Stopping'} <Going since={job.since} /></span>
  if (p.up === false && p.server?.start) return <button className="link" aria-label={`Start ${name}`} title={`Start ${name}’s server`} onClick={() => wantStart(host, p)}><IconPower size={12} /> Start</button>
  if (p.up && p.server?.stop) return <button className="link quiet" aria-label={`Stop ${name}`} title={`Stop ${name}’s server, and free its memory`} onClick={() => wantStop(host, p)}>Stop</button>
  return null
}

/** Why the last start or stop didn't work. */
export function ServerTrouble({ host, p }: { host: string; p: Profile }) {
  const key = serverKey(host, p)
  const why = failures.use()[key]
  if (!why) return null
  // The reason is usually the last thing it said.
  return <div className="server-trouble"><pre ref={(e) => { if (e) e.scrollTop = e.scrollHeight }}>{why}</pre><button className="icon-btn tiny" aria-label="Dismiss" onClick={() => forgive(key)}><IconX size={11} /></button></div>
}

/** Over a message box whose model isn't running: says so, and starts it. */
export function NotRunning({ host, profile }: { host: string; profile?: string }) {
  const status = useMachine(host)
  const p = status?.profiles.find((x) => x.name === profile || x.display === profile)
  if (!p || p.up !== false) return null
  return (
    <div className="not-running">
      <p><b>{p.display ?? p.name}</b> isn’t running on {machineName(host)}.{p.server?.start ? '' : ' Start its server, and Shannon will find it.'} <ServerSwitch host={host} p={p} /></p>
      <ServerTrouble host={host} p={p} />
    </div>
  )
}

const list = (names: string[]) => (names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}` : names[0])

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
