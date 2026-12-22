// The computer this phone is paired with, and what the phone does while the app is closed.
import { useState } from 'react'
import { phone, type LinkStatus } from './link'
import { Icon, Switch, Top } from './parts'

export function Settings({ link, setLink }: { link: LinkStatus; setLink: (s: LinkStatus) => void }) {
  const [error, setError] = useState('')
  const [sure, setSure] = useState(false)
  const choose = (choice: 'watch' | 'autosave') => (on: boolean) => {
    setError('')
    phone.choose(choice, on).then(setLink, (e) => setError(String(e)))
  }
  return (
    <>
      <Top title="Settings" />
      <main className="scroll form">
        <section className="panel">
          <div className="row">
            <span className="badge quiet">
              <Icon name="monitor" />
            </span>
            <span className="grow">
              <b>{link.computer}</b>
              <span className="dim small mono">{link.address}</span>
            </span>
            <span className={'small ' + (link.status === 'connected' ? 'good' : 'warn')}>{link.status === 'connected' ? 'Connected' : link.status === 'connecting' ? 'Connecting' : 'Not connected'}</span>
          </div>
        </section>
        <section className="panel">
          <Switch on={link.watch} label="Tell me when something needs me" hint="Stays connected while the app is closed, and notifies you about questions, finished work and new files. A quiet notification shows that it's on." onChange={choose('watch')} />
          <Switch on={link.autosave} label="Save files as they arrive" hint="Puts what the agents send you straight into Downloads." onChange={choose('autosave')} />
        </section>
        {error && (
          <p className="notice bad" role="alert">
            {error}
          </p>
        )}
        {sure ? (
          <div>
            <p className="hint">You'll need a new pairing code to connect again. To shut this phone out for good, also remove it in Shannon on your computer.</p>
            <div className="choices">
              <button className="btn danger" onClick={() => phone.forget()}>
                Unpair
              </button>
              <button className="btn" onClick={() => setSure(false)}>
                Keep it
              </button>
            </div>
          </div>
        ) : (
          <button className="btn" onClick={() => setSure(true)}>
            Unpair from {link.computer}
          </button>
        )}
      </main>
    </>
  )
}
