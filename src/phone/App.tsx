// Shannon on a phone: the desktop's look (its palettes, its lights, its companions) around screens made for a thumb.
// Home, the swarm, the files the agents send, and the settings are on four tabs. Screens are addresses (#/session/…),
// so Android's back gesture works on them.
import { useEffect, useState } from 'react'
import { IconFile, IconGear, IconHome, IconSwarm } from '../components/icons'
import { plural } from '../format'
import { settings } from '../settings'
import { needsYou } from '../state'
import { home, phone, onSaved } from './link'
import { Say, go, swap } from './parts'
import { Files, type Saves } from './Files'
import { Home } from './Home'
import { Pair } from './Pair'
import { Changes, Details, Session } from './Session'
import { Settings } from './Settings'
import { AgentTalk, SwarmScreen } from './SwarmScreen'
import { useHome } from './useHome'
import { keepFindable } from './findable'
import { feel } from './look'

const TABS = [
  ['#/', IconHome, 'Home'],
  ['#/swarm', IconSwarm, 'Swarm'],
  ['#/files', IconFile, 'Files'],
  ['#/settings', IconGear, 'Settings'],
] as const

const depth = (route: string) => route.split('/').filter((p) => p && p !== '#').length
const tabOf = (route: string) => TABS.findIndex(([to]) => to === route)
/** How a screen comes in: from the right going deeper, from the left coming back, and to the side between tabs. */
function way(from: string, to: string): string {
  const [a, b] = [tabOf(from), tabOf(to)]
  if (a >= 0 && b >= 0) return a === b ? '' : b > a ? 'next' : 'before'
  if (a >= 0) return 'deeper'
  if (b >= 0) return 'back'
  return depth(to) >= depth(from) ? 'deeper' : 'back'
}

function useRoute() {
  const [at, setAt] = useState({ route: location.hash || '#/', way: '' })
  useEffect(() => {
    const f = () => setAt((was) => (location.hash === was.route ? was : { route: location.hash || '#/', way: way(was.route, location.hash || '#/') }))
    addEventListener('hashchange', f)
    return () => removeEventListener('hashchange', f)
  }, [])
  return at
}

export default function App() {
  const { route, way } = useRoute()
  const [, screen = '', id = '', part = ''] = route.split('/').map(decodeURIComponent)
  const open = screen === 'session' && id ? id : screen === 'swarm' && id ? `swarm:${id}` : null
  const h = useHome(open)
  const [error, setError] = useState('')
  const [saves, setSaves] = useState<Saves>({})
  const { look } = settings.use()

  useEffect(() => keepFindable(document.body), [])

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
  useEffect(() => {
    setError('')
    window.ShannonEdges?.fresh?.()
  }, [route])

  if (!h.link) return null

  /** Says what went wrong, if anything did, and whether it went well. */
  const attempt = (p: Promise<unknown>): Promise<boolean> => {
    setError('')
    return p.then(() => true, (e) => (setError(String(e)), false))
  }
  const send = (session: string, message: Record<string, unknown>) => attempt(home.send(session, message))
  const summary = h.known.sessions[id]
  const offline = h.link.status !== 'connected'
  const all = Object.values(h.known.sessions)
  const waiting = all.filter((s) => s.waiting).length

  let body
  if (!h.link.paired) body = <Pair why={h.link.why} onPaired={h.setLink} />
  else if (screen === 'session' && part === 'changes') body = <Changes c={h.talk} session={id} saves={saves} setSaves={setSaves} />
  else if (screen === 'session' && part === 'details') body = <Details s={summary} c={h.talk} send={(m) => send(id, m)} end={() => void attempt(home.end(id).then(() => swap('#/')))} />
  else if (screen === 'session') body = <Session s={summary} c={h.talk} known={h.known.loaded} send={(m) => send(id, m)} offline={offline} />
  else if (screen === 'swarm' && id) body = <AgentTalk name={id} known={h.known} c={h.talk} />
  else if (screen === 'swarm') body = <SwarmScreen known={h.known} offline={offline} attempt={attempt} />
  else if (screen === 'files') body = <Files known={h.known} saves={saves} setSaves={setSaves} forget={h.forgetFile} />
  else if (screen === 'settings') body = <Settings link={h.link} setLink={h.setLink} />
  else body = <Home known={h.known} link={h.link} offline={offline} onError={setError} />

  // The lights behind everything move while a model works, and warm up when something needs the person.
  const agents = Object.values(h.known.swarm.agents)
  const mood = !h.link.paired
    ? ''
    : open
      ? h.talk?.busy
        ? needsYou(h.talk) ? 'waits' : 'works'
        : ''
      : screen === 'swarm'
        ? agents.some((a) => a.question?.to === 'person') ? 'waits' : agents.some((a) => a.status === 'working') ? 'works' : ''
        : screen === '' ? (waiting ? 'waits' : all.some((s) => s.busy) ? 'works' : '') : ''
  const tab = h.link.paired ? tabOf(route) : -1
  return (
    <div className={`app phone ${mood}`} data-look={look.palette}>
      <div className="lights" aria-hidden="true"><i /><i /><i /></div>
      <Say {...news(h.known, screen, id, part)} />
      <div className={`screen ${way}${tab >= 0 ? ' tabbed' : ''}`} key={h.link.paired ? route : 'pair'}>
        {body}
      </div>
      <div className="toasts">
        {h.link.paired && offline && (
          <button className="toast" onClick={() => phone.retry()}>
            {h.link.status === 'connecting' ? <i className="spin" /> : <i className="dot down" />}
            <span role="status">{h.link.status === 'connecting' ? `Connecting to ${h.link.computer}…` : h.link.why || 'Not connected.'}</span>
            {h.link.status === 'offline' && <b>Try again</b>}
          </button>
        )}
        {error && (
          <button className="toast bad" role="alert" onClick={() => setError('')}>
            <span>{error}</span>
            <b>Close</b>
          </button>
        )}
      </div>
      <nav className={`tabbar${tab < 0 ? ' away' : ''}`} aria-label="Main" aria-hidden={tab < 0} style={{ '--at': Math.max(0, tab) } as React.CSSProperties}>
        <i className="tab-glow" />
        {TABS.map(([to, Icon, label], i) => {
          const n = i === 0 ? waiting : 0
          return (
            <button key={to} className={i === tab ? 'here' : ''} aria-current={i === tab ? 'page' : undefined} tabIndex={tab < 0 ? -1 : undefined} onClick={() => i !== tab && (feel(), swap(to))}>
              <span className="pip">
                <Icon size={22} />
                {n > 0 && <i aria-label={`${n} waiting for you`}>{n}</i>}
              </span>
              {label}
            </button>
          )
        })}
      </nav>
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
  const n = Object.values(known.sessions).filter((s) => s.waiting).length
  return { text: 'Home screen' + (n ? `, ${n} waiting for you` : '') }
}
