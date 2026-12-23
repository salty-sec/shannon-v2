// The list of conversations at home, the ones that need an answer first, and starting a new one.
import { useEffect, useState } from 'react'
import type { Profile, Summary } from '../api'
import { kTokens } from '../format'
import { home } from './link'
import { Empty, Icon, Top, ago, base, go } from './parts'
import type { Known } from './useHome'

function Row({ s }: { s: Summary }) {
  const state = s.ended ? 'ended' : s.waiting ? 'you' : s.busy ? 'work' : ''
  const said = { ended: 'Ended', you: 'Needs you', work: 'Working', '': 'Idle' }[state]
  return (
    <button className="item" onClick={() => go(`/session/${s.id}`)}>
      <span className={'dot ' + state} role="img" aria-label={said} />
      <span className="grow">
        <span className="line">
          <span className="name cut">{s.topic || 'New conversation'}</span>
          <time>{ago(s.at)}</time>
        </span>
        <span className="cut dim">
          {s.title} · {s.model || s.profile}
          {s.host && ` on ${s.host}`}
        </span>
        {s.waiting ? <span className="cut warn">{s.waiting.text}</span> : !s.busy && s.last && <span className="cut faint">{s.last.replace(/[*`]/g, '')}</span>}
      </span>
    </button>
  )
}

export function Sessions({ known }: { known: Known }) {
  const all = Object.values(known.sessions).sort((a, b) => b.at - a.at)
  const you = all.filter((s) => s.waiting)
  const rest = all.filter((s) => !s.waiting)
  return (
    <>
      <Top title="Sessions">
        <button className="tap filled" aria-label="New conversation" onClick={() => go('/new')}>
          <Icon name="plus" size={20} />
        </button>
      </Top>
      <main className="scroll list">
        {you.length > 0 && <h2 className="section">Needs you</h2>}
        {you.map((s) => (
          <Row key={s.id} s={s} />
        ))}
        {you.length > 0 && rest.length > 0 && <h2 className="section">Everything else</h2>}
        {rest.map((s) => (
          <Row key={s.id} s={s} />
        ))}
        {known.loaded && all.length === 0 && (
          <Empty title="Nothing running">
            <p>Conversations you start here or on your computer show up in this list.</p>
            <button className="btn primary" onClick={() => go('/new')}>
              New conversation
            </button>
          </Empty>
        )}
      </main>
    </>
  )
}

export const MODES: [string, string, string][] = [
  ['default', 'Ask before changes', 'Every edit waits for your yes.'],
  ['accept_edits', 'Allow edits', 'Files in the project change without asking.'],
  ['plan', 'Plan first', 'It looks around and plans, and changes nothing yet.'],
  ['full_access', 'Full access', 'No sandbox and no questions.'],
]

export function NewTalk({ last, offline }: { last: Known['last']; offline: boolean }) {
  const [host, setHost] = useState(last?.host ?? '')
  const [cwd, setCwd] = useState(last?.cwd ?? '')
  const [profile, setProfile] = useState(last?.profile ?? '')
  const [mode, setMode] = useState(last?.mode ?? 'default')
  const [profiles, setProfiles] = useState<Profile[] | null>(null)
  const [text, setText] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    if (offline) return
    let live = true
    setProfiles(null)
    setError('')
    const t = setTimeout(() => {
      home.profiles(host.trim()).then(
        (l) => {
          if (!live) return
          const good = l.filter((p) => !p.error)
          setProfiles(good)
          setProfile((p) => (good.some((x) => x.name === p) ? p : good[0]?.name ?? ''))
        },
        (e) => live && setError(String(e)),
      )
    }, 500)
    return () => {
      live = false
      clearTimeout(t)
    }
  }, [host, offline])
  const start = async () => {
    setBusy(true)
    setError('')
    try {
      const id = await home.start({ cwd: cwd.trim(), profile, mode, host: host.trim() })
      if (text.trim()) await home.send(id, { type: 'request', text: text.trim() })
      // Back from the conversation goes to the list, not to this form.
      location.replace(`#/session/${id}`)
    } catch (e) {
      setError(String(e))
      setBusy(false)
    }
  }
  return (
    <>
      <Top title="New conversation" back />
      <main className="scroll form">
        <label>
          What should it do?
          <textarea className="field" rows={4} value={text} onChange={(e) => setText(e.target.value)} placeholder="Add a rest timer between sets" />
        </label>
        <label>
          Project folder
          <input className="field mono" value={cwd} onChange={(e) => setCwd(e.target.value)} placeholder="~/code/my-project" autoCapitalize="none" autoCorrect="off" spellCheck={false} />
        </label>
        <label>
          Model
          <select className="field" value={profile} onChange={(e) => setProfile(e.target.value)} disabled={!profiles}>
            {!profiles && <option>{error ? 'No list' : 'Looking for models…'}</option>}
            {profiles?.map((p) => (
              <option key={p.name} value={p.name}>
                {p.display ?? p.name}
                {p.context ? ` · ${kTokens(p.context)}` : ''}
              </option>
            ))}
          </select>
        </label>
        <label>
          Permissions
          <select className="field" value={mode} onChange={(e) => setMode(e.target.value)}>
            {MODES.map(([m, l]) => (
              <option key={m} value={m}>
                {l}
              </option>
            ))}
          </select>
          <span className="hint">{MODES.find(([m]) => m === mode)?.[2]}</span>
        </label>
        <label>
          Computer
          <input className="field mono" value={host} onChange={(e) => setHost(e.target.value)} placeholder="The one Shannon runs on" autoCapitalize="none" autoCorrect="off" spellCheck={false} />
          <span className="hint">Or one it reaches over SSH, such as me@workstation.</span>
        </label>
        {error && (
          <p className="notice bad" role="alert">
            {error}
          </p>
        )}
        <button className="btn primary big" disabled={busy || offline || !cwd.trim() || !profile || !profiles} onClick={start}>
          {busy ? 'Starting…' : cwd.trim() ? `Start in ${base(cwd.trim())}` : 'Start'}
        </button>
      </main>
    </>
  )
}
