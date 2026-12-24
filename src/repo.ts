// How the git repositories that conversations work in stand, as Betty tells it: read when a conversation comes into
// view, and again when something in it may have changed a file.
import { useEffect } from 'react'
import { api, type Repo } from './api'
import type { Conversation } from './state'
import { store } from './store'

const repos = store<Record<string, Repo>>({})
const key = (host: string, cwd: string) => `${host}\n${cwd}`
/** What is being read, and whether it has to be read again after that. */
const reading = new Map<string, { again: boolean }>()

/** Read it again. Without `patch`, the changes themselves are left as they were read before. */
export async function readRepo(host: string, cwd: string, patch: boolean): Promise<void> {
  const k = key(host, cwd)
  const busy = reading.get(k)
  if (busy) return void (busy.again = true)
  const mine = { again: false }
  reading.set(k, mine)
  try {
    const r = await api.repoState(host, cwd, patch)
    repos.set((all) => ({ ...all, [k]: r }))
  } catch {
    // Its computer is away, or the folder is gone: what is shown stays as it was.
  }
  reading.delete(k)
  if (mine.again) await readRepo(host, cwd, patch)
}

/** The repository at a folder, as far as it is known; undefined until it has been looked at. */
export function useRepoAt(host: string, cwd: string | undefined, up = true): Repo | undefined {
  const known = repos.use()[key(host, cwd ?? '')]
  useEffect(() => {
    if (cwd && up) void readRepo(host, cwd, false)
  }, [host, cwd, up])
  return known
}

/** What the tools have finished so far: the count changes when a file may have changed. */
const finished = (c: Conversation) => c.items.reduce((n, it) => n + (it.kind === 'tool' && it.status === 'done' && !/^(read|glob|grep|todo|ask_user)$/.test(it.name) ? 1 : 0), 0)

/** The repository a conversation works in, kept up to date. `patch`: with the changes themselves. */
export function useRepo(host: string, c: Conversation, patch: boolean): Repo | undefined {
  const cwd = c.info?.cwd
  const known = repos.use()[key(host, cwd ?? '')]
  const done = finished(c)
  useEffect(() => {
    if (!cwd) return
    // A model at work finishes several calls in a row: once they pause is soon enough.
    const t = setTimeout(() => void readRepo(host, cwd, patch), 350)
    return () => clearTimeout(t)
  }, [host, cwd, patch, done, c.busy])
  // The person may change files too, in an editor beside this window.
  useEffect(() => {
    if (!cwd) return
    const back = () => void readRepo(host, cwd, patch)
    window.addEventListener('focus', back)
    return () => window.removeEventListener('focus', back)
  }, [host, cwd, patch])
  return known
}

/** A branch and folder name for a conversation's worktree, from its first request: a few words, and something that sets
 * it apart from another conversation that began the same way. */
export function worktreeName(request: string): string {
  const words = request.toLowerCase().normalize('NFKD').replace(/[^a-z0-9\s-]/g, '').split(/[\s-]+/).filter((w) => w && !/^(a|an|the|please|can|you|could|to|and|of|in|for|it|is|my|me|when|with|on|that|this|so|be|are|from|by)$/.test(w))
  let name = ''
  for (const w of words.slice(0, 4)) {
    if (name.length + w.length > 26) break
    name += (name ? '-' : '') + w
  }
  return `${name || 'work'}-${Math.random().toString(36).slice(2, 5).padEnd(3, '0')}`
}

/** A worktree's branch as shown: without the part that every one of them has. */
export const branchName = (branch: string) => branch.replace(/^agent\//, '')

export interface PatchLine {
  kind: 'add' | 'del' | 'same' | 'gap'
  text: string
}
/** The lines of a change as git writes it, without its header. */
export function patchLines(patch: string): PatchLine[] {
  const out: PatchLine[] = []
  let inside = false
  for (const l of patch.split('\n')) {
    if (l.startsWith('@@')) {
      if (inside) out.push({ kind: 'gap', text: '' })
      inside = true
    } else if (!inside || l.startsWith('\\')) continue
    else if (l[0] === '+') out.push({ kind: 'add', text: l.slice(1) })
    else if (l[0] === '-') out.push({ kind: 'del', text: l.slice(1) })
    else out.push({ kind: 'same', text: l.slice(1) })
  }
  return out
}
