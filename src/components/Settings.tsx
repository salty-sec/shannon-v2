// Settings: how Shannon looks, the person's computers and the models on them, how conversations show, what makes a
// sound, the keyboard, and what this is.
import { useEffect, useState } from 'react'
import { api } from '../api'
import { PALETTES } from '../appearance'
import { look, profileHint, useMachines, worthShowing } from '../machines'
import { change, changeLook, settings, type Glass, type Settings as All } from '../settings'
import { chime } from '../sound'
import { say, saying, ui } from '../ui'
import { Buddy, COMPANIONS } from './Crew'
import { IconChat, IconComputer, IconInfo, IconKeyboard, IconMic, IconPalette, IconPlus, IconX, Logo } from './icons'

const SECTIONS: [string, string, typeof IconInfo][] = [
  ['look', 'Appearance', IconPalette],
  ['computers', 'Computers and models', IconComputer],
  ['conversations', 'Conversations', IconChat],
  ['alerts', 'Sound and alerts', IconMic],
  ['shortcuts', 'Shortcuts', IconKeyboard],
  ['about', 'About', IconInfo],
]

export const SHORTCUTS: [string[], string][] = [
  [['Ctrl', 'N'], 'A new conversation'],
  [['Ctrl', 'K'], 'Search conversations and commands'],
  [['Ctrl', ','], 'Settings'],
  [['Ctrl', 'B'], 'Show or hide the sidebar'],
  [['Ctrl', '\\'], 'Show or hide the side panel'],
  [['Ctrl', '1–9'], 'Go to an open conversation'],
  [['Ctrl', '0'], 'Go to the swarm'],
  [['Esc'], 'Stop the model'],
  [['Enter'], 'Send'],
  [['Shift', 'Enter'], 'Start a new line'],
  [['/'], "Betty's commands, at the start of a message"],
]

export function Segmented<T extends string>({ value, options, label, onChange }: { value: T; options: [T, string][]; label: string; onChange: (v: T) => void }) {
  return (
    <div className="segmented" role="radiogroup" aria-label={label}>
      {options.map(([v, name]) => <button key={v} role="radio" aria-checked={v === value} onClick={() => onChange(v)}>{name}</button>)}
    </div>
  )
}
const Switch = ({ on, label, onChange }: { on: boolean; label: string; onChange: (on: boolean) => void }) => <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={() => onChange(!on)}><i /></button>

function Row({ name, what, children }: { name: string; what?: string; children: React.ReactNode }) {
  return <div className="set-row"><div><b>{name}</b>{what && <small>{what}</small>}</div>{children}</div>
}

const GLASS: [Glass, string, string][] = [
  ['clear', 'Clear', 'Your desktop shows through, softly blurred'],
  ['frosted', 'Frosted', 'A hint of what’s behind'],
  ['solid', 'Solid', 'Nothing shows through'],
]

function Appearance({ s }: { s: All }) {
  const l = s.look
  return (
    <>
      <div className="palettes" role="radiogroup" aria-label="Palette">
        {PALETTES.map(([id, name, what]) => (
          <button key={id} role="radio" aria-checked={l.palette === id} className="palette" data-swatch={id} onClick={() => changeLook({ palette: id })}>
            <span className="palette-view"><i /><i /><i /><u /><s /></span>
            <b>{name}</b><small>{what}</small>
          </button>
        ))}
      </div>
      <Row name="Theme"><Segmented label="Theme" value={l.theme} options={[['auto', 'As the system'], ['dark', 'Dark'], ['light', 'Light']]} onChange={(theme) => changeLook({ theme })} /></Row>
      <div className="glasses" role="radiogroup" aria-label="Glass">
        {GLASS.map(([id, name, what]) => (
          <button key={id} role="radio" aria-checked={l.glass === id} className={`glass-pick ${id}`} onClick={() => changeLook({ glass: id })}><span><i /></span><b>{name}</b><small>{what}</small></button>
        ))}
      </div>
      <Row name="Light" what="How strong the coloured lights behind the glass are"><label className="slide"><input type="range" min={0} max={160} step={5} value={l.glow} aria-label="Light" onChange={(e) => changeLook({ glow: Number(e.target.value) })} /><span>{l.glow}%</span></label></Row>
      <Row name="Text size"><label className="slide"><input type="range" min={12} max={18} step={1} value={l.text} aria-label="Text size" onChange={(e) => changeLook({ text: Number(e.target.value) })} /><span>{l.text} px</span></label></Row>
      <Row name="Motion" what="Transitions, the swarm’s wire, and your companion’s antics"><Switch label="Motion" on={l.motion} onChange={(motion) => changeLook({ motion })} /></Row>
      <div className="label">Companion</div>
      <div className="companions" role="radiogroup" aria-label="Companion">
        {COMPANIONS.map(([id, name, what]) => (
          <button key={id} role="radio" aria-checked={s.companion === id} onClick={() => change({ companion: id })}><Buddy who={id} mood={s.companion === id ? 'busy' : 'idle'} scale={2} /><b>{name}</b><small>{what}</small></button>
        ))}
        <button role="radio" aria-checked={s.companion === 'none'} onClick={() => change({ companion: 'none' })}><span className="nobody">–</span><b>Nobody</b><small>just the words</small></button>
      </div>
    </>
  )
}

function Computers({ s }: { s: All }) {
  const status = useMachines(10_000)
  const [name, setName] = useState('')
  const [host, setHost] = useState('')
  const add = () => {
    const h = host.trim()
    if (!h) return
    if (s.machines.some((m) => m.host === h)) return say('That computer is already on the list.')
    change({ machines: [...s.machines, { name: name.trim() || h.split('@').pop()!, host: h }] })
    setName('')
    setHost('')
    void look(h, true)
  }
  return (
    <>
      <p className="set-intro">Conversations and swarm agents can work on any of these. Shannon reaches the others over SSH, and each needs Betty installed.</p>
      {s.machines.map((m, i) => {
        const st = status[m.host]
        const profiles = worthShowing(st?.profiles ?? [])
        return (
          <div key={m.host} className="set-machine">
            <div className="set-machine-top">
              <i className={`dot ${st?.state === 'up' ? 'working still' : !st || st.state === 'checking' ? 'starting' : 'down'}`} />
              <input className="input bare" value={m.name} aria-label="Its name in Shannon" onChange={(e) => change({ machines: s.machines.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)) })} />
              <code>{m.host || 'here'}</code>
              <span className="grow" />
              <button className="btn" onClick={() => void look(m.host, true)}>{st?.state === 'signed-out' ? 'Sign in' : 'Check'}</button>
              {m.host && <button className="icon-btn" aria-label={`Remove ${m.name}`} title="Take it off the list" onClick={() => change({ machines: s.machines.filter((_, j) => j !== i) })}><IconX size={14} /></button>}
            </div>
            {(st?.state === 'away' || st?.state === 'signed-out') && <p className="set-error">{st.state === 'signed-out' ? 'It needs you to sign in.' : st.error}</p>}
            {profiles.map((p) => (
              <div key={p.name} className="set-model"><i className={`dot ${p.up ? 'working still' : p.up === false ? 'down' : ''}`} /><span><b>{p.display ?? p.name}</b><small>{profileHint(p)}</small></span><code title={p.source}>{p.base_url}</code></div>
            ))}
            {st?.state === 'up' && !profiles.length && <p className="set-error plain">No model profiles of yours there yet.</p>}
          </div>
        )
      })}
      <div className="set-add">
        <input className="input" placeholder="Name, such as Workstation" value={name} aria-label="Name" onChange={(e) => setName(e.target.value)} />
        <input className="input" placeholder="you@computer" value={host} aria-label="SSH destination" spellCheck={false} onChange={(e) => setHost(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && add()} />
        <button className="btn yes" disabled={!host.trim()} onClick={add}><IconPlus size={13} /> Add</button>
      </div>
      <p className="set-intro">Models are Betty’s profiles: one small file each in <code>~/.config/betty/profiles</code> on the computer they’re used from.</p>
    </>
  )
}

export function Settings() {
  const s = settings.use()
  const at = ui.section.use()
  const [about, setAbout] = useState<Awaited<ReturnType<typeof api.about>>>()
  const close = () => ui.dialog.set(null)
  useEffect(() => {
    if (at === 'about') void saying(api.about().then(setAbout))
  }, [at])
  useEffect(() => {
    const keys = (e: KeyboardEvent) => e.key === 'Escape' && close()
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [])
  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && close()}>
      <div className="modal settings" role="dialog" aria-modal="true" aria-label="Settings">
        <nav aria-label="Settings sections">
          <h3>Settings</h3>
          {SECTIONS.map(([id, name, Icon]) => <button key={id} className={`side-item${at === id ? ' on' : ''}`} aria-current={at === id} onClick={() => ui.section.set(id)}><Icon size={15} /> <span className="side-text">{name}</span></button>)}
        </nav>
        <section>
          <header><h2>{SECTIONS.find(([id]) => id === at)?.[1]}</h2><button className="icon-btn" aria-label="Close settings" title="Close (Esc)" onClick={close}><IconX size={15} /></button></header>
          <div className="set-body">
            {at === 'look' && <Appearance s={s} />}
            {at === 'computers' && <Computers s={s} />}
            {at === 'conversations' && (
              <>
                <Row name="The model’s thinking" what="Local models often think at length before they act"><Segmented label="Thinking" value={s.thinking} options={[['live', 'Show it live'], ['folded', 'Keep it folded'], ['hidden', 'Leave it out']]} onChange={(thinking) => change({ thinking })} /></Row>
                <Row name="Preview follows the work" what="When the model writes a page, the preview opens it by itself"><Switch label="Preview follows the work" on={s.follow} onChange={(follow) => change({ follow })} /></Row>
                <p className="set-intro">The computer, folder, model, permissions and effort you last used are what the next conversation starts with.</p>
              </>
            )}
            {at === 'alerts' && (
              <>
                <Row name="Notifications" what="When a model finishes or needs you, and Shannon isn’t in front"><Switch label="Notifications" on={s.notify} onChange={(notify) => change({ notify })} /></Row>
                <Row name="Chime" what="A soft two-note sound along with it"><span className="with-try">{s.sound && <button className="link" onClick={chime}>Hear it</button>}<Switch label="Chime" on={s.sound} onChange={(sound) => (change({ sound }), sound && chime())} /></span></Row>
              </>
            )}
            {at === 'shortcuts' && <dl className="keys">{SHORTCUTS.map(([keys, what]) => <div key={what}><dt>{keys.map((k) => <kbd key={k}>{k}</kbd>)}</dt><dd>{what}</dd></div>)}</dl>}
            {at === 'about' && (
              <div className="about">
                <Logo size={52} /><h2>Shannon</h2><p>Coding agents on your own computers and models. Open source, under the MIT licence.</p>
                <dl><div><dt>Shannon</dt><dd>{about?.version ?? '…'}</dd></div><div><dt>Betty, the engine</dt><dd>{about ? (about.betty_version ?? 'not found') : '…'}</dd></div><div><dt>Betty’s program</dt><dd><code>{about?.betty}</code></dd></div><div><dt>Settings are kept in</dt><dd><code>{about?.config}</code></dd></div></dl>
              </div>
            )}
          </div>
        </section>
      </div>
    </div>
  )
}
