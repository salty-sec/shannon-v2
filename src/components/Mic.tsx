// Talking instead of typing: the strip that takes the place of a message box's buttons while it listens.
import { useEffect, useRef, useState } from 'react'
import { clock } from '../format'
import { openSettings, say } from '../ui'
import { finish, forget, full, levels, listen, voice, voiceReady } from '../voice'
import { IconCheck, IconX } from './icons'

/** Voice input for one box: `on` while it's this one that listens or waits, and what the microphone button does. */
export function useVoice(put: (said: string) => void) {
  const me = useRef(Symbol('box')).current
  const v = voice.use()
  const end = full.use()
  const on = v.by === me && v.state !== 'off'
  const latest = useRef(put)
  latest.current = put
  const done = async () => {
    try {
      const said = await finish(me)
      if (said) latest.current(said)
      else if (said === '') say('Nothing was heard.')
    } catch (e) {
      say(String(e))
    }
  }
  const press = async () => {
    if (on) return v.state === 'listening' ? done() : undefined
    if (!voiceReady()) {
      say('Voice input needs a speech server first: say where yours is.')
      return openSettings('you')
    }
    try {
      await listen(me)
    } catch (e) {
      say(String(e))
    }
  }
  useEffect(() => {
    if (end && on) void done()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [end])
  // A box that goes away stops listening.
  useEffect(() => () => void (voice.get().by === me && forget()), [me])
  return { on, state: v.state, press, done, drop: () => void forget() }
}

function Meter() {
  const l = levels.use()
  return <span className="meter" aria-hidden="true">{l.map((v, i) => <i key={i} style={{ transform: `scaleY(${0.08 + v * 0.92})`, opacity: 0.35 + (i / l.length) * 0.65 }} />)}</span>
}

export function VoiceStrip({ onDone, onDrop }: { onDone: () => void; onDrop: () => void }) {
  const v = voice.use()
  const [, tick] = useState(0)
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 500)
    return () => clearInterval(t)
  }, [])
  // Escape drops it, before it reaches anything else (it would stop the model), and Enter finishes it.
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' && !(e.key === 'Enter' && !e.shiftKey)) return
      e.preventDefault()
      e.stopImmediatePropagation()
      if (e.key === 'Escape') onDrop()
      else onDone()
    }
    window.addEventListener('keydown', keys, true)
    return () => window.removeEventListener('keydown', keys, true)
  })
  const listening = v.state === 'listening'
  return (
    <div className={`voice ${v.state}`} role="status">
      {listening ? <><i className="rec" /><Meter /></> : <><i className="spin" /><span className="grow">{v.starting ? 'Starting the speech server…' : 'Writing it down…'}</span></>}
      <time>{clock(Date.now() - v.since)}</time>
      <button className="btn" title="Forget it (Esc)" onClick={onDrop}><IconX size={13} /> Drop</button>
      {listening && <button className="btn yes" title="Write it down (Enter, or Ctrl+M)" onClick={onDone}><IconCheck size={14} /> Done</button>}
    </div>
  )
}
