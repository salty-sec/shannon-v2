// Home: say what you want and it starts, on the computer, folder and model picked under the message box; below, the
// person's computers and what each is running, and the swarm.
import { useEffect, useMemo, useState } from 'react'
import { open as browse } from '@tauri-apps/plugin-dialog'
import { api, type SwarmConfig } from '../api'
import { basename, plural, shortPath } from '../format'
import { lacksBetty, look, pick, profileHint, useMachines, worthShowing } from '../machines'
import { useRepoAt } from '../repo'
import { serverKey } from '../servers'
import { settings } from '../settings'
import { openGuide, openSettings, say } from '../ui'
import { Composer, type Picture } from './Composer'
import { Buddy } from './Crew'
import { IconApprove, IconBranch, IconChevron, IconComputer, IconFolder, IconGauge, IconPlus, IconSpark, IconSwarm } from './icons'
import { PickButton, PopupMenu, type MenuEntry } from './Menu'
import { NotRunning, ServerSwitch, ServerTrouble } from './Servers'
import type { SwarmView } from '../team'

export const MODES: [string, string, string][] = [
  ['default', 'Ask before changes', 'Each edit waits for you; commands run in the sandbox, or ask'],
  ['accept_edits', 'Accept edits', 'Edits in the project go ahead as well'],
  ['plan', 'Plan first', 'It reads and plans, and changes nothing until you agree'],
  ['full_access', 'Full access', 'No questions, and no sandbox'],
]

export interface Start {
  host: string
  cwd: string
  profile: string
  mode: string
  effort?: string
  /** In a git worktree of its own, for a folder in a repository. */
  apart?: boolean
  /** Folders worked in before, by computer. */
  folders?: Record<string, string[]>
}

const STARTERS: [string, string][] = [
  ['Explain this project', 'Look around this folder and explain what the project is, how it is laid out, and how to run it.'],
  ['Find and fix a bug', 'Read through the code, find a bug or something fragile, explain what is wrong, and fix it.'],
  ['Write the missing tests', 'Write tests for the most important code here, run them, and fix whatever they turn up.'],
  ['Build a page to look at', 'Build a small web page in this folder that I can see in the preview, then tell me what you made.'],
]

export function Home({ last, swarm, starting, onStart, onSwarm }: {
  last: Partial<Start>
  swarm: SwarmView
  starting: boolean
  onStart: (s: Start, text: string, pictures: Picture[], apart: boolean) => void
  onSwarm: () => void
}) {
  const conf = settings.use()
  const status = useMachines()
  const [host, setHost] = useState(last.host ?? '')
  const [folders, setFolders] = useState<Record<string, string>>({})
  const [wanted, setWanted] = useState(last.profile ?? '')
  const [mode, setMode] = useState(last.mode ?? 'default')
  const [effort, setEffort] = useState(last.effort ?? '')
  const [apart, setApart] = useState(last.apart ?? false)
  const [draft, setDraft] = useState<{ text: string }>()
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const [typing, setTyping] = useState(false)
  // What was used last arrives a moment after the window does.
  useEffect(() => {
    if (last.host !== undefined) setHost(last.host)
    if (last.profile) setWanted(last.profile)
    if (last.mode) setMode(last.mode)
    if (last.effort) setEffort(last.effort)
    if (last.apart !== undefined) setApart(last.apart)
  }, [last])

  const here = status[host]
  const offered = useMemo(() => worthShowing(here?.profiles ?? [], wanted), [here, wanted])
  const profile = pick(offered, wanted)
  const recent = last.folders?.[host] ?? (last.host === host && last.cwd ? [last.cwd] : [])
  const cwd = folders[host] ?? recent[0] ?? '~'
  const setCwd = (d: string) => setFolders((f) => ({ ...f, [host]: d }))
  const efforts = profile?.efforts ?? []
  const repo = useRepoAt(host, cwd, here?.state === 'up')
  // Before the first commit there is nothing to make a worktree from; and one that is a worktree has its place already.
  const branches = !!repo?.state?.head && !repo.worktree
  const left = repo?.state?.uncommitted ?? 0

  const folderMenu: MenuEntry[] = [
    ...recent.slice(0, 7).map((d) => ({ label: basename(d), hint: shortPath(d), checked: d === cwd, onSelect: () => setCwd(d) })),
    ...(recent.length ? ['separator' as const] : []),
    ...(host ? [] : [{ label: 'Browse…', onSelect: async () => {
      const d = await browse({ directory: true, multiple: false })
      if (typeof d === 'string') setCwd(d)
    } }]),
    { label: 'Type a path…', onSelect: () => setTyping(true) },
  ]
  const why = lacksBetty(here) ? `Betty isn’t installed on ${host ? 'that' : 'this'} computer yet (below)` : here?.state === 'away' ? `${conf.machines.find((m) => m.host === host)?.name ?? host} can’t be reached` : here?.state === 'signed-out' ? 'That computer needs you to sign in (below)' : ''

  return (
    <main className="main pane home">
      <div className="home-in">
        <div className="hello">
          {conf.companion !== 'none' && <Buddy who={conf.companion} mood={starting ? 'busy' : 'idle'} scale={3} hologram={conf.look.palette === 'cyberpunk'} />}
          <h1>What should we make{conf.you.trim() ? `, ${conf.you.trim()}` : ''}?</h1>
        </div>
        <Composer autoFocus draft={draft} sees={!!profile?.vision} disabled={starting}
          placeholder={starting ? 'Starting…' : why || `Ask ${profile?.display ?? 'a model'} to build, fix or explain something`}
          onSend={(text, pictures) => {
            setDraft({ text })
            if (!profile) return say(why || 'Pick a model first: none was found on that computer.')
            onStart({ host, cwd, profile: profile.name, mode, effort: efforts.includes(effort) ? effort : undefined, apart: branches ? apart : last.apart }, text, pictures, branches && apart)
          }}
          tools={
            <>
              <PickButton title="The computer it works on" icon={<IconComputer size={14} />} value={host} onChange={(h) => setHost(h)}
                options={conf.machines.map((m) => [m.host, m.name, machineHint(status[m.host])] as [string, string, string])} />
              {typing ? (
                <input className="path" autoFocus defaultValue={cwd} aria-label="Folder" spellCheck={false}
                  onBlur={(e) => (setCwd(e.target.value.trim() || '~'), setTyping(false))}
                  onKeyDown={(e) => (e.key === 'Enter' || e.key === 'Escape') && e.currentTarget.blur()} />
              ) : (
                <button className="pick" title={`The folder it works in: ${cwd}`} onClick={(e) => {
                  const r = e.currentTarget.getBoundingClientRect()
                  setMenu({ x: r.left, y: r.top - 6 })
                }}>
                  <IconFolder size={14} /> <span className="pick-label">{cwd === '~' ? 'Home folder' : basename(cwd)}</span> <IconChevron size={12} className="chev" />
                </button>
              )}
              {menu && <PopupMenu x={menu.x} y={menu.y} above entries={folderMenu} onClose={() => setMenu(null)} />}
              {branches && (
                <PickButton title="Where its changes go" icon={<IconBranch size={14} />} value={apart ? 'apart' : 'here'} onChange={(v) => setApart(v === 'apart')}
                  options={[
                    ['here', repo!.state!.branch ?? 'This folder', 'It works in your folder, on this branch'],
                    ['apart', 'Its own worktree', `A copy on a branch of its own. Your folder stays as it is until you bring the work in${left ? `. ${plural(left, 'file')} you haven’t committed won’t be in it` : ''}`],
                  ]} />
              )}
              {profile ? (
                <PickButton title="The model" icon={<IconSpark size={14} />} value={profile.name} onChange={setWanted}
                  options={offered.map((p) => [p.name, p.display ?? p.name, profileHint(p)] as [string, string, string])} />
              ) : (
                <span className="pick empty">{here?.state === 'checking' || !here ? 'Looking for models…' : 'No model'}</span>
              )}
              <PickButton title="What it may do without asking" icon={<IconApprove size={14} />} value={mode} options={MODES} onChange={setMode} />
              {efforts.length > 0 && (
                <PickButton title="How hard it thinks" icon={<IconGauge size={14} />} value={efforts.includes(effort) ? effort : (profile?.effort ?? efforts[0])} onChange={setEffort}
                  options={efforts.map((e) => [e, e[0].toUpperCase() + e.slice(1) + ' effort'] as [string, string])} />
              )}
            </>
          } />
        {profile && <NotRunning host={host} profile={profile.name} />}
        <div className="starters">
          {STARTERS.map(([name, text]) => (
            <button key={name} className="starter" title={text} onClick={() => setDraft({ text })}>{name}</button>
          ))}
        </div>
        <section>
          <div className="label row">Your computers <button className="link" onClick={() => openSettings('computers')}><IconPlus size={12} /> Add one</button></div>
          <div className="machines">
            {conf.machines.map((m) => <MachineCard key={m.host} name={m.name} host={m.host} status={status[m.host]} />)}
          </div>
        </section>
        <section>
          <div className="label">Work as a team</div>
          <SwarmTeaser swarm={swarm} onOpen={onSwarm} />
        </section>
      </div>
    </main>
  )
}

const machineHint = (s: ReturnType<typeof useMachines>[string] | undefined) =>
  !s || s.state === 'checking' ? 'checking…' : s.state === 'up' ? `${s.profiles.filter((p) => p.up).length || 'no'} models running` : s.state === 'signed-out' ? 'needs you to sign in' : 'can’t be reached'

function MachineCard({ name, host, status }: { name: string; host: string; status?: ReturnType<typeof useMachines>[string] }) {
  const profiles = worthShowing(status?.profiles ?? [])
  const state = status?.state ?? 'checking'
  // One line for what went wrong, though several profiles may share the server.
  const servers = profiles.filter((p, i) => profiles.findIndex((x) => serverKey(host, x) === serverKey(host, p)) === i)
  return (
    <div className={`machine ${state}`}>
      <div className="machine-top">
        <i className={`dot ${state === 'up' ? 'working still' : state === 'checking' ? 'starting' : 'down'}`} />
        <b>{name}</b>
        <small>{host || 'here'}</small>
      </div>
      {state === 'up' && profiles.map((p) => (
        <div key={p.name} className="machine-model" title={`${p.base_url}\n${profileHint(p)}`}>
          <span className={p.up === false ? 'off' : ''}>{p.display ?? p.name}</span>
          <ServerSwitch host={host} p={p} />
          <em className={p.up ? 'good' : ''}>{p.up ? 'running' : p.up === false ? 'off' : 'online'}</em>
        </div>
      ))}
      {state === 'up' && servers.map((p) => <ServerTrouble key={p.name} host={host} p={p} />)}
      {state === 'up' && !profiles.length && <p>No model yet. Start a model server on this computer, and it shows up here. <button className="link" onClick={() => openGuide('guide', 'Give it a model')}>How to do that</button></p>}
      {state === 'checking' && <p>Looking…</p>}
      {lacksBetty(status) && <p>Shannon can’t find Betty here, the program that runs its agents. <button className="link" onClick={() => openGuide('guide', 'Install Betty and Shannon')}>How to install it</button>, then <button className="link" onClick={() => void look(host, true)}>look again</button></p>}
      {(state === 'away' || state === 'signed-out') && !lacksBetty(status) && (
        <p title={status?.error}>
          {state === 'away' ? 'Can’t be reached. Is it awake?' : 'Needs your password.'}{' '}
          <button className="link" onClick={() => void look(host, true)}>{state === 'away' ? 'Try again' : 'Sign in'}</button>
        </p>
      )}
    </div>
  )
}

function SwarmTeaser({ swarm, onOpen }: { swarm: SwarmView; onOpen: () => void }) {
  const [team, setTeam] = useState<SwarmConfig['agents']>([])
  useEffect(() => void api.loadConfig<SwarmConfig>('swarm').then((c) => setTeam(c?.agents ?? [])), [])
  const agents = swarm.running ? Object.values(swarm.agents) : []
  return (
    <button className="swarm-teaser" onClick={onOpen}>
      <IconSwarm size={22} />
      <span>
        <b>{swarm.running ? 'The swarm is running' : team.length ? `A swarm of ${team.length}` : 'Set up a swarm'}</b>
        <small>
          {swarm.running
            ? agents.map((a) => `${a.name} is ${a.status}`).join(' · ')
            : team.length
              ? team.map((a) => `${a.name} on ${a.machine || a.host || 'this computer'}`).join(' · ')
              : 'Several agents, each on its own computer and model, sharing one task list and message board.'}
        </small>
      </span>
      <span className="btn">{swarm.running ? 'Watch' : 'Open'}</span>
    </button>
  )
}
