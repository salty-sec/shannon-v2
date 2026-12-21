// Starting a conversation: where (this computer or another over SSH), which folder, which model profile, which mode.
import { open } from '@tauri-apps/plugin-dialog'
import { useEffect, useState } from 'react'
import { api, type Profile } from '../api'
import { kTokens } from '../state'

export interface NewSessionChoice {
  host: string
  cwd: string
  profile: string
  profileInfo?: Profile
  mode: string
}

export function ProfilePicker({ host, value, onChange }: { host: string; value: string; onChange: (p: string, info?: Profile) => void }) {
  const [list, setList] = useState<Profile[] | null>(null)
  const [error, setError] = useState('')
  useEffect(() => {
    let live = true
    setList(null)
    setError('')
    const t = setTimeout(() => {
      api
        .profiles(host)
        .then((l) => {
          if (!live) return
          setList(l)
          if (!value && l.length) onChange(l[0].name, l[0])
          else onChange(value, l.find((p) => p.name === value))
        })
        .catch((e) => live && setError(String(e)))
    }, 400)
    return () => {
      live = false
      clearTimeout(t)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [host])
  if (error) return <div className="err">Couldn't list the profiles{host ? ` on ${host}` : ''}: {error}</div>
  if (!list) return <select className="select" disabled><option>Looking for profiles…</option></select>
  return (
    <select className="select" value={value} onChange={(e) => onChange(e.target.value, list.find((p) => p.name === e.target.value))}>
      {list.map((p) => (
        <option key={p.name} value={p.name} disabled={!!p.error}>
          {p.display ?? p.name} {p.context ? `· ${kTokens(p.context)}` : ''} {p.source === 'built in' ? '· built in' : ''}
        </option>
      ))}
    </select>
  )
}

export function NewSession({ last, onStart, onCancel }: { last: Partial<NewSessionChoice>; onStart: (c: NewSessionChoice) => void; onCancel: () => void }) {
  const [host, setHost] = useState(last.host ?? '')
  const [cwd, setCwd] = useState(last.cwd ?? '')
  const [profile, setProfile] = useState(last.profile ?? '')
  const [info, setInfo] = useState<Profile | undefined>()
  const [mode, setMode] = useState(last.mode ?? 'default')
  return (
    <div className="overlay" onClick={onCancel}>
      <div className="dialog" onClick={(e) => e.stopPropagation()}>
        <h3>New conversation</h3>
        <label className="field">
          Computer
          <input className="input" placeholder="This computer (or an SSH destination, such as me@workstation)" value={host} onChange={(e) => setHost(e.target.value)} />
        </label>
        <label className="field">
          Project folder{host ? ` on ${host}` : ''}
          <div style={{ display: 'flex', gap: 8 }}>
            <input className="input" style={{ flex: 1 }} placeholder="~/code/my-project" value={cwd} onChange={(e) => setCwd(e.target.value)} />
            {!host && (
              <button
                className="btn"
                onClick={async () => {
                  const d = await open({ directory: true, multiple: false })
                  if (typeof d === 'string') setCwd(d)
                }}
              >
                Browse…
              </button>
            )}
          </div>
        </label>
        <label className="field">
          Model
          <ProfilePicker host={host} value={profile} onChange={(p, i) => (setProfile(p), setInfo(i))} />
          {info && <span className="faint">{info.base_url} · {info.api}{info.vision ? ' · sees pictures' : ''}</span>}
        </label>
        <label className="field">
          Permission mode
          <select className="select" value={mode} onChange={(e) => setMode(e.target.value)}>
            <option value="default">Ask before changes</option>
            <option value="accept_edits">Allow edits in the project</option>
            <option value="plan">Plan first, then ask</option>
            <option value="full_access">Full access (no sandbox, no questions)</option>
          </select>
        </label>
        <div className="actions">
          <button className="btn ghost" onClick={onCancel}>
            Cancel
          </button>
          <button className="btn primary" disabled={!cwd.trim() || !profile} onClick={() => onStart({ host: host.trim(), cwd: cwd.trim(), profile, profileInfo: info, mode })}>
            Start
          </button>
        </div>
      </div>
    </div>
  )
}
