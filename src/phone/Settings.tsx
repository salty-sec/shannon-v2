// How the phone looks, the computer it is paired with, and what it does while the app is closed.
import { useState } from 'react'
import { PALETTES } from '../appearance'
import { Buddy, COMPANIONS } from '../components/Crew'
import { IconComputer } from '../components/icons'
import { settings } from '../settings'
import { phone, type LinkStatus } from './link'
import { chosen, feel, pickPalette } from './look'
import { Bar, Segmented, Switch } from './parts'

export function Settings({ link, setLink }: { link: LinkStatus; setLink: (s: LinkStatus) => void }) {
  const [error, setError] = useState('')
  const [sure, setSure] = useState(false)
  const look = chosen.use()
  const { companion, look: { palette } } = settings.use()
  const choose = (choice: 'watch' | 'autosave') => (on: boolean) => {
    setError('')
    phone.choose(choice, on).then(setLink, (e) => setError(String(e)))
  }
  return (
    <>
      <Bar title="Settings" />
      <main className="page cards settings-page">
        <div className="label row">
          Palette
          {look.palette && <button className="link" onClick={() => (feel(), chosen.set((c) => ({ ...c, palette: null, companion: null })))}>Match {link.computer}</button>}
        </div>
        <div className="palettes" role="radiogroup" aria-label="Palette">
          {PALETTES.map(([id, name, what]) => (
            <button key={id} role="radio" aria-checked={palette === id} data-swatch={id} onClick={(e) => (feel(), pickPalette(id, e.clientX, e.clientY))}>
              <span className="palette-view"><i /><i /><i /><u /><s /></span>
              <b>{name}</b>
              <small>{what}</small>
            </button>
          ))}
        </div>
        <section className="card rows">
          <div className="set-row">
            <b>Theme</b>
            <Segmented label="Theme" value={look.theme} options={[['auto', 'Phone’s'], ['dark', 'Dark'], ['light', 'Light']]} onChange={(theme) => (void phone.theme(theme), chosen.set((c) => ({ ...c, theme })))} />
          </div>
          <label className="set-row">
            <b>Light</b>
            <input type="range" min={0} max={160} step={5} value={look.glow} aria-label="Light" onChange={(e) => chosen.set((c) => ({ ...c, glow: Number(e.target.value) }))} />
          </label>
          <Switch on={look.motion} label="Motion" hint="Transitions, the swarm’s wire, and your companion’s antics" onChange={(motion) => chosen.set((c) => ({ ...c, motion }))} />
        </section>
        <div className="label">Companion</div>
        <div className="companions" role="radiogroup" aria-label="Companion">
          {COMPANIONS.map(([id, name]) => (
            <button key={id} role="radio" aria-checked={companion === id} onClick={() => (feel(), chosen.set((c) => ({ ...c, companion: id })))}>
              <Buddy who={id} mood={companion === id ? 'busy' : 'idle'} scale={2} />
              <b>{name}</b>
            </button>
          ))}
          <button role="radio" aria-checked={companion === 'none'} onClick={() => (feel(), chosen.set((c) => ({ ...c, companion: 'none' })))}>
            <span className="nobody">–</span>
            <b>Nobody</b>
          </button>
        </div>
        <div className="label">Your computer</div>
        <section className="card rows">
          <div className="set-row">
            <span className="badge"><IconComputer size={18} /></span>
            <span className="grow">
              <b>{link.computer}</b>
              <small className="mono">{link.address}</small>
            </span>
            <span className="link-state"><i className={`dot ${link.status === 'connected' ? 'idle' : link.status === 'connecting' ? 'starting' : 'down'}`} /> {link.status === 'connected' ? 'Connected' : link.status === 'connecting' ? 'Connecting' : 'Not connected'}</span>
          </div>
          <Switch on={link.watch} label="Tell me when something needs me" hint="Stays connected while the app is closed, and notifies you about questions, finished work and new files. A quiet notification shows that it’s on." onChange={choose('watch')} />
          <Switch on={link.autosave} label="Save files as they arrive" hint="Puts what the agents send you straight into Downloads." onChange={choose('autosave')} />
        </section>
        {error && <p className="notice error" role="alert">{error}</p>}
        {sure ? (
          <section className="card ask">
            <div className="ask-text"><strong>Unpair from {link.computer}?</strong><span>You’ll need a new pairing code to connect again. To shut this phone out for good, also remove it in Shannon on your computer.</span></div>
            <div className="ask-row">
              <button className="btn danger" onClick={() => phone.forget()}>Unpair</button>
              <button className="btn" onClick={() => setSure(false)}>Keep it</button>
            </div>
          </section>
        ) : (
          <button className="btn" onClick={() => setSure(true)}>Unpair from {link.computer}</button>
        )}
      </main>
    </>
  )
}
