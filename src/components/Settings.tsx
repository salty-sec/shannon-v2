// Settings: how Shannon looks, the person's name and voice, their computers and the models on them, the tools they add, how conversations show, what makes a
// sound, the keyboard, and what this is.
import { useEffect, useRef, useState } from 'react'
import { forget } from '../voice'
import { api, type VoiceConfig } from '../api'
import { PALETTES } from '../appearance'
import { awake, look, profileHint, useMachines, worthShowing } from '../machines'
import { change, changeLook, settings, type Glass, type Settings as All } from '../settings'
import { chime } from '../sound'
import { onEscape, openGuide, say, saying, ui } from '../ui'
import { Buddy, COMPANIONS } from './Crew'
import { IconBell, IconChat, IconComputer, IconInfo, IconKeyboard, IconMic, IconPalette, IconPhone, IconPlug, IconPlus, IconX, Logo } from './icons'
import { VoiceStrip, useVoice } from './Mic'
import { PhoneLink } from './PhoneLink'
import { ServerSwitch, ServerTrouble } from './Servers'
import { Tools } from './Tools'

const SECTIONS: [string, string, typeof IconInfo][] = [
  ['look', 'Appearance', IconPalette],
  ['you', 'You and your voice', IconMic],
  ['computers', 'Computers and models', IconComputer],
  ['tools', 'Tools', IconPlug],
  ['phone', 'Phone', IconPhone],
  ['conversations', 'Conversations', IconChat],
  ['alerts', 'Sound and alerts', IconBell],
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
  [['Ctrl', 'M'], 'Talk instead of typing; again when you’re done'],
  [['Esc'], 'Stop the model, or drop what you were saying'],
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
export const Switch = ({ on, label, onChange }: { on: boolean; label: string; onChange: (on: boolean) => void }) => <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={() => onChange(!on)}><i /></button>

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
  const kept = awake.use()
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
      <p className="set-intro">Conversations and swarm agents can work on any of these. Shannon reaches the others over SSH, and each needs Betty installed. A model that says how it starts can be started from here, by you or by a swarm that needs it. <button className="link" onClick={() => openGuide('servers')}>How that works</button></p>
      <Row name="Keep them awake while agents work" what="None goes to sleep by itself in the middle of it. Closing the lid still puts a laptop to sleep."><Switch label="Keep computers awake while agents work" on={s.awake} onChange={(awake) => change({ awake })} /></Row>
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
            {kept[m.host]?.on && <p className="set-error plain">Kept awake: an agent is at work.</p>}
            {kept[m.host]?.why && <p className="set-error">It can’t be kept awake while an agent works: {kept[m.host].why}.</p>}
            {profiles.map((p) => (
              <div key={p.name} className="set-model"><i className={`dot ${p.up ? 'working still' : p.up === false ? 'down' : ''}`} /><span><b>{p.display ?? p.name}</b><small>{profileHint(p)}</small></span><code title={p.source}>{p.base_url}</code><ServerSwitch host={m.host} p={p} /><ServerTrouble host={m.host} p={p} /></div>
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
      <p className="set-intro">Models are Betty’s profiles: one small file each in <code>~/.config/betty/profiles</code> on the computer they’re used from. A profile whose <code>[server]</code> part says how its server is started and stopped gets a Start and a Stop here.</p>
    </>
  )
}

/** What the person is called, and the speech server that writes down what they say. */
function You({ s }: { s: All }) {
  const v = s.voice
  const set = (part: Partial<VoiceConfig>) => change({ voice: { ...v, ...part } })
  const [up, setUp] = useState<boolean | null>(null)
  const [said, setSaid] = useState('')
  const talk = useVoice(setSaid)
  const given = /^https?:\/\/./.test(v.url.trim())
  // Asked again whenever the address changes, and after talking (which starts it).
  useEffect(() => {
    setUp(null)
    if (!given) return
    const t = setTimeout(() => void api.voiceCheck(settings.get().voice).then(setUp, () => setUp(false)), 400)
    return () => clearTimeout(t)
  }, [v.url, given, said, talk.on])
  return (
    <>
      <Row name="What should Shannon call you?" what="The models are told this name, in conversations and in the swarm">
        <input className="input wide" value={s.you} maxLength={32} placeholder="Your name" aria-label="Your name" spellCheck={false} onChange={(e) => change({ you: e.target.value })} />
      </Row>
      <div className="label">Voice input</div>
      <p className="set-intro">Press the microphone in any message box, or <kbd>Ctrl</kbd> <kbd>M</kbd>, and talk: a speech-to-text server of yours writes it down where the cursor is. A recording is sent to this address and nowhere else, and it is never saved.</p>
      <Row name="Speech server" what="Its address. Any that answers OpenAI’s /v1/audio/transcriptions, such as whisper.cpp’s or CrispASR’s">
        <span className="with-dot">{given && <i className={`dot ${up ? 'working still' : up === false ? '' : 'starting'}`} title={up ? 'It answers' : up === false ? 'It isn’t running' : 'Asking…'} />}<input className="input wide" value={v.url} placeholder="http://127.0.0.1:8098" aria-label="Speech server’s address" spellCheck={false} onChange={(e) => set({ url: e.target.value })} /></span>
      </Row>
      <Row name="Command that starts it" what="Run when you begin to talk and nothing answers there. Leave it empty to start it yourself"><input className="input wide" value={v.start} aria-label="Command that starts it" spellCheck={false} onChange={(e) => set({ start: e.target.value })} /></Row>
      <Row name="Command that stops it" what="Run when Shannon closes, if Shannon started it"><input className="input wide" value={v.stop} aria-label="Command that stops it" spellCheck={false} onChange={(e) => set({ stop: e.target.value })} /></Row>
      <Row name="Model" what="Only for a server that has several"><input className="input wide" value={v.model} aria-label="Speech model" spellCheck={false} onChange={(e) => set({ model: e.target.value })} /></Row>
      {given && (
        <div className="try-voice">
          {talk.on ? <VoiceStrip onDone={() => void talk.done()} onDrop={() => void forget()} /> : <><button className="btn" onClick={() => (setSaid(''), void talk.press())}><IconMic size={14} /> Try it</button><span>{said ? `“${said}”` : up === false && !v.start.trim() ? 'Nothing answers there yet.' : 'Say something, and see it written down.'}</span></>}
        </div>
      )}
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
  const back = useRef<HTMLDivElement>(null)
  useEffect(() => onEscape(() => back.current, close), [])
  return (
    <div ref={back} className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && close()}>
      <div className="modal settings" role="dialog" aria-modal="true" aria-label="Settings">
        <nav aria-label="Settings sections">
          <h3>Settings</h3>
          {SECTIONS.map(([id, name, Icon]) => <button key={id} className={`side-item${at === id ? ' on' : ''}`} aria-current={at === id} onClick={() => ui.section.set(id)}><Icon size={15} /> <span className="side-text">{name}</span></button>)}
        </nav>
        <section>
          <header><h2>{SECTIONS.find(([id]) => id === at)?.[1]}</h2><button className="icon-btn" aria-label="Close settings" title="Close (Esc)" onClick={close}><IconX size={15} /></button></header>
          <div className="set-body">
            {at === 'look' && <Appearance s={s} />}
            {at === 'you' && <You s={s} />}
            {at === 'computers' && <Computers s={s} />}
            {at === 'tools' && <Tools s={s} />}
            {at === 'phone' && <PhoneLink>{(link, enable) => <Row name="Let my phone connect" what="Whenever Shannon is open"><Switch label="Let my phone connect" on={link.enabled} onChange={enable} /></Row>}</PhoneLink>}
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
                <Logo size={52} /><h2>Shannon</h2><p>Coding agents on your own computers and models. Open source, under the Apache 2.0 licence.</p>
                <dl><div><dt>Shannon</dt><dd>{about?.version ?? '…'}</dd></div><div><dt>Betty, the engine</dt><dd>{about ? (about.betty_version ?? 'not found') : '…'}</dd></div><div><dt>Betty’s program</dt><dd><code>{about?.betty}</code></dd></div><div><dt>Settings are kept in</dt><dd><code>{about?.config}</code></dd></div></dl>
              </div>
            )}
          </div>
        </section>
      </div>
    </div>
  )
}
