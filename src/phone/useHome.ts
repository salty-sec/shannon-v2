// What the phone knows of home: the conversations, the swarm, the files, and the one conversation on the screen.
// It is read whole after connecting, then kept up to date by what is pushed. Everything pushed has a number, and so
// has everything read, so what was already in the reading isn't added twice and nothing in between is lost.
import { useCallback, useEffect, useRef, useState } from 'react'
import type { BettyEvent, Summary, SwarmConfig } from '../api'
import { apply, fresh, type Conversation } from '../state'
import { fromSnapshot, noSwarm, swarmApply, type SwarmView } from '../team'
import { settings } from '../settings'
import { wear } from './look'
import { home, onPush, onStatus, phone, type HomeState, type LinkStatus, type Push, type SentFile } from './link'

export interface Known {
  loaded: boolean
  sessions: Record<string, Summary>
  swarm: SwarmView
  files: SentFile[]
  last: HomeState['last_session']
  savedSwarm: SwarmConfig | null
}

const nothing: Known = { loaded: false, sessions: {}, swarm: noSwarm, files: [], last: null, savedSwarm: null }

function read(s: HomeState): Known {
  return {
    loaded: true,
    sessions: Object.fromEntries(s.sessions.map((x) => [x.id, x])),
    swarm: s.swarm ? fromSnapshot(s.swarm) : noSwarm,
    files: [...s.files].sort((a, b) => b.ts - a.ts),
    last: s.last_session,
    savedSwarm: s.saved_swarm,
  }
}

function change(k: Known, p: Push): Known {
  switch (p.event) {
    case 'session': {
      const { [p.payload.id]: _, ...rest } = k.sessions
      return { ...k, sessions: p.payload.gone ? rest : { ...rest, [p.payload.id]: p.payload } }
    }
    case 'file':
      return k.files.some((f) => f.id === p.payload.id) ? k : { ...k, files: [p.payload, ...k.files] }
    case 'swarm':
      return { ...k, swarm: swarmApply(k.swarm, p.payload) }
    default:
      return k
  }
}

/** `open` is the conversation on the screen (`swarm:lead` for a swarm's agent), or null. */
export function useHome(open: string | null) {
  const [link, keepLink] = useState<LinkStatus | null>(null)
  // Answers and events can cross on their way here.
  const setLink = useCallback((s: LinkStatus) => keepLink((l) => (l && l.n > s.n ? l : s)), [])
  const [known, setKnown] = useState<Known>(nothing)
  const [talk, setTalk] = useState<{ id: string; c: Conversation } | null>(null)
  const [visible, setVisible] = useState(!document.hidden)
  // What arrives while a reading is on its way waits for it.
  const reading = useRef<Push[] | null>(null)
  const opening = useRef<{ id: string; wait: Push[] | null } | null>(null)
  const words = useRef<BettyEvent[]>([])
  const frame = useRef(0)

  const load = useCallback(async () => {
    const mine: Push[] = []
    reading.current = mine
    try {
      const s = await home.state()
      if (reading.current !== mine) return
      reading.current = null
      wear(s.settings)
      if (s.settings?.machines?.length) settings.set((x) => ({ ...x, machines: s.settings!.machines! }))
      setKnown(mine.filter((p) => 'seq' in p && p.seq > s.seq).reduce(change, read(s)))
    } catch {
      // The connection went; connecting again reads it anew.
      if (reading.current === mine) reading.current = null
    }
  }, [])

  const openTalk = useCallback(async (id: string) => {
    const mine = { id, wait: [] as Push[] | null }
    opening.current = mine
    words.current = []
    try {
      const h = await home.history(id)
      if (opening.current !== mine) return
      const later = (mine.wait ?? []).flatMap((p) => (p.event === 'betty-event' && p.seq > h.seq ? [p.payload.event] : []))
      mine.wait = null
      setTalk({ id, c: [...h.events, ...later].reduce(apply, fresh('')) })
    } catch {
      if (opening.current === mine) opening.current = null
    }
  }, [])

  useEffect(() => {
    phone.state().then(setLink)
    const flush = () => {
      frame.current = 0
      const batch = words.current
      const id = opening.current?.id
      words.current = []
      setTalk((t) => (t && t.id === id ? { id, c: batch.reduce(apply, t.c) } : t))
    }
    const offs = [
      onStatus(setLink),
      onPush((p) => {
        if (p.event === 'hello') return
        if (p.event === 'resync') {
          load()
          if (opening.current) openTalk(opening.current.id)
          return
        }
        if (p.event === 'betty-event') {
          const o = opening.current
          if (!o || o.id !== p.payload.session) return
          if (o.wait) o.wait.push(p)
          else {
            // Words arrive many times a second: they are added once a frame.
            words.current.push(p.payload.event)
            if (!frame.current) frame.current = requestAnimationFrame(flush)
          }
          return
        }
        reading.current?.push(p)
        setKnown((k) => (k.loaded ? change(k, p) : k))
      }),
    ]
    const seen = () => setVisible(!document.hidden)
    document.addEventListener('visibilitychange', seen)
    return () => {
      document.removeEventListener('visibilitychange', seen)
      offs.forEach((o) => o.then((f) => f()))
    }
  }, [load, openTalk])

  const connected = link?.status === 'connected'
  const unpaired = link?.status === 'unpaired'
  // Tell home what is on the screen, and read it (again) after connecting or coming back to the app.
  useEffect(() => {
    phone.focus(open, !visible)
  }, [open, visible])
  useEffect(() => {
    if (connected && visible) load()
  }, [connected, visible, load])
  useEffect(() => {
    if (!open) {
      opening.current = null
      setTalk(null)
    } else if (connected && visible) openTalk(open)
  }, [open, connected, visible, openTalk])
  useEffect(() => {
    if (unpaired) setKnown(nothing)
  }, [unpaired])

  const forgetFile = useCallback((id: string) => {
    home.removeFile(id).then(() => setKnown((k) => ({ ...k, files: k.files.filter((f) => f.id !== id) })))
  }, [])

  return { link, setLink, known, talk: talk && talk.id === open ? talk.c : null, forgetFile }
}
