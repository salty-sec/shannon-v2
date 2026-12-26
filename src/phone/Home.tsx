// Home: say what you want and it starts, on the computer, folder and model picked under the message box. Below, what
// needs an answer, and every conversation that is open on the computer.
import { useEffect, useMemo, useState } from 'react'
import type { Profile, Summary } from '../api'
import { Buddy } from '../components/Crew'
import { Ring } from '../components/Gauge'
import { Logo, IconApprove, IconChevron, IconComputer, IconFolder, IconSpark, IconSwarm } from '../components/icons'
import { basename, shortPath, titleOf } from '../format'
import { pick, profileHint, worthShowing } from '../machines'
import { settings } from '../settings'
import { Composer } from './Composer'
import { home, type LinkStatus } from './link'
import { Choice, ago, go, type Option } from './parts'
import type { Known } from './useHome'

export const MODES: Option[] = [
  ['default', 'Ask before changes', 'Each edit waits for you; commands run in the sandbox, or ask'],
  ['accept_edits', 'Accept edits', 'Edits in the project go ahead as well'],
  ['plan', 'Plan first', 'It reads and plans, and changes nothing until you agree'],
  ['full_access', 'Full access', 'No questions, and no sandbox'],
]

const STARTERS: [string, string][] = [
  ['Explain this project', 'Look around this folder and explain what the project is, how it is laid out, and how to run it.'],
  ['Find and fix a bug', 'Read through the code, find a bug or something fragile, explain what is wrong, and fix it.'],
  ['Write the missing tests', 'Write tests for the most important code here, run them, and fix whatever they turn up.'],
  ['Make me a report', 'Look at what changed in this folder lately, write a short report about it, and send me the file.'],
]

export function Home({ known, link, offline, onError }: { known: Known; link: LinkStatus; offline: boolean; onError: (e: string) => void }) {
  const conf = settings.use()
  const all = useMemo(() => Object.values(known.sessions).sort((a, b) => Number(!!b.waiting) - Number(!!a.waiting) || Number(a.ended) - Number(b.ended) || b.at - a.at), [known.sessions])
  const [starting, setStarting] = useState(false)
  const agents = Object.values(known.swarm.agents)
  return (
    <main className="page home">
      <header className="brand-row">
        <span className="brand">
          <Logo size={24} /> Shannon
        </span>
        <span className="at-home">
          <i className={`dot ${offline ? 'down' : 'idle'}`} /> {link.computer}
        </span>
      </header>
      <div className="hello">
        {conf.companion !== 'none' && <Buddy who={conf.companion} mood={starting ? 'busy' : 'idle'} scale={4} hologram={conf.look.palette === 'cyberpunk'} />}
        <h1>What should we make{conf.you.trim() ? `, ${conf.you.trim()}` : ''}?</h1>
      </div>
      <Start known={known} offline={offline} starting={starting} setStarting={setStarting} onError={onError} />
      {known.swarm.running && (
        <button className="swarm-teaser" onClick={() => go('/swarm')}>
          <IconSwarm size={22} />
          <span>
            <b>The swarm is running</b>
            <small>{agents.map((a) => `${a.called || a.name} is ${a.status === 'idle' ? 'free' : a.status}`).join(' · ')}</small>
          </span>
          <IconChevron size={16} />
        </button>
      )}
      {all.length > 0 && <div className="label">Conversations</div>}
      <div className="talks">
        {all.map((s, i) => (
          <Talk key={s.id} s={s} i={i} />
        ))}
      </div>
      {known.loaded && !all.length && (
        <p className="none">
          <b>Nothing running</b>Conversations you start here or on your computer show up here.
        </p>
      )}
    </main>
  )
}

function Talk({ s, i }: { s: Summary; i: number }) {
  const state = s.ended ? '' : s.waiting ? 'stalled' : s.busy ? 'working' : 'idle'
  return (
    <button className={`talk${s.waiting ? ' needs' : s.busy ? ' works' : ''}${s.ended ? ' over' : ''}`} style={{ '--i': i } as React.CSSProperties} onClick={() => go(`/session/${s.id}`)}>
      <Ring used={s.context_used} max={s.context_max} size={38} width={3.5}>
        <i className={`dot ${state}`} />
      </Ring>
      <span className="grow">
        <span className="talk-top">
          <b>{s.topic ? titleOf(s.topic) : 'New conversation'}</b>
          <time>{ago(s.at)}</time>
        </span>
        <small>
          {s.title} · {s.model || s.profile}
          {s.host && ` · ${machine(s.host)}`}
        </small>
        {s.waiting ? <span className="talk-last needs">Needs you: {s.waiting.text}</span> : s.busy ? <span className="talk-last shimmer">Working…</span> : s.last && <span className="talk-last">{s.last.replace(/[*`#]/g, '')}</span>}
      </span>
    </button>
  )
}

export const machine = (host: string) => settings.get().machines.find((m) => m.host === host)?.name ?? (host || 'This computer')

function Start({ known, offline, starting, setStarting, onError }: { known: Known; offline: boolean; starting: boolean; setStarting: (on: boolean) => void; onError: (e: string) => void }) {
  const last = known.last
  const { machines } = settings.use()
  const [host, setHost] = useState('')
  const [folders, setFolders] = useState<Record<string, string>>({})
  const [wanted, setWanted] = useState('')
  const [mode, setMode] = useState('default')
  const [profiles, setProfiles] = useState<Record<string, Profile[] | string>>({})
  const [draft, setDraft] = useState<{ text: string }>()
  // What was used last, on any screen, is where the next one starts.
  useEffect(() => {
    if (last?.host !== undefined) setHost(last.host)
    if (last?.profile) setWanted(last.profile)
    if (last?.mode) setMode(last.mode)
  }, [last])
  useEffect(() => {
    if (offline || !known.loaded) return
    let live = true
    home.profiles(host).then(
      (l) => live && setProfiles((p) => ({ ...p, [host]: l })),
      (e) => live && setProfiles((p) => ({ ...p, [host]: String(e) })),
    )
    return () => void (live = false)
  }, [host, offline, known.loaded])

  const here = profiles[host]
  const offered = Array.isArray(here) ? worthShowing(here, wanted) : []
  const profile = pick(offered, wanted)
  const recent = last?.folders?.[host] ?? (last?.cwd && (last.host ?? '') === host ? [last.cwd] : [])
  const cwd = folders[host] ?? recent[0] ?? '~'
  const setCwd = (d: string) => setFolders((f) => ({ ...f, [host]: d }))
  const name = (d: string) => (d === '~' ? 'Home folder' : basename(d))

  const start = async (text: string) => {
    setDraft(undefined)
    if (!profile) return (setDraft({ text }), onError(typeof here === 'string' ? here : 'No model was found on that computer.'))
    setStarting(true)
    try {
      const id = await home.start({ cwd, profile: profile.name, mode, host })
      await home.send(id, { type: 'request', text })
      go(`/session/${id}`)
    } catch (e) {
      setDraft({ text })
      onError(String(e))
      setStarting(false)
    }
  }
  return (
    <>
      <Composer draft={draft} disabled={offline || starting} placeholder={starting ? 'Starting…' : `Ask ${profile?.display ?? 'a model'} to build something`} onSend={(text) => void start(text)}>
        {machines.length > 1 && (
          <Choice icon={<IconComputer size={15} />} title="Computer" value={host} onChange={setHost} options={machines.map((m) => [m.host, m.name, m.host || 'Where Shannon runs'])} />
        )}
        <Choice icon={<IconFolder size={15} />} title="Folder" value={cwd} onChange={setCwd} options={[...new Set([cwd, ...recent, '~'])].map((d) => [d, name(d), shortPath(d)])}
          more={(close) => <TypeOne label="Another folder" placeholder="~/code/my-project" onDone={(d) => (setCwd(d), close())} />} />
        {profile ? (
          <Choice icon={<IconSpark size={15} />} title="Model" value={profile.name} onChange={setWanted} options={offered.map((p) => [p.name, p.display ?? p.name, profileHint(p)])} />
        ) : (
          <span className="pick empty">{here === undefined ? 'Looking for models…' : 'No model'}</span>
        )}
        <Choice icon={<IconApprove size={15} />} title="What it may do" value={mode} onChange={setMode} options={MODES} />
      </Composer>
      <div className="starters">
        {STARTERS.map(([label, text]) => (
          <button key={label} className="starter" onClick={() => setDraft({ text })}>
            {label}
          </button>
        ))}
      </div>
    </>
  )
}

function TypeOne({ label, placeholder, onDone }: { label: string; placeholder: string; onDone: (t: string) => void }) {
  const [text, setText] = useState('')
  return (
    <form
      className="type-one"
      onSubmit={(e) => {
        e.preventDefault()
        if (text.trim()) onDone(text.trim())
      }}
    >
      <input className="input mono" aria-label={label} placeholder={placeholder} value={text} onChange={(e) => setText(e.target.value)} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      <button className="btn yes" disabled={!text.trim()}>
        Use it
      </button>
    </form>
  )
}
