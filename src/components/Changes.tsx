// The Changes tab: the files that changed, and what to do with them. In a git repository it shows what git sees, so what
// commands changed is there too, with a way to commit it, and for a conversation in a worktree of its own, to bring its
// work into the person's folder. Anywhere else it shows what the model edited and wrote.
import { useMemo, useState } from 'react'
import { api, type Repo, type RepoFile, type RepoStuck } from '../api'
import { basename, plural, shortPath } from '../format'
import { branchName, patchLines, readRepo } from '../repo'
import type { Changed } from '../state'
import { say } from '../ui'
import { IconBranch, IconChevron, IconMore } from './icons'
import { Confirm, PopupMenu } from './Menu'
import { Diff } from './Transcript'

export function ChangesTab({ files, cwd, host, title, repo, busy, onAsk, onDiscard }: {
  /** What the model edited and wrote, for a folder without git. */
  files: Changed[]
  cwd?: string
  host: string
  /** The conversation's, for a first idea of what to call a commit. */
  title: string
  repo: Repo | undefined
  busy: boolean
  /** Ask the model something. */
  onAsk: (text: string) => void
  /** End the conversation, and delete its worktree. */
  onDiscard: () => Promise<void>
}) {
  if (repo?.repository && repo.state && cwd) return <RepoChanges key={cwd} repo={repo} state={repo.state} cwd={cwd} host={host} title={title} busy={busy} onAsk={onAsk} onDiscard={onDiscard} />
  if (!files.length) return <div className="tab"><p className="none"><b>No files changed</b>Each file the model edits or writes shows here, with what changed in it.</p></div>
  return (
    <div className="tab flush">
      <Totals files={files} />
      <Files files={files} shown={(f) => shortPath(f.path, cwd)} body={(f) => f.changes.map((ch) => <Diff key={ch.id} before={ch.before} after={ch.after} />)} />
    </div>
  )
}

function Totals({ files, more }: { files: { added: number; removed: number }[]; more?: boolean }) {
  const added = files.reduce((n, f) => n + f.added, 0)
  const removed = files.reduce((n, f) => n + f.removed, 0)
  return <div className="big-line pad"><b>{more ? `More than ${files.length} files` : plural(files.length, 'file')} changed</b><span className="counts"><ins>+{added}</ins><del>−{removed}</del></span></div>
}

function Files<T extends { path: string; added: number; removed: number }>({ files, shown, body, mark }: { files: T[]; shown: (f: T) => string; body: (f: T) => React.ReactNode; mark?: (f: T) => React.ReactNode }) {
  const [open, setOpen] = useState<string | null>(null)
  const now = open ?? files[0]?.path
  return files.map((f) => (
    <div key={f.path} className={`changed${now === f.path ? ' open' : ''}`}>
      <button onClick={() => setOpen(now === f.path ? '' : f.path)} aria-expanded={now === f.path}>
        <IconChevron size={12} className="chev" /><code title={f.path}>{shown(f)}</code>
        {mark?.(f)}
        <span className="counts">{f.added > 0 && <ins>+{f.added}</ins>}{f.removed > 0 && <del>−{f.removed}</del>}</span>
      </button>
      {now === f.path && body(f)}
    </div>
  ))
}

const HOW: Partial<Record<RepoFile['how'], string>> = { added: 'new', deleted: 'deleted', renamed: 'renamed', conflict: 'unsettled' }

function Patch({ f }: { f: RepoFile }) {
  const lines = useMemo(() => (f.patch ? patchLines(f.patch) : []), [f.patch])
  if (f.binary) return <p className="changed-note">It isn’t text, so there are no lines to show.</p>
  if (f.patch === undefined) return <p className="changed-note"><i className="spin" /> Reading what changed…</p>
  if (!lines.length) return <p className="changed-note">{f.from ? `It was called ${f.from}. Nothing in it changed.` : 'It is empty.'}</p>
  return (
    <div className="diff">
      {lines.map((l, i) => (l.kind === 'gap' ? <div key={i} className="gap">⋯</div> : <div key={i} className={l.kind}><span>{l.kind === 'add' ? '+' : l.kind === 'del' ? '−' : ' '}</span>{l.text}</div>))}
    </div>
  )
}

/** Asked of the model when both sides changed the same lines. */
const settling = (into: string, files: string[]) =>
  `Merge ${into} into your branch and settle the conflicts${files.length ? ` in ${files.join(', ')}` : ''}, keeping what both sides meant. Look at what changed on ${into} first (git log and git diff). Then run the project’s checks, and commit the merge.`

function RepoChanges({ repo, state, cwd, host, title, busy, onAsk, onDiscard }: { repo: Repo; state: NonNullable<Repo['state']>; cwd: string; host: string; title: string; busy: boolean; onAsk: (text: string) => void; onDiscard: () => Promise<void> }) {
  const own = repo.worktree
  const into = repo.into ?? undefined
  const [message, setMessage] = useState<string | null>(null)
  const [doing, setDoing] = useState<'' | 'commit' | 'bring' | 'discard'>('')
  const [stuck, setStuck] = useState<RepoStuck | null>(null)
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const [sure, setSure] = useState(false)
  const unsaved = state.uncommitted > 0
  const words = message ?? title.replace(/[….]+$/, '')
  const nothing = !state.files.length && !state.commits.length

  const run = async (what: 'commit' | 'bring') => {
    setDoing(what)
    setStuck(null)
    try {
      const r = what === 'commit' ? await api.repoCommit(host, cwd, words) : await api.repoBring(host, cwd, unsaved ? words : '')
      if (r.error) setStuck(r.error)
      else {
        setMessage(null)
        if ('brought' in r && r.brought) say(`The work is in ${r.brought.into} now, in ${basename(own!.of)}.`, 'good')
        else say('Committed.', 'good')
      }
    } catch (e) {
      setStuck({ why: String(e) })
    }
    await readRepo(host, cwd, true)
    setDoing('')
  }

  return (
    <>
      <div className="tab flush">
        <div className="repo-line" title={own ? `A worktree of its own, on the branch ${own.branch}\n${cwd}` : state.top}>
          <IconBranch size={14} />
          {own ? <span><b>{branchName(own.branch)}</b>{own.from ? ` from ${own.from}` : ''}</span> : <span><b>{state.branch ?? `No branch${state.head ? `, at ${state.head}` : ''}`}</b></span>}
          {state.unfinished && <em className="bad">{state.unfinished} not finished</em>}
        </div>
        {nothing ? (
          <p className="none"><b>{own ? 'Nothing changed yet' : 'Nothing to commit'}</b>{own ? `What it changes stays in its worktree, apart from your folder, until you bring it in.` : 'Every file that changes in this folder shows here, whoever changed it.'}</p>
        ) : (
          <>
            {state.files.length > 0 && <Totals files={state.files} more={state.more} />}
            <Files files={state.files} shown={(f) => f.path} body={(f) => <Patch f={f} />} mark={(f) => HOW[f.how] && <small className={f.how === 'conflict' ? 'bad' : undefined}>{HOW[f.how]}</small>} />
            {state.commits.length > 0 && (
              <section className="commits">
                <div className="label">{plural(state.commits.length, 'commit')}</div>
                <ol>{state.commits.map((k) => <li key={k.id}><code>{k.id}</code><span>{k.subject}</span></li>)}</ol>
              </section>
            )}
          </>
        )}
      </div>
      {(!nothing || own) && (
        <div className="repo-act">
          {stuck && (
            <div className="repo-stuck">
              <p>{stuck.why}{stuck.conflicts?.length ? <> Both changed <code>{stuck.conflicts.join(', ')}</code>.</> : null}</p>
              {stuck.conflicts?.length && stuck.into ? <button className="btn" disabled={busy} onClick={() => (onAsk(settling(stuck.into!, stuck.conflicts!)), setStuck(null))}>Ask it to settle them</button> : null}
            </div>
          )}
          {unsaved && <input className="input" value={words} maxLength={200} aria-label="What the commit says" placeholder="What changed, in a line" onChange={(e) => setMessage(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && words.trim() && !busy && !doing && !own && void run('commit')} />}
          <div className="repo-row">
            <small>{busy ? 'Once it has finished' : own ? (nothing ? '' : unsaved ? 'Commits it, then merges it into your folder' : `Merges it into ${basename(own.of)}`) : `${plural(state.uncommitted, 'file')} on ${state.branch ?? 'no branch'}`}</small>
            {own ? (
              <>
                <button className="icon-btn" aria-label="More" title="More" disabled={!!doing} onClick={(e) => {
                  const r = e.currentTarget.getBoundingClientRect()
                  setMenu({ x: r.right - 220, y: r.top - 6 })
                }}><IconMore /></button>
                <button className="btn yes" disabled={busy || !!doing || nothing || (unsaved && !words.trim())} onClick={() => void run('bring')}>{doing === 'bring' ? <><i className="spin" /> Bringing it in…</> : `Bring into ${into ?? 'your folder'}`}</button>
              </>
            ) : (
              <button className="btn yes" disabled={busy || !!doing || !unsaved || !words.trim()} onClick={() => void run('commit')}>{doing === 'commit' ? <><i className="spin" /> Committing…</> : 'Commit'}</button>
            )}
          </div>
        </div>
      )}
      {menu && (
        <PopupMenu x={menu.x} y={menu.y} above onClose={() => setMenu(null)}
          entries={[
            { label: 'Commit here only', hint: 'It stays on its own branch for now', disabled: busy || !unsaved || !words.trim(), onSelect: () => void run('commit') },
            'separator',
            { label: 'Delete the worktree…', danger: true, onSelect: () => setSure(true) },
          ]} />
      )}
      {sure && own && (
        <Confirm title="Delete this worktree?" action="Delete it" onCancel={() => setSure(false)}
          onConfirm={() => (setSure(false), setDoing('discard'), void onDiscard().finally(() => setDoing('')))}
          body={
            <>
              <p>The branch <code>{own.branch}</code> and its folder go for good. Your own folder isn’t touched, and the conversation stays saved.</p>
              {state.files.length > 0 && <p><b>What isn’t in {into ?? 'your folder'} yet is lost:</b> {state.files.slice(0, 6).map((f) => f.path).join(', ')}{state.files.length > 6 ? ` and ${plural(state.files.length - 6, 'more file')}` : ''}.</p>}
            </>
          } />
      )}
    </>
  )
}
