// Shannon v2: the window. A slim title bar; the sidebar; whatever is in view (home, a conversation, the swarm); and the
// side panel. This file holds what the rest shows: the conversations, the swarm, and what's saved.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api, onBetty, onSession, onSwarm, type BettyEvent, type SwarmConfig } from './api'
import { PALETTES } from './appearance'
import { CommandPalette, type Command } from './components/CommandPalette'
import type { Picture } from './components/Composer'
import { Home, type Start } from './components/Home'
import { Confirm } from './components/Menu'
import { Panel } from './components/Panel'
import { GoBack } from './components/GoBack'
import { Guide } from './components/Guide'
import { RoomQuestion, ServerQuestion, ServerSetup } from './components/Servers'
import { SessionView, type SessionMeta } from './components/SessionView'
import { Settings } from './components/Settings'
import { Sidebar, type SavedHere } from './components/Sidebar'
import { Swarm } from './components/Swarm'
import { Edges, TitleBar } from './components/TitleBar'
import { IconNote, IconChat, IconGauge, IconGear, IconHome, IconMic, IconPalette, IconPower, IconPanelRight, IconPhone, IconPlug, IconSidebar, IconSwarm, IconUndo, IconX } from './components/icons'
import { ago, titleOf } from './format'
import { followAwake, look, machines, pick } from './machines'
import { useRepo, worktreeName } from './repo'
import { changeLook, machineName, settings } from './settings'
import { using, wantStart, wantStop } from './servers'
import { chime } from './sound'
import { answered, apply, fresh, fromEnd, fromLog, type Conversation } from './state'
import { fromSnapshot, merge, naming, noSwarm, swarmApply, type SwarmView } from './team'
import { openGuide, dismiss, openPanel, openSettings, say, ui } from './ui'

/** Get the person's attention, when Shannon isn't what they're looking at. */
function call(title: string, body: string) {
  if (document.hasFocus()) return
  const s = settings.get()
  if (s.notify) void api.notify(title, body).catch(() => {})
  if (s.sound) chime()
}

/** For when no conversation is in view. */
const nothing = fresh()

export default function App() {
  const [sessions, setSessions] = useState<SessionMeta[]>([])
  const [convs, setConvs] = useState<Record<string, Conversation>>({})
  const [saved, setSaved] = useState<SavedHere[]>([])
  const [active, setActive] = useState('home')
  const [last, setLast] = useState<Partial<Start>>({})
  const [swarm, setSwarm] = useState<SwarmView>(noSwarm)
  const [starting, setStarting] = useState(false)
  const [closing, setClosing] = useState(false)
  /** A folder that isn't there yet, and what to go on with if it's to be made. */
  const [missing, setMissing] = useState<{ start: Start; go: () => void } | null>(null)
  /** Going back to before a request: in which conversation, how many requests from the end, and since when Betty was asked. */
  const [going, setGoing] = useState<{ id: string; back: number; text: string } | null>(null)
  const [draft, setDraft] = useState<{ id: string; text: string }>()
  const swarmOn = useRef(false)
  const reachable = machines.use()
  const conf = settings.use()
  const sidebar = ui.sidebar.use()
  const panel = ui.panel.use()
  const tab = ui.tab.use()
  const dialog = ui.dialog.use()
  const toasts = ui.toasts.use()
  // What handlers that outlive a render read.
  const now = useRef({ sessions, convs, swarm, active })
  now.current = { sessions, convs, swarm, active }

  useEffect(followAwake, [])

  // Betty's events arrive in bursts while a model streams: they are folded in once a frame.
  const queue = useRef<[string, BettyEvent][]>([])
  useEffect(() => {
    let frame = 0
    const flush = () => {
      frame = 0
      const batch = queue.current
      queue.current = []
      setConvs((prev) => {
        const next = { ...prev }
        for (const [s, e] of batch) next[s] = apply(next[s] ?? fresh(), e)
        return next
      })
    }
    const off = onBetty((s, e) => {
      queue.current.push([s, e])
      // A window that isn't showing gets no frames, and the swarm in it still has to keep up.
      if (!frame) frame = document.hidden ? window.setTimeout(flush, 200) : requestAnimationFrame(flush)
      if (e.type === 'ready' && e.session) setSessions((all) => all.map((m) => (m.id === s ? { ...m, saved: e.session } : m)))
      if (s.startsWith('swarm:')) return
      const title = now.current.sessions.find((m) => m.id === s)?.title ?? 'A conversation'
      if (e.type === 'approval_request') call('Shannon needs you', `${title}: ${e.summary}`)
      if (e.type === 'question') call('A question for you', `${title}: ${e.question}`)
      if (e.type === 'plan_ready') call('A plan is ready', title)
      if (e.type === 'turn_end' && e.reason !== 'cancelled') call('Finished', title)
    })
    // While a swarm runs (from the moment Start is pressed until Stop), its events are folded in, even ones that
    // arrive before the snapshot Start returns.
    const off2 = onSwarm((e) => {
      // A phone can start and stop the swarm too.
      if (e.type === 'started' || e.type === 'stopped') swarmOn.current = e.type === 'started'
      else if (!swarmOn.current) return
      setSwarm((v) => swarmApply(v.running ? v : { ...noSwarm, running: true }, e))
      if (e.type === 'message' && e.message.to === 'person') {
        const from = naming(now.current.swarm.agents, '')(e.message.from)
        call(e.message.kind === 'question' ? `${from} has a question for you` : `${from} wrote to you`, e.message.text.slice(0, 200))
      }
    })
    // Conversations that a phone starts, names with its first request, or ends.
    const off3 = onSession((s) => {
      if (s.gone) {
        setSessions((all) => all.filter((x) => x.id !== s.id))
        setActive((a) => (a === s.id ? 'home' : a))
        return
      }
      setConvs((all) => (all[s.id] ? all : { ...all, [s.id]: fresh(s.mode) }))
      setSessions((all) => {
        const known = all.find((x) => x.id === s.id)
        if (!known) return [{ id: s.id, title: s.topic ? titleOf(s.topic) : s.title, cwd: s.cwd, profile: s.profile, host: s.host, mode: s.mode, live: true }, ...all]
        return known.title === s.title && s.topic ? all.map((x) => (x === known ? { ...x, title: titleOf(s.topic) } : x)) : all
      })
    })
    void api.swarmState().then((s) => {
      if (!s) return
      swarmOn.current = true
      setSwarm(fromSnapshot(s))
    })
    void api.loadConfig<Partial<Start>>('last-session').then((l) => l && setLast(l))
    return () => {
      void off.then((f) => f())
      void off2.then((f) => f())
      void off3.then((f) => f())
    }
  }, [])

  // The conversations saved on each computer that can be reached, read again when one of them changes here.
  const up = conf.machines.filter((m) => m.host === '' || reachable[m.host]?.state === 'up').map((m) => m.host).join('\n')
  const ended = sessions.filter((s) => !convs[s.id]?.busy).length
  useEffect(() => {
    let gone = false
    for (const host of up.split('\n')) {
      api.savedSessions(host).then(
        (list) => {
          if (gone) return
          // The swarm's agents keep logs too; they belong to the swarm.
          const mine = list.filter((s) => s.requests > 0 && s.first.trim() && !s.first.startsWith('New on the board for you'))
          setSaved((all) => [...all.filter((s) => s.host !== host), ...mine.map((s) => ({ ...s, host }))].sort((a, b) => b.changed - a.changed))
        },
        () => {},
      )
    }
    return () => void (gone = true)
  }, [up, ended])

  // Whose model would go if a server were stopped: the conversations and the swarm's agents that use it.
  useEffect(() => {
    using.by = (host, servers) => {
      const { sessions, swarm } = now.current
      const uses = (h: string, profile: string) => {
        const p = machines.get()[h]?.profiles.find((x) => x.name === profile || x.display === profile)
        return h === host && !!p && servers.some((s) => s.base_url === p.base_url)
      }
      return [
        ...(swarm.running ? Object.values(swarm.agents) : []).filter((a) => a.status !== 'stopped' && a.status !== 'down' && uses(a.host, a.profile)).map((a) => `${a.called} (in the swarm)`),
        ...sessions.filter((s) => s.live && uses(s.host, s.profile)).map((s) => `“${s.title}”`),
      ]
    }
  }, [])

  const send = useCallback((id: string, message: Record<string, unknown>) => void api.send(id, message).catch((e) => say(String(e))), [])

  const request = useCallback((id: string, text: string, pictures: Picture[]) => {
    const words = text || 'Look at this.'
    setConvs((p) => ({ ...p, [id]: { ...(p[id] ?? fresh()), waiting: [...(p[id]?.waiting ?? []), words] } }))
    send(id, { type: 'request', text: words, ...(pictures.length ? { images: pictures.map(({ media_type, data }) => ({ media_type, data })) } : {}) })
  }, [send])

  const begin = useCallback(async (s: Start, text: string, pictures: Picture[], apart: boolean, make = false) => {
    setStarting(true)
    try {
      if (!(await api.folder(s.host, s.cwd, make))) {
        setMissing({ start: s, go: () => void begin(s, text, pictures, false, true) })
        return setStarting(false)
      }
      const id = await api.startSession({ cwd: s.cwd, profile: s.profile, mode: s.mode, host: s.host, person: settings.get().you, worktree: apart ? worktreeName(text) : undefined })
      const p = machines.get()[s.host]?.profiles.find((x) => x.name === s.profile)
      setSessions((all) => [{ id, title: titleOf(text || 'Pictures'), cwd: s.cwd, profile: p?.display ?? s.profile, host: s.host, mode: s.mode, live: true, worktree: apart, sees: p?.vision }, ...all.filter((m) => m.id !== id)])
      setConvs((all) => ({ ...all, [id]: { ...(all[id] ?? fresh(s.mode)), mode: s.mode } }))
      setActive(id)
      if (s.effort && s.effort !== p?.effort) send(id, { type: 'command', text: `/effort ${s.effort}` })
      request(id, text, pictures)
      setLast((l) => {
        const folders = { ...l.folders, [s.host]: [s.cwd, ...(l.folders?.[s.host] ?? []).filter((d) => d !== s.cwd)].slice(0, 8) }
        const keep = { ...s, folders }
        void api.saveConfig('last-session', keep)
        return keep
      })
    } catch (e) {
      say(String(e))
    }
    setStarting(false)
  }, [request, send])

  const openSaved = useCallback(async (s: SavedHere) => {
    const id = `saved:${s.host}:${s.id}`
    if (now.current.sessions.some((m) => m.id === id)) return setActive(id)
    try {
      const c = fromLog(await api.savedSession(s.host, s.id))
      const p = machines.get()[s.host]?.profiles.find((x) => x.display === s.model || x.name === s.model)
      setConvs((all) => ({ ...all, [id]: c }))
      setSessions((all) => [{ id, title: titleOf(s.first), cwd: s.cwd, profile: s.model, host: s.host, mode: 'default', live: false, saved: s.id, worktree: !!s.worktree, sees: p?.vision }, ...all.filter((m) => m.id !== id)])
      setActive(id)
    } catch (e) {
      say(String(e))
    }
  }, [])

  /** Start a Betty that carries on a conversation whose own isn't running. Returns its new id. */
  const wake = useCallback(async (meta: SessionMeta): Promise<string | undefined> => {
    const status = machines.get()[meta.host] ?? (await look(meta.host, true))
    const p = pick(status.profiles, status.profiles.find((x) => x.display === meta.profile || x.name === meta.profile)?.name)
    if (!p) return void say(status.error ?? 'There’s no model to carry it on with.')
    if (p.display !== meta.profile && p.name !== meta.profile) say(`${meta.profile} isn’t there, so ${p.display ?? p.name} carries it on.`, 'good')
    try {
      const old = now.current.convs[meta.id] ?? fresh()
      const mode = old.mode || meta.mode
      const id = await api.startSession({ cwd: meta.cwd, profile: p.name, mode, host: meta.host, resume: meta.saved, person: settings.get().you })
      // Its Betty may have spoken already: what it said goes after what was there.
      setConvs(({ [meta.id]: _, ...all }) => {
        const since = all[id]
        return { ...all, [id]: since ? { ...old, ...since, items: [...old.items, ...since.items], calls: old.calls, used: old.used, mode } : { ...old, ended: undefined, info: null, mode } }
      })
      setSessions((all) => all.filter((m) => m.id !== id).map((m) => (m.id === meta.id ? { ...m, id, live: true, sees: p.vision, profile: p.display ?? p.name } : m)))
      setActive(id)
      return id
    } catch (e) {
      say(String(e))
    }
  }, [])
  const carryOn = useCallback(async (meta: SessionMeta, text: string, pictures: Picture[]) => {
    const id = await wake(meta)
    if (id) request(id, text, pictures)
  }, [wake, request])

  /** Ask what going back to before a request would do; the box shows it. */
  const goBack = useCallback(async (meta: SessionMeta, item: string) => {
    const c = now.current.convs[meta.id]
    const it = c?.items.find((x) => x.id === item)
    if (!c || it?.kind !== 'user') return
    const back = fromEnd(c.items, item)
    const id = meta.live && !c.ended ? meta.id : await wake(meta)
    if (!id) return
    setConvs((all) => ({ ...all, [id]: { ...(all[id] ?? fresh()), plan: undefined } }))
    setGoing({ id, back, text: it.text })
    send(id, { type: 'command', text: `/rewind -${back} --look` })
  }, [wake, send])

  const end = useCallback(async (id: string) => {
    if (now.current.sessions.find((s) => s.id === id)?.live) await api.stopSession(id).catch(() => {})
    setSessions((all) => all.filter((s) => s.id !== id))
    setConvs(({ [id]: _, ...rest }) => rest)
    setActive((a) => (a === id ? 'home' : a))
  }, [])

  /** Delete a conversation's worktree: Betty has to be out of it first. */
  const discard = async (meta: SessionMeta, cwd: string) => {
    if (meta.live) await api.stopSession(meta.id).catch(() => {})
    try {
      const r = await api.repoDiscard(meta.host, cwd)
      if (r.error) say(r.error.why)
      else {
        say('The worktree is gone.', 'good')
        await end(meta.id)
      }
    } catch (e) {
      say(String(e))
    }
  }

  const startSwarm = async (config: SwarmConfig, task: string) => {
    swarmOn.current = true
    try {
      const snap = fromSnapshot(await api.swarmStart({ ...config, person: settings.get().you }))
      setSwarm((v) => merge(snap, v))
      const lead = config.agents.find((a) => a.role === 'coordinator') ?? config.agents[0]
      if (task) await api.swarmPost(lead.name, task)
    } catch (e) {
      swarmOn.current = false
      setSwarm(noSwarm)
      throw e
    }
  }
  // A new name for the person reaches a swarm at work once they've finished typing it.
  useEffect(() => {
    if (!swarm.running) return
    const t = setTimeout(() => void api.swarmRename('person', conf.you.trim()).catch(() => {}), 1500)
    return () => clearTimeout(t)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [conf.you])
  const stopSwarm = async () => {
    swarmOn.current = false
    await api.swarmStop().catch((e) => say(String(e)))
    setSwarm(noSwarm)
    setConvs((all) => Object.fromEntries(Object.entries(all).filter(([id]) => !id.startsWith('swarm:'))))
  }

  const working = () => Object.entries(now.current.convs).filter(([id, c]) => c.busy && !id.startsWith('swarm:')).length
  const close = (sure = false) => {
    if (!sure && (working() || now.current.swarm.running)) return setClosing(true)
    void api.quit()
  }

  // The keyboard, wherever the focus is.
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      const { sessions, active, convs } = now.current
      if (e.key === 'Escape' && !e.defaultPrevented && !ui.dialog.get() && !document.querySelector('.popup-menu, .modal-backdrop') && convs[active]?.busy) return send(active, { type: 'cancel' })
      if (!e.ctrlKey || e.altKey || e.shiftKey) return
      const act: Record<string, () => void> = {
        n: () => setActive('home'),
        k: () => ui.dialog.set(ui.dialog.get() === 'commands' ? null : 'commands'),
        ',': () => openSettings('look'),
        '/': () => openSettings('shortcuts'),
        b: () => ui.sidebar.set(!ui.sidebar.get()),
        '\\': () => ui.panel.set(!ui.panel.get()),
        '0': () => setActive('swarm'),
      }
      const go = act[e.key.toLowerCase()] ?? (/^[1-9]$/.test(e.key) && sessions[Number(e.key) - 1] ? () => setActive(sessions[Number(e.key) - 1].id) : undefined)
      if (go) (e.preventDefault(), go())
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [send])
  useEffect(() => {
    if (dialog === 'shortcuts') openSettings('shortcuts')
  }, [dialog])

  const commands = useMemo((): Command[] => {
    if (dialog !== 'commands') return []
    const list: Command[] = [
      { id: 'new', group: 'Go to', title: 'New conversation', keys: ['Ctrl', 'N'], icon: <IconHome size={15} />, keywords: 'home start chat', run: () => setActive('home') },
      { id: 'swarm', group: 'Go to', title: 'Swarm', hint: swarm.running ? 'running' : 'set up a team', keys: ['Ctrl', '0'], icon: <IconSwarm size={15} />, keywords: 'agents team board', run: () => setActive('swarm') },
    ]
    for (const s of sessions) list.push({ id: `s-${s.id}`, group: 'Open conversations', title: s.title, hint: machineName(s.host), icon: <IconChat size={15} />, keywords: s.cwd, run: () => setActive(s.id) })
    const c = convs[active]
    if (c) {
      const live = sessions.find((s) => s.id === active)?.live
      for (const [tab, name] of [['tasks', 'Tasks'], ['context', 'Context'], ['changes', 'Changed files'], ['preview', 'Preview']] as const) list.push({ id: `tab-${tab}`, group: 'This conversation', title: `Show ${name.toLowerCase()}`, icon: <IconPanelRight size={15} />, run: () => openPanel(tab) })
      if (live && !c.busy) {
        list.push({ id: 'compact', group: 'This conversation', title: 'Compact it', hint: 'a summary takes its place', icon: <IconGauge size={15} />, run: () => send(active, { type: 'command', text: '/compact' }) })
        list.push({ id: 'undo', group: 'This conversation', title: 'Undo the last request…', hint: 'and what it did to the files', icon: <IconUndo size={15} />, run: () => {
          const last = c.items.findLast((it) => it.kind === 'user')
          const meta = sessions.find((s) => s.id === active)
          if (last && meta) void goBack(meta, last.id)
        } })
      }
    }
    list.push(
      { id: 'settings', group: 'Shannon', title: 'Settings', keys: ['Ctrl', ','], icon: <IconGear size={15} />, keywords: 'preferences options', run: () => openSettings('look') },
      { id: 'you', group: 'Shannon', title: 'You and your voice', icon: <IconMic size={15} />, keywords: 'name called microphone speech dictate talk', run: () => openSettings('you') },
      { id: 'guide', group: 'Shannon', title: 'Guide', icon: <IconNote size={15} />, keywords: 'help docs manual how documentation start model server swarm crash', run: () => openGuide('guide') },
      { id: 'computers', group: 'Shannon', title: 'Computers and models', icon: <IconGear size={15} />, keywords: 'ssh add machine server', run: () => openSettings('computers') },
      { id: 'tools', group: 'Shannon', title: 'Add tools', hint: 'MCP servers', icon: <IconPlug size={15} />, keywords: 'mcp server registry plugin connector extension', run: () => openSettings('tools') },
      { id: 'phone', group: 'Shannon', title: 'Your phone', icon: <IconPhone size={15} />, keywords: 'android pair link vpn', run: () => openSettings('phone') },
      { id: 'sidebar', group: 'Shannon', title: ui.sidebar.get() ? 'Hide the sidebar' : 'Show the sidebar', keys: ['Ctrl', 'B'], icon: <IconSidebar size={15} />, run: () => ui.sidebar.set(!ui.sidebar.get()) },
    )
    // Every model that can be started or stopped from here.
    for (const m of conf.machines)
      for (const p of machines.get()[m.host]?.profiles ?? []) {
        const act = p.up === false && p.server?.start ? 'Start' : p.up && p.server?.stop ? 'Stop' : ''
        if (act) list.push({ id: `m-${m.host}-${p.name}`, group: 'Models', title: `${act} ${p.display ?? p.name}`, hint: m.name, icon: <IconPower size={15} />, keywords: 'server run', run: () => (act === 'Start' ? wantStart : wantStop)(m.host, p) })
      }
    for (const [id, name, what] of PALETTES) list.push({ id: `p-${id}`, group: 'Palette', title: name, hint: what, swatch: id, current: conf.look.palette === id, keywords: 'colour color theme', run: () => changeLook({ palette: id }) })
    for (const [id, name] of [['clear', 'Clear glass'], ['frosted', 'Frosted glass'], ['solid', 'No glass']] as const) list.push({ id: `g-${id}`, group: 'Glass', title: name, icon: <IconPalette size={15} />, current: conf.look.glass === id, keywords: 'transparent see-through', run: () => changeLook({ glass: id }) })
    for (const [id, name] of [['dark', 'Dark theme'], ['light', 'Light theme'], ['auto', 'Theme as the system']] as const) list.push({ id: `t-${id}`, group: 'Theme', title: name, icon: <IconPalette size={15} />, current: conf.look.theme === id, run: () => changeLook({ theme: id }) })
    const shown = new Set(sessions.map((s) => s.saved))
    for (const s of saved.filter((x) => !shown.has(x.id)).slice(0, 60)) list.push({ id: `h-${s.host}-${s.id}`, group: 'Saved conversations', title: titleOf(s.first), hint: `${ago(s.changed * 1000)}, ${machineName(s.host)}`, icon: <IconChat size={15} />, keywords: `${s.cwd} ${s.model}`, run: () => void openSaved(s) })
    return list
  }, [dialog, sessions, saved, active, convs, swarm.running, conf, send, openSaved, goBack])

  const meta = sessions.find((s) => s.id === active)
  const c = meta ? (convs[meta.id] ?? fresh(meta.mode)) : undefined
  const max = meta ? c?.info?.context || reachable[meta.host]?.profiles.find((p) => p.display === meta.profile || p.name === meta.profile)?.context || 0 : 0
  const repo = useRepo(meta?.host ?? '', c ?? nothing, panel && tab === 'changes')
  const ask = (text: string, pictures: Picture[] = []) => {
    if (meta && c) meta.live && !c.ended ? request(meta.id, text, pictures) : void carryOn(meta, text, pictures)
  }
  const command = (text: string) => {
    if (!meta) return
    // A conversation that isn't running remembers the choice for when it is.
    if (!meta.live) return /^\/mode (\w+)/.test(text) ? setConvs((p) => ({ ...p, [meta.id]: { ...p[meta.id], mode: text.slice(6) } })) : undefined
    send(meta.id, { type: 'command', text })
  }

  return (
    <div className="app">
      <div className="lights" aria-hidden="true"><i /><i /><i /></div>
      <Edges />
      <TitleBar onClose={() => close()} />
      <div className="columns">
        {sidebar && <Sidebar active={active} sessions={sessions} saved={saved} convs={convs} swarm={swarm} onOpen={setActive} onOpenSaved={(s) => void openSaved(s)} onRename={(id, title) => setSessions((all) => all.map((s) => (s.id === id ? { ...s, title } : s)))} onEnd={(id) => void end(id)} />}
        {active === 'swarm' ? (
          <Swarm view={swarm} convs={convs} onStart={startSwarm} onStop={() => void stopSwarm()} />
        ) : meta && c ? (
          <>
            <SessionView key={meta.id} meta={meta} c={c} max={max} repo={repo} onEnd={() => void end(meta.id)} onCommand={command}
              onSend={ask} draft={draft?.id === meta.id ? draft : undefined}
              onStop={() => send(meta.id, { type: 'cancel' })}
              answers={{
                back: c.busy || c.waiting.length ? undefined : (id) => void goBack(meta, id),
                redo: c.cut && !c.busy ? () => (send(meta.id, { type: 'command', text: '/redo' }), setDraft({ id: meta.id, text: '' })) : undefined,
                approve: (id, answer, reason) => send(meta.id, { type: 'approval', id, answer, ...(reason ? { reason } : {}) }),
                answer: (id, text) => {
                  send(meta.id, { type: 'answer', id, text })
                  setConvs((p) => ({ ...p, [meta.id]: answered(p[meta.id], id, Array.isArray(text) ? text.join(', ') : text) }))
                },
                plan: (id, answer, feedback) => {
                  send(meta.id, { type: 'plan', id, answer, ...(feedback ? { feedback } : {}) })
                  const said = answer === 'keep_planning' ? `Keep planning: ${feedback}` : answer === 'go' ? 'Go, asking before changes' : 'Go ahead'
                  setConvs((p) => ({ ...p, [meta.id]: answered(p[meta.id], id, said) }))
                },
              }} />
            {panel && <Panel session={meta.id} host={meta.host} title={meta.title} live={meta.live && !c.ended} c={c} max={max} repo={repo} onCommand={command} onAsk={ask} onDiscard={() => discard(meta, c.info?.cwd ?? meta.cwd)} />}
          </>
        ) : (
          <Home last={last} swarm={swarm} starting={starting} onStart={(s, text, pictures, apart) => void begin(s, text, pictures, apart)} onSwarm={() => setActive('swarm')} />
        )}
      </div>
      {dialog === 'settings' && <Settings />}
      <ServerSetup />
      <ServerQuestion />
      <RoomQuestion />
      <Guide />
      {dialog === 'commands' && <CommandPalette commands={commands} onClose={() => ui.dialog.set(null)} />}
      {going && convs[going.id] && (
        <GoBack text={going.text} requests={going.back} plan={convs[going.id].plan} onCancel={() => setGoing(null)}
          onGo={(files) => {
            send(going.id, { type: 'command', text: `/rewind -${going.back}${files ? '' : ' --keep-files'}` })
            setDraft({ id: going.id, text: going.text })
            setGoing(null)
          }} />
      )}
      {missing && (
        <Confirm title="Make this folder?" action="Make it and start" danger={false} onCancel={() => setMissing(null)} onConfirm={() => (setMissing(null), missing.go())}
          body={<p>There’s no <code>{missing.start.cwd}</code> on {machineName(missing.start.host)} yet.</p>} />
      )}
      {closing && (
        <Confirm title="Close Shannon?" action="Close" onCancel={() => setClosing(false)} onConfirm={() => close(true)}
          body={<p>{swarm.running ? 'The swarm is running, and it stops with Shannon.' : 'A model is still working, and it stops with Shannon.'} Conversations are saved and can be carried on.</p>} />
      )}
      <div className="toasts" role="status">
        {toasts.map((t) => <div key={t.id} className={`toast ${t.tone}`}><span>{t.text}</span><button className="icon-btn tiny" aria-label="Dismiss" onClick={() => dismiss(t.id)}><IconX size={12} /></button></div>)}
      </div>
    </div>
  )
}
