// Shannon on a phone, in the Quiet look: the conversations and the swarm at home, the files the agents send, and the
// settings, on four tabs. Screens are addresses (#/session/…), so Android's back gesture works on them.
import { useEffect, useState } from 'react'
import { home, phone, onSaved } from './link'
import { Icon, Say, go, plural, swap } from './parts'
import { Files, type Saves } from './Files'
import { Pair } from './Pair'
import { NewTalk, Sessions } from './Sessions'
import { Changes, Details, Session } from './Session'
import { Settings } from './Settings'
import { AgentTalk, SwarmScreen } from './SwarmScreen'
import { useHome } from './useHome'

const TABS = [
  ['#/', 'chat', 'Sessions'],
  ['#/swarm', 'net', 'Swarm'],
  ['#/files', 'down', 'Files'],
  ['#/settings', 'gear', 'Settings'],
] as const

function useRoute() {
  const [route, setRoute] = useState(location.hash || '#/')
  useEffect(() => {
    const f = () => setRoute(location.hash || '#/')
    addEventListener('hashchange', f)
    return () => removeEventListener('hashchange', f)
  }, [])
  return route
}

export default function App() {
  const route = useRoute()
  const [, screen = '', id = '', part = ''] = route.split('/').map(decodeURIComponent)
  const open = screen === 'session' && id ? id : screen === 'swarm' && id ? `swarm:${id}` : null
  const h = useHome(open)
  const [error, setError] = useState('')
  const [saves, setSaves] = useState<Saves>({})

  // A tapped notification says which screen it was about.
  useEffect(() => {
    const look = () => {
      if (!document.hidden) phone.route().then((r) => r && go(r.replace(/^#/, '')))
    }
    look()
    document.addEventListener('visibilitychange', look)
    const off = onSaved((s) => setSaves((v) => ({ ...v, [s.id]: s.uri ? { uri: s.uri } : { error: s.error ?? 'It was not saved.' } })))
    return () => {
      document.removeEventListener('visibilitychange', look)
      off.then((f) => f())
    }
  }, [])
  useEffect(() => setError(''), [route])

  if (!h.link) return null
  if (!h.link.paired) return <Pair why={h.link.why} onPaired={h.setLink} />

  const attempt = (p: Promise<unknown>) => {
    setError('')
    p.catch((e) => setError(String(e)))
  }
  const send = (session: string, message: Record<string, unknown>) => attempt(home.send(session, message))
  const summary = h.known.sessions[id]
  const offline = h.link.status !== 'connected'
  const V = /variant([A-Z])/.exec(summary?.topic ?? '')?.[1] ?? 'P'
  ;(window as any).V = V

  let body
  if (screen === 'new') body = <NewTalk last={h.known.last} offline={offline} />
  else if (screen === 'session' && part === 'changes') body = <Changes c={h.talk} session={id} saves={saves} setSaves={setSaves} />
  else if (screen === 'session' && part === 'details') body = <Details s={summary} c={h.talk} send={(m) => send(id, m)} end={() => attempt(home.end(id).then(() => swap('#/')))} />
  else if (screen === 'session') body = <Session s={summary} c={h.talk} known={h.known.loaded} send={(m) => send(id, m)} offline={offline} />
  else if (screen === 'swarm' && id) body = <AgentTalk name={id} agent={h.known.swarm.agents[id]} c={h.talk} />
  else if (screen === 'swarm') body = <SwarmScreen known={h.known} offline={offline} attempt={attempt} />
  else if (screen === 'files') body = <Files known={h.known} saves={saves} setSaves={setSaves} forget={h.forgetFile} />
  else if (screen === 'settings') body = <Settings link={h.link} setLink={h.setLink} />
  else body = <Sessions known={h.known} />

  const tab = !id && screen !== 'new'
  const waiting = Object.values(h.known.sessions).filter((s) => s.waiting).length
  return (
    <div className={'phone v' + V} role={V === 'R' ? 'group' : undefined}>
      <Settle V={V} />
      <Say {...news(h.known, screen, id, part)} />
      {offline && (
        <button className="offline" onClick={() => phone.retry()}>
          <span className="grow" role="status">
            {h.link.status === 'connecting' ? `Connecting to ${h.link.computer}…` : h.link.why || 'Not connected.'}
          </span>
          {h.link.status === 'offline' && <b>Try again</b>}
        </button>
      )}
      {error && (
        <button className="offline bad" role="alert" onClick={() => setError('')}>
          <span className="grow">{error}</span>
          <b>Close</b>
        </button>
      )}
      {body}
      {tab && (
        <nav className="tabs" aria-label="Main">
          {TABS.map(([to, icon, label]) => {
            const here = to === '#/' ? screen === '' : to === `#/${screen}`
            const n = to === '#/' ? waiting : 0
            return (
              <button key={to} className={here ? 'here' : ''} aria-current={here ? 'page' : undefined} onClick={() => !here && swap(to)}>
                <span className="pip">
                  <Icon name={icon} size={20} />
                  {n > 0 && <i aria-label={`${n} waiting for you`}>{n}</i>}
                </span>
                {label}
              </button>
            )
          })}
        </nav>
      )}
    </div>
  )
}

/** What a screen reader says: which screen this is, and then what changes on it by itself. */
function news(known: ReturnType<typeof useHome>['known'], screen: string, id: string, part: string): { text: string; about?: string | number } {
  if (part) return { text: part === 'changes' ? 'Changes screen' : 'Details screen' }
  if (screen === 'session') {
    const s = known.sessions[id]
    if (!s || s.ended) return { text: 'Conversation screen, ended' }
    if (s.waiting) return { text: `Needs your answer: ${s.waiting.text}`, about: s.waiting.id }
    return { text: s.busy ? 'Betty is working.' : 'Betty is ready.' }
  }
  if (screen === 'swarm' && id) return { text: `${id} is ${known.swarm.agents[id]?.status ?? 'gone'}.` }
  if (screen === 'swarm') {
    const m = known.swarm.messages.at(-1)
    if (!m || m.from === 'person') return { text: 'Swarm screen' }
    return { text: `${m.from} to ${m.to === 'person' ? 'you' : m.to}: ${m.text.length > 140 ? m.text.slice(0, 140) + '…' : m.text}`, about: m.id }
  }
  if (screen === 'files') return { text: `Files screen, ${plural(known.files.length, 'file')} from your agents` }
  if (screen === 'settings') return { text: 'Settings screen' }
  if (screen === 'new') return { text: 'Screen for a new conversation' }
  const n = Object.values(known.sessions).filter((s) => s.waiting).length
  return { text: 'Sessions screen' + (n ? `, ${n} waiting for you` : '') }
}

function Settle({ V }: { V: string }) {
  useEffect(() => {
    if (V === 'P') return
    let t = 0
    let n = 0
    const grew = new Set<Element>()
    const poke = () => {
      n++
      if (V === 'R') for (const e of document.querySelectorAll('.phone, .talk, .talk > .block:last-child')) e.setAttribute('aria-label', n % 2 ? 'Shannon' : 'Shannon app')
      if (V !== 'X') return
      const marks = [...grew].filter((e) => e.isConnected).map((e) => {
        const m = document.createElement('span')
        m.className = 'aloud'
        m.dataset.mark = ''
        m.textContent = '\u2026'
        e.append(m)
        return m
      })
      grew.clear()
      setTimeout(() => marks.forEach((m) => m.remove()), 400)
    }
    const m = new MutationObserver((all) => {
      const real = all.filter((r) => [...r.addedNodes].some((x) => !(x instanceof HTMLElement && 'mark' in x.dataset)))
      if (!real.length) return
      for (const r of real) if (r.target instanceof Element) grew.add(r.target)
      clearTimeout(t)
      t = window.setTimeout(poke, 300)
    })
    m.observe(document.querySelector('.phone')!, { childList: true, subtree: true })
    return () => (clearTimeout(t), m.disconnect())
  }, [V])
  return null
}
